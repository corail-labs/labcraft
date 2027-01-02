//! L8: the window of LabCraft (`docs/ide.md`; `docs/architecture.md`, 12.7), written once for the desktop and the web.
//! The pieces of `kit-shell` (top bar, command palette, start page, inspector, status bar), the docking of `craft-ui`,
//! the menus of `craft-menu` and the keys of `craft-keymap`, the canvas of `editor` and the views of a tab. It talks
//! to the session of its project through [`Host`], and asks the app, through [`Outward`], for what only an app does:
//! opening a project, a dialog, a link.
//!
//! The tab of a function can be detached into a window of its own (ide.md 9): a floating window of the dock, which keeps
//! its place. With the feature `native-windows` (the desktop) the window draws it in a window of the system of its own,
//! a document window in the taskbar, and the dock does not draw it; without it (the web) the dock floats it in the
//! page. The session holds which functions are detached (`view.detach`, `view.dock`); the dock follows it, and a tab
//! dragged out asks it, or dragged back on the web.
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable,
    clippy::indexing_slicing,
    clippy::string_slice
)]
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use craft_behavior::dock::{Action, Floating, PanelState, Permissions, Workspace};
use craft_behavior::placement::Placement;
use craft_host::target::WindowState;
use craft_keymap::{Active, CommandRef, Keymap, Platform};
use craft_menu::{ItemState, LayoutOptions, MenuBar, Target};
use craft_ui_contract::contract::{Bind, BodyCx, Tracked};
use craft_ui_contract::runtime::windows::{WindowAction, WindowHost};
use craft_ui_panels::docking::{
    DockCommands, DockConfig, DockPanels, DockSides, DockSizes, GroupAt, HidePanels, PanelKey, PanelSpec, PanelSpecs, SourceKind, native,
};
use craft_ui_patterns::patterns::dock::DockArea;
use craft_ui_widgets::menu::PanelRow;
use egui::{FontId, RichText};
use help_on::On;
use kit_i18n::{Said, en, says, tf, tl};
use kit_shell::card::{Card, Note};
use kit_shell::foot;
use kit_shell::icon::{self, Icon};
use kit_shell::key::Hover;
use kit_shell::kinds::{self, Kinds};
use kit_shell::palette::{self, Chosen, Palette};
use kit_shell::start::{self, Recent};
use kit_shell::status::{Entry, Middle, Segment, Slider};
use kit_shell::toolbar::{self, Look};
use kit_shell::top_bar::{self, Answer, Bar, Tool};
use labcraft_editor::{Canvas, ConstantKind, Helped, Intent, Selection, Shown, Step, Theme};
use labcraft_engine::bug_report::Machine;
use labcraft_engine::linked::ReadOnlyKind;
use labcraft_engine::settings::{self as keyed, Stores, Values};
use labcraft_engine::view::export::{Export, Format};
use labcraft_engine::view::jumps::{self, Way};
use labcraft_engine::view::{
    Opened, Published, Shown as WindowShown, Tab, VIEWS_OF_A_FUNCTION, ViewKind, views_of,
    window::{file_of_opened, file_of_tab, tab_of, view_of_file},
};
use messages::{CHANGED_SAID, Kind, REPORT_SAID, REVEAL_RUN, REVEAL_RUN_SAID, SEND_SAID};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

mod add_library;
mod agent_view;
pub mod agents;
pub mod areas;
mod arms;
mod bars;
mod block;
pub mod catalog;
mod centre;
mod clipboard;
mod column;
mod connect;
mod console;
mod context;
mod detached;
mod dispatch;
mod export;
mod field_list;
mod find;
mod grid;
mod help;
mod help_on;
mod help_texts;
pub mod host;
mod insert;
mod inspect;
pub mod keys;
mod language;
mod library_page;
mod linking;
mod list;
mod messages;
mod moving;
mod operator;
pub mod pane;
mod panel_edit;
pub mod panel_values;
mod panels;
mod picks;
mod pill;
mod planned;
mod problems;
mod project;
mod queue_depths;
mod refused;
mod reopen;
pub mod report;
mod running;
mod search;
pub mod service;
mod settings_dialog;
mod settings_window;
mod split;
mod structures;
pub mod table;
pub mod text;
mod type_view;
mod types;
pub mod updates;
mod values;

pub use column::LEAST_SIZE;
pub use console::Console;
pub use detached::{Sides, opens_windows};
pub use host::{Host, LastStep, Reply, Snapshot, Texts};
pub use language::give as give_languages;
pub use linking::FolderFor;
pub use messages::{Lasting, Notice, Offer};
pub use pane::Pane;
pub use refused::{Fault, NoRun, NotRun};
pub use reopen::{LeftOpen, WindowPlace};
pub use running::{Heard, Outcome, RunOn, Running, default_bench};

/// What the window keeps for the user (ide.md 1: the layout is the user's), which the app stores: the keys of the store
/// of the user (commands.md 9.7), and the state of the window.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// Where the panels are, without the tabs of functions; none, the layout of ide.md 2. A layout that does not read
    /// (one an earlier LabCraft wrote in a form the docking no longer knows) is none, and the rest of the settings stay.
    #[serde(deserialize_with = "or_default")]
    pub layout: Option<Workspace<Pane>>,
    /// The areas folded (ide.md 2): apart from the layout, which an earlier LabCraft reads with every area open.
    #[serde(deserialize_with = "or_default", skip_serializing_if = "BTreeSet::is_empty")]
    pub folded: BTreeSet<areas::Area>,
    /// The views whose icon the user took off its bar (ide.md 2).
    #[serde(deserialize_with = "or_default", skip_serializing_if = "Vec::is_empty")]
    pub icons_off: Vec<Pane>,
    /// The sizes of the areas that hold no view, for the view that comes back to one: the layout has those of the others.
    #[serde(deserialize_with = "or_default", skip_serializing_if = "BTreeMap::is_empty")]
    pub empty_areas: BTreeMap<areas::Area, f32>,
    /// The keys of the store of the user, `group.name` → value (commands.md 9.7).
    #[serde(skip_serializing_if = "Map::is_empty")]
    pub settings: Map<String, Value>,
    /// Where the last detached window was: the next one opens there (decision of the owner, 2026-11-16).
    pub detached: Option<Place>,
    /// The sizes of the window of the project while every function has its window (ide.md 9).
    #[serde(deserialize_with = "or_default", skip_serializing_if = "is_default")]
    pub column: column::Sizes,
    /// Where the operator window was on the desktop: it opens there again (ide.md 9).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub operator: Option<Placement>,
    /// What the user last chose in any detached window, for the next one: its inspector beside its canvas, and its palette of
    /// functions on the other side (decision of the owner, 2026-11-16: the inspector shown, the palette hidden, until the user
    /// changes them). Each window then has its own ([`detached::Sides`]).
    pub detached_inspector: bool,
    pub detached_palette: bool,
    /// The `Palette` of the view `Panel` lists the kinds by name, not as a grid of their drawings (ide.md 4).
    pub panel_palette_list: bool,
    /// The `Palette` lists the functions by name, not as a grid of their blocks (ide.md 4).
    pub palette_list: bool,
    /// The titles of the sections of the `Inspector` folded, whatever is selected (ide.md 4).
    #[serde(deserialize_with = "or_default", skip_serializing_if = "BTreeSet::is_empty")]
    pub folded_sections: BTreeSet<String>,
    /// The help under the `Inspector` is folded, in every window (ide.md 4).
    #[serde(deserialize_with = "or_default", skip_serializing_if = "is_default")]
    pub help_folded: bool,
    /// The part of the room of the `Inspector` and of the help that the help takes; none, [`foot::PART`].
    #[serde(deserialize_with = "or_default", skip_serializing_if = "Option::is_none")]
    pub help_part: Option<f32>,
    /// The theme of the last diagram exported, for the next one (ide.md 2).
    #[serde(deserialize_with = "or_default", skip_serializing_if = "is_default")]
    pub export_dark: bool,
    /// The last diagram was exported as an SVG, not as a PNG.
    #[serde(deserialize_with = "or_default", skip_serializing_if = "is_default")]
    pub export_svg: bool,
    /// The report of a bug that the user began (ide.md 2).
    #[serde(deserialize_with = "or_default", skip_serializing_if = "is_default")]
    pub report: report::Kept,
    /// The insertions of this user, the most recent first, which order quick insertion (notation 2.6): kept on their
    /// machine, with their settings.
    pub recent: Vec<String>,
    /// The settings that an earlier LabCraft kept as fields of its own, read once into `settings` and never written.
    #[serde(flatten, skip_serializing)]
    pub fields: Fields,
    /// `fields` were read into `settings`: they are never read again.
    pub fields_taken: bool,
}

/// A field of [`Prefs`] on the layout, its default when it does not read: read first as any value, so that a layout the
/// docking does not know fails alone.
fn or_default<'de, D: serde::Deserializer<'de>, T: serde::de::DeserializeOwned + Default>(deserializer: D) -> Result<T, D::Error> {
    let value = Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

/// The settings as an earlier LabCraft kept them, before the keys of commands.md 9.7.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fields {
    pub dark: Option<bool>,
    pub look: Option<String>,
    pub standard_everywhere: Option<bool>,
    pub reduced_motion: Option<bool>,
    pub preview_tabs: Option<bool>,
    pub values_shown: Option<bool>,
    pub record_values: Option<bool>,
    pub drag_pans: Option<bool>,
    pub fix_every_node: Option<bool>,
    pub mark_fixed: Option<bool>,
    pub replace_with_alt: Option<bool>,
    pub accept_mismatch: Option<bool>,
    pub route_with_shift_alt: Option<bool>,
    pub autopatch: Option<bool>,
    pub into_wire: Option<bool>,
}

impl Default for Prefs {
    fn default() -> Prefs {
        Prefs {
            layout: None,
            folded: BTreeSet::new(),
            icons_off: Vec::new(),
            empty_areas: BTreeMap::new(),
            settings: Map::new(),
            detached: None,
            column: column::Sizes::default(),
            operator: None,
            detached_inspector: true,
            detached_palette: false,
            panel_palette_list: false,
            palette_list: false,
            folded_sections: BTreeSet::new(),
            help_folded: false,
            help_part: None,
            export_dark: false,
            export_svg: false,
            report: report::Kept::default(),
            recent: Vec::new(),
            fields: Fields::default(),
            fields_taken: false,
        }
    }
}

impl Prefs {
    /// The settings that an earlier LabCraft kept as fields go into `settings`, once; a key already there wins, and a
    /// value that is the default is not written, but for a key whose default the system gives, where it can be a choice.
    /// Whether anything changed.
    pub fn take_fields(&mut self) -> bool {
        if self.fields_taken {
            return false;
        }
        self.fields_taken = true;
        let fields = std::mem::take(&mut self.fields);
        let theme = fields.dark.map(|dark| json!(if dark { "dark" } else { "light" }));
        let given = [
            (keyed::THEME, theme),
            (keyed::LOOK, fields.look.map(Value::String)),
            (keyed::STANDARD_EVERYWHERE, fields.standard_everywhere.map(Value::Bool)),
            (keyed::REDUCED_MOTION, fields.reduced_motion.map(Value::Bool)),
            (keyed::PREVIEW_TABS, fields.preview_tabs.map(Value::Bool)),
            (keyed::VALUES_SHOWN, fields.values_shown.map(Value::Bool)),
            (keyed::RECORD_VALUES, fields.record_values.map(Value::Bool)),
            (keyed::DRAG_PANS, fields.drag_pans.map(Value::Bool)),
            (keyed::FIX_EVERY_NODE, fields.fix_every_node.map(Value::Bool)),
            (keyed::MARK_FIXED, fields.mark_fixed.map(Value::Bool)),
            (keyed::REPLACE_WITH_ALT, fields.replace_with_alt.map(Value::Bool)),
            (keyed::ACCEPT_MISMATCH, fields.accept_mismatch.map(Value::Bool)),
            (keyed::ROUTE_WITH_SHIFT_ALT, fields.route_with_shift_alt.map(Value::Bool)),
            (keyed::AUTOPATCH, fields.autopatch.map(Value::Bool)),
            (keyed::INTO_WIRE, fields.into_wire.map(Value::Bool)),
        ];
        for (id, value) in given {
            let Some(value) = value else { continue };
            let Some(key) = keyed::find(id) else { continue };
            let from_system = matches!(id, keyed::THEME | keyed::REDUCED_MOTION);
            if (from_system || value != key.default_value()) && key.refuses(&value).is_none() && !self.settings.contains_key(id) {
                self.settings.insert(id.to_owned(), value);
            }
        }
        true
    }
}

/// The place and the size of a detached window, as the dock keeps those of a floating window.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place {
    /// `[x, y, width, height]` in the window of the project.
    pub rect: [f32; 4],
    /// Where it is on the desktop while it is a window of the system.
    #[serde(default)]
    pub placement: Option<Placement>,
}

impl Place {
    /// That of a detached window as the layout has it, from the dock.
    fn of(window: &Floating<Pane>) -> Place {
        Place { rect: [window.rect.left(), window.rect.top(), window.rect.width(), window.rect.height()], placement: window.native.clone() }
    }
}

/// The version of the window, as the top bar says it and a newer release is compared with (ide.md 2).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The button of a newer version in the top bar: no command of the program, the window opens its dialog.
const UPDATE_BUTTON: &str = "status.update";

/// How many frames a field in place has to show itself once `Save` enters it: a detached window takes its keys after it is
/// drawn, and a field takes the keyboard in its first frame.
const FRAMES_TO_ENTER: u8 = 3;

/// The app, as the widgets of `craft-ui` are given it.
const APP: craft_host::AppInfo = craft_host::AppInfo { id: "labcraft", name: "LabCraft", version: VERSION };

/// Where a detached window opens when no window was detached before.
const FIRST_PLACE: [f32; 4] = [120.0, 90.0, 960.0, 640.0];

/// What the window asks the app for.
#[derive(Clone, Debug, PartialEq)]
pub enum Outward {
    /// `project.new`: make the project in the folder given, or one asked for, and open it.
    NewProject(Option<String>),
    /// `project.open`: open the folder given, or one asked for.
    OpenFolder(Option<String>),
    /// `Open a zip`: ask for one, and open the folder it holds (ide.md 12); only the web page asks it.
    OpenZip,
    /// `project.download`: save the project held in memory as a zip (ide.md 12); only the web page asks it.
    Download,
    OpenRecent(usize),
    /// Copy this example into a folder the user chooses, and open the copy (ide.md 10).
    OpenExample(usize),
    /// Open this address in the browser.
    OpenLink(String),
    /// `Open the file` of a line of LabCraft in `Problems` (ide.md 2): this file of the disk, in the editor of the system.
    OpenFile(PathBuf),
    /// Ask for a folder of the disk, then give it with [`Ide::folder_chosen`].
    ChooseFolder(FolderFor),
    /// `Edit the original in its window` (ide.md 4): open this folder, that of a library, in the project where it lives.
    EditOriginal(PathBuf),
    /// Ask for a trace file, anywhere on the disk, and show its values over the function of the window that has focus,
    /// named here; none for the window of the project.
    OpenTrace(Option<String>),
    /// `Export…` of the dialog `Export the diagram` (ide.md 2): ask where the picture of this function goes, have the session
    /// write it there, and give its reply to [`Ide::exporting`].
    ExportDiagram(String, Export),
    /// `Connect an AI agent` (ide.md 8): write the entry of the MCP server in the MCP clients found, then give the lines
    /// of what was done with [`Ide::connected_clients`].
    ConnectAgent,
    /// `Help > Check for updates` (ide.md 2): ask GitHub at once, then give what was found with [`Ide::update_found`].
    CheckUpdates,
    /// `Install now` (ide.md 2): download the MSI of this version, check it, start it and close; say how far with
    /// [`Ide::update_downloading`], or why it stopped with [`Ide::update_failed`].
    InstallUpdate(String),
    /// `Cancel` while the MSI downloads.
    CancelUpdate,
    /// `Send` of the form of a report (ide.md 2), a click of the user and nothing else: send it, then say what it came to with
    /// [`Ide::report_sent`].
    SendReport(report::Sending),
}

/// What the start page lists, given by the app.
#[derive(Clone, Debug, Default)]
pub struct StartList {
    pub recent: Vec<Recent>,
    /// Whether it offers the examples ([`catalog::folders`]).
    pub examples: bool,
    /// A project that did not open, said on the page.
    pub problem: Option<Said>,
    /// The projects are held in memory, as on the web (ide.md 12): an example opens as it is.
    pub in_memory: bool,
}

/// What the history says, for the top bar and the status bar.
struct History {
    /// The label of the step that undo would take back.
    undo: Option<Said>,
    redo: Option<Said>,
    /// That same step with its author, once the window has read it.
    last: Option<Said>,
    generation: Option<u64>,
    asked: Option<Reply>,
    /// How many steps the window asks for: those undone come first in the list, before the one that undo would take back.
    limit: usize,
}

impl Default for History {
    fn default() -> History {
        History { undo: None, redo: None, last: None, generation: None, asked: None, limit: 2 }
    }
}

impl History {
    fn ask(&mut self, host: &dyn Host) {
        self.asked = Some(host.send("history.list", json!({ "limit": self.limit })));
    }
}

/// The label of a step and its author, as the status bar names it, from an answer of the session that has both.
fn step_named(step: &Value) -> Option<Said> {
    let text = |key: &str| step.get(key).and_then(Value::as_str);
    // An agent has the name that it gave itself.
    let author = match text("author")? {
        "user" => says!("user"),
        "external" => says!("external"),
        name => Said::as_it_is(name.to_owned()),
    };
    Some(says!("{step} · {author}", step = Said::message(text("label")?.to_owned()), author))
}

/// A `run.set_element` sent from a panel, whose answer is to come.
struct SettingAsked {
    element: String,
    /// The function of the operator window that sent it, which says a refusal itself; none, a view `Panel`.
    operator: Option<String>,
    reply: Reply,
}

/// A tab moved or closed by a gesture on the dock, asked of the session: the dock leaves it where the gesture put it
/// until the view the window reads shows it done, not only until the session answers, which can come before.
struct Placing {
    tab: Opened,
    /// `view.detach`, `view.dock` or `view.close_function`.
    id: &'static str,
    reply: Reply,
    answered: bool,
}

impl Placing {
    /// Whether the view shows the request done.
    fn done(&self, view: &Published) -> bool {
        let opened = view.opened.contains(&self.tab);
        let detached = view.is_tab_detached(&self.tab);
        match self.id {
            "view.detach" => detached,
            "view.dock" => opened && !detached,
            _ => !opened && !detached,
        }
    }
}

/// The canvas of each tab of a function, and what it last took from the session.
struct Drawn {
    canvas: Canvas,
    /// The gestures on what the pointer was over in the last frame, for the status bar of the window that shows it (ide.md 2).
    gestures: Option<String>,
    /// The canvas took its first view when its first drawing came, before its values: it takes it again with their banner.
    fit_values: bool,
    drawing_generation: Option<u64>,
    overlay_generation: Option<u64>,
    /// The zoom last given to the session for its window.
    zoom_given: Option<f32>,
    /// Whether its tab showed two views side by side, and in a detached window, at the frame before: the canvas is fitted, or
    /// opened, again when either changes, since another width or another window is another view of the diagram.
    split_seen: Option<(bool, bool)>,
}

/// The window.
pub struct Ide {
    prefs: Prefs,
    prefs_changed: bool,
    /// What the settings give now (commands.md 9.7): those of the session with a project, else those the window keeps.
    settings: Values,
    /// What the system asks for ([`Ide::set_system`]).
    system: Map<String, Value>,
    /// The language of the system, for `appearance.language` on `auto`; English until the app says it.
    system_language: kit_i18n::Lang,
    /// The settings of the session last read.
    settings_seen: Option<Arc<Stores>>,
    /// How many times the session will have been given the keys of the user (`Stores::given`): what it published before it
    /// took the last ones is not followed.
    settings_due: u64,
    /// The keys of the user that `settings` was computed from on the start page.
    settings_kept: Option<Map<String, Value>>,
    settings_dialog: settings_dialog::Dialog,
    /// Its window of the system, while it has one.
    settings_window: Option<settings_window::Window>,
    /// How many messages were said before the dialog `Settings` was open: a refusal said since is said in it too.
    settings_since: u64,
    /// What the app asks the user about the agents attached (ide.md 8).
    agent_questions: agents::Questions,
    /// The questions about what the runs of the agents reach (io.md 4), as the app holds them.
    consent_questions: agents::Consents,
    /// Work here kept for a client started elsewhere, once its agent was taken: client, folder, project.
    projects_to_keep: Vec<(String, String, String)>,
    /// The bench the runs of the window run on, as chosen in `Run` (ide.md 4); until the user chooses, its default
    /// ([`Ide::bench`]).
    run_on: Option<running::RunOn>,
    /// The project is a copy of the examples ([`Ide::set_examples`]).
    examples: bool,
    /// The simulation file chosen last, which `Run > Real hardware` gives back a second time.
    last_file: Option<String>,
    /// `last_file` was the bench by default, never chosen: given back, it is the default again, each example on its own.
    last_by_default: bool,
    /// The simulation files that `Run` offers.
    simulations: running::Simulations,
    /// A run asked on a simulation file, or on the default bench, which starts once `project.describe` gives the files: F5
    /// never sends a file gone, nor reaches the hardware before the window knows whether the project has a simulation
    /// file. The function, the bench chosen when it was asked, and what the run is given.
    starting: Option<(String, Option<running::RunOn>, running::Given)>,
    /// The operator window: what the operator set, and the state of its panel (ide.md 9).
    operator: operator::OperatorWindow,
    /// The generation of the operator window closed here, hidden until the session publishes it closed.
    operator_closed: Option<u64>,
    /// What the window shows of the agents attached: the pill, the highlights, the dots on the tabs, the notice.
    agent_view: agent_view::AgentView,
    /// Whether the app connects MCP clients (`Connect an AI agent`): the desktop, not the web, which shows nothing of AI.
    connects_agents: bool,
    /// Whether the session has the native libraries that reach the simulator and the hardware: the desktop, not the web,
    /// where `Run` offers no simulation file, and its bench is said No simulation (io.md 9).
    reaches_hardware: bool,
    /// The `Run` panel was shown at the last frame: the simulation files it offers are asked for again then.
    run_panel_shown: bool,
    connect: connect::Connect,
    export: export::Dialog,
    /// Whether the app asks GitHub for a newer release (ide.md 2): the desktop, not the web, which always serves the latest.
    checks_updates: bool,
    /// The newer release found, its button in the top bar and its dialog.
    updates: updates::Notice,
    /// The form of a report (ide.md 2), and the computer that it names.
    report: report::Form,
    sends_reports: report::Sends,
    machine: Machine,
    /// `Help > Check for updates` found again the release skipped: `updates.skipped` is taken out at the next frame.
    unskip: bool,
    /// The layout of the dock, one value kept across frames: the dock edits it in place.
    workspace: Arc<Workspace<Pane>>,
    /// The areas of the window around its centre: which are folded, and what is dragged between them (ide.md 2).
    areas: areas::Areas,
    /// The window of the project as a narrow column, while every function has its window (ide.md 9).
    column: column::Column,
    /// The desktop has windows of the system for the functions (`opens_windows`).
    opens_windows: bool,
    /// The themes of the Craft runtime, for the window and for the menus of the top bar, and the look that they are made of
    /// (`kit_shell::theme::craft` and `menus`).
    craft_theme: Option<(kit_shell::theme::Look, [Option<Arc<craft_theme::ThemeDef>>; 2])>,
    /// The sizes that the runtime takes from the shell (`kit_shell::theme::sizes`).
    craft_sizes: Arc<craft_theme::AppSizes>,
    /// The OS window of each detached tab that has one, as it was drawn at the last frame.
    windows: Vec<(Pane, egui::ViewportId)>,
    /// Where each window of the system of a detached tab was at the last frame (`Content::own_window`).
    window_places: HashMap<Pane, egui::Rect>,
    /// What the dock reads of each pane, kept while it does not change.
    specs: Tracked<Specs>,
    /// The panes the dock draws when the window draws the detached tabs in windows of its own (`Content::own_window`):
    /// all but those, kept while it does not change.
    dock_shown: Tracked<BTreeSet<PanelKey>>,
    /// The menus as the top bar shows them.
    menu_bar: Tracked<MenuBar>,
    /// The commands of the window as the Craft runtime knows them (`keys::runtime_catalog`), and the state of each entry
    /// of the menus, made again when the menus change; the generation counts the changes.
    catalog: Option<craft_ui_contract::runtime::commands::AppCatalog>,
    /// The commands that other Craft crates bind to keys, which lose them (`keys::foreign_commands`): read once the
    /// runtime has a keymap.
    foreign: Option<Vec<String>>,
    command_states: Tracked<craft_ui_contract::runtime::commands::CommandStates>,
    catalog_generation: u64,
    platform: Platform,
    keymap: Keymap,
    /// The names and the keys of the context menus of the canvases, made from the keymap when it changes.
    menu_words: Arc<labcraft_editor::Words>,
    /// The language of the words that `craft-ui` writes itself.
    craft_words: kit_shell::words::Words,
    /// The language that `menu_words` are in.
    words_language: kit_i18n::Lang,
    dispatcher: dispatch::Dispatcher,
    palette: Palette,
    /// The detached tab whose window the command palette opened in; none for the window of the project.
    palette_in: Option<Opened>,
    card: Card,
    /// The look given to egui last (`appearance.look`).
    installed_look: String,
    /// The project the per-project state below belongs to, and the session of the app it came from.
    project: Option<String>,
    session: u64,
    /// The generation of the publication last read: a new session counts from 0 again.
    generation: u64,
    /// The project is in memory (`StartList::in_memory`): the status bar says so, not "saved", and `Download` saves it
    /// (ide.md 12).
    in_memory: bool,
    /// The commands an app asked for ([`Ide::ask`]), run at the next frame with the keys.
    asked: Vec<CommandRef>,
    drawn: HashMap<String, Drawn>,
    /// The view `Block` of each function, what it keeps between two frames (ide.md 3).
    blocks: HashMap<String, block::BlockPane>,
    /// The gestures in progress on the panel of each function shown in the view `Panel`.
    panels: HashMap<String, labcraft_panel::Panel>,
    /// The text of each file that a view `Text` showed, edited there (ide.md 7).
    texts: HashMap<String, text::Editing>,
    /// The view `Type` of each type whose tab showed it (ide.md 3).
    type_views: HashMap<String, type_view::TypeView>,
    /// The tabs of the libraries, by their manifests.
    pages: library_page::Pages,
    /// What is done with the libraries of other folders, and its dialogs.
    linking: linking::Linking,
    /// The libraries of other folders that changed since the project was last open here, until it is said.
    changed_libraries: Vec<String>,
    /// The page that the message of these opens.
    changed_page: Option<Opened>,
    /// `text.recovered`, asked once a project is open (architecture 12.6).
    recovery: Option<Reply>,
    recovery_asked: bool,
    callables: panels::Callables,
    /// The node that the `Inspector` showed last, by function.
    inspected: HashMap<String, inspect::Inspected>,
    help: foot::Keyboard,
    /// What F1 is on, and what it made the help speak of.
    help_on: help_on::Follow,
    problems: problems::Problems,
    /// The field of "New function" in `Project`, and the answer it waits for (ide.md 4).
    new_function: panels::NewFunction,
    /// The lines of `Project`.
    project_tree: project::Tree,
    /// The uses that `Search` lists.
    search: search::Search,
    /// The field of `Find…`, over a view.
    find: Option<find::Find>,
    creating: Option<Reply>,
    /// The field of "Rename" in `Project`, and the answer it waits for (ide.md 4).
    renaming: panels::Renaming,
    renamed: Option<Reply>,
    /// The files that `Project` asked to delete.
    deleting: Vec<Deleting>,
    /// What `Move to ▸` of `Project` asked for, and the dialog of what would stay behind.
    moving: moving::Moving,
    /// A function or a type created, by its file: shown once the session lists it.
    open_created: Option<String>,
    /// The kinds of file that open in a tab, and their views (ide.md 3; #364).
    kinds: Kinds<ViewKind>,
    /// The tab asked for by a click on it, until the session shows it.
    asking_show: Option<(Opened, Reply)>,
    /// The tab shown that the dock last brought to the front.
    brought: Option<Opened>,
    /// The detached tab whose window has focus (decision of the owner, 2026-11-16): the keys, the command palette
    /// and the commands that take the function shown act on it. None for the window of the project.
    focus: Option<Opened>,
    /// Whether the window of the project had focus at the frame before: it gives it back to the window of the project.
    root_focused: bool,
    /// The detached functions asked of the session by a gesture on the dock, until it answers: the dock leaves them
    /// where the gesture put them.
    placing: Vec<Placing>,
    /// A gesture on the dock moved a pane since the order of the tabs of the strip and of the session last agreed: the
    /// session takes the order of the strip (ide.md 3), else the strip takes the order of the session.
    dragged: bool,
    /// The replies of the `view.move_tab` asked of the session to take the order of the strip, until each has come.
    ordering: Option<Vec<Reply>>,
    /// The detached window to bring to the front.
    raise: Option<detached::Raise>,
    /// The windows of the detached tabs, as they open and as the user moves them.
    opening: detached::Opening,
    /// What the project had open, put back as it opens, and what it has open now.
    reopening: reopen::Reopening,
    /// The detached windows drawn as windows of the system at the last frame.
    native: HashSet<Opened>,
    /// The place of each detached window at the frame before, by the id of its floating window: the one that moves is
    /// the place kept for the next one.
    places_seen: HashMap<u64, Place>,
    /// Where the dock was in the window of the project at the last frame: its layout keeps the place of a floating window
    /// from there.
    dock_at: egui::Vec2,
    history: History,
    /// Commands whose failure the window says.
    pending: Vec<(String, Reply)>,
    /// The editing commands asked for, by the function they edit: a failure puts the nodes of a move back on its canvas,
    /// and a node that got a label stays selected by it (commands.md 9.3, `renamed`).
    /// The editing commands sent, by function, and what is left to do once each is done.
    edits: Vec<(String, Reply, Option<Then>)>,
    /// The command of a field in place, by function: its answer closes the field, or leaves it open with the refusal
    /// (notation 2.6). With what it renames ([`renames`]), and the line-named node selected when sent.
    field_edits: Vec<(String, Reply, Option<String>, Option<LineNode>)>,
    /// The renames of the `Inspector`, by function, the value or terminal that each renames ([`renames`]), and the
    /// line-named node selected when sent: what is selected stays selected after the rename.
    inspector_renames: Vec<(String, Reply, String, Option<LineNode>)>,
    /// Line-named nodes (`@N`) whose key changed on a rename, waiting for the redrawn diagram to re-select the same
    /// node once `keep_lines` drops the old `@N`.
    reselect_renamed: Vec<PendingReselect>,
    /// A `string.format` inserted, by function and name: its template field opens once the drawing holds it.
    templates: Vec<(String, String)>,
    /// A `core.with_unit` or a `core.unitless` inserted, by function and name: the list of the units opens below it once
    /// the drawing holds it (notation 2.7).
    units: Vec<(String, String)>,
    /// The constants dropped from the palette, whose field or list opens once the drawing holds them: the function,
    /// the name.
    constants: Vec<(String, String, ConstantKind)>,
    /// What the window says: the message that passes, and the problems that last (ide.md 2, "The messages").
    messages: messages::Messages,
    /// The lines of LabCraft at the top of `Problems`, in this frame.
    lasting: Vec<Notice>,
    /// Where the canvas of the function shown in the window of the project was painted last.
    canvas_rect: Option<egui::Rect>,
    /// The selections asked of the session (`view.select`), with what they asked: one refused for a name by its line is
    /// asked again without them (`@N`, commands.md 9.2, names nothing in a file that canonical form would reorder).
    selecting: Vec<(Selection, String, Reply)>,
    /// The selections asked from `Search` (`show_use`): a missing node, terminal or element says so in user words
    /// instead of showing a raw `view.select` command error.
    search_selecting: Vec<(String, search::Part, Reply)>,
    /// The generation of the view in which the last of `selecting` was answered: that view can still hold the selection before it.
    selected_in: Option<u64>,
    /// The function whose canvas had the keyboard, and the widget of that canvas: the keys of the canvas act on it while
    /// egui still gives it the focus (notation 2.6).
    canvas_focus: Option<(String, egui::Id)>,
    /// The pane of the dock that has the keyboard: a line under its header says so (ide.md 2).
    keyboard: Option<Pane>,
    /// The last thing the user touched is a key, not the pointer.
    by_keyboard: bool,
    /// The tab opened from `Project` by Enter or a double click, or by Back or Forward: it takes the keyboard once it shows,
    /// unless the keyboard left the pane given with it or went to another line of `Project` before.
    keys_to: Option<(Opened, Option<Pane>)>,
    /// The last selection given back by Back or Forward that its canvas brought into view ([`view::jumps::Jumps::landed`]).
    landed: Option<u64>,
    /// The toggle that took it in place of a view that takes no key: no text field either.
    keys_on: Option<egui::Id>,
    /// The line of a split that the window moved and the session has not published yet (ide.md 3): the function, the
    /// tab as the window shows it, and, once the drag ended, the place the session had then. The window never waits for
    /// the session (architecture 12.7): it shows this until the session publishes another place, or another split.
    divider_held: Option<(String, Tab, Option<f64>)>,
    /// The function whose view `Panel` had the keyboard, and the widget of its ground: Delete, F2 and Ctrl+A act on it.
    panel_focus: Option<(String, egui::Id)>,
    /// The function whose view `Panel`, rather than its diagram, was used last: the `Palette` lists the kinds of the
    /// elements while its tab shows that view (ide.md 4).
    panel_last: Option<String>,
    /// The `panel.*` commands of the gestures of a panel, by function: a refusal is said, a move refused goes back, and
    /// an element dropped opens the field of its name.
    panel_edits: Vec<(String, Reply, PanelAsked)>,
    /// The element dropped last on the panel of each function: the field of its name opens once the drawing holds it.
    panel_naming: HashMap<String, String>,
    /// The gesture of a canvas in this frame, and the gesture last said to the host (architecture 12.5).
    canvas_gesture: Option<labcraft_engine::Gesture>,
    gesture_said: Option<labcraft_engine::Gesture>,
    /// The agent whose editing command waits for the end of the gesture, as the session last published it.
    waiting: Option<String>,
    /// The file whose view `Text` has the keyboard: its keys act on it (F12, Shift+Alt+F, Ctrl+S).
    text_focus: Option<String>,
    /// Whether a view `Text`, rather than a canvas, had the keyboard last: a menu or the command palette takes it, and F12 is
    /// then for the view that had it.
    text_last: bool,
    /// `Save` entered a field in place, this many frames ago: it answers once the field is written, and says nothing if it is
    /// refused.
    saving: Option<u8>,
    /// The detached tab in whose window `Save` was asked: it is answered there. None, in the window of the project.
    save_from: Option<Opened>,
    /// The detached tab in whose window the last run was started: its end is said there.
    run_from: Option<Opened>,
    /// The function of the last run said by a message, which a click on it shows, and the error that it lost, whose node a click shows instead.
    run_said_of: Option<(String, Option<Box<running::Lost>>)>,
    /// A detached window asked for that of the project, by its button or for a view, which only it has: it comes to the front.
    project_raised: bool,
    /// The detached tab whose window led to a view so: `Run` and `Problems` stay on it, until the user presses anywhere else
    /// than in them, or acts in a detached window.
    led: Option<Opened>,
    /// Where `Run` and `Problems` were drawn in the last frame, with the strip of tabs over them.
    followers: Vec<egui::Rect>,
    /// The detached tab whose window had the focus when the last step came: its status bar alone announces it.
    step_in: Option<Opened>,
    /// A field of the `Inspector` held a text typed and not written yet, in the last frame.
    inspector_typing: bool,
    /// Where the pointer was last, on the screen: quick insertion opens under it (notation 2.6).
    pointer: Option<egui::Pos2>,
    /// The list of quick insertion, while it is open (notation 2.6).
    quick: Option<insert::QuickList>,
    /// The list of the arms of an `events`, while it is open (notation 2.7).
    arms: Option<arms::ArmList>,
    /// The list of the fields of a struct, while it is open (notation 2.7, "A field of a struct").
    fields: Option<field_list::FieldList>,
    /// The value that a structure being made needs, asked for (notation 2.6).
    values: Option<values::ValueList>,
    /// The list of the values of a constant, opened by a double-click on its box (notation 2.7).
    picks: Option<picks::PickList>,
    /// The list of types of a terminal of the function (notation 2.4), or of the type arguments of a call (2.6).
    types: Option<types::TypeList>,
    /// A `queue.new` or a `notifier.new` inserted, waiting for its type in [`Ide::types`] (notation 2.6).
    untyped: Option<insert::Untyped>,
    /// The run the window started, followed to its end (decisions of the owner, 2026-11-16).
    running: Option<running::Running>,
    /// The values of the panel of the last run the window started, kept until it starts another (architecture 13.3).
    panel_values: Option<panel_values::PanelValues>,
    /// The `run.set_element` sent from the panel, whose answers are to come.
    settings_asked: Vec<SettingAsked>,
    /// By function, the elements of its panel with the values of the run, and what they were merged from: the run, the
    /// answers taken of it and the drawing.
    panel_shown: HashMap<String, (MergedFrom, Arc<[labcraft_panel::Element]>)>,
    /// A view of the panel showed the run at the last frame: its values are read at this one.
    panel_values_wanted: bool,
    /// The time of the frame, on the clock of egui.
    now: f64,
    /// The loader of the SVG files of the icons is installed on the context that draws the window.
    loaders: bool,
    /// How the last run the window started of each function ended, for the `Run` panel.
    outcomes: HashMap<String, running::Outcome>,
    /// The copies sent, until their text comes (notation 2.6).
    copying: Vec<clipboard::Copying>,
    /// The pastes sent, by function: the nodes pasted are selected once done.
    pasting: Vec<(String, Reply)>,
    paste_asked: Option<clipboard::PasteAsked>,
}

/// The Escape that the Craft runtime routed to no component (nothing has its focus, nor a widget of the window), given
/// back to egui's input, at the start of the window's keys: the window's own readers (the question of an agent, the
/// pill, a drag of the view `Block`) take it there, as before the runtime. A menu of the runtime that is open keeps it: it is
/// drawn after this, and closes on it.
fn give_back_escape(ctx: &egui::Context) {
    use craft_ui_contract::runtime::keys::{Intent, with_window_intents};
    if !craft_ui_contract::runtime::overlay::open_popups(ctx).is_empty() {
        return;
    }
    if with_window_intents(ctx, false, |intents| intents.take(Intent::Cancel)) {
        ctx.input_mut(|input| {
            input.events.push(egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: Some(egui::Key::Escape),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            });
        });
    }
}

impl Ide {
    /// The window, with the settings of the user.
    pub fn new(ctx: &egui::Context, mut prefs: Prefs) -> Ide {
        let platform = craft_keymap::egui::platform(ctx);
        let keymap = keys::keymap(platform);
        let (workspace, mut folded) = areas::restored(prefs.layout.as_ref(), &prefs.empty_areas);
        folded.extend(&prefs.folded);
        let workspace = Arc::new(workspace);
        let areas = areas::Areas::new(folded, &prefs.icons_off, &prefs.empty_areas, workspace.layout());
        let prefs_changed = prefs.take_fields();
        let settings = Stores::of_user(&prefs.settings).values();
        language::give();
        kit_i18n::set_language(language::named(&settings.language, kit_i18n::Lang::EN));
        ctx.set_theme(if settings.dark { egui::Theme::Dark } else { egui::Theme::Light });
        kit_shell::theme::install(ctx, kit_shell::theme::Look::named(&settings.look).unwrap_or_default());
        Ide {
            installed_look: settings.look.clone(),
            settings,
            system: Map::new(),
            system_language: kit_i18n::Lang::EN,
            settings_seen: None,
            settings_due: 0,
            settings_kept: None,
            settings_dialog: settings_dialog::Dialog::default(),
            settings_window: None,
            settings_since: 0,
            agent_questions: agents::Questions::default(),
            consent_questions: agents::Consents::default(),
            projects_to_keep: Vec::new(),
            run_on: None,
            examples: false,
            last_file: None,
            last_by_default: false,
            simulations: running::Simulations::default(),
            starting: None,
            agent_view: agent_view::AgentView::default(),
            connects_agents: false,
            reaches_hardware: false,
            run_panel_shown: false,
            connect: connect::Connect::default(),
            export: export::Dialog::default(),
            checks_updates: false,
            updates: updates::Notice::default(),
            report: report::Form::default(),
            sends_reports: report::Sends::default(),
            machine: Machine::default(),
            unskip: false,
            prefs,
            prefs_changed,
            workspace,
            areas,
            column: column::Column::default(),
            opens_windows: false,
            craft_theme: None,
            craft_sizes: Arc::new(kit_shell::theme::sizes()),
            windows: Vec::new(),
            window_places: HashMap::new(),
            specs: Tracked::default(),
            dock_shown: Tracked::default(),
            menu_bar: Tracked::default(),
            catalog: None,
            foreign: None,
            command_states: Tracked::default(),
            catalog_generation: 0,
            platform,
            menu_words: Arc::new(table::menu_words(&keymap)),
            craft_words: kit_shell::words::Words::default(),
            words_language: kit_i18n::language(),
            keymap,
            // Ctrl+C, Ctrl+X and Ctrl+V reach the keymap, which runs them on the canvas alone (notation 2.6); a text field
            // keeps them.
            dispatcher: dispatch::Dispatcher::default(),
            palette: Palette::default(),
            palette_in: None,
            card: Card::default(),
            project: None,
            session: 0,
            generation: 0,
            in_memory: false,
            asked: Vec::new(),
            drawn: HashMap::new(),
            blocks: HashMap::new(),
            panels: HashMap::new(),
            texts: HashMap::new(),
            type_views: HashMap::new(),
            pages: library_page::Pages::default(),
            linking: linking::Linking::default(),
            changed_libraries: Vec::new(),
            changed_page: None,
            recovery: None,
            recovery_asked: false,
            callables: panels::Callables::default(),
            inspected: HashMap::new(),
            help: foot::Keyboard::default(),
            help_on: help_on::Follow::default(),
            problems: problems::Problems::default(),
            new_function: panels::NewFunction::default(),
            project_tree: project::Tree::default(),
            search: search::Search::default(),
            find: None,
            renaming: panels::Renaming::default(),
            renamed: None,
            deleting: Vec::new(),
            moving: moving::Moving::default(),
            creating: None,
            open_created: None,
            kinds: kinds(),
            asking_show: None,
            brought: None,
            focus: None,
            root_focused: true,
            placing: Vec::new(),
            dragged: false,
            ordering: None,
            raise: None,
            opening: detached::Opening::default(),
            reopening: reopen::Reopening::default(),
            native: HashSet::new(),
            places_seen: HashMap::new(),
            dock_at: egui::Vec2::ZERO,
            history: History::default(),
            pending: Vec::new(),
            edits: Vec::new(),
            field_edits: Vec::new(),
            inspector_renames: Vec::new(),
            reselect_renamed: Vec::new(),
            copying: Vec::new(),
            pasting: Vec::new(),
            paste_asked: None,
            templates: Vec::new(),
            units: Vec::new(),
            constants: Vec::new(),
            messages: messages::Messages::default(),
            lasting: Vec::new(),
            canvas_rect: None,
            canvas_focus: None,
            keyboard: None,
            by_keyboard: false,
            keys_to: None,
            landed: None,
            keys_on: None,
            divider_held: None,
            panel_focus: None,
            panel_last: None,
            panel_edits: Vec::new(),
            panel_naming: HashMap::new(),
            canvas_gesture: None,
            gesture_said: None,
            waiting: None,
            text_focus: None,
            text_last: false,
            saving: None,
            save_from: None,
            run_from: None,
            run_said_of: None,
            project_raised: false,
            led: None,
            followers: Vec::new(),
            step_in: None,
            inspector_typing: false,
            pointer: None,
            quick: None,
            arms: None,
            fields: None,
            values: None,
            picks: None,
            types: None,
            untyped: None,
            selecting: Vec::new(),
            search_selecting: Vec::new(),
            selected_in: None,
            running: None,
            panel_values: None,
            operator: operator::OperatorWindow::default(),
            operator_closed: None,
            settings_asked: Vec::new(),
            panel_shown: HashMap::new(),
            panel_values_wanted: false,
            now: 0.0,
            loaders: false,
            outcomes: HashMap::new(),
        }
    }

    /// The canvas of the function shown, and where it was painted last: for the measure of the frames of the app.
    pub fn shown_canvas(&mut self, function: &str) -> Option<(&mut Canvas, Option<egui::Rect>)> {
        let rect = self.canvas_rect;
        self.drawn.get_mut(function).map(|drawn| (&mut drawn.canvas, rect))
    }

    /// The settings of the user, as the window holds them now.
    pub fn prefs(&self) -> Prefs {
        Prefs {
            layout: Some(areas::to_save(&self.workspace)),
            folded: self.areas.folded().clone(),
            icons_off: self.areas.off().to_vec(),
            empty_areas: self.areas.sizes_of_empty(self.workspace.layout()),
            ..self.prefs.clone()
        }
    }

    /// Whether the settings changed since the last call: the app writes them.
    pub fn take_prefs_changed(&mut self) -> bool {
        std::mem::take(&mut self.prefs_changed)
    }

    /// Whether the history of the project shown has nothing to undo or redo, as the window last read it: the web page
    /// asks before another project replaces one that changed (ide.md 12).
    pub fn history_is_empty(&self) -> bool {
        self.history.undo.is_none() && self.history.redo.is_none()
    }

    /// Whether a text typed in a field, or in a view `Text` open, is not written yet: closing the window to install an update stops it (ide.md 2),
    /// and the web page asks before it goes (ide.md 12).
    pub fn holds_text(&self, view: &Published) -> bool {
        let open = |file: &str| {
            let detached = view.detached.iter().filter_map(WindowShown::tab);
            view.opened.iter().cloned().chain(detached).any(|tab| file_of_opened(view, &tab) == Some(file))
        };
        self.holds_unwritten() || self.texts.iter().any(|(file, editing)| editing.dirty() && open(file))
    }

    /// The detached function whose window has focus, if it still is detached: the window of the project otherwise.
    pub fn focused(&self, view: &Published) -> Option<String> {
        self.focus.as_ref().and_then(Opened::function).filter(|function| view.is_detached(function)).map(str::to_owned)
    }

    /// [`Ide::focused`]; from the column, the detached function where the user works.
    fn working_function(&self, view: &Published) -> Option<String> {
        self.working().and_then(Opened::function).filter(|function| view.is_detached(function)).map(str::to_owned)
    }

    /// The layout of the dock now, with the tabs and the detached windows that the settings do not keep: for the tests.
    pub fn layout(&self) -> &craft_behavior::dock::Layout<Pane> {
        self.workspace.layout()
    }

    /// The panes in a floating window of the dock, as its layout holds them now: the detached tabs.
    pub fn floating(&self) -> Vec<Pane> {
        pane::floating(self.workspace.layout())
    }

    /// The zoom of the canvas of `function` (1 for 100 %) and the point of its drawing at the top-left corner, in units.
    pub fn viewport(&self, function: &str) -> Option<(f32, egui::Vec2)> {
        self.drawn.get(function).map(|drawn| drawn.canvas.viewport())
    }

    /// The questions about the agents attached that wait for the user, as the app holds them (ide.md 8).
    pub fn set_agent_questions(&mut self, questions: Vec<agents::Question>) {
        self.agent_questions.set(questions);
    }

    /// Keeps Work here for `client` started in `folder` on `project` (`ai.projects`): the app says so once the agent was
    /// taken by this window, for an answer that asked to keep it (ide.md 8).
    pub fn keep_project(&mut self, client: &str, folder: &str, project: &str) {
        self.projects_to_keep.push((client.to_owned(), folder.to_owned(), project.to_owned()));
    }

    /// The questions about what the runs of the agents reach, as the app holds them (io.md 4).
    pub fn set_consent_questions(&mut self, questions: Vec<labcraft_engine::consent::Asked>) {
        self.consent_questions.set(questions);
    }

    /// Whether a question about what a run of an agent reaches waits for the user.
    pub fn consent_asked(&self) -> bool {
        self.consent_questions.any()
    }

    /// The project is a copy of the examples of the start page: until the user chooses a bench, each example runs on its
    /// own (ide.md 10).
    pub fn set_examples(&mut self, examples: bool) {
        self.examples = examples;
    }

    /// The bench the runs of `function` run on (ide.md 4): the one chosen in `Run`; until the user chooses, the simulation
    /// file of the example that `function` is, in a copy of the examples, else [`default_bench`] (#578: real time is the
    /// default, and a project that has a simulated bench does not reach the hardware by surprise). Real hardware where the
    /// host has no native library, said No simulation.
    pub fn bench(&self, function: Option<&str>) -> running::RunOn {
        if !self.reaches_hardware {
            return running::RunOn::RealHardware;
        }
        self.run_on.clone().unwrap_or_else(|| default_bench(&self.simulations.files, function.filter(|_| self.examples)))
    }

    /// Where a run of the function shown would go (ide.md 2): none until the simulation files are known, where the bench
    /// could be the hardware for want of knowing them. Only Real hardware, reached, is tinted. A simulation file chosen
    /// and gone is said so, as a run would say it. While the operator window is open, which always runs in real time, Real
    /// hardware chosen and reached is said so, tinted, whatever the clock of the toolbar (#605).
    fn bench_segment(&self, function: Option<&str>, operator: bool) -> Option<Segment> {
        if self.reaches_hardware && !self.simulations.known {
            return None;
        }
        let real_time = self.settings.real_time;
        // The clock a run that would reach the bench runs on: the operator window always runs in real time.
        let clock = real_time || operator;
        let bench = self.bench(function);
        let segment = Segment::new(bench.short(clock, self.reaches_hardware)).command(REVEAL_RUN);
        Some(match &bench {
            running::RunOn::File(file) if !self.simulations.files.contains(file) => Segment::new(tl!("Simulation file gone"))
                .command(REVEAL_RUN)
                .hover(tf!("The simulation file `{file}` is gone: choose what a run goes on in {run}", file, run = tl!("Run"))),
            running::RunOn::File(file) => {
                segment.hover(tf!("A run goes to the simulation {file}: click to show the {run} panel", file, run = tl!("Run")))
            }
            running::RunOn::RealHardware if !real_time && bench.reaches(clock, self.reaches_hardware) => segment.warn().hover(tf!(
                "The operator window runs in real time and reaches the real instruments; a run of this window, on the simulated clock, \
                 reaches none. Click to show the {run} panel",
                run = tl!("Run"),
            )),
            running::RunOn::RealHardware if bench.reaches(clock, self.reaches_hardware) => {
                segment.warn().hover(tf!("A run goes to the real instruments and devices: click to show the {run} panel", run = tl!("Run")))
            }
            running::RunOn::RealHardware => segment.hover(tf!("A run reaches no instrument: click to show the {run} panel", run = tl!("Run"))),
        })
    }

    /// What the window says of the bench of `function`, on the clock of the toolbar: Real hardware only where a run reaches it.
    fn bench_label(&self, function: &str, real_time: bool) -> String {
        self.bench(Some(function)).label(real_time, self.reaches_hardware)
    }

    /// The bench the user chose, in `Run` or in the menu, `function` shown; the simulation file it leaves is kept as the one
    /// chosen last.
    fn choose_bench(&mut self, function: Option<&str>, on: running::RunOn) {
        if let running::RunOn::File(file) = self.bench(function) {
            self.last_file = Some(file);
            self.last_by_default = self.run_on.is_none();
        }
        self.run_on = Some(on);
    }

    /// The user's answers to the questions about the agents, since the last call.
    pub fn take_agent_answers(&mut self) -> Vec<(u64, agents::Answer)> {
        self.agent_questions.take_answers()
    }

    /// The agents attached, as the app holds them (ide.md 8): the pill shows them.
    pub fn set_agents(&mut self, connected: Vec<agents::Connected>) {
        self.agent_view.connected = connected;
    }

    /// What the user asked of the agents attached, from the pill, since the last call.
    pub fn take_agent_asks(&mut self) -> Vec<agents::Asked> {
        std::mem::take(&mut self.agent_view.asked)
    }

    /// Whether the window shows anything of the agents (ide.md 8): with a project whose session serves them, and AI on.
    fn agents_shown(&self, host: Option<&dyn Host>) -> bool {
        host.is_some_and(Host::serves_agents) && self.settings.ai
    }

    /// The app connects MCP clients to LabCraft (`Connect an AI agent`, ide.md 8): the desktop says so once.
    pub fn set_connects_agents(&mut self, connects: bool) {
        self.connects_agents = connects;
    }

    /// The session of the app runs programs with the native libraries, on the simulator and on real hardware (io.md 9):
    /// the desktop says so once; the web, whose session has none, does not, and `Run` offers no simulation file.
    pub fn set_reaches_hardware(&mut self, reaches: bool) {
        self.reaches_hardware = reaches;
    }

    /// The app asks GitHub for a newer release (ide.md 2): the desktop says so once, and `Help` gets `Check for updates`.
    pub fn set_checks_updates(&mut self, checks: bool) {
        self.checks_updates = checks;
    }

    /// The computer that a report names (ide.md 2): the app says it once, to its session too.
    pub fn set_machine(&mut self, machine: Machine) {
        self.machine = machine;
    }

    /// The app sends a report itself (ide.md 2): the desktop says so once, or that this computer does not.
    pub fn set_sends_reports(&mut self, sends: report::Sends) {
        self.sends_reports = sends;
    }

    /// What `Send` came to: said in the form, or in the status bar when it closed meanwhile.
    pub fn report_sent(&mut self, end: Result<(), report::NotSent>) {
        if let Some(says) = self.report.sent_to(&mut self.prefs.report, end) {
            self.messages.say_in(None, Kind::Sent { failed: end.is_err() }, says);
        }
        self.prefs_changed = true;
    }

    /// Opens the form of a report on `error`, which the user reports, else on the last one: a bug of LabCraft in `Problems`, or what
    /// the status bar said a short time ago. `file`: the one of that error, offered in place of the one shown.
    fn open_report(&mut self, error: Option<&str>, file: Option<String>, view: &Published) {
        // The form is in the window of the project, which may be behind the one where it was asked.
        self.project_raised |= self.messages.here.is_some();
        let bug = view.report.as_ref().and_then(|report| report.diagnostics().iter().find(|found| found.code() == labcraft_types::Code::Lc0099));
        let last = bug.map(labcraft_types::printed::diagnostic_line).or_else(|| self.messages.last_error(self.now).map(str::to_owned));
        let file = file.or_else(|| self.target(view).tab().and_then(|tab| file_of_opened(view, &tab).map(str::to_owned)));
        self.report.open(&mut self.prefs.report, error.or(last.as_deref()), error.is_some(), file);
        self.prefs_changed = true;
    }

    /// Whether the checks at start and each day run: `updates.check` (commands.md 9.7).
    pub fn checks_updates_by_itself(&self) -> bool {
        self.checks_updates && self.settings.update_checks
    }

    /// What a check for a newer release came to (ide.md 2): `asked` by `Help > Check for updates`, which answers in its
    /// dialog; the others change only the button of the top bar.
    pub fn update_found(&mut self, found: updates::Found, asked: bool) {
        if self.updates.found(found, asked, &self.settings.skipped) {
            self.unskip = true;
        }
    }

    /// How far the download of the MSI is (ide.md 2, `Install now`): bytes done, and all of them when known.
    pub fn update_downloading(&mut self, done: u64, total: Option<u64>) {
        self.updates.downloading(done, total);
    }

    /// The MSI is there, and the Windows Installer is being started (ide.md 2, `Install now`): too late for `Cancel`.
    pub fn update_starting(&mut self) {
        self.updates.starting();
    }

    /// Whether the app opens again after `Install now`, as its dialog says before it goes on (ide.md 2).
    pub fn set_opens_after_update(&mut self, opens: bool) {
        self.updates.opens_again = opens;
    }

    /// Why `Install now` stopped, said in its dialog.
    pub fn update_failed(&mut self, why: Said) {
        self.updates.install_failed(why);
    }

    /// What closing the window to install a newer version stops, as its dialog says before it goes on (ide.md 2).
    fn update_stops(&self, view: &Published) -> Vec<String> {
        let mut stops = Vec::new();
        if self.running.is_some() {
            stops.push(tl!("the run going").to_owned());
        }
        if view.operator.as_ref().is_some_and(|published| self.operator_closed != Some(published.generation)) {
            stops.push(tl!("the operator window, and its run").to_owned());
        }
        if self.holds_text(view) {
            stops.push(tl!("a text typed and not written").to_owned());
        }
        if !self.agent_view.connected.is_empty() {
            stops.push(tl!("the agents attached: close their MCP clients too, or the installer may not replace their server").to_owned());
        }
        stops
    }

    /// What `Connect an AI agent` did, a line for each client (mcp.md 9), shown until the user closes it.
    pub fn connected_clients(&mut self, lines: Vec<Said>) {
        self.connect = connect::Connect::Done(lines);
    }

    /// The session writes the picture of a diagram: the status bar says where it is, or why it could not be written.
    pub fn exporting(&mut self, reply: Reply) {
        self.pending.push(("diagram.export".to_owned(), reply));
    }

    /// The function that `Export the diagram…` acts on in a window, or why it does not: an export never shows a drawing that is not
    /// that of the file.
    fn exportable<'a>(&self, shown: &'a WindowShown) -> Result<&'a str, &'static str> {
        let function = shown.function.as_deref().ok_or(en!("Open a function first"))?;
        if self.in_memory {
            Err(catalog::EXPORT_IN_MEMORY)
        } else if shown.kept || !shown.drawn {
            Err(en!("This function does not draw now: see Problems"))
        } else {
            Ok(function)
        }
    }

    /// Whether the window offers `Connect an AI agent` and the commands about the agents: where it shows something of
    /// AI, with a project or not.
    fn offers_agents(&self) -> bool {
        self.connects_agents && self.settings.ai
    }

    /// The agent attached that a command names (`agents.*`, #298).
    fn agent_named(&self, name: Option<&str>) -> Result<agents::Connected, Said> {
        agents::named(&self.agent_view.connected, name).cloned()
    }

    /// The switch of AI (`ai.enabled`, ide.md 8): off, the app refuses the agents on its channel.
    pub fn ai_enabled(&self) -> bool {
        self.settings.ai
    }

    /// Says why a command or a gesture was refused, or a failure that the app met: once, in the status bar (ide.md 2). A
    /// problem that lasts is for [`Ide::set_lasting`].
    pub fn say(&mut self, problem: Said) {
        self.messages.say(Kind::Refusal, problem);
    }

    /// Says something done where the user does not look, such as where a copy was made.
    pub fn tell(&mut self, done: Said) {
        self.messages.say(Kind::Tip, done);
    }

    /// Says how a run ended, or why it did not start, in the window where it was started: a click on the message shows `Run`, or the node that
    /// lost an error.
    fn say_run(&mut self, function: &str, told: running::Told) {
        let running::Told { failed, how, lost } = told;
        let kind = Kind::Run { failed, lost: lost.is_some() };
        self.run_said_of = Some((function.to_owned(), lost));
        self.messages.say_in(self.run_from.clone(), kind, says!("Run {function}: {how}", function, how));
    }

    /// Whether the user sees the end of a run of `function` in the panel `Run`, from the window where they started it.
    fn sees_end_of(&self, function: &str, view: &Published) -> bool {
        self.run_from.is_none() && self.areas.shows(self.workspace.layout(), &Pane::Run) && self.followed(view).function.as_deref() == Some(function)
    }

    /// A problem of LabCraft that lasts, a line at the top of `Problems`, and on the start page without a project; none
    /// once it is solved.
    pub fn set_lasting(&mut self, what: Lasting, notice: Option<Notice>) {
        self.messages.set_lasting(what, notice);
    }

    /// The keys of the store of the user as they are now, read again by the app (commands.md 9.7).
    pub fn set_user_settings(&mut self, keys: Map<String, Value>, host: Option<&dyn Host>) {
        self.prefs.settings = keys;
        if let Some(host) = host {
            self.give_settings(host, host.snapshot().view.settings.given);
        }
    }

    /// What the system asks for, by key of the user (commands.md 9.7): the default of a key that the user did not set, followed
    /// from now on and never kept as theirs (architecture.md 11.5).
    pub fn set_system(&mut self, asked: Map<String, Value>) {
        if self.system == asked {
            return;
        }
        self.system = asked;
        // No project holds one of these keys: those of the user are enough.
        let now = self.over_system(Stores::of_user(&self.prefs.settings)).values();
        self.apply(Values { dark: now.dark, reduced_motion: now.reduced_motion, ..self.settings.clone() });
    }

    /// The window speaks the language of the system while `appearance.language` is `auto`.
    pub fn follow_system_language(&mut self) {
        self.system_language = kit_i18n::of_the_system();
        self.speak();
    }

    /// The texts of this thread, in the language of the settings.
    fn speak(&self) {
        kit_i18n::set_language(language::named(&self.settings.language, self.system_language));
    }

    /// `stores` with what the system asks for.
    fn over_system(&self, stores: Stores) -> Stores {
        Stores { system: self.system.clone(), ..stores }
    }

    /// Gives the session the keys of the user, `given` times given them until now.
    fn give_settings(&mut self, host: &dyn Host, given: u64) {
        host.set_user_settings(&self.prefs.settings);
        // A session that was given none is a new one: its count starts again.
        self.settings_due = if given == 0 { 1 } else { self.settings_due.max(given) + 1 };
    }

    /// The problems of LabCraft that last (ide.md 2): those of the app, the settings of the project that do not read, those that
    /// the snapshot gives, and the texts that did not read, kept until the view `Text` takes them back or discards them.
    fn lasting_now(&self, view: &Published, snapshot: &Snapshot) -> Vec<Notice> {
        let settings = view.settings.unread.as_ref().map(|why| {
            let folder = snapshot.project.as_ref().filter(|_| !self.in_memory);
            Notice {
                text: says!("`{file}` does not read ({why}): the settings of the project are not used", file = keyed::PROJECT_FILE, why),
                offer: folder.map(|folder| Offer::OpenFile(std::path::Path::new(folder).join(keyed::PROJECT_FILE))),
            }
        });
        // The view `Text` of a file that is gone cannot offer it back.
        let there = |file: &str| view.functions.iter().any(|listed| listed.file == file) || view.types.iter().any(|listed| listed.file == file);
        let kept = self.texts.values().filter(|editing| editing.recovered.is_some()).map(|editing| editing.file.as_str());
        let mut kept: Vec<&str> = kept.filter(|file| there(file)).collect();
        kept.sort_unstable();
        let texts = kept.into_iter().map(|file| Notice {
            text: says!("A text of `{file}` that did not read was kept: its view {view} offers it back", file, view = says!("Text")),
            offer: Some(Offer::ShowText(file.to_owned())),
        });
        self.messages.lasting(self.settings.ai).cloned().chain(settings).chain(snapshot.notices.iter().cloned()).chain(texts).collect()
    }

    /// What the settings give, from the session with a project, else from those the window keeps: the canvases follow
    /// them, and the keys of the user that the session changed are kept (commands.md 9.7).
    fn follow_settings(&mut self, view: &Published, host: Option<&dyn Host>) {
        let settings = match host {
            Some(host) => {
                if self.settings_seen.as_ref().is_some_and(|seen| Arc::ptr_eq(seen, &view.settings)) {
                    return;
                }
                if view.settings.given > 0 && view.settings.given < self.settings_due {
                    return;
                }
                self.settings_seen = Some(view.settings.clone());
                self.settings_kept = None;
                if view.settings.given > 0 {
                    if view.settings.user != self.prefs.settings {
                        self.prefs.settings.clone_from(&view.settings.user);
                        self.prefs_changed = true;
                    }
                    self.over_system(Stores::clone(&view.settings)).values()
                } else {
                    // A session that does not hold the keys of the user yet, a new one or a worker started again: given.
                    self.give_settings(host, 0);
                    self.window_stores(view).values()
                }
            }
            None => {
                // The start page: the keys change only by `write_setting`.
                if self.settings_kept.as_ref() == Some(&self.prefs.settings) {
                    return;
                }
                self.settings_seen = None;
                self.settings_kept = Some(self.prefs.settings.clone());
                self.over_system(Stores::of_user(&self.prefs.settings)).values()
            }
        };
        self.apply(settings);
    }

    /// The window follows `settings`, and its canvases with it.
    fn apply(&mut self, settings: Values) {
        if settings == self.settings {
            return;
        }
        for drawn in self.drawn.values_mut() {
            drawn.canvas.set_reduced_motion(settings.reduced_motion);
            drawn.canvas.set_whole_pixels(settings.whole_pixels);
            drawn.canvas.set_values_shown(settings.values_shown);
        }
        let speaks_another = settings.language != self.settings.language;
        self.settings = settings;
        if speaks_another {
            self.speak();
        }
    }

    /// The keys the window keeps, with those of the project the session read.
    fn window_stores(&self, view: &Published) -> Stores {
        self.over_system(Stores { project: view.settings.project.clone(), ..Stores::of_user(&self.prefs.settings) })
    }

    /// Writes a setting in the store of the user: by `settings.set` with a project, in the settings the window keeps
    /// without one (the start page).
    fn set_setting(&mut self, key: &str, value: Value, host: Option<&dyn Host>, view: &Published, outward: &mut Vec<Outward>) {
        // A toggle whose key the project holds is not enabled, from the menus, the palette or a shortcut (ide.md 2).
        if host.is_some() && view.settings.project.contains_key(key) {
            self.say(says!("The project holds `{key}`: change it in {settings}", key, settings = says!("Settings")));
            return;
        }
        self.write_setting(key, value, false, host, view, outward);
    }

    fn write_setting(&mut self, key: &str, value: Value, project: bool, host: Option<&dyn Host>, view: &Published, outward: &mut Vec<Outward>) {
        if host.is_some() {
            let scope = if project { "project" } else { "user" };
            // Held at once too: a second write before the session publishes builds on this one (`ai.policies`, `ai.projects`).
            if !project {
                let held = if value.is_null() { None } else { Some(value.clone()) };
                if keyed::set_user(&mut self.prefs.settings, key, held).is_ok() {
                    self.prefs_changed = true;
                }
            }
            // Turned off from the window of a function, which goes: its tab is in the window of the project.
            self.project_raised |= key == keyed::FUNCTIONS_IN_WINDOWS && view.in_windows && value != json!(true) && self.messages.here.is_some();
            self.run(CommandRef::with_params("settings.set", json!({ "key": key, "value": value, "scope": scope })), host, view, outward);
            return;
        }
        let value = if value.is_null() { None } else { Some(value) };
        match keyed::set_user(&mut self.prefs.settings, key, value) {
            Ok(_) => self.prefs_changed = true,
            Err(why) => self.say(says!("{settings}: {why}", settings = says!("Settings"), why = Said::message(why))),
        }
    }

    fn theme(&self) -> Theme {
        if self.settings.dark { Theme::Dark } else { Theme::Light }
    }

    /// The look of the preferences; a name it does not know is the default.
    fn look(&self) -> kit_shell::theme::Look {
        kit_shell::theme::Look::named(&self.settings.look).unwrap_or_default()
    }

    /// What the window shows that `Run` and `Problems` are on: the one that led to them, else the one that has focus.
    fn followed<'a>(&self, view: &'a Published) -> &'a WindowShown {
        window_of(view, self.led.as_ref().or_else(|| self.working()))
    }

    /// What the window that has focus shows: its detached window, else the window of the project. The column shows no function:
    /// from there, the one where the user works.
    fn target<'a>(&self, view: &'a Published) -> &'a WindowShown {
        window_of(view, self.working())
    }

    /// Before the app ends, once no frame comes any more: the documentation typed in a view `Type`, and a field of the page of a
    /// library, are written, as when their tab closes.
    /// Waits for the session to read its file, which a thread of the web cannot do.
    pub fn before_exit(&mut self, host: &dyn Host) {
        self.type_views.values_mut().for_each(|form| form.finish(host));
        self.pages.finish(host);
    }

    /// Before each frame, from eframe's `raw_input_hook` (the desktop app, the web page, and the tests between frames):
    /// the commands the Craft runtime fired since the frame before (an entry of a menu, a row of the menu of a panel)
    /// are asked for, to run with the keys of the next frame; the runtime gets the window's commands and their states,
    /// and the appearance, for this frame.
    pub fn before_input(&mut self, ctx: &egui::Context) {
        use craft_ui_contract::runtime::commands::{CommandInput, FirePhase};
        use craft_ui_contract::runtime::env::{RootEnv, Scale};
        use craft_ui_contract::runtime::frame::FrameInput;
        if self.foreign.is_none()
            && let (Some(runtime), Some(own)) = (craft_ui_contract::runtime::commands::keymap(ctx), &self.catalog)
        {
            self.foreign = Some(keys::foreign_commands(&runtime, own));
            self.make_catalog(true);
        }
        let look = self.look();
        if self.craft_theme.as_ref().is_none_or(|(made, _)| *made != look) {
            self.craft_theme = Some((look, [kit_shell::theme::craft(look), kit_shell::theme::menus(look)]));
        }
        let theme = self.craft_theme.as_ref().and_then(|(_, [window, _])| window.clone());
        let words = self.craft_words.host(APP);
        craft_ui_shell::shell::embed::before_input(ctx, |output| {
            // Only the window's own commands: a command of another Craft crate is nothing here.
            let own = |id: &str| self.catalog.as_ref().is_some_and(|catalog| catalog.defs().iter().any(|def| def.command.id == id));
            let fired = output.fired.into_iter().filter(|fired| fired.phase == FirePhase::Press && own(&fired.command.id));
            // The pointer is on the menu, not where the list of quick insertion goes.
            self.asked.extend(fired.map(|fired| match fired.command.id.as_str() {
                keys::QUICK_INSERT => CommandRef::with_params(keys::QUICK_INSERT, json!({ "menu": true })),
                _ => fired.command,
            }));
            let mode = if self.settings.dark { craft_theme::ModeChoice::Dark } else { craft_theme::ModeChoice::Light };
            let motion = if self.settings.reduced_motion { craft_behavior::MotionMode::Reduced } else { craft_behavior::MotionMode::Full };
            let mut commands = CommandInput::new().states(&self.command_states);
            if let Some(catalog) = &self.catalog {
                commands = commands.catalog(catalog.clone());
            }
            // The interface grows with the text size of the desktop, which X11 puts in the scale of the window.
            let mut root = RootEnv::new().mode(mode).motion(motion).scale_over_window(Scale::default());
            root.sizes = Arc::clone(&self.craft_sizes);
            // The × of a tab with no square under the pointer, which would touch the edge of its plate.
            root.values.set(craft_ui_widgets::tabs::TabCloseLook::Glyph);
            let mut frame = FrameInput::new(if let Some(theme) = theme { root.library_theme(theme) } else { root }).commands(commands);
            frame.host = words;
            frame
        });
    }

    /// The commands of the window for the Craft runtime, made again from the keymap and the menus. Unless `silenced`
    /// changed, a change of the states alone (Undo enabled, Run greyed) keeps the catalog and its generation, from which
    /// the runtime builds its keymap again.
    fn make_catalog(&mut self, silenced_changed: bool) {
        let silenced = self.foreign.as_deref().unwrap_or_default();
        let (catalog, states) = keys::runtime_catalog(&self.keymap, &self.menu_bar, silenced, self.catalog_generation + 1);
        self.command_states = Tracked::new(states);
        let same = matches!((&self.catalog, &catalog), (Some(old), Some(new)) if old.defs() == new.defs());
        if silenced_changed || !same {
            self.catalog_generation += 1;
            self.catalog = catalog;
        }
    }

    /// The commands of the keys pressed in the viewport of `ctx`: the window of the project, or a detached window of the
    /// system.
    fn key_hits(&mut self, ctx: &egui::Context, view: &Published) -> Vec<CommandRef> {
        // The canvas takes the keyboard, but is no text field: its keys are the window's (notation 2.6). Asked of egui each
        // frame, since another widget, a tab or a window can take the focus without the canvas being drawn again.
        if self.canvas_focus.as_ref().is_some_and(|(_, id)| !ctx.memory(|memory| memory.has_focus(*id))) {
            self.canvas_focus = None;
        }
        if self.panel_focus.as_ref().is_some_and(|(_, id)| !ctx.memory(|memory| memory.has_focus(*id))) {
            self.panel_focus = None;
        }
        // Neither a line of `Project`, of `Problems` or of the form of a type nor the toggle of a view takes text.
        self.keys_on = self.keys_on.filter(|id| ctx.memory(|memory| memory.has_focus(*id)));
        self.help_on.follow(ctx, self.list_with_keyboard(ctx), self.palette.is_open());
        let typing = self.typing(ctx);
        self.text_focus = self.text_in_focus(ctx).map(str::to_owned);
        self.text_last = self.text_focus.is_some() || (self.text_last && self.canvas_focus.is_none());
        let panel = match (&self.canvas_focus, &self.text_focus) {
            (Some(_), _) => Some(keys::DIAGRAM_SCOPE),
            // The view `Panel` takes the keys of the canvas, and keeps those that edit it (`Ide::panel_key`).
            (None, _) if self.panel_focus.is_some() => Some(keys::DIAGRAM_SCOPE),
            (None, Some(_)) => Some(keys::TEXT_SCOPE),
            (None, None) => None,
        };
        let asked = self.asked_paste(ctx).map(|(function, text, at)| {
            let at = at.map(|at| [at.x, at.y]);
            CommandRef::with_params(keys::PASTE, json!({ "function": function, "text": text, "menu": true, "at": at }))
        });
        // A dialog in front takes the keys of the window (ide.md 2, "Dialogs"), but the keys of the command palette, which opens
        // over the dialog, and the key of `Abort`: a question comes up by itself, and the run may drive a real instrument. The
        // palette in front gives the window its keys back.
        let dialog = ctx.memory(|memory| memory.top_modal_layer()).is_some_and(|layer| layer != Palette::layer());
        // A wire by clicks takes Backspace for its last bend; Delete gives it up first, then empties its terminal as the
        // command does (notation 2.7; decision of the owner, 2026-12-17).
        if !dialog
            && let Some(canvas) = self.canvas_focus.as_ref().and_then(|(function, _)| self.drawn.get_mut(function)).map(|drawn| &mut drawn.canvas)
            && canvas.wiring_by_clicks()
        {
            if ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Backspace)) {
                canvas.take_bend_away();
            }
            // A branch given up deletes nothing.
            if ctx.input(|input| input.key_pressed(egui::Key::Delete)) && !canvas.give_up_wire() {
                ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Delete));
            }
        }
        // The palette in front keeps the keyboard from the help, which is behind it.
        let palette = self.palette.is_open();
        let accept = |command: &CommandRef| match command.id.as_str() {
            keys::PALETTE | keys::STOP => true,
            keys::HELP => !dialog && !palette,
            _ => !dialog,
        };
        let hits = ctx.input_mut(|input| self.dispatcher.dispatch(input, &self.keymap, &Active { panel, contexts: &[], typing }, &accept));
        if hits.iter().any(|hit| hit.command.id == keys::HELP) {
            let window = self.focused(view);
            let line = self.line_on(view);
            self.help_on.ask(ctx, window.as_deref(), line);
        }
        if hits.iter().any(|hit| hit.command.id == keys::PALETTE) {
            let line = self.line_on(view);
            self.help_on.palette_opened(line);
        }
        let by_mouse = if dialog { None } else { mouse_jump(ctx) };
        // Ctrl+V brings the text of the clipboard with it.
        let commands = hits.into_iter().map(|hit| match hit.pasted {
            Some(text) if hit.command.id == keys::PASTE => CommandRef::with_params(keys::PASTE, json!({ "text": text })),
            _ => hit.command,
        });
        asked.into_iter().chain(commands).chain(by_mouse.map(CommandRef::new)).collect()
    }

    /// The file of the view `Text` that has the keyboard in the viewport of `ctx`.
    fn text_in_focus(&self, ctx: &egui::Context) -> Option<&str> {
        let has_it = |editing: &&text::Editing| editing.field_id.is_some_and(|id| ctx.memory(|memory| memory.has_focus(id)));
        self.texts.values().find(has_it).map(|editing| editing.file.as_str())
    }

    /// Whether a text field has the keyboard.
    fn typing(&self, ctx: &egui::Context) -> bool {
        let no_text = self.canvas_focus.is_some()
            || self.panel_focus.is_some()
            || self.keys_on.is_some()
            || self.list_with_keyboard(ctx).is_some()
            || self.search.has_keyboard(ctx)
            || self.form_has_keyboard(ctx);
        ctx.egui_wants_keyboard_input() && !no_text
    }

    /// The list of which a line has the keyboard.
    fn list_with_keyboard(&self, ctx: &egui::Context) -> Option<Pane> {
        let of_problems = || self.problems.has_keyboard(ctx).then_some(Pane::Problems);
        self.project_tree.has_keyboard(ctx).then_some(Pane::Project).or_else(of_problems)
    }

    /// Whether a line of the form of a type has the keyboard.
    fn form_has_keyboard(&self, ctx: &egui::Context) -> bool {
        self.type_views.values().any(|form| form.has_keyboard(ctx))
    }

    /// A field open in the viewport of `ctx` when these commands take the user back or forward is left as by a click elsewhere: it
    /// enters its text while its function still shows. With nowhere to go, it stays open.
    fn leave_field(&mut self, ctx: &egui::Context, commands: &[CommandRef], view: &Published) {
        let goes = |command: &CommandRef| {
            let way = match command.id.as_str() {
                keys::BACK => Way::Back,
                keys::FORWARD => Way::Forward,
                _ => return false,
            };
            !self.jumping() && view.jumps.next(way, self.standing(view).as_ref()).is_some()
        };
        if commands.iter().any(goes)
            && self.typing(ctx)
            && let Some(field) = ctx.memory(|memory| memory.focused())
        {
            ctx.memory_mut(|memory| memory.surrender_focus(field));
            // No view has the keyboard until the place gone to takes it (`keys_to`).
            self.keyboard = None;
        }
    }

    /// Changes the layout of the dock as the window asks: all of it is allowed, where a gesture is not ([`areas::Rules`]).
    fn dock_apply(&mut self, action: Action<Pane>) -> Result<Vec<Pane>, craft_behavior::dock::DockError> {
        areas::apply(Arc::make_mut(&mut self.workspace), action, areas::BY_COMMAND)
    }

    /// Whether the user sees a view: its area is not folded, and shows it.
    fn view_shown(&self, view: &Pane) -> bool {
        self.areas.shows(self.workspace.layout(), view)
    }

    /// Shows a view, in front of the others of its area, which unfolds. Asked in a detached window, it brings the window of the
    /// project, which has the views, to the front: it may be behind, or on another screen.
    fn show_view(&mut self, view: &Pane) {
        if let Some(tab) = self.messages.here.clone() {
            self.project_raised = true;
            self.led = Some(tab);
        }
        if let Some(why) = self.areas.why_not(view) {
            self.say(why);
            return;
        }
        self.prefs_changed |= self.areas.show(Arc::make_mut(&mut self.workspace), view);
    }

    /// Draws the window in `ui`, the whole of the viewport: with no host, the start page alone. The content is the
    /// window's region of the Craft runtime (`ShellRegion::window()`), whose edges resize the window when the app draws
    /// its frame.
    pub fn show(&mut self, ui: &mut egui::Ui, host: Option<&dyn Host>, start: &StartList) -> Vec<Outward> {
        use craft_ui_contract::contract::{Props as _, ShowContainer as _};
        let mut outward = Vec::new();
        craft_ui_shell::shell::ShellRegion::window().id_salt("ide").show(ui, |ui, _| {
            // The region gives its content the spacing of the Craft tokens; the window keeps the style it installed.
            ui.set_style(ui.ctx().global_style());
            // The region can run its content once more in a frame, only to measure it. That run draws nothing here: the
            // region fills the window whatever it measures, and a dialog, in a layer of its own, would be painted twice.
            if craft_ui_contract::runtime::measure::active(ui.ctx()) {
                return;
            }
            outward.extend(self.show_window(ui, host, start));
        });
        outward
    }

    fn show_window(&mut self, ui: &mut egui::Ui, host: Option<&dyn Host>, start: &StartList) -> Vec<Outward> {
        let mut outward = Vec::new();
        // Read before the keys, the menus and the palette of this frame.
        self.in_memory = start.in_memory;
        let snapshot = host.map(Host::snapshot).unwrap_or_default();
        self.follow_settings(&snapshot.view, host);
        if self.installed_look != self.settings.look {
            self.installed_look = self.settings.look.clone();
            kit_shell::theme::install(ui.ctx(), self.look());
        }
        let theme = if self.settings.dark { egui::Theme::Dark } else { egui::Theme::Light };
        if ui.ctx().theme() != theme {
            ui.ctx().set_theme(theme);
        }
        // The platform of the keys can change after the first frame, on the web.
        let platform = craft_keymap::egui::platform(ui.ctx());
        let words_change = platform != self.platform;
        if words_change {
            self.platform = platform;
            self.keymap = keys::keymap(platform);
        }
        if words_change || self.words_language != kit_i18n::language() {
            self.menu_words = Arc::new(table::menu_words(&self.keymap));
            self.words_language = kit_i18n::language();
        }
        self.now = ui.input(|input| input.time);
        self.pointer = ui.ctx().pointer_latest_pos();
        if !std::mem::replace(&mut self.loaders, true) {
            kit_shell::icon::install(ui.ctx());
        }
        self.opens_windows = opens_windows(ui.ctx());
        self.new_project(&snapshot);
        self.areas.fit(ui.ctx().content_rect().width());
        self.prefs_changed |= self.areas.set_ai(&mut self.workspace, self.settings.ai);
        let view = snapshot.view.clone();
        self.canvas_gesture = None;
        self.waiting.clone_from(&snapshot.waiting);
        // What the window shows of the agents (ide.md 8): nothing of it with AI off.
        if self.agents_shown(host) {
            self.agent_view.follow(&snapshot.steps, &view, self.now);
        } else {
            self.agent_view.clear(&snapshot.steps);
        }
        self.follow_focus(ui.ctx());
        self.messages.follow_input(ui.ctx(), None);
        self.messages.follow_tab(view.main.tab().as_ref());
        if let Some(host) = host {
            self.take_replies(host, &view);
            self.follow_type_views(host, &view, ui.ctx());
            self.follow_pages(host, &view, ui.ctx());
            self.follow_linking(&view, ui.ctx());
            self.search.stays(ui.ctx(), self.now);
            if self.search.follow(host, view.checks, self.now) {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
            }
            self.follow_find(host, &view, ui.ctx());
            self.follow_save(&view);
            self.follow_texts(host, &view, ui.ctx());
            self.take_clips(ui.ctx(), host, &view);
            self.follow_run(host, &view, ui.ctx());
            self.follow_panel_values(host, &view, ui.ctx());
            self.sync_tabs(ui.ctx(), &view);
            self.sync_order(host, &view);
            self.follow_column(ui.ctx(), Some(&view));
            self.take_drawing(&view);
            self.callables.refresh(host, view.checks, &view.settings);
            // Asked once, so that the default bench is known; then only while `Run` shows them, after each check, or for a
            // run about to start.
            let panel = std::mem::take(&mut self.run_panel_shown);
            if (panel || self.starting.is_some() || !self.simulations.known || self.target(&view).function.is_some()) && self.reaches_hardware {
                if panel || self.starting.is_some() {
                    self.simulations.refresh(host, view.checks, &mut self.run_on);
                } else {
                    // Only the segment of the status bar reads them: a file chosen and gone stays chosen, and is said so.
                    let mut chosen = self.run_on.clone();
                    self.simulations.refresh(host, view.checks, &mut chosen);
                }
            }
            if !self.simulations.waiting()
                && let Some((function, chosen, given)) = self.starting.take()
            {
                match chosen {
                    Some(running::RunOn::File(file)) if !self.simulations.files.contains(&file) => {
                        let how = says!("the simulation file `{file}` is gone; choose what it runs on in {run}", file, run = says!("Run"));
                        self.say_run(&function, running::Told::failed(how));
                    }
                    // Never on the hardware for want of knowing whether the project has a simulation file.
                    None if !self.simulations.known => {
                        let how = says!("the simulation files of the project are not known; choose what it runs on in {run}", run = says!("Run"));
                        self.say_run(&function, running::Told::failed(how));
                    }
                    _ => {
                        let on = self.bench(Some(&function));
                        self.running = Some(running::Running::start_given(host, &function, self.now, self.settings.record_values, &on, given));
                    }
                }
            }
        } else {
            self.follow_column(ui.ctx(), None);
        }
        self.lasting = self.lasting_now(&view, &snapshot);
        // The keys first, so that a key the keymap takes reaches no widget. A run of Ctrl and the arrows ends before what
        // a key does (notation 2.6).
        // A press of the pointer ends it too: on the top bar, Undo would come before the move.
        // Escape on the question of a run of an agent is its, and reaches nothing else.
        give_back_escape(ui.ctx());
        self.consent_questions.take_escape(ui.ctx());
        let mut hits = self.key_hits(ui.ctx(), &view);
        // The key of `Run` on the line of a function in `Project` runs that one.
        let runs = hits.iter().any(|command| command.id == keys::RUN);
        let on_line = if runs { self.project_tree.function_with_keyboard(ui.ctx()) } else { None };
        if on_line.is_some() {
            hits.retain(|command| command.id != keys::RUN);
        }
        // That of `Find every use`, on the line of a function or of a type, looks for that one.
        for command in hits.iter_mut().filter(|command| command.id == keys::USES) {
            if let Some(sought) = self.project_tree.sought(ui.ctx(), &self.callables) {
                command.params = sought.params();
            }
        }
        // The menu of the system asks here, and runs its own entry on a key that it shows.
        hits.append(&mut self.asked);
        self.leave_field(ui.ctx(), &hits, &view);
        if (!hits.is_empty() || ui.input(|input| input.pointer.any_pressed()))
            && let Some(host) = host
        {
            self.end_runs(host, &view);
        }
        for command in hits {
            self.run(command, host, &view, &mut outward);
        }
        if let Some(function) = on_line {
            egui::Popup::close_all(ui.ctx());
            self.panel_asked(panels::Asked::Run { function }, host, &view, &mut outward);
        }
        if let Some(asked) = &mut self.paste_asked
            && std::mem::take(&mut asked.request)
        {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaste);
        }
        // Kept while they do not change: the bar draws again only then.
        let menus = self.menus(&view, host.is_some());
        if *self.menu_bar != *menus {
            self.menu_bar = menus;
            self.make_catalog(false);
        }
        // Of the window that it opened in: a press elsewhere moves the focus, and must not move the rows under the pointer.
        let entries = if self.palette.is_open() {
            catalog::palette_entries(
                &self.keymap,
                host.is_some(),
                &self.offers(window_of(&view, self.palette_in.as_ref().or_else(|| self.working())), &view),
            )
        } else {
            Vec::new()
        };
        let palette_key = keys::key_of(&self.keymap, &CommandRef::new(keys::PALETTE));
        let mut right: Vec<Segment> =
            if self.agents_shown(host) { vec![pill::segment(&self.agent_view.connected, self.waiting.as_deref())] } else { Vec::new() };
        // The version, and the button of a newer one (ide.md 2).
        right.push(Segment::new(VERSION).hover(tf!("LabCraft {version}", version = VERSION)));
        let offer = self.updates.offered(&self.settings.skipped).map(|newer| top_bar::Offer {
            icon: Icon::Update,
            text: tf!("Update to {version}", version = newer.version),
            short: tl!("Update").to_owned(),
            command: UPDATE_BUTTON.to_owned(),
        });
        if self.areas.is_column() {
            // The column has room for what has something to say alone: an agent, beside a newer version.
            let agents = self.waiting.is_some() || !self.agent_view.connected.is_empty();
            right.retain(|segment| segment.opens && agents);
        }
        let report = Tool { icon: Icon::Report, hover: report::hover().to_owned(), command: keys::REPORT_BUG.to_owned(), on: None, enabled: true };
        // The interface of the window: every function in its window, the theme, the settings, the first one rightmost.
        let tools = [
            Tool { icon: Icon::Settings, hover: table::name(keys::SETTINGS).to_owned(), command: keys::SETTINGS.to_owned(), on: None, enabled: true },
            if self.settings.dark {
                Tool { icon: Icon::Sun, hover: tl!("Light theme").to_owned(), command: keys::DARK.to_owned(), on: None, enabled: true }
            } else {
                Tool { icon: Icon::Moon, hover: table::name(keys::DARK).to_owned(), command: keys::DARK.to_owned(), on: None, enabled: true }
            },
            Tool {
                icon: Icon::DetachedMode,
                hover: if self.opens_windows { table::name(keys::FUNCTIONS_IN_WINDOWS) } else { kit_i18n::text(catalog::NO_WINDOWS) }.to_owned(),
                command: keys::FUNCTIONS_IN_WINDOWS.to_owned(),
                on: Some(self.functions_in_windows()),
                enabled: self.opens_windows,
            },
        ];
        // When the app draws the frame (Windows): a line borders the window, the top bar is its title bar.
        kit_shell::frame::border(ui.ctx());
        let back = self.jump_said(Way::Back, &view);
        let forward = self.jump_said(Way::Forward, &view);
        let [back_key, forward_key] = [keys::BACK, keys::FORWARD].map(|id| keys::key_of(&self.keymap, &CommandRef::new(id)));
        // The areas are those of a project: the start page alone has none.
        let toggles = if host.is_some() { self.area_toggles() } else { Vec::new() };
        // The title bar of the runtime paints its surface and its padding, at its own height: the panel adds nothing around it.
        let answers = egui::Panel::top("ide-top")
            // The rows under the title of a column have no ground of their own.
            .frame(kit_shell::theme::bar_frame(&kit_shell::theme::Tokens::of(ui.ctx())))
            .show_separator_line(false)
            .show(ui, |ui| {
                let in_column = self.areas.is_column();
                let folder = self.project_name();
                let bar = Bar {
                    // The logo: the mark and the name.
                    mark: Some(brand_mark()),
                    name: "labcraft",
                    menus: &self.menu_bar,
                    undo: (self.history.undo.is_some(), self.history.undo.as_ref().map(Said::to_string)),
                    redo: (self.history.redo.is_some(), self.history.redo.as_ref().map(Said::to_string)),
                    back: (back.0, Hover::new(tl!("Back"), back_key.as_deref()).says(&back.1)),
                    forward: (forward.0, Hover::new(tl!("Forward"), forward_key.as_deref()).says(&forward.1)),
                    project: folder.as_deref(),
                    path: snapshot.project.as_deref(),
                    palette_key: palette_key.as_deref(),
                    right: &right,
                    offer: offer.as_ref(),
                    report: Some(&report),
                    areas: &toggles,
                    narrow: self.areas.is_narrow(),
                    tools: &tools,
                };
                // The menus of the bar take the colour of those that egui draws: the runtime fills a menu with the colour of its
                // panels, so the room of the bar has a theme of its own, which the popups opened from it keep.
                let mut room = craft_ui_widgets::layout_components::Stack::new().fill_width();
                if let Some(theme) = self.craft_theme.as_ref().and_then(|(_, [_, menus])| menus.clone()) {
                    room = room.theme(craft_ui_contract::contract::ThemeScope::new().theme(theme));
                }
                // The body of the room would take the spacing of the runtime between the rows of the bar as a column.
                let spacing = ui.spacing().item_spacing;
                craft_ui_contract::contract::ShowContainer::show(room, ui, |ui, _| {
                    ui.spacing_mut().item_spacing = spacing;
                    if in_column { top_bar::column(ui, &bar) } else { top_bar::show(ui, &bar) }
                })
                .inner
                .unwrap_or_default()
            })
            .inner;
        for answer in answers {
            match answer {
                Answer::Home => self.run(CommandRef::new(keys::HOME), host, &view, &mut outward),
                Answer::Undo => self.run(CommandRef::new("history.undo"), host, &view, &mut outward),
                Answer::Redo => self.run(CommandRef::new("history.redo"), host, &view, &mut outward),
                Answer::Back => self.run(CommandRef::new(keys::BACK), host, &view, &mut outward),
                Answer::Forward => self.run(CommandRef::new(keys::FORWARD), host, &view, &mut outward),
                Answer::OpenPalette => self.open_palette(&view),
                Answer::Area(at) => {
                    if let Some((_, area, _)) = areas::AREAS.get(at) {
                        self.run(keys::toggle_area(area), host, &view, &mut outward);
                    }
                }
                Answer::Segment(command) if command == UPDATE_BUTTON => self.updates.open(),
                Answer::Segment(command) => self.run(CommandRef::new(command), host, &view, &mut outward),
                Answer::Opens(command, below) if command == pill::COMMAND => self.agent_view.pill.toggle(below),
                Answer::Opens(command, _) => self.run(CommandRef::new(command), host, &view, &mut outward),
                // The close path of the runtime asks the app (`embed::logic`), as for the × of the system.
                Answer::Close => ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close),
            }
        }
        // Once for all the windows.
        let system = WindowHost::of(ui.ctx());
        let minimized = |tab: &Opened| {
            self.viewport_of(tab).and_then(|viewport| system.facts(viewport)).is_some_and(|facts| facts.state == WindowState::Minimized)
        };
        let seen: Vec<Opened> = self.native.iter().filter(|tab| !minimized(tab)).cloned().collect();
        self.messages.follow_time(ui.ctx(), self.now, |tab| seen.contains(tab));
        // The canvases that this frame draws say their hint again; one that is not drawn (another view) leaves none.
        for drawn in self.drawn.values_mut() {
            drawn.gestures = drawn.canvas.take_hint();
        }
        let (left, middle, right) = if self.areas.is_column() { self.column_status(ui, &view) } else { self.status(&view) };
        let status_bar = status_panel(ui, "ide-status", &left, &middle, &right);
        // The notice of an agent stands over the right end of the status bar.
        let notice_corner = status_bar.response.rect.right_top();
        if let Some(asked) = self.status_asked(status_bar.inner) {
            self.panel_asked(asked, host, &view, &mut outward);
        }
        match host {
            None => {
                egui::CentralPanel::default().show(ui, |ui| {
                    if let Some(chosen) = self.start_page(ui, start, true) {
                        self.chose_on_start(chosen, None, &view, &mut outward);
                    }
                });
            }
            Some(host) => {
                for command in self.bars(ui, &view) {
                    self.run(command, Some(host), &view, &mut outward);
                }
                self.dock(ui, host, &view, start, &entries, &mut outward);
                self.show_operator(ui, host, &view, &mut outward);
            }
        }
        // The list of quick insertion opened in a window of the system is drawn there (`Content::window_drawn`): its
        // place is in the frame of that window.
        let quick_elsewhere = self.quick.as_ref().is_some_and(|list| self.native.contains(&Opened::Function(list.function.clone())));
        if let Some(host) = host
            && !quick_elsewhere
        {
            self.show_quick(ui.ctx(), host, &view);
        }
        let arms_elsewhere = self.arms.as_ref().is_some_and(|list| self.native.contains(&Opened::Function(list.function.clone())));
        if let Some(host) = host
            && !arms_elsewhere
        {
            self.show_arms(ui.ctx(), host, &view);
        }
        let fields_elsewhere = self.fields.as_ref().is_some_and(|list| self.native.contains(&Opened::Function(list.function.clone())));
        if let Some(host) = host
            && !fields_elsewhere
        {
            self.show_fields(ui.ctx(), host, &view);
        }
        if let Some(host) = host {
            self.show_types(ui.ctx(), host, &view);
        }
        let values_elsewhere = self.values.as_ref().is_some_and(|list| self.native.contains(&Opened::Function(list.function.clone())));
        if let Some(host) = host
            && !values_elsewhere
        {
            self.show_values(ui.ctx(), host, &view);
        }
        let picks_elsewhere = self.picks.as_ref().is_some_and(|list| self.native.contains(&Opened::Function(list.function.clone())));
        if let Some(host) = host
            && !picks_elsewhere
        {
            self.show_picks(ui.ctx(), host, &view);
        }
        // The palette opened in a window of the system is drawn there (`Content::window_drawn`).
        let elsewhere = self.palette_in.as_ref().is_some_and(|tab| self.native.contains(tab));
        if !elsewhere && let Some(chosen) = self.palette.show(ui.ctx(), &entries) {
            // A command chosen with the mouse acts on the window the palette opened in, though the click moved the focus.
            self.focus.clone_from(&self.palette_in);
            self.chosen(chosen, host, &view, &mut outward);
        }
        if let Some(link) = self.card.show(ui.ctx()) {
            outward.push(Outward::OpenLink(link));
        }
        self.show_settings(ui, host, &view, &mut outward);
        if let Some(host) = host {
            self.show_linking(ui.ctx(), host, &view, &mut outward);
        }
        self.connect.show(ui.ctx());
        let kept = export::Last { format: if self.prefs.export_svg { Format::Svg } else { Format::Png }, dark: self.prefs.export_dark };
        let mut last = kept;
        if let Some((function, export)) = self.export.show(ui.ctx(), &mut last) {
            outward.push(Outward::ExportDiagram(function, export));
        }
        if let Some(asked) = self.moving.show(ui.ctx()) {
            self.ask_move_to(asked, host, &view);
        }
        if last != kept {
            (self.prefs.export_svg, self.prefs.export_dark) = (last.format == Format::Svg, last.dark);
            self.prefs_changed = true;
        }
        if std::mem::take(&mut self.unskip) {
            self.write_setting(keyed::UPDATES_SKIPPED, Value::Null, false, host, &view, &mut outward);
        }
        let stops = if self.updates.is_confirming() { self.update_stops(&view) } else { Vec::new() };
        match self.updates.show(ui.ctx(), VERSION, &stops) {
            Some(updates::Asked::Open(page)) => outward.push(Outward::OpenLink(page)),
            Some(updates::Asked::Skip(version)) => self.write_setting(keyed::UPDATES_SKIPPED, json!(version), false, host, &view, &mut outward),
            Some(updates::Asked::Install(version)) => outward.push(Outward::InstallUpdate(version)),
            Some(updates::Asked::CancelInstall) => outward.push(Outward::CancelUpdate),
            None => {}
        }
        let report::Shown { opens, sends, typed } = self.report.show(ui.ctx(), &mut self.prefs.report, &self.machine, self.sends_reports, host);
        outward.extend(opens.map(Outward::OpenLink));
        outward.extend(sends.map(Outward::SendReport));
        self.prefs_changed |= typed;
        // Over everything in this window, the settings included: the agent waits for the answer.
        // The projects kept for clients started elsewhere, once their agent was taken.
        for (client, folder, project) in std::mem::take(&mut self.projects_to_keep) {
            let kept = self.prefs.settings.get(keyed::AI_PROJECTS).cloned().unwrap_or(Value::Null);
            let projects = labcraft_engine::settings::keep_project(&kept, &client, &folder, &project);
            self.write_setting(keyed::AI_PROJECTS, projects, false, host, &view, &mut outward);
        }
        match self.agent_questions.show(ui.ctx(), &self.prefs.settings) {
            Some(agents::Shown::KeepPolicy(policies)) => self.write_setting(keyed::AI_POLICIES, policies, false, host, &view, &mut outward),
            // The question of a client started elsewhere: its buttons call its command (ide.md 8).
            Some(agents::Shown::Run(command)) => self.run(command, host, &view, &mut outward),
            None => {}
        }
        // What a run of an agent reaches (io.md 4): over everything, as the first connection asks.
        if let Some(answer) = self.consent_questions.show(ui.ctx()) {
            self.run(answer, host, &view, &mut outward);
        }
        if let Some(host) = host.filter(|&host| self.agents_shown(Some(host))) {
            self.show_agents(ui.ctx(), host, &snapshot, notice_corner, &mut outward);
        }
        self.say_gesture(ui.ctx(), host, &view);
        self.say_working(host);
        if std::mem::take(&mut self.project_raised) {
            detached::bring_project(ui.ctx());
        }
        if self.saving.is_some() {
            // The field entered may have nothing to write, and no answer to come.
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
        }
        if self.messages.waits() || !outward.is_empty() {
            // Said after the status bar was drawn, by the canvas for instance, or by the app once it has done what is asked.
            ui.ctx().request_repaint();
        }
        outward
    }

    /// The menu of the pill and the notice of the last step of an agent (ide.md 8), and what they ask.
    fn show_agents(&mut self, ctx: &egui::Context, host: &dyn Host, snapshot: &Snapshot, notice_corner: egui::Pos2, outward: &mut Vec<Outward>) {
        let view = snapshot.view.clone();
        let agent_view::AgentView { pill, connected, .. } = &mut self.agent_view;
        for out in pill.show(ctx, connected, &self.prefs.settings) {
            match out {
                pill::Out::Command(command) => self.run(command, Some(host), &view, outward),
                pill::Out::Forget(policies) => self.write_setting(keyed::AI_POLICIES, policies, false, Some(host), &view, outward),
                pill::Out::Settings => self.settings_dialog.open(),
            }
        }
        let undoable = snapshot.steps.first().map(|step| step.number) == self.agent_view.notice.as_ref().map(|notice| notice.step);
        match self.agent_view.show_notice(ctx, self.now, undoable, notice_corner) {
            Some(agent_view::Clicked::Show(function)) => {
                let tab = Opened::Function(function.clone());
                if view.is_detached(&function) {
                    self.raise = Some(detached::Raise { tab: tab.clone(), keys: true, since: self.now });
                    self.jump_to_window(&tab, false, host, &view);
                } else if view.main.function.as_deref() != Some(function.as_str()) {
                    self.opening.asked(tab.clone(), true);
                    let reply = host.send(tab.show_command(), self.jump_params(&tab, false, &view));
                    self.asking_show = Some((tab, reply));
                }
                if let Some(touched) = self.agent_view.notice.as_ref().and_then(|notice| notice.touched.clone()) {
                    self.agent_view.again = Some((function, touched));
                }
            }
            // That step, or nothing when another came since (`file.stale`).
            Some(agent_view::Clicked::Undo(step)) => {
                self.run(CommandRef::with_params("history.undo", json!({ "step": step })), Some(host), &view, outward);
            }
            None => {}
        }
    }

    /// Tells the host when a gesture of the user starts and ends, from what the frame drew: a canvas in a gesture, or a
    /// field that holds a text typed and not written (architecture 12.5; decision of the owner, 2026-11-21).
    fn say_gesture(&mut self, ctx: &egui::Context, host: Option<&dyn Host>, view: &Published) {
        // The text of a tab closed is kept, but no field shows it: it holds nothing.
        let open = |file: &str| {
            let detached = view.detached.iter().filter_map(WindowShown::tab);
            view.opened.iter().cloned().chain(detached).any(|tab| file_of_opened(view, &tab) == Some(file))
        };
        self.blocks.values_mut().for_each(block::BlockPane::drop_unseen);
        // Taken in every frame, so that what a field said in one frame never counts in the next.
        let inspector = kit_shell::inspector::take_typing(ctx);
        self.inspector_typing = inspector;
        let typing = self.drawn.values().any(|drawn| drawn.canvas.typing())
            || self.texts.iter().any(|(file, editing)| editing.typing() && open(file))
            || self.blocks.values().any(block::BlockPane::typing)
            || self.renaming.typing()
            || self.new_function.typing()
            || self.pages.in_gesture()
            || inspector;
        let gesture = self.canvas_gesture.or(typing.then_some(labcraft_engine::Gesture::Field));
        if let Some(host) = host
            && gesture != self.gesture_said
        {
            host.set_gesture(gesture);
            self.gesture_said = gesture;
        }
    }

    /// The window of the project takes focus back from a detached one: a press in it, out of a detached window that
    /// floats in it (the web), or the window of the system coming to the front (the desktop).
    fn follow_focus(&mut self, ctx: &egui::Context) {
        let focused = ctx.input(|input| input.viewport().focused).unwrap_or(true);
        let pressed = ctx.input(|input| input.pointer.primary_pressed().then(|| input.pointer.interact_pos()).flatten());
        if let Some(at) = pressed {
            // A list that one of the two opened is over them, or beside.
            let over = ctx.layer_id_at(at).is_some_and(|layer| layer.order == egui::Order::Foreground);
            if !over && !self.followers.iter().any(|rect| rect.contains(at)) {
                self.led = None;
            }
            // The detached window under the press, its bar and its tab included, the one in front first: one that
            // floats in this window (the web); a window of the system takes its own focus (`Content::window_drawn`).
            self.focus = self.workspace.layout().floating.iter().rev().filter(|window| !pane::is_minimized(window)).find_map(|window| {
                let tab = window.panels().find_map(Pane::tab).filter(|tab| !self.native.contains(tab))?;
                window.rect.translate(self.dock_at).contains(at).then_some(tab)
            });
        } else if focused && !self.root_focused {
            self.focus = None;
        }
        self.root_focused = focused;
    }

    /// Whether the user sees the help of the window that has the focus.
    fn help_shown(&self, view: &Published) -> bool {
        let inspector = self.focused(view).map_or_else(|| self.view_shown(&Pane::Inspector), |function| self.sides_of(&function, view).inspector);
        inspector && !self.prefs.help_folded
    }

    /// Shows the help of the window that has the focus, with the `Inspector` that it is under: the window, the detached one of a
    /// function or none for that of the project. While every function has its window, that of the project has no `Inspector`, and the
    /// help is in the one of the function used last (ide.md 9); with none open, nothing shows, and the status bar says so.
    fn show_help(&mut self, view: &Published) -> Option<Option<String>> {
        let mut window = self.focused(view);
        if window.is_none() && self.areas.has_view(&Pane::Inspector) {
            // From the window of a type, which has no `Inspector`, the window of the project comes to the front.
            self.show_view(&Pane::Inspector);
        } else {
            if window.is_none() {
                let last = || view.detached.iter().rev().find_map(|shown| shown.function.clone());
                let Some(function) = self.working_function(view).or_else(last) else {
                    self.say(says!("Help: open a function first, its window has the help"));
                    return None;
                };
                self.show_window_of(Opened::Function(function.clone()), false, view);
                window = Some(function);
            }
            if let Some(function) = &window {
                self.show_inspector_in(function, true, view);
            }
        }
        self.prefs.help_folded = false;
        self.prefs_changed = true;
        Some(window)
    }

    /// What the help says of the line of `Project` or of `Problems` that has the keyboard.
    fn line_on(&self, view: &Published) -> Option<help_on::Topic> {
        let list = self.help_on.on_line.as_ref()?;
        if *list == Pane::Problems { self.problems.topic() } else { self.project_tree.topic(view, &self.callables) }
    }

    /// The terminal of a node in focus on the canvas of the window `shown`, when nothing is selected there: the canvas alone holds it.
    fn terminal_on(&self, shown: &WindowShown) -> Option<help_on::Topic> {
        let function = shown.function.as_deref()?;
        let nothing = shown.selection.is_empty() || shown.selection.function != function;
        let canvas = &self.drawn.get(function).filter(|_| nothing)?.canvas;
        Some(help_on::Topic::terminal(function, canvas.terminal_in_focus()?))
    }

    /// `Help for this panel` (ide.md 4): the help shows what is `wanted`, else the selection, with the keyboard; when it has the
    /// keyboard, it goes on to another thing under the pointer, or gives the keyboard back.
    fn explain(&mut self, wanted: help_on::Wanted, view: &Published) {
        let Some(window) = self.show_help(view) else { return };
        let window = window.as_deref();
        let shown = window.and_then(|function| view.window_of(function)).unwrap_or(&view.main);
        let terminal = self.terminal_on(shown);
        // Over the `Inspector`, the help is that of what is selected.
        let of_selection =
            |topic: &help_on::Topic| *topic == help_on::Topic::Panel(Pane::Inspector) && (!shown.selection.is_empty() || terminal.is_some());
        let topic = wanted.topic.filter(|topic| !of_selection(topic));
        if wanted.has_it {
            if topic.is_some() && topic.as_ref() != self.help_on.pinned(window, shown, terminal.as_ref()).as_deref() {
                self.help_on.pin(window, topic, shown, terminal);
                return;
            }
        } else if topic.is_some() || !wanted.by_menu {
            self.help_on.pin(window, topic, shown, terminal);
        }
        self.help.ask(help::panel_id(window), self.now);
    }

    fn open_palette(&mut self, view: &Published) {
        self.palette_in = self.focus.clone().filter(|tab| view.is_tab_detached(tab));
        self.palette.open();
    }

    fn chosen(&mut self, chosen: Chosen, host: Option<&dyn Host>, view: &Published, outward: &mut Vec<Outward>) {
        self.run(CommandRef::with_params(chosen.id, chosen.params), host, view, outward);
    }

    /// A new project: what the window kept of the one before goes.
    fn new_project(&mut self, snapshot: &Snapshot) {
        // A new session counts from 0 again, even for the same folder.
        let again = snapshot.view.generation < self.generation;
        self.generation = snapshot.view.generation;
        if self.project == snapshot.project && self.session == snapshot.session && !again {
            return;
        }
        // A new session knows of no gesture, and counts the places gone back to from 0 again.
        self.gesture_said = None;
        self.landed = None;
        self.keys_to = None;
        self.drop_save();
        self.project.clone_from(&snapshot.project);
        self.session = snapshot.session;
        self.drawn.clear();
        self.blocks.clear();
        self.panels.clear();
        self.texts.clear();
        self.type_views.clear();
        self.pages.clear();
        self.linking.new_project();
        // Their files are those of the project before.
        self.renaming = panels::Renaming::default();
        self.new_function = panels::NewFunction::default();
        self.types = None;
        self.recovery = None;
        self.recovery_asked = false;
        self.callables = panels::Callables::default();
        self.inspected.clear();
        self.asking_show = None;
        self.brought = None;
        self.focus = None;
        self.opening.renew();
        self.reopening.renew(self.settings.restore_tabs);
        self.column.at_open = None;
        self.placing.clear();
        self.palette_in = None;
        self.history = History::default();
        // The steps of another session count from 1 again.
        self.agent_view.reset();
        // So do the openings of its operator window.
        self.operator.close();
        // A run of the project before is not followed into this session, whose runs count from the start again.
        self.running = None;
        self.panel_values = None;
        self.outcomes.clear();
        self.deleting.clear();
        self.moving.new_project();
        self.project_tree.new_project();
        self.search = search::Search::default();
        self.search_selecting.clear();
        self.find = None;
        self.problems.new_project();
    }

    /// The texts of the views `Text`, shown or not: their replies, a read after a check, a write after a pause of the keys
    /// (commands.md 9.1); and the texts of the recovery folder, once the project is open.
    fn follow_texts(&mut self, host: &dyn Host, view: &Published, ctx: &egui::Context) {
        if view.folder.is_some() && !std::mem::replace(&mut self.recovery_asked, true) {
            self.recovery = Some(host.send("text.recovered", json!({})));
        }
        if let Some(result) = self.recovery.as_ref().and_then(Reply::take) {
            self.recovery = None;
            for found in result.ok().as_ref().and_then(|found| found.get("texts")).and_then(Value::as_array).into_iter().flatten() {
                let (Some(path), Some(text)) = (found.get("path").and_then(Value::as_str), found.get("text").and_then(Value::as_str)) else {
                    continue;
                };
                let editing = self.texts.entry(path.to_owned()).or_insert_with(|| text::Editing::new(path));
                editing.recovered = Some(text.to_owned());
            }
        }
        let mut waiting = false;
        let mut written = false;
        for editing in self.texts.values_mut() {
            written |= std::mem::take(&mut editing.save_asked) && !editing.hurry();
            let focused = editing.field_id.is_some_and(|id| ctx.memory(|memory| memory.has_focus(id)));
            waiting |= editing.update(host, view.checks, view.report.as_ref(), self.now, focused);
        }
        if written {
            self.answer_save();
        }
        if waiting {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }

    /// The pages of the libraries: the answers that came, and what they say in the status bar.
    fn follow_pages(&mut self, host: &dyn Host, view: &Published, ctx: &egui::Context) {
        let (said, waiting) = self.pages.follow(host, view);
        if !said.is_empty() {
            self.drop_save();
        }
        for (window, why) in said {
            self.messages.say_in(window, Kind::Refusal, why);
        }
        if waiting {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
    }

    /// What was asked of the libraries of other folders: the answers that came, and the libraries that changed while the project was
    /// closed, once no other message is said.
    fn follow_linking(&mut self, view: &Published, ctx: &egui::Context) {
        let (told, found) = self.linking.follow(ctx, view);
        for told in told {
            match told {
                linking::Told::Done(done) => self.messages.say_in(None, Kind::Tip, done),
                linking::Told::Refused(why) => self.messages.say_in(None, Kind::Refusal, why),
            }
        }
        if let Some(tab) = found {
            self.project_tree.find(tab);
            self.show_view(&Pane::Project);
        }
        if view.folder.is_some() && !self.changed_libraries.is_empty() && !self.messages.is_saying() {
            let (said, page) = linking::changed(&std::mem::take(&mut self.changed_libraries), view);
            self.messages.say_in(None, Kind::Changed { page: page.is_some() }, said);
            self.changed_page = page;
        }
    }

    /// The dialogs of the libraries of other folders.
    fn show_linking(&mut self, ctx: &egui::Context, host: &dyn Host, view: &Published, outward: &mut Vec<Outward>) {
        let given = add_library::Given { host, checks: view.checks, theme: self.theme(), now: self.now };
        for wanted in self.linking.show(ctx, &given, view) {
            match wanted {
                add_library::Wanted::Folder => outward.push(Outward::ChooseFolder(FolderFor::Adding)),
                add_library::Wanted::Added { copied, answer } => {
                    if let Some(said) = self.linking.added(copied, &answer) {
                        self.tell(said);
                    }
                }
                add_library::Wanted::Refused(why) => self.messages.say_in(None, Kind::Refusal, why),
            }
        }
    }

    fn linking_asked(&mut self, asked: linking::Asked, host: Option<&dyn Host>, view: &Published, outward: &mut Vec<Outward>) {
        if let Err(why) = self.reads_folders() {
            self.say(Said::kept_english(why));
            return;
        }
        let Some(host) = host else {
            self.say(says!("open a project first"));
            return;
        };
        match asked {
            linking::Asked::Add => self.linking.adding.open(),
            linking::Asked::Copy(names) => self.linking.copy(host, view, names),
            linking::Asked::Choose(name) => outward.push(Outward::ChooseFolder(FolderFor::Library(name))),
            linking::Asked::Edit(place) => outward.push(Outward::EditOriginal(place)),
        }
    }

    /// The folder that [`Outward::ChooseFolder`] asked for.
    pub fn folder_chosen(&mut self, host: &dyn Host, chosen_for: FolderFor, folder: &std::path::Path) {
        let folder = folder.display().to_string();
        match chosen_for {
            FolderFor::Adding => self.linking.adding.chosen(folder),
            FolderFor::Library(name) => self.linking.set_folder(host, &name, &folder),
        }
    }

    /// The libraries of other folders that changed since the project was last open here (`view.open`, commands.md 9.12): the status bar
    /// says it once.
    pub fn libraries_changed(&mut self, libraries: Vec<String>) {
        self.changed_libraries = libraries;
    }

    /// The views `Type`: the answers that came, and what they say in the status bar. The view of a closed tab goes once the
    /// documentation typed in it is written or refused, and the window of the project says a refusal, since the tab has no window.
    fn follow_type_views(&mut self, host: &dyn Host, view: &Published, ctx: &egui::Context) {
        let mut waiting = false;
        let mut refused = false;
        for (file, form) in &mut self.type_views {
            let open = view.has_type_tab(file);
            if !open {
                refused |= form.drop_name();
                form.leave_doc(host);
            }
            let window = open.then(|| Opened::Type(file.clone()));
            for said in form.follow(host) {
                match said {
                    Ok(tip) => self.messages.say_in(window.clone(), Kind::Tip, tip),
                    Err(why) => {
                        let why = if open { why } else { says!("{file}: {why}", file, why) };
                        self.messages.say_in(window.clone(), Kind::Refusal, why);
                        refused = true;
                    }
                }
            }
            waiting |= form.waiting();
        }
        self.type_views.retain(|file, form| view.has_type_tab(file) || form.writing());
        if refused {
            self.drop_save();
        }
        if waiting {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
    }

    /// The answers to `Move to ▸` (ide.md 4): the status bar says what moved, or why nothing did. A refusal about the name of a new library
    /// is said under its field.
    fn take_moved(&mut self, view: &Published) {
        if self.moving.is_idle() {
            return;
        }
        let undo = self.key_of_undo();
        for (asked, answer) in self.moving.answers(&undo) {
            let in_field = self.new_function.waits_for(&asked);
            if let moving::Answer::Refused(error) = &answer
                && in_field
                && error.parameter.as_deref() == Some("folder")
            {
                self.new_function.refused(Said::message(error.message.clone()));
                continue;
            }
            if in_field {
                self.new_function.close();
                // A `Save` that waited for the field has nothing to say of a move that is not made.
                if !matches!(answer, moving::Answer::Moved { .. }) {
                    self.drop_save();
                }
            }
            match answer {
                moving::Answer::Moved { file, said } => {
                    self.messages.say_in(None, Kind::Tip, said);
                    if let Some(file) = file {
                        self.project_tree.arrived(file, view.checks);
                    }
                }
                moving::Answer::Asks => {}
                moving::Answer::Refused(error) => {
                    let what = moving::names(&asked.files);
                    self.messages.say_in(None, Kind::Refusal, says!("Move {what}: {why}", what, why = Said::message(error.message)));
                }
            }
        }
    }

    /// The key of `Undo` as a message names it, or its name when it has none.
    fn key_of_undo(&self) -> Said {
        keys::key_of(&self.keymap, &CommandRef::new("history.undo")).map_or_else(|| table::name_kept("history.undo"), Said::as_it_is)
    }

    /// The files deleted from `Project`: the status bar says what went, and how it comes back (ide.md 4).
    fn take_deleted(&mut self, view: &Published) {
        if self.deleting.is_empty() {
            return;
        }
        let undo = self.key_of_undo();
        let messages = &mut self.messages;
        self.deleting.retain_mut(|deleting| {
            if let Some(checks) = deleting.done {
                return checks == view.checks;
            }
            let file = &deleting.file;
            match deleting.reply.take() {
                None => true,
                Some(Ok(_)) => {
                    messages.say_in(None, Kind::Tip, says!("Deleted {file}. {undo} puts it back", file, undo = &undo));
                    deleting.done = Some(view.checks);
                    true
                }
                Some(Err(error)) => {
                    messages.say_in(None, Kind::Refusal, says!("Delete {file}: {why}", file, why = Said::as_it_is(error.message)));
                    false
                }
            }
        });
    }

    /// The results that came: the failures to say, the function shown, the history.
    fn take_replies(&mut self, host: &dyn Host, view: &Published) {
        // "New function": the field closes when it is written, and the function shows once the session lists it.
        if let Some(answer) = self.creating.as_ref().and_then(Reply::take) {
            self.creating = None;
            match answer {
                Ok(result) => {
                    // A function opens in its tab, and so does a type, in the view `Text`.
                    self.open_created = result
                        .get("files")
                        .and_then(|files| files.get(0))
                        .and_then(|file| file.get("file"))
                        .and_then(Value::as_str)
                        .map(str::to_owned);
                    self.new_function.close();
                }
                Err(error) => self.new_function.refused(Said::as_it_is(error.message)),
            }
        }
        // "Rename": the field closes when it is written; the tab and the window of a function follow its name.
        if let Some(answer) = self.renamed.as_ref().and_then(Reply::take) {
            self.renamed = None;
            match answer {
                Ok(_) => self.renaming.close(),
                Err(error) => self.renaming.refused(Said::as_it_is(error.message)),
            }
        }
        // The function or the type is gone, renamed by an agent for instance: the field of its name goes with its line.
        let listed = |file: &str| view.functions.iter().any(|listed| listed.file == file) || view.types.iter().any(|listed| listed.file == file);
        if !self.renaming.pending && self.renaming.file.as_deref().is_some_and(|file| !listed(file)) {
            self.renaming.close();
        }
        self.take_deleted(view);
        self.take_moved(view);
        if let Some(tab) = self.open_created.as_ref().and_then(|file| view.tab_of_file(file)) {
            self.open_created = None;
            self.opening.asked(tab.clone(), true);
            let id = tab.show_command();
            let reply = host.send(id, self.jump_params(&tab, false, view));
            self.pending.push((id.to_owned(), reply));
        }
        // Each with the tab whose window says it: that of the gesture, or that of the function.
        let mut failures: Vec<(Option<Opened>, Said)> = Vec::new();
        let mut worked = false;
        let (mut undone, mut redone) = (None, None);
        let mut exported = None;
        self.pending.retain(|(id, reply)| match reply.take() {
            None => true,
            Some(Ok(result)) => {
                worked = true;
                let number = result.get("step").and_then(Value::as_u64);
                match id.as_str() {
                    "history.undo" => (undone, redone) = (number.zip(step_named(&result)).map(|step| (reply.window(), step)), None),
                    "history.redo" => redone = number,
                    "diagram.export" => exported = export::said(&result),
                    _ => {}
                }
                false
            }
            Some(Err(error)) => {
                failures.push((reply.window(), Said::message(format!("{id}: {}", error.message))));
                false
            }
        });
        if let Some(exported) = exported {
            self.tell(exported);
        }
        // The failures after these are those of edits.
        let said = failures.len();
        let mut moved_back = Vec::new();
        let mut relabelled = Vec::new();
        let mut inserted = Vec::new();
        let mut added = Vec::new();
        let mut templates = Vec::new();
        let mut units = Vec::new();
        let mut constants = Vec::new();
        let mut labels_gone = Vec::new();
        self.edits.retain(|(function, reply, then)| match reply.take() {
            None => true,
            Some(Ok(result)) => {
                if matches!(then, Some(Then::Remember(_) | Then::AddStructure))
                    && let Some(node) = node_inserted(&result).or_else(|| structure_made(&result))
                {
                    added.push((function.clone(), node));
                }
                let call = match then {
                    Some(Then::Remember(call)) => Some(call),
                    Some(Then::AddStructure) => None,
                    Some(Then::OpenConstant(kind)) => {
                        if let Some(node) = node_inserted(&result) {
                            added.push((function.clone(), node.clone()));
                            constants.push((function.clone(), node, *kind));
                        }
                        None
                    }
                    Some(Then::SayLabelGone(label)) => {
                        labels_gone.push(says!("label `{label}` removed", label));
                        None
                    }
                    None => None,
                };
                // Only an insertion done goes among the recent ones (notation 2.6).
                inserted.extend(call.cloned());
                // `string.format` arrives with its template field open (notation 2.6).
                if call.is_some_and(|call| call == "string.format")
                    && let Some(node) = result.get("names").and_then(|names| names.get("node")).and_then(Value::as_str)
                {
                    templates.push((function.clone(), node.to_owned()));
                }
                // So do `core.with_unit` and `core.unitless`, with the list of the units (notation 2.7), inserted from a
                // wire too, in a `commands.batch` whose first node is the one inserted (#833).
                if matches!(call.map(String::as_str), Some("core.with_unit" | "core.unitless"))
                    && let Some(node) = node_inserted(&result)
                {
                    units.push((function.clone(), node));
                }
                // A move that changed nothing brings no new drawing: its nodes go back now.
                if result.get("step").is_some_and(Value::is_null) {
                    moved_back.push(function.clone());
                }
                relabelled.push((function.clone(), renamed_nodes(&result)));
                false
            }
            Some(Err(error)) => {
                failures.push((reply.said_in(function), says!("{function}: {why}", function, why = Said::as_it_is(error.message))));
                moved_back.push(function.clone());
                false
            }
        });
        for gone in labels_gone {
            self.tell(gone);
        }
        let mut reselect = Vec::new();
        self.inspector_renames.retain(|(function, reply, from, line_node)| match reply.take() {
            None => true,
            Some(Ok(result)) => {
                let renamed = renamed_by(&result, Some(from));
                if let Some(line_node) = line_node
                    && let Some((_, to)) = renamed.iter().find(|(old, _)| old == from)
                    && to != from
                {
                    reselect.push(PendingReselect {
                        function: function.clone(),
                        old_name: line_node.name.clone(),
                        old_key: line_node.key.clone(),
                        new_key: renamed_key(&line_node.key, to),
                    });
                }
                relabelled.push((function.clone(), renamed));
                false
            }
            Some(Err(error)) => {
                failures.push((reply.said_in(function), says!("{function}: {why}", function, why = Said::as_it_is(error.message))));
                false
            }
        });
        for call in inserted {
            labcraft_editor::insertion::remember(&mut self.prefs.recent, &call);
            self.prefs_changed = true;
        }
        self.templates.extend(templates);
        self.templates.retain(|(function, node)| match self.drawn.get_mut(function) {
            Some(drawn) => !drawn.canvas.edit_template(node),
            None => false,
        });
        // The field of a constant dropped from the palette, or the list of `true` and `false` while no other is open.
        self.constants.extend(constants);
        let mut listed = None;
        self.constants.retain(|(function, name, kind)| {
            let Some(drawn) = self.drawn.get_mut(function) else { return false };
            if *kind != ConstantKind::Boolean {
                return !drawn.canvas.edit_constant(name);
            }
            if listed.is_some() || self.picks.is_some() {
                return true;
            }
            listed = drawn.canvas.constant_list_at(name).map(|at| (function.clone(), name.clone(), at));
            listed.is_none()
        });
        if let Some((function, constant, at)) = listed
            && let Some(file) = file_of(view, &function)
        {
            let canvas = self.canvas_focus.as_ref().filter(|(focused, _)| *focused == function).map(|(_, id)| *id);
            let values = vec!["true".to_owned(), "false".to_owned()];
            let current = ConstantKind::Boolean.first_value().to_owned();
            let kind = labcraft_editor::FieldKind::NamedConstant { constant };
            self.picks = Some(picks::PickList::new((function, file), kind, values, current, at, canvas));
        }
        self.units.extend(units);
        // One list at a time: the first node that the drawing holds, while no other list of types is open or waits; the
        // others wait their turn, and those of a function no longer drawn go, as do those that a wire gave their unit
        // (#833).
        let drawn = &self.drawn;
        self.units.retain(|(function, node)| drawn.get(function).is_some_and(|drawn| !drawn.canvas.unit_written(node)));
        let free = self.types.is_none() && self.untyped.is_none();
        let ready = self.units.iter().enumerate().find_map(|(index, (function, node))| {
            let at = self.drawn.get(function).and_then(|drawn| drawn.canvas.unit_list_at(node))?;
            Some((index, at))
        });
        if let Some((index, at)) = ready.filter(|_| free) {
            let (function, node) = self.units.remove(index);
            if let Some(file) = file_of(view, &function) {
                self.open_type_list(&function, file, types::Purpose::Unit { node }, Some(at));
            }
        }
        // A field in place: closed when its command is done, open with the message when it refuses (notation 2.6).
        let drawn = &mut self.drawn;
        let mut refused = false;
        self.field_edits.retain(|(function, reply, from, line_node)| match reply.take() {
            None => true,
            Some(answer) => {
                refused |= answer.is_err();
                if let Ok(result) = &answer {
                    let renamed = renamed_by(result, from.as_ref());
                    if let (Some(from), Some(line_node)) = (from.as_ref(), line_node.as_ref())
                        && let Some((_, to)) = renamed.iter().find(|(old, _)| old == from)
                        && to != from
                    {
                        reselect.push(PendingReselect {
                            function: function.clone(),
                            old_name: line_node.name.clone(),
                            old_key: line_node.key.clone(),
                            new_key: renamed_key(&line_node.key, to),
                        });
                    }
                    relabelled.push((function.clone(), renamed));
                }
                match (drawn.get_mut(function), answer) {
                    (Some(drawn), Ok(_)) => drawn.canvas.close_field(),
                    (Some(drawn), Err(error)) => drawn.canvas.field_refused(Said::as_it_is(error.message)),
                    (None, Ok(_)) => {}
                    // Its tab is closed, and the field with it.
                    (None, Err(error)) => failures.push((None, says!("{function}: {why}", function, why = Said::as_it_is(error.message)))),
                }
                false
            }
        });
        // The commands of the gestures of a panel (ide.md 3): an element dropped is selected, with the field of its name
        // open; a move or a resize refused, or that changed nothing, goes back; a name refused opens its field again, with
        // the text typed.
        let mut dropped = Vec::new();
        let mut on_panel = None;
        let mut placed_back = Vec::new();
        let mut renamed_back = Vec::new();
        self.panel_edits.retain(|(function, reply, asked)| match reply.take() {
            None => true,
            Some(Ok(result)) => {
                match asked {
                    PanelAsked::Added => dropped.extend(added_element(&result).map(|element| (function.clone(), element))),
                    PanelAsked::Said(done) => on_panel = Some((reply.said_in(function), done.clone())),
                    PanelAsked::Renamed { .. } | PanelAsked::Other => {}
                }
                if result.get("step").is_some_and(Value::is_null) {
                    placed_back.push(function.clone());
                }
                false
            }
            Some(Err(error)) => {
                failures.push((reply.said_in(function), says!("{function}: {why}", function, why = Said::as_it_is(error.message))));
                placed_back.push(function.clone());
                if let PanelAsked::Renamed { element, text } = asked {
                    renamed_back.push((function.clone(), element.clone(), text.clone()));
                }
                false
            }
        });
        if refused || failures.len() > said {
            self.drop_save();
        }
        for (function, element, text) in renamed_back {
            // None once its tab is closed.
            if let Some(panel) = self.panels.get_mut(&function) {
                panel.name(&element, &text);
            }
        }
        for function in placed_back {
            if let Some(panel) = self.panels.get_mut(&function) {
                panel.cancel();
            }
        }
        if let Some((window, done)) = on_panel {
            self.messages.say_in(window, Kind::Tip, done);
        }
        if let Some((window, (number, step))) = undone {
            self.messages.say_in(window, Kind::Undone(number), says!("Undone: {step}", step));
        }
        // Done again before the history was read: no step is seen to change.
        if let Some(number) = redone {
            self.messages.take_back(Kind::Undone(number));
        }
        for (function, element) in dropped {
            self.ask_panel_select(host, &function, vec![element.clone()]);
            self.panel_naming.insert(function, element);
        }
        for function in moved_back {
            if let Some(drawn) = self.drawn.get_mut(&function) {
                drawn.canvas.cancel_move();
                drawn.canvas.cancel_wire();
            }
        }
        // A node named by its line that a command gave a label stays selected by its label (decision of the owner,
        // 2026-11-17), and a node or a terminal that the user renamed by its new name.
        for (function, renamed) in relabelled {
            if let Some(drawn) = self.drawn.get_mut(&function) {
                drawn.canvas.nodes_renamed(&renamed);
            }
            if let Some(inspected) = self.inspected.get_mut(&function) {
                inspected.follow(&renamed);
            }
            let Some(window) = view.window_of(&function) else { continue };
            let selection = &window.selection;
            if selection.function != function
                || !selection.nodes.iter().chain(&selection.terminals).any(|name| renamed.iter().any(|(from, _)| from == name))
            {
                continue;
            }
            let now = |names: &[String]| -> Vec<String> {
                let now = |name: &String| renamed.iter().find(|(from, _)| from == name).map_or(name, |(_, to)| to).clone();
                names.iter().map(now).collect()
            };
            // A wire named by a name that is gone would refuse the whole selection.
            let stays = |wire: &str| !wire.contains('@') && !renamed.iter().any(|(from, _)| wire_names(wire, from));
            let wires = selection.wires.iter().filter(|wire| stays(&wire.wire)).cloned().collect();
            let asked = Selection { nodes: now(&selection.nodes), wires, terminals: now(&selection.terminals) };
            self.ask_select(host, &function, asked);
        }
        for (function, node) in added {
            if let Some(drawn) = self.drawn.get_mut(&function) {
                drawn.canvas.node_added(&node);
            }
        }
        self.reselect_renamed.extend(reselect);
        let mut to_reselect = Vec::new();
        let inspected = &mut self.inspected;
        self.reselect_renamed.retain(|pending| {
            let Some(window) = view.window_of(&pending.function) else { return false };
            let selection = &window.selection;
            let untouched = selection.is_empty()
                || (selection.function == pending.function
                    && selection.nodes == [pending.old_name.as_str()]
                    && selection.wires.is_empty()
                    && selection.terminals.is_empty());
            if !untouched {
                return false;
            }
            let Some(drawing) = window.drawing.as_deref() else { return true };
            if let Some(placed) = drawing.placed.iter().find(|placed| placed.key == pending.new_key && !placed.name.is_empty()) {
                if let Some(inspected) = inspected.get_mut(&pending.function) {
                    inspected.follow(&[(pending.old_name.clone(), placed.name.clone())]);
                }
                to_reselect.push((pending.function.clone(), Selection { nodes: vec![placed.name.clone()], ..Selection::default() }));
                return false;
            }
            // Wait only while the drawing still shows the pre-rename node.
            drawing.placed.iter().any(|placed| placed.key == pending.old_key)
        });
        for (function, asked) in to_reselect {
            self.ask_select(host, &function, asked);
        }
        let mut again = Vec::new();
        let selected_in = &mut self.selected_in;
        self.selecting.retain(|(selection, function, reply)| match reply.take() {
            None => true,
            Some(Ok(_)) => {
                worked = true;
                *selected_in = Some(view.generation);
                false
            }
            Some(Err(error)) => {
                let without = without_lines(selection);
                if without != *selection {
                    again.push((function.clone(), without));
                } else {
                    failures.push((reply.said_in(function), Said::message(format!("view.select: {}", error.message))));
                }
                false
            }
        });
        let search = &mut self.search;
        self.search_selecting.retain(|(function, part, reply)| match reply.take() {
            None => true,
            Some(Ok(_)) => {
                worked = true;
                *selected_in = Some(view.generation);
                false
            }
            Some(Err(error)) => {
                search.drop_coming(function);
                let message = if error.code == "edit.unknown" { part.gone() } else { Said::message(format!("view.select: {}", error.message)) };
                failures.push((reply.said_in(function), message));
                false
            }
        });
        for (function, selection) in again {
            self.search.names_no_line(&function);
            self.ask_select(host, &function, selection);
        }
        self.placing.retain_mut(|placing| {
            if !placing.answered {
                match placing.reply.take() {
                    None => {}
                    Some(Ok(_)) => {
                        worked = true;
                        placing.answered = true;
                    }
                    // A request refused is over: the dock follows the session again.
                    Some(Err(error)) => {
                        failures.push((placing.reply.window(), Said::message(format!("{}: {}", placing.id, error.message))));
                        return false;
                    }
                }
            }
            !(placing.answered && placing.done(view))
        });
        if worked {
            self.messages.take_back_refusal();
        }
        for (window, failure) in failures {
            self.messages.say_in(window, Kind::Refusal, failure);
        }
        if let Some((tab, reply)) = &self.asking_show
            && (reply.take().is_some() || view.main.tab().as_ref() == Some(tab))
        {
            self.asking_show = None;
        }
        // The history, after each change of what is published.
        if let Some(result) = self.history.asked.as_ref().and_then(Reply::take) {
            self.history.asked = None;
            if let Ok(value) = result {
                // Where the history stands: a step undone stays in the list, before the last one done.
                let done = value.get("undo").and_then(Value::as_u64);
                let steps = value.get("steps").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
                let at = done.and_then(|done| steps.iter().position(|step| step.get("step").and_then(Value::as_u64) == Some(done)));
                let step = at.and_then(|at| steps.get(at));
                let text = |key: &str| step.and_then(|step| step.get(key)).and_then(Value::as_str);
                let last = step.and_then(step_named);
                if last != self.history.last {
                    self.step_in = self.focus.clone().filter(|tab| self.native.contains(tab) && !self.root_focused);
                    self.history.last = last;
                }
                self.history.undo = done.map(|_| text("label").map_or_else(|| says!("the last step"), |label| Said::message(label.to_owned())));
                self.history.redo = value.get("redo").filter(|redo| !redo.is_null()).map(|_| says!("the step undone"));
                if done.is_some() && at.is_none() && value.get("truncated").and_then(Value::as_bool) == Some(true) {
                    // Further down the list: no step is named until it is found.
                    self.history.limit = self.history.limit.saturating_mul(2);
                    self.history.ask(host);
                } else {
                    self.messages.follow_step(done, text("author") == Some("user"));
                    // Enough for the next undo.
                    self.history.limit = at.unwrap_or(0) + 2;
                }
            }
        }
        if self.history.asked.is_none() && self.history.generation != Some(view.generation) {
            self.history.generation = Some(view.generation);
            self.history.ask(host);
        }
    }

    /// Follows the run the window started: what the session answered, then how the run goes, to its end.
    fn follow_run(&mut self, host: &dyn Host, view: &Published, ctx: &egui::Context) {
        let Some(running) = &mut self.running else { return };
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(running::EVERY));
        let function = running.function.clone();
        let now = ctx.input(|input| input.time);
        let heard = running.follow(host, now);
        if running.follow_queues(host, now) {
            ctx.request_repaint();
        }
        // A run that ends at its first answer still has its values to read, after it.
        if let Some(run) = running.run()
            && self.panel_values.as_ref().is_none_or(|values| values.run != run)
        {
            if let Some(before) = &self.panel_values {
                self.operator.keep(before);
            }
            self.panel_values = Some(panel_values::PanelValues::new(&function, run, file_checked(view, &function)));
        }
        match heard {
            running::Heard::Going => {}
            running::Heard::Ended(mut outcome) => {
                // The check names the node better than the report of the run.
                let listed = view.functions.iter().find(|listed| listed.function == function);
                if let Some(not_run) = &mut outcome.not_run
                    && let Some(refusal) = listed.and_then(|listed| listed.refused.as_ref())
                    && refusal.error.as_ref().is_some_and(|error| not_run.fault.as_ref().is_some_and(|fault| fault.is(error)))
                {
                    not_run.why.clone_from(&refusal.said);
                }
                // The operator window says it, unless it was closed since.
                let by_operator = self.running.take().is_some_and(|running| running.by_operator())
                    && view.operator.as_ref().is_some_and(|operator| operator.function == function);
                if let Some(told) = &outcome.told
                    && (told.failed || told.lost.is_some() || !(by_operator || self.sees_end_of(&function, view)))
                {
                    self.say_run(&function, told.clone());
                }
                self.outcomes.insert(function, outcome);
            }
            running::Heard::Failed(message) => {
                // The lines heard before stay in `Console`.
                let console = self.running.take().map(running::Running::into_console).unwrap_or_default();
                let outcome = running::Outcome { said: says!("Failed: {why}", why = &message), console, ..running::Outcome::default() };
                self.say_run(&function, running::Told::failed(message));
                self.outcomes.insert(function, outcome);
            }
        }
    }

    /// Reads the values of the panel of the run the window started, once a frame while a view of its panel shows it (`run.panel`,
    /// architecture 13.3): a run that has its id takes the place of the last one. After the run, its values stay until the
    /// file of its function changes (ide.md 3). Takes the answers of `run.set_element`.
    fn follow_panel_values(&mut self, host: &dyn Host, view: &Published, ctx: &egui::Context) {
        self.take_settings();
        let going = self.running.as_ref().and_then(running::Running::run).map(str::to_owned);
        let Some(values) = &mut self.panel_values else {
            self.panel_shown.clear();
            return;
        };
        // The merged elements of another run are no longer shown.
        self.panel_shown.retain(|_, (from, _)| from.0 == values.run);
        let file = file_checked(view, &values.function);
        if going.as_ref().is_some_and(|run| *run == values.run) {
            values.file = file;
        } else if values.file != file {
            self.operator.keep(values);
            self.panel_values = None;
            self.panel_shown.clear();
            return;
        }
        if std::mem::take(&mut self.panel_values_wanted) && !values.ended() {
            values.follow(host);
            ctx.request_repaint();
        }
    }

    /// The values of the panel of the last run the window started of `function`, as `run.panel` gave them so far.
    pub fn panel_values(&self, function: &str) -> Option<&panel_values::PanelValues> {
        self.panel_values.as_ref().filter(|values| values.function == function)
    }

    /// The run of the window, whose panel a user operates: going, in real time, and of `function`.
    fn operated_run(&self, function: &str) -> Option<String> {
        let running = self.running.as_ref().filter(|running| running.function == function && running.real_time())?;
        running.run().map(str::to_owned)
    }

    /// A control operated on the panel of the run going: `run.set_element`, as an agent does it (ide.md 3). `operator`, the
    /// function of the operator window when it is operated there.
    fn set_element(&mut self, host: &dyn Host, run: &str, intent: labcraft_panel::Intent, operator: Option<&str>) {
        let (element, act) = match intent {
            labcraft_panel::Intent::Operate { element, act } => (element, act),
            labcraft_panel::Intent::Say(text) => {
                self.say(text);
                return;
            }
            _ => return,
        };
        let value = match act {
            labcraft_panel::Act::Set(value) => value,
            labcraft_panel::Act::Press => Value::Bool(true),
            labcraft_panel::Act::Release => Value::Bool(false),
        };
        let reply = host.send("run.set_element", json!({ "run": run, "element": element, "value": value }));
        let reply = reply.asked_in(self.messages.here.clone());
        self.settings_asked.push(SettingAsked { element, operator: operator.map(str::to_owned), reply });
    }

    /// Takes the answers of `run.set_element`: a refusal is said, as the window says what a command refused, by the operator
    /// window for what was set there, unless it was closed since.
    fn take_settings(&mut self) {
        let mut said = Vec::new();
        self.settings_asked.retain(|SettingAsked { element, operator, reply }| match reply.take() {
            None => true,
            Some(Ok(_)) => false,
            // The run ended before the value came: nothing to say.
            Some(Err(error)) if matches!(error.code, "run.not_running" | "run.unknown") => false,
            Some(Err(error)) => {
                said.push((operator.clone(), reply.window(), says!("{element}: {why}", element, why = Said::as_it_is(error.message))));
                false
            }
        });
        for (operator, window, text) in said {
            if operator.is_some_and(|function| self.operator.is_of(&function)) {
                self.operator.refuse(text);
            } else {
                self.messages.say_in(window, Kind::Refusal, text);
            }
        }
    }

    /// A view of the panel shows the run of the window at this frame: its values are read at the next one.
    pub fn want_panel_values(&mut self) {
        self.panel_values_wanted = true;
    }

    /// The lines of the run of `function` that the window started, going or ended, for the view `Console` (ide.md 4): a run
    /// started again has its own, which starts empty. None for a function the window never ran.
    pub fn console_of(&self, function: Option<&str>) -> &Console {
        static NONE: std::sync::LazyLock<Console> = std::sync::LazyLock::new(Console::default);
        let Some(function) = function else { return &NONE };
        match &self.running {
            Some(running) if running.function == function => running.console(),
            _ => self.outcomes.get(function).map_or(&*NONE, |outcome| &outcome.console),
        }
    }

    /// What `Console` says of `function` while it has no line.
    fn console_none(&self, function: Option<&str>) -> &'static str {
        let Some(function) = function else { return tl!("No function shown") };
        let starting = self.starting.as_ref().is_some_and(|(of, ..)| of == function);
        if starting || self.running.as_ref().is_some_and(|running| running.function == function) {
            tl!("This run has written no line with console.write_line yet")
        } else if self.outcomes.get(function).is_some_and(|outcome| !outcome.said.is_empty()) {
            tl!("This run wrote no line with console.write_line")
        } else {
            tl!("No run of this function yet")
        }
    }

    /// What the `Run` panel says of the run of `function` that the window started: going, or how it ended.
    fn run_said(&self, view: &Published, function: Option<&str>, now: f64) -> Option<panels::RunSaid> {
        let function = function?;
        match &self.running {
            Some(running) if running.function == function => {
                let ended = self.panel_values.as_ref().is_some_and(|values| running.run() == Some(values.run.as_str()) && values.ended());
                Some(panels::RunSaid { said: running.said(ended, now), queues: running.queues.lines().to_vec(), ..panels::RunSaid::default() })
            }
            _ => {
                let outcome = self.outcomes.get(function)?;
                let mut not_run = outcome.not_run.as_deref().cloned();
                // A click on `Run` greyed: the error of now, and once the program has none, the run before alone.
                if not_run.as_ref().is_some_and(|not_run| not_run.greyed) {
                    let listed = view.functions.iter().find(|listed| listed.function == function);
                    not_run = listed.and_then(|listed| listed.refused.as_deref()).map(NotRun::of);
                }
                if not_run.is_none() && outcome.said.is_empty() {
                    return None;
                }
                let leads = not_run.as_ref().and_then(|not_run| not_run.fault.as_ref()).is_some_and(|fault| problems::leads(view, fault));
                Some(panels::RunSaid {
                    said: outcome.said.clone(),
                    not_run,
                    leads,
                    unrecorded: outcome.unrecorded,
                    queues: Vec::new(),
                    lost: outcome.lost.clone(),
                    lost_more: outcome.lost_more,
                })
            }
        }
    }

    /// Starts a run of `function` with what it is given, on the bench of the window: on a simulation file, or on the bench
    /// by default, once the window knows the files of the project. A file the window showed, chosen or by default, that
    /// is gone by then is said so: the run never falls back to Real hardware unseen.
    fn start_run(&mut self, host: &dyn Host, function: String, given: running::Given) {
        self.led = None;
        self.outcomes.remove(&function);
        self.messages.take_back_run();
        self.operator.take_back_refusal();
        self.run_from.clone_from(&self.messages.here);
        if !given.by_operator() {
            self.prefs_changed |= self.areas.bring_run(Arc::make_mut(&mut self.workspace));
        }
        if self.reaches_hardware && self.run_on != Some(running::RunOn::RealHardware) {
            self.simulations.ask(host);
            let shown = match self.bench(Some(&function)) {
                running::RunOn::File(file) => Some(running::RunOn::File(file)),
                running::RunOn::RealHardware => self.run_on.clone(),
            };
            self.starting = Some((function, shown, given));
        } else {
            let on = self.bench(Some(&function));
            self.running = Some(running::Running::start_given(host, &function, self.now, self.settings.record_values, &on, given));
        }
    }

    /// Whether the session has yet to answer an edit, an undo included: what it published does not have it.
    fn edits_on_their_way(&self) -> bool {
        let edits = |id: &str| {
            matches!(id, "history.undo" | "history.redo") || labcraft_engine::registry::command(id).is_some_and(|command| command.undoable)
        };
        self.fields_waiting() || self.texts.values().any(text::Editing::saving) || self.pending.iter().any(|(id, _)| edits(id))
    }

    /// `Run` of a function that has an error: no run starts, `Problems` comes in front with the line of the error lit, and its
    /// function is shown, its node selected (ide.md 3). An area that is folded stays folded.
    fn lead_to_error(
        &mut self,
        function: &str,
        refusal: &labcraft_engine::refusal::Refusal,
        host: &dyn Host,
        view: &Published,
        outward: &mut Vec<Outward>,
    ) {
        let not_run = NotRun::of(refusal);
        let fault = not_run.fault.clone();
        // The run before stays, its outputs and its lines, under what the panel says of this one: nothing ran. Not one that was
        // refused, which gave none.
        let before = self.outcomes.remove(function).unwrap_or_default();
        let ran = before.not_run.as_ref().is_none_or(|not_run| not_run.greyed);
        let before = if ran { before } else { running::Outcome { console: before.console, ..running::Outcome::default() } };
        self.outcomes.insert(function.to_owned(), running::Outcome { not_run: Some(Box::new(not_run)), ..before });
        self.led = None;
        self.prefs_changed |= self.areas.bring_forward(Arc::make_mut(&mut self.workspace), &Pane::Problems);
        // From a detached window: `Problems` alone says which.
        self.project_raised |= self.messages.here.is_some() && fault.is_none();
        if let Some(fault) = fault {
            // From a detached window, to a function that the window of the project shows: it comes to the front.
            let there = file_of(view, function).is_some_and(|file| file == fault.file);
            self.project_raised |= self.messages.here.is_some() && !there && !problems::is_detached(view, &fault);
            self.go_to_fault(&fault, Some(host), view, outward);
        }
        self.messages.say(Kind::NotRun, says!("Run: {why}", why = Said::message(refusal.said.clone())));
    }

    /// Goes to an error of the program as a click on its line in `Problems`, which is lit; its function takes the keyboard.
    fn go_to_fault(&mut self, fault: &Fault, host: Option<&dyn Host>, view: &Published, outward: &mut Vec<Outward>) {
        let shown = self.target(view);
        let Some(asked) = self.problems.go_to(view, shown, &unparsed(&self.texts), fault) else { return };
        if let panels::Asked::ShowAt { function, .. } | panels::Asked::Show { function, .. } = &asked {
            self.keys_to = Some((Opened::Function(function.clone()), self.keyboard.clone()));
        }
        self.panel_asked(asked, host, view, outward);
    }

    /// The operator window (ide.md 9), while the session holds it open: a window of the system where the app opens them, else
    /// a window floating in the window of the project (the web). Closing it asks the session, and closes no tab.
    fn show_operator(&mut self, ui: &mut egui::Ui, host: &dyn Host, view: &Published, outward: &mut Vec<Outward>) {
        let Some(published) = view.operator.clone() else {
            self.operator.close();
            self.operator_closed = None;
            return;
        };
        // Closed here: hidden until the session says so, unless it opens it again meanwhile.
        if self.operator_closed == Some(published.generation) {
            return;
        }
        self.operator_closed = None;
        let ctx = ui.ctx().clone();
        // Brought to the front again by `view.operator_window`.
        let raised = self.operator.raised != published.raised;
        let fresh = self.operator.follow(published.opened, &published.function) || !self.operator.open || raised;
        self.operator.raised = published.raised;
        self.operator.follow_renames(&published.renamed);
        let title = tf!("{function}: operator", function = published.function);
        let system = WindowHost::of(&ctx);
        let close;
        let mut asked = None;
        if detached::opens_over(&ctx) {
            let place = (!self.operator.open).then(|| operator::place(&ctx, self.prefs.operator.as_ref()));
            let document = kit_shell::document::Document { mark: brand_mark(), name: "labcraft", title: &title, back: None, place };
            let shown = kit_shell::document::show(ui, "operator", &document, |ui| asked = self.operator_body(ui, host, view, &published));
            close = shown.close;
            if let Some(viewport) = shown.viewport {
                if fresh {
                    system.act(viewport, WindowAction::Focus);
                }
                // Where the user puts it, kept for the next time it opens.
                let placement = system.placement(viewport, self.prefs.operator.clone());
                if placement.is_some() && placement != self.prefs.operator {
                    self.prefs.operator = placement;
                    self.prefs_changed = true;
                }
            }
        } else {
            let mut open = true;
            let id = egui::Id::unique("ide-operator");
            if fresh {
                ctx.move_to_top(egui::LayerId::new(egui::Order::Middle, id));
            }
            egui::Window::new(&title).id(id).open(&mut open).default_size(egui::vec2(640.0, 440.0)).constrain(true).show(&ctx, |ui| {
                kit_shell::dialog::edges(ui);
                asked = self.operator_body(ui, host, view, &published);
            });
            close = !open;
        }
        self.operator.open = true;
        if close {
            let reply = host.send("view.close_operator_window", json!({}));
            self.pending.push(("view.close_operator_window".to_owned(), reply));
            self.operator_closed = Some(published.generation);
            self.operator.close();
            return;
        }
        match asked {
            Some(panels::Asked::Window(keys::RUN)) => {
                self.operator_run(host, view, &published, outward);
                // Its bar was drawn before: it says a refusal at the next frame.
                ctx.request_repaint();
            }
            Some(asked) => self.panel_asked(asked, Some(host), view, outward),
            None => {}
        }
    }

    /// What the operator window shows (ide.md 9): `Run` and `Abort`, what the run runs on and how it goes, then the panel
    /// alone, as the view `Panel` draws it during a run. No click selects or moves.
    fn operator_body(
        &mut self,
        ui: &mut egui::Ui,
        host: &dyn Host,
        view: &Published,
        published: &labcraft_engine::view::Operator,
    ) -> Option<panels::Asked> {
        let function = published.function.as_str();
        let mut asked = None;
        if ui.ctx().viewport_id() != egui::ViewportId::ROOT {
            self.messages.follow_input(ui.ctx(), None);
        }
        // Its keys while it has focus, in a window of the system: Run and Abort; nothing else acts from it.
        if ui.ctx().viewport_id() != egui::ViewportId::ROOT && ui.input(|input| input.viewport().focused.unwrap_or(false)) {
            for command in self.key_hits(ui.ctx(), view) {
                match command.id.as_str() {
                    keys::RUN => asked = Some(panels::Asked::Window(keys::RUN)),
                    // As its button: a run of another function is not its to abort.
                    keys::STOP if self.running.as_ref().is_some_and(|running| running.function == function) => {
                        asked = Some(panels::Asked::Window(keys::STOP));
                    }
                    keys::HELP => self.help_on.forget_wanted(),
                    _ => {}
                }
            }
        }
        let elements = self.operator_elements(published);
        let refused = self.operator_refused(view, function, elements.as_deref());
        let key = |id: &str| keys::key_of(&self.keymap, &CommandRef::new(id));
        egui::Frame::new().inner_margin(egui::Margin::symmetric(8, 6)).show(ui, |ui| {
            ui.horizontal(|ui| {
                let (run_key, why) = (key(keys::RUN), refused.as_ref().err().map(|why| NoRun::said(why).to_string()));
                let (name, hover) = (tf!("Run {function}", function), run_hover(why.as_deref(), run_key.as_deref()));
                if run_tool(&name, true, &refused, self.theme().color("mark.invalid"), hover, ()).button(ui).clicked() {
                    asked = Some(panels::Asked::Window(keys::RUN));
                }
                let abortable = self.running.as_ref().is_some_and(|running| running.function == function && !running.stopping());
                let abort_key = key(keys::STOP);
                let abort_hover = hover_of(keys::STOP, abort_key.as_deref());
                if icon::named_button(ui, Icon::Stop, abortable, &tf!("Abort the run of {function}", function), abort_hover).clicked() {
                    asked = Some(panels::Asked::Window(keys::STOP));
                }
                ui.separator();
                // It runs in real time, whatever the toolbar says (ide.md 9).
                ui.label(RichText::new(tf!("On: {bench}", bench = self.bench_label(function, true))).weak());
                ui.separator();
                // How the run goes, then why the last value was refused, or else what keeps `Run` greyed.
                let going = self.running.as_ref().is_some_and(|running| running.function == function);
                let said = self.run_said(view, Some(function), self.now);
                if let Some(said) = said.as_ref().filter(|_| going) {
                    ui.label(said.said.to_string());
                }
                if let Some(why) = self.operator.refusal() {
                    // On one line: the hover of a text cut by the edge says all of it.
                    let label = ui.add(egui::Label::new(RichText::new(why.to_string()).color(ui.visuals().warn_fg_color)).truncate());
                    // The readers of the screen announce it, as they do a refusal in the status bar.
                    ui.ctx().accesskit_node_builder(label.id, |node| node.set_live(egui::accesskit::Live::Polite));
                    return;
                }
                match (said, &refused) {
                    _ if going => {}
                    (_, Err(why)) => {
                        let error = matches!(why, NoRun::Error(_));
                        let colour = if error { ui.visuals().error_fg_color } else { ui.visuals().warn_fg_color };
                        ui.add(egui::Label::new(RichText::new(why.said().to_string()).color(colour)).truncate());
                    }
                    (Some(said), Ok(())) => {
                        ui.label(said.said.to_string().lines().next().unwrap_or_default().to_owned());
                    }
                    (None, Ok(())) => {}
                }
            });
        });
        ui.separator();
        let Some(elements) = elements else {
            let why = tf!("This function does not draw now: see {problems} in the window of the project", problems = tl!("Problems"));
            centred(ui, egui::Label::new(RichText::new(why).weak()));
            return asked;
        };
        if elements.is_empty() {
            centred(ui, egui::Label::new(RichText::new(tl!("No element on the panel.")).weak()));
            return asked;
        }
        // While the run goes, and after it until every change it made is read.
        if self.panel_values(function).is_some_and(|values| !values.ended())
            || self.running.as_ref().is_some_and(|running| running.function == function)
        {
            self.want_panel_values();
        }
        let theme = if self.settings.dark { labcraft_panel::Theme::Dark } else { labcraft_panel::Theme::Light };
        let operated = self.operated_run(function);
        let pane = &mut self.operator.pane;
        let intents = egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| pane.show(ui, &elements, theme, true)).inner;
        self.operator.follow_typing(&elements);
        let mut why = None;
        for intent in intents {
            if let labcraft_panel::Intent::Say(text) = intent {
                why = Some(text);
                continue;
            }
            match &operated {
                Some(run) => {
                    if matches!(intent, labcraft_panel::Intent::Operate { act: labcraft_panel::Act::Set(_), .. }) {
                        self.operator.take_back_refusal();
                    }
                    self.set_element(host, run, intent, Some(function));
                }
                // A run of the function that is not operated (it has not given its id yet): nothing is set.
                None if self.running.as_ref().is_some_and(|running| running.function == function)
                    || self.starting.as_ref().is_some_and(|(starting, _, _)| *starting == function) => {}
                None => {
                    let labcraft_panel::Intent::Operate { element, act } = intent else { continue };
                    self.operator.operate(&elements, &element, act);
                }
            }
        }
        // After the others: the gesture on another control that entered the value refused does not take the reason away.
        if let Some(why) = why {
            self.operator.refuse(why);
            ui.ctx().request_repaint();
        }
        asked
    }

    /// The elements the operator window shows: its panel with the values of its controls and of the last run.
    fn operator_elements(&mut self, published: &labcraft_engine::view::Operator) -> Option<Arc<[labcraft_panel::Element]>> {
        let values = self.panel_values.as_ref().filter(|values| values.function == published.function);
        published.panel.as_ref().map(|panel| self.operator.elements(panel, published.generation, values))
    }

    /// Why `Run` is greyed in the operator window: what greys it everywhere, then an input that no control gives.
    fn operator_refused(&self, view: &Published, function: &str, elements: Option<&[labcraft_panel::Element]>) -> Result<(), NoRun> {
        self.can_start(view, Some(function))?;
        let Some(listed) = view.functions.iter().find(|listed| listed.function == function) else { return Ok(()) };
        let Some(elements) = elements else {
            return Err(says!("Run: the function does not draw now: see {problems}", problems = says!("Problems")).into());
        };
        match self.operator.missing(listed, elements, self.panel_values(function), self.operator.pane.pending(elements)) {
            Some(missing) => Err(missing.said().into()),
            None => Ok(()),
        }
    }

    /// `Run` of the operator window: the values of its controls, in real time, on what `Run` of the window of the
    /// project chose; a run started by the user, which asks no question (io.md 9).
    fn operator_run(&mut self, host: &dyn Host, view: &Published, published: &labcraft_engine::view::Operator, outward: &mut Vec<Outward>) {
        let function = published.function.clone();
        let elements = self.operator_elements(published);
        match self.operator_refused(view, &function, elements.as_deref()) {
            Ok(()) => {}
            // As for `Run` of a tab, the session judges an edit on its way.
            Err(NoRun::Error(_)) if self.edits_on_their_way() => {}
            Err(NoRun::Error(refusal)) => {
                self.lead_to_error(&function, &refusal, host, view, outward);
                // The error is in the window of the project.
                self.project_raised = true;
                return;
            }
            // Its bar says why. A refused `Run` leaves what is typed alone: the field enters it when the focus leaves it, as the
            // window does.
            Err(NoRun::Other(_)) => return,
        }
        let Some(mut elements) = elements.filter(|_| view.functions.iter().any(|listed| listed.function == function)) else { return };
        // What is typed in a field that still has the focus is the operator's: entered before the controls are read (#613).
        // No run of the function goes here (`can_start` refused otherwise), so it is the window's to hold, not the run's.
        let typed = self.operator.pane.enter_typed(&elements);
        if !typed.is_empty() {
            for intent in typed {
                match intent {
                    labcraft_panel::Intent::Operate { element, act } => self.operator.operate(&elements, &element, act),
                    // A unit that spells two (#610): said, and no run starts on a value the operator did not mean.
                    labcraft_panel::Intent::Say(text) => {
                        self.operator.refuse(text);
                        return;
                    }
                    _ => {}
                }
            }
            let Some(again) = self.operator_elements(published) else { return };
            elements = again;
        }
        // The values of the run before stay until the new run starts (scenario 1, point 5): its controls give way at once.
        let before = self.panel_values.as_ref().filter(|values| values.function == function).map(|values| values.run.as_str());
        let panel = self.operator.start(&elements, before);
        self.start_run(host, function, running::Given { panel: Some(panel), real_time: true });
    }

    /// Asks the session to detach, dock or close a tab, as a gesture on the dock did.
    fn place(&mut self, host: &dyn Host, id: &'static str, tab: Opened) {
        let reply = host.send(id, tab.params()).asked_in(self.messages.here.clone());
        self.placing.push(Placing { tab, id, reply, answered: false });
    }

    fn is_placing(&self, tab: &Opened) -> bool {
        self.placing.iter().any(|placing| placing.tab == *tab)
    }

    /// The tabs of the dock follow the tabs of the session: a function or a type opened has its tab among the tabs of
    /// the project, a detached one its floating window, a tab closed goes, and the tab shown is in front.
    fn sync_tabs(&mut self, ctx: &egui::Context, view: &Published) {
        let detached: Vec<Opened> = view.detached.iter().filter_map(WindowShown::tab).collect();
        // A tab docked again by a command: out of its floating window, then among the tabs below. The layout forgets the
        // window it leaves, or opening the tab again would put it back there.
        for tab in &view.opened {
            let pane = Pane::of(tab);
            if !self.is_placing(tab) && pane::is_floating(self.workspace.layout(), &pane) {
                let _ = self.dock_apply(Action::close(pane.clone()));
                Arc::make_mut(&mut self.workspace).forget_hidden(|closed| *closed == pane);
            }
        }
        self.opening.listed(view);
        self.follow_renamed(view);
        for tab in view.opened.iter().chain(&detached) {
            let pane = Pane::of(tab);
            // A tab the user just closed stays closed while the session closes it.
            if self.workspace.layout().contains(&pane) || self.is_placing(tab) {
                continue;
            }
            let start_alone = areas::centre(self.workspace.layout()) == [Pane::Start];
            let _ = areas::open_in_centre(Arc::make_mut(&mut self.workspace), pane);
            // The start page gives way to the first function opened in its place, not to one that opens in its own window.
            if start_alone && view.opened.contains(tab) {
                let _ = self.dock_apply(Action::close(Pane::Start));
            }
        }
        self.follow_sides(view);
        // A tab detached by a command: into a floating window, where the last one was (decision of the owner, 2026-11-16).
        for tab in &detached {
            let pane = Pane::of(tab);
            if !self.is_placing(tab) && !pane::is_floating(self.workspace.layout(), &pane) {
                let back = self.float(ctx, pane, view.in_windows);
                self.opened_window(ctx, tab, view, back);
            }
        }
        // Those that come with the project have come: a window opened from now on is a new one.
        if view.folder.is_some() {
            self.reopening.windows.clear();
        }
        self.opening.seen(view);
        let gone: Vec<Pane> = self
            .workspace
            .layout()
            .panels()
            .into_iter()
            .filter(|pane| pane.is_tab() && !view.opened.iter().chain(&detached).any(|open| pane.is(open)))
            .cloned()
            .collect();
        for pane in gone {
            self.forget_drawn(&pane);
            let _ = self.dock_apply(Action::close(pane));
        }
        Arc::make_mut(&mut self.workspace).forget_hidden(Pane::is_tab);
        // The tab shown comes to the front once, when the session shows it: after that, the start page or a panel the
        // user brings in front of it stays there.
        let brought = match &self.brought {
            Some(tab) => view.main.shows(tab),
            None => view.main.tab().is_none(),
        };
        if self.asking_show.is_none() && !brought {
            let shown = view.main.tab();
            self.brought.clone_from(&shown);
            if let Some(tab) = &shown {
                let pane = Pane::of(tab);
                if self.workspace.layout().panel_state(&pane) == PanelState::Open {
                    let _ = self.dock_apply(Action::activate(pane));
                }
            }
        }
        self.bring_back(ctx);
        self.bring_without_keys(ctx);
        // A detached window asked for: to the front, with focus.
        if let Some(detached::Raise { tab, keys, since }) = self.raise.take_if(|raise| raise.keys) {
            let pane = Pane::of(&tab);
            if pane::is_floating(self.workspace.layout(), &pane) {
                // Its window of the system, as the dock named it at the last frame; one that opens has the focus once it is there.
                if let Some(viewport) = self.viewport_of(&tab) {
                    ctx.send_viewport_cmd_to(viewport, egui::ViewportCommand::Focus);
                } else if detached::opens_over(ctx) {
                    self.raise = Some(detached::Raise { tab: tab.clone(), keys, since });
                }
                let _ = self.dock_apply(Action::activate(pane));
                // The keys and the commands that take the tab shown act on it.
                self.focus = Some(tab);
            }
        }
    }

    /// Whether the mode "every function in its window" is on, on the start page too, where no session says it.
    fn functions_in_windows(&self) -> bool {
        self.settings.functions_in_windows && self.opens_windows
    }

    /// Forgets the views of a function that no window shows any more.
    fn forget_drawn(&mut self, pane: &Pane) {
        if let Some(function) = pane.function() {
            self.drawn.remove(function);
            self.blocks.remove(function);
            self.panels.remove(function);
        }
    }

    /// Floats the tab of a function into a window of its own, at the place of the last detached window; a window that
    /// comes back with its project, where it was. Whether it is one of those.
    fn float(&mut self, ctx: &egui::Context, pane: Pane, in_windows: bool) -> bool {
        let back = pane.tab().and_then(|tab| self.reopening.take_window(&tab));
        let returns = back.is_some();
        let was = back.flatten();
        let placed = was.is_some();
        let place = was.clone().or_else(|| self.prefs.detached.clone());
        // In the window of the project, kept within it: it may have shrunk since. A window of the system is not in it.
        let over = detached::opens_over(ctx);
        let rect = if in_windows && over && place.is_none() {
            self.beside_the_column(ctx)
        } else {
            let screen = if over { egui::Rect::EVERYTHING } else { ctx.content_rect() };
            let [x, y, width, height] = place.as_ref().map_or(FIRST_PLACE, |place| place.rect);
            let width = width.clamp(240.0, screen.width().max(240.0));
            let height = height.clamp(160.0, screen.height().max(160.0));
            craft_ui_contract::contract::keep_inside(egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(width, height)), screen)
        };
        // A window of the system opens where the last one was on the desktop, a second screen included.
        let placement = place.and_then(|place| place.placement).filter(|_| cfg!(feature = "native-windows"));
        // A window that comes back to a screen that is gone opens on one that is there, and its project keeps where it was
        // until the user moves it.
        let placement = match (placement, was.zip(pane.tab())) {
            (Some(kept), Some((place, tab))) => {
                let landed = detached::landing(ctx, &kept, rect.size());
                if landed.position_px != kept.position_px || landed.normal.size != kept.normal.size {
                    self.reopening.keep_away(reopen::WindowPlace { tab, place, sides: None });
                }
                Some(landed)
            }
            (placement, _) => placement,
        };
        // A window that comes back goes where it was, counted from the dock already (`WindowPlace`), on top of another if
        // it was; it is not the user who moved it there, so it is noted as a cascade is.
        let (kept, placement, moved) = if placed { (rect, placement, true) } else { self.cascaded(ctx, rect.translate(-self.dock_at), placement) };
        if self.dock_apply(Action::float(pane.clone(), kept)).is_err() {
            return false;
        }
        if let Some(placement) = placement.clone() {
            let _ = self.dock_apply(Action::set_native(pane.clone(), Some(placement)));
        }
        if moved && let Some(window) = pane::floating_window(self.workspace.layout(), &pane) {
            self.opening.cascaded.insert(window.id, detached::Cascaded { rect: window.rect, placement });
        }
        returns
    }

    /// The place of the detached windows, kept for the next one: that of the last one the user moved.
    fn keep_place(&mut self) {
        // As the layout has it, from the dock: when the dock moves in the window, no window is one the user moved.
        let same = |place: &Place, window: &Floating<Pane>| *place == Place::of(window);
        let detached = || self.workspace.layout().floating.iter().filter(|window| !pane::is_minimized(window) && window.panels().any(Pane::is_tab));
        // The window that moved, or that is new, since the frame before. One that a cascade placed is not where the user put it.
        let opening = &mut self.opening;
        let moved =
            detached().find(|window| !self.places_seen.get(&window.id).is_some_and(|seen| same(seen, window)) && opening.moved_by_user(window));
        for tab in moved.iter().flat_map(|window| window.panels().filter_map(|pane| pane.tab())) {
            self.reopening.moved(&tab);
        }
        let moved = moved.map(Place::of);
        if moved.is_none() && self.places_seen.len() == detached().count() {
            return;
        }
        self.places_seen = detached().map(|window| (window.id, Place::of(window))).collect();
        let moved = moved.map(|mut place| {
            place.rect[0] += self.dock_at.x;
            place.rect[1] += self.dock_at.y;
            place
        });
        if let Some(moved) = moved
            && self.prefs.detached.as_ref() != Some(&moved)
        {
            self.prefs.detached = Some(moved);
            self.prefs_changed = true;
        }
    }

    /// The drawing and the values of the function of each window, to its canvas.
    fn take_drawing(&mut self, view: &Published) {
        let reduced = self.settings.reduced_motion;
        let whole_pixels = self.settings.whole_pixels;
        let values_shown = self.settings.values_shown;
        for shown in view.windows() {
            let Some(function) = &shown.function else { continue };
            if !self.drawn.contains_key(function) {
                let mut canvas = Canvas::new();
                canvas.set_reduced_motion(reduced);
                canvas.set_whole_pixels(whole_pixels);
                canvas.set_values_shown(values_shown);
                let drawn = Drawn {
                    canvas,
                    gestures: None,
                    fit_values: false,
                    drawing_generation: None,
                    overlay_generation: None,
                    zoom_given: None,
                    split_seen: None,
                };
                self.drawn.insert(function.clone(), drawn);
            }
            let Some(drawn) = self.drawn.get_mut(function) else { continue };
            if drawn.drawing_generation != Some(shown.drawing_generation) {
                drawn.drawing_generation = Some(shown.drawing_generation);
                if let Some(drawing) = &shown.drawing
                    && !drawn.canvas.drawing().is_some_and(|before| Arc::ptr_eq(before, drawing))
                {
                    let before = drawn.canvas.drawing().cloned();
                    let first = before.is_none();
                    // The glide when the file of the function changed; the first drawing of a tab opens readable (notation 7).
                    drawn.canvas.set_drawing(drawing.clone(), shown.glide && !first);
                    let file = file_of(view, function);
                    let library = structures::library_in(&self.callables.catalog, file.as_deref().unwrap_or_default());
                    let held = drawn.canvas.structure_held();
                    let catalog = self.callables.seen_from(file.as_deref());
                    if let Some(new) = held.and_then(|held| structures::again(held, &drawn.canvas, &catalog, &library)) {
                        drawn.canvas.hold_again(new);
                    }
                    if first {
                        // The zoom that the project had it at, else room for the values of a run once they come.
                        if let Some(zoom) = self.reopening.zoom(function) {
                            drawn.canvas.fit();
                            drawn.canvas.zoom_to(zoom);
                        } else {
                            drawn.canvas.open();
                            drawn.fit_values = true;
                        }
                    }
                    // A step of an agent: what it touched, highlighted for a moment (ide.md 8).
                    if let Some(before) = before
                        && self.agent_view.is_pending(function)
                    {
                        let touched = labcraft_editor::touched(&before, drawing);
                        // A drawing that changes nothing, drawn again for another reason, leaves it waiting.
                        if !touched.is_empty() {
                            self.agent_view.drawn(function, &touched);
                            drawn.canvas.highlight(touched, self.now);
                        }
                    }
                }
            }
            // Show, on the notice: highlighted again once the function is shown.
            if self.agent_view.again.as_ref().is_some_and(|(again, _)| again == function)
                && drawn.canvas.drawing().is_some()
                && let Some((_, touched)) = self.agent_view.again.take()
            {
                drawn.canvas.highlight(touched, self.now);
            }
            if drawn.overlay_generation != Some(shown.overlay_generation) {
                drawn.overlay_generation = Some(shown.overlay_generation);
                drawn.canvas.set_values(shown.overlay.clone(), shown.run.clone());
                if std::mem::take(&mut drawn.fit_values) && shown.overlay.as_ref().is_some_and(|overlay| overlay.top > 0) {
                    drawn.canvas.fit_again();
                }
            }
        }
    }

    /// Whether the window reads folders of the disk, outside the project, or why not: that of the web does not.
    fn reads_folders(&self) -> Result<(), &'static str> {
        if self.in_memory { Err(catalog::NO_FOLDERS) } else { Ok(()) }
    }

    /// What the window has to offer now, for its menus and its command palette, over the tab that `shown` shows.
    fn offers(&self, shown: &WindowShown, view: &Published) -> keys::Offers {
        let from = shown.tab().or_else(|| self.standing(view));
        keys::Offers {
            ai: self.settings.ai,
            agents: self.offers_agents(),
            in_memory: self.in_memory,
            windows: self.opens_windows,
            in_windows: self.functions_in_windows(),
            hardware: self.reaches_hardware,
            updates: self.checks_updates,
            tab_shown: shown.tab().is_some(),
            views: shown.tab().map_or(VIEWS_OF_A_FUNCTION, |tab| views_of(&tab)),
            back: view.jumps.next(Way::Back, from.as_ref()).is_some(),
            forward: view.jumps.next(Way::Forward, from.as_ref()).is_some(),
            no_export: self.exportable(shown).err(),
            no_run: self.can_run(view, shown.function.as_deref()).err(),
        }
    }

    /// The menus, laid out for the platform, with their keys and their states: those of the function shown act on the
    /// window that has focus.
    fn menus(&self, view: &Published, project: bool) -> Tracked<MenuBar> {
        let offers = self.offers(self.target(view), view);
        let mut menus = keys::menus(&offers);
        // The menu of the system runs its own entry on a key that it shows: there, it shows none (see `show_view_keys`).
        if Target::current() != Target::Mac {
            keys::show_view_keys(&mut menus, &self.keymap);
        }
        // What the layout adds by itself: `Exit` on Windows, `Quit LabCraft` on macOS.
        let added = |english: &'static str| kit_i18n::text(english).to_owned();
        let mut bar = Tracked::new(craft_menu::layout(&menus, Target::current(), &LayoutOptions::new("LabCraft").label(&added)).bar);
        craft_menu::apply_keymap(&mut bar, &self.keymap);
        let shown = self.target(view).function.as_deref();
        // The tab of a file with views of its own: a type, or a library.
        let file_shown = self.target(view).tab().filter(|tab| tab.function().is_none());
        let tab = shown.map(|function| tab_of(view, function)).unwrap_or_default();
        let zones = self.areas.zones(self.workspace.layout());
        craft_menu::apply_state(&mut bar, |command| {
            let id = command.id.as_str();
            let param = |name: &str| command.params.get(name).and_then(Value::as_str).map(str::to_owned);
            match id {
                "project.new" | "project.open" | keys::OPEN_ZIP | keys::HOME | keys::PALETTE | keys::DARK | keys::COLOR_BY_TYPE | keys::ABOUT => {
                    let checked = match id {
                        keys::DARK => Some(self.settings.dark),
                        keys::COLOR_BY_TYPE => Some(self.settings.by_type),
                        _ => None,
                    };
                    // A key that the project holds is changed in the dialog (ide.md 2).
                    let held = keys::setting_of(id).is_some_and(|key| view.settings.project.contains_key(key));
                    item_state(!held, checked)
                }
                _ if catalog::help_page(id).is_some() => item_state(true, None),
                keys::EXPORT_DIAGRAM => item_state(offers.no_export.is_none(), None),
                keys::CONNECT_AGENT => item_state(!self.connect.is_open(), None),
                keys::CHECK_UPDATES => item_state(!self.updates.is_checking(), None),
                keys::REAL_HARDWARE => item_state(true, Some(self.bench(shown) == running::RunOn::RealHardware)),
                keys::FUNCTIONS_IN_WINDOWS => item_state(self.opens_windows, Some(self.functions_in_windows())),
                "view.dock_all" => item_state(project && !view.in_windows && !view.detached.is_empty(), None),
                keys::RECORD => item_state(true, Some(self.settings.record_values)),
                keys::REAL_TIME => item_state(true, Some(self.settings.real_time)),
                keys::SETTINGS | keys::REPORT_BUG => item_state(true, None),
                // Lit for an error of the program, whose hover says it: a click leads there, and one on an entry greyed is lost.
                keys::RUN => item_state(!matches!(offers.no_run, Some(NoRun::Other(_))), None),
                keys::STOP => item_state(self.running.as_ref().is_some_and(|running| !running.stopping()), None),
                // The entry of `Run` that shows a panel, whatever it is.
                "view.toggle_panel" if command.params.get("on").is_some() => item_state(project, None),
                keys::TOGGLE_HELP => item_state(project, Some(self.help_shown(view))),
                "view.toggle_panel" => {
                    let visible = param("panel").and_then(|name| Pane::panel(&name)).is_some_and(|pane| self.view_shown(&pane));
                    item_state(project, Some(visible))
                }
                // As its toggle of the top bar: an area with no view has nothing to show.
                "view.toggle_area" => match param("area").and_then(|name| areas::Area::named(&name)) {
                    Some(area) if project && !zones.zone(area).views.is_empty() => item_state(true, Some(!self.areas.is_folded(area))),
                    _ => item_state(false, Some(false)),
                },
                "view.set_view" => {
                    let asked = (param("view"), param("split"));
                    let now = match &file_shown {
                        Some(tab) => (Some(view_of_file(view, tab.name()).as_str().to_owned()), None),
                        None => (Some(tab.view.as_str().to_owned()), tab.split.map(|split| split.as_str().to_owned())),
                    };
                    item_state(offers.tab_shown, Some(asked == now))
                }
                "view.set_standard_view" => item_state(project, Some(view.standard_everywhere)),
                "view.operator_window" => item_state(shown.is_some_and(|function| no_operator_window(view, function).is_none()), None),
                keys::VALUES => item_state(project, Some(self.settings.values_shown)),
                "history.undo" => item_state(self.history.undo.is_some(), None),
                "history.redo" => item_state(self.history.redo.is_some(), None),
                keys::BACK => item_state(offers.back, None),
                keys::FORWARD => item_state(offers.forward, None),
                // The tab of a type shown closes too.
                "view.close_function" => item_state(offers.tab_shown || self.start_in_front(view), None),
                // On the tabs of the window of the project (ide.md 3).
                "view.close_others" | "view.close_to_the_right" => item_state(view.main.tab().is_some(), None),
                "view.close_all" => item_state(!view.opened.is_empty() || self.workspace.layout().contains(&Pane::Start), None),
                keys::FIT | keys::ZOOM_ACTUAL | "view.open_trace" | keys::OPEN_TRACE | keys::NEXT_PROBLEM | keys::PREVIOUS_PROBLEM => {
                    item_state(shown.is_some(), None)
                }
                keys::SELECT_ALL
                | keys::SELECT_UPSTREAM
                | keys::SELECT_DOWNSTREAM
                | keys::SELECT_ALL_UPSTREAM
                | keys::SELECT_ALL_DOWNSTREAM
                | keys::ARRANGE
                | keys::WIRE
                | keys::QUICK_INSERT
                | keys::DELETE
                | keys::COPY
                | keys::CUT
                | keys::PASTE
                | keys::DUPLICATE
                | keys::SURROUND_MATCH
                | keys::SURROUND_HANDLE
                | keys::SURROUND_FOR
                | keys::SURROUND_LOOP
                | keys::SURROUND_EVENTS
                | keys::EXTRACT_FUNCTION
                | keys::ADD_ARM
                | keys::ADD_CARRY
                | keys::ADD_CLAUSE
                | keys::CONTINUE_ON_ERROR
                | keys::PARALLEL
                | keys::RENAME => item_state(shown.is_some(), None),
                // On the canvas too, the call selected.
                keys::DEFINITION => item_state(shown.is_some() || self.text_file(view).is_some(), None),
                keys::FORMAT => item_state(self.text_file(view).is_some(), None),
                keys::FIND => item_state(!matches!(self.last_view(view), LastView::Canvas(None)), None),
                _ => item_state(project, None),
            }
        });
        bar
    }

    /// The split of `function` as the window shows it: the line the user moves, or moved and the session has not
    /// published yet, else the `tab` the session published (ide.md 3).
    fn divider_shown(&mut self, function: &str, tab: Tab) -> Tab {
        let Some((held_function, held, sent)) = &self.divider_held else { return tab };
        if held_function != function {
            return tab;
        }
        // The tab shows another split, or the session has the place asked, or another one since (an agent's, say): the
        // session's tab again.
        let published = sent.is_some_and(|before| (held.divider - tab.divider).abs() < 1e-9 || (before - tab.divider).abs() > 1e-9);
        if (held.view, held.split) != (tab.view, tab.split) || published {
            self.divider_held = None;
            return tab;
        }
        *held
    }

    /// Whether the window can run `function` now, or why not.
    fn can_run(&self, view: &Published, function: Option<&str>) -> Result<(), NoRun> {
        self.can_start(view, function)?;
        // Arguments cannot be given from a tab: a function that needs one would be refused (`LC8103`); the operator window gives
        // them from its controls.
        if let Some(listed) = function.and_then(|function| view.functions.iter().find(|listed| listed.function == function))
            && !listed.needs.is_empty()
        {
            let inputs = listed.needs.iter().map(|name| format!("`{name}`")).collect::<Vec<_>>().join(", ");
            let why = if listed.needs.len() == 1 {
                says!("Run: {inputs} has no default value; the operator window gives them from its controls", inputs)
            } else {
                says!("Run: {inputs} have no default value; the operator window gives them from its controls", inputs)
            };
            return Err(why.into());
        }
        Ok(())
    }

    /// Whether the file of a function or a type can be deleted now, or why not: the tab of a function that runs has its `Abort`.
    fn can_delete(&self, view: &Published, file: &str) -> Result<(), Said> {
        let running = self.running.as_ref().map(|running| &running.function);
        let function = running.or(self.starting.as_ref().map(|(starting, _, _)| starting));
        if let Some(function) = function.filter(|function| file_of(view, function).as_deref() == Some(file)) {
            return Err(says!("Delete: {function} is running; delete it once the run has ended", function));
        }
        // The history does not keep such a file (commands.md 6.2), and nothing asks before a file goes.
        let too_large = |diagnostic: &labcraft_types::Diagnostic| diagnostic.file == file && diagnostic.code() == labcraft_types::Code::Lc0006;
        if view.report.as_ref().is_some_and(|report| report.diagnostics().iter().any(too_large)) {
            return Err(says!("Delete: {file} is over the size limit, so undo could not put it back; delete it outside LabCraft", file));
        }
        Ok(())
    }

    /// Whether a run of `function` can start now, whatever its arguments, or why not.
    fn can_start(&self, view: &Published, function: Option<&str>) -> Result<(), NoRun> {
        if let Some(why) = labcraft_engine::runs::not_enabled_here() {
            return Err(says!("Run: here, {why}", why = Said::message(why.to_owned())).into());
        }
        let Some(function) = function else { return Err(says!("Run: no function shown").into()) };
        if view.read_only(function) == Some(ReadOnlyKind::Linked) {
            return Err(
                says!("Run: `{function}` belongs to a library of another folder; run a function of your project that calls it", function).into()
            );
        }
        if view.is_shipped(function) {
            return Err(says!("Run: `{function}` belongs to a library of LabCraft; run a function of your project that calls it", function).into());
        }
        // An external function has no body (spec 4.1): a run starts only at a function written in LabCraft (`LC8113`).
        let listed = view.functions.iter().find(|listed| listed.function == function);
        if listed.is_some_and(|listed| listed.external) {
            let why = says!("Run: {function} is an extern function; a run starts only at a function written in LabCraft (LC8113)", function);
            return Err(why.into());
        }
        if let Some(running) = &self.running {
            return Err(if running.function == function {
                says!("{function} is running", function)
            } else {
                says!("Run: {function} is running; one run at a time", function = &running.function)
            }
            .into());
        }
        // A run that waits for its simulation file is one too.
        if let Some((starting, _, _)) = &self.starting {
            return Err(says!("Run: {function} is starting; one run at a time", function = starting).into());
        }
        // The session says which error refuses it, by the rule of `run.start` (commands.md 7).
        match listed.and_then(|listed| listed.refused.clone()) {
            Some(refusal) => Err(NoRun::Error(refusal)),
            None => Ok(()),
        }
    }

    /// The status bar of the window of the project, its left, its middle and its right: the file shown; the message, the
    /// gestures under the pointer or the last step; the place of the cursor in the view `Text`, where a run would go, color by
    /// type, the zoom. The file and the run are those of the window that has focus; the gestures, the cursor and the zoom too,
    /// unless it is a window of the system, whose own bar says them (ide.md 9).
    fn status(&self, view: &Published) -> (Vec<Segment>, Middle, Vec<Segment>) {
        let target = self.target(view);
        let own = window_of(view, self.focus.as_ref().filter(|tab| !self.native.contains(*tab)));
        let shown = target.function.as_deref();
        let left = self.file_segment(view, target).into_iter().collect();
        let middle = self.middle(own.function.as_deref(), None);
        let mut right: Vec<Segment> = self.cursor_segment(view, own).into_iter().collect();
        if shown.is_some() {
            right.extend(self.run_segment(view, target));
            let (text, hover) = if self.settings.by_type {
                let hover = tf!(
                    "Wires in the colour of their type: click for one ink ({view} › {command})",
                    view = tl!("View"),
                    command = table::name(keys::COLOR_BY_TYPE),
                );
                (tl!("Types in colour"), hover)
            } else {
                let hover = tf!(
                    "Wires in one ink: click for the colour of their type ({view} › {command})",
                    view = tl!("View"),
                    command = table::name(keys::COLOR_BY_TYPE),
                );
                (tl!("Types in one ink"), hover)
            };
            right.push(Segment::new(text).hover(hover).command(keys::COLOR_BY_TYPE));
        }
        right.extend(self.zoom_segment(own));
        (left, middle, right)
    }

    /// The file that a window shows, and whether it is written.
    fn file_segment(&self, view: &Published, target: &WindowShown) -> Option<Segment> {
        let of_library = target.library.as_deref().map(|file| view.library_of(file).map_or(file, |listed| listed.name.as_str()));
        let file = target.function.as_deref().and_then(|function| file_of_tab(view, function)).or(target.type_file.as_deref()).or(of_library)?;
        Some(if self.in_memory {
            Segment::new(tf!("{file} · in memory", file)).hover(tl!("The page holds the project in memory: nothing leaves your browser"))
        } else {
            Segment::new(tf!("{file} · saved", file)).hover(tl!("The window writes every change to the file at once"))
        })
    }

    /// Where a run of the function that a window shows would go.
    fn run_segment(&self, view: &Published, target: &WindowShown) -> Option<Segment> {
        let function = target.function.as_deref()?;
        let operator = view.operator.as_ref().is_some_and(|published| self.operator_closed != Some(published.generation));
        self.bench_segment(Some(function), operator)
    }

    /// Where the cursor is in the view `Text` of a window, when it shows one.
    fn cursor_segment(&self, view: &Published, shown: &WindowShown) -> Option<Segment> {
        let (line, column) = self.texts.get(&self.text_shown(view, shown)?)?.cursor()?;
        Some(Segment::new(tf!("Line {line}, column {column}", line, column)).hover(tl!("Where the cursor is in the text")))
    }

    /// The zoom of the canvas of a window. A click opens the zooms (#476): a slider beside six of them, then `Fit`.
    fn zoom_segment(&self, shown: &WindowShown) -> Option<Segment> {
        let (zoom, _) = self.viewport(shown.function.as_deref()?)?;
        let key = |id: &str| keys::key_of(&self.keymap, &CommandRef::new(id));
        let at = |text: &str, zoom: f32| Entry::new(text, None, keys::ZOOM, json!({ "zoom": zoom })).at(zoom);
        let menu = vec![
            at("400 %", 4.0),
            at("200 %", 2.0),
            Entry::new("100 %", key(keys::ZOOM_ACTUAL), keys::ZOOM_ACTUAL, Value::Null).at(1.0),
            at("50 %", 0.5),
            at("25 %", 0.25),
            at("10 %", 0.1),
            Entry::new(table::name(keys::FIT), key(keys::FIT), keys::FIT, Value::Null),
        ];
        let slider = Slider {
            name: tl!("Zoom").to_owned(),
            value: zoom,
            least: labcraft_editor::MIN_ZOOM,
            most: labcraft_editor::MAX_ZOOM,
            stop: 1.0,
            command: keys::ZOOM.to_owned(),
            param: "zoom".to_owned(),
        };
        let hover = tf!("The zoom: click for a slider from 5 % to 400 %, and {fit}", fit = table::name(keys::FIT));
        Some(Segment::new(format!("{:.0} %", zoom * 100.0)).hover(hover).menu(menu).slider(slider))
    }

    /// The middle of the status bar of a window that shows `function`: that of the detached `tab`, or that of the project.
    fn middle(&self, function: Option<&str>, tab: Option<&Opened>) -> Middle {
        Middle {
            message: self.messages.shown_in(tab),
            quiet: self.step_in.as_ref() != tab,
            // What the pointer was over on the canvas, in the last frame (ide.md 2).
            gestures: function.and_then(|function| self.drawn.get(function)).and_then(|drawn| drawn.gestures.as_deref()).map(|hint| {
                let hover = tf!(
                    "What the gestures do on what the pointer is over ({settings}: {hints})",
                    settings = tl!("Settings"),
                    hints = tl!("Hints in the status bar"),
                );
                Segment::new(hint).hover(hover)
            }),
            last: self.history.last.as_ref().map(|last| Segment::new(last.to_string()).hover(tl!("The last step of the history"))),
        }
    }

    /// What the user asked for with a status bar, that of the project or of a detached window.
    fn status_asked(&mut self, answer: kit_shell::status::Answer) -> Option<panels::Asked> {
        if answer.held {
            self.messages.hold(self.now);
        }
        let (command, params) = answer.clicked?;
        // Not a command of the program: the window brings its `Run` panel forward, as its other panels do.
        if command == REVEAL_RUN || command == REVEAL_RUN_SAID {
            self.messages.take_back_run();
            let said = self.run_said_of.take().filter(|_| command == REVEAL_RUN_SAID);
            return Some(match said {
                Some((_, Some(lost))) => panels::to_lost(&lost),
                Some((function, None)) => panels::Asked::RevealRun(function),
                None => panels::Asked::Reveal(Pane::Run),
            });
        }
        if command == REPORT_SAID {
            return self.messages.bug().map(|error| panels::Asked::Report { error: error.to_owned(), file: None });
        }
        if command == CHANGED_SAID {
            self.messages.take_back(Kind::Changed { page: true });
            return self.changed_page.take().map(|tab| panels::Asked::show(&tab, false));
        }
        if command == SEND_SAID {
            self.messages.take_back(Kind::Sent { failed: true });
            return Some(panels::Asked::Command(keys::REPORT_BUG.to_owned(), Value::Null));
        }
        Some(panels::Asked::Command(command, params))
    }

    /// The start page; `alone`, with no project, it says the problems that last too, which have no `Problems` to be in.
    fn start_page(&self, ui: &mut egui::Ui, start: &StartList, alone: bool) -> Option<start::Chosen> {
        let lasting = self.messages.lasting(self.settings.ai).filter(|_| alone).map(|notice| notice.text.to_string());
        let problems = start.problem.as_ref().map(Said::to_string).into_iter().chain(lasting).collect::<Vec<_>>().join("\n");
        let StartActions { main, more } = start_actions(&self.keymap, self.offers_agents(), self.in_memory);
        // Made at each frame, in the language of now.
        let examples = if start.examples { catalog::folders(start.in_memory) } else { Vec::new() };
        start::show(
            ui,
            &start::Page {
                mark: Some(brand_mark()),
                title: "LabCraft",
                line: VERSION,
                actions: &main,
                more: &more,
                recent: &start.recent,
                learn: &catalog::learn(),
                examples: &examples,
                problem: Some(problems.as_str()).filter(|problems| !problems.is_empty()),
            },
        )
    }

    fn chose_on_start(&mut self, chosen: start::Chosen, host: Option<&dyn Host>, view: &Published, outward: &mut Vec<Outward>) {
        let StartActions { main, more } = start_actions(&self.keymap, self.offers_agents(), self.in_memory);
        let action = match chosen {
            start::Chosen::Action(at) => main.get(at),
            start::Chosen::More(at) => more.get(at),
            start::Chosen::Recent(at) => return outward.push(Outward::OpenRecent(at)),
            start::Chosen::Lesson(at) => {
                if let Some(page) = catalog::HELP_PAGES.get(at) {
                    self.run(CommandRef::new(page.command), host, view, outward);
                }
                return;
            }
            start::Chosen::Example(at) => return outward.push(Outward::OpenExample(at)),
        };
        if let Some(action) = action {
            self.run(CommandRef::new(action.id.clone()), host, view, outward);
        }
    }

    /// The dock: the panels, the tabs of the functions, and the detached windows.
    fn dock(
        &mut self,
        ui: &mut egui::Ui,
        host: &dyn Host,
        view: &Arc<Published>,
        start: &StartList,
        entries: &[palette::Entry],
        outward: &mut Vec<Outward>,
    ) {
        self.followers.clear();
        let specs = Specs::of(self, view);
        if *self.specs != specs {
            self.specs = Tracked::new(specs);
        }
        // A detached tab is a window of the system the window draws itself, with its bar and the buttons of the window
        // (ide.md 9), where the app opens windows of the system: the dock keeps its place and draws the others. On the
        // web it floats in the page, a window of the dock, and so it does where the window of the project covers the screen
        // (full screen, or maximized on Wayland) or the desktop does not say where windows are.
        // A tab dragged out of the tabs stays with the dock while the button is held, so that the drag goes on: a window of
        // the system gets no press that began in another window. It takes its window once the button is released.
        let held = ui.input(|input| input.pointer.any_down());
        let own: Vec<Pane> = if detached::opens_over(ui.ctx()) {
            let opened = |pane: &Pane| self.windows.iter().any(|(shown, _)| shown == pane);
            pane::floating(self.workspace.layout()).into_iter().filter(|pane| pane.is_tab() && (!held || opened(pane))).collect()
        } else {
            Vec::new()
        };
        // Known before they are drawn: the runtime may leave one out of a pass.
        self.native = own.iter().filter_map(Pane::tab).collect();
        // The dock draws neither those windows nor the areas folded.
        let zones = self.areas.zones(self.workspace.layout());
        // The column has a layout of its own, of what it shows alone.
        let column = self.column_layout(&zones);
        let mut unseen = Vec::new();
        if column.is_none() {
            unseen = self.areas.hidden(&zones);
            unseen.extend(own.iter().cloned());
        }
        if !unseen.is_empty() {
            let dock_shown: BTreeSet<PanelKey> =
                self.workspace.layout().panels().into_iter().filter(|pane| !unseen.contains(pane)).map(PanelKey::of).collect();
            if *self.dock_shown != dock_shown {
                self.dock_shown = Tracked::new(dock_shown);
            }
        }
        let dock_shown = std::mem::take(&mut self.dock_shown);
        // The dock makes its id of its name: the same in every language.
        let (dock, workspace) = match &column {
            Some(column) => ("Column", Arc::clone(column)),
            None => ("Dock", Arc::clone(&self.workspace)),
        };
        let specs = std::mem::take(&mut self.specs);
        // The tab that had it may be behind already, while the text of the one that shows is read.
        self.keys_to.take_if(|(_, from)| {
            let behind = self.keyboard.is_none() && from.as_ref().is_some_and(Pane::is_tab);
            self.keyboard != *from && !behind
        });
        let mut content = Content {
            ide: self,
            host,
            view,
            start,
            entries,
            zones: zones.clone(),
            asked: Vec::new(),
            chosen: None,
            commands: Vec::new(),
            palette_chosen: None,
            keyed: None,
            with_tabs: Vec::new(),
        };
        // The dock reports its gestures as actions, which the window applies below: what they change around them (the
        // centre, the session) is decided before (decision of the owner, 2026-11-16).
        // The menu of a tab has the window's own Close, which goes through the session (`panel_rows`).
        // A tab closes by its × and a middle click too (#278).
        // The windows of the dock float in the window of the project, which keeps the panels (ide.md 9); the window of the
        // system of a detached tab is the window's own (`Content::own_window`).
        // No drop makes a place that the areas do not have, and a tab released where nothing takes it goes back: released
        // out of the window, or with Ctrl held, it has a window (ide.md 2).
        let config = DockConfig::default()
            .native_windows(false)
            .close_menu_items(false)
            .tab_close_buttons(true)
            .new_dock_zones(false)
            .drop_edges(DockSides::NONE)
            .float_on_empty_drop(false)
            .tab_look(craft_ui_widgets::tabs::PanelTabLook::Pill);
        let hide = if unseen.is_empty() { HidePanels::None } else { HidePanels::Except(&dock_shown) };
        // The bars of icons at the two sides leave their own room; the column has none on its right.
        let margin = egui::Margin { bottom: 6, right: if column.is_some() { 6 } else { 0 }, ..egui::Margin::ZERO };
        let ground = egui::Frame::new().fill(kit_shell::theme::Tokens::of(ui.ctx()).window).inner_margin(margin);
        let output = egui::CentralPanel::default()
            .frame(ground)
            .show(ui, |ui| {
                content.ide.dock_at = ui.max_rect().min.to_vec2();
                // The dock fills the body of a group with the colour of the panels of the `Ui` that it is in.
                ui.visuals_mut().panel_fill = kit_shell::theme::Tokens::of(ui.ctx()).chrome;
                DockArea::new(dock, Bind::given(workspace), &specs, &mut content, config).hide(hide).show(ui)
            })
            .inner;
        let height = craft_ui_contract::runtime::env::Env::of(ui).tokens.size.control.sm;
        let strip = DockSizes::of_scope(ui).strip;
        let focused = craft_ui_contract::runtime::access::focused_node(ui.ctx());
        ui.input(|input| {
            for event in &input.events {
                match event {
                    egui::Event::Key { .. } => content.ide.by_keyboard = true,
                    egui::Event::PointerMoved(_) | egui::Event::PointerButton { .. } => content.ide.by_keyboard = false,
                    _ => {}
                }
            }
        });
        let popups = craft_ui_contract::runtime::overlay::open_popups(ui.ctx());
        for (front, panel) in content.with_tabs.drain(..) {
            for source in &output.sources {
                if let SourceKind::Tab(pane) = &source.kind
                    && !pane::is_floating(content.ide.workspace.layout(), pane)
                    && panel.contains(source.rect.center())
                {
                    let tab = kit_shell::theme::Tab { shown: *pane == front, focus: focused == Some(source.id) };
                    kit_shell::theme::tab_plate(ui, panel, source.rect, height, tab);
                }
            }
            let button = kit_shell::theme::menu_button(panel, strip, height);
            let open = popups.iter().any(|(_, anchor, _)| button.contains(anchor.center()));
            kit_shell::theme::draw_menu_button(ui, panel, strip, height, open, content.ide.by_keyboard);
            kit_shell::theme::round_corners(ui, panel);
        }
        let ide = &mut *content.ide;
        content.commands.extend(bars::dropped_on_area(ui, &ide.areas, ide.workspace.layout()));
        ide.areas.follow_drag(ui.ctx(), ide.workspace.layout());
        ide.areas.whole_bodies(ui.ctx(), output.response.id, ide.workspace.layout());
        let mut windows = output.windows;
        let mut own_actions = Vec::new();
        // What was asked for in each window: that of the project first here, and last to run.
        let of_project = content.take_wanted(None);
        let mut wanted = Vec::new();
        for pane in &own {
            content.ide.messages.here = pane.tab();
            let viewport = content.own_window(ui, pane, &mut own_actions);
            content.ide.messages.here = None;
            windows.extend(viewport.map(|viewport| (pane.clone(), viewport)));
            wanted.push(content.take_wanted(pane.tab()));
        }
        wanted.push(of_project);
        let (chosen, keyed) = (content.chosen, content.keyed);
        // The line under the header follows at the next frame. A pass of the dock that only lays out draws no pane.
        if let Some(keyed) = keyed.filter(|keyed| *keyed != self.keyboard) {
            self.keyboard = keyed;
            ui.ctx().request_repaint();
        }
        self.window_places.retain(|pane, _| own.contains(pane));
        self.specs = specs;
        self.dock_shown = dock_shown;
        self.windows = windows;
        self.give_keys_back(ui.ctx());
        // What the gestures on the dock and the windows of the detached tabs changed: only when there were some.
        let mut of_dock: Vec<Action<Pane>> = output.actions.into_iter().chain(output.requested).collect();
        if let Some(column) = column {
            self.act_on_column(&column, &zones, std::mem::take(&mut of_dock));
        }
        let actions: Vec<Action<Pane>> = of_dock.into_iter().chain(own_actions).collect();
        let moved = !actions.is_empty();
        if actions.iter().any(|action| !matches!(action, Action::Activate { .. })) {
            self.dragged = true;
        }
        let before = if moved { self.tabs_in_dock() } else { Vec::new() };
        let areas_before = moved.then(|| self.areas.note_sizes(self.workspace.layout()));
        for action in actions {
            if let Action::Activate { panel, .. } = &action
                && let Some(tab) = panel.tab()
                && view.main.tab().as_ref() != Some(&tab)
                && !view.is_tab_detached(&tab)
            {
                // A click on the title of a tab in preview leaves it in preview (ide.md 3): an edit or a double click keeps it.
                let reply = host.send(tab.show_command(), show_params(&tab, view.preview.as_ref() == Some(&tab)));
                self.asking_show = Some((tab, reply));
            }
            // Under the rules the dock was drawn with.
            let rules = |pane: &Pane| self.specs.permissions(pane);
            if areas::apply(Arc::make_mut(&mut self.workspace), action, rules).is_ok() {
                self.prefs_changed = true;
            }
        }
        if let Some(before) = areas_before {
            self.areas.settle(Arc::make_mut(&mut self.workspace), &before);
        }
        // A tab that the dock closed, by its ×, its menu, or the × of its window of the system (decision of the owner,
        // 2026-11-16: closing a detached window closes the tab).
        if moved {
            let after = self.tabs_in_dock();
            for tab in before.into_iter().filter(|tab| !after.contains(tab)) {
                if view.opened.contains(&tab) || view.is_tab_detached(&tab) {
                    self.place(host, "view.close_function", tab);
                }
            }
            self.ask_placing(host, view);
        }
        self.keep_place();
        for wanted in wanted {
            self.run_wanted(wanted, host, view, outward);
        }
        if let Some(chosen) = chosen {
            self.chose_on_start(chosen, Some(host), view, outward);
        }
        // The zoom of the canvas of each window, which `view.get_state` returns.
        for shown in view.windows() {
            let Some(function) = &shown.function else { continue };
            if let Some(drawn) = self.drawn.get_mut(function) {
                let (zoom, _) = drawn.canvas.viewport();
                if drawn.zoom_given != Some(zoom) {
                    drawn.zoom_given = Some(zoom);
                    host.set_zoom(function, zoom);
                }
                if let Some(chosen) = drawn.canvas.zoom_to_keep() {
                    self.reopening.painted(function, chosen);
                }
            }
        }
        self.note_left_open(view);
    }

    /// The tabs of functions and of types in the dock, docked or floating.
    fn tabs_in_dock(&self) -> Vec<Opened> {
        self.workspace.layout().panels().into_iter().filter_map(Pane::tab).collect()
    }

    /// The tabs of the window of the project keep one order, the one the user sees (ide.md 3). After a gesture on the
    /// dock, the session takes the order of the strip, by one `view.move_tab` for a tab dragged; otherwise the strip
    /// takes the order of the session, a group at a time, and where it cannot (a tab of another group) the session
    /// takes the order of the strip.
    fn sync_order(&mut self, host: &dyn Host, view: &Published) {
        // The moves asked: until each has its answer, and the next snapshot shows them.
        if let Some(replies) = &mut self.ordering {
            let mut refused = Vec::new();
            replies.retain(|reply| match reply.take() {
                None => true,
                Some(Ok(_)) => false,
                Some(Err(error)) => {
                    refused.push(error.message);
                    false
                }
            });
            let answered = replies.is_empty();
            for message in refused {
                self.say(Said::message(format!("view.move_tab: {message}")));
            }
            if answered {
                self.ordering = None;
            }
            return;
        }
        let (docked, session) = self.orders(view);
        if docked == session {
            self.dragged = false;
            return;
        }
        if !std::mem::take(&mut self.dragged) {
            self.strip_follows(&session, view);
            let (docked, session) = self.orders(view);
            if docked == session {
                return;
            }
        }
        // The session takes the order of the strip: the tabs of the strip, in their order, in the places they hold.
        let mut slots: Vec<usize> = docked.iter().filter_map(|tab| view.opened.iter().position(|open| open == tab)).collect();
        slots.sort_unstable();
        let mut asked = view.opened.clone();
        for (slot, tab) in slots.into_iter().zip(&docked) {
            if let Some(place) = asked.get_mut(slot) {
                place.clone_from(tab);
            }
        }
        let replies = moves(&view.opened, &asked).into_iter().map(|(tab, to)| {
            let mut params = tab.params();
            if let Value::Object(params) = &mut params {
                params.insert("to".to_owned(), json!(to));
            }
            host.send("view.move_tab", params)
        });
        self.ordering = Some(replies.collect());
    }

    /// The tabs of the window of the project docked, in the order of the strip, and in the order of the session.
    fn orders(&self, view: &Published) -> (Vec<Opened>, Vec<Opened>) {
        let layout = self.workspace.layout();
        let docked: Vec<Opened> = layout
            .panels()
            .into_iter()
            .filter(|pane| !pane::is_floating(layout, pane))
            .filter_map(Pane::tab)
            .filter(|tab| view.opened.contains(tab))
            .collect();
        let session = view.opened.iter().filter(|tab| docked.contains(tab)).cloned().collect();
        (docked, session)
    }

    /// The strip takes the order of the session in each group of tabs whose order differs, and each group keeps the tab
    /// it showed.
    fn strip_follows(&mut self, session: &[Opened], view: &Published) {
        for (group, active) in pane::groups(self.workspace.layout()) {
            let tabs: Vec<Pane> = session.iter().map(Pane::of).filter(|pane| group.contains(pane)).collect();
            let now: Vec<&Pane> = group.iter().filter(|pane| tabs.contains(pane)).collect();
            if now.iter().copied().eq(tabs.iter()) {
                continue;
            }
            for pair in tabs.windows(2).rev() {
                if let [moved, before] = pair {
                    let to = craft_behavior::dock::DockPlacement::tab(Some(before.clone()));
                    let _ = self.dock_apply(Action::move_beside(moved.clone(), before.clone(), to));
                }
            }
            // A move shows the tab moved: the group shows again the tab it showed, the tab of the session when it is there.
            let shown = view.main.tab().map(|tab| Pane::of(&tab)).filter(|pane| group.contains(pane));
            if let Some(pane) = shown.or(active) {
                let _ = self.dock_apply(Action::activate(pane));
            }
        }
    }

    /// A tab that the user dragged out of the dock, or back into it, asks the session to detach or to dock it.
    fn ask_placing(&mut self, host: &dyn Host, view: &Published) {
        let tabs: Vec<(Opened, bool)> = self
            .workspace
            .layout()
            .panels()
            .into_iter()
            .filter_map(|pane| pane.tab().map(|tab| (tab, pane::is_floating(self.workspace.layout(), pane))))
            .collect();
        for (tab, floating) in tabs {
            if self.is_placing(&tab) {
                continue;
            }
            let id = match (floating, view.is_tab_detached(&tab)) {
                (true, false) if view.opened.contains(&tab) => "view.detach",
                (false, true) => "view.dock",
                _ => continue,
            };
            if id == "view.detach" {
                self.focus = Some(tab.clone());
            }
            self.place(host, id, tab);
        }
    }

    /// Where the user is: the tab of the detached window that asked, else the one that the window with focus shows, else, while
    /// that of the project shows none, the one of the window where they work.
    fn standing(&self, view: &Published) -> Option<Opened> {
        let working = || self.opening.worked.clone().filter(|tab| view.is_tab_detached(tab));
        self.messages.here.clone().or_else(|| self.target(view).tab()).or_else(working)
    }

    /// Whether the user is on the start page: it is in front of the tabs beside it, and no detached window has the focus.
    fn start_in_front(&self, view: &Published) -> bool {
        let in_a_window = self.working().is_some_and(|tab| view.is_tab_detached(tab));
        !in_a_window && pane::groups(self.workspace.layout()).iter().any(|(_, shown)| *shown == Some(Pane::Start))
    }

    /// The parameters that show a tab, a jump from where the user is.
    fn jump_params(&self, tab: &Opened, preview: bool, view: &Published) -> Value {
        let mut params = show_params(tab, preview);
        if let Some(object) = params.as_object_mut() {
            object.insert("jump".to_owned(), jumps::from(self.standing(view).as_ref()));
        }
        params
    }

    /// Tells the session of a jump to a tab in a window of its own, which the window brings to the front by itself.
    fn jump_to_window(&mut self, tab: &Opened, preview: bool, host: &dyn Host, view: &Published) {
        self.send_show(tab, self.jump_params(tab, preview, view), host);
    }

    fn send_show(&mut self, tab: &Opened, params: Value, host: &dyn Host) {
        let id = tab.show_command();
        let reply = host.send(id, params).asked_in(self.messages.here.clone());
        self.pending.push((id.to_owned(), reply));
    }

    /// The user goes to a tab in a window of its own: its window comes to the front, and the session knows of the jump.
    fn go_to_window(&mut self, tab: Opened, preview: bool, host: Option<&dyn Host>, view: &Published) {
        if let Some(host) = host {
            self.jump_to_window(&tab, preview, host, view);
        }
        self.show_window_of(tab, preview, view);
    }

    /// Whether Back or Forward has somewhere to go now, and what its arrow says: where, or why nowhere.
    fn jump_said(&self, way: Way, view: &Published) -> (bool, String) {
        let Some(tab) = view.jumps.next(way, self.standing(view).as_ref()) else { return (false, kit_i18n::message(way.nowhere())) };
        let name = match tab {
            Opened::Function(function) => function,
            Opened::Type(file) => {
                view.types.iter().chain(&view.shipped_types).find(|listed| listed.file == *file).map_or(file, |listed| &listed.name)
            }
            Opened::Library(file) => view.library_of(file).map_or(file, |listed| &listed.name),
        };
        (true, tf!("To `{name}`", name))
    }

    /// Whether the session has not answered the last Back or Forward: where it goes is where the next one starts, so that it is
    /// waited for.
    fn jumping(&self) -> bool {
        self.pending.iter().any(|(asked, _)| matches!(asked.as_str(), keys::BACK | keys::FORWARD))
    }

    /// `Back` and `Forward` (ide.md 3): the place comes to the front with the keyboard, in the window that shows it.
    fn jump(&mut self, way: Way, host: Option<&dyn Host>, view: &Published) {
        let Some(host) = host else {
            self.say(says!("Open a project first"));
            return;
        };
        let id = match way {
            Way::Back => keys::BACK,
            Way::Forward => keys::FORWARD,
        };
        if self.jumping() {
            return;
        }
        let left = self.standing(view);
        let Some(tab) = view.jumps.next(way, left.as_ref()).cloned() else {
            self.say(Said::message(way.nowhere().to_owned()));
            return;
        };
        self.opening.asked(tab.clone(), true);
        self.keys_to = Some((tab.clone(), self.keyboard.clone()));
        self.led = None;
        if view.is_tab_detached(&tab) {
            self.show_window_of(tab, false, view);
        } else if !view.in_windows {
            self.brought = None;
            self.project_raised |= self.messages.here.is_some();
            self.focus = None;
        }
        let reply = host.send(id, jumps::from(left.as_ref())).asked_in(self.messages.here.clone());
        self.pending.push((id.to_owned(), reply));
    }

    /// Another preview is about to be shown: the text typed in the one that it would replace is written first, with no pause, so
    /// that this edit keeps its tab (ide.md 3).
    fn write_preview(&mut self, host: Option<&dyn Host>, view: &Published) {
        if let Some(host) = host
            && let Some(file) = view.preview.as_ref().and_then(|tab| file_of_opened(view, tab))
            && let Some(editing) = self.texts.get_mut(file)
        {
            editing.update(host, view.checks, view.report.as_ref(), self.now, false);
        }
    }

    fn panel_asked(&mut self, asked: panels::Asked, host: Option<&dyn Host>, view: &Published, outward: &mut Vec<Outward>) {
        match asked {
            panels::Asked::Show { function, preview } => {
                // A detached function comes to the front in its window.
                if view.is_detached(&function) {
                    self.go_to_window(Opened::Function(function), preview, host, view);
                    return;
                }
                // Asked again, it comes to the front again, even when it is the function shown.
                self.brought = None;
                if preview {
                    self.write_preview(host, view);
                }
                let params = if preview { json!({ "function": function, "preview": true }) } else { json!({ "function": function }) };
                self.run(CommandRef::with_params("view.show_function", params), host, view, outward);
            }
            panels::Asked::Front(tab) => {
                let Some(host) = host else { return };
                self.brought = None;
                self.opening.asked(tab.clone(), true);
                self.send_show(&tab, tab.params(), host);
            }
            panels::Asked::Enter(tab) => {
                // A detached one too: a window that floats in that of the project would leave it on the line, and Delete with it.
                self.keys_to = Some((tab.clone(), Some(Pane::Project)));
                self.panel_asked(panels::Asked::show(&tab, false), host, view, outward);
            }
            panels::Asked::ShowUse { found, keep } => self.show_use(&found, keep, host, view, outward),
            // A place of a file: in its view Text, when its tab shows one.
            panels::Asked::ShowAt { function, file, line, column, node } => {
                let tab = tab_of(view, &function);
                let shows = |kind: ViewKind| tab.view == kind || tab.split == Some(kind);
                // Only in a view Text shown: a place kept for later would move the cursor unasked.
                if shows(ViewKind::Text)
                    && let Some(editing) = self.texts.get_mut(&file)
                {
                    editing.reveal = Some(editing.place_of(line, column));
                }
                self.panel_asked(panels::Asked::Show { function: function.clone(), preview: false }, host, view, outward);
                let Some(node) = node else { return };
                if !shows(ViewKind::Diagram) && !shows(ViewKind::Text) {
                    let params = json!({ "function": function, "view": ViewKind::Diagram.as_str() });
                    self.run(CommandRef::with_params("view.set_view", params), host, view, outward);
                }
                self.search.comes_to(&function, node, line, self.now);
            }
            panels::Asked::ToFault(fault) => self.go_to_fault(&fault, host, view, outward),
            panels::Asked::Select(function, selection) => {
                if let Some(host) = host {
                    self.ask_select(host, &function, selection);
                }
            }
            panels::Asked::ShowFile { tab, preview } => {
                // A detached type or library comes to the front in its window.
                if view.is_tab_detached(&tab) {
                    self.go_to_window(tab, preview, host, view);
                    return;
                }
                // Asked again, it comes to the front again, even when it is the tab shown.
                self.brought = None;
                if preview {
                    self.write_preview(host, view);
                }
                self.run(CommandRef::with_params("view.show_file", show_params(&tab, preview)), host, view, outward);
            }
            // A place of a type: its tab, on its view Text, which shows that place.
            panels::Asked::ShowTypeAt { file, at } => {
                if let Some((line, column)) = at
                    && let Some(editing) = self.texts.get_mut(&file)
                {
                    editing.reveal = Some(editing.place_of(line, column));
                }
                let params = json!({ "file": file, "view": "text" });
                self.panel_asked(panels::Asked::ShowFile { tab: Opened::Type(file), preview: false }, host, view, outward);
                if at.is_some() {
                    self.run(CommandRef::with_params("view.set_view", params), host, view, outward);
                }
            }
            panels::Asked::ShowManifest { tab } => {
                let params = json!({ "file": tab.name(), "view": "text" });
                self.panel_asked(panels::Asked::ShowFile { tab, preview: false }, host, view, outward);
                self.run(CommandRef::with_params("view.set_view", params), host, view, outward);
            }
            // A text kept: its tab, on the view Text, whose banner takes it back.
            panels::Asked::ShowText { file } => {
                if let Some(host) = host {
                    self.show_file(host, &file);
                }
                self.run(CommandRef::with_params("view.set_view", json!({ "file": file, "view": "text" })), host, view, outward);
            }
            panels::Asked::OpenFile(path) => outward.push(Outward::OpenFile(path)),
            panels::Asked::Linked(asked) => self.linking_asked(asked, host, view, outward),
            panels::Asked::Command(id, params) => self.run(CommandRef::with_params(id, params), host, view, outward),
            panels::Asked::OnDrawing { function, id, params } => {
                let on_drawing = !inspect::edits_an_input(&id, &params);
                let locked = file_of(view, &function).and_then(|file| self.diagram_locked(view, &file, on_drawing));
                match (locked, host) {
                    (Some(why), _) => self.say(why),
                    // Its commands name the file, not the batch: the selection follows the labels that they give all the same.
                    (None, Some(host)) if id == "commands.batch" => {
                        let reply = host.send(&id, params);
                        self.edits.push((function, reply, None));
                    }
                    (None, _) => self.run(CommandRef::with_params(id, params), host, view, outward),
                }
            }
            // Shown, then moved into a window of its own: the session takes the two in order (ide.md 4).
            panels::Asked::OpenInWindow(tab) => {
                if view.is_tab_detached(&tab) {
                    self.go_to_window(tab, false, host, view);
                    return;
                }
                self.brought = None;
                self.run(CommandRef::with_params(tab.show_command(), tab.params()), host, view, outward);
                self.run(CommandRef::with_params("view.detach", tab.params()), host, view, outward);
                self.focus = Some(tab);
            }
            panels::Asked::Window(id) => self.run(CommandRef::new(id), host, view, outward),
            panels::Asked::Help(topic) => {
                if let Some(window) = self.show_help(view) {
                    let window = window.as_deref();
                    let shown = window.and_then(|function| view.window_of(function)).unwrap_or(&view.main);
                    let terminal = self.terminal_on(shown);
                    self.help_on.pin(window, Some(*topic), shown, terminal);
                    // The help that has the keyboard already keeps it.
                    if self.keys_on != Some(help::panel_id(window)) {
                        self.help.ask(help::panel_id(window), self.now);
                    }
                }
            }
            panels::Asked::Link(address) => outward.push(Outward::OpenLink(address)),
            panels::Asked::Report { error, file } => self.open_report(Some(&error), file, view),
            panels::Asked::RunOn(on) => self.choose_bench(self.followed(view).function.as_deref(), on),
            panels::Asked::Reveal(pane) => self.show_view(&pane),
            panels::Asked::RevealRun(function) => {
                self.show_view(&Pane::Run);
                // The panel is on the function shown, which can be another one since the run started.
                if self.followed(view).function.as_ref() != Some(&function) {
                    self.panel_asked(panels::Asked::Show { function, preview: false }, host, view, outward);
                }
            }
            panels::Asked::PickType { file, terminal, default, add } => {
                let purpose = if add { types::Purpose::Add { default } } else { types::Purpose::Set };
                self.open_types(view, &file, &terminal, purpose);
            }
            panels::Asked::NewFunction { path } => match host {
                Some(host) => self.creating = Some(host.send("function.create", json!({ "path": path }))),
                None => self.new_function.refused(says!("open a project first")),
            },
            panels::Asked::NewLibrary { path } => match host {
                Some(host) => self.creating = Some(host.send("library.create", json!({ "path": path }))),
                None => self.new_function.refused(says!("open a project first")),
            },
            panels::Asked::NewType { path, definition } => match host {
                Some(host) => self.creating = Some(host.send("type.create", json!({ "path": path, "definition": definition }))),
                None => self.new_function.refused(says!("open a project first")),
            },
            panels::Asked::PickDefinition { path } => {
                // Said before the list opens: the session would say it only once a type is chosen.
                match labcraft_engine::new_type_refused(&path, view.types.iter().map(|listed| listed.file.as_str())) {
                    Some(why) => self.new_function.refused(Said::message(why)),
                    None => self.open_definitions(&path),
                }
            }
            panels::Asked::Move(asked) => self.ask_move_to(asked, host, view),
            panels::Asked::Rename { file, name } => match host {
                Some(host) => {
                    if let Some(why) = self.diagram_locked(view, &file, false) {
                        self.renaming.refused(why);
                        return;
                    }
                    let id = if file.ends_with(".lct") { "type.rename" } else { "function.rename" };
                    self.renamed = Some(host.send(id, json!({ "file": file, "name": name })));
                }
                None => self.renaming.refused(says!("open a project first")),
            },
            panels::Asked::Delete { file } => {
                // Asked twice before its line is gone, it goes once.
                if self.deleting.iter().any(|deleting| deleting.file == file) {
                    return;
                }
                match (self.can_delete(view, &file), host) {
                    (Err(why), _) => self.say(why),
                    (Ok(()), Some(host)) => {
                        let reply = host.send("file.delete", json!({ "path": file }));
                        self.deleting.push(Deleting { file, reply, done: None });
                    }
                    (Ok(()), None) => {}
                }
            }
            panels::Asked::Run { function } => {
                if self.can_run(view, Some(&function)).is_ok() {
                    self.panel_asked(panels::Asked::Show { function: function.clone(), preview: false }, host, view, outward);
                }
                // It says why, when it cannot.
                self.run(CommandRef::with_params(keys::RUN, json!({ "function": function })), host, view, outward);
            }
        }
    }

    /// `Move to ▸` of a line of `Project`, the field of its `New library…`, or its dialog.
    fn ask_move_to(&mut self, asked: moving::Move, host: Option<&dyn Host>, view: &Published) {
        let in_field = self.new_function.waits_for(&asked);
        // The file is named: the dialog adds some that the user did not choose.
        let locked = |file: &String| self.diagram_locked(view, file, false).map(|why| says!("{file}: {why}", file, why));
        let why = match (host, asked.files.iter().find_map(locked)) {
            (None, _) => says!("open a project first"),
            (_, Some(why)) => why,
            (Some(host), None) => {
                self.moving.send(host, asked);
                return;
            }
        };
        if in_field {
            self.new_function.refused(why);
        } else {
            self.say(why);
        }
    }

    /// Ends the runs of Ctrl and the arrows of every canvas: the moves they ask for.
    fn end_runs(&mut self, host: &dyn Host, view: &Published) {
        let ended: Vec<(String, Intent)> =
            self.drawn.iter_mut().filter_map(|(function, drawn)| Some((function.clone(), drawn.canvas.end_run()?))).collect();
        for (function, intent) in ended {
            match intent {
                Intent::Move { nodes, by } => self.ask_move(host, view, &function, &nodes, by),
                Intent::MoveTerminal { terminal, y } => {
                    if self.refuse_move(view, &function) {
                        continue;
                    }
                    self.send_edit(host, view, &function, "terminal.move", json!({ "terminal": terminal, "y": y }));
                }
                _ => {}
            }
        }
    }

    /// Refuses a move asked for on the canvas of `function` when no gesture edits its diagram: what moved goes back now, as
    /// when the session refuses the move, and the window says why. Whether it is refused.
    fn refuse_move(&mut self, view: &Published, function: &str) -> bool {
        let Some(why) = self.read_only(view, function) else { return false };
        if let Some(drawn) = self.drawn.get_mut(function) {
            drawn.canvas.cancel_move();
        }
        self.say(why);
        true
    }

    /// `node.move` for a drag or a run of keys on the canvas of `function`; with the setting "fix every node at the first
    /// move", in one batch with a `node.place` of every other free node where it is (notation 2.4; decision of the owner,
    /// 2026-11-17).
    fn ask_move(&mut self, host: &dyn Host, view: &Published, function: &str, nodes: &[String], by: (i64, i64)) {
        if self.refuse_move(view, function) {
            return;
        }
        let Some(file) = file_of(view, function) else { return };
        let moving = json!({ "file": file, "nodes": nodes, "by": [by.0, by.1] });
        self.send_fixing(host, view, function, &file, "node.move", moving, en!("Move nodes"));
    }

    /// Nodes dropped over another frame (notation 2.4): `node.reframe`, with the setting "fix every node at the first
    /// move" as for `node.move`.
    fn ask_reframe(&mut self, host: &dyn Host, view: &Published, function: &str, params: Value) {
        let Some(file) = file_of(view, function) else { return };
        if let Some(why) = self.diagram_locked(view, &file, true) {
            self.say(why);
            return;
        }
        let mut params = params;
        if let Some(object) = params.as_object_mut() {
            object.insert("file".to_owned(), json!(file));
        }
        self.send_fixing(host, view, function, &file, "node.reframe", params, en!("Move nodes into another frame"));
    }

    /// A move `id` of nodes on the canvas of `function`; with the setting "fix every node at the first move", in one batch
    /// after a `node.place` of every other free node where it is.
    #[allow(clippy::too_many_arguments)]
    fn send_fixing(&mut self, host: &dyn Host, view: &Published, function: &str, file: &str, id: &str, moving: Value, label: &str) {
        let drawing = view.window_of(function).and_then(|window| window.drawing.clone());
        let fixing: Vec<Value> = match (&drawing, self.settings.fix_every_node) {
            (Some(drawing), true) => {
                let places = inspect::places_of_free(drawing, file, |placed| !placed.name.is_empty());
                places.into_iter().map(|place| json!({ "id": "node.place", "params": place })).collect()
            }
            _ => Vec::new(),
        };
        // A batch holds at most 1,000 commands (commands.md 6.7): past that, the move alone.
        let reply = if fixing.is_empty() || fixing.len() >= 1_000 {
            host.send(id, moving)
        } else {
            let mut commands = fixing;
            commands.push(json!({ "id": id, "params": moving }));
            host.send("commands.batch", json!({ "commands": commands, "label": label }))
        };
        self.edits.push((function.to_owned(), reply, None));
    }

    /// Runs the command `id`, without parameters, at the next frame, as a key, a menu or the palette runs it: for an app
    /// that drives the window itself (the smoke test of the web page, scenario 8 of M1).
    pub fn ask(&mut self, id: &str) {
        self.asked.push(CommandRef::new(id));
    }

    /// Asks for a move as the canvas of `function` would: for an app that drives the canvas itself (the scripted drag of
    /// `LABCRAFT_FRAMES`, scenario 6 of M1).
    pub fn ask_canvas_move(&mut self, host: &dyn Host, function: &str, nodes: &[String], by: (i64, i64)) {
        let view = host.snapshot().view;
        self.ask_move(host, &view, function, nodes, by);
    }

    /// Shows the function or the type of `file`, from the root of the project, its folders joined by `/`, in a tab that
    /// stays, as a double click does (`labcraft FILE`, cli.md 8): its window, when it has one of its own. A file that is
    /// no function and no type of the project is said.
    pub fn show_file(&mut self, host: &dyn Host, file: &str) {
        let view = host.snapshot().view;
        if let Some(tab) = self.tab_asked(file, &view) {
            self.panel_asked(panels::Asked::show(&tab, false), Some(host), &view, &mut Vec::new());
        }
    }

    /// As [`Ide::show_file`], for the file that a project opens on: the user was nowhere before it, so that it is no jump (ide.md 3).
    pub fn open_on(&mut self, host: &dyn Host, file: &str) {
        let view = host.snapshot().view;
        let Some(tab) = self.tab_asked(file, &view) else { return };
        if view.is_tab_detached(&tab) {
            // Its window may come with the project, at the first frame: asked for, it takes the keyboard there.
            self.opening.asked(tab.clone(), true);
            self.show_window_of(tab, false, &view);
        } else {
            self.panel_asked(panels::Asked::Front(tab), Some(host), &view, &mut Vec::new());
        }
    }

    /// The tab of `file`, or it is said that the project has none.
    fn tab_asked(&mut self, file: &str, view: &Published) -> Option<Opened> {
        match function_of_file(file) {
            Some(function) if view.functions.iter().any(|listed| listed.function == function) => Some(Opened::Function(function)),
            _ if view.types.iter().any(|listed| listed.file == file) => Some(Opened::Type(file.to_owned())),
            _ if view.library_of(file).is_some() => Some(Opened::Library(file.to_owned())),
            // The root of a project has no page (spec 4.2): it is open, which is what `labcraft FILE` asks.
            _ if file == labcraft_engine::walk::MANIFEST => None,
            _ => {
                self.say(says!("`{file}` is no function, no type and no library of the project", file));
                None
            }
        }
    }

    /// Opens quick insertion on the canvas of `function` (notation 2.6); the canvas that has the keyboard gets it back
    /// when the list closes.
    fn open_quick(&mut self, view: &Published, function: &str, quick: labcraft_editor::Quick) {
        let Some(file) = file_of(view, function) else { return };
        let canvas = self.canvas_focus.as_ref().filter(|(focused, _)| focused == function).map(|(_, id)| *id);
        self.quick = Some(insert::QuickList::new(function.to_owned(), file, quick, canvas));
    }

    /// Takes a structure of `kind` as the tool of the canvas of `function` (notation 2.7), from a tile of `Palette`.
    fn take_structure(&mut self, view: &Published, function: Option<&str>, kind: labcraft_diagram::StructureKind) {
        let shows = |function: &&str| {
            let tab = tab_of(view, function);
            tab.view == ViewKind::Diagram || tab.split == Some(ViewKind::Diagram)
        };
        let Some(function) = function.filter(shows) else {
            self.say(says!("{kind}: show the diagram of a function to draw it there", kind = kind.keyword()));
            return;
        };
        if let Some(why) = self.read_only(view, function) {
            self.say(why);
            return;
        }
        if let Some(drawn) = self.drawn.get_mut(function) {
            let new = labcraft_editor::NewStructure::of_a_hole(kind, &drawn.canvas.names_taken());
            drawn.canvas.draw_structure(new, None);
        }
    }

    /// Why no gesture edits the diagram of `function` (ide.md 3), if none does.
    fn read_only(&self, view: &Published, function: &str) -> Option<Said> {
        if let Some(why) = of_a_library(view, function) {
            return Some(Said::kept_english(why));
        }
        self.diagram_locked(view, &file_of(view, function)?, true)
    }

    /// The commands that write the arms that come with a wire of the value `from` on the input `to` of `function`, when it
    /// is the first one of a `match` (notation 2.7): none for any other input, such as a `yield`, which `arm` names, nor for
    /// a type whose only arm is `other`. `picked`: the node inserted with that wire, whose names they leave.
    fn first_arms(
        &self,
        function: &str,
        file: &str,
        (to, arm): (&str, Option<&str>),
        from: Option<&labcraft_editor::insertion::Wanted>,
        picked: Option<&insert::Picked>,
    ) -> Vec<Value> {
        let Some(canvas) = self.drawn.get(function).map(|drawn| &drawn.canvas) else { return Vec::new() };
        let (None, Some(structure), Some(from)) = (arm, canvas.first_wire_of(to), from) else { return Vec::new() };
        let shown = canvas.names_taken();
        let taken = match picked {
            Some(picked) => insert::names_with(picked, shown),
            None => shown,
        };
        let library = structures::library_in(&self.callables.catalog, file);
        let arms = structures::arms(from, &self.callables.seen_from(Some(file)), &library, &taken);
        structures::write_arms(file, &structure, &arms)
    }

    /// The value that a command names `from` on the canvas of `function`, with its type.
    fn value_named(&self, function: &str, from: &str) -> Option<labcraft_editor::insertion::Wanted> {
        self.drawn.get(function)?.canvas.value_named(from)
    }

    /// "Surround with ▸" a structure of `kind` the nodes selected on the canvas of `function` (notation 2.6): at once for
    /// a `loop`, after the list of values for the others.
    /// `nodes`: those of the context menu; none, the selection.
    fn surround(&mut self, host: &dyn Host, view: &Published, function: &str, kind: &'static str, nodes: Option<Vec<String>>) {
        let Some(file) = file_of(view, function) else { return };
        let Some(window) = view.window_of(function) else { return };
        let shown = canvas_shown(window, &self.settings);
        let selection = match nodes {
            Some(nodes) => Selection { nodes, ..Selection::default() },
            None => shown.selection.clone(),
        };
        if selection.nodes.is_empty() {
            self.say(says!("Surround with: select the nodes to put in the structure"));
            return;
        }
        let around = values::Around::Nodes(selection.nodes.clone());
        if kind == "loop" {
            let reply = host.send("structure.surround", values::command(&file, kind, &around, None));
            self.edits.push((function.to_owned(), reply, None));
            return;
        }
        let Some(drawn) = self.drawn.get(function) else { return };
        let seen = drawn.canvas.values_seen(&selection);
        let screen = drawn.canvas.selection_screen(&selection).unwrap_or_default();
        let canvas = self.canvas_focus.as_ref().filter(|(focused, _)| focused == function).map(|(_, id)| *id);
        // An `events` asks for the source of its first arm, over the sources that the frame offers (0.7.0).
        let sources = (kind == "events").then(|| drawn.canvas.sources_offered(&seen));
        self.values = Some(values::ValueList::new(function.to_owned(), file, kind, around, screen, seen, canvas).with_sources(sources));
    }

    /// Opens the list of types for the type arguments of a call of `function` (notation 2.6): "Type…" of its block, or the
    /// type of a `queue.new` or a `notifier.new` inserted; at `at`, else where the pointer is.
    fn open_call_types(&mut self, view: &Published, function: &str, purpose: types::Purpose, at: Option<egui::Pos2>) {
        if let Some(file) = file_of(view, function) {
            self.open_type_list(function, file, purpose, at);
        }
    }

    /// [`Ide::open_call_types`] on the file of `function`.
    fn open_type_list(&mut self, function: &str, file: String, purpose: types::Purpose, at: Option<egui::Pos2>) {
        if !matches!(purpose, types::Purpose::Insert { .. }) && self.waits_for_type() {
            return;
        }
        let project = self.project_types(&file);
        let at = at.or(self.pointer).or_else(|| self.canvas_rect.map(|rect| rect.center())).unwrap_or_default();
        self.types = Some(types::TypeList::new(function.to_owned(), file, String::new(), purpose, project, at));
    }

    /// "Make a function…" (notation 2.6): the field of the name of the new function on the nodes selected on the canvas of
    /// `function`, `new_function` proposed, numbered when a file of its folder has it (N-14). `nodes`: those of the
    /// context menu; none, the selection.
    fn extract(&mut self, view: &Published, function: &str, nodes: Option<Vec<String>>) {
        let Some(file) = file_of(view, function) else { return };
        if let Some(why) = self.diagram_locked(view, &file, true) {
            self.say(why);
            return;
        }
        let Some(window) = view.window_of(function) else { return };
        let nodes = nodes.unwrap_or_else(|| canvas_shown(window, &self.settings).selection.nodes.clone());
        if nodes.is_empty() {
            self.say(says!("Make a function: select the nodes to move into it"));
            return;
        }
        let folder = file.rsplit_once('/').map(|(folder, _)| folder);
        let taken: std::collections::BTreeSet<String> = view
            .functions
            .iter()
            .filter_map(|listed| {
                let (other, stem) = match listed.file.rsplit_once('/') {
                    Some((other, name)) => (Some(other), name),
                    None => (None, listed.file.as_str()),
                };
                (other == folder).then(|| stem.trim_end_matches(".lcf").to_owned())
            })
            .collect();
        let proposed = labcraft_editor::fresh("new_function", &taken);
        let opened = self.drawn.get_mut(function).is_some_and(|drawn| drawn.canvas.edit_extract(nodes, proposed));
        if !opened {
            self.say(says!("Make a function: the nodes selected are not drawn, or a field waits for its answer"));
        }
    }

    /// The canvas of `shown` at `zoom` (1 for 100 %), around the centre of its view (notation 7, #476).
    fn zoom_shown(&mut self, shown: Option<&str>, zoom: f32) {
        if let Some(drawn) = shown.and_then(|function| self.drawn.get_mut(function)) {
            drawn.canvas.zoom_to(zoom);
        }
    }

    /// Why the window does not edit the function of `file` now, if it does not: its text does not parse, and nothing of
    /// the window edits it (commands.md 9.1); or, for a command on what the canvas shows (`on_drawing`: the selection, the
    /// function shown, the inspector), it no longer draws, and the drawing kept is not the file (ide.md 3).
    fn diagram_locked(&self, view: &Published, file: &str, on_drawing: bool) -> Option<Said> {
        if self.texts.get(file).is_some_and(text::Editing::locks_diagram) {
            return Some(text_locked());
        }
        let kept = on_drawing
            && view
                .functions
                .iter()
                .filter(|listed| listed.file == file)
                .any(|listed| view.window_of(&listed.function).is_some_and(|window| window.kept));
        kept.then(|| says!("This function does not draw now: its drawing is not the file, see {problems}", problems = says!("Problems")))
    }

    /// An editing command on the file of `function`, one step: `params` with its `file`.
    fn send_edit(&mut self, host: &dyn Host, view: &Published, function: &str, id: &str, mut params: Value) {
        let Some(file) = file_of(view, function) else { return };
        if let Some(why) = self.diagram_locked(view, &file, true) {
            self.say(why);
            return;
        }
        if let Some(object) = params.as_object_mut() {
            object.insert("file".to_owned(), json!(file));
        }
        let reply = host.send(id, params);
        self.edits.push((function.to_owned(), reply, None));
    }

    /// A command on the block of a function called, whose file is `file`, from the diagram of `function`, its caller. The
    /// reason of a refusal names the file, since the diagram shown is not the one locked.
    fn send_block(&mut self, host: &dyn Host, view: &Published, function: &str, file: &str, id: &str, params: Value) {
        if let Some(why) = self.diagram_locked(view, file, false) {
            self.say(says!("{file}: {why}", file, why));
            return;
        }
        let reply = host.send(id, params);
        self.edits.push((function.to_owned(), reply, None));
    }

    /// The values of a variadic call or an array (notation 2.6), in one `commands.batch` labelled `label`, one step:
    /// `add` holes after the last value of `to` (`input.add_value`), then each of `remove` (`input.remove_value`).
    #[allow(clippy::too_many_arguments)]
    fn send_values(&mut self, host: &dyn Host, view: &Published, function: &str, to: &str, add: usize, remove: &[String], label: &str) {
        let Some(file) = file_of(view, function) else { return };
        if let Some(why) = self.diagram_locked(view, &file, true) {
            self.say(why);
            return;
        }
        let mut commands = Vec::new();
        if add > 0 {
            commands.push(json!({ "id": "input.add_value", "params": { "file": file, "to": to, "count": add } }));
        }
        commands.extend(remove.iter().map(|value| json!({ "id": "input.remove_value", "params": { "file": file, "to": value } })));
        let reply = host.send("commands.batch", json!({ "commands": commands, "label": label }));
        self.edits.push((function.to_owned(), reply, None));
    }

    /// "Add clause…" of a `for` (notation 2.6): the list of the values that its frame sees, as surrounding with a `for`
    /// lists them, where the `for` is.
    fn add_clause(&mut self, view: &Published, function: &str, structure: String) {
        let Some(file) = file_of(view, function) else { return };
        let Some(drawn) = self.drawn.get(function).filter(|_| view.window_of(function).is_some()) else { return };
        let selection = Selection { nodes: vec![structure.clone()], ..Selection::default() };
        let seen = drawn.canvas.values_seen(&selection);
        let screen = drawn.canvas.selection_screen(&selection).unwrap_or_default();
        let canvas = self.canvas_focus.as_ref().filter(|(focused, _)| focused == function).map(|(_, id)| *id);
        let around = values::Around::Clause { structure };
        self.values = Some(values::ValueList::new(function.to_owned(), file, "for", around, screen, seen, canvas));
    }

    /// The field of the name of a new alias and the list of its type go together: the list closed with no type, or another in its
    /// place, takes the field with it, and another field takes the list.
    fn pair_alias(&mut self) {
        let listed = self.types.as_ref().is_some_and(|list| *list.purpose() == types::Purpose::Define);
        match (self.new_function.picks(), listed) {
            (true, false) if self.creating.is_none() => {
                self.new_function.close();
                // A `Save` that waited for the alias has nothing to say of it.
                self.drop_save();
            }
            (false, true) => self.types = None,
            _ => {}
        }
    }

    /// The list of types open, and the command of the type chosen (notation 2.4).
    fn show_types(&mut self, ctx: &egui::Context, host: &dyn Host, view: &Published) {
        self.pair_alias();
        let Some(mut list) = self.types.take() else { return };
        let closed = list.show(ctx);
        // A panel edits the file, even while the drawing is kept (ide.md 3, #611), and takes the keyboard back; so does the type of an input.
        let of_element = list.of_element.is_some();
        let on_drawing = !of_element && !list.sets_an_input();
        if let Some(panel) = list.of_element.as_ref().and_then(|of| of.panel).filter(|_| !matches!(closed, types::Closed::Open)) {
            ctx.memory_mut(|memory| memory.request_focus(panel));
        }
        match closed {
            types::Closed::Open => self.types = Some(list),
            types::Closed::Cancelled => self.untyped = None,
            types::Closed::Refused(why) => self.say(why),
            // By its file, not `read_only`: the list can be of a `.lct` or of a new type, which has no function.
            types::Closed::Typed(_) | types::Closed::Picked(..) if let Some(why) = self.diagram_locked(view, &list.file, on_drawing) => {
                self.untyped = None;
                self.say(why);
            }
            // The insertion that waited for its type, with it or without one (notation 2.6).
            types::Closed::Typed(chosen) => {
                if let Some(untyped) = self.untyped.take() {
                    let (function, call) = (untyped.function.clone(), untyped.call.clone());
                    let (id, params) = untyped.typed(&chosen);
                    let reply = host.send(&id, params);
                    self.edits.push((function, reply, Some(Then::Remember(call))));
                }
            }
            types::Closed::Picked(id, params) => {
                let made = params.get("type").and_then(Value::as_str).filter(|_| of_element).and_then(|ty| list.said_made(ty));
                let reply = host.send(id, params).asked_in(self.messages.here.clone());
                let function = list.function.clone();
                if let Some(said) = made {
                    self.panel_edits.push((function, reply, PanelAsked::Said(said)));
                // The type of a new alias: its answer goes to the field of its name, which waits for it.
                } else if id == "type.create" {
                    self.creating = Some(reply);
                } else if view.functions.iter().any(|listed| listed.function == function) {
                    self.edits.push((function, reply, None));
                } else {
                    self.pending.push((id.to_owned(), reply));
                }
            }
        }
        self.pair_alias();
    }

    /// The types of the project and of its libraries that `file` can name, each as `file` writes it (spec 4, "Scope"), as the
    /// list of types offers them after those of the language: `Mode` in its own library, `visa.Session` in any other.
    fn project_types(&self, file: &str) -> Vec<String> {
        let library = structures::library_in(&self.callables.catalog, file);
        let replaced = |name: &str| !name.is_empty() && self.callables.list.iter().any(|other| !other.shipped() && other.library == name);
        let written = |callable: &panels::Callable| {
            if callable.library == library { labcraft_editor::own_name(&callable.name).to_owned() } else { panels::call_of(callable) }
        };
        self.callables
            .list
            .iter()
            // Nothing can use the root: its types are for its own files.
            // A folder of the project with the name of a shipped library replaces it (cli.md 3).
            .filter(|callable| {
                callable.kind == "type"
                    && callable.seen_from(Some(file))
                    && (library.is_empty() || !callable.library.is_empty())
                    && !(callable.shipped() && replaced(&callable.library))
            })
            .map(written)
            .collect()
    }

    /// Whether a `queue.new` or a `notifier.new` inserted still waits for its type (notation 2.6): no other list of types
    /// opens over it, which would lose it, and the status bar says why.
    fn waits_for_type(&mut self) -> bool {
        let Some(call) = self.untyped.as_ref().map(|untyped| untyped.call.clone()) else { return false };
        self.say(says!("Choose the type of {call} first, or Escape to add it without one", call));
        true
    }

    /// Shows `Project` with the field of the name of what it `makes`, at the root.
    fn open_new(&mut self, makes: panels::Makes) {
        self.new_function.open("", makes);
        self.show_view(&Pane::Project);
    }

    /// Opens the list of types for the definition of the new type of `path`, where the pointer is: an alias of the one
    /// chosen.
    fn open_definitions(&mut self, path: &str) {
        if self.waits_for_type() {
            self.new_function.refused(says!("a node waits for its type first"));
            return;
        }
        let project = self.project_types(path);
        let at = self.pointer.or_else(|| self.canvas_rect.map(|rect| rect.center())).unwrap_or_default();
        self.types = Some(types::TypeList::new(String::new(), path.to_owned(), String::new(), types::Purpose::Define, project, at));
    }

    /// Opens the list of types for `terminal` of the function of `file`, where the pointer is.
    fn open_types(&mut self, view: &Published, file: &str, terminal: &str, purpose: types::Purpose) {
        if self.waits_for_type() {
            return;
        }
        let Some(function) = view.functions.iter().find(|listed| listed.file == file).map(|listed| listed.function.clone()) else { return };
        let project = self.project_types(file);
        let at = self.pointer.or_else(|| self.canvas_rect.map(|rect| rect.center())).unwrap_or_default();
        // The type of an element parameter stays that of an element (spec 10.1, #525).
        let element = purpose == types::Purpose::Set && inspect::own_slot(&self.callables, file, terminal).and_then(inspect::element_type).is_some();
        // The default of a new input gives the type the list opens on, and a text its quotes (notation 2.6, #827).
        let mut purpose = purpose;
        let mut offered = None;
        if let types::Purpose::Add { default: Some(default) } = &mut purpose {
            let (read, its_type) = types::read_default(default, &self.callables.catalog, &structures::library_in(&self.callables.catalog, file));
            (*default, offered) = (read, its_type);
        }
        let mut list = types::TypeList::new(function, file.to_owned(), terminal.to_owned(), purpose, project, at);
        list.element = element;
        list.offered = offered;
        self.types = Some(list);
    }

    /// A list over the canvas of `function` is closed: the keyboard goes back to `canvas`, which had it when the list opened, or
    /// to the canvas of a field in place that closed under the list.
    fn list_closed(&mut self, ctx: &egui::Context, function: &str, canvas: Option<egui::Id>) {
        if let Some(canvas) = canvas {
            ctx.memory_mut(|memory| memory.request_focus(canvas));
        }
        if let Some(drawn) = self.drawn.get_mut(function) {
            drawn.canvas.list_closed();
        }
    }

    /// The list of the values of a constant, while it is open (notation 2.7): a value picked is written as its field would
    /// write it, one step.
    fn show_picks(&mut self, ctx: &egui::Context, host: &dyn Host, view: &Published) {
        let Some(mut list) = self.picks.take() else { return };
        match list.show(ctx) {
            picks::Picked::Open => {
                self.picks = Some(list);
                return;
            }
            picks::Picked::Cancelled => {}
            picks::Picked::Value(_) if let Some(why) = self.read_only(view, &list.function) => self.say(why),
            picks::Picked::Value(value) => {
                let (id, params) = field_command(&list.file, list.kind.clone(), &value, self.settings.accept_mismatch);
                let reply = host.send(id, params);
                self.edits.push((list.function.clone(), reply, None));
            }
        }
        self.list_closed(ctx, &list.function, list.canvas);
    }

    /// The list of values, while it is open: Enter makes the structure, one step (notation 2.6).
    fn show_values(&mut self, ctx: &egui::Context, host: &dyn Host, view: &Published) {
        let Some(mut list) = self.values.take() else { return };
        match list.show(ctx) {
            values::Chosen::Open => {
                self.values = Some(list);
                return;
            }
            values::Chosen::Cancelled => {}
            values::Chosen::Value(value) => {
                let params = values::command(&list.file, list.kind, &list.around, Some(&value));
                self.send_edit(host, view, &list.function, values::command_id(&list.around), params);
            }
        }
        self.list_closed(ctx, &list.function, list.canvas);
    }

    /// The list of the arms of an `events`, while it is open (notation 2.7): a choice is `structure.add_arm`, one step; "Type
    /// it…" opens the field of notation 2.6, which takes the keyboard.
    fn show_arms(&mut self, ctx: &egui::Context, host: &dyn Host, view: &Published) {
        let Some(mut list) = self.arms.take() else { return };
        match list.show(ctx, self.theme()) {
            arms::Closed::Open => {
                self.arms = Some(list);
                return;
            }
            arms::Closed::Cancelled => {}
            arms::Closed::Picked(arm) => {
                self.send_edit(host, view, &list.function, "structure.add_arm", json!({ "structure": list.structure, "patterns": arm }));
                // The new arm, last of the `events`, is the one shown (decision of the owner, 2026-12-17): the session
                // takes the two commands in order.
                let drawing = self.drawn.get(&list.function).and_then(|drawn| drawn.canvas.drawing());
                if let Some(node) = drawing.and_then(|drawing| drawing.placed.iter().find(|node| node.name == list.structure)) {
                    let state = json!({ "arms": { node.key.clone(): node.holds.len() } });
                    self.asked.push(CommandRef::with_params("view.set_state", json!({ "function": list.function, "state": state })));
                }
            }
            arms::Closed::Typed(text) => {
                if self.drawn.get_mut(&list.function).is_some_and(|drawn| drawn.canvas.type_arm(&list.structure, &text)) {
                    return;
                }
            }
        }
        self.list_closed(ctx, &list.function, list.canvas);
    }

    /// The list of the fields of a struct, while it is open (notation 2.7, "A field of a struct"): the field chosen is wired
    /// from its path, one `wire.connect`, one step.
    fn show_fields(&mut self, ctx: &egui::Context, host: &dyn Host, view: &Published) {
        let Some(mut list) = self.fields.take() else { return };
        match list.show(ctx) {
            field_list::Closed::Open => {
                self.fields = Some(list);
                return;
            }
            field_list::Closed::Cancelled => {}
            field_list::Closed::Picked(path) => {
                let wire = labcraft_editor::paths::with_field(list.wire.clone(), &path);
                self.send_wire(host, view, &list.function, wire);
            }
        }
        self.list_closed(ctx, &list.function, list.canvas);
    }

    /// A wire dropped, or wired with Enter (notation 2.6): one step of undo; a branch with its junction, in one step too
    /// (notation 2.4). Anything but an [`Intent::Wire`] sends nothing.
    fn send_wire(&mut self, host: &dyn Host, view: &Published, function: &str, wire: Intent) {
        let Intent::Wire { from, to, arm, replace, accept_mismatch, routes, branch, through, open } = wire else { return };
        let Some(file) = file_of(view, function) else { return };
        if let Some(why) = self.diagram_locked(view, &file, true) {
            self.say(why);
            return;
        }
        let mut params = json!({ "file": file, "from": from, "to": to, "replace": replace, "accept_mismatch": accept_mismatch });
        // Out of loops: how each takes the value out (notation 2.6).
        if let (false, Some(object)) = (through.is_empty(), params.as_object_mut()) {
            object.insert("through".to_owned(), json!(through));
        }
        // The first wire of a `match` brings its arms (notation 2.7); the array of a `collect` has none.
        let value = self.value_named(function, &from).filter(|_| !through.contains(&"collect"));
        let arms = self.first_arms(function, &file, (&to, arm.as_deref()), value.as_ref(), None);
        let params = insert::with_arm(params, arm.as_deref());
        let label = if branch { en!("Branch wire") } else { en!("Connect wire") };
        let mut after: Vec<Value> =
            routes.into_iter().map(|(wire, via)| json!({ "id": "wire.route", "params": { "file": file, "wire": wire, "via": via } })).collect();
        after.extend(arms);
        // An open wire taken up and wired: `wire.disconnect` of `value -> ?` first, one step (commands.md 9.11).
        let reply = if after.is_empty() && open.is_none() {
            host.send("wire.connect", params)
        } else {
            let mut commands: Vec<Value> = open.iter().map(|open| insert::remove_open(&file, open)).collect();
            commands.push(json!({ "id": "wire.connect", "params": params }));
            commands.extend(after);
            host.send("commands.batch", json!({ "commands": commands, "label": label }))
        };
        self.edits.push((function.to_owned(), reply, None));
    }

    /// The list of quick insertion, while it is open: a choice is one step, the node and its wire (notation 2.6).
    fn show_quick(&mut self, ctx: &egui::Context, host: &dyn Host, view: &Published) {
        let Some(mut list) = self.quick.take() else { return };
        let catalog = self.callables.seen_from(Some(&list.file));
        let theme = self.theme();
        let (callables, file) = (&mut self.callables, list.file.clone());
        let mut block =
            |ui: &egui::Ui, entry: &labcraft_editor::insertion::Entry, area: egui::Rect| callables.paint_small(ui, entry, area, &file, theme);
        let closed = list.show(ctx, insert::Shows { catalog: &catalog, recent: &self.prefs.recent, theme, block: &mut block });
        // Into a wire where it was right-clicked: its middle there, now that its size is known (notation 2.6).
        if let insert::Closed::Picked(insert::Picked::Entry(entry)) = &closed
            && let labcraft_editor::Source::Wire { middle: Some(middle), .. } = &list.quick.source
        {
            list.quick.at = Some(labcraft_editor::centred(*middle, self.callables.size_of(entry)));
        }
        match closed {
            insert::Closed::Open => {
                self.quick = Some(list);
                return;
            }
            insert::Closed::Cancelled => {}
            // A paste is refused where it is written; every other choice, here.
            insert::Closed::Leave | insert::Closed::Picked(_) if let Some(why) = self.read_only(view, &list.function) => self.say(why),
            // A structure is drawn by its two corners, on the wire it was chosen from, or on a hole (notation 2.7).
            insert::Closed::Picked(insert::Picked::Structure(kind)) => {
                let library = structures::library_in(&self.callables.catalog, &list.file);
                if let Some(drawn) = self.drawn.get_mut(&list.function) {
                    let taken = drawn.canvas.names_taken();
                    let new = match &list.quick.source {
                        labcraft_editor::Source::Terminal { name, wanted, .. } | labcraft_editor::Source::Node { name, wanted } => {
                            let (named, call) = (drawn.canvas.name_of_value(name), drawn.canvas.title_of_value(name).unwrap_or_default());
                            structures::on_a_wire(kind, name, named.as_deref(), &call, wanted, &catalog, &library, &taken)
                        }
                        _ => labcraft_editor::NewStructure::of_a_hole(kind, &taken),
                    };
                    drawn.canvas.draw_structure(new, Some(list.quick.screen));
                }
            }
            insert::Closed::Paste => self.ask_paste(list.function.clone(), Some(list.quick.screen)),
            // The wire left open where the list opened (notation 2.7).
            insert::Closed::Leave => {
                if let Some(leave) = &list.quick.leave {
                    let (id, params) = insert::leave(&list.file, leave);
                    let reply = host.send(&id, params);
                    self.edits.push((list.function.clone(), reply, None));
                }
            }
            // A queue or a notifier asks next for its type (notation 2.6): the command waits for it.
            insert::Closed::Picked(insert::Picked::Entry(entry)) if insert::TYPED_AT_DROP.contains(&entry.call.as_str()) => {
                if self.waits_for_type() {
                    return;
                }
                let picked = insert::Picked::Entry(entry.clone());
                let Some((id, params)) = insert::command(&list.file, &list.quick, &picked, &catalog, Vec::new()) else { return };
                self.untyped = Some(insert::Untyped { function: list.function.clone(), id, params, call: entry.call.clone() });
                self.say_left_out(&list.quick);
                self.open_type_list(&list.function, list.file.clone(), types::Purpose::Insert { call: entry.call.clone() }, Some(list.quick.screen));
            }
            insert::Closed::Picked(picked) => {
                let arms = match &list.quick.source {
                    labcraft_editor::Source::Terminal { name, arm, .. } => {
                        let given = insert::gives(&list.quick, &picked, &catalog);
                        self.first_arms(&list.function, &list.file, (name, arm.as_deref()), given.as_ref(), Some(&picked))
                    }
                    _ => Vec::new(),
                };
                let Some((id, params)) = insert::command(&list.file, &list.quick, &picked, &catalog, arms) else { return };
                let reply = host.send(&id, params);
                let then = match &picked {
                    insert::Picked::Entry(entry) => Some(Then::Remember(entry.call.clone())),
                    insert::Picked::Structure(_) => Some(Then::AddStructure),
                    insert::Picked::Constant(_) => None,
                };
                self.edits.push((list.function.clone(), reply, then));
                self.say_left_out(&list.quick);
            }
        }
        self.list_closed(ctx, &list.function, list.canvas);
    }

    /// The bends of the wire that an insertion cannot keep, once it is chosen.
    fn say_left_out(&mut self, quick: &labcraft_editor::Quick) {
        if let Some(left_out) = quick.bends.as_ref().map(|bends| bends.left_out).filter(|left_out| *left_out > 0) {
            self.messages.say(Kind::Tip, labcraft_editor::bends_left_out(left_out));
        }
    }

    /// Whether an edit of `function`, or the selection asked for after one, has no answer yet, or one that `view` can be older than.
    fn edit_waits(&self, view: &Published, function: &str) -> bool {
        self.edits.iter().any(|(of, ..)| of == function)
            || self.field_edits.iter().any(|(of, ..)| of == function)
            || self.inspector_renames.iter().any(|(of, ..)| of == function)
            || self.reselect_renamed.iter().any(|pending| pending.function == function)
            || self.selecting.iter().any(|(_, of, _)| of == function)
            || self.selected_in == Some(view.generation)
    }

    /// What the session holds selected on the canvas of `function`, none when no window shows it.
    fn selection_of(&self, view: &Published, function: &str) -> Option<Selection> {
        Some(canvas_shown(view.window_of(function)?, &self.settings).selection)
    }

    /// "Arrange" (notation 2.4): `layout.arrange` on `selection`, or on the whole function when nothing is selected.
    fn arrange(&mut self, host: &dyn Host, view: &Published, function: &str, selection: &Selection) {
        let Some(file) = file_of(view, function) else { return };
        let mut params = Map::new();
        params.insert("file".to_owned(), json!(file));
        let lists = [
            ("nodes", selection.nodes.is_empty(), json!(selection.nodes)),
            ("wires", selection.wires.is_empty(), json!(selection.wires)),
            ("terminals", selection.terminals.is_empty(), json!(selection.terminals)),
        ];
        for (name, empty, list) in lists {
            if !empty {
                params.insert(name.to_owned(), list);
            }
        }
        let reply = host.send("layout.arrange", Value::Object(params));
        self.edits.push((function.to_owned(), reply, None));
    }

    /// What shows the function that a call calls, in a tab, not in preview (ide.md 3), or in its window (ide.md 9): one of
    /// the project, or of a library read only. Else why none does.
    fn opening(&self, view: &Published, function: String) -> Result<panels::Asked, Said> {
        // The list names a function by its file: one whose file has another name (`LC2023`) has no tab. The session lists
        // those of a library read only once one is shown.
        let listed = view.functions.iter().any(|listed| listed.function == function);
        let of_the_project =
            || !function.contains('.') || self.callables.list.iter().any(|callable| callable.of_the_project() && callable.is_drawn_as(&function));
        if !listed && of_the_project() {
            return Err(says!("`{function}` has no tab: no file of the project is named after it", function = &function));
        }
        Ok(panels::Asked::Show { function, preview: false })
    }

    /// Shows a use of the list of `Search`: its function, in preview unless `keep`, what the drawing selects of it, in the middle of
    /// the canvas, and in a view `Text` shown its line. A tab that shows neither goes to the view that has it.
    fn show_use(&mut self, found: &search::Use, keep: bool, host: Option<&dyn Host>, view: &Published, outward: &mut Vec<Outward>) {
        if keep {
            self.keys_to = Some((found.tab.clone(), Some(Pane::Search)));
        }
        let shows = |kind: ViewKind| match &found.tab {
            Opened::Function(function) => {
                let tab = tab_of(view, function);
                tab.view == kind || tab.split == Some(kind)
            }
            tab => view_of_file(view, tab.name()) == kind,
        };
        let in_text = shows(ViewKind::Text);
        if in_text {
            self.texts.entry(found.file.clone()).or_insert_with(|| text::Editing::new(&found.file)).line_asked = Some(found.line);
        }
        self.panel_asked(panels::Asked::show(&found.tab, !keep && self.settings.preview_tabs), host, view, outward);
        let Some(function) = found.tab.function() else { return };
        let Some((part, name)) = &found.select else {
            if found.whole {
                self.run(CommandRef::with_params("view.select", json!({ "function": function })), host, view, outward);
            } else if !in_text {
                let (line, file) = (found.line, &found.file);
                self.tell(says!("Line {line} of {file} draws no node: the view {text} shows it", line, file, text = says!("Text")));
            }
            return;
        };
        // `@8` is the line 8 of what the search read: another node can be there now.
        if name.starts_with('@') && !self.search.is_of(view.checks) {
            self.tell(says!("{file} changed since this search: search again to find this node", file = &found.file));
            return;
        }
        let kind = if *part == search::Part::Element { ViewKind::Panel } else { ViewKind::Diagram };
        if !shows(kind) && (kind == ViewKind::Panel || !in_text) {
            self.run(CommandRef::with_params("view.set_view", json!({ "function": function, "view": kind.as_str() })), host, view, outward);
        }
        let mut params = Map::new();
        params.insert("function".to_owned(), json!(function));
        params.insert(part.selected().to_owned(), json!([name]));
        if let Some(host) = host {
            let reply = host.send("view.select", Value::Object(params));
            self.search_selecting.push((function.to_owned(), *part, reply));
        }
        if kind == ViewKind::Diagram {
            self.search.comes(function, ((*part, name.clone()), found.arm), true, self.now);
        }
    }

    /// The field of `Find…` over a canvas, once a frame, shown or not: its tab closed takes it away.
    fn follow_find(&mut self, host: &dyn Host, view: &Published, ctx: &egui::Context) {
        self.find.take_if(|find| !view.has_tab(&find.tab));
        let Some(find) = &mut self.find else { return };
        let (to, waits) = find.follow(host, view.checks, self.now);
        if waits {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
        if let Some(stop) = to {
            self.find_goes(stop);
        }
    }

    /// Selects a node or a terminal that `Find…` found, and shows it if it does not.
    fn find_goes(&mut self, stop: find::Stop) {
        let Some(function) = self.find.as_ref().and_then(|find| find.tab.function()).map(str::to_owned) else { return };
        let (part, name) = &stop.select;
        self.asked.push(CommandRef::with_params("view.select", json!({ "function": function, part.selected(): [name] })));
        self.search.comes(&function, (stop.select, stop.arm), false, self.now);
    }

    /// What is marked as found on the canvas of `function`: by the field of `Find…` over it, once it holds a text, else by the text of
    /// `Search`, while that view shows.
    fn marks_of(&self, view: &Published, function: &str, colour: egui::Color32) -> labcraft_editor::Marks {
        let mut marks = labcraft_editor::Marks { colour, ..Default::default() };
        let mut mark = |(part, name): &(search::Part, String)| match part {
            search::Part::Node => marks.nodes.push(name.clone()),
            search::Part::Terminal => marks.terminals.push(name.clone()),
            search::Part::Element => {}
        };
        match self.find.as_ref().filter(|find| find.is_over(function)) {
            Some(find) => find.stops().iter().for_each(|stop| mark(&stop.select)),
            None if self.view_shown(&Pane::Search) => self.search.marks(function, view.checks).for_each(mark),
            None => {}
        }
        marks
    }

    /// F8 and Shift+F8 (notation 2.6): the next problem of the function shown, or the one before it when `back`, whose function then takes
    /// the keyboard, on the node that it names.
    fn step_problem(&mut self, back: bool, host: Option<&dyn Host>, view: &Published, outward: &mut Vec<Outward>) {
        let shown = self.target(view);
        let Some(function) = shown.function.clone() else {
            self.say(says!("Open a function first"));
            return;
        };
        let file = file_of(view, &function).unwrap_or_default();
        let Some(asked) = self.problems.step(view, shown, &unparsed(&self.texts), &file, back) else {
            self.say(says!("`{problems}` lists no problem of `{function}`", problems = says!("Problems"), function = &function));
            return;
        };
        self.keys_to = Some((Opened::Function(function), self.keyboard.clone()));
        self.panel_asked(asked, host, view, outward);
    }

    /// What `Find every use` looks for with no name given, or why nothing: the element selected on the panel that has the keyboard;
    /// the call selected on the canvas, or the name at the cursor of the view `Text`, whichever had the keyboard last; else the
    /// function or the type of the tab.
    fn sought(&mut self, view: &Published) -> Result<search::Sought, Said> {
        if let Some((function, _)) = &self.panel_focus {
            match panel_selected(view, function) {
                [] => {}
                [element] => return Ok(search::Sought::Element { function: function.clone(), element: element.clone() }),
                _ => return Err(says!("Find every use: select one element of the panel, or none for the function shown")),
            }
        }
        let found = match self.last_view(view) {
            LastView::Text(file) => {
                let name = self.texts.get_mut(&file).and_then(text::Editing::name_at_cursor);
                let named = name.and_then(|name| search::named(&name, &file, view, &self.callables.list));
                named.or_else(|| view.tab_of_file(&file).as_ref().and_then(search::Sought::of_tab))
            }
            LastView::Canvas(Some(function)) => {
                let selection = self.selection_of(view, &function).unwrap_or_default();
                let called = self.drawn.get(&function).map_or(Ok(None), |drawn| drawn.canvas.called_by(&selection))?;
                Some(search::Sought::Function(called.unwrap_or(function)))
            }
            LastView::Canvas(None) => None,
        };
        found
            .or_else(|| self.target(view).tab().as_ref().and_then(search::Sought::of_tab))
            .ok_or_else(|| says!("Find every use: open a function or a type first, or right-click one in {project}", project = says!("Project")))
    }

    /// The view `Text` or the canvas that has the keyboard, or had it last.
    fn last_view(&self, view: &Published) -> LastView {
        let shown = self.target(view).function.clone();
        let drawn = |function: &String| {
            let tab = tab_of(view, function);
            tab.view == ViewKind::Diagram || tab.split == Some(ViewKind::Diagram)
        };
        let focused = self.canvas_focus.as_ref().map(|(function, _)| function.clone());
        let on_canvas = focused.is_some() || (!self.text_last && shown.as_ref().is_some_and(drawn));
        match self.text_file(view).filter(|_| !on_canvas) {
            Some(file) => LastView::Text(file),
            // Not a selection of a diagram that no view shows.
            None => LastView::Canvas(focused.or(shown.filter(drawn))),
        }
    }

    /// What `Go to definition` does now, or why nothing: the call selected on the canvas that has the keyboard, or had it last;
    /// else the name at the cursor of the view `Text`.
    fn definition(&self, view: &Published) -> Result<Definition, Said> {
        let function = match self.last_view(view) {
            LastView::Text(file) => return Ok(Definition::InText(file)),
            LastView::Canvas(function) => function,
        };
        let selection = function.as_deref().and_then(|function| self.selection_of(view, function)).unwrap_or_default();
        let canvas = function.and_then(|function| self.drawn.get(&function)).map(|drawn| &drawn.canvas);
        let called = canvas.map_or_else(|| Err(labcraft_editor::no_call()), |canvas| canvas.definition_of(&selection))?;
        self.opening(view, called).map(Definition::Opens)
    }

    /// Delete on the canvas of `function` (notation 2.6): `node.delete` for the nodes selected, `wire.disconnect` for the
    /// wires selected and for those of the terminals selected or in focus, one step. A wire of a node deleted goes with
    /// it, and is not named again. `given`: what a context menu acts on, in place of the selection that the session holds.
    fn delete(&mut self, host: &dyn Host, view: &Published, function: &str, given: Option<Selection>) {
        let Some(file) = file_of(view, function) else { return };
        let Some(selection) = given.or_else(|| self.selection_of(view, function)) else { return };
        let Some(drawn) = self.drawn.get(function) else { return };
        // The open wire selected goes (notation 2.7).
        if selection.is_empty()
            && let Some(open) = drawn.canvas.open_in_focus()
        {
            let reply = host.send("wire.disconnect", insert::open_params(&file, &open));
            self.edits.push((function.to_owned(), reply, None));
            return;
        }
        // A notch that nothing reads goes with its wire (notation 2.6, "An outer value brought in").
        if selection.is_empty()
            && let Some(wire) = drawn.canvas.unread_in_focus()
        {
            self.send_edit(host, view, function, "wire.disconnect", json!({ "wire": wire }));
            return;
        }
        // The square selected: the carry, the clause, the `collect` or the `last` that it is (notation 2.6).
        if selection.is_empty()
            && let Some(removed) = drawn.canvas.square_in_focus()
        {
            match removed {
                Ok((structure, part)) => {
                    self.send_edit(host, view, function, "structure.remove_part", json!({ "structure": structure, "part": part }));
                }
                Err(why) => self.say(why),
            }
            return;
        }
        // A value of a variadic parameter or an element of an array in focus goes, with its wire or its constant, and the
        // values after it move up (notation 2.6).
        if selection.is_empty()
            && let Some((to, label)) = drawn.canvas.value_in_focus()
        {
            self.send_values(host, view, function, "", 0, &[to], &label);
            return;
        }
        let mut wires: Vec<labcraft_types::WireName> = selection.wires.clone();
        for terminal in &selection.terminals {
            wires.extend(drawn.canvas.wires_of_terminal(Some(terminal)));
        }
        // An input that names an element is cleared, a value wired there by mistake with it (#525): it takes no
        // `wire.disconnect`.
        let element = drawn.canvas.element_in_focus().filter(|_| selection.is_empty());
        if selection.is_empty() && element.is_none() {
            wires.extend(drawn.canvas.wires_of_terminal(None));
        }
        // A wire that a deleted node gives or reads goes with the node.
        let deleted = |name: &str| selection.nodes.iter().any(|node| node == name);
        wires.retain(|wire| {
            let Some((from, to)) = wire.wire.split_once("->") else { return false };
            let source = from.trim().split('.').next().unwrap_or_default();
            let reader = to.trim().split('.').next().unwrap_or_default();
            !deleted(source) && !deleted(reader)
        });
        // The source of an arm is written in the arm, which `wire.disconnect` refuses (commands.md 9.2).
        let sources = wires.len();
        wires.retain(|wire| !wire.is_source());
        let sources = sources - wires.len();
        wires.sort();
        wires.dedup();
        let mut commands: Vec<Value> = wires
            .iter()
            .map(|wire| {
                let mut params = Map::new();
                params.insert("file".to_owned(), json!(file));
                params.insert("wire".to_owned(), json!(wire.wire));
                if let Some(arm) = &wire.arm {
                    params.insert("arm".to_owned(), json!(arm));
                }
                json!({ "id": "wire.disconnect", "params": params })
            })
            .collect();
        // The constant of the terminal in focus goes too (notation 2.6), and the element it names (#525).
        if selection.is_empty()
            && let Some((to, arm)) = drawn.canvas.constant_in_focus()
        {
            commands.push(json!({ "id": "input.clear_constant", "params": clear_params(&file, &to, arm) }));
        }
        if let Some(to) = element {
            commands.push(json!({ "id": "input.set_element", "params": { "file": file, "to": to, "element": null } }));
        }
        if !selection.nodes.is_empty() {
            commands.push(json!({ "id": "node.delete", "params": { "file": file, "nodes": selection.nodes } }));
        }
        if commands.is_empty() && sources > 0 {
            self.say(says!("The source of an arm is written in the arm: `structure.set_patterns` changes it"));
            return;
        }
        if commands.is_empty() {
            self.say(says!("Delete removes the nodes and the wires selected, or the wires of the terminal in focus"));
            return;
        }
        let reply = host.send("commands.batch", json!({ "commands": commands, "label": en!("Delete") }));
        self.edits.push((function.to_owned(), reply, None));
    }

    /// Asks the session for a selection of the canvas of `function` (`view.select`).
    fn ask_select(&mut self, host: &dyn Host, function: &str, selection: Selection) {
        let reply = host.send("view.select", select_params(function, &selection));
        self.selecting.push((selection, function.to_owned(), reply));
    }

    /// Whether the panel of `function` can be edited: outside a run of it, and while its text does not lock it; the panel is
    /// the file now, not a drawing kept, so a function that does not draw edits its panel too (ide.md 3, #611).
    fn panel_editable(&self, view: &Published, function: &str) -> bool {
        let running = self.running.as_ref().is_some_and(|running| running.function == function);
        !running && file_of(view, function).is_some_and(|file| self.diagram_locked(view, &file, false).is_none())
    }

    /// Asks the session for a selection of elements of the panel of `function` (`view.select`, ide.md 3).
    fn ask_panel_select(&mut self, host: &dyn Host, function: &str, elements: Vec<String>) {
        let reply = host.send("view.select", json!({ "function": function, "elements": elements }));
        self.panel_edits.push((function.to_owned(), reply, PanelAsked::Other));
    }

    /// A gesture of the panel of `function` outside a run (ide.md 3): a selection, or a `panel.*` command, which a drop,
    /// a move, a resize precede by fixing the free elements where they are, in one step.
    fn panel_intent(
        &mut self,
        host: &dyn Host,
        view: &Published,
        function: &str,
        intent: labcraft_panel::Intent,
        elements: &[labcraft_panel::Element],
    ) {
        if let labcraft_panel::Intent::Select(names) = intent {
            // What is selected already is not asked again.
            if names != panel_selected(view, function) {
                self.ask_panel_select(host, function, names);
            }
            return;
        }
        let Some(file) = file_of(view, function) else { return };
        // The panel is the file now, even while its drawing is kept (ide.md 3, #611).
        if let Some(why) = self.diagram_locked(view, &file, false) {
            self.say(why);
            // A name entered here is lost: nothing says that it is written.
            self.drop_save();
            if let Some(panel) = self.panels.get_mut(function) {
                panel.cancel();
            }
            return;
        }
        let asked = match &intent {
            labcraft_panel::Intent::Drop { .. } => PanelAsked::Added,
            labcraft_panel::Intent::Rename { element, name } => PanelAsked::Renamed { element: element.clone(), text: name.clone() },
            _ => PanelAsked::Other,
        };
        let Some((id, params)) = panel_edit::command_of(&intent, &file, elements) else { return };
        let reply = host.send(&id, params);
        self.panel_edits.push((function.to_owned(), reply, asked));
    }

    /// "Add to the front panel" of the terminal `name` of the frame of `function` (notation 2.6): an element of its name, of
    /// the kind `kind`, placed automatically. The diagram stays shown, and the status bar says what was added.
    fn add_to_panel(&mut self, host: &dyn Host, view: &Published, function: &str, name: String, kind: &str, control: bool) {
        let Some(file) = file_of(view, function) else { return };
        if let Some(why) = self.diagram_locked(view, &file, true) {
            self.say(why);
            return;
        }
        let direction = panel_edit::direction_word(control);
        let reply = host.send("panel.add", json!({ "file": file, "kind": kind, "direction": direction, "name": name }));
        let added = if control {
            says!("Added to the front panel: control `{name}: {kind}`", name, kind)
        } else {
            says!("Added to the front panel: indicator `{name}: {kind}`", name, kind)
        };
        self.panel_edits.push((function.to_owned(), reply, PanelAsked::Said(added)));
    }

    /// The keys of the canvas on the view `Panel` that has the keyboard (ide.md 3): Delete removes the elements selected,
    /// F2 opens the field of the name of the one selected, Ctrl+A selects every element; the other keys of the canvas act
    /// on a diagram, not here.
    fn panel_key(&mut self, host: &dyn Host, view: &Published, function: &str, id: &str) {
        let elements = view.window_of(function).and_then(|window| window.drawing.as_deref()).and_then(|drawing| drawing.panel.as_deref());
        let Some(elements) = elements else { return };
        let selected = panel_selected(view, function);
        match id {
            keys::DELETE if selected.is_empty() => self.say(says!("Delete removes the elements selected: select one")),
            keys::DELETE => self.panel_chose(host, view, function, elements, selected, panel_edit::Chosen::Delete),
            keys::RENAME if selected.len() != 1 => self.say(says!("F2 renames the element selected: select one")),
            keys::RENAME => self.panel_chose(host, view, function, elements, selected, panel_edit::Chosen::Rename),
            keys::SELECT_ALL => self.ask_panel_select(host, function, elements.iter().map(|element| element.name.clone()).collect()),
            _ => self.say(says!("This key acts on the diagram: click it first")),
        }
    }

    /// What a key or the menu of an element does to `names`, elements of the panel of `function`, whose file is `file`.
    fn panel_chose(
        &mut self,
        host: &dyn Host,
        view: &Published,
        function: &str,
        elements: &[labcraft_panel::Element],
        names: &[String],
        chosen: panel_edit::Chosen,
    ) {
        let Some(file) = file_of(view, function) else { return };
        let mut asked = PanelAsked::Other;
        let (id, params) = match chosen {
            panel_edit::Chosen::Rename => {
                if let [one] = names {
                    self.panels.entry(function.to_owned()).or_default().name(one, one);
                }
                return;
            }
            panel_edit::Chosen::Uses => {
                if let [element] = names {
                    let sought = search::Sought::Element { function: function.to_owned(), element: element.clone() };
                    self.asked.push(CommandRef::with_params(keys::USES, sought.params()));
                }
                return;
            }
            panel_edit::Chosen::Make => {
                let [name] = names else { return };
                let Some(element) = elements.iter().find(|element| element.name == *name) else { return };
                let Some((id, params, said)) = panel_edit::make(element, &file) else {
                    self.type_of_element(view, &file, element);
                    return;
                };
                asked = PanelAsked::Said(said);
                (id, params)
            }
            panel_edit::Chosen::Free => panel_edit::free(names, &file, elements),
            panel_edit::Chosen::Delete => panel_edit::delete(names, &file, elements),
        };
        let reply = host.send(&id, params);
        self.panel_edits.push((function.to_owned(), reply, asked));
    }

    /// The list of types for the terminal made from `element`, whose type nothing gives (ide.md 3): those that its kind shows.
    fn type_of_element(&mut self, view: &Published, file: &str, element: &labcraft_panel::Element) {
        self.open_types(view, file, &element.terminal_name(), types::Purpose::Add { default: None });
        // A node inserted that waits for its type keeps its own list.
        if let Some(list) = self.types.as_mut().filter(|list| matches!(list.purpose(), types::Purpose::Add { .. })) {
            list.of_element = Some(types::OfElement {
                kind: element.kind(),
                catalog: self.callables.catalog.clone(),
                library: structures::library_in(&self.callables.catalog, file),
                panel: self.panel_focus.as_ref().map(|(_, id)| *id),
            });
        }
    }

    /// The file of the view `Text` that a key or a menu acts on: the one that has the keyboard, else that of the function
    /// shown when its tab shows the view `Text`.
    fn text_file(&self, view: &Published) -> Option<String> {
        self.text_focus.clone().or_else(|| self.text_shown(view, self.target(view)))
    }

    /// The file whose view `Text` a window shows, alone or beside another view.
    fn text_shown(&self, view: &Published, shown: &WindowShown) -> Option<String> {
        // The tab of a type, on its text.
        if let Some(file) = shown.type_file.as_ref().filter(|_| shown.function.is_none()) {
            let on_text = view_of_file(view, file) == ViewKind::Text;
            return Some(file.clone()).filter(|file| on_text && self.texts.contains_key(file));
        }
        let function = shown.function.as_deref()?;
        let tab = tab_of(view, function);
        let texts = tab.view == ViewKind::Text || tab.split == Some(ViewKind::Text);
        texts.then(|| file_of_tab(view, function)).flatten().filter(|file| self.texts.contains_key(*file)).map(str::to_owned)
    }

    /// Enters, as Enter does, the fields in place open in the tab shown and in `Project` (notation 2.6; ide.md 2).
    fn enter_fields(&mut self, view: &Published, shown: Option<&str>) {
        if let Some(drawn) = shown.and_then(|function| self.drawn.get_mut(function)) {
            drawn.canvas.enter_field(true);
        }
        if let Some(panel) = shown.and_then(|function| self.panels.get_mut(function)) {
            panel.enter_name(true);
        }
        if let Some(form) = self.target(view).type_file.as_ref().and_then(|file| self.type_views.get_mut(file)) {
            form.enter_name(true);
        }
        self.pages.enter(true);
        self.renaming.enter(true);
        self.new_function.enter(true);
    }

    /// The fields that `Save` entered and that no frame showed (a view or a folder closed over them) stay open as they were.
    fn leave_fields(&mut self) {
        self.drawn.values_mut().for_each(|drawn| drawn.canvas.enter_field(false));
        self.panels.values_mut().for_each(|panel| panel.enter_name(false));
        self.type_views.values_mut().for_each(|form| form.enter_name(false));
        self.pages.enter(false);
        self.renaming.enter(false);
        self.new_function.enter(false);
    }

    /// A field in place is about to be entered, or an edit has no answer yet: it may be refused.
    fn fields_waiting(&self) -> bool {
        !self.field_edits.is_empty()
            || self.drawn.values().any(|drawn| drawn.canvas.entering())
            || self.panels.values().any(labcraft_panel::Panel::entering)
            || !self.panel_edits.is_empty()
            || !self.edits.is_empty()
            || !self.inspector_renames.is_empty()
            || self.type_views.values().any(type_view::TypeView::writing)
            || self.pages.writing()
            || self.renaming.waiting()
            || self.new_function.waiting()
    }

    /// A field of the window, shown or not, holds what is not in the files: a text typed in one in place, refused for
    /// instance; what waits for a type of the list; a text or a size typed elsewhere, which its field writes when it loses
    /// the keyboard. The views `Text` say theirs themselves (#882).
    fn holds_unwritten(&self) -> bool {
        self.drawn.values().any(|drawn| drawn.canvas.typing())
            || self.panels.values().any(labcraft_panel::Panel::typing)
            || self.type_views.values().any(type_view::TypeView::typing)
            || self.pages.typing()
            || self.renaming.typing()
            || self.new_function.typing()
            || self.types.as_ref().is_some_and(types::TypeList::holds)
            || self.blocks.values().any(block::BlockPane::typing)
            || self.inspector_typing
    }

    /// `Save` once the fields that it entered are written, or refused: the view `Text` shown writes what waits for its pause;
    /// with no such view, the answer.
    fn follow_save(&mut self, view: &Published) {
        let Some(frames) = self.saving else { return };
        self.saving = Some(frames.saturating_add(1));
        if frames == FRAMES_TO_ENTER {
            self.leave_fields();
        }
        if self.fields_waiting() {
            return;
        }
        self.saving = None;
        match self.text_file(view).and_then(|file| self.texts.get_mut(&file)) {
            Some(editing) => editing.save_asked = true,
            None => self.answer_save(),
        }
    }

    /// A command of a field was refused: `Save` does not answer.
    fn drop_save(&mut self) {
        self.saving = None;
        self.leave_fields();
    }

    /// The status bar says that every change is written, unless a field holds one that is not; once the edits on their way
    /// have their answer.
    fn answer_save(&mut self) {
        if self.fields_waiting() {
            self.saving = Some(0);
        } else if !self.holds_unwritten() {
            self.messages.say_in(self.save_from.clone(), Kind::Save, says!("Already written: every change is, as you make it"));
        }
    }

    /// Runs a command of a menu, a key, the palette, a button: an action of the window here, a command of the session
    /// through the host. What takes the function shown takes that of the window that has focus.
    fn run(&mut self, command: CommandRef, host: Option<&dyn Host>, view: &Published, outward: &mut Vec<Outward>) {
        let before = self.messages.said();
        self.run_command(command, host, view, outward);
        if self.messages.said() == before {
            self.messages.take_back_refusal();
        }
    }

    fn run_command(&mut self, command: CommandRef, host: Option<&dyn Host>, view: &Published, outward: &mut Vec<Outward>) {
        let CommandRef { id, params } = command;
        let mut params = match params {
            Value::Object(map) => map,
            _ => Map::new(),
        };
        // `null` of `signature.set_default` makes the input required, and that of `settings.set` takes the key out: it
        // is a value there.
        if id != "signature.set_default" && id != "settings.set" {
            params.retain(|_, value| !value.is_null());
        }
        let shown = self.target(view).function.clone();
        // A function whose text does not parse is not edited until it does (commands.md 9.1), whatever asks for it.
        let edits = matches!(
            id.as_str(),
            keys::ARRANGE
                | keys::WIRE
                | keys::QUICK_INSERT
                | keys::DELETE
                | keys::RENAME
                | keys::CUT
                | keys::PASTE
                | keys::DUPLICATE
                | keys::AUTOPATCH
                | keys::SURROUND_MATCH
                | keys::SURROUND_HANDLE
                | keys::SURROUND_FOR
                | keys::SURROUND_LOOP
                | keys::SURROUND_EVENTS
                | keys::EXTRACT_FUNCTION
                | keys::ADD_ARM
                | keys::ADD_CARRY
                | keys::ADD_CLAUSE
                | keys::CONTINUE_ON_ERROR
                | keys::PARALLEL
                | keys::INTO_WIRE
                | keys::MARK_FIXED
        ) || labcraft_engine::registry::command(&id)
            .is_some_and(|command| command.undoable && !command.window && !command.id.starts_with("history."));
        // A command that names its file or the file it makes acts on the file; one that names none, on what is shown.
        // A batch of edits of the panel names its file in each of its commands (the Inspector's, `panel_edit::fixing`).
        let named =
            params.get("file").or_else(|| params.get("path")).and_then(Value::as_str).map(str::to_owned).or_else(|| panel_batch_file(&id, &params));
        // A key of the view `Panel` that has the keyboard acts on the panel of its function, which is the file now (ide.md 3,
        // #611).
        // So does a row of `Edit` while the tab shows the panel and no diagram, whatever has the keyboard.
        let panel_alone = |function: &&String| {
            let tab = tab_of(view, function);
            self.canvas_focus.is_none() && tab.view == ViewKind::Panel && tab.split != Some(ViewKind::Diagram)
        };
        let on_panel = (self.panel_focus.as_ref().map(|(function, _)| function).or_else(|| shown.as_ref().filter(panel_alone)))
            .filter(|_| keys::on_canvas_only(&id))
            .cloned();
        let on_drawing = named.is_none() && on_panel.is_none();
        let target = named.or_else(|| on_panel.clone().or_else(|| shown.clone()).and_then(|function| file_of(view, &function)));
        if edits && let Some(why) = target.and_then(|file| self.diagram_locked(view, &file, on_drawing)) {
            self.say(why);
            return;
        }
        // Nothing of a function of a library read only is edited (ide.md 4).
        if edits
            && on_drawing
            && let Some(why) = shown.as_deref().and_then(|function| of_a_library(view, function))
        {
            self.say(Said::kept_english(why));
            return;
        }
        // The keys of the canvas on the view `Panel` that has the keyboard (ide.md 3).
        if let Some(function) = on_panel {
            if let Some(host) = host {
                self.panel_key(host, view, &function, &id);
            }
            return;
        }
        match id.as_str() {
            // From the palette or a menu: the field of the name of a new type in `Project`, at the root (ide.md 4).
            keys::NEW_STRUCT => self.open_new(panels::STRUCT),
            keys::NEW_ENUM => self.open_new(panels::ENUM),
            keys::NEW_ALIAS => self.open_new(panels::Makes::Alias),
            "library.create" if !params.contains_key("path") => self.open_new(panels::Makes::Library),
            // With no folder, the dialog that asks for it.
            "library.add" if !params.contains_key("from") => self.linking_asked(linking::Asked::Add, host, view, outward),
            // As the menu of a library does: what it copied is said, and those that another library needs are asked for.
            "library.copy_into_project"
                if params.len() == 1 && params.get("names").and_then(Value::as_array).is_some_and(|names| names.iter().all(Value::is_string)) =>
            {
                let names = params.get("names").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str);
                self.linking_asked(linking::Asked::Copy(names.map(str::to_owned).collect()), host, view, outward);
            }
            // With no path, the field of a new function, or of a new struct; with no file, "Rename" of the function shown, there.
            "function.create" | "type.create" | "function.rename" if !params.contains_key("path") && !params.contains_key("file") => {
                match id.as_str() {
                    "function.create" => self.open_new(panels::Makes::Function),
                    "type.create" => self.open_new(panels::STRUCT),
                    _ => match shown.as_deref().and_then(|function| view.functions.iter().find(|listed| listed.function == function)) {
                        Some(listed) => {
                            let name = labcraft_editor::own_name(&listed.function).to_owned();
                            self.renaming.open(&listed.file, &name);
                        }
                        None => {
                            self.say(says!("Rename: show a function first"));
                            return;
                        }
                    },
                }
                self.show_view(&Pane::Project);
            }
            "project.new" | "project.open" => {
                let folder = params.get("folder").and_then(Value::as_str).filter(|folder| !folder.is_empty()).map(str::to_owned);
                outward.push(if id == "project.new" { Outward::NewProject(folder) } else { Outward::OpenFolder(folder) });
            }
            keys::OPEN_ZIP => outward.push(Outward::OpenZip),
            keys::DOWNLOAD if !self.in_memory => self.say(says!("Download: {why}", why = Said::kept_english(catalog::DOWNLOAD_ON_DISK))),
            keys::DOWNLOAD if host.is_none() => self.say(says!("Download: open a project first")),
            keys::DOWNLOAD => outward.push(Outward::Download),
            keys::PALETTE => self.open_palette(view),
            keys::HELP if host.is_none() => {
                self.help_on.forget_wanted();
                self.say(says!("Help: open a project first"));
            }
            keys::HELP => {
                let line = self.line_on(view);
                let wanted = self.help_on.take_wanted(line);
                self.explain(wanted, view);
            }
            keys::HOME => {
                if host.is_some() {
                    if !self.workspace.layout().contains(&Pane::Start) {
                        let _ = areas::open_in_centre(Arc::make_mut(&mut self.workspace), Pane::Start);
                    }
                    let _ = self.dock_apply(Action::activate(Pane::Start));
                }
            }
            keys::OPEN_TRACE => outward.push(Outward::OpenTrace(self.working_function(view))),
            keys::EXPORT_DIAGRAM => {
                let window = self.target(view);
                match self.exportable(window) {
                    // As the canvas shows them.
                    Ok(function) => self.export.open(function, window.overlay.is_some() && self.settings.values_shown),
                    Err(why) => self.say(says!("Export the diagram: {why}", why = Said::kept_english(why))),
                }
            }
            keys::RUN => {
                let Some(host) = host else {
                    self.say(says!("Run: open a project first"));
                    return;
                };
                let function = params.get("function").and_then(Value::as_str).map(str::to_owned).or(shown);
                match self.can_run(view, function.as_deref()) {
                    // An edit on its way may be what corrects it: the session, which takes it first, judges.
                    Err(NoRun::Error(refusal)) if !self.edits_on_their_way() => {
                        self.lead_to_error(&function.unwrap_or_default(), &refusal, host, view, outward);
                    }
                    Err(NoRun::Other(why)) => self.say(why),
                    Ok(()) | Err(NoRun::Error(_)) => {
                        if let Some(function) = function {
                            let given = running::Given { real_time: self.settings.real_time, ..running::Given::default() };
                            self.start_run(host, function, given);
                        }
                    }
                }
            }
            keys::RECORD => self.set_setting(keyed::RECORD_VALUES, json!(!self.settings.record_values), host, view, outward),
            keys::REAL_TIME => self.set_setting(keyed::REAL_TIME, json!(!self.settings.real_time), host, view, outward),
            // The menu chooses Real hardware, as the `Run` panel does (io.md 9); a second time, the simulation file chosen last.
            keys::REAL_HARDWARE if !self.reaches_hardware => self.say(says!("Real hardware: this window runs no native library")),
            keys::REAL_HARDWARE => {
                let shown = self.target(view).function.clone();
                match (self.bench(shown.as_deref()), self.last_file.clone()) {
                    (running::RunOn::RealHardware, Some(file)) if self.simulations.files.contains(&file) && self.last_by_default => {
                        self.run_on = None;
                    }
                    (running::RunOn::RealHardware, Some(file)) if self.simulations.files.contains(&file) => {
                        self.choose_bench(shown.as_deref(), running::RunOn::File(file));
                    }
                    // No simulation file chosen before, or it is gone: Real hardware stays, chosen now.
                    _ => self.choose_bench(shown.as_deref(), running::RunOn::RealHardware),
                }
            }
            keys::SETTINGS => self.settings_dialog.open(),
            keys::REPORT_BUG => self.open_report(None, None, view),
            keys::CONNECT_AGENT => {
                if !self.offers_agents() {
                    self.say(says!("Connect an AI agent: AI is off, or this window does not connect MCP clients"));
                } else if !self.connect.is_open() {
                    self.connect = connect::Connect::Writing;
                    outward.push(Outward::ConnectAgent);
                }
            }
            keys::CHECK_UPDATES => {
                if !self.checks_updates {
                    self.say(says!("Check for updates: this window does not check, it always serves the latest"));
                } else if self.updates.is_installing() {
                    self.say(says!("Check for updates: an update is being installed"));
                } else if !self.updates.is_checking() {
                    // Over the dialog of a release too: it waits for this answer instead.
                    self.updates.checking();
                    outward.push(Outward::CheckUpdates);
                }
            }
            id if let Some(page) = catalog::help_page(id) => outward.push(Outward::OpenLink(page.address(VERSION))),
            keys::STOP => match &mut self.running {
                Some(running) => running.stop(),
                None => self.say(says!("Abort: no run going")),
            },
            keys::ABOUT => self.card.open(Note {
                label: says!("LabCraft {version}", version = VERSION),
                line: says!("A graphical dataflow language and IDE, in Rust. MIT OR Apache-2.0."),
                link: catalog::REPOSITORY.to_owned(),
            }),
            keys::DARK => {
                let theme = if self.settings.dark { "light" } else { "dark" };
                self.set_setting(keyed::THEME, json!(theme), host, view, outward);
            }
            keys::LAB | keys::LABCRAFT => {
                use kit_shell::theme::Look;
                let asked = if id == keys::LAB { Look::Lab } else { Look::LabCraft };
                let look = if self.look() == asked { Look::Studio } else { asked };
                self.set_setting(keyed::LOOK, json!(look.name()), host, view, outward);
            }
            keys::REDUCED_MOTION => self.set_setting(keyed::REDUCED_MOTION, json!(!self.settings.reduced_motion), host, view, outward),
            keys::VALUES => self.set_setting(keyed::VALUES_SHOWN, json!(!self.settings.values_shown), host, view, outward),
            keys::FIT => {
                if let Some(drawn) = shown.as_ref().and_then(|function| self.drawn.get_mut(function)) {
                    drawn.canvas.fit();
                }
            }
            // The view only, as Ctrl+wheel: no command of the program, no step of undo.
            keys::ZOOM_ACTUAL => self.zoom_shown(shown.as_deref(), 1.0),
            keys::ZOOM => {
                if let Some(zoom) = params.get("zoom").and_then(Value::as_f64).filter(|zoom| zoom.is_finite() && *zoom > 0.0) {
                    self.zoom_shown(shown.as_deref(), zoom as f32);
                }
            }
            keys::FUNCTIONS_IN_WINDOWS if !self.opens_windows => self.say(Said::kept_english(catalog::NO_WINDOWS)),
            keys::FUNCTIONS_IN_WINDOWS => {
                self.set_setting(keyed::FUNCTIONS_IN_WINDOWS, json!(!self.settings.functions_in_windows), host, view, outward);
            }
            keys::DRAG_PANS => self.set_setting(keyed::DRAG_PANS, json!(!self.settings.drag_pans), host, view, outward),
            keys::FIX_EVERY_NODE => self.set_setting(keyed::FIX_EVERY_NODE, json!(!self.settings.fix_every_node), host, view, outward),
            keys::MARK_FIXED => self.set_setting(keyed::MARK_FIXED, json!(!self.settings.mark_fixed), host, view, outward),
            keys::COLOR_BY_TYPE => self.set_setting(keyed::COLOR_BY_TYPE, json!(!self.settings.by_type), host, view, outward),
            keys::REPLACE_WITH_ALT => self.set_setting(keyed::REPLACE_WITH_ALT, json!(!self.settings.replace_with_alt), host, view, outward),
            keys::ACCEPT_MISMATCH => self.set_setting(keyed::ACCEPT_MISMATCH, json!(!self.settings.accept_mismatch), host, view, outward),
            keys::ROUTE_WITH_SHIFT_ALT => {
                self.set_setting(keyed::ROUTE_WITH_SHIFT_ALT, json!(!self.settings.route_with_shift_alt), host, view, outward);
            }
            // W (notation 2.6): a wire from the terminal that has the focus, on the canvas that has the keyboard.
            keys::WIRE => {
                let Some(function) = self.canvas_focus.as_ref().map(|(function, _)| function.clone()).or(shown) else { return };
                let canvas_shown = view.window_of(&function).map(|window| canvas_shown(window, &self.settings)).unwrap_or_default();
                let started = self.drawn.get_mut(&function).is_some_and(|drawn| drawn.canvas.start_wire(&canvas_shown));
                if !started {
                    let why =
                        says!("W starts a wire from the terminal in focus or the notch selected: select a node, then Enter goes to its terminals");
                    self.say(why);
                }
            }
            keys::AUTOPATCH => self.set_setting(keyed::AUTOPATCH, json!(!self.settings.autopatch), host, view, outward),
            keys::INTO_WIRE => self.set_setting(keyed::INTO_WIRE, json!(!self.settings.into_wire), host, view, outward),
            // Space (notation 2.6): quick insertion from what the canvas that has the keyboard holds.
            keys::QUICK_INSERT => {
                let Some(function) = self.canvas_focus.as_ref().map(|(function, _)| function.clone()).or(shown) else { return };
                let Some(window) = view.window_of(&function) else { return };
                let canvas_shown = canvas_shown(window, &self.settings);
                let pointer = self.pointer.filter(|_| params.get("menu").and_then(Value::as_bool) != Some(true));
                let autopatch = self.settings.autopatch;
                let quick = self.drawn.get_mut(&function).and_then(|drawn| drawn.canvas.quick_insert(&canvas_shown, autopatch, pointer));
                if let Some(quick) = quick {
                    self.open_quick(view, &function, quick);
                } else if canvas_shown.selection.nodes.is_empty() && !canvas_shown.selection.wires.is_empty() {
                    self.say(labcraft_editor::nothing_goes_into());
                }
            }
            // Delete (notation 2.6): the nodes and the wires selected, or what the terminals selected or in focus hold, one
            // step.
            keys::DELETE => {
                let function = self.canvas_focus.as_ref().map(|(function, _)| function.clone()).or(shown);
                let (Some(host), Some(function)) = (host, function) else { return };
                // From `Edit`, a wire by clicks is given up first, as the key does (`key_hits`).
                if let Some(canvas) = self.drawn.get_mut(&function).map(|drawn| &mut drawn.canvas).filter(|canvas| canvas.wiring_by_clicks())
                    && !canvas.give_up_wire()
                {
                    return;
                }
                self.delete(host, view, &function, None);
            }
            // Copy, cut and duplicate (notation 2.6): the nodes selected on the canvas that has the keyboard.
            keys::SURROUND_MATCH | keys::SURROUND_HANDLE | keys::SURROUND_FOR | keys::SURROUND_LOOP | keys::SURROUND_EVENTS => {
                let function = self.canvas_focus.as_ref().map(|(function, _)| function.clone()).or(shown);
                let (Some(host), Some(function), Some(kind)) = (host, function, keys::surround_kind(&id)) else { return };
                self.surround(host, view, &function, kind, None);
            }
            // "Make a function…" (notation 2.6): the field of its name on the selection.
            keys::EXTRACT_FUNCTION => {
                let function = self.canvas_focus.as_ref().map(|(function, _)| function.clone()).or(shown);
                let Some(function) = function else { return };
                self.extract(view, &function, None);
            }
            // The parts of the one structure selected (notation 2.6): as its context menu gives them.
            keys::ADD_ARM | keys::ADD_CARRY | keys::ADD_CLAUSE | keys::CONTINUE_ON_ERROR | keys::PARALLEL => {
                let function = self.canvas_focus.as_ref().map(|(function, _)| function.clone()).or(shown);
                let (Some(function), Some(asked)) = (function, keys::part_asked(&id)) else { return };
                let Some(window) = view.window_of(&function) else { return };
                let canvas_shown = canvas_shown(window, &self.settings);
                let said = self.drawn.get_mut(&function).map(|drawn| drawn.canvas.ask_part(&canvas_shown, asked));
                if let Some(Err(why)) = said {
                    self.say(why);
                }
            }
            keys::COPY | keys::CUT | keys::DUPLICATE => {
                let function = self.canvas_focus.as_ref().map(|(function, _)| function.clone()).or(shown);
                let (Some(host), Some(function)) = (host, function) else { return };
                let clip = match id.as_str() {
                    keys::CUT => clipboard::Clip::Cut,
                    keys::DUPLICATE => clipboard::Clip::Duplicate,
                    _ => clipboard::Clip::Copy,
                };
                let Some(selection) = self.selection_of(view, &function) else { return };
                self.copy(host, view, &function, selection, clip);
            }
            // Paste (notation 2.6): Ctrl+V brings its text; a menu asks egui for the text of the clipboard first.
            keys::PASTE => {
                let function = params.get("function").and_then(Value::as_str).map(str::to_owned);
                let function = function.or_else(|| self.canvas_focus.as_ref().map(|(function, _)| function.clone())).or(shown);
                let (Some(host), Some(function)) = (host, function) else { return };
                match params.get("text").and_then(Value::as_str) {
                    // From a menu, the pointer is on the menu: the paste falls where the canvas was right-clicked, or in
                    // the middle of the view.
                    Some(text) => {
                        let clicked = params.get("at").and_then(|at| serde_json::from_value::<[f32; 2]>(at.clone()).ok()).map(egui::Pos2::from);
                        let menu = params.get("menu").and_then(Value::as_bool) == Some(true);
                        let pointer = if menu { clicked } else { self.pointer };
                        self.paste(host, view, &function, text, pointer);
                    }
                    None => self.ask_paste(function, None),
                }
            }
            // F12: the function that the call selected calls, on the canvas that has the keyboard, or had it last; else where the
            // name at the cursor of the view Text is defined.
            keys::DEFINITION => {
                match self.definition(view) {
                    Ok(Definition::Opens(asked)) => self.panel_asked(asked, host, view, outward),
                    // The view asks its service at its next frame, where it knows the project and the drawing.
                    Ok(Definition::InText(file)) => {
                        if let Some(editing) = self.texts.get_mut(&file) {
                            editing.go_to_definition = true;
                        }
                    }
                    Err(why) => self.say(why),
                }
            }
            // Shift+F12, or the entry of a menu, which names what it is on.
            keys::USES => {
                let Some(host) = host else {
                    self.say(says!("Find every use: open a project first"));
                    return;
                };
                match search::Sought::of(&params).map_or_else(|| self.sought(view), Ok) {
                    Ok(sought) => {
                        self.search.ask(host, sought, view.checks);
                        self.show_view(&Pane::Search);
                    }
                    Err(why) => self.say(why),
                }
            }
            keys::FIND => {
                let place = match self.last_view(view) {
                    LastView::Text(file) => view.tab_of_file(&file).map(|tab| (tab, file, true)),
                    LastView::Canvas(function) => function.and_then(|function| {
                        let file = file_of_tab(view, &function)?.to_owned();
                        Some((Opened::Function(function), file, false))
                    }),
                };
                match place {
                    Some((tab, file, in_text)) => self.find = Some(find::Find::open(self.find.take(), tab, file, in_text)),
                    None => {
                        let text = says!("Text");
                        self.say(says!("Find: it looks in a diagram or in a text: show the view {text}, or the diagram of a function", text));
                    }
                }
            }
            keys::NEXT_PROBLEM => self.step_problem(false, host, view, outward),
            keys::PREVIOUS_PROBLEM => self.step_problem(true, host, view, outward),
            keys::BACK => self.jump(Way::Back, host, view),
            keys::FORWARD => self.jump(Way::Forward, host, view),
            // Shift+Alt+F in the view Text (decision of the owner, 2026-11-21): `file.format` of its file, once the text
            // typed is written.
            keys::FORMAT => {
                let (Some(host), Some(file)) = (host, self.text_file(view)) else {
                    self.say(says!("Format file: show the view {text} of a function, or a type", text = says!("Text")));
                    return;
                };
                if let Some(why) = self.texts.get_mut(&file).and_then(|editing| editing.format(host)) {
                    self.say(why);
                }
            }
            // Every change is written already, but what a field in place holds, entered first, and a text typed in the view
            // `Text`.
            keys::SAVE => {
                self.messages.take_back(Kind::Save);
                self.save_from.clone_from(&self.messages.here);
                match self.text_focus.as_ref().and_then(|file| self.texts.get_mut(file)) {
                    // At the next frame, once its field holds what was typed in this one.
                    Some(editing) => editing.save_asked = true,
                    // The start page, with no project.
                    None if host.is_none() => self.answer_save(),
                    None => {
                        self.enter_fields(view, shown.as_deref());
                        self.saving = Some(0);
                    }
                }
            }
            // F2 (notation 2.6): the name of the node selected, or its label, in a field in place.
            keys::RENAME => {
                let Some(function) = self.canvas_focus.as_ref().map(|(function, _)| function.clone()).or(shown) else { return };
                let opened = self.drawn.get_mut(&function).is_some_and(|drawn| drawn.canvas.edit_name());
                if !opened {
                    self.say(says!("F2 renames the node or the terminal of the frame selected, or the function when nothing is: select one"));
                }
            }
            // Arrange (notation 2.4, 2.6): the selection of the canvas that has the keyboard, else the whole function.
            keys::ARRANGE => {
                let function = self.canvas_focus.as_ref().map(|(function, _)| function.clone()).or(shown);
                let (Some(host), Some(function)) = (host, function) else { return };
                let selection = self.selection_of(view, &function).unwrap_or_default();
                self.arrange(host, view, &function, &selection);
            }
            keys::SELECT_ALL | keys::SELECT_UPSTREAM | keys::SELECT_DOWNSTREAM | keys::SELECT_ALL_UPSTREAM | keys::SELECT_ALL_DOWNSTREAM => {
                let step = match id.as_str() {
                    keys::SELECT_ALL => Step::All,
                    keys::SELECT_UPSTREAM => Step::Upstream { every: false },
                    keys::SELECT_DOWNSTREAM => Step::Downstream { every: false },
                    keys::SELECT_ALL_UPSTREAM => Step::Upstream { every: true },
                    _ => Step::Downstream { every: true },
                };
                // The canvas that has the keyboard, else that of the window that has focus.
                let function = self.canvas_focus.as_ref().map(|(function, _)| function.clone()).or(shown);
                let (Some(host), Some(function)) = (host, function) else { return };
                let Some(window) = view.window_of(&function) else { return };
                let canvas_shown = canvas_shown(window, &self.settings);
                let Some(selection) = self.drawn.get(&function).and_then(|drawn| drawn.canvas.step_selection(step, &canvas_shown)) else { return };
                self.ask_select(host, &function, selection);
            }
            keys::DETACHED_PALETTE | keys::DETACHED_INSPECTOR => {
                let Some(function) = self.working_function(view) else {
                    self.say(says!("{command}: go to the window of a function first", command = table::name_kept(&id)));
                    return;
                };
                let sides = self.sides_of(&function, view);
                if id == keys::DETACHED_PALETTE {
                    self.show_palette_in(&function, !sides.palette, view);
                } else {
                    self.show_inspector_in(&function, !sides.inspector, view);
                }
            }
            // The agents attached are the app's (ide.md 8; #298): the window asks it, as from the pill.
            agents::DISCONNECT => match self.agent_named(params.get("agent").and_then(Value::as_str)) {
                Ok(agent) => self.agent_view.asked.push(agents::Asked::Disconnect(agent.id)),
                Err(why) => self.say(says!("{id}: {why}", id = &id, why)),
            },
            // The question about what a run of an agent reaches is the app's (io.md 4): the window gives it the answer.
            labcraft_engine::consent::ANSWER_COMMAND => {
                let question = params.get("question").and_then(Value::as_u64);
                let answer = params.get("answer").and_then(Value::as_str).and_then(labcraft_engine::consent::ConsentAnswer::named);
                match (question, answer) {
                    (Some(question), Some(answer)) => {
                        self.consent_questions.answered(question);
                        self.agent_view.asked.push(agents::Asked::Consent(question, answer));
                    }
                    _ => {
                        let why = "agents.answer_consent: `question` is the number of a question, `answer` one of run, window, refuse";
                        self.say(Said::message(why.to_owned()));
                    }
                }
            }
            // The question of a client started in a folder that no window shows is the app's (ide.md 8; mcp.md 1): the
            // window gives it the answer. A Work here to keep is kept once the agent is taken ([`Ide::keep_project`]).
            agents::ANSWER_PROJECT => {
                let question = params.get("question").and_then(Value::as_u64);
                let keep = params.get("keep").and_then(Value::as_bool) == Some(true);
                let answer = match params.get("answer").and_then(Value::as_str) {
                    Some("here") => Some(agents::Answer::Here { keep }),
                    Some("leave") => Some(agents::Answer::Leave),
                    _ => None,
                };
                let (Some(question), Some(answer)) = (question, answer) else {
                    self.say(Said::message("agents.answer_project: `question` is the number of a question, `answer` one of here, leave".to_owned()));
                    return;
                };
                // A question already answered, taken by another window or gone is let be.
                if !self.agent_questions.find(question).is_some_and(|asked| matches!(asked.asks, agents::Asks::Project { .. })) {
                    return;
                }
                self.agent_questions.answered(question);
                self.agent_view.asked.push(agents::Asked::Project(question, answer));
            }
            agents::SET_POLICY => {
                let agent = match self.agent_named(params.get("agent").and_then(Value::as_str)) {
                    Ok(agent) => agent,
                    Err(why) => {
                        self.say(says!("{id}: {why}", id = &id, why));
                        return;
                    }
                };
                // The first connection is answered in its dialog (ide.md 8), not kept before it.
                if agent.policy.is_none() {
                    self.say(Said::message(format!("{id}: {} asks to connect: answer in the dialog of the window", agent.signed)));
                    return;
                }
                let Some(policy) = params.get("policy").and_then(Value::as_str).and_then(agents::Policy::named) else {
                    self.say(Said::message("agents.set_policy: `policy` is one of ask, edits, all".to_owned()));
                    return;
                };
                self.agent_view.asked.push(agents::Asked::Policy(agent.id, policy));
                if params.get("keep").and_then(Value::as_bool) == Some(true) {
                    let kept = self.prefs.settings.get(keyed::AI_POLICIES).cloned().unwrap_or(Value::Null);
                    let policies = labcraft_engine::settings::keep_policy(&kept, &agent.client, &agent.project, policy.as_str());
                    self.write_setting(keyed::AI_POLICIES, policies, false, host, view, outward);
                }
            }
            // With no project the window is the start page, with no area nor bar: nothing would show what changes. The layout of
            // ide.md 2 is known without seeing it: `view.reset_layout` runs there too, the way out of a layout gone wrong.
            "view.toggle_panel"
            | "view.move_panel"
            | "view.toggle_area"
            | "view.toggle_icon"
            | "view.reset_bar"
            | keys::TOGGLE_HELP
            | keys::COLLAPSE_PROJECT
            | keys::SHOW_IN_PROJECT
                if host.is_none() =>
            {
                self.say(Said::message(format!("{id}: open a project first")));
            }
            // The layout is the user's: the window keeps it, the session never sees it.
            "view.toggle_panel" => {
                let Some(pane) = params.get("panel").and_then(Value::as_str).and_then(Pane::panel) else {
                    self.say(Said::message(format!("view.toggle_panel: `panel` is one of {}", pane::names())));
                    return;
                };
                if let Some(why) = self.areas.why_not(&pane) {
                    self.say(why);
                    return;
                }
                let on = params.get("on").and_then(Value::as_bool);
                // The key: its field takes the keyboard, in the window of the project.
                if pane == Pane::Search && on == Some(true) {
                    self.search.takes_field = true;
                    self.show_view(&pane);
                    return;
                }
                self.prefs_changed |= self.areas.set_shown(Arc::make_mut(&mut self.workspace), &pane, on);
            }
            keys::COLLAPSE_PROJECT => {
                self.project_tree.collapse();
                self.show_view(&Pane::Project);
            }
            keys::SHOW_IN_PROJECT => match self.target(view).tab() {
                Some(tab) => {
                    self.project_tree.find(tab);
                    self.show_view(&Pane::Project);
                }
                None => {
                    let command = table::name_kept(keys::SHOW_IN_PROJECT);
                    self.say(says!("{command}: {why}", command, why = Said::kept_english(catalog::NO_TAB)));
                }
            },
            keys::TOGGLE_HELP => {
                if params.get("on").and_then(Value::as_bool).unwrap_or(!self.help_shown(view)) {
                    self.show_help(view);
                } else {
                    self.prefs_changed |= !std::mem::replace(&mut self.prefs.help_folded, true);
                }
            }
            "view.move_panel" => {
                let named = |name: &str| params.get(name).and_then(Value::as_str);
                let (Some(pane), Some(area)) = (named("panel").and_then(Pane::panel), named("area").and_then(areas::Area::named)) else {
                    let why = format!("view.move_panel: `panel` is one of {}, and `area` one of {}", pane::names(), areas::names());
                    self.say(Said::message(why));
                    return;
                };
                if let Some(why) = self.areas.why_not(&pane) {
                    self.say(why);
                    return;
                }
                self.prefs_changed |= self.areas.move_to(Arc::make_mut(&mut self.workspace), &pane, area);
            }
            "view.toggle_area" => {
                let Some((area, _, label)) = areas::AREAS.iter().find(|(_, name, _)| params.get("area").and_then(Value::as_str) == Some(name)) else {
                    self.say(Said::message(format!("view.toggle_area: `area` is one of {}", areas::names())));
                    return;
                };
                let on = params.get("on").and_then(Value::as_bool);
                if on != Some(true) && !self.areas.folds(*area) {
                    self.say(says!("{area}: it stays while every function has its window", area = says!("Left area")));
                    return;
                }
                match self.areas.set_area(self.workspace.layout(), *area, on) {
                    Some(changed) => self.prefs_changed |= changed,
                    None => self.say(bars::no_view(label)),
                }
            }
            "view.toggle_icon" => {
                let Some(pane) = params.get("panel").and_then(Value::as_str).and_then(Pane::panel) else {
                    self.say(Said::message(format!("view.toggle_icon: `panel` is one of {}", pane::names())));
                    return;
                };
                let has_icon = areas::Zones::read(self.workspace.layout()).has_icon(&pane);
                if let Some(why) = self.areas.gone(&pane) {
                    self.say(why);
                    return;
                }
                if !has_icon {
                    self.say(says!("{view}: it has no icon at the bottom, where its tab is always there", view = pane.said_title()));
                    return;
                }
                let on = params.get("on").and_then(Value::as_bool);
                self.prefs_changed |= self.areas.keep(Arc::make_mut(&mut self.workspace), &pane, on);
            }
            "view.reset_bar" => self.prefs_changed |= self.areas.reset_bars(),
            // The layout of ide.md 2, every detached tab docked again (commands.md 6.7), unless every function has its window.
            "view.reset_layout" => {
                let front = view.main.tab().map(|tab| Pane::of(&tab));
                self.areas.reset(Arc::make_mut(&mut self.workspace), front.as_ref(), view.in_windows);
                (self.prefs.help_folded, self.prefs.help_part) = (false, None);
                self.prefs_changed = true;
                if let Some(host) = host.filter(|_| !view.in_windows) {
                    // Asked by the dock: it leaves them where it put them until the session answers.
                    for tab in view.detached.iter().filter_map(WindowShown::tab) {
                        self.place(host, "view.dock", tab);
                    }
                }
            }
            _ => {
                let Some(host) = host else {
                    self.say(Said::message(format!("{id}: open a project first")));
                    return;
                };
                // What the window fills in: the function shown, and the other state of a toggle.
                let names_tab = matches!(id.as_str(), "view.close_function" | "view.set_view" | "view.detach" | "view.dock" | "view.open_trace");
                let unnamed = !params.contains_key("function") && !params.contains_key("file");
                // `Close others` and `Close to the right` keep a tab of the window of the project: the one it shows.
                if matches!(id.as_str(), "view.close_others" | "view.close_to_the_right")
                    && unnamed
                    && let Some(tab) = view.main.tab()
                    && let Value::Object(named) = tab.params()
                {
                    params.extend(named);
                }
                // The start page is a tab of the window alone: the session closes the others.
                if id == "view.close_all" {
                    let _ = self.dock_apply(Action::close(Pane::Start));
                }
                if id == "view.close_function" && unnamed {
                    if self.start_in_front(view) {
                        let _ = self.dock_apply(Action::close(Pane::Start));
                        // The session still shows the tab that it covered.
                        if let Some(tab) = view.main.tab() {
                            let _ = self.dock_apply(Action::activate(Pane::of(&tab)));
                        }
                        return;
                    }
                    if self.target(view).tab().is_none() {
                        self.say(says!("There is no tab to close"));
                        return;
                    }
                }
                // The operator window of the function shown (commands.md 9.9).
                if id == "view.operator_window"
                    && unnamed
                    && let Some(function) = &shown
                {
                    params.insert("function".to_owned(), json!(function));
                }
                if names_tab && unnamed {
                    if let Some(function) = &shown {
                        params.insert("function".to_owned(), json!(function));
                    } else if id != "view.open_trace"
                        && let Some(tab) = self.target(view).tab()
                    {
                        // The tab of a type or of a library shown, by its file.
                        params.insert("file".to_owned(), json!(tab.name()));
                    }
                }
                if id == "view.set_standard_view" {
                    let on = params.get("on").and_then(Value::as_bool).unwrap_or(!view.standard_everywhere);
                    params.insert("on".to_owned(), json!(on));
                }
                // An editing command: its function, from its file, for what follows its result.
                let edited = EDITS
                    .contains(&id.as_str())
                    .then(|| params.get("file").and_then(Value::as_str))
                    .flatten()
                    .and_then(|file| view.functions.iter().find(|listed| listed.file == file).map(|listed| listed.function.clone()));
                let renames = renames(&id, |key| params.get(key));
                // What the window shows because the user asked is a jump, from where they are (ide.md 3).
                if matches!(id.as_str(), "view.show_function" | "view.show_file") && !params.contains_key("jump") {
                    params.insert("jump".to_owned(), jumps::from(self.standing(view).as_ref()));
                }
                self.opening.asks(&id, &params, view);
                let reply = host.send(&id, Value::Object(params)).asked_in(self.messages.here.clone());
                match (edited, renames) {
                    (Some(function), Some(from)) => {
                        let line_node = line_node_for_rename(view, &function, &from);
                        self.inspector_renames.push((function, reply, from, line_node));
                    }
                    (Some(function), None) => self.edits.push((function, reply, None)),
                    (None, _) => self.pending.push((id, reply)),
                }
            }
        }
    }
}

/// The `commands.batch` of a constant written on a terminal made a named constant (notation 2.7), one step: the named
/// constant `name`, placed automatically without `at`, then a wire from it to the input `first` that held it, which
/// replaces that constant; for a wire from its dot, one to `second` with `replace` and `accept_mismatch`; for its corner,
/// `node.resize` to `size`. Each input by its name and its arm.
#[allow(clippy::too_many_arguments)]
fn named_constant_batch(
    file: &str,
    value: &str,
    name: &str,
    at: Option<(i64, i64)>,
    within: &labcraft_editor::InFrame,
    first: &(String, Option<String>),
    second: Option<&(String, Option<String>)>,
    size: Option<(i64, i64)>,
    (replace, accept_mismatch): (bool, bool),
) -> Value {
    let mut add = insert::within(json!({ "file": file, "value": value, "name": name }), within);
    if let (Some((x, y)), Some(params)) = (at, add.as_object_mut()) {
        params.insert("at".to_owned(), json!([x, y]));
    }
    let wire = |(to, arm): &(String, Option<String>), replace: bool, accept_mismatch: bool| {
        let params = json!({ "file": file, "from": name, "to": to, "replace": replace, "accept_mismatch": accept_mismatch });
        json!({ "id": "wire.connect", "params": insert::with_arm(params, arm.as_deref()) })
    };
    let mut commands = vec![json!({ "id": "constant.add", "params": add }), wire(first, true, false)];
    commands.extend(second.map(|second| wire(second, replace, accept_mismatch)));
    commands.extend(size.map(|(width, height)| json!({ "id": "node.resize", "params": { "file": file, "node": name, "size": [width, height] } })));
    let label = match (second, size) {
        (Some(_), _) => en!("Make constant"),
        (None, Some(_)) => en!("Enlarge constant"),
        (None, None) => en!("Move constant"),
    };
    json!({ "commands": commands, "label": label })
}

/// The `commands.batch` of the left edge of the named constant `constant` (notation 2.7, "Size"), one step: the constant
/// placed `at`, where that edge goes, and its box of `size`, whose right edge stays.
fn widen_batch(file: &str, constant: &str, at: (i64, i64), size: (i64, i64)) -> Value {
    let commands = json!([
        { "id": "node.place", "params": { "file": file, "node": constant, "at": [at.0, at.1] } },
        { "id": "node.resize", "params": { "file": file, "node": constant, "size": [size.0, size.1] } },
    ]);
    json!({ "commands": commands, "label": en!("Resize constant") })
}

/// The `commands.batch` of a named constant brought back onto its terminal (notation 2.7, "Moving"), one step: its value
/// written on the input `to`, of the arm `arm` for a `yield`, which replaces its wire, its comments with it, then the named
/// constant deleted.
fn put_back_batch(file: &str, constant: &str, to: &str, arm: Option<&str>, value: &str) -> Value {
    let set = insert::with_arm(json!({ "file": file, "to": to, "value": value, "replace": true, "comments_of": constant }), arm);
    let commands = json!([
        { "id": "input.set_constant", "params": set },
        { "id": "node.delete", "params": { "file": file, "nodes": [constant] } },
    ]);
    json!({ "commands": commands, "label": en!("Put constant back") })
}

/// The parameters of `input.clear_constant` on `to`, of the arm `arm` for a `yield`.
fn clear_params(file: &str, to: &str, arm: Option<String>) -> Value {
    insert::with_arm(json!({ "file": file, "to": to }), arm.as_deref())
}

/// The command of a field in place (notation 2.6, commands.md 6.7).
fn field_command(file: &str, kind: labcraft_editor::FieldKind, text: &str, accept_mismatch: bool) -> (&'static str, Value) {
    use labcraft_editor::FieldKind;
    match kind {
        FieldKind::Rename { value } => ("value.rename", json!({ "file": file, "value": value, "name": text })),
        FieldKind::Label { line } => ("node.set_label", json!({ "file": file, "line": line, "label": text })),
        // An empty field clears the constant (notation 2.6): a number, since a text emptied is the text `""` (#778).
        FieldKind::Constant { to, arm, .. } if text.is_empty() => ("input.clear_constant", clear_params(file, &to, arm)),
        FieldKind::Constant { to, arm, .. } => {
            let set = json!({ "file": file, "to": to, "value": text, "replace": true, "accept_mismatch": accept_mismatch });
            ("input.set_constant", insert::with_arm(set, arm.as_deref()))
        }
        // An element of an enlarged array too, and one added by its `+`, one step (notation 2.7, "Size").
        FieldKind::Element { to } => {
            ("input.set_constant", json!({ "file": file, "to": to, "value": text, "replace": true, "accept_mismatch": accept_mismatch }))
        }
        FieldKind::AddElement { array, place } => {
            let set = json!({ "file": file, "to": format!("{array}.{place}"), "value": text, "replace": true, "accept_mismatch": accept_mismatch });
            let commands = json!([
                { "id": "input.add_value", "params": { "file": file, "to": array } },
                { "id": "input.set_constant", "params": set },
            ]);
            ("commands.batch", json!({ "commands": commands, "label": en!("Add element") }))
        }
        // The value of a named constant: its type is not judged (#380).
        FieldKind::NamedConstant { constant } => ("constant.set", json!({ "file": file, "constant": constant, "value": text })),
        // The field gives the template quoted, a quote typed one of the text (spec 14.1, `labcraft_editor::quoted`).
        FieldKind::Template { node } => ("node.set_template", json!({ "file": file, "node": node, "template": text })),
        // The parts of a structure (notation 2.6).
        FieldKind::AddArm { structure } => ("structure.add_arm", json!({ "file": file, "structure": structure, "patterns": text })),
        FieldKind::Patterns { structure, arm } => {
            ("structure.set_patterns", json!({ "file": file, "structure": structure, "arm": arm, "patterns": text }))
        }
        FieldKind::AddCarry { structure } => ("structure.add_carry", carry_params(file, &structure, text)),
        // The signature (notation 2.4).
        FieldKind::TerminalName { terminal } => ("signature.rename", json!({ "file": file, "terminal": terminal, "name": text })),
        // An empty field, or "Make required" of the menu of the input (#792), makes the input required.
        FieldKind::TerminalDefault { terminal } => {
            let default = if text.is_empty() { Value::Null } else { json!(text) };
            ("signature.set_default", json!({ "file": file, "terminal": terminal, "default": default }))
        }
        FieldKind::AddTerminal { input } => ("signature.add", terminal_params(file, input, text)),
        FieldKind::FunctionName => ("function.rename", json!({ "file": file, "name": text })),
        FieldKind::Extract { nodes } => ("function.extract", json!({ "file": file, "nodes": nodes, "name": text })),
    }
}

/// `name: type` or `name: type = default` as `signature.add` takes them; without `: type`, the command says what is
/// missing.
pub(crate) fn terminal_params(file: &str, input: bool, text: &str) -> Value {
    let (head, default) = match text.split_once('=') {
        Some((head, default)) => (head.trim(), Some(default.trim()).filter(|default| !default.is_empty())),
        None => (text.trim(), None),
    };
    let (name, ty) = match head.split_once(':') {
        Some((name, ty)) => (name.trim(), Some(ty.trim()).filter(|ty| !ty.is_empty())),
        None => (head, None),
    };
    let side = if input { "input" } else { "output" };
    let mut params = json!({ "file": file, "terminal": format!("{side} {name}") });
    if let Some(object) = params.as_object_mut() {
        if let Some(ty) = ty {
            object.insert("type".to_owned(), json!(ty));
        }
        if let Some(default) = default {
            object.insert("default".to_owned(), json!(default));
        }
    }
    params
}

/// `name = initial`, `name: type = initial` or `name: type` as `structure.add_carry` takes them: a hole, or nothing after
/// `=`, starts the carry from a hole.
fn carry_params(file: &str, structure: &str, text: &str) -> Value {
    let (head, initial) = match text.split_once('=') {
        Some((head, initial)) => (head.trim(), Some(initial.trim()).filter(|initial| !initial.is_empty() && *initial != "?")),
        None => (text.trim(), None),
    };
    let (name, ty) = match head.split_once(':') {
        Some((name, ty)) => (name.trim(), Some(ty.trim()).filter(|ty| !ty.is_empty())),
        None => (head, None),
    };
    let mut params = json!({ "file": file, "structure": structure, "name": name });
    if let Some(object) = params.as_object_mut() {
        if let Some(initial) = initial {
            object.insert("initial".to_owned(), json!(initial));
        }
        if let Some(ty) = ty {
            object.insert("type".to_owned(), json!(ty));
        }
    }
    params
}

/// The field of a function whose file the window no longer knows: refused at once, so that it does not wait.
fn drawn_canvas_refused(ide: &mut Ide, function: &str) {
    if let Some(drawn) = ide.drawn.get_mut(function) {
        drawn.canvas.field_refused(says!("this function has no file now: write it again once the project is read"));
    }
}

/// The editing commands whose results the window follows (`Ide::edits`).
const EDITS: &[&str] = &[
    "function.rename",
    "node.move",
    "node.place",
    "node.reframe",
    "node.set_view",
    "layout.arrange",
    "frame.resize",
    "terminal.move",
    "function.set_doc",
    "signature.add",
    "signature.remove",
    "signature.rename",
    "signature.set_type",
    "signature.update_readers",
    "signature.set_default",
    "signature.set_doc",
    "value.rename",
    "block.set_terminal",
    "block.set_size",
    "block.set_band",
    "block.set_color",
    "block.set_fill",
    "block.set_stroke",
    "block.reset",
];

/// The kinds of file that open in a tab (ide.md 3; #364): a function, with the views of the session for it, a type, with its
/// form and its text, and the manifest of a library, with its page and its text; each view with its icon.
fn kinds() -> Kinds<ViewKind> {
    let view = |id: &ViewKind| {
        let icon = match id {
            ViewKind::Diagram => Icon::Diagram,
            ViewKind::Text => Icon::Text,
            ViewKind::Block => Icon::Block,
            ViewKind::Panel => Icon::Panel,
            ViewKind::Type => Icon::Table,
            ViewKind::Page => Icon::Folder,
        };
        kinds::View { id: *id, icon }
    };
    let mut kinds = Kinds::new();
    kinds.add("lcf", views_of(&Opened::Function(String::new())).iter().map(view).collect());
    kinds.add("lct", views_of(&Opened::Type(String::new())).iter().map(view).collect());
    kinds.add("toml", views_of(&Opened::Library(String::new())).iter().map(view).collect());
    kinds
}

/// The file that the block of a call is drawn in, for `Palette` and the help beside `function`: its own when the check read it,
/// not that of a drawing kept nor of a shipped function, else another file of the project.
fn drawn_in<'a>(view: &'a Published, function: Option<&str>) -> Option<&'a str> {
    let kept = function.and_then(|function| view.window_of(function)).is_some_and(|shown| shown.kept);
    let own = function.filter(|_| !kept).and_then(|function| view.functions.iter().find(|listed| listed.function == function));
    own.or_else(|| view.functions.iter().find(|listed| listed.drawable)).map(|listed| listed.file.as_str())
}

/// The file of a function, as the session lists it.
fn file_of(view: &Published, function: &str) -> Option<String> {
    view.functions.iter().find(|listed| listed.function == function).map(|listed| listed.file.clone())
}

/// The file of a function of the folder and its SHA-256, as the session last checked it.
fn file_checked(view: &Published, function: &str) -> Option<(String, Option<String>)> {
    view.functions.iter().find(|listed| listed.function == function).map(|listed| (listed.file.clone(), listed.sha.clone()))
}

/// The texts typed in a view `Text` that do not parse, which `Problems` lists.
fn unparsed(texts: &HashMap<String, text::Editing>) -> Vec<problems::Unparsed<'_>> {
    texts.values().filter_map(|editing| editing.unparsed().map(|(message, line)| problems::Unparsed { file: &editing.file, message, line })).collect()
}

/// The file of a `commands.batch` whose commands all edit the panel of one file (`panel.*`), as the view `Panel` and its
/// `Inspector` send them: the panel is the file now, even while the drawing is kept (ide.md 3, #611).
fn panel_batch_file(id: &str, params: &Map<String, Value>) -> Option<String> {
    if id != "commands.batch" {
        return None;
    }
    let commands = params.get("commands")?.as_array()?;
    let mut files = commands.iter().map(|command| {
        let panel = command.get("id").and_then(Value::as_str).is_some_and(|id| id.starts_with("panel."));
        command.get("params").and_then(|params| params.get("file")).and_then(Value::as_str).filter(|_| panel)
    });
    let first = files.next()??;
    files.all(|file| file == Some(first)).then(|| first.to_owned())
}

/// Back or Forward, by the button of the side of the mouse pressed (ide.md 3): not in a page, where the browser goes to
/// another page with it.
fn mouse_jump(ctx: &egui::Context) -> Option<&'static str> {
    if cfg!(target_arch = "wasm32") {
        return None;
    }
    ctx.input(|input| {
        let pressed = |button| input.pointer.button_pressed(button);
        if pressed(egui::PointerButton::Extra1) { Some(keys::BACK) } else { pressed(egui::PointerButton::Extra2).then_some(keys::FORWARD) }
    })
}

/// Its parameters, the tab in preview or not (ide.md 3).
fn show_params(tab: &Opened, preview: bool) -> Value {
    let mut params = tab.params();
    if preview && let Some(object) = params.as_object_mut() {
        object.insert("preview".to_owned(), Value::Bool(true));
    }
    params
}

/// The error of a file that keeps its function from being drawn, the first in the order of `Problems`; the first error of the file when
/// none of them does.
fn stopping_error<'a>(view: &'a Published, file: Option<&str>) -> Option<&'a labcraft_types::Diagnostic> {
    let file = file?;
    let diagnostics = view.report.as_ref().map_or(&[][..], |report| report.diagnostics());
    let errors = || diagnostics.iter().filter(|diagnostic| diagnostic.file == file && diagnostic.severity() == labcraft_types::Severity::Error);
    errors().find(|error| error.code().keeps_from_drawing()).or_else(|| errors().next())
}

/// What the window says of a diagram whose text does not parse (commands.md 9.1).
fn text_locked() -> Said {
    says!("The text does not read: fix it in the view {text}", text = says!("Text"))
}
/// The line over a function of a shipped library (ide.md 3 and 4).
const SHIPPED_READ_ONLY: &str = en!("A function of a shipped library: read only");
/// The same, for a library of `dependencies`.
const LINKED_READ_ONLY: &str = en!("A function of a library of another folder: read only");

/// Why nothing of `function` is edited, when it is of a library that the project only reads.
fn of_a_library(view: &Published, function: &str) -> Option<&'static str> {
    Some(match view.read_only(function)? {
        ReadOnlyKind::Shipped => SHIPPED_READ_ONLY,
        ReadOnlyKind::Linked => LINKED_READ_ONLY,
    })
}

/// The height of the band over a canvas.
const BAND: f32 = 30.0;

/// A canvas narrower than this gives the band a second row, for its buttons: on one row they would leave no room for the error
/// *(proposed)*.
const ONE_ROW: f32 = 900.0;

/// How high that band is on a canvas of this width.
fn band_height(width: f32) -> f32 {
    if width < ONE_ROW { 2.0 * BAND } else { BAND }
}

/// What the band says of an input that the body reads as what it is not, `element` when that is an element (ide.md 3).
fn misread_says(input: &str, element: bool) -> String {
    if element { tf!("`{input}` is an element, and is read as a value", input) } else { tf!("`{input}` is a value, and is read with ui.get", input) }
}

/// The band across the top of the canvas of a function that no longer draws, over its drawing kept, or whose body reads an input as what it
/// is not (ide.md 3): tinted with the colour of errors, it says `says`, names the error that stops the drawing, if one does, and ends with
/// the ways out: "Undo", of the step `undo`, the button that finishes the change of kind of an input when its readers do not read it as it
/// is, and "Show in Problems". What was clicked.
fn canvas_band(
    ui: &mut egui::Ui,
    canvas: egui::Rect,
    (says, error): (&str, Option<&labcraft_types::Diagnostic>),
    undo: Option<&Said>,
    listed: Option<&labcraft_engine::view::Listed>,
    theme: Theme,
) -> Option<panels::Asked> {
    let band = egui::Rect::from_min_size(canvas.min, egui::vec2(canvas.width(), band_height(canvas.width())));
    let one_row = band.height() <= BAND;
    // The canvas under it can be live: what is done on the band is not done on it.
    ui.interact(band, ui.scope_id().with("canvas band"), egui::Sense::click_and_drag());
    let colour = ui.visuals().error_fg_color;
    let painter = ui.painter_at(band);
    painter.rect_filled(band, 0.0, theme.color("canvas.fill"));
    painter.rect_filled(band, 0.0, colour.gamma_multiply(0.16));
    painter.hline(band.x_range(), band.bottom() - 0.5, egui::Stroke::new(1.0, colour));
    // A warning sign, painted: the fonts of the window may have no glyph for it.
    let centre = egui::pos2(band.left() + 20.0, band.top() + BAND / 2.0);
    let corners = vec![centre + egui::vec2(0.0, -7.0), centre + egui::vec2(8.0, 6.0), centre + egui::vec2(-8.0, 6.0)];
    painter.add(egui::Shape::convex_polygon(corners, colour, egui::Stroke::NONE));
    painter.text(centre + egui::vec2(0.0, 1.5), egui::Align2::CENTER_CENTER, "!", FontId::proportional(10.0), theme.color("canvas.fill"));
    let row = |top: f32| egui::Rect::from_min_max(egui::pos2(band.left() + 34.0, top), egui::pos2(band.right() - 12.0, top + BAND));
    let text = |ui: &mut egui::Ui| {
        ui.label(RichText::new(says).color(colour).strong());
        if let Some(error) = error {
            // The message first: the band may cut what comes after it.
            let at = error.span.map(|span| format!("  {}:{}", span.start.line, span.start.column)).unwrap_or_default();
            let said = format!("{}  ·  {}{at}", error.message, error.code().as_str());
            ui.add_space(12.0);
            ui.add(egui::Label::new(RichText::new(said).monospace()).truncate());
        }
    };
    let left_to_right = egui::Layout::left_to_right(egui::Align::Center);
    if !one_row {
        ui.scope_builder(egui::UiBuilder::new().max_rect(row(band.top())).layout(left_to_right), text);
    }
    let mut asked = None;
    ui.scope_builder(egui::UiBuilder::new().max_rect(row(band.bottom() - BAND)).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
        ui.set_clip_rect(band.intersect(ui.clip_rect()));
        let show = RichText::new(tf!("Show in {problems} ›", problems = tl!("Problems"))).color(colour).strong();
        let show = egui::Label::new(show).sense(egui::Sense::click());
        if ui.add(show).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            asked = Some(panels::Asked::Reveal(Pane::Problems));
        }
        ui.add_space(8.0);
        if let Some((file, (input, element))) = listed.and_then(|listed| Some((&listed.file, listed.misread.as_ref()?))) {
            let (name, says) = if *element {
                (
                    tl!("Read it with ui.get"),
                    tf!("Add one node that reads the element `{input}`, and wire to it what read `{input}` as a value", input),
                )
            } else {
                (tl!("Read it without ui.get"), tf!("Take out the nodes `ui.get({input})`, and wire what read them to `{input}`, a value", input))
            };
            if ui.button(name).on_hover_text(says).clicked() {
                let params = json!({ "file": file, "terminal": format!("input {input}") });
                asked = Some(panels::Asked::Command("signature.update_readers".to_owned(), params));
            }
        }
        let back = ui.add_enabled(undo.is_some(), egui::Button::new(table::name("history.undo")));
        if back.on_hover_text(undo.map(|step| tf!("Undo: {step}", step)).unwrap_or_default()).clicked() {
            asked = Some(panels::Asked::Command("history.undo".to_owned(), json!({})));
        }
        if one_row {
            ui.add_space(8.0);
            ui.with_layout(left_to_right, text);
        }
    });
    asked
}

/// The nodes named by their line that a command gave a label, from its result: each `@N` and its label (commands.md 9.3,
/// `renamed`), in the result itself or in each command of a batch.
fn renamed_nodes(result: &Value) -> Vec<(String, String)> {
    let lists = std::iter::once(result.get("renamed"))
        .chain(result.get("commands").and_then(Value::as_array).into_iter().flatten().map(|command| command.get("renamed")));
    lists
        .flatten()
        .filter_map(Value::as_array)
        .flatten()
        .filter_map(|renamed| Some((renamed.get("from")?.as_str()?.to_owned(), renamed.get("to")?.as_str()?.to_owned())))
        .filter(|(from, _)| from.starts_with('@'))
        .collect()
}

/// What a command of a field renames, as a selection names it: a value or a label (`value.rename`), or a terminal of the
/// frame (`signature.rename`). `param` gives a parameter of the command.
fn renames<'a>(id: &str, param: impl Fn(&str) -> Option<&'a Value>) -> Option<String> {
    let key = match id {
        "value.rename" => "value",
        "signature.rename" => "terminal",
        _ => return None,
    };
    param(key)?.as_str().map(str::to_owned)
}

/// The names that the result of a command changed, each with the new one: [`renamed_nodes`], and `from`, which the command
/// renamed ([`renames`]).
fn renamed_by(result: &Value, from: Option<&String>) -> Vec<(String, String)> {
    let names = result.get("names");
    let to = ["value", "node", "terminal"].iter().find_map(|key| names?.get(key)?.as_str());
    let own = from.zip(to).map(|(from, to)| (from.clone(), to.to_owned()));
    renamed_nodes(result).into_iter().chain(own).collect()
}

/// A selected line-named node (`@N`) captured before a rename, with its stable drawing key.
struct LineNode {
    name: String,
    key: String,
}

/// What is left to do once an editing command is done.
enum Then {
    /// The call goes among the recent insertions (notation 2.6).
    Remember(String),
    /// A constant of the palette was added: its field or its list opens.
    OpenConstant(ConstantKind),
    /// A structure was added.
    AddStructure,
    /// The status bar says that this label went with the line of its constant.
    SayLabelGone(String),
}

/// A renamed line-named node waiting for the redrawn diagram so it can be re-selected by its updated key.
struct PendingReselect {
    function: String,
    old_name: String,
    old_key: String,
    new_key: String,
}

/// The line-named node (`@N`) selected in `function` whose designation is `from`, with its stable key in the drawing before
/// the rename. When several arms share a value name, the node is selected as `@N` and its key ends in `/{from}`; `keep_lines`
/// drops `@N` once the key changes to `/{to}`, so the rename restores the selection from the new key.
fn line_node_for_rename(view: &Published, function: &str, from: &str) -> Option<LineNode> {
    let window = view.window_of(function)?;
    if window.selection.function != function || !window.selection.wires.is_empty() || !window.selection.terminals.is_empty() {
        return None;
    }
    let [node] = window.selection.nodes.as_slice() else { return None };
    if !node.starts_with('@') {
        return None;
    }
    let placed = window.drawing.as_deref()?.placed.iter().find(|placed| placed.name == *node)?;
    let last = placed.key.rsplit('/').next().unwrap_or(&placed.key);
    (last == from).then(|| LineNode { name: node.clone(), key: placed.key.clone() })
}

/// The stable key of a node whose final designation segment was renamed to `to`.
fn renamed_key(old_key: &str, to: &str) -> String {
    match old_key.rsplit_once('/') {
        Some((prefix, _)) => format!("{prefix}/{to}"),
        None => to.to_owned(),
    }
}

/// Whether the name of a wire (`raw -> out.volts`) holds `name`, that of a value or of a terminal (`input gain`).
fn wire_names(wire: &str, name: &str) -> bool {
    let name = name.split_once(' ').map_or(name, |(_, name)| name);
    wire.split(|letter: char| !(letter.is_alphanumeric() || letter == '_')).any(|piece| piece == name)
}

/// What the canvas of a window shows without drawing again: its arms, its selection when it is of its function, and the
/// setting of the drag (notation 2.6).
fn canvas_shown(window: &WindowShown, settings: &Values) -> Shown {
    let selection = &window.selection;
    let selection = if window.function.as_deref() == Some(selection.function.as_str()) {
        Selection { nodes: selection.nodes.clone(), wires: selection.wires.clone(), terminals: selection.terminals.clone() }
    } else {
        Selection::default()
    };
    Shown {
        arms: window.arms.clone(),
        selection,
        drag_pans: settings.drag_pans,
        mark_fixed: settings.mark_fixed,
        replace_with_alt: settings.replace_with_alt,
        accept_mismatch: settings.accept_mismatch,
        branch_on_drag: settings.branch_on_drag,
        route_with_shift_alt: settings.route_with_shift_alt,
        into_wire: settings.into_wire,
        stay_between_frames: settings.stay_between_frames,
        scroll_bars_always: settings.scroll_bars_always,
        gesture_hints: settings.gesture_hints,
        right_click_menu: settings.right_click_menu,
        click_terminal: match settings.click_terminal {
            keyed::ClickTerminal::SelectThenWire => labcraft_editor::ClickTerminal::SelectThenWire,
            keyed::ClickTerminal::Wire => labcraft_editor::ClickTerminal::Wire,
            keyed::ClickTerminal::Select => labcraft_editor::ClickTerminal::Select,
        },
        // What the context menus read: the window gives it to the canvas that it shows (`Content::diagram`).
        ..Shown::default()
    }
}

/// The lines of the file that the selection of a window names (notation 2.5): those of its nodes, and for a wire the
/// line that gives its value and those that read it, or for branches of it alone those that read them.
fn selected_lines(window: &WindowShown) -> std::collections::BTreeSet<u32> {
    let mut lines = std::collections::BTreeSet::new();
    let (Some(drawing), Some(function)) = (&window.drawing, &window.function) else { return lines };
    let selection = &window.selection;
    if selection.function != *function {
        return lines;
    }
    let lines_of: std::collections::HashMap<&str, u32> = drawing.placed.iter().map(|placed| (placed.key.as_str(), placed.line)).collect();
    let line_of_key = |key: &str| lines_of.get(key).copied();
    for name in &selection.nodes {
        lines.extend(drawing.placed.iter().filter(|placed| placed.name == *name).map(|placed| placed.line));
    }
    let wires: std::collections::HashSet<&labcraft_types::WireName> = selection.wires.iter().collect();
    for wire in drawing.groups.iter().filter_map(|group| group.wire.as_ref()) {
        match wire.taken(|name| wires.contains(name)) {
            labcraft_diagram::Taken::Nothing => {}
            labcraft_diagram::Taken::Whole => {
                lines.extend(wire.from_node.as_deref().and_then(line_of_key));
                lines.extend(wire.to_nodes.iter().filter_map(|key| line_of_key(key)));
            }
            // Branches alone: the lines that read them; for one that reaches no node, whose reader the drawing gives no line,
            // the line that gives the value.
            labcraft_diagram::Taken::Branches(readers) => {
                lines.extend(wire.nodes_of(&readers).filter_map(line_of_key));
                if wire.nodes_of(&readers).count() < readers.len() {
                    lines.extend(wire.from_node.as_deref().and_then(line_of_key));
                }
            }
        }
    }
    lines.remove(&0);
    lines
}

/// A selection without the names by their line (`@N`, commands.md 9.2) and the wires into them.
fn without_lines(selection: &Selection) -> Selection {
    Selection {
        nodes: selection.nodes.iter().filter(|name| !name.starts_with('@')).cloned().collect(),
        wires: selection.wires.iter().filter(|name| !name.wire.contains('@')).cloned().collect(),
        terminals: selection.terminals.clone(),
    }
}

/// What a `panel.*` command of a gesture is, for its reply.
#[derive(Clone, Debug, PartialEq, Eq)]
enum PanelAsked {
    /// `panel.add`: the field of the name of the element opens.
    Added,
    /// An entry of a menu, "Add to the front panel" or "Make an input of the function": what the status bar says once it is done.
    Said(Said),
    /// `panel.rename` of the field of a name: refused, the field opens again with the text typed.
    Renamed { element: String, text: String },
    /// Any other: a refusal is said.
    Other,
}

/// The element that `panel.add` added, alone or last in a batch (commands.md 6.7, 9.9).
fn added_element(result: &Value) -> Option<String> {
    let named = |result: &Value| result.get("names").and_then(|names| names.get("element")).and_then(Value::as_str).map(str::to_owned);
    named(result).or_else(|| result.get("commands").and_then(Value::as_array).and_then(|commands| commands.iter().rev().find_map(named)))
}

/// The node that an insertion named, `names.node` of its `node.add` (commands.md 6.7): alone, or the first in a
/// `commands.batch`, under the name that the commands after it gave it (`renamed`, 9.3), as a wire to an output of the
/// function renames the value it binds (notation 2.4).
fn node_inserted(result: &Value) -> Option<String> {
    fn named(result: &Value) -> Option<&str> {
        result.get("names")?.get("node")?.as_str()
    }
    let commands = result.get("commands").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    let Some(at) = commands.iter().position(|command| named(command).is_some()) else { return named(result).map(str::to_owned) };
    let mut node = commands.get(at).and_then(named)?.to_owned();
    let renames = commands.iter().skip(at + 1).filter_map(|command| command.get("renamed")?.as_array()).flatten();
    for renamed in renames {
        if renamed.get("from").and_then(Value::as_str) == Some(node.as_str())
            && let Some(to) = renamed.get("to").and_then(Value::as_str)
        {
            to.clone_into(&mut node);
        }
    }
    Some(node)
}

/// The structure that a command made, `names.structure` of its `structure.surround`: alone, or the first in a `commands.batch`.
fn structure_made(result: &Value) -> Option<String> {
    let named = |result: &Value| Some(result.get("names")?.get("structure")?.as_str()?.to_owned());
    named(result).or_else(|| result.get("commands")?.as_array()?.iter().find_map(named))
}

/// The elements selected on the panel of `function`, as the session holds them (`view.select`).
fn panel_selected<'a>(view: &'a Published, function: &str) -> &'a [String] {
    view.window_of(function)
        .map(|window| &window.selection)
        .filter(|selection| selection.function == function)
        .map_or(&[], |selection| selection.elements.as_slice())
}

/// The parameters of `view.select` for a selection of the canvas of `function`.
fn select_params(function: &str, selection: &Selection) -> Value {
    json!({ "function": function, "nodes": selection.nodes, "wires": selection.wires, "terminals": selection.terminals })
}

/// The window that shows `tab` when it is detached, else that of the project.
fn window_of<'a>(view: &'a Published, tab: Option<&Opened>) -> &'a WindowShown {
    tab.and_then(|tab| view.detached.iter().find(|shown| shown.shows(tab))).unwrap_or(&view.main)
}

/// The hover of a command: its name, its key and its sentence.
fn hover_of(command: impl Into<CommandRef>, key: Option<&str>) -> Hover<'_> {
    let (name, says) = table::said(&command.into());
    Hover::new(name, key).says(says)
}

/// The hover of `Dock`: what it does, or why it is greyed.
fn dock_hover(view: &Published) -> Hover<'static> {
    let hover = hover_of("view.dock", None);
    if view.in_windows { hover.says(kit_i18n::text(catalog::DOCKED_BY_THE_MODE)) } else { hover }
}

/// The hover of `Run`: its key and what it does, or why it cannot run.
fn run_hover<'a>(no_run: Option<&'a str>, key: Option<&'a str>) -> Hover<'a> {
    match no_run {
        None => hover_of(keys::RUN, key),
        Some(why) => hover_of(keys::RUN, None).says(why),
    }
}

/// The button `Run`, named `name`, on a toolbar or in the operator window: greyed when no run can start, with a mark in
/// `invalid` for an error of the program, where a click leads.
fn run_tool<'a, T>(
    name: &'a str,
    live: bool,
    can_run: &Result<(), NoRun>,
    invalid: egui::Color32,
    hover: Hover<'a>,
    does: T,
) -> toolbar::Tool<'a, T> {
    let tool = toolbar::Tool::new(Icon::Run, hover, does).named(name);
    match can_run {
        Err(NoRun::Error(_)) if live => tool.look(Look::Marked(invalid)),
        _ => tool.enabled(live && can_run.is_ok()),
    }
}

/// The actions of the start page (ide.md 10): what opens a project, then the others, small.
struct StartActions {
    main: Vec<palette::Entry>,
    more: Vec<palette::Entry>,
}

/// `Connect an AI agent` where the window shows something of AI.
fn start_actions(keymap: &Keymap, agents: bool, in_memory: bool) -> StartActions {
    let key = |id: &str| keys::key_of(keymap, &CommandRef::new(id));
    let entry = |id: &str| palette::Entry { key: key(id), ..palette::Entry::new(id, table::name(id)) };
    let more = agents.then_some(keys::CONNECT_AGENT).into_iter().chain([keys::SETTINGS]);
    let main = ["project.new", "project.open"].into_iter().chain(in_memory.then_some(keys::OPEN_ZIP));
    StartActions { main: main.map(entry).collect(), more: more.map(entry).collect() }
}

/// A file that `Project` asked to delete.
struct Deleting {
    file: String,
    reply: Reply,
    /// Deleted, when the folder had been checked this many times: its line stays until the next check.
    done: Option<u64>,
}

/// Where a definition takes the view (decision of the owner, 2026-11-21).
enum Going {
    /// A place of the text shown.
    Here(kit_text::lsp_types::Position),
    /// Another function of the project: its tab.
    Function(String),
    /// A type of the project: its tab, in the view `Text`.
    Type { file: String },
}

fn going(view: &Published, from: &str, found: kit_text::lsp_types::GotoDefinitionResponse) -> Option<Going> {
    use kit_text::lsp_types::GotoDefinitionResponse;
    let (uri, at) = match found {
        GotoDefinitionResponse::Scalar(location) => (location.uri, location.range.start),
        GotoDefinitionResponse::Array(locations) => locations.into_iter().next().map(|location| (location.uri, location.range.start))?,
        GotoDefinitionResponse::Link(links) => links.into_iter().next().map(|link| (link.target_uri, link.target_selection_range.start))?,
    };
    let file = service::path_of(&uri)?;
    if file == from {
        return Some(Going::Here(at));
    }
    if let Some(listed) = view.functions.iter().find(|listed| listed.file == file) {
        return Some(Going::Function(listed.function.clone()));
    }
    view.types.iter().find(|listed| listed.file == file).map(|listed| Going::Type { file: listed.file.clone() })
}

/// The function of the `.lcf` file at `file`, from the root of the project, its folders joined by `/`, named as the
/// project names it (cli.md 7: `dmm_driver/measure.lcf` is `dmm_driver.measure`); none for another file.
pub fn function_of_file(file: &str) -> Option<String> {
    let name = file.strip_suffix(".lcf")?;
    (!name.is_empty() && name.split('/').all(|part| !part.is_empty())).then(|| name.replace('/', "."))
}

/// What the dock draws in each pane, and what the windows of the system asked for while it drew them.
struct Content<'a> {
    ide: &'a mut Ide,
    host: &'a dyn Host,
    view: &'a Arc<Published>,
    start: &'a StartList,
    /// The entries of the command palette, when it is open.
    entries: &'a [palette::Entry],
    /// The areas, as the dock draws them at this frame.
    zones: areas::Zones,
    asked: Vec<panels::Asked>,
    chosen: Option<start::Chosen>,
    /// The keys of a window of the system, run once the dock is drawn, and what its palette chose.
    commands: Vec<CommandRef>,
    palette_chosen: Option<Chosen>,
    /// The pane that has the keyboard at this frame; none while no pane is drawn.
    keyed: Option<Option<Pane>>,
    /// The panels that the dock drew with a strip of tabs, each with the pane it shows. A floating one, on a layer of its own, is
    /// not among them.
    with_tabs: Vec<(Pane, egui::Rect)>,
}

/// What takes the keyboard in a view, when it is given to its tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeysAt {
    /// The view has no widget that takes the keys as a whole.
    Nowhere,
    /// What it shows is still to come.
    Later,
    /// Its canvas, its panel, its text or a line of its form.
    View(egui::Id),
}

impl KeysAt {
    /// Of a view that shows nothing yet: its drawing comes, but for a function that does not draw.
    fn awaited(coming: bool) -> KeysAt {
        if coming { KeysAt::Later } else { KeysAt::Nowhere }
    }
}

/// The view that a command on a name or on a call acts on ([`Ide::last_view`]).
enum LastView {
    /// The view `Text` of this file.
    Text(String),
    /// The canvas of this function; none when no canvas shows.
    Canvas(Option<String>),
}

/// What `Go to definition` does ([`Ide::definition`]).
enum Definition {
    /// The function of the call selected shows.
    Opens(panels::Asked),
    /// The view `Text` of this file goes where the name at its cursor is defined.
    InText(String),
}

/// The margin around the buttons of the toolbar of a tab: 4 seen on every side. The line of the dock covers the first
/// pixel of a tab at its sides, so it is 5 there.
const TOOLBAR_MARGIN: egui::Margin = egui::Margin::symmetric(5, 4);

/// The margin around the `Inspector` and the help under it, which goes down to the edge of their panel.
const INSPECTOR_MARGIN: egui::Margin = egui::Margin { left: 10, right: 10, top: 8, bottom: 0 };

/// What the elements of a panel with the values of a run were merged from: the run, the answers of `run.panel` taken of it,
/// and the drawing, held so that its address is never that of another.
type MergedFrom = (String, u64, Arc<labcraft_diagram::Drawing>);

/// Whether `function` reads its panel while it runs, as `check` found it: on the simulated clock, its controls cannot be
/// operated while it goes, and the toggle of the clock says so (ide.md 3, #578).
fn reads_live(view: &Published, function: &str) -> bool {
    view.functions.iter().any(|listed| listed.function == function && listed.live)
}

/// Why the operator window cannot open on `function` from its toolbar, when it cannot: no run starts at a function of a shipped
/// library, and one without a panel has nothing to show an operator (ide.md 3).
fn no_operator_window(view: &Published, function: &str) -> Option<&'static str> {
    if let Some(why) = of_a_library(view, function) {
        return Some(why);
    }
    let panel = view.functions.iter().any(|listed| listed.function == function && listed.panel);
    (!panel).then_some(en!("This function has no panel to show"))
}

/// The row of the toolbar of a tab, over the whole width of the tab: a margin around its buttons, and the line under it.
/// What follows starts at that line, with no space between: a canvas keeps the whole of its tab. What has no room is in the menu "…" of
/// the row; a tab with no room for that button either cuts it, and what follows is no wider for it (#1300). With what it asks, the
/// widget of the view shown.
fn toolbar_row(
    ui: &mut egui::Ui,
    views: &[toolbar::Tool<'_, panels::Asked>],
    groups: &[Vec<toolbar::Tool<'_, panels::Asked>>],
) -> (Option<panels::Asked>, Option<egui::Id>) {
    let gap = std::mem::take(&mut ui.spacing_mut().item_spacing.y);
    let room = ui.available_rect_before_wrap();
    let mut row = ui.new_child(egui::UiBuilder::new().max_rect(room));
    let shown = egui::Frame::new().inner_margin(TOOLBAR_MARGIN).show(&mut row, |ui| {
        ui.spacing_mut().item_spacing.y = gap;
        ui.horizontal(|ui| toolbar::show(ui, views, groups)).inner
    });
    ui.advance_cursor_after_rect(row.min_rect().intersect(egui::Rect::everything_left_of(room.right())));
    ui.add(egui::Separator::default().spacing(1.0));
    ui.spacing_mut().item_spacing.y = gap;
    (shown.inner.chosen, shown.inner.lit)
}

impl DockPanels<Pane> for Content<'_> {
    fn body(&mut self, pane: &Pane, ui: &mut egui::Ui, _: &mut BodyCx<'_>) {
        let strip = DockSizes::of_scope(ui).strip;
        let body = ui.max_rect();
        self.ide.areas.drew(pane, body, strip);
        let whole = egui::Rect::from_min_max(body.min - egui::vec2(0.0, strip), body.max);
        if matches!(pane, Pane::Run | Pane::Console | Pane::Problems) {
            self.ide.followers.push(whole);
        }
        if !pane::is_floating(self.ide.workspace.layout(), pane) {
            self.with_tabs.push((pane.clone(), whole));
        }
        self.body_with_margin(ui, pane);
    }

    /// The empty centre has no strip of tabs: what it says takes its whole group. Nor has the left or the right area: its
    /// icons are on the bar, and the view that it shows has a header.
    fn group_view(&mut self, panels: &[Pane], active: usize, ui: &mut egui::Ui, at: GroupAt, _: &mut BodyCx<'_>) -> Option<f32> {
        let view = panels.get(active).or(panels.first())?;
        let area = self.zones.area_of(view).filter(|area| *area != areas::Area::Bottom);
        if area.is_none() && *view != Pane::Centre {
            return None;
        }
        if let GroupAt::Show(_) = at {
            self.ide.areas.drew(view, ui.max_rect(), 0.0);
            if let Some(area) = area {
                let published = self.view;
                let makes = *view == Pane::Project && published.folder.is_some();
                let own = if makes { bars::of_project(self.ide.target(published).tab().is_some()) } else { Vec::new() };
                let keyed = self.ide.keyboard.as_ref() == Some(view);
                let reads_folders = self.ide.reads_folders();
                let (tree, new) = (&self.ide.project_tree, &mut self.ide.new_function);
                let mut adds = None;
                let mut rows = |ui: &mut egui::Ui| {
                    project::new_menu(ui, &tree.folder(), new);
                    adds = adds.take().or(project::add_entry(ui, reads_folders));
                };
                let add = makes.then_some(kit_shell::panel_header::Add { hover: tl!("New function, type or library"), rows: &mut rows });
                let body = bars::header(ui, view, area, &self.ide.areas, bars::Head { keyed, add, own }, &mut self.commands);
                self.asked.extend(adds);
                let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(body));
                inside.shrink_clip_rect(body);
                self.body_with_margin(&mut inside, view);
            } else {
                self.asked.extend(centre::show(ui, &self.ide.keymap).map(panels::Asked::Window));
            }
        }
        Some(centre::HEIGHT)
    }

    /// The dock's own rows on the place of a pane: a view stays in the areas, and the window has its own `Open in a window` and
    /// `Dock` for the tab of a file (ide.md 2).
    fn show_dock_menu_command(&self, _: &Pane, command: DockCommands) -> bool {
        !matches!(command, DockCommands::FloatPanel | DockCommands::DockPanel | DockCommands::FloatGroup | DockCommands::MovePanelTo)
    }

    /// The menu of a tab of a function or of a type: detach or dock it, close it (decision of the owner, 2026-11-16). That of
    /// a view: move it to another area.
    fn panel_rows(&mut self, pane: &Pane) -> Vec<PanelRow> {
        if let Some((name, area)) = pane.panel_name().zip(self.zones.area_of(pane)) {
            let (moves, fold) = bars::menu_of(name, area, &self.ide.areas);
            let moves = moves.into_iter().map(|(_, command)| PanelRow::Command(command)).collect();
            return std::iter::once(PanelRow::Submenu(tl!("Move to").into(), moves)).chain(fold.map(PanelRow::Command)).collect();
        }
        let Some(tab) = pane.tab() else { return Vec::new() };
        let detached = self.view.is_tab_detached(&tab);
        let place = if detached { "view.dock" } else { "view.detach" };
        let mut rows = vec![PanelRow::Command(CommandRef::with_params("view.close_function", tab.params()))];
        // None is docked while every function has its window (ide.md 9).
        if !(detached && self.view.in_windows) {
            rows.insert(0, PanelRow::Command(CommandRef::with_params(place, tab.params())));
        }
        // The tabs of the detached windows are not among those the others close (ide.md 3).
        if !detached {
            rows.extend([
                PanelRow::Command(CommandRef::with_params("view.close_others", tab.params())),
                PanelRow::Command(CommandRef::with_params("view.close_to_the_right", tab.params())),
                PanelRow::Command(CommandRef::new("view.close_all")),
            ]);
        }
        rows.extend(search::Sought::of_tab(&tab).map(|sought| PanelRow::Command(CommandRef::with_params(keys::USES, sought.params()))));
        rows
    }
}

/// The moves that make `now` read as `asked`, each a tab and its place: one when a single tab moved, as a drag does.
fn moves(now: &[Opened], asked: &[Opened]) -> Vec<(Opened, usize)> {
    let single = asked.iter().enumerate().find(|(_, tab)| {
        let without = |order: &[Opened]| order.iter().filter(|other| other != tab).cloned().collect::<Vec<_>>();
        without(now) == without(asked)
    });
    if let Some((to, tab)) = single {
        return vec![(tab.clone(), to)];
    }
    let mut now = now.to_vec();
    let mut moves = Vec::new();
    for (to, tab) in asked.iter().enumerate() {
        if let Some(at) = now.iter().position(|open| open == tab)
            && at != to
        {
            let moved = now.remove(at);
            now.insert(to, moved);
            moves.push((tab.clone(), to));
        }
    }
    moves
}

/// The state of an entry of the menus.
fn item_state(enabled: bool, checked: Option<bool>) -> ItemState {
    ItemState::default().enabled(enabled).checked(checked)
}

/// The title of a pane: a tab in preview says it before the dot of an agent edit that was not shown (ide.md 3 and 8):
/// `station ◇` on its tab, and `station ◇ ●` beside the dot of an agent.
fn titled(name: &str, dot: bool, mark: &str) -> String {
    let title = format!("{name}{mark}");
    if dot { format!("{title} ●") } else { title }
}

/// A status bar, at the bottom of the window of `ui`: that of the window of the project, or of a detached one.
fn status_panel(
    ui: &mut egui::Ui,
    salt: impl std::hash::Hash + std::fmt::Debug,
    left: &[Segment],
    middle: &Middle,
    right: &[Segment],
) -> egui::InnerResponse<kit_shell::status::Answer> {
    let tokens = kit_shell::theme::Tokens::of(ui.ctx());
    egui::Panel::bottom(egui::IdSalt::new(salt))
        .frame(kit_shell::theme::bar_frame(&tokens).inner_margin(egui::Margin::symmetric(8, 3)))
        .show_separator_line(false)
        .show(ui, |ui| kit_shell::status::show(ui, left, middle, right))
}

/// `label` in the middle of the room left in `ui`, each of its lines centred. `Ui::centered_and_justified` and
/// `Ui::put` justify the lines too, which spreads the words apart once the text wraps (#1452).
fn centred(ui: &mut egui::Ui, label: egui::Label) {
    let middle = egui::Align::Center;
    let layout = egui::Layout::top_down(middle).with_main_align(middle).with_main_justify(true);
    ui.with_layout(layout, |ui| ui.add(label));
}

/// The mark of LabCraft: the filled icon of the logo (ATTRIBUTION.md), on the top bar and on the bar of a detached
/// window.
fn brand_mark() -> egui::ImageSource<'static> {
    egui::include_image!("../../../assets/brand/favicon.svg")
}

/// What the dock reads of each pane: its title and where it may go.
#[derive(Clone, Debug, Default, PartialEq, craft_ui_contract::contract::PlainData)]
struct Specs {
    /// Where the panes may go now.
    rules: areas::Rules,
    /// The panes in a floating window.
    floating: Vec<Pane>,
    /// The tabs an agent edited while they were not shown (ide.md 8).
    dots: Vec<Pane>,
    /// The lines in `Console`, which its tab counts.
    lines: usize,
    /// The tab that is a preview, replaced by the next one (ide.md 3).
    preview: Option<Pane>,
    /// The name of each library that has a tab: its manifest gives it, and its folder does not always.
    libraries: Vec<(Pane, String)>,
    /// The language of the titles.
    language: String,
}

impl Specs {
    fn of(ide: &Ide, view: &Published) -> Specs {
        let dots = ide.agent_view.dots.iter().map(|function| Pane::Function(function.clone())).collect();
        let layout = ide.workspace.layout();
        let lines = ide.console_of(ide.followed(view).function.as_deref()).lines.len();
        let (preview, language) = (view.preview.as_ref().map(Pane::of), format!("{:?}", kit_i18n::language()));
        let detached = view.detached.iter().filter_map(WindowShown::tab);
        let named = |tab: Opened| Some((Pane::of(&tab), view.library_of(tab.library_file()?)?.name.clone()));
        let libraries = view.opened.iter().cloned().chain(detached).filter_map(named).collect();
        Specs { rules: ide.areas.rules(layout), floating: pane::floating(layout), dots, lines, preview, libraries, language }
    }
}

impl PanelSpecs<Pane> for Specs {
    fn spec(&self, pane: &Pane) -> PanelSpec {
        let title = match pane {
            Pane::Console if self.lines > 0 => format!("{} ({})", pane.title(), self.lines),
            _ => {
                let name = self.libraries.iter().find(|(library, _)| library == pane).map_or_else(|| pane.title(), |(_, name)| name.clone());
                titled(&name, self.dots.contains(pane), if self.preview.as_ref() == Some(pane) { " ◇" } else { "" })
            }
        };
        PanelSpec::new(title).host_body()
    }

    fn permissions(&self, pane: &Pane) -> Permissions {
        self.rules.permissions(pane, self.floating.contains(pane))
    }
}

impl Content<'_> {
    /// What a pane shows, in the room that the dock or the header of its view leaves it.
    fn body_with_margin(&mut self, ui: &mut egui::Ui, pane: &Pane) {
        let floating = pane::is_floating(self.ide.workspace.layout(), pane);
        let ctx = ui.ctx().clone();
        let ((), stops) = craft_ui_contract::runtime::focus::stops_in(&ctx, || {
            // The panels have a margin; the tab of a function gives its canvas the whole of it.
            let margin = match pane {
                pane if pane.is_tab() && floating => return self.detached_body(ui, pane),
                pane if pane.is_tab() => return self.body_inside(ui, pane),
                // Its lines are lit from edge to edge.
                Pane::Project | Pane::Search => egui::Margin::symmetric(4, 6),
                Pane::Inspector => INSPECTOR_MARGIN,
                _ => egui::Margin::symmetric(10, 8),
            };
            // Of the colour that the panel has already: a list that scrolls fades to that of the frame it is in.
            let ground = kit_shell::theme::Tokens::of(ui.ctx()).chrome;
            egui::Frame::new().fill(ground).corner_radius(kit_shell::theme::RADIUS).inner_margin(margin).show(ui, |ui| self.body_inside(ui, pane));
        });
        if !floating {
            self.keyboard_of(ui, pane, stops.focused);
        }
    }

    /// Notes whether `pane`, just drawn in `ui`, has the keyboard, which a line under its header says (ide.md 2). The dock has
    /// such a line for its current group, but follows no widget of egui, and leaves the headers of the left and the right area
    /// to the window: the window draws the line of every area.
    fn keyboard_of(&mut self, ui: &egui::Ui, pane: &Pane, has_it: bool) {
        let keyed = self.keyed.get_or_insert(None);
        if has_it {
            *keyed = Some(pane.clone());
        }
        if self.ide.keyboard.as_ref() == Some(pane) {
            let room = ui.max_rect();
            let line = egui::Rect::from_min_size(room.min, egui::vec2(room.width(), 1.0));
            ui.painter().rect_filled(line, 0.0, kit_shell::theme::Tokens::of(ui.ctx()).accent);
        }
    }

    /// Gives the keyboard to the tab shown, or to a detached one, when Enter or a double click in `Project` opened it: to its view, or to the toggle
    /// of its view when nothing in the view takes the keys.
    fn give_keys(&mut self, ui: &egui::Ui, tab: &Opened, at: KeysAt, toggle: Option<egui::Id>) {
        if self.ide.keys_to.as_ref().is_none_or(|(to, _)| to != tab) || at == KeysAt::Later {
            return;
        }
        self.ide.keys_to = None;
        let id = match at {
            KeysAt::View(id) => Some(id),
            _ => {
                self.ide.keys_on = toggle;
                toggle
            }
        };
        if let Some(id) = id {
            ui.memory_mut(|memory| memory.request_focus(id));
        }
    }

    /// What a detached tab shows in its window: the function with its toolbar, or the type.
    fn detached_body(&mut self, ui: &mut egui::Ui, pane: &Pane) {
        // Its side panels have the colour of the panels, as its bar.
        ui.visuals_mut().panel_fill = kit_shell::theme::Tokens::of(ui.ctx()).chrome;
        // In a window of the system; on the web it floats in the window of the project, whose status bar speaks for it.
        let own = pane.tab().filter(|_| ui.ctx().viewport_id() != egui::ViewportId::ROOT);
        if let Some(tab) = &own {
            self.ide.messages.follow_input(ui.ctx(), Some(tab));
            self.detached_status(ui, tab);
        }
        match pane {
            Pane::Function(function) => self.detached(ui, function),
            Pane::Type(file) => {
                let asked = self.type_tab(ui, file, true);
                self.asked.extend(asked);
            }
            Pane::Library(file) => {
                let asked = self.library_tab(ui, file, true);
                self.asked.extend(asked);
            }
            _ => {}
        }
        if let Some(tab) = own {
            self.window_drawn(ui, tab);
        }
    }

    /// The window of the system of a detached tab, which the window draws rather than the dock (ide.md 9): a document
    /// window, in the taskbar, with a bar of its own (the mark, the button back to the project, the name of the tab, the buttons of the window) over
    /// what the tab shows. It opens where the layout keeps its place, and the layout records where the user puts it, as
    /// the dock does for its windows; its Close closes the tab. Returns its viewport once it is open.
    fn own_window(&mut self, ui: &mut egui::Ui, pane: &Pane, actions: &mut Vec<Action<Pane>>) -> Option<egui::ViewportId> {
        let ctx = ui.ctx().clone();
        // A window that opens takes the place the layout keeps, on the screens connected now; from then on its place
        // and its size are the user's (`kit_shell::document`).
        let open = self.ide.windows.iter().any(|(shown, _)| shown == pane);
        let place = if open {
            None
        } else {
            let mut window = pane::floating_window(self.ide.workspace.layout(), pane)?.clone();
            window.rect = window.rect.translate(self.ide.dock_at);
            Some(native::restore(&ctx, &window))
        };
        let dot = pane.function().is_some_and(|function| self.ide.agent_view.dots.contains(function));
        let title = titled(&pane.title_in(self.view), dot, "");
        let project = self.ide.project_name();
        let document = kit_shell::document::Document { mark: brand_mark(), name: "labcraft", title: &title, back: project.as_deref(), place };
        // Named by its place in the layout, not by its tab: the window stays when its function is renamed.
        let id = pane::floating_window(self.ide.workspace.layout(), pane)?.id;
        let shown = kit_shell::document::show(ui, ("detached", id), &document, |ui| self.detached_body(ui, pane));
        self.ide.project_raised |= shown.back;
        if shown.close {
            actions.push(Action::close_window(pane.clone()));
        }
        let viewport = shown.viewport?;
        let window = pane::floating_window(self.ide.workspace.layout(), pane)?;
        let host = WindowHost::of(&ctx);
        let facts = host.facts(viewport);
        // Where the window is: recorded once it holds still for a pass, so that a move is recorded when it ends, and
        // never while it is minimized, when the system puts it out of the screens.
        let at = facts.as_ref().filter(|facts| facts.state != WindowState::Minimized).map(|facts| facts.outer.unwrap_or(facts.inner));
        let before = match at {
            Some(at) => self.ide.window_places.insert(pane.clone(), at),
            None => self.ide.window_places.remove(pane),
        };
        if !open && window.native.as_ref().is_some_and(|placement| placement.maximized) {
            // It opens at its size, then maximized as it was left (ide.md 9).
            host.act(viewport, WindowAction::SetMaximized(true));
        } else if at.is_some() && before == at {
            // Recorded as the dock records its windows; the size is the window's own.
            actions.extend(native::reported(&ctx, window, viewport, |rect| rect));
        }
        Some(viewport)
    }

    /// The window of the system of the detached tab `drawn` was drawn: its keys and its command palette, with its focus.
    fn window_drawn(&mut self, ui: &mut egui::Ui, drawn: Opened) {
        let ctx = ui.ctx().clone();
        let acts = ctx
            .input(|input| input.pointer.any_pressed() || input.events.iter().any(|event| matches!(event, egui::Event::Key { pressed: true, .. })));
        if acts {
            self.ide.led = None;
        }
        // The window of a type: its keys while it has focus, which act on its tab (Ctrl+W closes it).
        let Opened::Function(function) = drawn else {
            if ctx.input(|input| input.viewport().focused.unwrap_or(false)) {
                self.ide.focus = Some(drawn);
                let mut hits = self.ide.key_hits(&ctx, self.view);
                hits.retain(|command| command.id != keys::PALETTE);
                self.ide.leave_field(&ctx, &hits, self.view);
                self.commands.append(&mut hits);
            }
            return;
        };
        // Its keys while it has focus; its palette, open in it, stays drawn in it when it loses it.
        if ctx.input(|input| input.viewport().focused.unwrap_or(false)) {
            self.ide.focus = Some(Opened::Function(function.clone()));
            // Where quick insertion falls is read in the frame of this window.
            self.ide.pointer = ctx.pointer_latest_pos();
            let hits = self.ide.key_hits(&ctx, self.view);
            self.ide.leave_field(&ctx, &hits, self.view);
            for command in hits {
                if command.id == keys::PALETTE {
                    self.ide.open_palette(self.view);
                } else {
                    self.commands.push(command);
                }
            }
        }
        if self.ide.quick.as_ref().is_some_and(|list| list.function == function) {
            self.ide.show_quick(&ctx, self.host, self.view);
        }
        if self.ide.arms.as_ref().is_some_and(|list| list.function == function) {
            self.ide.show_arms(&ctx, self.host, self.view);
        }
        if self.ide.fields.as_ref().is_some_and(|list| list.function == function) {
            self.ide.show_fields(&ctx, self.host, self.view);
        }
        if self.ide.values.as_ref().is_some_and(|list| list.function == function) {
            self.ide.show_values(&ctx, self.host, self.view);
        }
        if self.ide.picks.as_ref().is_some_and(|list| list.function == function) {
            self.ide.show_picks(&ctx, self.host, self.view);
        }
        if self.ide.palette_in.as_ref().is_some_and(|tab| tab.is_function(&function))
            && let Some(chosen) = self.ide.palette.show(&ctx, self.entries)
        {
            self.palette_chosen = Some(chosen);
        }
    }

    /// `Palette`: the kinds of the elements while the view `Panel` of `function` was used last and its tab shows it, the
    /// functions otherwise (ide.md 4).
    fn palette(&mut self, ui: &mut egui::Ui, function: Option<&str>) {
        let panel = function.filter(|function| self.ide.panel_last.as_deref() == Some(*function)).is_some_and(|function| {
            let tab = tab_of(self.view, function);
            tab.view == ViewKind::Panel || tab.split == Some(ViewKind::Panel)
        });
        if panel {
            help_on::note(ui, ui.max_rect(), || On::Topic(help_on::Topic::View(ViewKind::Panel)));
            let theme = if self.ide.theme() == Theme::Dark { labcraft_panel::Theme::Dark } else { labcraft_panel::Theme::Light };
            let before = self.ide.prefs.panel_palette_list;
            panel_edit::palette(ui, theme, &mut self.ide.prefs.panel_palette_list);
            self.ide.prefs_changed |= before != self.ide.prefs.panel_palette_list;
        } else {
            let file = function.and_then(|function| file_of(self.view, function));
            // With no function shown, the blocks of the grid are drawn in a file of the project.
            let drawn_in = drawn_in(self.view, function);
            let before = self.ide.prefs.palette_list;
            let theme = self.ide.theme();
            let shows = panels::Shows { file: file.as_deref(), drawn_in, theme, list: &mut self.ide.prefs.palette_list };
            let (taken, asked) = panels::palette(ui, &mut self.ide.callables, shows, &self.ide.keymap);
            self.asked.extend(asked);
            self.ide.prefs_changed |= before != self.ide.prefs.palette_list;
            if let Some(kind) = taken {
                self.ide.take_structure(self.view, function, kind);
            }
        }
    }

    /// What a pane shows.
    fn body_inside(&mut self, ui: &mut egui::Ui, pane: &Pane) {
        let view = self.view;
        // A canvas or another view of a tab is on what is selected there.
        help_on::note(ui, ui.max_rect(), || match pane.panel_name() {
            Some(_) => On::Topic(help_on::Topic::Panel(pane.clone())),
            None => On::Selection,
        });
        let focused = if matches!(pane, Pane::Run | Pane::Console | Pane::Problems) { self.ide.followed(view) } else { self.ide.target(view) };
        let asked = match pane {
            Pane::Project => {
                // Out of the window while it is drawn: what a line can do is asked of the window.
                let mut tree = std::mem::take(&mut self.ide.project_tree);
                let mut new = std::mem::take(&mut self.ide.new_function);
                let mut renaming = std::mem::take(&mut self.ide.renaming);
                let given = project::Given {
                    view,
                    project: self.ide.project.as_deref(),
                    focused: focused.function.as_deref(),
                    preview_tabs: self.ide.settings.preview_tabs,
                    click_raises_window: self.ide.settings.click_raises_window,
                    callables: &self.ide.callables,
                    new: &mut new,
                    renaming: &mut renaming,
                    keymap: &self.ide.keymap,
                    form_has_keys: self.ide.form_has_keyboard(ui.ctx()),
                    can_run: &|function| self.ide.can_run(view, Some(function)),
                    can_delete: &|file| self.ide.can_delete(view, file).map_err(|why| why.to_string()),
                    reads_folders: self.ide.reads_folders(),
                };
                let asked = tree.show(ui, given);
                (self.ide.project_tree, self.ide.new_function, self.ide.renaming) = (tree, new, renaming);
                // Another line is on: the tab opened before is no more where the keyboard goes.
                if std::mem::take(&mut self.ide.project_tree.moved) || !asked.is_empty() {
                    self.ide.keys_to = None;
                }
                self.asked.extend(asked);
                None
            }
            Pane::Palette => {
                self.palette(ui, focused.function.as_deref());
                None
            }
            Pane::Inspector => {
                let editable = view.main.function.as_deref().is_some_and(|function| self.ide.panel_editable(view, function));
                self.inspector_and_help(ui, &view.main, editable, None);
                None
            }
            Pane::Problems => {
                let unparsed = unparsed(&self.ide.texts);
                let help = keys::key_of(&self.ide.keymap, &CommandRef::new(keys::HELP));
                self.ide.problems.reads_folders = self.ide.reads_folders().is_ok();
                self.ide.problems.show(ui, view, focused, &self.ide.lasting, &unparsed, help.as_deref())
            }
            Pane::Run => {
                let said = self.ide.run_said(view, focused.function.as_deref(), ui.input(|input| input.time));
                self.ide.run_panel_shown = true;
                if let Some(running) = &mut self.ide.running {
                    running.queues.wanted = focused.function.as_ref() == Some(&running.function);
                }
                // Without the native libraries (the web), no simulation file.
                let on = self.ide.bench(focused.function.as_deref());
                let files = if self.ide.reaches_hardware { self.ide.simulations.files.as_slice() } else { [].as_slice() };
                let run = panels::RunPanel {
                    said: said.as_ref(),
                    on: &on,
                    simulations: files,
                    hardware: self.ide.reaches_hardware,
                    real_time: self.ide.settings.real_time,
                };
                panels::run(ui, focused, self.ide.settings.values_shown, &run)
            }
            Pane::Console => {
                let function = focused.function.as_deref();
                panels::console(ui, self.ide.console_none(function), self.ide.console_of(function));
                None
            }
            Pane::Search => {
                let given = search::Given { view, keymap: &self.ide.keymap, host: self.host, now: self.ide.now };
                let asked = self.ide.search.show(ui, &given);
                // Another line is on: the tab opened before is no more where the keyboard goes.
                if std::mem::take(&mut self.ide.search.moved) || !asked.is_empty() {
                    self.ide.keys_to = None;
                }
                self.asked.extend(asked);
                None
            }
            Pane::Build | Pane::Debug | Pane::Agent => self.ide.planned_panel(ui, pane, view),
            Pane::Start => {
                if let Some(chosen) = self.ide.start_page(ui, self.start, false) {
                    self.chosen = Some(chosen);
                }
                None
            }
            // Its group draws it (`group_view`).
            Pane::Centre => None,
            Pane::Function(function) => self.function(ui, function),
            Pane::Type(file) => self.type_tab(ui, file, false),
            Pane::Library(file) => self.library_tab(ui, file, false),
        };
        self.asked.extend(asked);
    }

    /// The toolbar of the tab of a function (ide.md 3): its views as icons, then what acts on the diagram; in a detached
    /// window, `Dock` and its side panels too (decisions of the owner, 2026-11-16). With what it asks, the toggle of the view
    /// shown.
    fn toolbar(&mut self, ui: &mut egui::Ui, function: &str, detached: bool) -> (Option<panels::Asked>, Option<egui::Id>) {
        use panels::Asked;
        let view = self.view;
        let ide = &*self.ide;
        let live = view.window_of(function).is_some();
        let tab = tab_of(view, function);
        let shows = |kind: ViewKind| tab.view == kind || tab.split == Some(kind);
        let split = tab.split.is_some();
        let text_split = split && shows(ViewKind::Text);
        let panel_split = split && shows(ViewKind::Panel) && shows(ViewKind::Diagram);

        // The views are a mode, one at a time: a group of their own, apart from the actions that follow.
        let set_view = |params: serde_json::Value| Asked::Command("view.set_view".to_owned(), params);
        let of_view = |shown: &kinds::View<ViewKind>| {
            // Each view the tab shows is lit; a split with `Text`, or the panel beside the diagram, is the toggle of its split.
            let lit = !text_split && !panel_split && shows(shown.id);
            let does = set_view(json!({ "function": function, "view": shown.id.as_str() }));
            toolbar::Tool::new(shown.icon, hover_of(keys::set_view(shown.id.as_str(), None), None), does).look(Look::Toggle(lit))
        };
        let mut views: Vec<_> = ide.kinds.views(file_of_tab(view, function).unwrap_or(".lcf")).iter().map(of_view).collect();
        // The text, then the panel (#626), beside the diagram: a click on the one lit goes back to the diagram alone.
        for (icon, beside, lit) in [(Icon::Split, "text", text_split), (Icon::PanelSplit, "panel", panel_split)] {
            let does = set_view(if lit {
                json!({ "function": function, "view": "diagram" })
            } else {
                json!({ "function": function, "view": beside, "split": "diagram" })
            });
            let hover = hover_of(keys::set_view(beside, Some("diagram")), None);
            views.push(toolbar::Tool::new(icon, hover, does).look(Look::Toggle(lit)));
        }

        // The run of the function: Run and Abort.
        let [run_key, stop_key, fit_key, actual_key] =
            [keys::RUN, keys::STOP, keys::FIT, keys::ZOOM_ACTUAL].map(|id| keys::key_of(&ide.keymap, &CommandRef::new(id)));
        let can_run = ide.can_run(view, Some(function));
        let why = can_run.as_ref().err().map(|why| NoRun::said(why).to_string());
        let run_name = tf!("Run {function}", function);
        let does = Asked::Command(keys::RUN.to_owned(), json!({ "function": function }));
        let hover = run_hover(why.as_deref(), run_key.as_deref());
        // Its hover says why it cannot run in place of its key, which the menu keeps.
        let run = run_tool(&run_name, live, &can_run, ide.theme().color("mark.invalid"), hover, does).keyed(run_key.as_deref());
        let stoppable = ide.running.as_ref().is_some_and(|running| running.function == function && !running.stopping());
        let stop = toolbar::Tool::new(Icon::Stop, hover_of(keys::STOP, stop_key.as_deref()), Asked::Window(keys::STOP)).enabled(stoppable);
        let record = ide.settings.record_values;
        let record_hover = if record {
            tl!("On. The next run writes its trace, and its values show on the wires")
        } else {
            tl!("Off. The next run writes no trace; the Run panel still gives its outputs")
        };
        let record_hover = Hover::new(table::name(keys::RECORD), None).says(record_hover);
        let record = toolbar::Tool::new(Icon::Record, record_hover, Asked::Window(keys::RECORD)).look(Look::Toggle(record));
        // The clock of the run (#578): the toggle always wins; the operator window alone runs in real time whatever it says.
        let real_time = ide.settings.real_time;
        let clock_hover = if real_time {
            tl!("On. A run goes on the real clock: a wait lasts as long, and Real hardware reaches the instruments")
        } else if reads_live(view, function) {
            tl!("Off. A run goes on the simulated clock: a wait costs nothing, and no real name is reached. This \
                 function reads its panel live: its controls cannot be operated while it runs (real time only).")
        } else {
            tl!("Off. A run goes on the simulated clock: a wait costs nothing, and no real name is reached.")
        };
        let clock = table::name(keys::REAL_TIME);
        let clock_text = if real_time { clock } else { tl!("Simulated") };
        let clock = toolbar::Tool::new(Icon::Clock, Hover::new(clock, None).says(clock_hover), Asked::Window(keys::REAL_TIME))
            .look(Look::ToggleText(real_time, clock_text));

        // The actions on the diagram (the other zooms are in the status bar): Fit and 100 %, then the window; arrange and the
        // tools of editing come with their steps.
        let drawn = live && ide.drawn.contains_key(function);
        let fit = toolbar::Tool::new(Icon::Fit, hover_of(keys::FIT, fit_key.as_deref()), Asked::Window(keys::FIT)).enabled(drawn);
        let actual = toolbar::Tool::new(Icon::Fit, hover_of(keys::ZOOM_ACTUAL, actual_key.as_deref()), Asked::Window(keys::ZOOM_ACTUAL))
            .look(Look::Text("100 %"))
            .enabled(drawn);
        let on_function = |id: &str| Asked::Command(id.to_owned(), json!({ "function": function }));
        // In every view: it is of the function, as `View > Operator window` is.
        let refused = no_operator_window(view, function);
        let hover = hover_of("view.operator_window", None);
        let hover = refused.map_or(hover, |why| hover.says(kit_i18n::text(why)));
        let operator = toolbar::Tool::new(Icon::DetachedMode, hover, on_function("view.operator_window")).enabled(refused.is_none());
        let mut of_diagram = vec![fit, actual, operator];
        let mut of_window = Vec::new();
        if detached {
            of_diagram.push(toolbar::Tool::new(Icon::Dock, dock_hover(view), on_function("view.dock")).enabled(!view.in_windows));
            // In the order of the sides that they show.
            let sides = ide.sides_of(function, view);
            for (side, shown, id) in
                [(Icon::Palette, sides.palette, keys::DETACHED_PALETTE), (Icon::Inspector, sides.inspector, keys::DETACHED_INSPECTOR)]
            {
                of_window.push(toolbar::Tool::new(side, hover_of(id, None), Asked::Window(id)).look(Look::Toggle(shown)));
            }
        } else {
            of_diagram.push(toolbar::Tool::new(Icon::Detach, hover_of("view.detach", None), on_function("view.detach")));
        }

        let shown = toolbar_row(ui, &views, &[vec![run, stop, record, clock], of_diagram, of_window]);
        // What these act on is the window that has the focus, which the click may not have given yet.
        match shown.0 {
            Some(Asked::Window(keys::FIT | keys::ZOOM_ACTUAL)) => self.ide.focus = detached.then(|| Opened::Function(function.to_owned())),
            Some(Asked::Window(keys::DETACHED_PALETTE | keys::DETACHED_INSPECTOR)) => self.ide.focus = Some(Opened::Function(function.to_owned())),
            _ => {}
        }
        shown
    }

    /// The tab of a type (ide.md 3): its toolbar, with its one view and where its window is, and its text. A press in the
    /// tab of a type that is not shown shows it, as in the tab of a function.
    fn type_tab(&mut self, ui: &mut egui::Ui, file: &str, detached: bool) -> Option<panels::Asked> {
        let tab = Opened::Type(file.to_owned());
        let (asked, toggle) = self.file_toolbar(ui, &tab, detached);
        let at = if view_of_file(self.view, file) == ViewKind::Type {
            self.type_form(ui, file)
        } else {
            let theme = self.ide.theme();
            self.text(ui, None, file, theme)
        };
        self.file_tab_shown(ui, tab, detached, (at, toggle), asked)
    }

    /// The end of the tab of a type or of a library: the keyboard it was asked to take, and a press in one that is not shown, which
    /// shows it.
    fn file_tab_shown(
        &mut self,
        ui: &egui::Ui,
        tab: Opened,
        detached: bool,
        (at, toggle): (KeysAt, Option<egui::Id>),
        asked: Option<panels::Asked>,
    ) -> Option<panels::Asked> {
        let shown = self.view.main.shows(&tab);
        if detached || shown {
            self.give_keys(ui, &tab, at, toggle);
        }
        if !detached && !shown && ui.ui_contains_pointer() && ui.input(|input| input.pointer.primary_pressed()) {
            return asked.or(Some(panels::Asked::Front(tab)));
        }
        asked
    }

    /// The tab of a library (ide.md 3): its toolbar, then its page or the text of its manifest, read only.
    fn library_tab(&mut self, ui: &mut egui::Ui, file: &str, detached: bool) -> Option<panels::Asked> {
        use library_page::Wanted;
        let tab = Opened::Library(file.to_owned());
        let (asked, toggle) = self.file_toolbar(ui, &tab, detached);
        let project = project::root_of(self.ide.project.as_deref(), self.view.folder.as_deref().unwrap_or(".")).0;
        let reads_folders = self.ide.reads_folders().is_ok();
        let given = library_page::Given { host: self.host, view: self.view, project: &project, reads_folders, theme: self.ide.theme() };
        // A file of the project open on the disk, and not one in the memory of a page of the web.
        let on_disk = match self.view.linked_of(file) {
            Some(linked) => linked.place.as_ref().map(|place| place.join(labcraft_engine::walk::MANIFEST)),
            None => self.ide.project.as_deref().filter(|_| !self.ide.in_memory).map(|project| std::path::Path::new(project).join(file)),
        };
        let on_page = view_of_file(self.view, file) == ViewKind::Page;
        let page = self.ide.pages.of(file);
        // The page keeps the room of its bar itself.
        let margin = egui::Margin { left: 16, right: if on_page { 0 } else { 12 }, top: 4, bottom: 4 };
        let wanted =
            egui::Frame::new().inner_margin(margin).show(ui, |ui| if on_page { page.show(ui, &given) } else { page.text(ui, &given, on_disk) }).inner;
        for wanted in wanted {
            match wanted {
                Wanted::Show(tab) => self.asked.push(panels::Asked::show(&tab, false)),
                Wanted::NewFunction(folder) => {
                    self.ide.new_function.open(&folder, panels::Makes::Function);
                    self.ide.show_view(&Pane::Project);
                }
                Wanted::ShowText => {
                    let params = json!({ "file": file, "view": "text" });
                    self.asked.push(panels::Asked::Command("view.set_view".to_owned(), params));
                }
                Wanted::OpenFile(path) => self.asked.push(panels::Asked::OpenFile(path)),
                Wanted::Linked(asked) => self.asked.push(asked),
            }
        }
        self.file_tab_shown(ui, tab, detached, (KeysAt::Nowhere, toggle), asked)
    }

    /// The toolbar of the tab of a type or of a library: its views (`view.set_view`), then `Open in a window` or `Dock`. With what
    /// it asks, the toggle of the view shown.
    fn file_toolbar(&mut self, ui: &mut egui::Ui, tab: &Opened, detached: bool) -> (Option<panels::Asked>, Option<egui::Id>) {
        let (now, file) = (view_of_file(self.view, tab.name()), tab.name());
        let of_view = |shown: &kinds::View<ViewKind>| {
            let does = panels::Asked::Command("view.set_view".to_owned(), json!({ "file": file, "view": shown.id.as_str() }));
            toolbar::Tool::new(shown.icon, hover_of(keys::set_view(shown.id.as_str(), None), None), does).look(Look::Toggle(shown.id == now))
        };
        let views: Vec<_> = self.ide.kinds.views(file).iter().map(of_view).collect();
        let (id, icon, enabled, hover) = if detached {
            ("view.dock", Icon::Dock, !self.view.in_windows, dock_hover(self.view))
        } else {
            ("view.detach", Icon::Detach, true, hover_of("view.detach", None))
        };
        let window = toolbar::Tool::new(icon, hover, panels::Asked::Command(id.to_owned(), json!({ "file": file }))).enabled(enabled);
        let (asked, lit) = toolbar_row(ui, &views, &[vec![window]]);
        // A click on the view shown asks for nothing.
        let same = |asked: &panels::Asked| views.iter().any(|view| view.look == Look::Toggle(true) && view.does == *asked);
        (asked.filter(|asked| !same(asked)), lit)
    }

    /// The view `Type` of the tab of a type (ide.md 3): its form, made from the text that the view `Text` reads of its file.
    fn type_form(&mut self, ui: &mut egui::Ui, file: &str) -> KeysAt {
        let Ide { texts, type_views, types, now, keymap, .. } = &mut *self.ide;
        let editing = texts.entry(file.to_owned()).or_insert_with(|| text::Editing::new(file));
        if editing.loading() {
            editing.update(self.host, self.view.checks, self.view.report.as_ref(), *now, false);
        }
        let form = type_views.entry(file.to_owned()).or_insert_with(|| type_view::TypeView::new(file));
        let wanted = egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(12, 4))
            .show(ui, |ui| form.show(ui, self.host, editing, (self.view.checks, types.is_some()), keymap))
            .inner;
        let at = match form.line_for_keys() {
            Some(line) => KeysAt::View(line),
            None => KeysAt::awaited(form.is_reading() && editing.failure.is_none()),
        };
        let revision = editing.revision().map(str::to_owned);
        for wanted in wanted {
            match wanted {
                type_view::Wanted::Types { purpose, at } => {
                    self.ide.open_type_list("", file.to_owned(), purpose, Some(at));
                    if let Some(list) = &mut self.ide.types {
                        list.against(revision.clone());
                    }
                }
                type_view::Wanted::ShowText => {
                    let params = json!({ "file": file, "view": "text" });
                    self.asked.push(panels::Asked::Command("view.set_view".to_owned(), params));
                }
                type_view::Wanted::Uses => self.asked.push(search::Sought::Type(search::type_of_file(file)).asked()),
                type_view::Wanted::Go(found) => match &found.function {
                    Some(function) => {
                        self.asked.push(panels::Asked::Show { function: function.clone(), preview: false });
                        if let Some((part, name)) = &found.select {
                            let mut params = json!({ "function": function });
                            if let Some(object) = params.as_object_mut() {
                                object.insert((*part).to_owned(), json!([name]));
                            }
                            self.asked.push(panels::Asked::Command("view.select".to_owned(), params));
                        }
                    }
                    None => self.asked.push(panels::Asked::ShowFile { tab: Opened::Type(found.file.clone()), preview: false }),
                },
            }
        }
        at
    }

    /// The tab of a function among the tabs of the project: its toolbar, and the view or the two of a split.
    fn function(&mut self, ui: &mut egui::Ui, function: &str) -> Option<panels::Asked> {
        let shown = self.view.main.function.as_deref() == Some(function);
        let (asked, toggle) = self.toolbar(ui, function, false);
        let at = self.views(ui, function, false);
        if shown {
            self.give_keys(ui, &Opened::Function(function.to_owned()), at, toggle);
        }
        if !shown && ui.ui_contains_pointer() && ui.input(|input| input.pointer.primary_pressed()) {
            return asked.or(Some(panels::Asked::Front(Opened::Function(function.to_owned()))));
        }
        asked
    }

    /// `Inspector` and the help at its foot (ide.md 4), of the window `shown`: that of the project, or the detached one of the
    /// function `detached`.
    fn inspector_and_help(&mut self, ui: &mut egui::Ui, shown: &WindowShown, editable_panel: bool, detached: Option<&str>) {
        let view = self.view;
        let ide = &mut *self.ide;
        // Not while an edit waits: what it renames is found by its old name until the answer gives the new one.
        let settled = shown.function.as_deref().filter(|function| !ide.edit_waits(view, function));
        let left = settled.and_then(|_| inspect::still_drawn(&shown.selection, shown.drawing.as_deref()?));
        let left = left.map(|selection| WindowShown { selection, ..shown.clone() });
        let shown = left.as_ref().unwrap_or(shown);
        let terminal = ide.terminal_on(shown);
        let topic = ide.help_on.pinned(detached, shown, terminal.as_ref()).or_else(|| terminal.map(Arc::new));
        let subject = help::Subject::of(topic.as_deref(), view, shown, &ide.callables);
        let (about, wanted) = (subject.about(), matches!(subject, help::Subject::Node(callable) if callable.kind == "function"));
        let key = keys::key_of(&ide.keymap, &CommandRef::new(keys::HELP));
        let part = ide.prefs.help_part.filter(|part| part.is_finite()).unwrap_or(foot::PART);
        let id = help::panel_id(detached);
        let panel = foot::Foot {
            title: kit_i18n::text(help::TITLE),
            about: &about,
            page: egui::Id::unique((
                help::about_in_english(topic.as_deref(), view, shown, &ide.callables),
                topic.as_ref().map(|topic| topic.apart()),
            )),
            key: key.as_deref(),
            folded: ide.prefs.help_folded,
            part,
            id,
            margin: f32::from(INSPECTOR_MARGIN.left),
        };
        let places = foot::show(ui, &panel);
        let before = (ide.prefs.help_folded, ide.prefs.help_part);
        match places.answer {
            Some(foot::Answer::Turned) => ide.prefs.help_folded = !ide.prefs.help_folded,
            Some(foot::Answer::Sized(part)) => ide.prefs.help_part = Some(part),
            None => {}
        }
        ide.prefs_changed |= before != (ide.prefs.help_folded, ide.prefs.help_part);

        let mut above = ui.new_child(egui::UiBuilder::new().max_rect(places.above));
        above.shrink_clip_rect(places.above.expand2(egui::vec2(f32::from(INSPECTOR_MARGIN.left), 0.0)));
        let asked = self.inspector(&mut above, shown, editable_panel);
        self.asked.extend(asked);

        let Some(room) = places.body else { return };
        let ide = &mut *self.ide;
        let typing = ide.text_in_focus(ui.ctx()).is_some();
        ide.help.follow(ui, id, ide.now, typing);
        let mut block = None;
        if wanted {
            match drawn_in(view, shown.function.as_deref()) {
                Some(file) => {
                    ide.callables.want_block(ui.ctx(), &about, file);
                    block = ide.callables.block_of(&about);
                }
                // No file of the project reads: no block comes.
                None => block = Some(None),
            }
        }
        let subject = help::Subject::of(topic.as_deref(), view, shown, &ide.callables);
        let given = help::Given { block, comes: false, marked: help::Marked::of(topic.as_deref()), keymap: &ide.keymap, theme: ide.theme() };
        // The line of the terminal comes into view once: when another is marked, and when the block above it takes its room.
        let now = given.marked.and(topic.clone()).map(|topic| (topic, block.is_some()));
        let last = id.with("marked");
        let comes = ui.data(|data| data.get_temp::<Option<(Arc<help_on::Topic>, bool)>>(last)).flatten() != now;
        ui.data_mut(|data| data.insert_temp(last, now));
        let given = help::Given { comes, ..given };
        let mut asked = None;
        foot::body(ui, &panel, room, |ui| asked = help::show(ui, &subject, &given));
        help_on::note(ui, room, || On::Help);
        if ui.memory(|memory| memory.has_focus(id)) {
            // It takes no text: the window keeps its keys.
            ide.keys_on = Some(id);
        }
        self.asked.extend(asked);
    }

    /// `Inspector`, of the window `shown`: the sections that the user folds stay folded for every window, and are kept.
    fn inspector(&mut self, ui: &mut egui::Ui, shown: &WindowShown, editable_panel: bool) -> Vec<panels::Asked> {
        let folded = &mut self.ide.prefs.folded_sections;
        let before = folded.len();
        if let Some(file) = &shown.library {
            let folder = self.view.library_of(file).map_or(".", |listed| listed.folder.as_str());
            let path = match self.view.linked_of(file) {
                Some(linked) => linked.shown_place().or_else(|| linked.path.clone()).unwrap_or_default(),
                None => project::root_of(self.ide.project.as_deref(), folder).1,
            };
            // As the system writes it.
            let path = if path.contains('\\') { path.replace('/', "\\") } else { path };
            match self.view.linked_of(file).filter(|linked| linked.place.is_none()) {
                Some(linked) => library_page::lost_inspector(ui, linked, &path, folded),
                None => self.ide.pages.inspector(ui, file, &path, folded),
            }
            self.ide.prefs_changed |= before != self.ide.prefs.folded_sections.len();
            return Vec::new();
        }
        let inspected = &mut self.ide.inspected;
        // A text typed for a function never goes to the one of its name in the next project.
        let asked = ui.push_id(("session", self.ide.session), |ui| {
            inspect::inspector(ui, self.view, shown, &self.ide.callables, inspected, editable_panel, folded)
        });
        self.ide.prefs_changed |= before != self.ide.prefs.folded_sections.len();
        asked.inner
    }

    /// A detached window (ide.md 9): the toolbar of its function, its canvas, its inspector beside it and the palette of
    /// functions on the other side when the user shows them.
    fn detached(&mut self, ui: &mut egui::Ui, function: &str) {
        let (asked, toggle) = self.toolbar(ui, function, true);
        self.asked.extend(asked);
        let view = self.view;
        let sides = self.ide.sides_of(function, view);
        if sides.inspector
            && let Some(shown) = view.window_of(function)
        {
            egui::Panel::right(("ide-detached-inspector", function)).resizable(true).default_size(260.0).show(ui, |ui| {
                egui::Frame::new().inner_margin(INSPECTOR_MARGIN).show(ui, |ui| {
                    let editable = self.ide.panel_editable(view, function);
                    self.inspector_and_help(ui, shown, editable, Some(function));
                });
            });
        }
        if sides.palette {
            egui::Panel::left(("ide-detached-palette", function)).resizable(true).default_size(220.0).show(ui, |ui| {
                egui::Frame::new().inner_margin(egui::Margin::symmetric(10, 8)).show(ui, |ui| {
                    help_on::note(ui, ui.max_rect(), || On::Topic(help_on::Topic::Panel(Pane::Palette)));
                    self.palette(ui, Some(function));
                });
            });
        }
        let at = egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| {
            help_on::note(ui, ui.max_rect(), || On::Selection);
            self.views(ui, function, true)
        });
        let at = at.inner;
        self.give_keys(ui, &Opened::Function(function.to_owned()), at, toggle);
    }

    /// The view of a tab, or the two of a split, and what takes the keyboard in it: the first of a split that has something.
    fn views(&mut self, ui: &mut egui::Ui, function: &str, detached: bool) -> KeysAt {
        let view = self.view;
        let file = file_of_tab(view, function).map(str::to_owned);
        let theme = self.ide.theme();
        let tab = tab_of(view, function);
        if let Some(drawn) = self.ide.drawn.get_mut(function) {
            let placed = (tab.split.is_some(), detached);
            if drawn.split_seen.is_some_and(|seen| seen != placed) {
                drawn.canvas.fit_again();
            }
            drawn.split_seen = Some(placed);
        }
        let at = match tab {
            Tab { view: first, split: Some(second), .. } => {
                let shown = self.ide.divider_shown(function, tab);
                let rect = ui.available_rect_before_wrap();
                let [left, grip, right] = split::places(rect, shown.divider);
                let places = [(left, first), (right, second)];
                let diagram = places.iter().find(|(_, kind)| *kind == ViewKind::Diagram).map(|(place, _)| *place);
                let mut at = KeysAt::Nowhere;
                for (place, kind) in places {
                    let of_view = ui.scope_builder(egui::UiBuilder::new().max_rect(place), |ui| {
                        ui.set_clip_rect(place.intersect(ui.clip_rect()));
                        self.one_view(ui, function, kind, (file.as_deref(), diagram), theme)
                    });
                    if at == KeysAt::Nowhere {
                        at = of_view.inner;
                    }
                }
                let moved = split::line(ui, egui::Id::unique(("split-divider", function, detached)), rect, grip);
                ui.advance_cursor_after_rect(rect);
                let moved_to = |divider| (function.to_owned(), Tab { divider, ..shown });
                // The place the session has now: a publication of another one is its answer, or a newer word.
                let published = tab.divider;
                match moved {
                    // A drag that ended without its release here (the tab left, the pointer lost): the session's place.
                    split::Moved::Nothing => {
                        if self.ide.divider_held.as_ref().is_some_and(|(held, _, sent)| held == function && sent.is_none()) {
                            self.ide.divider_held = None;
                        }
                    }
                    split::Moved::Dragging(divider) => {
                        let (function, tab) = moved_to(divider);
                        self.ide.divider_held = Some((function, tab, None));
                    }
                    split::Moved::To(divider) => {
                        let params = json!({ "function": function, "view": first.as_str(), "split": second.as_str(), "divider": divider });
                        self.asked.push(panels::Asked::Command("view.set_view".to_owned(), params));
                        let (function, tab) = moved_to(divider);
                        self.ide.divider_held = Some((function, tab, Some(published)));
                    }
                }
                at
            }
            Tab { view: kind, split: None, .. } => self.one_view(ui, function, kind, (file.as_deref(), None), theme),
        };
        let shows = |kind: ViewKind| tab.view == kind || tab.split == Some(kind);
        if shows(ViewKind::Diagram) {
            return at;
        }
        if shows(ViewKind::Text) {
            // The node that a problem names is selected beside its place in the text (ide.md 4).
            self.land(function);
            return at;
        }
        // The tab goes to its diagram for that node, which then takes the keyboard.
        if self.ide.search.awaits_node(function) { KeysAt::Later } else { at }
    }

    /// Selects what comes to the canvas of `function`, a use of the list of `Search` or the node that a problem names.
    fn land(&mut self, function: &str) {
        let Some(window) = self.view.window_of(function) else { return };
        let Some(drawn) = self.ide.drawn.get_mut(function).filter(|drawn| drawn.canvas.drawing().is_some()) else { return };
        let shown = canvas_shown(window, &self.ide.settings);
        self.asked.extend(self.ide.search.land(function, &mut drawn.canvas, &shown, window.drawn));
    }

    /// A view of a tab, and what takes the keyboard in it. `diagram`: where the diagram is, in a split that shows it.
    fn one_view(
        &mut self,
        ui: &mut egui::Ui,
        function: &str,
        kind: ViewKind,
        (file, diagram): (Option<&str>, Option<egui::Rect>),
        theme: Theme,
    ) -> KeysAt {
        match kind {
            // A function has no view `Type` nor `Page` (`view.set_view` refuses them): its diagram.
            ViewKind::Diagram | ViewKind::Type | ViewKind::Page => self.diagram(ui, function, theme),
            ViewKind::Text => match file {
                Some(file) => self.text(ui, Some(function), file, theme),
                None => {
                    ui.label(RichText::new(tl!("This function has no file")).weak());
                    KeysAt::Nowhere
                }
            },
            ViewKind::Block => {
                self.block(ui, function, file, theme);
                KeysAt::Nowhere
            }
            ViewKind::Panel => self.panel(ui, function, diagram, theme),
        }
    }

    fn diagram(&mut self, ui: &mut egui::Ui, function: &str, theme: Theme) -> KeysAt {
        let view = self.view;
        let window = view.window_of(function);
        let coming = window.is_some_and(|window| !window.kept);
        // Its text does not parse: the diagram shows the file, and cannot be edited (commands.md 9.1).
        let file = file_of(view, function);
        let locked = file.as_ref().and_then(|file| self.ide.texts.get(file)).is_some_and(text::Editing::locks_diagram);
        let marks = Arc::new(self.ide.marks_of(view, function, kit_shell::theme::Tokens::of(ui.ctx()).found_edge));
        let covered = self.ide.find.as_ref().filter(|find| find.is_over(function)).and_then(|find| find.place);
        let Some(drawn) = self.ide.drawn.get_mut(function) else {
            centred(ui, egui::Label::new(RichText::new(tl!("Click to show this function")).weak()));
            return KeysAt::awaited(coming);
        };
        if drawn.canvas.drawing().is_none() {
            let text =
                if coming { tl!("Drawing…").to_owned() } else { tf!("This function is not drawn now: see {problems}", problems = tl!("Problems")) };
            centred(ui, egui::Label::new(RichText::new(text).weak()));
            return KeysAt::awaited(coming);
        }
        self.land(function);
        // What the panel beside shows selected lights what names it (notation 3.1): a run shows nothing selected there.
        let tab = tab_of(view, function);
        let lights = [Some(tab.view), tab.split].contains(&Some(ViewKind::Panel)) && self.ide.panel_editable(view, function);
        let Some(drawn) = self.ide.drawn.get_mut(function) else { return KeysAt::Nowhere };
        let mut shown = window.map(|window| canvas_shown(window, &self.ide.settings)).unwrap_or_default();
        // It no longer draws: its last drawing stays, dimmed and read only, under a band (ide.md 3).
        let kept = window.is_some_and(|window| window.kept);
        // A function of a shipped library is read only, and says so (ide.md 3 and 4).
        let library = of_a_library(view, function);
        let shipped = library.is_some();
        shown.words = self.ide.menu_words.clone();
        shown.catalog = self.ide.callables.seen_from(file.as_deref());
        shown.read_only = library.map(Said::kept_english);
        shown.marks = marks;
        if lights {
            shown.elements = panel_selected(view, function).to_vec();
        }
        drawn.canvas.cover(covered);
        if let Some((count, _)) = view.jumps.landed.as_ref().filter(|(_, landed)| landed == function)
            && self.ide.landed.replace(*count) != Some(*count)
        {
            drawn.canvas.reveal_selection();
        }
        // Either way the drawing is not the file: no gesture edits it.
        let read_only = locked || kept || shipped;
        // No gesture edits it, so the status bar names none.
        shown.gesture_hints &= !read_only;
        if locked {
            ui.label(RichText::new(text_locked().to_string()).color(ui.visuals().warn_fg_color));
        }
        if let Some(why) = library {
            ui.label(RichText::new(kit_i18n::text(why)).weak());
        }
        // A function of a shipped library is read to be understood: its canvas pans, zooms and selects, its context menus copy
        // a node and open the function of a call, and nothing of what it asks that would edit is sent.
        let disabled = locked || kept;
        let response =
            if disabled { ui.add_enabled_ui(false, |ui| drawn.canvas.show(ui, theme, &shown)).inner } else { drawn.canvas.show(ui, theme, &shown) };
        let listed = view.functions.iter().find(|listed| listed.function == function);
        let says = if kept {
            Some((tl!("Not drawn since the last change").to_owned(), stopping_error(view, file.as_deref())))
        } else {
            // It draws, and what reads the input has its mark: the band has the ways out alone.
            let misread = listed.and_then(|listed| listed.misread.as_ref()).filter(|_| !read_only);
            misread.map(|(input, element)| (misread_says(input, *element), None))
        };
        if let Some((says, error)) = &says {
            self.asked.extend(canvas_band(ui, response.response.rect, (says, *error), self.ide.history.undo.as_ref(), listed, theme));
        }
        // The canvas is the window's document canvas for the Craft runtime: Tab and its keys are its own (notation 2.6).
        if !disabled {
            craft_ui_contract::runtime::focus::host_canvas(ui.ctx(), response.response.id, keys::canvas_keys());
        }
        let at = if disabled { KeysAt::Nowhere } else { KeysAt::View(response.response.id) };
        if let Some(find) = self.ide.find.as_mut().filter(|find| !find.in_text && find.tab.function() == Some(function)) {
            let asked =
                find.show(ui, response.response.rect, if says.is_some() { band_height(response.response.rect.width()) } else { 0.0 }, self.ide.now);
            match asked {
                Some(find::Asked::Close) => {
                    self.ide.find = None;
                    // The selection stays on the last one found.
                    response.response.request_focus();
                }
                Some(asked) => {
                    if let Some(stop) = find.go(asked) {
                        self.ide.find_goes(stop);
                    }
                }
                None => {}
            }
        }
        if let Some(gesture) = response.gesture {
            self.ide.canvas_gesture = Some(engine_gesture(gesture));
        }
        if response.response.has_focus() {
            self.ide.canvas_focus = Some((function.to_owned(), response.response.id));
            if self.ide.panel_last.as_deref() == Some(function) {
                self.ide.panel_last = None;
            }
        } else if self.ide.canvas_focus.as_ref().is_some_and(|(focused, _)| focused == function) {
            self.ide.canvas_focus = None;
        }
        // Where the lists of the canvas open, read only or not.
        if view.main.function.as_deref() == Some(function) {
            self.ide.canvas_rect = Some(response.response.rect);
        }
        // A structure dropped from `Palette`, or a move that the canvas ends itself, on a diagram that nothing edits: the
        // preview goes, and the window says why.
        let previewed = |intent: &Intent| matches!(intent, Intent::Structure { .. } | Intent::Move { .. } | Intent::MoveTerminal { .. });
        if response.intents.iter().any(previewed) {
            self.ide.refuse_move(view, function);
        }
        if window.is_none() || disabled {
            return at;
        }
        // "Unfold" or "Fold" of a construction of constants (notation 3.1): the view changes and not the file, so
        // in a function of a shipped library too.
        if let Some((construction, unfolded)) = response.unfold {
            self.asked.push(panels::Asked::Command(
                "view.set_state".to_owned(),
                json!({ "function": function, "state": { "unfolded": { construction: unfolded } } }),
            ));
        }
        // A gesture asks for a selection: the session holds it (`view.select`), and the canvas shows what it holds. In a
        // function of a shipped library, what edits is dropped.
        for intent in response.intents.into_iter().filter(|intent| !shipped || intent.only_reads()) {
            match intent {
                Intent::Select(selection) => self.ide.ask_select(self.host, function, selection),
                Intent::Move { nodes, by } => self.ide.ask_move(self.host, view, function, &nodes, by),
                // Nodes dropped over another frame (notation 2.4): into it, one step.
                Intent::Reframe { nodes, within, at, through } => {
                    let through: serde_json::Map<String, Value> = through.into_iter().map(|(value, passages)| (value, json!(passages))).collect();
                    let mut params = insert::within(json!({ "nodes": nodes, "at": [at.0, at.1] }), &within);
                    if let (false, Some(object)) = (through.is_empty(), params.as_object_mut()) {
                        object.insert("through".to_owned(), Value::Object(through));
                    }
                    self.ide.ask_reframe(self.host, view, function, params);
                }
                // "Arrange", "Remove the fixed position", "Arrange this wire" (notation 2.4).
                Intent::Arrange(selection) => self.ide.arrange(self.host, view, function, &selection),
                // The common group of a context menu (notation 2.6), on what the click selected.
                Intent::Cut(selection) => self.ide.copy(self.host, view, function, selection, clipboard::Clip::Cut),
                Intent::Copy(selection) => self.ide.copy(self.host, view, function, selection, clipboard::Clip::Copy),
                Intent::Duplicate(selection) => self.ide.copy(self.host, view, function, selection, clipboard::Clip::Duplicate),
                Intent::Delete(selection) => self.ide.delete(self.host, view, function, Some(selection)),
                Intent::AddToPanel { name, kind, control } => self.ide.add_to_panel(self.host, view, function, name, &kind, control),
                wire @ Intent::Wire { .. } => self.ide.send_wire(self.host, view, function, wire),
                // A field of a struct from a list, at the pointer (notation 2.7).
                Intent::ListFields { offers, wire, current } => {
                    let canvas = self.ide.canvas_focus.as_ref().filter(|(focused, _)| focused == function).map(|(_, id)| *id);
                    let at = self.ide.pointer.or_else(|| self.ide.canvas_rect.map(|rect| rect.center())).unwrap_or_default();
                    self.ide.fields = Some(field_list::FieldList::new(function.to_owned(), offers, *wire, current, at, canvas));
                }
                // A wire left open, or its end moved (notation 2.7).
                Intent::Leave(leave) => {
                    if let Some(file) = file_of(view, function) {
                        let (id, params) = insert::leave(&file, &leave);
                        let reply = self.host.send(&id, params);
                        self.ide.edits.push((function.to_owned(), reply, None));
                    }
                }
                // A segment of an open wire moved by hand (notation 2.7): its end stays.
                Intent::RouteOpen { open, via } => {
                    if let Some(file) = file_of(view, function) {
                        let reply = self.host.send("wire.route", insert::with_via(insert::open_params(&file, &open), &via));
                        self.ide.edits.push((function.to_owned(), reply, None));
                    }
                }
                // An open wire removed from its menu (notation 2.7).
                Intent::RemoveOpen(open) => {
                    if let Some(file) = file_of(view, function) {
                        let reply = self.host.send("wire.disconnect", insert::open_params(&file, &open));
                        self.ide.edits.push((function.to_owned(), reply, None));
                    }
                }
                // One branch of a wire taken away from its menu (notation 2.6, #758).
                Intent::Disconnect(wire) => {
                    if let Some(file) = file_of(view, function) {
                        let params = insert::with_arm(json!({ "file": file, "wire": wire.wire }), wire.arm.as_deref());
                        let reply = self.host.send("wire.disconnect", params);
                        self.ide.edits.push((function.to_owned(), reply, None));
                    }
                }
                // A segment moved by hand (notation 2.4): every wire it moves, in one step.
                Intent::Route(routes) => {
                    if let Some(file) = file_of(view, function) {
                        let commands: Vec<Value> = routes
                            .into_iter()
                            .map(|(wire, via)| json!({ "id": "wire.route", "params": { "file": file, "wire": wire, "via": via } }))
                            .collect();
                        let reply = self.host.send("commands.batch", json!({ "commands": commands, "label": en!("Route wire") }));
                        self.ide.edits.push((function.to_owned(), reply, None));
                    }
                }
                // Ctrl and a drag on a wired terminal: its wires to another terminal, in one step (notation 2.6).
                Intent::Rewire { disconnect, connect } => {
                    if let Some(file) = file_of(view, function) {
                        // The end of a wire taken to the hole of a `match` is its first wire too.
                        let arms: Vec<Value> = connect
                            .iter()
                            .flat_map(|(from, to, _, _, arm)| {
                                self.ide.first_arms(function, &file, (to, arm.as_deref()), self.ide.value_named(function, from).as_ref(), None)
                            })
                            .collect();
                        let commands: Vec<Value> = disconnect
                            .into_iter()
                            .map(|(wire, arm)| json!({ "id": "wire.disconnect", "params": insert::with_arm(json!({ "file": file, "wire": wire }), arm.as_deref()) }))
                            .chain(connect.into_iter().map(|(from, to, replace, accept_mismatch, arm)| {
                                let params = json!({ "file": file, "from": from, "to": to, "replace": replace, "accept_mismatch": accept_mismatch });
                                json!({ "id": "wire.connect", "params": insert::with_arm(params, arm.as_deref()) })
                            }))
                            .chain(arms)
                            .collect();
                        let reply = self.host.send("commands.batch", json!({ "commands": commands, "label": en!("Move wire") }));
                        self.ide.edits.push((function.to_owned(), reply, None));
                    }
                }
                // Quick insertion (notation 2.6): the list opens where the wire was dropped.
                Intent::QuickInsert(quick) => self.ide.open_quick(view, function, *quick),
                // A structure drawn by its two corners, or dropped from `Palette` (notation 2.7).
                Intent::Structure { new, nodes, within, at, size } => {
                    if let Some(file) = file_of(view, function) {
                        let reply = self.host.send("structure.surround", structures::surround(&file, &new, &nodes, &within, at, size));
                        self.ide.edits.push((function.to_owned(), reply, Some(Then::AddStructure)));
                    }
                }
                Intent::Paste(at) => self.ide.ask_paste(function.to_owned(), Some(at)),
                // A function of the panel `Palette` dropped on the canvas (notation 2.5).
                Intent::DropConstant { kind, at, within } => {
                    if let Some(file) = file_of(view, function) {
                        let value = kind.first_value();
                        let params = insert::within(json!({ "file": file, "value": value, "at": [at.0, at.1] }), &within);
                        let reply = self.host.send("constant.add", params);
                        self.ide.edits.push((function.to_owned(), reply, Some(Then::OpenConstant(kind))));
                    }
                }
                Intent::Drop { call, at, within, into } => {
                    if let Some(file) = file_of(view, function) {
                        // Where its ghost showed it, fixed, over a wire too (notation 2.5). `node.add` takes `into` with
                        // `at`, in the units of the frame of that wire, which is the frame under the drop; with `into`, it
                        // takes no `inside` nor `arm`: the node goes in the frame of the wire.
                        let params = match &into {
                            Some(wire) => json!({ "file": file, "call": call, "at": [at.0, at.1], "into": wire }),
                            None => insert::within(json!({ "file": file, "call": call, "at": [at.0, at.1] }), &within),
                        };
                        // A queue or a notifier asks next for its type, as quick insertion does (notation 2.6); not into
                        // the notifier of an arm, which the command refuses whatever the type (commands.md 9.2, #683).
                        let source = into.as_deref().is_some_and(|wire| labcraft_types::WireName::new(wire).is_source());
                        if insert::TYPED_AT_DROP.contains(&call.as_str()) && !source {
                            if self.ide.waits_for_type() {
                                continue;
                            }
                            let purpose = types::Purpose::Insert { call: call.clone() };
                            self.ide.untyped = Some(insert::Untyped { function: function.to_owned(), id: "node.add".to_owned(), params, call });
                            self.ide.open_call_types(view, function, purpose, None);
                            continue;
                        }
                        let reply = self.host.send("node.add", params);
                        self.ide.edits.push((function.to_owned(), reply, Some(Then::Remember(call))));
                    }
                }
                Intent::Say(text) => self.ide.say(text),
                Intent::Tip(text) => self.ide.messages.say(Kind::Tip, text),
                // The arms of an `events` from a list (notation 2.7).
                Intent::ListArms { structure, offers, beside } => {
                    let canvas = self.ide.canvas_focus.as_ref().filter(|(focused, _)| focused == function).map(|(_, id)| *id);
                    self.ide.arms = Some(arms::ArmList::new(function.to_owned(), structure, offers, beside, canvas));
                }
                Intent::SetPatterns { structure, arm, patterns } => {
                    let params = json!({ "structure": structure, "arm": arm, "patterns": patterns });
                    self.ide.send_edit(self.host, view, function, "structure.set_patterns", params);
                }
                // The parts of a structure (notation 2.6).
                Intent::RemovePart { structure, part } => {
                    self.ide.send_edit(self.host, view, function, "structure.remove_part", json!({ "structure": structure, "part": part }));
                }
                // An edge of a frame dragged (notation 2.6): its size, from its origin; "Remove the fixed size" (2.4): none.
                Intent::Resize { structure, size } => {
                    let mut params = json!({ "size": size.map(|(width, height)| [width, height]) });
                    if let (Some(structure), Some(object)) = (structure, params.as_object_mut()) {
                        object.insert("inside".to_owned(), json!(structure));
                    }
                    self.ide.send_edit(self.host, view, function, "frame.resize", params);
                }
                Intent::MakeCarry { structure, value } => {
                    let params = json!({ "structure": structure, "name": value, "initial": value });
                    self.ide.send_edit(self.host, view, function, "structure.add_carry", params);
                }
                Intent::InlineCarry { structure, carry } => {
                    let params = json!({ "structure": structure, "carry": carry });
                    self.ide.send_edit(self.host, view, function, "structure.inline_carry", params);
                }
                Intent::SetPassage { structure, part, to } => {
                    let params = json!({ "structure": structure, "part": part, "to": to });
                    self.ide.send_edit(self.host, view, function, "structure.set_passage", params);
                }
                Intent::SetOption { structure, option, on } => {
                    let params = json!({ "structure": structure, "option": option, "on": on });
                    self.ide.send_edit(self.host, view, function, "structure.set_option", params);
                }
                Intent::AddClause { structure, over: None } => self.ide.add_clause(view, function, structure),
                // A wire dropped on an edge of a loop (notation 2.6): a clause, a `collect` or a `last`, at once.
                Intent::AddClause { structure, over: Some(over) } => {
                    self.ide.send_edit(self.host, view, function, "structure.add_clause", json!({ "structure": structure, "over": over }));
                }
                // A wire dropped on the left edge of a structure (notation 2.6, "An outer value brought in").
                Intent::Enter { from, structure, y, via } => {
                    let params = json!({ "from": from, "structure": structure, "y": y });
                    let params = if via.is_empty() { params } else { insert::with_via(params, &via) };
                    self.ide.send_edit(self.host, view, function, "wire.enter", params);
                }
                Intent::AddCollect { structure, value, last, y } => {
                    let command = if last { "structure.add_last" } else { "structure.add_collect" };
                    let params = at_the_height(json!({ "structure": structure, "value": value }), y);
                    self.ide.send_edit(self.host, view, function, command, params);
                }
                Intent::AddYield { structure, arm, value, y } => {
                    let params = at_the_height(json!({ "structure": structure, "arm": arm, "value": value }), y);
                    self.ide.send_edit(self.host, view, function, "structure.add_yield", params);
                }
                // A wire drawn back from an input dropped on the right edge of a structure (notation 2.6): one step.
                Intent::AskOutput { structure, made, name, y, to, arm, replace, accept_mismatch } => {
                    if let Some(file) = file_of(view, function) {
                        let wire = (to.as_str(), arm.as_deref(), replace, accept_mismatch);
                        let reply = self.host.send("commands.batch", asked_output_batch(&file, (&structure, &made), (&name, y), wire));
                        self.ide.edits.push((function.to_owned(), reply, None));
                    }
                }
                // A wire drawn back from an input dropped on the left edge of the structure that holds it (notation 2.6): one step.
                Intent::AskInput { structure, within, name, y, to, arm, replace } => {
                    if let Some(file) = file_of(view, function) {
                        let wire = (to.as_str(), arm.as_deref(), replace);
                        let reply = self.host.send("commands.batch", asked_input_batch(&file, (&structure, &within), (&name, y), wire));
                        self.ide.edits.push((function.to_owned(), reply, None));
                    }
                }
                // The `until` of a `for` (notation 2.6): a hole from its menu, a value from a wire.
                Intent::AddUntil { structure, value } => {
                    let params = match value {
                        Some(value) => json!({ "structure": structure, "value": value }),
                        None => json!({ "structure": structure }),
                    };
                    self.ide.send_edit(self.host, view, function, "structure.add_until", params);
                }
                // "Type…" of a call (notation 2.6): one list per type variable, then `node.set_types`.
                Intent::PickTypes { node, variables } => {
                    self.ide.open_call_types(view, function, types::Purpose::Types { node, variables, chosen: Vec::new() }, None);
                }
                // The glyph of a `core.with_unit` or a `core.unitless` (notation 2.7): the list of the units, then `node.set_unit`.
                Intent::PickUnit { node } => {
                    self.ide.open_call_types(view, function, types::Purpose::Unit { node }, None);
                }
                // "Type…" of a carry (notation 2.6, #829): the list of types, then `structure.set_carry_type`.
                Intent::PickCarryType { structure, carry, no_type, now } => {
                    let purpose = types::Purpose::CarryType { structure, carry, no_type };
                    self.ide.open_call_types(view, function, purpose.clone(), None);
                    // The list opens on the type the carry has, chosen: Enter keeps it (#829). Not another list that was
                    // open and stays, one that waits for the type of a queue.
                    if let Some(list) = self.ide.types.as_mut().filter(|list| list.purpose() == &purpose) {
                        list.open_on(now);
                    }
                }
                Intent::SetTypes { node, types } => {
                    self.ide.send_edit(self.host, view, function, "node.set_types", json!({ "node": node, "types": types }));
                }
                // "Surround with ▸" of the context menu of a node (notation 2.6).
                Intent::Surround { kind, nodes } => self.ide.surround(self.host, view, function, kind, Some(nodes)),
                Intent::Extract { nodes } => self.ide.extract(view, function, Some(nodes)),
                // A terminal of a node made an input or an output of the function, in one step (notation 2.4).
                // A constant that the input held becomes its default (notation 2.6, #831).
                Intent::MakeTerminal { terminal, ty, from, to, arm, default, replace, y } => {
                    if let Some(file) = file_of(view, function) {
                        let label = if terminal.starts_with("input ") { en!("Make input") } else { en!("Make output") };
                        let mut add = json!({ "file": file, "terminal": terminal, "type": ty });
                        if let (Some(default), Some(params)) = (&default, add.as_object_mut()) {
                            params.insert("default".to_owned(), json!(default));
                        }
                        let connect = json!({ "file": file, "from": from, "to": to, "replace": replace });
                        let mut commands = vec![
                            json!({ "id": "signature.add", "params": add }),
                            json!({ "id": "wire.connect", "params": insert::with_arm(connect, arm.as_deref()) }),
                        ];
                        // A wire dropped on the edge of the frame: at the height of the drop.
                        if let Some(y) = y {
                            commands.push(json!({ "id": "terminal.move", "params": { "file": file, "terminal": terminal, "y": y } }));
                        }
                        let reply = self.host.send("commands.batch", json!({ "commands": commands, "label": label }));
                        self.ide.edits.push((function.to_owned(), reply, None));
                    }
                }
                // A constant written on a terminal made a named constant: off its terminal, by a drag or by the context menu,
                // by its corner, or by a wire from its dot to a second input (notation 2.6, 2.7): one step.
                Intent::NamedConstant { value, name, at, within, first, second, size, replace, accept_mismatch } => {
                    if let Some(file) = file_of(view, function) {
                        let arms = match &second {
                            Some(second) => {
                                let given = insert::constant_value(&value, &self.ide.callables.catalog);
                                self.ide.first_arms(function, &file, (&second.0, second.1.as_deref()), given.as_ref(), None)
                            }
                            None => Vec::new(),
                        };
                        let rules = (replace, accept_mismatch);
                        let mut batch = named_constant_batch(&file, &value, &name, at, &within, &first, second.as_ref(), size, rules);
                        if let Some(commands) = batch.get_mut("commands").and_then(Value::as_array_mut) {
                            commands.extend(arms);
                        }
                        let reply = self.host.send("commands.batch", batch);
                        self.ide.edits.push((function.to_owned(), reply, None));
                    }
                }
                // A named constant brought back onto its terminal, by a drag or by the context menu (notation 2.6, 2.7): one
                // step.
                Intent::PutBack { constant, to, arm, value } => {
                    if let Some(file) = file_of(view, function) {
                        let reply = self.host.send("commands.batch", put_back_batch(&file, &constant, &to, arm.as_deref(), &value));
                        // An input has no label, so that of the constant goes with its line.
                        let label = self.ide.drawn.get(function).and_then(|drawn| drawn.canvas.label_of(&constant));
                        let label = label.map(|label| Then::SayLabelGone(label.to_owned()));
                        self.ide.edits.push((function.to_owned(), reply, label));
                    }
                }
                Intent::ResizeConstant { constant, size, at: None } => {
                    self.ide.send_edit(self.host, view, function, "node.resize", json!({ "node": constant, "size": [size.0, size.1] }));
                }
                // By its left edge: its place too, one step.
                Intent::ResizeConstant { constant, size, at: Some(at) } => {
                    if let Some(file) = file_of(view, function) {
                        let reply = self.host.send("commands.batch", widen_batch(&file, &constant, at, size));
                        self.ide.edits.push((function.to_owned(), reply, None));
                    }
                }
                Intent::ClearConstant { to, arm } => {
                    self.ide.send_edit(self.host, view, function, "input.clear_constant", insert::with_arm(json!({ "to": to }), arm.as_deref()));
                }
                // An element named, or cleared to the hole `?` (#525).
                Intent::SetElement { to, element } => {
                    self.ide.send_edit(self.host, view, function, "input.set_element", json!({ "to": to, "element": element }));
                }
                // The bottom edge of a variadic call or an array, or "Remove value" (notation 2.6): one step.
                Intent::Values { to, add, remove, label } => {
                    self.ide.send_values(self.host, view, function, &to, add, &remove, &label);
                }
                Intent::RemoveTerminal { terminal } => {
                    self.ide.send_edit(self.host, view, function, "signature.remove", json!({ "terminal": terminal }));
                }
                Intent::MoveTerminal { terminal, y } => {
                    self.ide.send_edit(self.host, view, function, "terminal.move", json!({ "terminal": terminal, "y": y }));
                }
                // The file of the function called, not the one shown: every call to it changes (notation 2.4).
                Intent::BlockTerminal { file, terminal, side, place } => {
                    let params = json!({ "file": file, "terminal": terminal, "side": side, "place": place });
                    self.ide.send_block(self.host, view, function, &file, "block.set_terminal", params);
                }
                // "Go to definition", a double-click on a call (notation 2.6).
                Intent::Open { function } => match self.ide.opening(view, function) {
                    Ok(asked) => self.asked.push(asked),
                    Err(why) => self.ide.say(why),
                },
                Intent::Uses { function } => self.asked.push(search::Sought::Function(function).asked()),
                Intent::Help(about) => {
                    let topic = match about {
                        Helped::OpenWire => help_on::Topic::OpenWire,
                        Helped::Terminal(terminal) => help_on::Topic::terminal(function, terminal),
                        Helped::Selection(selection) => help_on::Topic::Selected(labcraft_engine::view::Selection {
                            function: function.to_owned(),
                            nodes: selection.nodes,
                            wires: selection.wires,
                            terminals: selection.terminals,
                            elements: Vec::new(),
                        }),
                    };
                    self.asked.push(panels::Asked::Help(Box::new(topic)));
                }
                Intent::ResetBlock { file } => {
                    self.ide.send_block(self.host, view, function, &file, "block.reset", json!({ "file": file }));
                }
                Intent::PickType { terminal } => {
                    if let Some(file) = file_of(view, function) {
                        self.ide.open_types(view, &file, &terminal, types::Purpose::Set);
                    }
                }
                // A new terminal named with no type: the list of types (decision of the owner, 2026-11-19).
                Intent::Field { kind: labcraft_editor::FieldKind::AddTerminal { input }, text } if !types::has_type(&text) => {
                    if let Some(file) = file_of(view, function) {
                        let (name, default) = types::name_and_default(&text);
                        if !name.is_empty() {
                            let side = if input { "input" } else { "output" };
                            self.ide.open_types(view, &file, &format!("{side} {name}"), types::Purpose::Add { default });
                        }
                        // The list of types takes the keyboard when it opens; otherwise it comes back to the canvas.
                        if let Some(drawn) = self.ide.drawn.get_mut(function) {
                            if self.ide.types.is_some() { drawn.canvas.hand_field_over() } else { drawn.canvas.close_field() }
                        }
                    }
                }
                // A constant written without a field: a boolean changed, a value picked (notation 2.7).
                Intent::Write { kind, text } => {
                    if let Some(file) = file_of(view, function) {
                        let (id, params) = field_command(&file, kind, &text, self.ide.settings.accept_mismatch);
                        self.ide.send_edit(self.host, view, function, id, params);
                    }
                }
                // The list of the values of a constant (notation 2.7), by its input or at the pointer.
                Intent::PickConstant { kind, ty, category, current, at } => {
                    if let Some(file) = file_of(view, function) {
                        let library = structures::library_in(&self.ide.callables.catalog, &file);
                        let callables = &self.ide.callables;
                        let values = picks::values(&callables.seen_from(Some(&file)), &callables.categories, &ty, category, &library);
                        let canvas = self.ide.canvas_focus.as_ref().filter(|(focused, _)| focused == function).map(|(_, id)| *id);
                        let at = at.or(self.ide.pointer).or_else(|| self.ide.canvas_rect.map(|rect| rect.center())).unwrap_or_default();
                        self.ide.picks = Some(picks::PickList::new((function.to_owned(), file), kind, values, current, at, canvas));
                    }
                }
                // A field in place written (notation 2.6).
                Intent::Field { kind, text } => match file_of(view, function) {
                    Some(file) => {
                        let (id, params) = field_command(&file, kind, &text, self.ide.settings.accept_mismatch);
                        let renames = renames(id, |key| params.get(key));
                        let line_node = renames.as_deref().and_then(|from| line_node_for_rename(view, function, from));
                        let reply = self.host.send(id, params);
                        self.ide.field_edits.push((function.to_owned(), reply, renames, line_node));
                    }
                    // Nothing sent: the field must not wait for an answer.
                    None => drawn_canvas_refused(self.ide, function),
                },
            }
        }
        if let Some((structure, arm)) = response.tab {
            self.asked
                .push(panels::Asked::Command("view.set_state".to_owned(), json!({ "function": function, "state": { "arms": { structure: arm } } })));
        }
        // An iteration chosen by a selector or on the values pinned of a wire (notation 6.1).
        if let Some((looped, iteration)) = response.iteration {
            self.asked.push(panels::Asked::Command(
                "view.set_state".to_owned(),
                json!({ "function": function, "state": { "iterations": { looped: iteration } } }),
            ));
        }
        at
    }

    /// The view `Block` (ide.md 3): the block of the drawing of the function, and the commands of the block it sends.
    fn block(&mut self, ui: &mut egui::Ui, function: &str, file: Option<&str>, theme: Theme) {
        let Some(drawing) = self.ide.drawn.get(function).and_then(|drawn| drawn.canvas.drawing().cloned()) else {
            centred(ui, egui::Label::new(RichText::new(tl!("Click to show this function")).weak()));
            return;
        };
        let Some(own) = drawing.block.as_deref() else {
            let why = tf!("This function has no block to show now: see {problems}", problems = tl!("Problems"));
            centred(ui, egui::Label::new(RichText::new(why).weak()));
            return;
        };
        let diagnostics = match (&self.view.report, file) {
            (Some(report), Some(file)) => block::diagnostics_of(report.diagnostics(), file, &own.manifest),
            _ => Vec::new(),
        };
        // The block of a function of a shipped library is shown, never edited (ide.md 4).
        let library = of_a_library(self.view, function);
        if let Some(why) = library {
            ui.label(RichText::new(kit_i18n::text(why)).weak());
        }
        let pane = self.ide.blocks.entry(function.to_owned()).or_default();
        pane.set_whole_pixels(self.ide.settings.whole_pixels);
        for asked in pane.show(ui, &drawing, theme, &diagnostics) {
            match (asked, library) {
                (block::Asked::Command(..), Some(why)) => self.ide.say(Said::kept_english(why)),
                (block::Asked::Command(id, params), None) => self.ide.send_edit(self.host, self.view, function, id, params),
                (block::Asked::Say(text), _) => self.ide.say(text),
            }
        }
    }

    /// The view `Panel` (ide.md 3): the front panel of the function, at its size, out of a run: its controls take no
    /// gesture. `diagram`: where the diagram is, in a split that shows it, for an element dragged onto it.
    fn panel(&mut self, ui: &mut egui::Ui, function: &str, diagram: Option<egui::Rect>, theme: Theme) -> KeysAt {
        let Some(drawing) = self.ide.drawn.get(function).and_then(|drawn| drawn.canvas.drawing().cloned()) else {
            centred(ui, egui::Label::new(RichText::new(tl!("Click to show this function")).weak()));
            return KeysAt::awaited(self.view.window_of(function).is_some_and(|window| !window.kept));
        };
        // The session gives the panel of the file now even when the function does not draw, on the drawing kept too (ide.md 3,
        // #611). With none, a function that does not draw says so, as the diagram does, and a bug of the tool as the view
        // `Block` does; one that draws waits for the drawing that holds its panel.
        let Some(elements) = drawing.panel.as_deref() else {
            let drawn = self.view.window_of(function).is_some_and(|window| window.drawn);
            let text = match (drawing.panel_failed, drawn) {
                (true, _) => tf!("This function has no panel to show now: see {problems}", problems = tl!("Problems")),
                (false, true) => tl!("Drawing…").to_owned(),
                (false, false) => tf!("This function is not drawn now: see {problems}", problems = tl!("Problems")),
            };
            centred(ui, egui::Label::new(RichText::new(text).weak()));
            return KeysAt::awaited(drawn && !drawing.panel_failed);
        };
        let editable = self.ide.panel_editable(self.view, function);
        if elements.is_empty() && !editable {
            centred(ui, egui::Label::new(RichText::new(tl!("No element on the panel.")).weak()));
            return KeysAt::Nowhere;
        }
        let theme = if theme == Theme::Dark { labcraft_panel::Theme::Dark } else { labcraft_panel::Theme::Light };
        // The values of the last run of the function, over its starting values: those of the run going, or kept after it. Merged
        // again only when an answer or the drawing changed: a `chart` of 100,000 values is not copied at each frame.
        let merged: Option<Arc<[labcraft_panel::Element]>> = match self.ide.panel_values(function) {
            Some(values) => {
                let key = (values.run.clone(), values.generation, drawing.clone());
                let same = |(run, generation, drawn): &MergedFrom| *run == key.0 && *generation == key.1 && Arc::ptr_eq(drawn, &key.2);
                match self.ide.panel_shown.get(function).filter(|(kept, _)| same(kept)) {
                    Some((_, merged)) => Some(merged.clone()),
                    None => {
                        let merged: Arc<[labcraft_panel::Element]> = elements
                            .iter()
                            .map(|element| match values.value(&element.name) {
                                Some(value) => labcraft_panel::Element {
                                    value: Some(value.clone()),
                                    text: values.text(&element.name).map(str::to_owned),
                                    ..element.clone()
                                },
                                None => element.clone(),
                            })
                            .collect();
                        self.ide.panel_shown.insert(function.to_owned(), (key, merged.clone()));
                        Some(merged)
                    }
                }
            }
            None => {
                self.ide.panel_shown.remove(function);
                None
            }
        };
        let shown = merged.as_deref().unwrap_or(elements);
        // While the run goes, and after it until every change it made is read.
        if self.ide.panel_values(function).is_some_and(|values| !values.ended())
            || self.ide.running.as_ref().is_some_and(|running| running.function == function)
        {
            self.ide.want_panel_values();
        }
        let operated = self.ide.operated_run(function);
        if editable {
            let selected = panel_selected(self.view, function);
            let pane = self.ide.panels.entry(function.to_owned()).or_default();
            // The field of the name of an element dropped, once the drawing holds it (ide.md 3).
            if let Some(element) = self.ide.panel_naming.get(function).filter(|element| elements.iter().any(|shown| shown.name == **element)) {
                pane.name(element, element);
                self.ide.panel_naming.remove(function);
            }
            let mut chosen = None;
            let keymap = &self.ide.keymap;
            let menu = |ui: &mut egui::Ui, names: &[String]| {
                chosen = panel_edit::menu(ui, names, elements, keymap).map(|chosen| (chosen, names.to_vec()));
                chosen.is_some()
            };
            // What is selected on the diagram beside lights the elements that it names (notation 3.1).
            let window = self.view.window_of(function).filter(|window| diagram.is_some() && window.selection.function == function);
            let lit = window.map(|window| drawing.elements_named_by(&window.selection.nodes, &window.selection.terminals)).unwrap_or_default();
            let diagram = diagram.map(|place| (drawing.function.as_str(), place));
            let (intents, response) =
                egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| pane.edit(ui, shown, theme, (selected, &lit), diagram, menu)).inner;
            // An empty panel says so, and how to fill it (decision 64 of the owner).
            if elements.is_empty() {
                let size = egui::vec2(response.rect.width().min(420.0), response.rect.height());
                let hint = egui::Rect::from_center_size(response.rect.center(), size);
                let says = tf!("No element on the panel. Drag one from the {palette}.", palette = tl!("Palette"));
                let label = egui::Label::new(RichText::new(says).weak()).selectable(false);
                ui.scope_builder(egui::UiBuilder::new().max_rect(hint), |ui| centred(ui, label));
            }
            // The panel is the document canvas of the view for the Craft runtime: Tab and the arrows are its own.
            craft_ui_contract::runtime::focus::host_canvas(ui.ctx(), response.id, keys::canvas_keys());
            if response.has_focus() {
                self.ide.panel_focus = Some((function.to_owned(), response.id));
                self.ide.panel_last = Some(function.to_owned());
            } else if self.ide.panel_focus.as_ref().is_some_and(|(focused, _)| focused == function) {
                self.ide.panel_focus = None;
            }
            if let Some(gesture) = self.ide.panels.get(function).and_then(labcraft_panel::Panel::gesture) {
                self.ide.canvas_gesture = Some(panel_gesture(gesture));
            }
            for intent in intents {
                self.ide.panel_intent(self.host, self.view, function, intent, elements);
            }
            if let Some((chosen, names)) = chosen {
                self.ide.panel_chose(self.host, self.view, function, elements, &names, chosen);
            }
            return KeysAt::View(response.id);
        }
        let pane = self.ide.panels.entry(function.to_owned()).or_default();
        let intents = egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| pane.show(ui, shown, theme, operated.is_some())).inner;
        // Out of a run in real time, no control is operated: the panel asks nothing.
        if let Some(run) = operated {
            for intent in intents {
                self.ide.set_element(self.host, &run, intent, None);
            }
        }
        KeysAt::Nowhere
    }

    /// The view `Text` of a file: of a function, or of a type, which has no diagram.
    fn text(&mut self, ui: &mut egui::Ui, function: Option<&str>, file: &str, theme: Theme) -> KeysAt {
        let dark = theme == Theme::Dark;
        // The lines of what is selected in the diagram, tinted (notation 2.5): a node, and a wire's line that gives it
        // and the lines that read it.
        let lines = function.and_then(|function| self.view.window_of(function)).map(selected_lines).unwrap_or_default();
        let select = theme.color("select.stroke");
        let tint = select.gamma_multiply(0.18);
        let tints: Vec<(usize, egui::Color32)> =
            lines.iter().filter_map(|&line| usize::try_from(line).ok()?.checked_sub(1)).map(|line| (line, tint)).collect();
        let editing = self.ide.texts.entry(file.to_owned()).or_insert_with(|| text::Editing::new(file));
        if editing.loading() {
            editing.update(self.host, self.view.checks, self.view.report.as_ref(), self.ide.now, false);
        }
        let drawing =
            function.and_then(|function| self.ide.drawn.get(function)).and_then(|drawn| drawn.canvas.drawing()).map(|drawing| drawing.as_ref());
        let known = text::Known { callables: &self.ide.callables.list, functions: &self.view.functions, types: &self.view.types, drawing };
        let mut find = self.ide.find.as_mut().filter(|find| find.in_text && find.file == file);
        let to = find.as_mut().filter(|_| !editing.loading()).and_then(|find| find.follow_text(&editing.code.field, self.ide.now));
        let select_place = |place: std::ops::Range<usize>| kit_text::Action::Select(kit_text::Selection { anchor: place.start, head: place.end });
        editing.act = to.map(select_place).or(editing.act.take());
        let places = find.as_ref().map_or(&[][..], |find| find.places());
        let under = if find.is_some() { find::ROOM } else { 0.0 };
        let said = editing.show(ui, (dark, select), text::Marks { tints: &tints, found: places, under }, &known, &self.ide.keymap);
        if let (Some(find), Some(area)) = (find, editing.area) {
            match find.show(ui, area, 0.0, self.ide.now) {
                Some(find::Asked::Close) => {
                    self.ide.find = None;
                    if let Some(id) = editing.field_id {
                        ui.memory_mut(|memory| memory.request_focus(id));
                    }
                }
                Some(asked) => {
                    let selected = editing.code.field.selection().range();
                    let from = if asked == find::Asked::Next { selected.end } else { selected.start };
                    if let Some(place) = find.go_in_text(asked, from) {
                        editing.act = Some(select_place(place));
                    }
                    ui.ctx().request_repaint();
                }
                None => {}
            }
        }
        // No field while the text is being read, and none when it could not be.
        let at = match editing.field_id {
            _ if editing.failure.is_some() => KeysAt::Nowhere,
            Some(id) if !editing.loading() => KeysAt::View(id),
            _ => KeysAt::Later,
        };
        if let Some(asked) = said.asked {
            editing.answer(self.host, asked);
        }
        let refused = if said.format { editing.format(self.host) } else { None };
        match said.definition.and_then(|found| going(self.view, file, found)) {
            Some(Going::Here(at)) => editing.reveal = Some(kit_text::offset_of(&editing.code.field, at)),
            Some(Going::Function(function)) => self.asked.push(panels::Asked::Show { function, preview: false }),
            Some(Going::Type { file }) => self.asked.push(panels::Asked::ShowFile { tab: Opened::Type(file), preview: false }),
            None if said.nowhere => self.ide.say(says!("Go to definition: no definition of a value, a function or a type of the project there")),
            None => {}
        }
        if let Some(why) = refused {
            self.ide.say(why);
        }
        if said.paste {
            self.ide.ask_paste_text(file.to_owned());
        }
        at
    }
}

#[cfg(test)]
mod field_tests {
    use super::*;
    use labcraft_editor::FieldKind;

    /// A pill dropped on a second input (notation 2.6, #280): the batch leaves the named constant `b2 = 1.0` read by both
    /// inputs, and one undo gives the file back as it was. Worked out by hand from spec 5.1 and commands.md 6.7.
    #[test]
    fn a_named_constant_from_a_pill_is_one_step() {
        let text = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64, z: f64) {\n    a = core.add(x, 1.0)\n    b = core.mul(x, 2.0)\n    y = a\n    z = b\n}\n";
        let mut session = session_of(text);
        let batch = named_constant_batch(
            "main.lcf",
            "1.0",
            "b2",
            Some((16, 8)),
            &labcraft_editor::InFrame::default(),
            &("a.b".to_owned(), None),
            Some(&("b.b".to_owned(), None)),
            None,
            (true, false),
        );
        session.execute("commands.batch", &batch).unwrap();
        let after = read(&mut session);
        for line in ["b2 = 1.0", "a = core.add(x, b2)", "b = core.mul(x, b2)"] {
            assert!(after.contains(line), "{line} in {after}");
        }
        session.execute("history.undo", &json!({})).unwrap();
        assert_eq!(read(&mut session), text);
    }

    /// Acceptance 0.8.0, scenario 4, point 3: the constant of `time.wait(200 ms)` dragged off its terminal gives
    /// `duration = 200 ms`, `time.wait(duration)` and a `node` entry, in one step; brought back, the first text, byte for
    /// byte. Its corner, on a text, writes its size in `layout` in the same step (notation 2.7, "Size").
    #[test]
    fn a_constant_goes_off_its_terminal_and_back_in_one_step_each() {
        let text = "labcraft 1\n\nuse time\n\nfn main() -> (err: error) {\n    err = time.wait(200 ms)\n}\n";
        let mut session = session_of(text);
        let within = labcraft_editor::InFrame::default();
        let first = ("err.duration".to_owned(), None);
        let off = named_constant_batch("main.lcf", "200 ms", "duration", Some((40, 64)), &within, &first, None, None, (false, false));
        assert_eq!(off.get("label"), Some(&json!("Move constant")));
        session.execute("commands.batch", &off).unwrap();
        let after = read(&mut session);
        for line in ["    duration = 200 ms\n", "    err = time.wait(duration)\n", "    node duration at (40, 64)\n"] {
            assert!(after.contains(line), "{line} in {after}");
        }
        let back = put_back_batch("main.lcf", "duration", "err.duration", None, "200 ms");
        session.execute("commands.batch", &back).unwrap();
        assert_eq!(read(&mut session), text);
        session.execute("history.undo", &json!({})).unwrap();
        assert_eq!(read(&mut session), after);
        // A text enlarged by its corner.
        let query = "labcraft 1\n\nuse string\n\nfn main() -> (line: string) {\n    line = string.concat(\"MEAS:VOLT:DC?\", \"A\")\n}\n";
        session.execute("file.write", &json!({ "path": "main.lcf", "text": query })).unwrap();
        let first = ("line.parts.0".to_owned(), None);
        let corner =
            named_constant_batch("main.lcf", "\"MEAS:VOLT:DC?\"", "parts", Some((40, 32)), &within, &first, None, Some((120, 32)), (false, false));
        assert_eq!(corner.get("label"), Some(&json!("Enlarge constant")));
        session.execute("commands.batch", &corner).unwrap();
        let after = read(&mut session);
        for line in ["    parts = \"MEAS:VOLT:DC?\"\n", "    line = string.concat(parts, \"A\")\n", "    node parts at (40, 32) size (120, 32)\n"] {
            assert!(after.contains(line), "{line} in {after}");
        }
    }

    /// Notation 2.7, "Size": the left edge of a named constant dragged 16 left writes its place and its size on its line of
    /// `layout`, in one step, which undo takes back byte for byte; also for one that had no line.
    #[test]
    fn the_left_edge_of_a_constant_is_one_step() {
        let start = "labcraft 1\n\nfn main() -> (y: string) {\n    k = \"SYST:REM\"\n    y = k\n}\n";
        let placed = format!("{start}\nlayout {{\n    node k at (40, 32) size (80, 16)\n}}\n");
        for text in [start.to_owned(), placed] {
            let mut session = session_of(&text);
            session.execute("commands.batch", &widen_batch("main.lcf", "k", (24, 32), (96, 16))).unwrap();
            assert_eq!(read(&mut session), format!("{start}\nlayout {{\n    node k at (24, 32) size (96, 16)\n}}\n"));
            session.execute("history.undo", &json!({})).unwrap();
            assert_eq!(read(&mut session), text);
        }
    }

    /// A session over a project of one file, `main.lcf`, holding `text`.
    fn session_of(text: &str) -> labcraft_engine::Session {
        let memory = std::sync::Arc::new(labcraft_engine::Memory::new());
        memory.put("/p/main.lcf", text);
        let config = labcraft_engine::Config {
            root: std::path::PathBuf::from("/p"),
            lib_paths: Vec::new(),
            limits: labcraft_types::Limits::default(),
            shipped: labcraft_engine::Shipped::default(),
            natives: Vec::new(),
            clock: std::sync::Arc::new(labcraft_engine::Still),
            process: 0,
        };
        labcraft_engine::Session::new(memory, config, false).unwrap()
    }

    /// The lines that the code highlights for a wire (notation 2.5): for one branch, the line that reads it; for the whole
    /// value, the line that gives it and each that reads it. The lines are counted in the text by hand.
    #[test]
    fn a_branch_selected_highlights_the_line_that_reads_it() {
        let text = "labcraft 1\n\nuse core\n\nfn main(raw: f64) -> (a: f64, v: f64[V]) {\n    m = core.neg(raw)\n    a = core.mul(m, 2.0)\n    v = core.with_unit(m, [V])\n}\n";
        let mut session = session_of(text);
        session.with_window();
        session.execute("view.open", &json!({ "folder": "." })).unwrap();
        session.execute("view.show_function", &json!({ "function": "main" })).unwrap();
        let mut lines_of = |wires: &[&str]| {
            session.execute("view.select", &json!({ "function": "main", "wires": wires })).unwrap();
            selected_lines(&session.view().main).into_iter().collect::<Vec<u32>>()
        };
        assert_eq!(lines_of(&["m -> v.x"]), [8]);
        assert_eq!(lines_of(&["m -> a.a"]), [7]);
        assert_eq!(lines_of(&["m -> a.a", "m -> v.x"]), [6, 7, 8]);
        assert!(lines_of(&[]).is_empty());
        // A branch to what a body gives its structure, `next i`, reaches no node: the line of `m`.
        let text = "labcraft 1\n\nuse core\n\nfn main() -> (n: f64) {\n    n = loop carry i = 0.0 {\n        m = core.add(i, 1.0)\n        done = core.ge(m, 3.0)\n        next i = m\n        until done\n    }\n}\n";
        let mut session = session_of(text);
        session.with_window();
        session.execute("view.open", &json!({ "folder": "." })).unwrap();
        session.execute("view.show_function", &json!({ "function": "main" })).unwrap();
        session.execute("view.select", &json!({ "function": "main", "wires": ["m -> n.next.i"] })).unwrap();
        assert_eq!(selected_lines(&session.view().main).into_iter().collect::<Vec<u32>>(), [7]);
    }

    /// The text of `main.lcf`.
    fn read(session: &mut labcraft_engine::Session) -> String {
        let read = session.execute("file.read", &json!({ "path": "main.lcf" })).unwrap();
        read.get("text").and_then(Value::as_str).unwrap_or_default().to_owned()
    }

    /// Notation 2.7, "Size": the field of an element of an enlarged array writes that element alone; the field of its `+`
    /// adds one, in one step, which undo takes back byte for byte; the array keeps its size and stays a constant.
    #[test]
    fn an_element_of_an_enlarged_array_is_edited_and_added() {
        let text =
            "labcraft 1\n\nfn main() -> (y: [f64]) {\n    k = [1.0, 2.0, 3.0]\n    y = k\n}\n\nlayout {\n    node k at (40, 32) size (80, 64)\n}\n";
        let mut session = session_of(text);
        let (id, params) = field_command("main.lcf", FieldKind::Element { to: "k.1".to_owned() }, "9.5", false);
        session.execute(id, &params).unwrap();
        assert_eq!(read(&mut session), text.replace("[1.0, 2.0, 3.0]", "[1.0, 9.5, 3.0]"));
        let (id, params) = field_command("main.lcf", FieldKind::AddElement { array: "k".to_owned(), place: 3 }, "4.5", false);
        assert_eq!(id, "commands.batch");
        session.execute(id, &params).unwrap();
        assert_eq!(read(&mut session), text.replace("[1.0, 2.0, 3.0]", "[1.0, 9.5, 3.0, 4.5]"));
        session.execute("history.undo", &json!({})).unwrap();
        assert_eq!(read(&mut session), text.replace("[1.0, 2.0, 3.0]", "[1.0, 9.5, 3.0]"));
    }

    /// The command of each field in place (notation 2.6, commands.md 6.7), written by hand.
    #[test]
    fn each_field_sends_its_command() {
        let rename = field_command("f.lcf", FieldKind::Rename { value: "a".to_owned() }, "c", false);
        assert_eq!(rename, ("value.rename", json!({ "file": "f.lcf", "value": "a", "name": "c" })));
        let label = field_command("f.lcf", FieldKind::Label { line: 7 }, "#scale", false);
        assert_eq!(label, ("node.set_label", json!({ "file": "f.lcf", "line": 7, "label": "#scale" })));
        let set = field_command("f.lcf", FieldKind::Constant { to: "a.b".to_owned(), arm: None, held: false }, "5 V", true);
        assert_eq!(set, ("input.set_constant", json!({ "file": "f.lcf", "to": "a.b", "value": "5 V", "replace": true, "accept_mismatch": true })));
        let clear = field_command("f.lcf", FieldKind::Constant { to: "a.b".to_owned(), arm: None, held: true }, "", false);
        assert_eq!(clear, ("input.clear_constant", json!({ "file": "f.lcf", "to": "a.b" })));
        let named = field_command("f.lcf", FieldKind::NamedConstant { constant: "limit".to_owned() }, "250 V", false);
        assert_eq!(named, ("constant.set", json!({ "file": "f.lcf", "constant": "limit", "value": "250 V" })));
        // The editor gives the template quoted (#778).
        let template = field_command("f.lcf", FieldKind::Template { node: "text".to_owned() }, "\"{v} V\"", false);
        assert_eq!(template, ("node.set_template", json!({ "file": "f.lcf", "node": "text", "template": "\"{v} V\"" })));
        // The parts of a structure (notation 2.6).
        let arm = field_command("f.lcf", FieldKind::AddArm { structure: "m".to_owned() }, "1, 3..=5", false);
        assert_eq!(arm, ("structure.add_arm", json!({ "file": "f.lcf", "structure": "m", "patterns": "1, 3..=5" })));
        let patterns = field_command("f.lcf", FieldKind::Patterns { structure: "m".to_owned(), arm: "_".to_owned() }, "2", false);
        assert_eq!(patterns, ("structure.set_patterns", json!({ "file": "f.lcf", "structure": "m", "arm": "_", "patterns": "2" })));
        let carry = |text: &str| field_command("f.lcf", FieldKind::AddCarry { structure: "#l".to_owned() }, text, false).1;
        assert_eq!(carry("acc = 0 V"), json!({ "file": "f.lcf", "structure": "#l", "name": "acc", "initial": "0 V" }));
        assert_eq!(carry("acc: f64 = ?"), json!({ "file": "f.lcf", "structure": "#l", "name": "acc", "type": "f64" }));
        assert_eq!(carry("n: i32 = x"), json!({ "file": "f.lcf", "structure": "#l", "name": "n", "initial": "x", "type": "i32" }));
        assert_eq!(carry("acc"), json!({ "file": "f.lcf", "structure": "#l", "name": "acc" }));
        // The signature (notation 2.4).
        let terminal = |kind: FieldKind, text: &str| field_command("f.lcf", kind, text, false);
        assert_eq!(
            terminal(FieldKind::TerminalName { terminal: "input x".to_owned() }, "volts"),
            ("signature.rename", json!({ "file": "f.lcf", "terminal": "input x", "name": "volts" }))
        );
        assert_eq!(
            terminal(FieldKind::TerminalDefault { terminal: "input x".to_owned() }, "2 V"),
            ("signature.set_default", json!({ "file": "f.lcf", "terminal": "input x", "default": "2 V" }))
        );
        assert_eq!(
            terminal(FieldKind::TerminalDefault { terminal: "input x".to_owned() }, ""),
            ("signature.set_default", json!({ "file": "f.lcf", "terminal": "input x", "default": null }))
        );
        assert_eq!(terminal(FieldKind::FunctionName, "twice"), ("function.rename", json!({ "file": "f.lcf", "name": "twice" })));
        let add = |input: bool, text: &str| terminal(FieldKind::AddTerminal { input }, text).1;
        assert_eq!(add(true, "gain: f64 = 2"), json!({ "file": "f.lcf", "terminal": "input gain", "type": "f64", "default": "2" }));
        assert_eq!(add(false, "count : i64"), json!({ "file": "f.lcf", "terminal": "output count", "type": "i64" }));
        assert_eq!(add(true, "gain"), json!({ "file": "f.lcf", "terminal": "input gain" }));
    }
}

/// `params` with the height `y` that a new output takes on the edge of its structure, when it takes one.
fn at_the_height(mut params: Value, y: Option<i64>) -> Value {
    if let (Some(object), Some(y)) = (params.as_object_mut(), y) {
        object.insert("y".to_owned(), json!(y));
    }
    params
}

/// The output `name` that `structure` gives with a hole, then its wire to the input `to` (of the arm, replacing, its type accepted), in one step.
fn asked_output_batch(
    file: &str,
    (structure, made): (&str, &labcraft_editor::Made),
    (name, y): (&str, Option<i64>),
    (to, arm, replace, accept_mismatch): (&str, Option<&str>, bool, bool),
) -> Value {
    use labcraft_editor::Made;
    let hole = json!({ "file": file, "structure": structure, "name": name, "value": "?" });
    let (id, add) = match made {
        Made::Collect => ("structure.add_collect", hole),
        Made::Last => ("structure.add_last", hole),
        Made::Yield { arm } => ("structure.add_yield", insert::with_arm(hole, Some(arm))),
        // So that a `loop` stops on it (spec 6.3); its `next` is the hole.
        Made::Carry => ("structure.add_carry", json!({ "file": file, "structure": structure, "name": name, "initial": "none" })),
    };
    let connect = json!({ "file": file, "from": name, "to": to, "replace": replace, "accept_mismatch": accept_mismatch });
    let commands = json!([
        { "id": id, "params": at_the_height(add, y) },
        { "id": "wire.connect", "params": insert::with_arm(connect, arm) },
    ]);
    json!({ "commands": commands, "label": "Add output" })
}

/// The hole `name = ?` in the frame `within`, which enters `structure` at the height `y`, then its wire to the input `to` (of the arm, replacing),
/// in one step.
fn asked_input_batch(
    file: &str,
    (structure, within): (&str, &labcraft_editor::InFrame),
    (name, y): (&str, i64),
    (to, arm, replace): (&str, Option<&str>, bool),
) -> Value {
    let hole = insert::within(json!({ "file": file, "name": name, "value": "?" }), within);
    let connect = json!({ "file": file, "from": name, "to": to, "replace": replace });
    let commands = json!([
        { "id": "constant.add", "params": hole },
        { "id": "wire.enter", "params": { "file": file, "from": name, "structure": structure, "y": y } },
        { "id": "wire.connect", "params": insert::with_arm(connect, arm) },
    ]);
    json!({ "commands": commands, "label": "Add input" })
}

/// A gesture of the canvas, as the session names it (architecture 12.5).
fn engine_gesture(gesture: labcraft_editor::Gesture) -> labcraft_engine::Gesture {
    match gesture {
        labcraft_editor::Gesture::Rectangle => labcraft_engine::Gesture::Rectangle,
        labcraft_editor::Gesture::Move => labcraft_engine::Gesture::Move,
        labcraft_editor::Gesture::Wire => labcraft_engine::Gesture::Wire,
        labcraft_editor::Gesture::Route => labcraft_engine::Gesture::Route,
        labcraft_editor::Gesture::Resize => labcraft_engine::Gesture::Resize,
    }
}

/// The gesture of a panel, as `view.get_state` names it (commands.md 9.1).
fn panel_gesture(gesture: &str) -> labcraft_engine::Gesture {
    match gesture {
        "rectangle" => labcraft_engine::Gesture::Rectangle,
        "move" => labcraft_engine::Gesture::Move,
        "resize" => labcraft_engine::Gesture::Resize,
        _ => labcraft_engine::Gesture::Field,
    }
}

#[cfg(test)]
mod prefs_tests {
    use super::{Prefs, keyed};
    use serde_json::json;

    /// A layout that the docking no longer reads (here a node it does not know, as an earlier LabCraft could write) is
    /// none, and the settings, the recent insertions and the place of a detached window beside it stay.
    #[test]
    fn a_layout_that_does_not_read_leaves_the_other_settings() {
        let saved = json!({
            "layout": { "version": 2, "root": { "Splitter": { "axis": "Sideways" } } },
            "settings": { "appearance.theme": "dark" },
            "recent": ["core.add"],
            "detached": { "rect": [10.0, 20.0, 300.0, 200.0] },
        });
        let prefs: Prefs = serde_json::from_value(saved).expect("the settings read");
        assert_eq!(prefs.layout, None);
        assert_eq!(prefs.settings.get("appearance.theme"), Some(&json!("dark")));
        assert_eq!(prefs.recent, ["core.add"]);
        assert_eq!(prefs.detached.map(|place| place.rect), Some([10.0, 20.0, 300.0, 200.0]));
    }

    /// The settings of an earlier LabCraft, kept as fields, go into the keys once: a value that is the default is not
    /// written, and a key already there wins (commands.md 9.7).
    #[test]
    fn the_fields_of_an_earlier_labcraft_become_keys_once() {
        let earlier = r#"{ "dark": true, "look": "studio", "drag_pans": true, "mark_fixed": false, "preview_tabs": true }"#;
        let mut prefs: Prefs = serde_json::from_str(earlier).unwrap();
        prefs.settings.insert(keyed::DRAG_PANS.to_owned(), json!(false));
        assert!(prefs.take_fields());
        assert_eq!(prefs.settings.get(keyed::THEME), Some(&json!("dark")));
        assert_eq!(prefs.settings.get(keyed::MARK_FIXED), Some(&json!(false)));
        assert_eq!(prefs.settings.get(keyed::DRAG_PANS), Some(&json!(false)), "the key already there");
        assert!(!prefs.settings.contains_key(keyed::LOOK) && !prefs.settings.contains_key(keyed::PREVIEW_TABS), "defaults");
        assert!(!prefs.take_fields(), "once");
        let mut light: Prefs = serde_json::from_str(r#"{ "dark": false, "reduced_motion": false }"#).unwrap();
        light.take_fields();
        let kept = json!({ "appearance.theme": "light", "appearance.reduced_motion": false });
        assert_eq!(serde_json::Value::Object(light.settings), kept, "they can be a choice of the user, over what the system asks for");
        let written = serde_json::to_value(&prefs).unwrap();
        assert!(written.get("dark").is_none() && written.get("fields_taken") == Some(&json!(true)), "{written}");
    }
}

#[cfg(test)]
mod titled_tests {
    use super::titled;

    /// ide.md 3 and 8 (#1097), worked out by hand from the rule: a tab in preview says `◇` before the dot of an agent
    /// that edited it while it was not shown.
    #[test]
    fn a_preview_says_so_before_the_dot_of_an_agent() {
        let station = "station";
        assert_eq!(titled(station, false, ""), "station", "a tab that stays, untouched by an agent");
        assert_eq!(titled(station, true, ""), "station ●", "the dot of an agent");
        assert_eq!(titled(station, false, " ◇"), "station ◇", "a preview on its tab");
        assert_eq!(titled(station, true, " ◇"), "station ◇ ●", "the preview, then the dot");
    }
}

#[cfg(test)]
mod inserted_tests {
    use super::node_inserted;
    use serde_json::json;

    /// The node that an insertion named (commands.md 6.7, 9.3): `names.node` of `node.add` alone; in a `commands.batch`,
    /// that of its first `node.add`, under the name that a later command gave it, as a wire to an output of the function
    /// renames the value (notation 2.4). The replies are written by hand from commands.md 9.3.
    #[test]
    fn the_node_inserted_follows_the_renames_of_its_batch() {
        assert_eq!(node_inserted(&json!({ "names": { "node": "unitless" } })).as_deref(), Some("unitless"));
        let batch = |renamed: serde_json::Value| {
            json!({ "commands": [
                { "names": {}, "renamed": [] },
                { "names": { "node": "unitless" }, "renamed": [] },
                { "names": {}, "renamed": renamed },
            ] })
        };
        assert_eq!(node_inserted(&batch(json!([]))).as_deref(), Some("unitless"));
        let to_y = json!([{ "file": "main.lcf", "from": "other", "to": "z" }, { "file": "main.lcf", "from": "unitless", "to": "y" }]);
        assert_eq!(node_inserted(&batch(to_y)).as_deref(), Some("y"));
        assert_eq!(node_inserted(&json!({ "names": {} })), None);
    }
}
