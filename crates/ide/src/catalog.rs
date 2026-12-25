//! The entries that the window ships as data (ide.md 6): the workspaces, the entries to come with their cards, and the
//! commands of the command palette, made from the registry of `engine` and the actions of the window.

use craft_keymap::{CommandRef, Keymap};
use kit_shell::Planned;
use kit_shell::palette::{Entry, Param, State};
use kit_shell::start;
use kit_shell::workspaces::{Availability, Workspace};
use labcraft_engine::registry;
use serde_json::Value;

use crate::keys;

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
    /// What it does, in one sentence.
    pub line: &'static str,
    /// The file of the function to run, from the folder of the examples, with `/`.
    pub file: &'static str,
    /// The simulation file its runs go on, as `project.describe` names it; none for a program with no instrument.
    pub simulation: Option<&'static str>,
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
    Example { name: "projectile", line: "Computes the flight of a ball, with no instrument", file: "projectile.lcf", simulation: None },
    Example {
        name: "read_voltage",
        line: "Reads the voltage of a simulated multimeter",
        file: "read_voltage.lcf",
        simulation: Some("<labcraft>/visa/sim/dmm-230V.toml"),
    },
    Example {
        name: "check_voltage",
        line: "Reads the voltage of a simulated multimeter and checks it against its limits",
        file: "check_voltage.lcf",
        simulation: Some("<labcraft>/visa/sim/dmm-230V.toml"),
    },
    Example {
        name: "two_benches",
        line: "Measures with two simulated multimeters at the same time",
        file: "two_benches.lcf",
        simulation: Some("<labcraft>/visa/sim/two-dmm.toml"),
    },
    Example {
        name: "soak_bench",
        line: "Watches the current of a simulated power supply on a front panel, until its Stop",
        file: "soak_bench/soak_bench.lcf",
        simulation: Some("soak_bench/supply.toml"),
    },
    Example {
        name: "run_station",
        line: "Tests a product step by step on a simulated bench: a multimeter, a power supply and relays",
        file: "run_station.lcf",
        simulation: Some("<labcraft>/visa/sim/bench.toml"),
    },
    Example {
        name: "first_bench",
        line: "Reads a Modbus server and a power supply on a serial port, simulated here, and written for real ones",
        file: "first_bench.lcf",
        simulation: Some("first_bench.toml"),
    },
];

/// The simulation file that the runs of `function` go on in a copy of the examples.
pub fn simulation_of(function: &str) -> Option<&'static str> {
    EXAMPLES.iter().find(|example| example.function().as_deref() == Some(function))?.simulation
}

/// [`FOLDERS`], as the start page shows them; `in_memory`, on the web, where nothing is copied.
pub fn folders(in_memory: bool) -> Vec<start::Example> {
    let opened = if in_memory { "opened in this page, in memory" } else { "copied into a folder you choose" };
    let shown = |folder: &Folder| start::Example {
        name: folder.name.to_owned(),
        line: format!("{}, {opened}", folder.line),
        note: format!("One project, {opened}. It holds:"),
        holds: folder.holds.iter().map(|held| start::Held { name: held.name.to_owned(), line: held.line.to_owned() }).collect(),
    };
    FOLDERS.iter().map(shown).collect()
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
    let card = |label: &str, line: &str, milestone: &str, link: String| Planned {
        label: label.to_owned(),
        line: line.to_owned(),
        milestone: milestone.to_owned(),
        link: Some(link),
    };
    match id {
        keys::PLANNED_DETACHED_MODE => Some(card(
            "Every function in its window",
            "A mode where each function opens in a window of its own, the new ones too",
            "#472",
            "https://github.com/corail-labs/labcraft/issues/472".to_owned(),
        )),
        keys::PLANNED_PAUSE => Some(card("Pause", "Pausing a run between two nodes, and going on", "M5", ROADMAP.to_owned())),
        keys::PLANNED_BREAKPOINT => {
            Some(card("Breakpoint", "A breakpoint on a node: the run pauses before it, step by step from there", "M5", ROADMAP.to_owned()))
        }
        keys::PLANNED_WATCH => Some(card("Watch", "Watching a value on a wire while the function runs", "M5", ROADMAP.to_owned())),
        keys::PLANNED_BUILD => {
            Some(card("Build", "A standalone executable, a library with a C ABI or a .NET facade, from the project", "M6", ROADMAP.to_owned()))
        }
        _ => None,
    }
}

/// Why `project.download` does not run in a window whose project is on the disk: only a project held in memory, as on
/// the web, is downloaded (ide.md 12).
pub const DOWNLOAD_ON_DISK: &str = "web page only: here the files are on the disk";

/// The commands of the command palette: every command of the registry, then the actions of the window, with their
/// keys. Without a project, only what opens one can run. Without `agents`, where the window shows nothing of AI (ide.md
/// 8), the commands about the agents are not there. Without `in_memory`, `project.download` does not run
/// ([`DOWNLOAD_ON_DISK`]). Without `hardware`, where the host gives no native library (the web), Real hardware is not
/// there (io.md 9).
pub fn palette_entries(keymap: &Keymap, project: bool, agents: bool, in_memory: bool, hardware: bool, updates: bool) -> Vec<Entry> {
    let key = |id: &str| keys::key_of(keymap, &CommandRef::new(id));
    let opens = |id: &str| matches!(id, "project.new" | "project.open");
    let mut entries = Vec::new();
    for command in registry::commands().iter().filter(|command| agents || !command.id.starts_with("agents.")) {
        let on_disk = command.id == keys::DOWNLOAD && !in_memory;
        let state = match command.planned {
            Some(planned) => State::Planned(Planned {
                label: command.label.to_owned(),
                line: command.summary.to_owned(),
                milestone: planned.to_owned(),
                link: Some(ROADMAP.to_owned()),
            }),
            None if on_disk => State::Disabled(DOWNLOAD_ON_DISK.to_owned()),
            None if !project && !opens(command.id) => State::Disabled("Open a project first".to_owned()),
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
        entries.push(Entry { id: command.id.to_owned(), label: command.label.to_owned(), key: key(command.id), state, params });
    }
    for (id, label) in keys::WINDOW_ACTIONS.iter().filter(|(id, _)| {
        (agents || *id != keys::CONNECT_AGENT) && (hardware || *id != keys::REAL_HARDWARE) && (updates || *id != keys::CHECK_UPDATES)
    }) {
        let state = if !project && matches!(*id, keys::FIT | keys::ZOOM_ACTUAL | keys::VALUES | keys::OPEN_TRACE | keys::RUN | keys::STOP) {
            State::Disabled("Open a project first".to_owned())
        } else if let Some(why) = labcraft_engine::runs::not_enabled_here().filter(|_| matches!(*id, keys::RUN | keys::STOP)) {
            State::Disabled(why.to_owned())
        } else {
            State::Enabled
        };
        entries.push(Entry { id: (*id).to_owned(), label: (*label).to_owned(), key: key(id), state, params: Vec::new() });
    }
    for id in [keys::PLANNED_PAUSE, keys::PLANNED_BREAKPOINT, keys::PLANNED_WATCH, keys::PLANNED_BUILD, keys::PLANNED_DETACHED_MODE] {
        if let Some(planned) = planned(id) {
            entries.push(Entry { id: id.to_owned(), label: planned.label.clone(), key: None, state: State::Planned(planned), params: Vec::new() });
        }
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_of_the_registry_is_in_the_palette_once() {
        let keymap = keys::keymap(craft_keymap::Platform::Windows);
        let entries = palette_entries(&keymap, true, true, false, true, true);
        for command in registry::commands() {
            assert_eq!(entries.iter().filter(|entry| entry.id == command.id).count(), 1, "{}", command.id);
        }
        let undo = entries.iter().find(|entry| entry.id == "history.undo").unwrap();
        assert_eq!(undo.key.as_deref(), Some("Ctrl+Z"));
    }

    #[test]
    fn without_a_project_only_what_opens_one_runs() {
        let keymap = keys::keymap(craft_keymap::Platform::Windows);
        let entries = palette_entries(&keymap, false, true, false, true, true);
        let state = |id: &str| entries.iter().find(|entry| entry.id == id).map(|entry| entry.state.clone()).unwrap();
        assert_eq!(state("project.open"), State::Enabled);
        assert!(matches!(state("file.read"), State::Disabled(_)));
        assert_eq!(state(keys::CONNECT_AGENT), State::Enabled);
        let without_ai = palette_entries(&keymap, true, false, false, true, true);
        assert!(without_ai.iter().all(|entry| !entry.id.starts_with("agents.") && entry.id != keys::CONNECT_AGENT));
    }

    /// `Download` runs where the project is in memory, as on the web; on the disk, it says why not (ide.md 12).
    #[test]
    fn download_runs_on_a_project_in_memory_only() {
        let keymap = keys::keymap(craft_keymap::Platform::Windows);
        let download = |project: bool, in_memory: bool| {
            palette_entries(&keymap, project, true, in_memory, true, true)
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
