//! What a detached window of the system has of its own (ide.md 9): its status bar, and what the user asked for in it, which runs
//! once the windows are drawn and whose refusal is said there.

use craft_host::target::WindowState;
use craft_keymap::CommandRef;
use craft_ui_contract::runtime::windows::{WindowAction, WindowHost};
use kit_shell::palette::Chosen;
use labcraft_engine::view::{Opened, Published};

use crate::messages::Kind;
use crate::{Content, Host, Ide, Outward, panels, project};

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
    pub(crate) fn say_about(&mut self, function: &str, why: impl Into<String>) {
        self.messages.say_in(Some(Opened::Function(function.to_owned())), Kind::Refusal, why);
    }

    /// Runs what the user asked for in a window: what is refused is said there.
    pub(crate) fn run_wanted(&mut self, wanted: Wanted, host: &dyn Host, view: &Published, outward: &mut Vec<Outward>) {
        let Wanted { tab, commands, chosen, asked } = wanted;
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
    /// The name of the project, that of its folder, as `Project` gives it to its root.
    pub(crate) fn project_name(&self) -> Option<String> {
        self.project.as_deref().map(|project| project::root_of(Some(project), ".").0)
    }
}

/// Brings the window of the project to the front, with the focus.
pub(crate) fn bring_project(ctx: &egui::Context) {
    let host = WindowHost::of(ctx);
    let root = egui::ViewportId::ROOT;
    if host.facts(root).is_some_and(|facts| facts.state == WindowState::Minimized) {
        host.act(root, WindowAction::Restore);
    }
    host.act(root, WindowAction::Focus);
}
