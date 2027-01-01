//! Every function in its window (ide.md 9): while no tab is left in it, the window of the project is a narrow column, its
//! left area over its bottom one ([`crate::areas::Areas::set_column`]). Here is when it is one, its size on the desktop, and
//! what its dock and its status bar show. That a function opens in its window is the session's (`view.functions_in_windows`).

use std::sync::Arc;

use craft_behavior::dock::{Action, Node, SplitSize, Workspace};
use craft_behavior::placement::monitor_of;
use craft_host::target::WindowState;
use craft_ui_contract::contract::keep_inside;
use craft_ui_contract::runtime::measure;
use craft_ui_contract::runtime::windows::{WindowAction, WindowFacts, WindowHost};
use egui::{Rect, Vec2, ViewportId, pos2, vec2};
use kit_shell::status::{Middle, Segment};
use labcraft_engine::view::{Opened, Published, Shown};
use serde::{Deserialize, Serialize};

use crate::areas::{self, Area, Zones};
use crate::{Ide, Pane};

/// The least size of the window of the project, in points (ide.md 2).
pub const LEAST_SIZE: Vec2 = vec2(640.0, 400.0);
/// Its least size while it is the column.
const LEAST_COLUMN: Vec2 = vec2(280.0, 400.0);
/// Its width when none was kept, a whole window and a column.
const WHOLE: f32 = 1400.0;
const NARROW: f32 = 340.0;
/// The height of the bottom of the column when none was kept.
const BOTTOM: f32 = 260.0;
/// How far from the size asked a window is there: the system rounds to pixels.
const THERE: f32 = 3.0;
/// How long the window has to take the size asked, in seconds: one that was maximized takes it some frames later.
const TAKES_SIZE: f64 = 2.0;

/// The sizes of the column that the settings of the user keep.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sizes {
    /// The width of the window as the column, and as a whole window.
    pub width: Option<f32>,
    pub whole: Option<f32>,
    /// The height of `Problems` and `Run`, at the bottom of the column.
    pub bottom: Option<f32>,
}

/// A place asked of the system for the window, until it is there.
#[derive(Clone, Copy, Debug)]
struct Asked {
    outer: Rect,
    until: f64,
}

/// The window of the project between a whole window and the column.
#[derive(Clone, Debug, Default)]
pub(crate) struct Column {
    /// It is to be the column.
    on: bool,
    asked: Option<Asked>,
    /// The width of the window that did not take the one asked in time: the user did not give it.
    refused: Option<f32>,
    /// It was maximized before it was the column.
    maximized: bool,
    /// The project opened as the column: its window has the size of a new one, not one that the user gave it. None until a
    /// project is seen open.
    pub at_open: Option<bool>,
}

/// Where a window is on the desktop, its frame included when the system says it.
fn outer_of(facts: &WindowFacts) -> Rect {
    facts.outer.unwrap_or(facts.inner)
}

/// The part of the desktop that windows may use, on the screen that shows most of the window. Its corner would not do: that of
/// a maximized window is off the screen.
pub(crate) fn work_area(system: &WindowHost, facts: &WindowFacts) -> Option<Rect> {
    let scale = facts.scale?;
    let outer = outer_of(facts);
    let monitors = system.monitors();
    Some(monitor_of(&monitors, Rect::from_min_max(outer.min * scale, outer.max * scale))?.work_points_at(scale))
}

impl Ide {
    /// The detached tab where the user works, whose window has the focus or, from the column, had it last; none for the window of
    /// the project.
    pub(crate) fn working(&self) -> Option<&Opened> {
        self.focus.as_ref().or(self.opening.worked.as_ref().filter(|_| self.areas.is_column()))
    }

    /// Follows the tab where the user works; once its window closed, the one opened last.
    fn follow_worked(&mut self, view: &Published) {
        let worked = self.focus.as_ref().or(self.opening.worked.as_ref()).filter(|tab| view.is_tab_detached(tab)).cloned();
        self.opening.worked = worked.or_else(|| view.detached.last().and_then(Shown::tab));
    }

    /// Makes the window of the project the column, or whole again; `view` is what it shows, none on the start page alone. It
    /// depends on the mode and on the tabs alone: the user may give the column any width.
    pub(crate) fn follow_column(&mut self, ctx: &egui::Context, view: Option<&Published>) {
        if let Some(view) = view.filter(|view| view.folder.is_some()) {
            self.column.at_open.get_or_insert(view.in_windows);
        }
        if let Some(view) = view {
            self.follow_worked(view);
        }
        let no_tab = |view: &Published| view.opened.is_empty() && areas::centre(self.workspace.layout()) == [Pane::Centre];
        let on = view.is_some_and(|view| view.in_windows && no_tab(view));
        let system = WindowHost::of(ctx);
        let facts = system.facts(ViewportId::ROOT);
        // The first frames of the app may come before the system says where its window is, and a minimized window is nowhere:
        // the change waits.
        let facts = facts.filter(|facts| facts.state != WindowState::Minimized);
        // A run that only measures asks nothing of the system: the change waits for the run that shows, else the least size
        // would stay that of a whole window.
        if on != self.column.on
            && !measure::active(ctx)
            && let Some(facts) = &facts
        {
            self.column.on = on;
            (self.column.asked, self.column.refused) = (None, None);
            if on {
                self.make_column(&system, facts)
            } else {
                self.make_whole(&system, facts)
            }
            ctx.request_repaint();
        }
        if let (Some(asked), Some(facts)) = (&mut self.column.asked, &facts) {
            let now = outer_of(facts);
            let normal = facts.state == WindowState::Normal;
            let there = normal && (now.min - asked.outer.min).length() < THERE && (now.size() - asked.outer.size()).abs().max_elem() < THERE;
            if normal && !there {
                system.set_outer(ViewportId::ROOT, asked.outer);
            }
            if there || self.now > asked.until {
                self.column.refused = (!there).then(|| now.width());
                self.column.asked = None;
            }
            ctx.request_repaint();
        } else if let Some(facts) = facts.as_ref().filter(|facts| self.areas.is_column() && on && facts.state == WindowState::Normal) {
            // As the user leaves it.
            let width = outer_of(facts).width();
            let differs = |other: f32| (other - width).abs() >= 1.0;
            if self.column.refused.is_none_or(differs) && self.prefs.column.width.is_none_or(differs) {
                self.prefs.column.width = Some(width);
                self.prefs_changed = true;
            }
        }
        // Drawn as the column once it is narrow, and from then on whatever its width; not over the full screen, where the windows
        // of the functions float in this one.
        let full = facts.is_some_and(|facts| facts.state == WindowState::Fullscreen);
        self.areas.set_column(on && self.column.on && !full && (self.areas.is_column() || self.column.asked.is_none()));
    }

    /// At its place, as high as it is; maximized, at the left edge of its screen, over its whole height.
    fn make_column(&mut self, system: &WindowHost, facts: &WindowFacts) {
        let mut outer = outer_of(facts);
        // The width of a window that the user gave no size yet does not replace the one kept.
        let new = self.column.at_open.replace(false) == Some(true) && self.prefs.column.whole.is_some();
        self.column.maximized = matches!(facts.state, WindowState::Maximized | WindowState::Fullscreen);
        if self.column.maximized {
            if facts.state == WindowState::Fullscreen {
                system.act(ViewportId::ROOT, WindowAction::SetFullscreen(false));
            }
            system.act(ViewportId::ROOT, WindowAction::SetMaximized(false));
            outer = work_area(system, facts).unwrap_or(outer);
        } else if facts.state == WindowState::Normal && !new {
            self.prefs.column.whole = Some(outer.width());
            self.prefs_changed = true;
        }
        // The system keeps the least size that it was given: it is asked, whatever the size asked next.
        system.act(ViewportId::ROOT, WindowAction::SetMinInnerSize(LEAST_COLUMN));
        outer.max.x = outer.min.x + self.column_width();
        self.column.asked = Some(Asked { outer, until: self.now + TAKES_SIZE });
    }

    /// As wide as it was, or maximized as it was, where the column is, and on the screen.
    fn make_whole(&mut self, system: &WindowHost, facts: &WindowFacts) {
        let mut outer = outer_of(facts);
        outer.max.x = outer.min.x + self.whole_width();
        if let Some(work) = work_area(system, facts) {
            outer = keep_inside(outer, Rect::from_x_y_ranges(work.x_range(), outer.y_range()));
        }
        system.set_outer(ViewportId::ROOT, outer);
        system.act(ViewportId::ROOT, WindowAction::SetMinInnerSize(LEAST_SIZE));
        if std::mem::take(&mut self.column.maximized) {
            system.act(ViewportId::ROOT, WindowAction::SetMaximized(true));
        } else if facts.state == WindowState::Normal {
            self.column.asked = Some(Asked { outer, until: self.now + TAKES_SIZE });
        }
    }

    fn column_width(&self) -> f32 {
        self.prefs.column.width.filter(|width| width.is_finite()).unwrap_or(NARROW).max(LEAST_COLUMN.x)
    }

    fn whole_width(&self) -> f32 {
        self.prefs.column.whole.filter(|width| width.is_finite()).unwrap_or(WHOLE).max(LEAST_SIZE.x)
    }

    /// Where the first window of a function opens, in the window of the project: beside the column, in the room that it leaves.
    pub(crate) fn beside_the_column(&self, ctx: &egui::Context) -> Rect {
        const GAP: f32 = 8.0;
        let now = ctx.content_rect();
        let whole = if self.areas.is_column() { self.whole_width() } else { now.width() };
        let left = self.column_width() + GAP;
        Rect::from_min_size(pos2(left, 0.0), vec2((whole - left).max(LEAST_SIZE.x), now.height().max(LEAST_SIZE.y)))
    }

    /// The layout of the column, for its dock; none in a whole window.
    pub(crate) fn column_layout(&self, zones: &Zones) -> Option<Arc<Workspace<Pane>>> {
        let bottom = (!self.areas.is_folded(Area::Bottom)).then(|| self.prefs.column.bottom.unwrap_or(BOTTOM));
        self.areas.is_column().then(|| Arc::new(Workspace::new(zones.column(bottom, |view| self.areas.keeps(view)))))
    }

    /// Does what the gestures on the dock of the column asked: its layout is made again at each frame, from the areas.
    pub(crate) fn act_on_column(&mut self, column: &Workspace<Pane>, zones: &Zones, actions: Vec<Action<Pane>>) {
        for action in actions {
            let workspace = Arc::make_mut(&mut self.workspace);
            match &action {
                Action::Activate { panel, .. } => self.prefs_changed |= self.areas.show(workspace, panel),
                Action::Move { panel, anchor, .. } => {
                    if let Some(area) = zones.area_of(anchor).filter(|area| zones.area_of(panel) != Some(*area)) {
                        self.prefs_changed |= self.areas.move_to(workspace, panel, area);
                    }
                }
                _ => {
                    let mut column = column.clone();
                    let _ = column.apply(action, false, areas::BY_COMMAND);
                    if let Some(Node::Split { size: SplitSize::FixedSecond(height), .. }) = &column.layout().root {
                        self.prefs_changed |= self.prefs.column.bottom.replace(*height) != Some(*height);
                    }
                }
            }
        }
    }

    /// The status bar of the column: how many windows are open and, where it has the room and no message needs it, the file of
    /// the function where the user works; then where its run would go.
    pub(crate) fn column_status(&self, ui: &egui::Ui, view: &Published) -> (Vec<Segment>, Middle, Vec<Segment>) {
        let windows = match view.detached.len() {
            1 => "1 window".to_owned(),
            many => format!("{many} windows"),
        };
        let mut left = vec![Segment::new(windows).hover("The windows of functions and types that are open")];
        let target = self.target(view);
        let middle = Middle { gestures: None, ..self.middle(target.function.as_deref(), None) };
        let right: Vec<Segment> = self.run_segment(view, target).into_iter().collect();
        if let Some(file) = self.file_segment(view, target).filter(|_| middle.message.is_none()) {
            let all = left.iter().chain([&file]).chain(&right);
            if kit_shell::status::width(ui, all) <= ui.available_width() {
                left.push(file);
            }
        }
        (left, middle, right)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use craft_behavior::dock::Action;
    use craft_ui_contract::runtime::measure;
    use egui::{RawInput, Rect, ViewportId, pos2, vec2};
    use labcraft_engine::view::Published;

    use crate::areas;
    use crate::{Ide, Pane, Prefs};

    /// ide.md 9: the column can be narrowed to its least size. A run that only measures asks nothing of the system, that
    /// size included: it leaves the column to the run that shows.
    #[test]
    fn a_run_that_only_measures_does_not_make_the_column() {
        let ctx = egui::Context::default();
        let system = Arc::new(craft_window::system::NoWindows);
        let spec = craft_ui_contract::InstallSpec::new(craft_host::target::ShellInfo::default(), system);
        assert!(craft_ui_contract::runtime::install(&ctx, spec).is_ok());
        let mut ide = Ide::new(&ctx, Prefs::default());
        // A window with no tab, as that of a project while every function has its window.
        let _ = ide.dock_apply(Action::close(Pane::Start));
        assert_eq!(areas::centre(ide.workspace.layout()), [Pane::Centre]);
        let view = Published { in_windows: true, ..Published::default() };
        let mut input = RawInput::default();
        let window = input.viewports.entry(ViewportId::ROOT).or_default();
        let place = Rect::from_min_size(pos2(0.0, 0.0), vec2(1400.0, 860.0));
        (window.inner_rect, window.outer_rect, window.native_pixels_per_point) = (Some(place), Some(place), Some(1.0));
        ctx.run_ui(input.clone(), |_| {}).textures_delta.clear();
        ctx.run_ui(input.clone(), |ui| measure::run(ui.ctx(), || ide.follow_column(ui.ctx(), Some(&view)))).textures_delta.clear();
        assert!(!ide.column.on);
        ctx.run_ui(input, |ui| ide.follow_column(ui.ctx(), Some(&view))).textures_delta.clear();
        assert!(ide.column.on);
    }
}
