//! The entries that the window ships as data (ide.md 6): the workspaces, the entries to come with their cards, and the
//! commands of the command palette, made from the registry of `engine` and the actions of the window.

use craft_keymap::{CommandRef, Keymap};
use kit_shell::Planned;
use kit_shell::palette::{Entry, Param, State};
use kit_shell::start;
use kit_shell::workspaces::{Availability, Workspace};
use labcraft_engine::registry;
use serde_json::Value;

use crate::keys::{self, Offers};
use crate::table;

/// The repository of LabCraft, which the About card links to.
pub const REPOSITORY: &str = "https://github.com/corail-labs/labcraft";

/// The roadmap, where the milestones to come are said, with no date.
pub const ROADMAP: &str = "https://github.com/corail-labs/labcraft/blob/main/docs/roadmap.md";

/// The folder of the examples, built into the app.
pub const EXAMPLES_FOLDER: &str = "examples";

/// The file, from the root of a project, that says it is a copy of the examples, whose runs go each on the bench of its
/// example until the user chooses one, and what it holds. `.labcraft/` is no part of what the user shares: git ignores it.
pub const EXAMPLES_MARK: (&str, &str) =
    (".labcraft/examples", "A copy of the examples of LabCraft: each runs on its own simulated bench until you choose one in Run.\n");

/// A link of the examples of the start page (ide.md 10): a folder built into the app, which it opens whole.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Folder {
    pub name: &'static str,
    /// What it is, in one sentence.
    pub line: &'static str,
    /// [`EXAMPLES_FOLDER`] or `docs/rfc`.
    pub folder: &'static str,
    /// The examples to run in it, the first of which it opens on; none, it opens on its first function.
    pub holds: &'static [Example],
}

/// An example to run with F5 (ide.md 10).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Example {
    pub name: &'static str,
    pub level: Level,
    /// What it does, in one sentence, beside what its level says.
    pub line: &'static str,
    /// The file of the function to run, from the folder of the examples, with `/`.
    pub file: &'static str,
    /// The simulation file its runs go on, as `project.describe` names it; none for a program with no instrument.
    pub simulation: Option<&'static str>,
}

/// How far an example goes (ide.md 10), from the simplest: the start page lists the examples by level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    FirstSteps,
    OneInstrument,
    WholeBench,
    RealDevices,
}

impl Level {
    /// Its name, and what it needs.
    fn said(self) -> (&'static str, &'static str) {
        match self {
            Level::FirstSteps => ("First steps", "no instrument"),
            Level::OneInstrument => ("One instrument", "simulated"),
            Level::WholeBench => ("A whole bench", "simulated"),
            Level::RealDevices => ("Real devices", "or simulated ones"),
        }
    }
}

impl Example {
    /// The function to run, as the project names it.
    pub fn function(&self) -> Option<String> {
        crate::function_of_file(self.file)
    }
}

/// The links of the start page, in its order.
pub const FOLDERS: &[Folder] = &[
    Folder {
        name: "The examples",
        line: "Seven examples, from a computation to a whole bench, and the functions that they use",
        folder: EXAMPLES_FOLDER,
        holds: EXAMPLES,
    },
    Folder { name: "The programs of the RFCs", line: "The programs that the RFCs of the language give", folder: "docs/rfc", holds: &[] },
];

/// The examples, from the simplest: the start page lists them, the window runs each on the bench this table says
/// ([`simulation_of`]), and the test that runs them reads the same one.
pub const EXAMPLES: &[Example] = &[
    Example { name: "projectile", level: Level::FirstSteps, line: "Computes the flight of a ball", file: "projectile.lcf", simulation: None },
    Example {
        name: "read_voltage",
        level: Level::OneInstrument,
        line: "Reads the voltage of a multimeter",
        file: "read_voltage.lcf",
        simulation: Some("<labcraft>/visa/sim/dmm-230V.toml"),
    },
    Example {
        name: "check_voltage",
        level: Level::OneInstrument,
        line: "Checks the voltage of a multimeter against its limits",
        file: "check_voltage.lcf",
        simulation: Some("<labcraft>/visa/sim/dmm-230V.toml"),
    },
    Example {
        name: "two_benches",
        level: Level::WholeBench,
        line: "Measures with two multimeters at the same time",
        file: "two_benches.lcf",
        simulation: Some("<labcraft>/visa/sim/two-dmm.toml"),
    },
    Example {
        name: "soak_bench",
        level: Level::WholeBench,
        line: "Watches the current of a power supply on a front panel, until its Stop",
        file: "soak_bench/soak_bench.lcf",
        simulation: Some("soak_bench/supply.toml"),
    },
    Example {
        name: "run_station",
        level: Level::WholeBench,
        line: "Tests a product step by step: a multimeter, a power supply and relays",
        file: "run_station.lcf",
        simulation: Some("<labcraft>/visa/sim/bench.toml"),
    },
    Example {
        name: "first_bench",
        level: Level::RealDevices,
        line: "Reads a Modbus server and a power supply on a serial port",
        file: "first_bench.lcf",
        simulation: Some("first_bench.toml"),
    },
];

/// The simulation file that the runs of `function` go on in a copy of the examples.
pub fn simulation_of(function: &str) -> Option<&'static str> {
    EXAMPLES.iter().find(|example| example.function().as_deref() == Some(function))?.simulation
}

/// [`FOLDERS`], as the start page shows them; `in_memory`, on the web, where nothing is copied and nothing runs.
pub fn folders(in_memory: bool) -> Vec<start::Example> {
    let opened = if in_memory { "opened in this page, in memory" } else { "copied into your documents" };
    let ready = if in_memory { "" } else { ", ready to run" };
    let shown = |folder: &Folder| start::Example {
        name: folder.name.to_owned(),
        line: format!("{}, {opened}", folder.line),
        note: if folder.holds.is_empty() { String::new() } else { format!("one project, {opened}{ready}") },
        levels: folder.holds.chunk_by(|one, next| one.level == next.level).filter_map(level).collect(),
    };
    FOLDERS.iter().map(shown).collect()
}

/// Examples of one level, as the start page lists them.
fn level(examples: &[Example]) -> Option<start::Level> {
    let (name, line) = examples.first()?.level.said();
    let holds = examples.iter().map(|held| start::Held { name: held.name.to_owned(), line: held.line.to_owned() }).collect();
    Some(start::Level { name: name.to_owned(), line: line.to_owned(), holds })
}

/// The workspaces of ide.md 6.
pub fn workspaces() -> Vec<Workspace> {
    let planned = |milestone: &str| Availability::Planned { milestone: milestone.to_owned(), link: Some(ROADMAP.to_owned()) };
    vec![
        Workspace {
            id: "edit".to_owned(),
            label: "Edit".to_owned(),
            line: "Draw, wire and run functions; text and block side by side".to_owned(),
            state: Availability::Available,
        },
        Workspace {
            id: "panel".to_owned(),
            label: "Panel".to_owned(),
            line: "The front panel: controls and indicators of a function, beside its diagram".to_owned(),
            state: Availability::Available,
        },
        Workspace {
            id: "debug".to_owned(),
            label: "Debug".to_owned(),
            line: "Probes, breakpoints, step by step on the diagram".to_owned(),
            state: planned("M5"),
        },
        Workspace {
            id: "build".to_owned(),
            label: "Build".to_owned(),
            line: "A standalone executable, a library with a C ABI, a .NET facade".to_owned(),
            state: planned("M6"),
        },
    ]
}

/// The card of an entry of the window to come, by its id.
pub fn planned(id: &str) -> Option<Planned> {
    let row = table::row_of(id)?;
    let (milestone, link) = row.planned?;
    Some(Planned { label: row.name.to_owned(), line: row.says.to_owned(), milestone: milestone.to_owned(), link: Some(link.to_owned()) })
}

/// Why `project.download` does not run in a window whose project is on the disk: only a project held in memory, as on
/// the web, is downloaded (ide.md 12).
pub const DOWNLOAD_ON_DISK: &str = "web page only: here the files are on the disk";

/// Why a function has no window of its own here (ide.md 9): the web page is one window of the browser, and Wayland does not say
/// where windows are.
pub const NO_WINDOWS: &str = "Every function in its window: not here, on a web page or on a desktop that does not place windows";

/// Why a window is not docked while every function has its window (ide.md 9).
pub const DOCKED_BY_THE_MODE: &str = "Every function has its window: turn that off, and each is a tab again";

/// The commands of the command palette: every command of the registry, and the rows of the table (`crate::table`) that are
/// not one of them, each with its name, its key and its sentence. Without a project, only what opens one can run. Those that
/// the window does not have are left out ([`Offers::has`]), and so are the commands about the agents where it shows nothing
/// of AI (ide.md 8). With the project on the disk, `project.download` does not run ([`DOWNLOAD_ON_DISK`]).
pub fn palette_entries(keymap: &Keymap, project: bool, offers: &Offers) -> Vec<Entry> {
    const NO_PROJECT: &str = "Open a project first";
    let opens = |id: &str| matches!(id, "project.new" | "project.open");
    let named = |command: &CommandRef, (name, says): (&str, &str), state: State| Entry {
        key: keys::key_of(keymap, command),
        says: says.to_owned(),
        state,
        ..Entry::new(command.id.as_str(), name)
    };
    let mut entries = Vec::new();
    // The window's own first: of two commands of one name (`Arrange`), Enter runs the one that acts on what is shown.
    let listed =
        |row: &&table::Row| row.in_palette && offers.has(&row.command) && (row.params().is_some() || registry::command(&row.command.id).is_none());
    for row in table::rows().iter().filter(listed) {
        let id = row.command.id.as_str();
        let of_a_project =
            row.params().is_some() || matches!(id, keys::FIT | keys::ZOOM_ACTUAL | keys::VALUES | keys::OPEN_TRACE | keys::RUN | keys::STOP);
        let state = if let Some(planned) = planned(id) {
            State::Planned(planned)
        } else if !project && of_a_project {
            State::Disabled(NO_PROJECT.to_owned())
        } else if id == keys::FUNCTIONS_IN_WINDOWS && !offers.windows {
            State::Disabled(NO_WINDOWS.to_owned())
        } else if id == "view.set_view" && !offers.tab_shown {
            State::Disabled("Open a function or a type first".to_owned())
        } else if let Some(why) = labcraft_engine::runs::not_enabled_here().filter(|_| matches!(id, keys::RUN | keys::STOP)) {
            State::Disabled(why.to_owned())
        } else {
            State::Enabled
        };
        entries.push(Entry { given: row.params().cloned().unwrap_or_default(), ..named(&row.command, (row.name, row.says), state) });
    }
    for command in registry::commands().iter().filter(|command| offers.agents || !command.id.starts_with("agents.")) {
        let on_disk = command.id == keys::DOWNLOAD && !offers.in_memory;
        let state = match command.planned {
            Some(planned) => State::Planned(Planned {
                label: command.label.to_owned(),
                line: command.summary.to_owned(),
                milestone: planned.to_owned(),
                link: Some(ROADMAP.to_owned()),
            }),
            None if on_disk => State::Disabled(DOWNLOAD_ON_DISK.to_owned()),
            None if !project && !opens(command.id) => State::Disabled(NO_PROJECT.to_owned()),
            None if offers.in_windows && matches!(command.id, "view.dock" | "view.dock_all") => State::Disabled(DOCKED_BY_THE_MODE.to_owned()),
            None => State::Enabled,
        };
        let params = command
            .params
            .properties
            .iter()
            .map(|(name, schema)| Param {
                name: (*name).to_owned(),
                required: command.params.required.contains(name),
                text: schema.get("type").and_then(Value::as_str) == Some("string"),
            })
            .collect();
        let said = table::row_of(command.id).map_or((command.label, command.summary), |row| (row.name, row.says));
        entries.push(Entry { params, ..named(&CommandRef::new(command.id), said, state) });
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    const DESKTOP: Offers = Offers {
        agents: true,
        in_memory: false,
        windows: true,
        in_windows: false,
        hardware: true,
        updates: true,
        tab_shown: true,
        type_shown: false,
    };

    #[test]
    fn every_command_of_the_registry_is_in_the_palette_once() {
        let keymap = keys::keymap(craft_keymap::Platform::Windows);
        let entries = palette_entries(&keymap, true, &DESKTOP);
        for command in registry::commands() {
            assert_eq!(entries.iter().filter(|entry| entry.id == command.id && entry.given.is_empty()).count(), 1, "{}", command.id);
        }
        let undo = entries.iter().find(|entry| entry.id == "history.undo").unwrap();
        assert_eq!(undo.key.as_deref(), Some("Ctrl+Z"));
    }

    /// #929: a view, an area and a view of the tab are in the palette by their name, with their key, each once.
    #[test]
    fn the_views_and_the_areas_are_in_the_palette_by_their_name() {
        let keymap = keys::keymap(craft_keymap::Platform::Windows);
        let entries = palette_entries(&keymap, true, &DESKTOP);
        let of = |name: &str, id: &str| {
            let found: Vec<&Entry> = entries.iter().filter(|entry| entry.label == name && entry.id == id).collect();
            assert_eq!(found.len(), 1, "{name}");
            (Value::Object(found[0].given.clone()), found[0].key.clone())
        };
        let shown = |panel: &str| serde_json::json!({ "panel": panel, "on": true });
        assert_eq!(of("Problems", "view.toggle_panel"), (shown("problems"), Some("Ctrl+Shift+M".to_owned())));
        assert_eq!(of("Palette", "view.toggle_panel"), (shown("palette"), None));
        assert_eq!(of("Left area", "view.toggle_area"), (serde_json::json!({ "area": "left" }), Some("Ctrl+B".to_owned())));
        of("Text beside the diagram", "view.set_view");
        assert!(!entries.iter().any(|entry| entry.label == "Type"), "the tab of a function has no form");
        let of_a_type = palette_entries(&keymap, true, &Offers { type_shown: true, ..DESKTOP });
        assert!(of_a_type.iter().any(|entry| entry.label == "Type") && !of_a_type.iter().any(|entry| entry.label == "Diagram"));
    }

    /// ide.md 5: with no tab open, a view of a tab is greyed, and says why.
    #[test]
    fn without_a_tab_its_views_are_greyed() {
        let keymap = keys::keymap(craft_keymap::Platform::Windows);
        let text = |offers: &Offers| palette_entries(&keymap, true, offers).into_iter().find(|entry| entry.label == "Text").map(|entry| entry.state);
        assert_eq!(text(&DESKTOP), Some(State::Enabled));
        assert!(matches!(text(&Offers { tab_shown: false, ..DESKTOP }), Some(State::Disabled(_))));
    }

    /// `Arrange` names the command of the canvas and that of the session, which asks for its parameters: the first comes first.
    #[test]
    fn of_two_commands_of_one_name_the_one_of_the_window_comes_first() {
        let entries = palette_entries(&keys::keymap(craft_keymap::Platform::Windows), true, &DESKTOP);
        let ids: Vec<&str> = entries.iter().filter(|entry| entry.label == "Arrange").map(|entry| entry.id.as_str()).collect();
        assert_eq!(ids, [keys::ARRANGE, "layout.arrange"]);
        let run = entries.iter().find(|entry| entry.label == "Run").map(|entry| entry.id.as_str());
        assert_eq!(run, Some(keys::RUN), "the command before the view of the same name");
    }

    #[test]
    fn without_a_project_only_what_opens_one_runs() {
        let keymap = keys::keymap(craft_keymap::Platform::Windows);
        let entries = palette_entries(&keymap, false, &DESKTOP);
        let state = |id: &str| entries.iter().find(|entry| entry.id == id).map(|entry| entry.state.clone()).unwrap();
        assert_eq!(state("project.open"), State::Enabled);
        assert!(matches!(state("file.read"), State::Disabled(_)));
        assert_eq!(state(keys::CONNECT_AGENT), State::Enabled);
        let without_ai = palette_entries(&keymap, true, &Offers { agents: false, ..DESKTOP });
        assert!(without_ai.iter().all(|entry| !entry.id.starts_with("agents.") && entry.id != keys::CONNECT_AGENT));
    }

    /// `Download` runs where the project is in memory, as on the web; on the disk, it says why not (ide.md 12).
    #[test]
    fn download_runs_on_a_project_in_memory_only() {
        let keymap = keys::keymap(craft_keymap::Platform::Windows);
        let download = |project: bool, in_memory: bool| {
            palette_entries(&keymap, project, &Offers { in_memory, ..DESKTOP })
                .into_iter()
                .find(|entry| entry.id == keys::DOWNLOAD)
                .map(|entry| entry.state)
        };
        assert_eq!(download(true, true), Some(State::Enabled));
        assert_eq!(download(false, true), Some(State::Disabled("Open a project first".to_owned())));
        assert_eq!(download(true, false), Some(State::Disabled(DOWNLOAD_ON_DISK.to_owned())));
    }

    #[test]
    fn a_planned_workspace_has_its_card() {
        let workspaces = workspaces();
        assert!(workspaces.iter().find(|workspace| workspace.id == "edit").unwrap().planned().is_none());
        assert_eq!(workspaces.iter().find(|workspace| workspace.id == "debug").unwrap().planned().unwrap().milestone, "M5");
    }
}
