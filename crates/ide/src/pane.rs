//! The panes of the dock (ide.md 2 and 4): the panels, which are its views, the tab of each function, and the start page
//! as a tab. Where they are is the layout of the user (`craft-ui` docking; the areas, [`crate::areas`]), kept in the
//! settings of the user, never the project's; which functions have a tab is the state of the session, so the tabs of
//! functions are never saved with the layout.

use craft_behavior::dock::{Floating, Layout, Node};
use kit_i18n::{Said, en, says};
use labcraft_engine::view::Opened;
use serde::{Deserialize, Serialize};

/// A pane of the dock.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, craft_ui_contract::contract::PlainData)]
pub enum Pane {
    Project,
    Palette,
    /// The four to come (ide.md 6): what each shows is in `crate::planned`.
    Search,
    Build,
    Debug,
    Agent,
    Inspector,
    Problems,
    Run,
    /// The lines that the run of the function shown writes with `console.write_line`.
    Console,
    /// The start page, as a tab, opened by the house of the top bar; it gives way to the first function opened there.
    Start,
    /// The centre with no tab: it says how to open a function (ide.md 2). Alone in its group, drawn with no strip, and never
    /// saved.
    Centre,
    /// The tab of a function.
    Function(String),
    /// The tab of a type, by its file (`Step.lct`), in the view `Type` or `Text` (ide.md 3).
    Type(String),
    /// The tab of a library, by its manifest (`meas/labcraft.toml`), there or not, in the view `Page` or `Text` (ide.md 3).
    Library(String),
}

/// The views, which `View` shows and folds (`view.toggle_panel`), by the names of commands.md 6.7. Those of an area are in its
/// order in the layout of ide.md 2. The title is in English.
pub const PANELS: &[(Pane, &str, &str)] = &[
    (Pane::Project, "project", en!("Project")),
    (Pane::Palette, "palette", en!("Palette")),
    (Pane::Search, "search", en!("Search")),
    (Pane::Build, "build", en!("Build")),
    (Pane::Inspector, "inspector", en!("Inspector")),
    (Pane::Agent, "agent", en!("Agent")),
    (Pane::Problems, "problems", en!("Problems")),
    (Pane::Run, "run", en!("Run")),
    (Pane::Console, "console", en!("Console")),
    (Pane::Debug, "debug", en!("Debug")),
];

impl Pane {
    /// The panel of this name of `view.toggle_panel`.
    pub fn panel(name: &str) -> Option<Pane> {
        PANELS.iter().find(|(_, id, _)| *id == name).map(|(pane, _, _)| pane.clone())
    }

    /// The name of a view in the commands: none for another pane.
    pub fn panel_name(&self) -> Option<&'static str> {
        PANELS.iter().find(|(pane, _, _)| pane == self).map(|(_, name, _)| *name)
    }

    pub fn title(&self) -> String {
        self.said_title().to_string()
    }

    /// [`Pane::title`] as a sentence kept takes it.
    pub fn said_title(&self) -> Said {
        match self {
            Pane::Start => says!("Start"),
            Pane::Centre => says!("No tab open"),
            Pane::Function(function) => Said::as_it_is(function.clone()),
            Pane::Type(file) => Said::as_it_is(crate::search::type_of_file(file)),
            // The last name of its folder; that of a library opened alone is in its manifest ([`Pane::title_in`]).
            Pane::Library(file) => {
                let folder = file.rsplit_once('/').map_or(file.as_str(), |(folder, _)| folder);
                Said::as_it_is(folder.rsplit('/').next().unwrap_or(folder).to_owned())
            }
            panel => {
                let title = PANELS.iter().find(|(pane, _, _)| pane == panel).map_or("", |(_, _, title)| *title);
                Said::kept_english(title)
            }
        }
    }

    /// [`Pane::title`], a library by its own name.
    pub fn title_in(&self, view: &labcraft_engine::view::Published) -> String {
        match self {
            Pane::Library(file) => view.library_of(file).map_or_else(|| self.title(), |listed| listed.name.clone()),
            _ => self.title(),
        }
    }

    pub fn function(&self) -> Option<&str> {
        match self {
            Pane::Function(function) => Some(function),
            _ => None,
        }
    }

    /// The pane of a tab of the session.
    pub fn of(tab: &Opened) -> Pane {
        match tab {
            Opened::Function(function) => Pane::Function(function.clone()),
            Opened::Type(file) => Pane::Type(file.clone()),
            Opened::Library(file) => Pane::Library(file.clone()),
        }
    }

    /// The tab of the session that this pane shows: none for a panel or the start page.
    pub fn tab(&self) -> Option<Opened> {
        match self {
            Pane::Function(function) => Some(Opened::Function(function.clone())),
            Pane::Type(file) => Some(Opened::Type(file.clone())),
            Pane::Library(file) => Some(Opened::Library(file.clone())),
            _ => None,
        }
    }

    /// Whether the pane is the tab of this tab of the session.
    pub fn is(&self, tab: &Opened) -> bool {
        match (self, tab) {
            (Pane::Function(pane), Opened::Function(function)) => pane == function,
            (Pane::Type(pane), Opened::Type(file)) | (Pane::Library(pane), Opened::Library(file)) => pane == file,
            _ => false,
        }
    }

    /// Whether the pane belongs to the centre of the window, not to its areas (ide.md 2): a tab, or the empty centre.
    pub fn is_centre(&self) -> bool {
        self.is_tab() || matches!(self, Pane::Start | Pane::Centre)
    }

    /// Whether the pane is the tab of a file, a function, a type or a library, which the session holds.
    pub fn is_tab(&self) -> bool {
        matches!(self, Pane::Function(_) | Pane::Type(_) | Pane::Library(_))
    }
}

/// The names of the views in the commands, for a message.
pub(crate) fn names() -> String {
    PANELS.iter().map(|(_, name, _)| *name).collect::<Vec<_>>().join(", ")
}

/// The groups of tabs of the split tree, in the order they read: the panes of each, in their order, and the pane it shows.
/// The tabs of the functions are among them; a pane docked in a column of a side is not.
pub fn groups(layout: &Layout<Pane>) -> Vec<(Vec<Pane>, Option<Pane>)> {
    let mut groups = Vec::new();
    let mut visit: Vec<&Node<Pane>> = layout.root.iter().collect();
    while let Some(node) = visit.pop() {
        match node {
            Node::Split { first, second, .. } => {
                visit.push(second);
                visit.push(first);
            }
            Node::Tabs { panels, active, .. } => groups.push((panels.clone(), panels.get(*active).cloned())),
            _ => {}
        }
    }
    groups
}

/// The panes in a floating window of the layout.
pub fn floating(layout: &Layout<Pane>) -> Vec<Pane> {
    layout.floating.iter().flat_map(|window| window.panels().cloned().collect::<Vec<_>>()).collect()
}

/// The floating window that holds the pane: for the tab of a function, its detached window.
pub fn floating_window<'a>(layout: &'a Layout<Pane>, pane: &Pane) -> Option<&'a Floating<Pane>> {
    layout.floating.iter().find(|window| window.contains(pane))
}

/// Whether a floating window shows only its title: its column folded to icons, or every group of it to its tab strip.
pub fn is_minimized(window: &Floating<Pane>) -> bool {
    window.column.iconic || (!window.column.groups.is_empty() && window.column.groups.iter().all(|group| group.minimized))
}

/// Whether the pane is in a floating window: for the tab of a function, a detached window.
pub fn is_floating(layout: &Layout<Pane>, pane: &Pane) -> bool {
    floating_window(layout, pane).is_some()
}
