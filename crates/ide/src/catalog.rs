//! The entries that the window ships as data: the examples of the start page (ide.md 10), and the commands of the command
//! palette (ide.md 5), made from the registry of `engine` and the actions of the window.

use craft_keymap::{CommandRef, Keymap};
use kit_i18n::{en, tf, tl};
use kit_shell::palette::{Entry, Param, State};
use kit_shell::start;
use labcraft_engine::registry;
use labcraft_engine::view::jumps::Way;
use serde_json::Value;

use crate::keys::{self, Offers};
use crate::refused::NoRun;
use crate::table;

/// The repository of LabCraft, which the About card links to.
pub const REPOSITORY: &str = "https://github.com/corail-labs/labcraft";

/// A help page (ide.md 10): a file of `docs/help/`, which a command of the window opens in the browser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HelpPage {
    /// Its command, whose name is the title of the page.
    pub command: &'static str,
    /// What it takes the reader to, in one sentence, on the start page, in English.
    pub line: &'static str,
    pub file: &'static str,
}

/// The help pages, in the order in which they are read.
pub const HELP_PAGES: &[HelpPage] = &[
    HelpPage {
        command: keys::HELP_EXAMPLE,
        line: en!("Five minutes: open a program, run it, read its result"),
        file: "1-install-and-run-an-example.md",
    },
    HelpPage { command: keys::HELP_PROGRAM, line: en!("Ten minutes: a few nodes, a few wires, a result"), file: "2-draw-your-first-program.md" },
    HelpPage { command: keys::HELP_PANEL, line: en!("What the person who runs the bench sees"), file: "3-give-it-a-panel.md" },
];

/// The help page that the command `id` opens.
pub fn help_page(id: &str) -> Option<&'static HelpPage> {
    HELP_PAGES.iter().find(|page| page.command == id)
}

impl HelpPage {
    /// Its address for the LabCraft of `version`.
    pub fn address(&self, version: &str) -> String {
        page(version, &format!("docs/help/{}", self.file))
    }
}

/// The address of a file of the repository for the LabCraft of `version`: the file as it was at the tag of a release, so that
/// it says what this LabCraft does; that of `main` for a development version.
pub fn page(version: &str, file: &str) -> String {
    let at = if version.contains('-') { "main".to_owned() } else { format!("v{version}") };
    format!("{REPOSITORY}/blob/{at}/{file}")
}

/// The help pages, as the start page lists them.
pub fn learn() -> Vec<start::Lesson> {
    let shown = |page: &HelpPage| start::Lesson { name: table::name(page.command).to_owned(), line: kit_i18n::text(page.line).to_owned() };
    HELP_PAGES.iter().map(shown).collect()
}

/// The folder of the examples, built into the app.
pub const EXAMPLES_FOLDER: &str = "examples";

/// The file, from the root of a project, that says it is a copy of the examples, whose runs go each on the bench of its
/// example until the user chooses one, and what it holds. `.labcraft/` is no part of what the user shares: git ignores it.
pub const EXAMPLES_MARK: (&str, &str) =
    (".labcraft/examples", "A copy of the examples of LabCraft: each runs on its own simulated bench until you choose one in Run.\n");

/// A link of the examples of the start page (ide.md 10): a folder built into the app, which it opens whole.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Folder {
    /// In English, as `line`.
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
    /// What it does, in one sentence, in English, beside what its level says.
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
    /// Its name, and what it needs, in English.
    fn said(self) -> (&'static str, &'static str) {
        match self {
            Level::FirstSteps => (en!("First steps"), en!("no instrument")),
            Level::OneInstrument => (en!("One instrument"), en!("simulated")),
            Level::WholeBench => (en!("A whole bench"), en!("simulated")),
            Level::RealDevices => (en!("Real devices"), en!("or simulated ones")),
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
        name: en!("The examples"),
        line: en!("Seven examples, from a computation to a whole bench, and the functions that they use"),
        folder: EXAMPLES_FOLDER,
        holds: EXAMPLES,
    },
    Folder { name: en!("The programs of the RFCs"), line: en!("The programs that the RFCs of the language give"), folder: "docs/rfc", holds: &[] },
];

/// The examples, from the simplest: the start page lists them, the window runs each on the bench this table says
/// ([`simulation_of`]), and the test that runs them reads the same one.
pub const EXAMPLES: &[Example] = &[
    Example { name: "projectile", level: Level::FirstSteps, line: en!("Computes the flight of a ball"), file: "projectile.lcf", simulation: None },
    Example {
        name: "read_voltage",
        level: Level::OneInstrument,
        line: en!("Reads the voltage of a multimeter"),
        file: "read_voltage.lcf",
        simulation: Some("<labcraft>/visa/sim/dmm-230V.toml"),
    },
    Example {
        name: "check_voltage",
        level: Level::OneInstrument,
        line: en!("Checks the voltage of a multimeter against its limits"),
        file: "check_voltage.lcf",
        simulation: Some("<labcraft>/visa/sim/dmm-230V.toml"),
    },
    Example {
        name: "two_benches",
        level: Level::WholeBench,
        line: en!("Measures with two multimeters at the same time"),
        file: "two_benches.lcf",
        simulation: Some("<labcraft>/visa/sim/two-dmm.toml"),
    },
    Example {
        name: "soak_bench",
        level: Level::WholeBench,
        line: en!("Watches the current of a power supply on a front panel, until its Stop"),
        file: "soak_bench/soak_bench.lcf",
        simulation: Some("soak_bench/supply.toml"),
    },
    Example {
        name: "run_station",
        level: Level::WholeBench,
        line: en!("Tests a product step by step: a multimeter, a power supply and relays"),
        file: "run_station.lcf",
        simulation: Some("<labcraft>/visa/sim/bench.toml"),
    },
    Example {
        name: "first_bench",
        level: Level::RealDevices,
        line: en!("Reads a Modbus server and a power supply on a serial port"),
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
    let line = |folder: &Folder| {
        let line = kit_i18n::text(folder.line);
        if in_memory { tf!("{line}, opened in this page, in memory", line) } else { tf!("{line}, copied into your documents", line) }
    };
    let note =
        if in_memory { tl!("one project, opened in this page, in memory") } else { tl!("one project, copied into your documents, ready to run") };
    let shown = |folder: &Folder| start::Example {
        name: kit_i18n::text(folder.name).to_owned(),
        line: line(folder),
        note: if folder.holds.is_empty() { String::new() } else { note.to_owned() },
        levels: folder.holds.chunk_by(|one, next| one.level == next.level).filter_map(level).collect(),
    };
    FOLDERS.iter().map(shown).collect()
}

/// Examples of one level, as the start page lists them.
fn level(examples: &[Example]) -> Option<start::Level> {
    let (name, line) = examples.first()?.level.said();
    let holds = examples.iter().map(|held| start::Held { name: held.name.to_owned(), line: kit_i18n::text(held.line).to_owned() }).collect();
    Some(start::Level { name: kit_i18n::text(name).to_owned(), line: kit_i18n::text(line).to_owned(), holds })
}

/// Why no library of another folder is added, chosen or opened on the web (ide.md 4).
pub const NO_FOLDERS: &str = en!("The web page cannot read a folder outside the project");

/// Whether this command reads a folder outside the project, which [`NO_FOLDERS`] stops.
fn reads_a_folder(id: &str) -> bool {
    matches!(id, "library.add" | "library.look" | "library.copy_into_project" | "library.set_folder")
}

/// Why `project.download` does not run in a window whose project is on the disk: only a project held in memory, as on
/// the web, is downloaded (ide.md 12).
pub const DOWNLOAD_ON_DISK: &str = en!("web page only: here the files are on the disk");

/// Why the web page exports no diagram: it holds the project in memory, and writes no file (ide.md 12).
pub const EXPORT_IN_MEMORY: &str = en!("The desktop app exports a diagram: the web page writes no file");

/// Why a function has no window of its own here (ide.md 9): the web page is one window of the browser, and Wayland does not say
/// where windows are.
pub const NO_WINDOWS: &str = en!("Every function in its window: not here, on a web page or on a desktop that does not place windows");

/// Why a window is not docked while every function has its window (ide.md 9).
pub const DOCKED_BY_THE_MODE: &str = en!("Every function has its window: turn that off, and each is a tab again");

/// Why a command that takes the tab shown does not run without one.
pub const NO_TAB: &str = en!("Open a function or a type first");

/// The commands of the command palette: every command of the registry, and the rows of the table (`crate::table`) that are
/// not one of them, each with its name, its key and its sentence. Without a project, only what opens one can run. Those that
/// the window does not have are left out ([`Offers::has`]), and so are the commands about the agents where it connects none
/// (ide.md 8), and those of the registry that are not built. With the project on the disk, `project.download` does not run ([`DOWNLOAD_ON_DISK`]).
pub fn palette_entries(keymap: &Keymap, project: bool, offers: &Offers) -> Vec<Entry> {
    const NO_PROJECT: &str = en!("Open a project first");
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
        let of_a_project = row.params().is_some()
            || matches!(
                id,
                keys::FIT
                    | keys::ZOOM_ACTUAL
                    | keys::VALUES
                    | keys::OPEN_TRACE
                    | keys::EXPORT_DIAGRAM
                    | keys::RUN
                    | keys::STOP
                    | keys::NEW_STRUCT
                    | keys::NEW_ENUM
                    | keys::NEW_ALIAS
            );
        let state = if !project && of_a_project {
            State::Disabled(kit_i18n::text(NO_PROJECT).to_owned())
        } else if id == keys::FUNCTIONS_IN_WINDOWS && !offers.windows {
            State::Disabled(kit_i18n::text(NO_WINDOWS).to_owned())
        } else if let Some(why) = offers.no_export.filter(|_| id == keys::EXPORT_DIAGRAM) {
            State::Disabled(kit_i18n::text(why).to_owned())
        } else if id == "view.set_view" && !offers.tab_shown {
            State::Disabled(kit_i18n::text(NO_TAB).to_owned())
        } else if let Some(why) = labcraft_engine::runs::not_enabled_here().filter(|_| matches!(id, keys::RUN | keys::STOP)) {
            State::Disabled(kit_i18n::message(why))
        } else if let Some(why) = offers.no_run.as_ref().filter(|why| id == keys::RUN && matches!(why, NoRun::Other(_))) {
            State::Disabled(why.said().to_string())
        } else {
            State::Enabled
        };
        // An error of the program leaves `Run` lit: it leads there, and its hover says which.
        let error = offers.no_run.as_ref().filter(|why| id == keys::RUN && matches!(why, NoRun::Error(_))).map(|why| why.said().to_string());
        let says = error.as_deref().unwrap_or_else(|| row.says());
        let english = kit_i18n::in_english(|| row.name()).to_owned();
        entries.push(Entry { english, given: row.params().cloned().unwrap_or_default(), ..named(&row.command, (row.name(), says), state) });
    }
    let built = |command: &&registry::Command| command.planned.is_none() && (offers.agents || !command.id.starts_with("agents."));
    for command in registry::commands().iter().filter(built) {
        let state = if command.id == keys::DOWNLOAD && !offers.in_memory {
            State::Disabled(kit_i18n::text(DOWNLOAD_ON_DISK).to_owned())
        } else if offers.in_memory && reads_a_folder(command.id) {
            State::Disabled(kit_i18n::text(NO_FOLDERS).to_owned())
        } else if !project && !opens(command.id) {
            State::Disabled(kit_i18n::text(NO_PROJECT).to_owned())
        } else if offers.in_windows && matches!(command.id, "view.dock" | "view.dock_all") {
            State::Disabled(kit_i18n::text(DOCKED_BY_THE_MODE).to_owned())
        } else if command.id == keys::SHOW_IN_PROJECT && !offers.tab_shown {
            State::Disabled(kit_i18n::text(NO_TAB).to_owned())
        } else if command.id == keys::BACK && !offers.back {
            State::Disabled(kit_i18n::message(Way::Back.nowhere()))
        } else if command.id == keys::FORWARD && !offers.forward {
            State::Disabled(kit_i18n::message(Way::Forward.nowhere()))
        } else {
            State::Enabled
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
        let said = table::row_of(command.id).map_or_else(|| table::of_registry(command), |row| (row.name(), row.says()));
        let english = kit_i18n::in_english(|| table::name(command.id)).to_owned();
        // `New function…` and `New library…`: the field in the tree of `Project`, as from its menus, which says why the name of a
        // library cannot be as it is typed; `Add library…`: its dialog (ide.md 4).
        let asks = matches!(command.id, "function.create" | "library.create" | "library.add");
        entries.push(Entry { english, params, asks, ..named(&CommandRef::new(command.id), said, state) });
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;
    use labcraft_engine::view::{Opened, VIEWS_OF_A_FUNCTION, views_of};

    const DESKTOP: Offers = Offers {
        ai: true,
        agents: true,
        in_memory: false,
        windows: true,
        in_windows: false,
        hardware: true,
        updates: true,
        tab_shown: true,
        views: VIEWS_OF_A_FUNCTION,
        back: true,
        forward: true,
        no_export: None,
        no_run: None,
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
        let of_a_type = palette_entries(&keymap, true, &Offers { views: views_of(&Opened::Type(String::new())), ..DESKTOP });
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
}
