//! Where `Settings` shows (ide.md 2 and 9): over the window of the project, or in a window of the system of its own while every function
//! has its window, where the window of the project is a column. That one then takes no click and no key, as behind any dialog; the
//! windows of the functions stay in use.

use craft_keymap::{Active, CommandRef};
use craft_ui_contract::runtime::measure;
use craft_ui_contract::runtime::windows::{WindowAction, WindowHost};
use craft_window::native::{Corners, NativeWindow};
use kit_shell::{dialog, dialog_window};
use labcraft_engine::settings::Stores;
use labcraft_engine::view::Published;

use crate::settings_dialog::{Given, SHARE, Set, TITLE, WIDTH};
use crate::{Host, Ide, Outward, detached, give_back_escape, keys};

/// The height of the dialog in its window, that it has in a window of the project at its first size; less on a small screen.
const HEIGHT: f32 = 688.0;

/// The window of the system that `Settings` has.
pub(crate) struct Window {
    /// Where it opened, and its size.
    place: egui::Rect,
    /// The system has opened it.
    open: bool,
    /// The window that had the keyboard as it opened, which has it again.
    from: egui::ViewportId,
    /// It comes to the front, with the keyboard, once the windows that open with it are there.
    front: bool,
    /// Windows was asked to round its corners.
    rounded: bool,
    /// The window of a function was to take the keyboard at the frame before.
    waits: bool,
}

impl Window {
    fn new(ctx: &egui::Context) -> Self {
        let size = |screen: Option<egui::Vec2>| {
            let screen = screen.unwrap_or(egui::Vec2::INFINITY);
            let most = dialog_window::size(egui::vec2(WIDTH, HEIGHT.min(screen.y * SHARE)));
            egui::vec2(most.x.min(screen.x), most.y)
        };
        Window { place: detached::centred(ctx, size), open: false, from: WindowHost::of(ctx).key_window(), front: true, rounded: false, waits: false }
    }
}

impl Ide {
    /// The `Settings` dialog, when it is open (ide.md 2).
    pub(crate) fn show_settings(&mut self, ui: &mut egui::Ui, host: Option<&dyn Host>, view: &Published, outward: &mut Vec<Outward>) {
        let ctx = ui.ctx().clone();
        if !self.settings_dialog.is_open() {
            self.settings_dialog.give_back(&ctx);
            self.settings_since = self.messages.said();
            return;
        }
        let stores = match host {
            Some(_) if view.settings.given > 0 => self.over_system(Stores::clone(&view.settings)),
            _ => self.window_stores(view),
        };
        let mut libraries: Vec<String> =
            self.callables.list.iter().map(|callable| callable.library.clone()).filter(|library| !library.is_empty()).collect();
        libraries.sort();
        libraries.dedup();
        let functions: Vec<String> = view.functions.iter().map(|listed| listed.function.clone()).collect();
        let unkept = self.messages.settings_problem().filter(|_| !self.settings_dialog.writes_project());
        let refused = self.messages.refusal_since(self.settings_since).or(unkept);
        let given = Given { stores: &stores, project: host.is_some(), libraries: &libraries, functions: &functions, refused: refused.as_deref() };
        // Turned on from the dialog, the mode gives it its window; turned off from it, it leaves it there.
        let has_window = (self.settings_window.is_some() || self.functions_in_windows()) && detached::opens_over(&ctx);
        let (asked, stops) = if has_window {
            self.settings_in_window(ui, &given)
        } else {
            self.settings_window = None;
            (self.settings_dialog.show(&ctx, &given), false)
        };
        for set in asked {
            self.write_setting(set.key, set.value, set.project, host, view, outward);
        }
        if stops {
            self.run(CommandRef::new(keys::STOP), host, view, outward);
        }
    }

    /// The dialog in its window: what to set, and whether the key of `Abort` was pressed there.
    fn settings_in_window(&mut self, ui: &mut egui::Ui, given: &Given<'_>) -> (Vec<Set>, bool) {
        let ctx = ui.ctx().clone();
        self.settings_dialog.before(&ctx);
        let mut window = self.settings_window.take().unwrap_or_else(|| {
            self.settings_dialog.moves();
            Window::new(&ctx)
        });
        // A dialog that is not seen: the keys and the pointer do nothing in the window of the project.
        let behind = dialog::show(&ctx, egui::Modal::new(egui::Id::unique("ide-settings-behind")).frame(egui::Frame::NONE), |_| {});
        // It may be behind another window, or in the taskbar.
        window.front |= self.settings_dialog.take_again() | behind.backdrop_response.clicked();
        let (mut asked, mut close, mut stops) = (Vec::new(), false, false);
        // Out of the window while it is drawn, which has its keys and its messages.
        let mut settings = std::mem::take(&mut self.settings_dialog);
        let mut rounded = window.rounded;
        let shown = dialog_window::show(ui, "settings", kit_i18n::text(TITLE), window.place, window.open, |ui| {
            rounded = rounded || round_corners(ui.ctx());
            self.messages.follow_input(ui.ctx(), None);
            stops |= self.stop_pressed(ui.ctx());
            // After a click, nothing in the dialog has the keyboard: the runtime keeps Escape for itself.
            give_back_escape(ui.ctx());
            close |= settings.show_in(ui, given, &mut asked);
        });
        self.settings_dialog = settings;
        window.open = shown.viewport.is_some();
        window.rounded = rounded;
        if close || shown.close {
            self.settings_dialog.close(&ctx);
            let there = ctx.input(|input| input.raw.viewports.contains_key(&window.from));
            detached::bring(&ctx, if there { window.from } else { egui::ViewportId::ROOT }, WindowAction::Focus);
            return (asked, stops);
        }
        // As the mode is turned on, the last window of a function takes the keyboard: asked of the system after it.
        let waits = self.raise.is_some();
        if window.front
            && !waits
            && !window.waits
            && !measure::active(&ctx)
            && let Some(viewport) = shown.viewport
        {
            detached::bring(&ctx, viewport, WindowAction::Focus);
            window.front = false;
        }
        window.waits = waits;
        if window.front {
            ctx.request_repaint();
        }
        self.settings_window = Some(window);
        (asked, stops)
    }

    /// Whether the key of `Abort` is pressed in the viewport of `ctx`, which takes no other key of the window: the run may drive a real
    /// instrument.
    fn stop_pressed(&mut self, ctx: &egui::Context) -> bool {
        let active = Active { panel: None, contexts: &[], typing: ctx.egui_wants_keyboard_input() };
        let stop = |command: &CommandRef| command.id == keys::STOP;
        !ctx.input_mut(|input| self.dispatcher.dispatch(input, &self.keymap, &active, &stop)).is_empty()
    }
}

/// Asks Windows to round the corners of the window of `ctx`, whether it took it. Windows 11 rounds by itself only a window whose edges
/// resize it, and this one has a fixed size. Asked while the window draws: once the runtime has its edges, it is no longer found.
fn round_corners(ctx: &egui::Context) -> bool {
    if !cfg!(windows) {
        return true;
    }
    let Some(facts) = WindowHost::of(ctx).facts(ctx.viewport_id()) else { return false };
    let Some(scale) = facts.scale else { return false };
    let origin = facts.inner.min * scale * ctx.zoom_factor();
    let window = NativeWindow::titled(kit_i18n::text(TITLE), Some([origin.x.round() as i32, origin.y.round() as i32]));
    window.is_some_and(|window| window.round_corners(Corners::Round))
}
