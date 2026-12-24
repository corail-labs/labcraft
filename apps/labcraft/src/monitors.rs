//! The window system of the desktop app: the monitors connected now, which place the operator window and a detached tab
//! (#638), listed through winit and again once `craft_window::system::RELIST_AFTER` has passed, so that a display added,
//! removed, moved or rescaled reaches placement; on Windows each monitor carries the work area the taskbar leaves free.
//!
//! A copy of `craft_ui_shell::shell::embed::listed_monitors` and `window_monitors` (craft-libs `ff8a123a`, MIT OR
//! Apache-2.0), on the public functions of `craft-window`: the feature `app` of `craft-ui-shell`, which gives them, also
//! builds eframe with `default_fonts`, which architecture 11.5 forbids (`cargo xtask layers`). Remove this module and
//! take `listed_monitors` once craft-libs gives it without `default_fonts`. [`listing`] is not in the copy: the panic hook
//! of the app asks it, and it goes with the copy. On Windows, where the listing recovers no panic, it is always false.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::sync::{Arc, Weak};

use craft_behavior::Monitor;
use craft_window::system::{ListingWindows, WindowSystem};

thread_local! {
    /// Whether this thread lists the monitors, under a `catch_unwind` that recovers a panic of winit.
    static LISTING: Cell<bool> = const { Cell::new(false) };
}

/// Whether a panic on this thread now is one that the listing of the monitors recovers: not a bug that stops the window.
pub fn listing() -> bool {
    LISTING.with(Cell::get)
}

/// The window system that lists the monitors of the root window of `cc`. The pointer and the keys are read as
/// `craft_window::system::SystemWindows` reads them.
pub fn listed(cc: &eframe::CreationContext<'_>) -> Arc<dyn WindowSystem> {
    let window = cc.winit_window().map_or_else(Weak::new, Arc::downgrade);
    Arc::new(ListingWindows::new(move || {
        let window = window.upgrade()?;
        monitors_of(window.as_ref())
    }))
}

/// The distinct monitors of `window`, or `None` when the platform fails to list them: the listing before it is kept.
fn monitors_of(window: &winit::window::Window) -> Option<Vec<Monitor>> {
    // Wayland may repeat an output handle; distinct handles can have the same name and size.
    let distinct = || -> Vec<_> { window.available_monitors().collect::<BTreeSet<_>>().into_iter().collect() };
    #[cfg(windows)]
    {
        // winit on Windows unwraps `GetMonitorInfo` for a monitor's name, position and size, which fails for a display
        // that went away while it was listed; `displays_px` reads them without panicking.
        use winit::platform::windows::MonitorHandleExtWindows;
        let handles = distinct();
        let displays = craft_window::system::displays_px()?;
        craft_window::system::monitors_of_displays(handles.into_iter().map(|handle| (handle.hmonitor(), handle.scale_factor() as f32)), &displays)
    }
    #[cfg(not(windows))]
    {
        use craft_behavior::MonitorKey;
        // winit's X11 and macOS backends can panic when a display changes while it is listed.
        recovered(|| {
            distinct()
                .into_iter()
                .map(|handle| {
                    let position = handle.position();
                    let size = handle.size();
                    let size_px = [size.width, size.height];
                    Monitor::new(
                        MonitorKey::new(handle.name().unwrap_or_default(), size_px),
                        [position.x, position.y],
                        size_px,
                        handle.scale_factor() as f32,
                    )
                })
                .collect()
        })
    }
}

/// What `list` gives, or `None` when it panics. While it runs, [`listing`] is true on this thread: the panic hook of the
/// app does not keep such a panic as the bug of the window.
#[cfg(not(windows))]
fn recovered<T>(list: impl FnOnce() -> T) -> Option<T> {
    use std::panic::{AssertUnwindSafe, catch_unwind};
    LISTING.with(|listing| listing.set(true));
    let listed = catch_unwind(AssertUnwindSafe(list)).ok();
    LISTING.with(|listing| listing.set(false));
    listed
}
