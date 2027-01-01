//! What a detached window of the system has of its own (ide.md 9): its status bar, and what the user asked for in it, which runs
//! once the windows are drawn and whose refusal is said there; and how it opens: where, and with the keyboard or not.

use std::collections::HashMap;

use craft_behavior::dock::{Action, Floating};
use craft_behavior::placement::{Defaults, Placement, cascade, place};
use craft_host::target::WindowState;
use craft_keymap::CommandRef;
use craft_ui_contract::runtime::measure;
use craft_ui_contract::runtime::windows::{WindowAction, WindowHost};
use kit_i18n::Said;
use kit_shell::palette::Chosen;
use labcraft_engine::view::{Opened, Published, Shown};
use serde::{Deserialize, Serialize};

use crate::messages::Kind;
use crate::{Content, Host, Ide, Outward, Pane, column, pane, panels, project};

/// Whether LabCraft can open each function in a window of the system (ide.md 9): the desktop, where it says where windows are;
/// not a web page.
pub fn opens_windows(ctx: &egui::Context) -> bool {
    let system = WindowHost::of(ctx);
    cfg!(feature = "native-windows") && system.viewports_available() && system.positions_reported()
}

/// Whether one opens now in a window of the system: [`opens_windows`], and the window that opens it does not cover the screen
/// (full screen, or maximized on Wayland).
pub(crate) fn opens_over(ctx: &egui::Context) -> bool {
    opens_windows(ctx) && WindowHost::of(ctx).opens_windows()
}

/// How far a window of a cascade is from the one before, down and to the right, in points.
const STEP: f32 = 32.0;

/// How long a window that nobody asked for may take the focus of the system as it opens, in seconds, and lose it again.
const TAKES_FOCUS: f64 = 1.0;

/// What the detached window of a function shows beside its canvas: the palette of functions at its left, the inspector at its
/// right.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sides {
    pub palette: bool,
    pub inspector: bool,
}

/// A detached window to bring to the front, with the keyboard or without.
#[derive(Clone, Debug)]
pub(crate) struct Raise {
    pub tab: Opened,
    pub keys: bool,
    /// When it was asked for.
    pub since: f64,
}

/// How the windows of the detached tabs open.
#[derive(Clone, Debug, Default)]
pub(crate) struct Opening {
    /// The tab that the user asked to show, whose window takes the keyboard or not. One that an agent shows is not
    /// here.
    asked: Option<Raise>,
    /// The file that the user asked to show, and whether its window takes the keyboard, while the session does not list it: one
    /// of a shipped library not read yet.
    unlisted: Option<(String, bool)>,
    /// It was asked by `view.detach`: a tab of the window of the project until the session answers.
    detaches: bool,
    /// The tab in whose window the user works: the last that had the focus, or that the user asked for.
    pub worked: Option<Opened>,
    /// What each window that the session numbers showed at the last frame: one that shows another tab stays where it is.
    showed: HashMap<u64, Opened>,
    /// The sides of each window, by the number that the session gives it.
    sides: HashMap<u64, Sides>,
    /// Every function had its window at the last frame.
    in_windows: bool,
    /// The windows that a cascade placed, by the id of their floating window: the next window opens where the user put one,
    /// not there.
    pub cascaded: HashMap<u64, Cascaded>,
    keyless: Option<Keyless>,
    /// The tab where the user works, as the session was last told.
    said: Option<Opened>,
}

/// Where a cascade put a window: in the window of the project, and on the desktop once the system says.
#[derive(Clone, Debug)]
pub(crate) struct Cascaded {
    pub rect: egui::Rect,
    pub placement: Option<Placement>,
}

/// The windows that opened, and that take no keyboard.
#[derive(Clone, Debug)]
struct Keyless {
    tabs: Vec<Opened>,
    /// Until when they may take the focus of the system.
    until: f64,
    /// The window that had the focus before the first, one of a tab or not (the operator window), and its tab.
    before: egui::ViewportId,
    focus: Option<Opened>,
    /// Those that come back with their project: once the keyboard is given back, they come in front again.
    front: Vec<Opened>,
    /// The window asked for as they open, which the keyboard goes to instead, and in front of them.
    asked: Option<Opened>,
}

impl Opening {
    /// Notes the tab that a command of the user shows.
    pub fn asks(&mut self, id: &str, params: &serde_json::Map<String, serde_json::Value>, view: &Published) {
        if !matches!(id, "view.show_function" | "view.show_file" | "view.detach") {
            return;
        }
        let named = |name: &str| params.get(name).and_then(serde_json::Value::as_str);
        let keys = params.get("preview").and_then(serde_json::Value::as_bool) != Some(true);
        let tab = match (named("function"), named("file")) {
            (Some(function), _) => Opened::Function(function.to_owned()),
            (None, Some(file)) => match view.tab_of_file(file) {
                Some(tab) => tab,
                None => {
                    self.unlisted = Some((file.to_owned(), keys));
                    return;
                }
            },
            (None, None) => return,
        };
        self.asked(tab, keys);
        self.detaches = id == "view.detach";
    }

    /// Notes that the user asked to show a tab, whose window takes the keyboard or not.
    pub fn asked(&mut self, tab: Opened, keys: bool) {
        self.asked = Some(Raise { tab, keys, since: 0.0 });
        self.detaches = false;
        self.unlisted = None;
    }

    /// Before the windows follow the session: a file asked for that it lists now has its tab.
    pub fn listed(&mut self, view: &Published) {
        if let Some((tab, keys)) = self.unlisted.as_ref().and_then(|(file, keys)| Some((view.tab_of_file(file)?, *keys))) {
            self.asked(tab, keys);
        }
    }

    /// Another project: what the user asked for before its first frame (`labcraft FILE`) is for it.
    pub fn renew(&mut self) {
        let before = std::mem::take(self);
        *self = Opening { asked: before.asked, unlisted: before.unlisted, ..Opening::default() };
    }

    /// Whether the window of `tab`, which is there now, takes the keyboard; none when the user did not ask for it. The user
    /// works then in the tab asked for.
    fn asked_for(&mut self, tab: &Opened) -> Option<bool> {
        let keys = self.asked.as_ref().filter(|asked| asked.tab == *tab)?.keys;
        self.worked = Some(tab.clone());
        Some(keys)
    }

    /// What the window has seen of the session, for the next frame.
    pub fn seen(&mut self, view: &Published) {
        self.in_windows = view.in_windows;
        self.showed = view.detached.iter().filter(|shown| shown.window != 0).filter_map(|shown| Some((shown.window, shown.tab()?))).collect();
        let detaches = self.detaches;
        self.asked.take_if(|asked| view.is_tab_detached(&asked.tab) || (!detaches && view.opened.contains(&asked.tab)));
    }

    /// Whether the user put `window`, which moved, where it is: not a cascade, whose place the system says a little later.
    pub fn moved_by_user(&mut self, window: &Floating<Pane>) -> bool {
        let Some(given) = self.cascaded.get_mut(&window.id) else { return true };
        let size = |place: &Placement| egui::Vec2::from(place.normal.size);
        let corner = |place: &Placement| place.position_px.map(|[x, y]| egui::vec2(x as f32, y as f32));
        // The system rounds to pixels.
        let far = |one: egui::Vec2, other: egui::Vec2| (one - other).abs().max_elem() > 2.0;
        let moved = match (&given.placement, &window.native) {
            (Some(before), Some(now)) => {
                corner(before).zip(corner(now)).is_some_and(|(one, other)| far(one, other))
                    || far(size(before), size(now))
                    || before.maximized != now.maximized
            }
            (None, Some(now)) => {
                given.placement = Some(now.clone());
                false
            }
            // It floats in the window of the project, as in the page.
            (_, None) => far(given.rect.min.to_vec2(), window.rect.min.to_vec2()) || far(given.rect.size(), window.rect.size()),
        };
        if moved {
            self.cascaded.remove(&window.id);
        }
        moved
    }
}

/// Where a window of the system of `size` points, placed as `kept`, opens on the screens there are, as the dock places it.
pub(crate) fn landing(ctx: &egui::Context, kept: &Placement, size: egui::Vec2) -> Placement {
    place(Some(kept), &WindowHost::of(ctx).monitors(), None, &Defaults::new(size.into(), [1.0; 2]))
}

/// Where a window of the system opens, at the centre of the screen of the window of the project, of the window that has the keyboard when
/// that one is in the taskbar. `size` gives its size in points for the room there; none where the system does not list its screens, and
/// it then opens over the corner of the window of the project.
pub(crate) fn centred(ctx: &egui::Context, size: impl FnOnce(Option<egui::Vec2>) -> egui::Vec2) -> egui::Rect {
    let system = WindowHost::of(ctx);
    let screen = |viewport| {
        let facts = system.facts(viewport).filter(|facts| facts.state != WindowState::Minimized)?;
        column::work_area(&system, &facts)
    };
    match screen(egui::ViewportId::ROOT).or_else(|| screen(system.key_window())) {
        Some(room) => egui::Rect::from_center_size(room.center(), size(Some(room.size()))),
        None => {
            let corner = system.facts(egui::ViewportId::ROOT).map_or(egui::Pos2::ZERO, |facts| facts.inner.min);
            egui::Rect::from_min_size(corner, size(None))
        }
    }
}

/// What the user asked for in one window.
pub(crate) struct Wanted {
    /// The tab of the detached window; none, the window of the project.
    tab: Option<Opened>,
    commands: Vec<CommandRef>,
    /// The row chosen in the command palette of the window.
    chosen: Option<Chosen>,
    asked: Vec<panels::Asked>,
}

impl Ide {
    /// Says why a command on `function` was refused, in the window that shows it.
    pub(crate) fn say_about(&mut self, function: &str, why: Said) {
        self.messages.say_in(Some(Opened::Function(function.to_owned())), Kind::Refusal, why);
    }

    /// Runs what the user asked for in a window: what is refused is said there.
    pub(crate) fn run_wanted(&mut self, wanted: Wanted, host: &dyn Host, view: &Published, outward: &mut Vec<Outward>) {
        let Wanted { tab, commands, chosen, mut asked } = wanted;
        // The same click may end a field of the function in preview and open another preview: the edit goes first, whatever was
        // drawn first, so that it keeps its tab (ide.md 3).
        asked.sort_by_key(panels::Asked::is_preview);
        self.messages.here = tab;
        for command in commands {
            self.run(command, Some(host), view, outward);
        }
        if let Some(chosen) = chosen {
            self.chosen(chosen, Some(host), view, outward);
        }
        for asked in asked {
            self.panel_asked(asked, Some(host), view, outward);
        }
        self.messages.here = None;
    }
}

impl Content<'_> {
    /// What was asked for since the last call, in the window of the detached `tab`, or in that of the project.
    pub(crate) fn take_wanted(&mut self, tab: Option<Opened>) -> Wanted {
        let commands = std::mem::take(&mut self.commands);
        Wanted { tab, commands, chosen: self.palette_chosen.take(), asked: std::mem::take(&mut self.asked) }
    }

    /// The status bar of the window of the system of `tab`: its middle, as that of the window of the project; then the
    /// place of the cursor in its view `Text`, and its zoom.
    pub(crate) fn detached_status(&mut self, ui: &mut egui::Ui, tab: &Opened) {
        let ide = &mut *self.ide;
        let mut right = Vec::new();
        if let Some(shown) = self.view.detached.iter().find(|shown| shown.shows(tab)) {
            right.extend(ide.cursor_segment(self.view, shown));
            right.extend(ide.zoom_segment(shown));
        }
        let middle = ide.middle(tab.function(), Some(tab));
        let answer = crate::status_panel(ui, ("detached-status", tab), &[], &middle, &right).inner;
        self.asked.extend(ide.status_asked(answer));
    }
}

impl Ide {
    /// A window whose function or type was renamed stays where it is (ide.md 4): the new name takes the place of the other there.
    pub(crate) fn follow_renamed(&mut self, view: &Published) {
        let changed = |shown: &Shown| {
            let (before, tab) = (self.opening.showed.get(&shown.window)?, shown.tab()?);
            (*before != tab).then(|| (before.clone(), tab))
        };
        let changed: Vec<(Opened, Opened)> = view.detached.iter().filter_map(changed).collect();
        for (before, tab) in changed {
            self.renamed_window(&before, &tab, view);
        }
    }

    fn renamed_window(&mut self, before: &Opened, tab: &Opened, view: &Published) {
        let (pane, left) = (Pane::of(tab), Pane::of(before));
        if !pane::is_floating(self.workspace.layout(), &left) || view.has_tab(before) {
            return;
        }
        // What the layout remembers of the tab would refuse it the place: the dock forgets the rest at its next action.
        std::sync::Arc::make_mut(&mut self.workspace).forget_hidden(|closed| *closed == pane);
        let _ = self.dock_apply(Action::activate(left.clone()));
        if std::sync::Arc::make_mut(&mut self.workspace).rename(&left, pane.clone()).is_err() {
            return;
        }
        self.forget_drawn(&left);
        for (shown, _) in &mut self.windows {
            if *shown == left {
                shown.clone_from(&pane);
            }
        }
        if let Some(place) = self.window_places.remove(&left) {
            self.window_places.insert(pane, place);
        }
        for at in [&mut self.focus, &mut self.opening.worked] {
            if at.as_ref() == Some(before) {
                *at = Some(tab.clone());
            }
        }
    }

    /// A window that opens has the sides that it had in its project, else those that the user chose last; one that closed has none.
    pub(crate) fn follow_sides(&mut self, view: &Published) {
        self.opening.sides.retain(|window, _| view.detached.iter().any(|shown| shown.window == *window));
        for shown in &view.detached {
            let Some(tab) = shown.tab().filter(|tab| tab.function().is_some()) else { continue };
            let sides = self.reopening.sides(&tab).unwrap_or_else(|| self.last_sides());
            self.opening.sides.entry(shown.window).or_insert(sides);
        }
    }

    fn last_sides(&self) -> Sides {
        Sides { palette: self.prefs.detached_palette, inspector: self.prefs.detached_inspector }
    }

    /// The sides of the window `shown`; none for a window that has not opened yet, or that holds a type.
    pub(crate) fn sides(&self, shown: &Shown) -> Option<Sides> {
        self.opening.sides.get(&shown.window).copied()
    }

    /// The sides of the window of `function`.
    pub(crate) fn sides_of(&self, function: &str, view: &Published) -> Sides {
        view.window_of(function).and_then(|shown| self.sides(shown)).unwrap_or_else(|| self.last_sides())
    }

    pub(crate) fn show_palette_in(&mut self, function: &str, on: bool, view: &Published) {
        self.prefs.detached_palette = on;
        self.choose_sides(function, Sides { palette: on, ..self.sides_of(function, view) }, view);
    }

    pub(crate) fn show_inspector_in(&mut self, function: &str, on: bool, view: &Published) {
        self.prefs.detached_inspector = on;
        self.choose_sides(function, Sides { inspector: on, ..self.sides_of(function, view) }, view);
    }

    fn choose_sides(&mut self, function: &str, sides: Sides, view: &Published) {
        if let Some(shown) = view.window_of(function) {
            self.opening.sides.insert(shown.window, sides);
        }
        self.prefs_changed = true;
    }

    /// The start page gives way to a window of its own as to a tab, while every function has one: the window of the project has
    /// nothing else to show.
    fn close_start(&mut self, view: &Published) {
        if view.in_windows && self.workspace.layout().contains(&Pane::Start) {
            let _ = self.dock_apply(Action::close(Pane::Start));
        }
    }

    /// The tab was given a window of its own: it comes to the front, with the keyboard when the user asked for it. While every
    /// function has its window, one that an agent shows leaves the keyboard where it is.
    pub(crate) fn opened_window(&mut self, ctx: &egui::Context, tab: &Opened, view: &Published, back: bool) {
        let asked = self.opening.asked_for(tab);
        // The mode was turned on, or the project opens with it: the last window is that of the tab that was shown.
        let turned_on = view.in_windows && !self.opening.in_windows;
        let last = || view.detached.last().is_some_and(|shown| shown.shows(tab));
        // `labcraft FILE` asked for another of those that come back: the last one does not take the keyboard from it.
        let elsewhere = back && self.raise.as_ref().is_some_and(|raise| raise.keys && raise.tab != *tab);
        // Out of the mode, a window that comes back with its project leaves the keyboard to the tab shown.
        let keys = asked.unwrap_or_else(|| if view.in_windows { turned_on && last() && !elsewhere } else { !back });
        if keys {
            self.raise = Some(Raise { tab: tab.clone(), keys: true, since: self.now });
        } else if !turned_on || elsewhere {
            self.keeps_keys_from(ctx, tab);
            if back && let Some(keyless) = &mut self.opening.keyless {
                keyless.front.push(tab.clone());
            }
        }
        self.close_start(view);
    }

    /// A tab with a window of its own is asked for: its window comes to the front, with the keyboard, but after a single click
    /// (`preview`) while every function has its window.
    pub(crate) fn show_window_of(&mut self, tab: Opened, preview: bool, view: &Published) {
        self.opening.worked = Some(tab.clone());
        let keys = !(preview && view.in_windows);
        if keys {
            // Asked for since it opened: it keeps the keyboard.
            self.opening.keyless = None;
        }
        self.raise = Some(Raise { tab, keys, since: self.now });
    }

    /// Tells the session the detached tab where the user works, when it changes: the one that shows once the windows are docked.
    pub(crate) fn say_working(&mut self, host: Option<&dyn Host>) {
        if let Some(host) = host
            && self.opening.worked != self.opening.said
        {
            host.set_working(self.opening.worked.as_ref());
            self.opening.said.clone_from(&self.opening.worked);
        }
    }

    /// The windows that came back with their project, in front again once the keyboard they took is given back, on the frame
    /// after, so that the window it went to is not over them; the window asked for in front of them all.
    pub(crate) fn bring_back(&mut self, ctx: &egui::Context) {
        // A run that only measures asks nothing of the system: it leaves them to the run that shows.
        if measure::active(ctx) {
            return;
        }
        let Some(keyless) = self.opening.keyless.take_if(|keyless| keyless.tabs.is_empty()) else { return };
        for viewport in keyless.front.iter().chain(&keyless.asked).filter_map(|tab| self.viewport_of(tab)) {
            bring(ctx, viewport, WindowAction::Raise);
        }
    }

    /// Brings the window asked for without the keyboard in front of the others; the keyboard stays where it is.
    pub(crate) fn bring_without_keys(&mut self, ctx: &egui::Context) {
        let Some(raise) = self.raise.take_if(|raise| !raise.keys) else { return };
        let Some(viewport) = self.viewport_of(&raise.tab) else { return };
        // In front at once, it would take the second click of a double click made where it is.
        let left = raise.since + ctx.options(|options| options.input_options.max_double_click_delay) - self.now;
        if left > 0.0 && under_the_pointer(ctx, viewport) {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
            self.raise = Some(raise);
            return;
        }
        if is_minimized(ctx, viewport) {
            // The system gives the keyboard to a window that it takes out of the taskbar.
            self.keeps_keys_from(ctx, &raise.tab);
        }
        bring(ctx, viewport, WindowAction::Raise);
    }

    /// The system may give the focus to the window of `tab` now: it goes back to the window that has it ([`Ide::give_keys_back`]).
    fn keeps_keys_from(&mut self, ctx: &egui::Context, tab: &Opened) {
        let keyless = self.opening.keyless.get_or_insert_with(|| Keyless {
            tabs: Vec::new(),
            until: 0.0,
            before: WindowHost::of(ctx).key_window(),
            focus: self.focus.clone(),
            front: Vec::new(),
            asked: None,
        });
        if let Some(raise) = self.raise.as_ref().filter(|raise| raise.keys && raise.tab != *tab) {
            keyless.asked = Some(raise.tab.clone());
        }
        keyless.tabs.push(tab.clone());
        keyless.until = self.now + TAKES_FOCUS;
    }

    /// The window of the system of a detached tab, as the last frame drew it.
    pub(crate) fn viewport_of(&self, tab: &Opened) -> Option<egui::ViewportId> {
        self.windows.iter().find(|(pane, _)| pane.is(tab)).map(|(_, viewport)| *viewport)
    }

    /// The system gives the focus to a window that opens: one that takes no keyboard gives it back to the window that had it.
    pub(crate) fn give_keys_back(&mut self, ctx: &egui::Context) {
        if measure::active(ctx) {
            return;
        }
        let Some(mut keyless) = self.opening.keyless.take() else { return };
        let system = WindowHost::of(ctx);
        let has_focus = |tab: &Opened| self.viewport_of(tab).and_then(|viewport| system.facts(viewport)).is_some_and(|facts| facts.focused);
        if let Some(at) = keyless.tabs.iter().position(has_focus) {
            keyless.tabs.remove(at);
            let asked = keyless.asked.as_ref().and_then(|tab| self.viewport_of(tab));
            system.act(asked.unwrap_or(keyless.before), WindowAction::Focus);
            self.focus.clone_from(if asked.is_some() { &keyless.asked } else { &keyless.focus });
        }
        if self.now > keyless.until {
            keyless.tabs.clear();
        }
        // With the keyboard given back, those that come back are still to be raised ([`Ide::bring_back`]).
        if !keyless.tabs.is_empty() || !keyless.front.is_empty() {
            self.opening.keyless = Some(keyless);
            // The focus wakes the window: this is for the end of the wait.
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }

    /// Where a window that would open at `rect` in the window of the project, or at `placement` on the desktop, does: a step
    /// down and to the right of each window that is there already, on its screen, at its size, not maximized. And whether it
    /// moved.
    pub(crate) fn cascaded(
        &self,
        ctx: &egui::Context,
        mut rect: egui::Rect,
        mut placement: Option<Placement>,
    ) -> (egui::Rect, Option<Placement>, bool) {
        let open = &self.workspace.layout().floating;
        let there = |rect: &egui::Rect, placement: &Option<Placement>| {
            open.iter().any(|window| match (&window.native, placement) {
                (Some(native), Some(placement)) => native.position_px == placement.position_px,
                _ => (window.rect.min - rect.min).length() < 1.0,
            })
        };
        let mut moved = false;
        for _ in 0..open.len() {
            if !there(&rect, &placement) {
                break;
            }
            moved = true;
            rect = rect.translate(egui::Vec2::splat(STEP));
            if let Some(placement) = &mut placement
                && let Some([x, y]) = placement.position_px
            {
                let before = egui::Rect::from_min_size(egui::pos2(x as f32, y as f32), egui::Vec2::from(placement.normal.size) * placement.scale);
                let monitors = WindowHost::of(ctx).monitors();
                let screen = monitors.iter().find(|monitor| Some(&monitor.key) == placement.monitor.as_ref());
                let bounds = screen.map_or(egui::Rect::EVERYTHING, |monitor| monitor.work_points_at(1.0));
                let next = cascade(before, before.size(), bounds, STEP * placement.scale).min;
                placement.position_px = Some([next.x.round() as i32, next.y.round() as i32]);
                placement.normal.pos = [next.x / placement.scale, next.y / placement.scale];
                placement.maximized = false;
            }
        }
        (rect, placement, moved)
    }

    /// The name of the project, that of its folder, as `Project` gives it to its root.
    pub(crate) fn project_name(&self) -> Option<String> {
        self.project.as_deref().map(|project| project::root_of(Some(project), ".").0)
    }
}

/// Brings the window of the project to the front, with the focus.
pub(crate) fn bring_project(ctx: &egui::Context) {
    bring(ctx, egui::ViewportId::ROOT, WindowAction::Focus);
}

/// Brings a window to the front by `action`, out of the taskbar first.
pub(crate) fn bring(ctx: &egui::Context, viewport: egui::ViewportId, action: WindowAction) {
    let system = WindowHost::of(ctx);
    if is_minimized(ctx, viewport) {
        system.act(viewport, WindowAction::Restore);
    }
    system.act(viewport, action);
}

fn is_minimized(ctx: &egui::Context, viewport: egui::ViewportId) -> bool {
    WindowHost::of(ctx).facts(viewport).is_some_and(|facts| facts.state == WindowState::Minimized)
}

/// Whether the pointer, in the window of the project, is where another window is on the desktop, behind it.
fn under_the_pointer(ctx: &egui::Context, viewport: egui::ViewportId) -> bool {
    let system = WindowHost::of(ctx);
    let at = system.facts(egui::ViewportId::ROOT).zip(ctx.pointer_latest_pos()).map(|(project, at)| project.inner.min + at.to_vec2());
    at.zip(system.facts(viewport)).is_some_and(|(at, facts)| facts.outer.unwrap_or(facts.inner).contains(at))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A window that floats in the page has no place on the desktop: once the user moves or sizes it, it is no longer where the
    /// cascade put it, and its place is the one to keep.
    #[test]
    fn a_window_of_a_cascade_in_the_page_is_moved_by_the_user() {
        let pane = Pane::Function("helper".to_owned());
        let rect = egui::Rect::from_min_size(egui::pos2(100.0, 82.0), egui::vec2(960.0, 640.0));
        let mut workspace = crate::areas::default_workspace();
        crate::areas::open_in_centre(&mut workspace, pane.clone()).unwrap();
        crate::areas::apply(&mut workspace, Action::float(pane.clone(), rect), crate::areas::BY_COMMAND).unwrap();
        let window = pane::floating_window(workspace.layout(), &pane).unwrap().clone();
        for moved in [rect.translate(egui::vec2(40.0, 0.0)), egui::Rect::from_min_size(rect.min, egui::vec2(700.0, 640.0))] {
            let mut opening = Opening::default();
            opening.cascaded.insert(window.id, Cascaded { rect, placement: None });
            assert!(!opening.moved_by_user(&window), "where the cascade put it");
            let mut window = window.clone();
            window.rect = moved;
            assert!(opening.moved_by_user(&window) && opening.moved_by_user(&window), "from then on, the user's");
        }
    }
}
