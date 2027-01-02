//! The settings (`docs/commands.md`, 9.7): the keys, their values and defaults, the two stores, the user's and the
//! project's, and `settings.get` and `settings.set`. The store of the user is the host's to keep (its `settings.toml`,
//! [`read_keys`] and [`write_keys`], or the storage of a web page): the session holds its keys, and says when they change
//! ([`crate::view::Published::settings`], [`Session::on_user_settings`]). The store of the project is
//! `.labcraft/config.toml`, which the session reads and writes itself.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use serde_json::{Map, Value, json};

use crate::error::CommandError;
use crate::params::Params;
use crate::session::Session;
use crate::workspace::{Read, Workspace};

/// What a key takes, and its default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Bool(bool),
    /// One of the names, the default the second.
    Choice(&'static [&'static str], &'static str),
    /// A table: the name of a library → `"#RRGGBB"` (spec 11.3).
    LibraryColors,
    /// `"#RRGGBB"`, or none, the default (`null`): the theme's.
    Colour,
    /// A table: the name of an MCP client → a canonical folder → what the user kept for it (ide.md 8).
    Clients(Leaf),
    /// A function of the project, named as `view.show_function` names it, or `""` for none; the default is `""`.
    Function,
    /// A version of LabCraft, as its releases name it (`0.8.0`), or `""` for none; the default is `""`.
    Version,
}

/// What a table of MCP clients keeps for a client and a canonical folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leaf {
    /// `ai.policies`: for a client on the folder of a project, `ask`, `edits` or `all`.
    Policy,
    /// `ai.projects`: for a client started in a folder, the canonical folder of the project the user chose (mcp.md 1).
    Project,
}

impl Leaf {
    fn holds(self, value: &str) -> bool {
        match self {
            Leaf::Policy => POLICIES.contains(&value),
            Leaf::Project => !value.is_empty() && value.len() <= 4096,
        }
    }

    /// Why a table of folders, or a folder, or a value, is refused.
    fn refused(self, client: &str, folder: Option<&str>) -> String {
        match (self, folder) {
            (Leaf::Policy, None) => format!("`{client}` is a table of projects"),
            (Leaf::Project, None) => format!("`{client}` is a table of folders"),
            (Leaf::Policy, Some(project)) => format!("the policy of `{client}` on `{project}` is `ask`, `edits` or `all`"),
            (Leaf::Project, Some(folder)) => format!("the project of `{client}` started in `{folder}` is a folder of 1 to 4096 bytes"),
        }
    }
}

/// A key of the table of commands.md 9.7.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    /// `group.name`.
    pub id: &'static str,
    /// What the `Settings` dialog calls it (ide.md 2).
    pub title: &'static str,
    /// Its line of help.
    pub help: &'static str,
    pub kind: Kind,
    /// Whether a project may hold it (decision of the owner, 2026-11-20).
    pub project: bool,
}

pub const THEME: &str = "appearance.theme";
pub const LOOK: &str = "appearance.look";
pub const LANGUAGE: &str = "appearance.language";
pub const REDUCED_MOTION: &str = "appearance.reduced_motion";
pub const BLOCK_FILL: &str = "appearance.block_fill";
pub const LIBRARY_COLORS: &str = "appearance.library_colors";
pub const COLOR_BY_TYPE: &str = "appearance.color_by_type";
pub const CHANNEL_COLOR: &str = "appearance.channel_color";
pub const WHOLE_PIXELS: &str = "appearance.whole_pixels";
pub const STANDARD_EVERYWHERE: &str = "view.standard_everywhere";
pub const VALUES_SHOWN: &str = "view.values_shown";
pub const PREVIEW_TABS: &str = "view.preview_tabs";
pub const FUNCTIONS_IN_WINDOWS: &str = "view.functions_in_windows";
pub const CLICK_RAISES_WINDOW: &str = "view.click_raises_window";
pub const RESTORE_TABS: &str = "view.restore_tabs";
pub const SCROLL_BARS: &str = "view.scroll_bars";
pub const GESTURE_HINTS: &str = "view.gesture_hints";
pub const CONSTANT_NAMES: &str = "view.constant_names";
pub const DRAG_PANS: &str = "editor.drag_pans";
pub const FIX_EVERY_NODE: &str = "editor.fix_every_node";
pub const MARK_FIXED: &str = "editor.mark_fixed";
pub const REPLACE_WITH_ALT: &str = "editor.replace_with_alt";
pub const ACCEPT_MISMATCH: &str = "editor.accept_mismatch";
pub const DRAG_ON_WIRE: &str = "editor.drag_on_wire";
pub const DRAG_BETWEEN_FRAMES: &str = "editor.drag_between_frames";
pub const ROUTE_WITH_SHIFT_ALT: &str = "editor.route_with_shift_alt";
pub const AUTOPATCH: &str = "editor.autopatch";
pub const INTO_WIRE: &str = "editor.into_wire";
pub const RIGHT_CLICK: &str = "editor.right_click";
pub const CLICK_TERMINAL: &str = "editor.click_terminal";
pub const RECORD_VALUES: &str = "run.record_values";
pub const REAL_TIME: &str = "run.real_time";
pub const OPERATOR_WINDOW: &str = "panel.operator_window";
pub const AI_ENABLED: &str = "ai.enabled";
pub const AI_POLICIES: &str = "ai.policies";
pub const AI_PROJECTS: &str = "ai.projects";
pub const UPDATES_CHECK: &str = "updates.check";
pub const UPDATES_SKIPPED: &str = "updates.skipped";

/// The policies an agent attached to the IDE may have (ide.md 8), as `ai.policies` writes them.
pub const POLICIES: [&str; 3] = ["ask", "edits", "all"];

/// The groups, in the order of the dialog, each with its title.
pub const GROUPS: &[(&str, &str)] =
    &[("appearance", "Appearance"), ("view", "View"), ("editor", "Editor"), ("run", "Run"), ("panel", "Panel"), ("ai", "AI"), ("updates", "Updates")];

/// The keys under the heading `Advanced` of their group in the dialog, after its others.
pub const ADVANCED: &[&str] = &[WHOLE_PIXELS];

const fn key(id: &'static str, title: &'static str, help: &'static str, kind: Kind, project: bool) -> Key {
    Key { id, title, help, kind, project }
}

/// The keys, in the order of the table of commands.md 9.7.
pub const KEYS: &[Key] = &[
    key(THEME, "Theme", "The theme of the window and of the canvas.", Kind::Choice(&["light", "dark"], "light"), false),
    key(
        LOOK,
        "Look",
        "Studio: graphite and indigo. Lab: slate and teal. LabCraft: graphite and yellow.",
        Kind::Choice(&["studio", "lab", "labcraft"], "studio"),
        false,
    ),
    key(
        LANGUAGE,
        "Language",
        "The language of the window. Auto: that of the system. The messages of the checks and what the commands answer stay in English.",
        Kind::Choice(&["auto", "en", "fr"], "auto"),
        false,
    ),
    key(REDUCED_MOTION, "Reduced motion", "No glide when nodes move.", Kind::Bool(false), false),
    key(
        BLOCK_FILL,
        "Block fill",
        "Neutral draws every block in the neutral colours, whatever its file writes.",
        Kind::Choice(&["code", "neutral"], "code"),
        false,
    ),
    key(LIBRARY_COLORS, "Library colors", "The colour of a library's blocks, in place of the colour of its mask.", Kind::LibraryColors, false),
    key(
        COLOR_BY_TYPE,
        "Color wires by type",
        "The data wires, their terminals and their names in the colour of their family.",
        Kind::Bool(true),
        false,
    ),
    key(CHANNEL_COLOR, "Channel color", "The colour of the wires of a queue or a notifier, in place of the theme's.", Kind::Colour, false),
    key(
        WHOLE_PIXELS,
        "Whole pixels",
        "The wires and the outlines of the diagram on whole pixels, sharper on an ordinary screen. Off, exactly where the zoom puts them.",
        Kind::Bool(true),
        false,
    ),
    key(STANDARD_EVERYWHERE, "Standard view everywhere", "Every node in standard view, its terminals named.", Kind::Bool(false), false),
    key(VALUES_SHOWN, "Values on the wires", "The values of the last run on the wires.", Kind::Bool(true), false),
    key(
        PREVIEW_TABS,
        "Preview tabs",
        "A single click on a file opens it as a preview, unless every function has its window.",
        Kind::Bool(true),
        false,
    ),
    key(
        FUNCTIONS_IN_WINDOWS,
        "Every function in its window",
        "Each function and each type opens in a window of its own, and the window of the project is a narrow column. Not on the web.",
        Kind::Bool(false),
        false,
    ),
    key(
        CLICK_RAISES_WINDOW,
        "A click brings a window to the front",
        "While every function has its window, a single click in Project on one that is open brings its window to the front; the keyboard stays in Project.",
        Kind::Bool(true),
        false,
    ),
    key(
        RESTORE_TABS,
        "Reopen tabs and windows",
        "A project opens with the tabs and the windows that it had when it was last closed. Off, it opens on its first function. Not on the web.",
        Kind::Bool(true),
        false,
    ),
    key(
        SCROLL_BARS,
        "Scroll bars",
        "Auto: the scroll bars of the canvas show while the pointer is over it or the view moves. Always: whenever the diagram goes past the view.",
        Kind::Choice(&["auto", "always"], "auto"),
        false,
    ),
    key(
        GESTURE_HINTS,
        "Hints in the status bar",
        "With the pointer over a node, a wire or a terminal, the status bar names the gestures that act on it.",
        Kind::Bool(true),
        false,
    ),
    key(
        CONSTANT_NAMES,
        "Show constant names",
        "The name of every named constant beside it, those that a gesture gave included.",
        Kind::Bool(false),
        false,
    ),
    key(DRAG_PANS, "Drag on the empty canvas pans", "Off, a drag on the empty canvas selects with a rectangle.", Kind::Bool(false), true),
    key(FIX_EVERY_NODE, "Fix every node at the first move", "A move fixes every free node of the function.", Kind::Bool(false), true),
    key(MARK_FIXED, "Mark the fixed nodes", "A pin on each fixed node.", Kind::Bool(true), false),
    key(
        REPLACE_WITH_ALT,
        "Replace a wire only with Alt",
        "A wire dropped on an input that holds something replaces it only with Alt down.",
        Kind::Bool(false),
        true,
    ),
    key(ACCEPT_MISMATCH, "Accept a wire of the wrong type", "The wire is written, and the check reports it.", Kind::Bool(false), true),
    key(
        DRAG_ON_WIRE,
        "Drag on a wire",
        "Route: a drag moves its segment, and Alt with it starts a branch. Branch: the reverse.",
        Kind::Choice(&["route", "branch"], "route"),
        true,
    ),
    key(
        DRAG_BETWEEN_FRAMES,
        "Drag between frames",
        "Move: nodes dropped over another frame go into it, and Shift keeps them in theirs. Stay: the reverse.",
        Kind::Choice(&["move", "stay"], "move"),
        true,
    ),
    key(ROUTE_WITH_SHIFT_ALT, "Shift+Alt in place of Alt", "For a desktop that keeps Alt+drag.", Kind::Bool(false), true),
    key(AUTOPATCH, "Autopatch from the keyboard", "Quick insertion wires the new node to the selection.", Kind::Bool(true), true),
    key(INTO_WIRE, "Insert into a wire on a drop", "A node dropped on a wire goes into it.", Kind::Bool(true), true),
    key(
        RIGHT_CLICK,
        "Right-click on the empty canvas",
        "List: the list of the structures and the functions. Menu: a menu first, with Add a node and Paste.",
        Kind::Choice(&["list", "menu"], "list"),
        true,
    ),
    key(
        CLICK_TERMINAL,
        "Click on a terminal",
        "Select then wire: a first click selects the terminal, a second one starts a wire, each click on the canvas a bend. Wire: the first click does both. Select: a click only selects it.",
        Kind::Choice(&["select_then_wire", "wire", "select"], "select_then_wire"),
        true,
    ),
    key(RECORD_VALUES, "Record values", "A run records its values, its trace, for the wires.", Kind::Bool(false), false),
    key(REAL_TIME, "Real time", "A run of the window goes on the real clock; off, on the simulated clock.", Kind::Bool(true), false),
    key(OPERATOR_WINDOW, "Operator window", "The function whose operator window opens with the project.", Kind::Function, true),
    key(AI_ENABLED, "AI agents", "Off, no agent attaches to the window, and the window shows nothing of AI.", Kind::Bool(true), false),
    key(AI_POLICIES, "Policies of the agents", "The policy kept for an MCP client on a project.", Kind::Clients(Leaf::Policy), false),
    key(
        AI_PROJECTS,
        "Projects of the agents started elsewhere",
        "The project kept for an MCP client started in a folder that no window shows.",
        Kind::Clients(Leaf::Project),
        false,
    ),
    key(UPDATES_CHECK, "Check for updates", "Ask GitHub for a newer release at start and once a day.", Kind::Bool(true), false),
    key(UPDATES_SKIPPED, "Version skipped", "The release that Skip this version set aside: its button does not show.", Kind::Version, false),
];

/// Whether a key is one of the settings of AI and of the agents, which an agent neither reads nor writes (ide.md 8).
pub fn of_ai(id: &str) -> bool {
    id.starts_with("ai.")
}

/// Whether a key is one that an agent neither reads nor writes: those of AI and of the agents (ide.md 8), and those of
/// the checks for a newer version, about the computer (ide.md 2; decision of the owner, 2026-12-12).
pub fn refused_to_agents(id: &str) -> bool {
    of_ai(id) || id.starts_with("updates.")
}

/// The key `id`, if it is one.
pub fn find(id: &str) -> Option<&'static Key> {
    KEYS.iter().find(|key| key.id == id)
}

impl Key {
    /// Whether only a project holds it: a key that names a function of the folder means nothing in another project
    /// (decision of the owner, 2026-12-05).
    pub fn project_only(&self) -> bool {
        self.kind == Kind::Function
    }

    pub fn group(&self) -> &'static str {
        self.id.split_once('.').map_or(self.id, |(group, _)| group)
    }

    pub fn name(&self) -> &'static str {
        self.id.split_once('.').map_or(self.id, |(_, name)| name)
    }

    pub fn default_value(&self) -> Value {
        match self.kind {
            Kind::Bool(on) => Value::Bool(on),
            Kind::Choice(_, default) => Value::String(default.to_owned()),
            Kind::LibraryColors | Kind::Clients(_) => Value::Object(Map::new()),
            Kind::Function | Kind::Version => Value::String(String::new()),
            Kind::Colour => Value::Null,
        }
    }

    /// Why `value` is not one of this key, if it is not.
    pub fn refuses(&self, value: &Value) -> Option<String> {
        match self.kind {
            Kind::Bool(_) => (!value.is_boolean()).then(|| format!("`{}` is `true` or `false`", self.id)),
            Kind::Choice(names, _) => (!value.as_str().is_some_and(|name| names.contains(&name)))
                .then(|| format!("`{}` is one of {}", self.id, names.iter().map(|name| format!("`{name}`")).collect::<Vec<_>>().join(", "))),
            Kind::LibraryColors => library_colors_refused(value).map(|why| format!("`{}`: {why}", self.id)),
            Kind::Colour => (!value.is_null() && !value.as_str().is_some_and(|text| labcraft_graph::Rgb::parse(text).is_some()))
                .then(|| format!("`{}` is `\"#RRGGBB\"`, or `null` for the theme's", self.id)),
            Kind::Clients(leaf) => clients_refused(value, leaf).map(|why| format!("`{}`: {why}", self.id)),
            Kind::Function => (!value.as_str().is_some_and(|name| name.len() <= MAX_FUNCTION))
                .then(|| format!("`{}` is the name of a function, of at most {MAX_FUNCTION} bytes, or `\"\"`", self.id)),
            Kind::Version => (!value.as_str().is_some_and(|version| version.len() <= MAX_VERSION))
                .then(|| format!("`{}` is a version, of at most {MAX_VERSION} bytes, or `\"\"`", self.id)),
        }
    }
}

/// At most this many bytes in the name of a function of a setting, as in a path of the project.
const MAX_FUNCTION: usize = 4096;

/// At most this many bytes in a version of a setting *(proposed)*: a release names its own in a few.
const MAX_VERSION: usize = 64;

/// At most this many libraries in `appearance.library_colors` *(proposed)*.
const MAX_LIBRARIES: usize = 1_000;

fn library_colors_refused(value: &Value) -> Option<String> {
    let Some(libraries) = value.as_object() else { return Some("a table of libraries".to_owned()) };
    if libraries.len() > MAX_LIBRARIES {
        return Some(format!("at most {MAX_LIBRARIES} libraries"));
    }
    for (library, colour) in libraries {
        if library.is_empty() || library.len() > 256 {
            return Some("the name of a library holds 1 to 256 bytes".to_owned());
        }
        if !colour.as_str().is_some_and(|text| labcraft_graph::Rgb::parse(text).is_some()) {
            return Some(format!("`{library}` is `\"#RRGGBB\"`"));
        }
    }
    None
}

/// At most this many clients, and folders for each, in `ai.policies` and `ai.projects` *(proposed)*.
const MAX_POLICIES: usize = 1_000;

fn clients_refused(value: &Value, leaf: Leaf) -> Option<String> {
    let Some(clients) = value.as_object() else { return Some("a table of MCP clients".to_owned()) };
    if clients.len() > MAX_POLICIES {
        return Some(format!("at most {MAX_POLICIES} clients"));
    }
    for (client, folders) in clients {
        if client.is_empty() || client.len() > 256 {
            return Some("the name of a client holds 1 to 256 bytes".to_owned());
        }
        let Some(folders) = folders.as_object() else { return Some(leaf.refused(client, None)) };
        if folders.len() > MAX_POLICIES {
            let folders = if leaf == Leaf::Policy { "projects" } else { "folders" };
            return Some(format!("at most {MAX_POLICIES} {folders} for `{client}`"));
        }
        for (folder, kept) in folders {
            if folder.is_empty() || folder.len() > 4096 {
                let folder = if leaf == Leaf::Policy { "the folder of a project" } else { "a folder" };
                return Some(format!("{folder} holds 1 to 4096 bytes"));
            }
            if !kept.as_str().is_some_and(|kept| leaf.holds(kept)) {
                return Some(leaf.refused(client, Some(folder)));
            }
        }
    }
    None
}

/// What `table`, a table of MCP clients, keeps for `client` and `folder`, if it is one.
fn kept_in<'a>(table: &'a Value, leaf: Leaf, client: &str, folder: &str) -> Option<&'a str> {
    table.get(client)?.get(folder)?.as_str().filter(|kept| leaf.holds(kept))
}

/// What `table` keeps, each as client, folder and value, in the order of the table: those that [`kept_in`] gives.
fn all_kept(table: &Value, leaf: Leaf) -> Vec<(&str, &str, &str)> {
    let Some(clients) = table.as_object() else { return Vec::new() };
    clients
        .iter()
        .flat_map(|(client, folders)| {
            folders
                .as_object()
                .into_iter()
                .flatten()
                .filter_map(move |(folder, kept)| kept.as_str().filter(|kept| leaf.holds(kept)).map(|kept| (client.as_str(), folder.as_str(), kept)))
        })
        .collect()
}

/// `table` with `value` kept for `client` and `folder`.
fn keep_in(table: &Value, client: &str, folder: &str, value: &str) -> Value {
    let mut clients = table.as_object().cloned().unwrap_or_default();
    let folders = clients.entry(client.to_owned()).or_insert_with(|| json!({}));
    if !folders.is_object() {
        *folders = json!({});
    }
    if let Some(folders) = folders.as_object_mut() {
        folders.insert(folder.to_owned(), json!(value));
    }
    Value::Object(clients)
}

/// `table` without what it keeps for `client` and `folder`: a client left with nothing goes, and nothing left is `null`,
/// which takes the key out.
fn forget_in(table: &Value, client: &str, folder: &str) -> Value {
    let mut clients = table.as_object().cloned().unwrap_or_default();
    if let Some(folders) = clients.get_mut(client).and_then(Value::as_object_mut) {
        folders.remove(folder);
        if folders.is_empty() {
            clients.remove(client);
        }
    }
    if clients.is_empty() { Value::Null } else { Value::Object(clients) }
}

/// The policy that `ai.policies` keeps for `client` on the project at `project`, if it keeps one.
pub fn kept_policy<'a>(policies: &'a Value, client: &str, project: &str) -> Option<&'a str> {
    kept_in(policies, Leaf::Policy, client, project)
}

/// `policies`, a value of `ai.policies`, with `policy` kept for `client` on the project at `project`.
pub fn keep_policy(policies: &Value, client: &str, project: &str, policy: &str) -> Value {
    keep_in(policies, client, project, policy)
}

/// `policies` without the policy of `client` on the project at `project`.
pub fn forget_policy(policies: &Value, client: &str, project: &str) -> Value {
    forget_in(policies, client, project)
}

/// The policies that `policies` keeps, each as client, project and policy.
pub fn kept_policies(policies: &Value) -> Vec<(&str, &str, &str)> {
    all_kept(policies, Leaf::Policy)
}

/// The project that `ai.projects` keeps for `client` started in `folder`, if it keeps one.
pub fn kept_project<'a>(projects: &'a Value, client: &str, folder: &str) -> Option<&'a str> {
    kept_in(projects, Leaf::Project, client, folder)
}

/// `projects`, a value of `ai.projects`, with `project` kept for `client` started in `folder`.
pub fn keep_project(projects: &Value, client: &str, folder: &str, project: &str) -> Value {
    keep_in(projects, client, folder, project)
}

/// `projects` without the project of `client` started in `folder`.
pub fn forget_project(projects: &Value, client: &str, folder: &str) -> Value {
    forget_in(projects, client, folder)
}

/// The projects that `projects` keeps, each as client, folder and project.
pub fn kept_projects(projects: &Value) -> Vec<(&str, &str, &str)> {
    all_kept(projects, Leaf::Project)
}

/// Where the value of a key comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum From {
    Project,
    User,
    Default,
}

impl From {
    pub fn as_str(self) -> &'static str {
        match self {
            From::Project => "project",
            From::User => "user",
            From::Default => "default",
        }
    }
}

/// The keys of the two stores, `group.name` → a value that the key takes: what is wrong in a store is not here.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stores {
    pub user: Map<String, Value>,
    pub project: Map<String, Value>,
    /// What the system asks for, the default of a key of the user that the user did not set (architecture.md 11.5): the window
    /// puts it here, a session has none.
    pub system: Map<String, Value>,
    /// How many times the host gave the keys of the user ([`Session::set_user_settings`]). At 0, `user` is not theirs,
    /// and the window gives them; it knows from the count whether the session has taken the keys it gave last.
    pub given: u64,
    /// Why the file of the project does not read, and so gives no key ([`Session::read_project_settings_again`]).
    pub unread: Option<String>,
}

impl Stores {
    /// The keys of the user alone, as a window without a session holds them.
    pub fn of_user(keys: &Map<String, Value>) -> Stores {
        Stores { user: valid_keys(keys), given: 1, ..Stores::default() }
    }
}

impl Stores {
    /// The value of `key`, and where it comes from: the project, then the user, then the default.
    pub fn get(&self, key: &Key) -> (Value, From) {
        if key.project
            && let Some(value) = self.project.get(key.id)
        {
            return (value.clone(), From::Project);
        }
        match self.user.get(key.id).filter(|_| !key.project_only()) {
            Some(value) => (value.clone(), From::User),
            None => (self.default_of(key), From::Default),
        }
    }

    /// What `key` gives when no store holds it: what the system asks for, else its default.
    pub fn default_of(&self, key: &Key) -> Value {
        self.system.get(key.id).cloned().unwrap_or_else(|| key.default_value())
    }

    /// What every key gives, as the window and the drawings read it.
    pub fn values(&self) -> Values {
        let on = |id: &str| find(id).is_some_and(|key| self.get(key).0.as_bool().unwrap_or_default());
        let named = |id: &str| find(id).and_then(|key| self.get(key).0.as_str().map(str::to_owned)).unwrap_or_default();
        let mut library_colors = BTreeMap::new();
        if let Some(key) = find(LIBRARY_COLORS)
            && let Value::Object(libraries) = self.get(key).0
        {
            for (library, colour) in libraries {
                if let Some(colour) = colour.as_str().and_then(labcraft_graph::Rgb::parse) {
                    library_colors.insert(library, colour);
                }
            }
        }
        Values {
            dark: named(THEME) == "dark",
            look: named(LOOK),
            language: named(LANGUAGE),
            reduced_motion: on(REDUCED_MOTION),
            neutral_blocks: named(BLOCK_FILL) == "neutral",
            library_colors,
            by_type: on(COLOR_BY_TYPE),
            channel_color: find(CHANNEL_COLOR).and_then(|key| self.get(key).0.as_str().and_then(labcraft_graph::Rgb::parse)),
            whole_pixels: on(WHOLE_PIXELS),
            standard_everywhere: on(STANDARD_EVERYWHERE),
            values_shown: on(VALUES_SHOWN),
            preview_tabs: on(PREVIEW_TABS),
            functions_in_windows: on(FUNCTIONS_IN_WINDOWS),
            click_raises_window: on(CLICK_RAISES_WINDOW),
            restore_tabs: on(RESTORE_TABS),
            scroll_bars_always: named(SCROLL_BARS) == "always",
            gesture_hints: on(GESTURE_HINTS),
            constant_names: on(CONSTANT_NAMES),
            drag_pans: on(DRAG_PANS),
            fix_every_node: on(FIX_EVERY_NODE),
            mark_fixed: on(MARK_FIXED),
            replace_with_alt: on(REPLACE_WITH_ALT),
            accept_mismatch: on(ACCEPT_MISMATCH),
            branch_on_drag: named(DRAG_ON_WIRE) == "branch",
            stay_between_frames: named(DRAG_BETWEEN_FRAMES) == "stay",
            route_with_shift_alt: on(ROUTE_WITH_SHIFT_ALT),
            autopatch: on(AUTOPATCH),
            into_wire: on(INTO_WIRE),
            right_click_menu: named(RIGHT_CLICK) == "menu",
            click_terminal: match named(CLICK_TERMINAL).as_str() {
                "wire" => ClickTerminal::Wire,
                "select" => ClickTerminal::Select,
                _ => ClickTerminal::SelectThenWire,
            },
            record_values: on(RECORD_VALUES),
            real_time: on(REAL_TIME),
            ai: on(AI_ENABLED),
            update_checks: on(UPDATES_CHECK),
            skipped: named(UPDATES_SKIPPED),
        }
    }
}

/// The keys of a store that a host keeps (the user's), those it does not know or whose value is wrong left out.
pub fn valid_keys(keys: &Map<String, Value>) -> Map<String, Value> {
    keys.iter()
        .filter(|(id, value)| find(id).is_some_and(|key| !key.project_only() && key.refuses(value).is_none()))
        .map(|(id, value)| (id.clone(), value.clone()))
        .collect()
}

/// Writes `value` (`None`: takes the key out) in the keys of the user, as `settings.set` does with no project: the
/// start page, which has no session. What it held, or why the value is refused.
pub fn set_user(keys: &mut Map<String, Value>, id: &str, value: Option<Value>) -> Result<Option<Value>, String> {
    let Some(key) = find(id) else { return Err(format!("no setting has the key `{id}`")) };
    if key.project_only() {
        return Err(format!("`{id}` is the project's: only a project holds it"));
    }
    if let Some(value) = &value
        && let Some(why) = key.refuses(value)
    {
        return Err(why);
    }
    Ok(put_in(keys, key.id, value))
}

/// What a click on a terminal does, by `editor.click_terminal` (notation 2.6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClickTerminal {
    /// The first click selects it, a click on it once selected starts a wire.
    SelectThenWire,
    /// A click selects it and starts a wire.
    Wire,
    /// A click only selects it.
    Select,
}

/// What the keys give, typed.
#[derive(Clone, Debug, PartialEq)]
pub struct Values {
    pub dark: bool,
    pub look: String,
    /// `appearance.language`: `auto`, for that of the system, or a code.
    pub language: String,
    pub reduced_motion: bool,
    /// `appearance.block_fill` is `neutral`.
    pub neutral_blocks: bool,
    /// The `color` that the user gives the blocks of a library, by its name.
    pub library_colors: BTreeMap<String, labcraft_graph::Rgb>,
    /// `appearance.color_by_type`.
    pub by_type: bool,
    /// `appearance.channel_color`, none for the theme's.
    pub channel_color: Option<labcraft_graph::Rgb>,
    /// `appearance.whole_pixels`: the canvas paints on the whole pixels of the screen.
    pub whole_pixels: bool,
    pub standard_everywhere: bool,
    pub values_shown: bool,
    pub preview_tabs: bool,
    /// `view.functions_in_windows`: every function in its window (ide.md 9), where the desktop has windows.
    pub functions_in_windows: bool,
    /// `view.click_raises_window`: a click in `Project` on what has its window brings it to the front, while every function has
    /// its window (ide.md 9).
    pub click_raises_window: bool,
    /// `view.restore_tabs`: a project opens with the tabs and the windows that it had (ide.md 3).
    pub restore_tabs: bool,
    /// `view.scroll_bars` is `always`: the scroll bars of the canvas show whenever the diagram goes past the view.
    pub scroll_bars_always: bool,
    /// `view.gesture_hints`: the status bar names the gestures on what the pointer is over (notation 2.6).
    pub gesture_hints: bool,
    /// `view.constant_names`: every named constant with its name (notation 2.7).
    pub constant_names: bool,
    pub drag_pans: bool,
    pub fix_every_node: bool,
    pub mark_fixed: bool,
    pub replace_with_alt: bool,
    pub accept_mismatch: bool,
    /// `editor.drag_on_wire` is `branch`: a plain drag on a wire starts a branch, and Alt with it moves its segment.
    pub branch_on_drag: bool,
    /// `editor.drag_between_frames` is `stay`: nodes dropped over another frame stay in theirs, and Shift with the drop
    /// moves them into it.
    pub stay_between_frames: bool,
    pub route_with_shift_alt: bool,
    pub autopatch: bool,
    pub into_wire: bool,
    /// `editor.right_click` is `menu`: a right-click on the empty canvas opens a menu before the list (notation 2.7).
    pub right_click_menu: bool,
    /// `editor.click_terminal`: whether a click on a terminal selects it, starts a wire, or both (notation 2.7).
    pub click_terminal: ClickTerminal,
    pub record_values: bool,
    /// `run.real_time`: the clock of a run of the window (ide.md 2, #578); the operator window runs in real time whatever it is.
    pub real_time: bool,
    /// `ai.enabled`: the switch of AI (ide.md 8).
    pub ai: bool,
    /// `updates.check`: the desktop window asks for a newer release at start and once a day (ide.md 2).
    pub update_checks: bool,
    /// `updates.skipped`: the release that "Skip this version" set aside, `""` for none (ide.md 2).
    pub skipped: String,
}

impl Default for Values {
    fn default() -> Values {
        Stores::default().values()
    }
}

/// The store of the project, `.labcraft/config.toml`: read when the session opens, and again before each write, so
/// that a write changes only its key of the file as it is then.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ProjectFile;

/// The most that `.labcraft/config.toml` holds *(proposed)*.
const MAX_PROJECT_FILE: u64 = 1 << 20;

/// The store of the project, from its root.
pub const PROJECT_FILE: &str = ".labcraft/config.toml";

fn project_path(root: &Path) -> std::path::PathBuf {
    root.join(".labcraft").join("config.toml")
}

impl ProjectFile {
    /// The keys of `.labcraft/config.toml`, none when it is not there or does not read, and why it does not read.
    pub(crate) fn read(ws: &dyn Workspace, root: &Path) -> (Map<String, Value>, Option<String>) {
        match ProjectFile::doc(ws, root) {
            Ok(doc) => (doc.map(|doc| keys_in(&doc, |key| key.project)).unwrap_or_default(), None),
            Err(why) => (Map::new(), Some(why)),
        }
    }

    /// The file as TOML, none when it is not there; why it does not read, or is not in the project.
    fn doc(ws: &dyn Workspace, root: &Path) -> Result<Option<toml_edit::DocumentMut>, String> {
        toml_in_project(ws, root, PROJECT_FILE, MAX_PROJECT_FILE)
    }

    /// Writes `value` (`None`: takes the key out) in the file as it is now, the rest of it as it was, and makes
    /// `.labcraft` and its `.gitignore`. The keys the file then holds.
    fn write(ws: &Arc<dyn Workspace>, root: &Path, key: &Key, value: Option<&Value>) -> Result<Map<String, Value>, CommandError> {
        let mut doc = ProjectFile::doc(&**ws, root)
            .map_err(|why| {
                CommandError::new("file.unparsed", format!("`{PROJECT_FILE}` does not read as TOML ({why}): mend it, then set the key again"))
            })?
            .unwrap_or_default();
        put(&mut doc, key, value).map_err(|why| CommandError::new("file.unparsed", format!("`{PROJECT_FILE}`: {why}")))?;
        crate::runs::labcraft_folder(&**ws, root).map_err(|why| CommandError::new("file.unwritable", why))?;
        ws.write(&project_path(root), doc.to_string().as_bytes())
            .map_err(|error| CommandError::new("file.unwritable", format!("`{PROJECT_FILE}` cannot be written: {}", crate::walk::io_text(&error))))?;
        Ok(keys_in(&doc, |key| key.project))
    }
}

/// The file `shown`, from the root, as TOML, none when it is not there; why it does not read, holds over `max` bytes, or is not
/// in the project.
pub(crate) fn toml_in_project(ws: &dyn Workspace, root: &Path, shown: &str, max: u64) -> Result<Option<toml_edit::DocumentMut>, String> {
    let mut path = root.to_path_buf();
    path.extend(shown.split('/'));
    if ws.link_metadata(&path).is_err() {
        return Ok(None);
    }
    // Never through a link that leads out of the project, as for a write.
    if !crate::runs::in_place(ws, root, shown) {
        return Err("it leads out of the project through a link".to_owned());
    }
    let text = match ws.read(&path, max) {
        Ok(Read::Bytes(bytes)) => String::from_utf8(bytes).map_err(|_| "it is not UTF-8".to_owned())?,
        Ok(Read::TooLarge(size)) => return Err(format!("it holds {size} bytes, over {max}")),
        Err(error) => return Err(crate::walk::io_text(&error)),
    };
    text.parse::<toml_edit::DocumentMut>().map(Some).map_err(|error| error.message().to_owned())
}

/// The keys that `doc` holds, among those `taken` keeps, each with a value it takes.
fn keys_in(doc: &toml_edit::DocumentMut, taken: impl Fn(&Key) -> bool) -> Map<String, Value> {
    let mut keys = Map::new();
    for key in KEYS.iter().filter(|key| taken(key)) {
        let Some(value) = doc.get(key.group()).and_then(|group| group.get(key.name())).and_then(json_of) else { continue };
        if key.refuses(&value).is_none() {
            keys.insert(key.id.to_owned(), value);
        }
    }
    keys
}

/// Writes `value` in `doc` (`None`: takes the key out, and its table when it is left empty), the rest as it was.
fn put(doc: &mut toml_edit::DocumentMut, key: &Key, value: Option<&Value>) -> Result<(), String> {
    match value {
        Some(value) => {
            let Some(item) = toml_of(value) else { return Err(format!("`{}` has no value in TOML", key.id)) };
            // Implicit: a group of tables alone, as `ai`, has no header of its own.
            let group = doc.entry(key.group()).or_insert_with(|| {
                let mut table = toml_edit::Table::new();
                table.set_implicit(true);
                toml_edit::Item::Table(table)
            });
            let Some(group) = group.as_table_like_mut() else {
                return Err(format!("`{}` is not a table: mend it, then set the key again", key.group()));
            };
            // A value that does not change keeps its line as written, its comment with it.
            if group.get(key.name()).and_then(json_of).as_ref() != Some(value) {
                // `insert` formats the key and its value anew: the comment above the line and the one at its end are put back.
                let kept =
                    group.get_key_value(key.name()).map(|(held, old)| (held.leaf_decor().clone(), old.as_value().map(|old| old.decor().clone())));
                group.insert(key.name(), item);
                if let Some((above, end)) = kept {
                    if let Some(mut held) = group.key_mut(key.name()) {
                        *held.leaf_decor_mut() = above;
                    }
                    if let (Some(end), Some(new)) = (end, group.get_mut(key.name()).and_then(toml_edit::Item::as_value_mut)) {
                        *new.decor_mut() = end;
                    }
                }
            }
        }
        None => {
            let above = comment_above(doc, key);
            if let Some(group) = doc.get_mut(key.group()).and_then(toml_edit::Item::as_table_like_mut) {
                group.remove(key.name());
                if let Some((above, next)) = &above {
                    pass_on(doc, key, above, next.as_deref());
                }
                let commented = doc
                    .get(key.group())
                    .and_then(toml_edit::Item::as_table)
                    .and_then(|table| table.decor().prefix())
                    .and_then(toml_edit::RawString::as_str)
                    .is_some_and(|prefix| prefix.contains('#'));
                if doc.get(key.group()).and_then(toml_edit::Item::as_table_like).is_some_and(toml_edit::TableLike::is_empty) && !commented {
                    doc.remove(key.group());
                }
            }
        }
    }
    Ok(())
}

/// The comment above a key in its table, with the name of the key that follows it there: the comment stays when the key goes.
fn comment_above(doc: &toml_edit::DocumentMut, key: &Key) -> Option<(String, Option<String>)> {
    let table = doc.get(key.group())?.as_table_like()?;
    let above = table.get_key_value(key.name())?.0.leaf_decor().prefix()?.as_str()?;
    if !above.contains('#') {
        return None;
    }
    let mut names = table.iter().map(|(name, _)| name).skip_while(|name| *name != key.name()).skip(1);
    Some((above.to_owned(), names.next().map(str::to_owned)))
}

/// Puts the comment of a key taken out above what follows it: the next key of its table, else the next table, else the end
/// of the file.
fn pass_on(doc: &mut toml_edit::DocumentMut, key: &Key, above: &str, next: Option<&str>) {
    fn before(decor: &mut toml_edit::Decor, above: &str) {
        let held = decor.prefix().and_then(toml_edit::RawString::as_str).unwrap_or_default();
        decor.set_prefix(format!("{above}{held}"));
    }
    if let Some(next) = next {
        if let Some(mut held) = doc.get_mut(key.group()).and_then(toml_edit::Item::as_table_like_mut).and_then(|table| table.key_mut(next)) {
            before(held.leaf_decor_mut(), above);
        }
        return;
    }
    let group = key.group();
    let following = doc.iter_mut().skip_while(|(name, _)| *name != group).skip(1).find_map(|(_, item)| header_of(item));
    match following {
        Some(decor) => before(decor, above),
        None => {
            let trailing = format!("{above}{}", doc.trailing().as_str().unwrap_or_default());
            doc.set_trailing(trailing);
        }
    }
}

/// The decor of the first header written for `item`: its own, else (a table that has none, as `other` in `[other.deep]`) the
/// one of its first table below, or the first of an array of tables (`[[other]]`).
fn header_of(item: &mut toml_edit::Item) -> Option<&mut toml_edit::Decor> {
    match item {
        toml_edit::Item::Table(table) => {
            if table.is_dotted() {
                None
            } else if table.is_implicit() {
                table.iter_mut().find_map(|(_, item)| header_of(item))
            } else {
                Some(table.decor_mut())
            }
        }
        toml_edit::Item::ArrayOfTables(tables) => tables.iter_mut().next().map(toml_edit::Table::decor_mut),
        _ => None,
    }
}

/// The keys of the user that the text of their `settings.toml` holds (commands.md 9.7), or why it does not read.
pub fn read_keys(text: &str) -> Result<Map<String, Value>, String> {
    let doc = text.parse::<toml_edit::DocumentMut>().map_err(|error| error.message().to_owned())?;
    Ok(keys_in(&doc, |_| true))
}

/// The text of the `settings.toml` of the user once the keys went from `before` to `after`: each key that changed set
/// or taken out, the rest of the file as it was (comments, what LabCraft does not read, and the keys another process
/// wrote meanwhile); or why it does not read, and so is not written.
pub fn write_keys(text: &str, before: &Map<String, Value>, after: &Map<String, Value>) -> Result<String, String> {
    let mut doc = text.parse::<toml_edit::DocumentMut>().map_err(|error| error.message().to_owned())?;
    for key in KEYS {
        let value = after.get(key.id).filter(|value| key.refuses(value).is_none());
        if value != before.get(key.id).filter(|value| key.refuses(value).is_none()) {
            put(&mut doc, key, value)?;
        }
    }
    Ok(doc.to_string())
}

/// A value of TOML as JSON: a boolean, a string, a table of strings (`appearance.library_colors`), or a table of
/// tables of strings (`ai.policies`).
fn json_of(item: &toml_edit::Item) -> Option<Value> {
    json_within(item, 2)
}

fn json_within(item: &toml_edit::Item, tables: u32) -> Option<Value> {
    if let Some(table) = item.as_table_like() {
        let inner = tables.checked_sub(1)?;
        let mut map = Map::new();
        for (name, item) in table.iter() {
            let value = match item.as_str() {
                Some(text) => Value::String(text.to_owned()),
                None => json_within(item, inner).filter(Value::is_object)?,
            };
            map.insert(name.to_owned(), value);
        }
        return Some(Value::Object(map));
    }
    let value = item.as_value()?;
    if let Some(on) = value.as_bool() {
        return Some(Value::Bool(on));
    }
    value.as_str().map(|text| Value::String(text.to_owned()))
}

fn toml_of(value: &Value) -> Option<toml_edit::Item> {
    match value {
        Value::Bool(on) => Some(toml_edit::value(*on)),
        Value::String(text) => Some(toml_edit::value(text.as_str())),
        Value::Object(map) => {
            let mut table = toml_edit::Table::new();
            table.set_implicit(true);
            for (name, value) in map {
                let item = match value {
                    Value::Object(_) => toml_of(value)?,
                    _ => toml_edit::value(value.as_str()?),
                };
                table.insert(name, item);
            }
            Some(toml_edit::Item::Table(table))
        }
        _ => None,
    }
}

/// `settings.get`; `agent`: an agent asks, and the settings of AI are left out.
pub(crate) fn get(session: &Session, params: &Params, agent: bool) -> Result<Value, CommandError> {
    let stores = &session.settings.stores;
    let row = |key: &Key| {
        let (value, from) = stores.get(key);
        json!({ "key": key.id, "value": value, "from": from.as_str(), "project": key.project })
    };
    let rows: Vec<Value> = match params.get("key").and_then(Value::as_str) {
        Some(id) => vec![row(known(id)?)],
        None => KEYS.iter().filter(|key| !(agent && refused_to_agents(key.id))).map(row).collect(),
    };
    Ok(json!({ "settings": rows }))
}

fn known(id: &str) -> Result<&'static Key, CommandError> {
    find(id).ok_or_else(|| {
        let ids: Vec<&str> = KEYS.iter().map(|key| key.id).collect();
        let near: Vec<&str> = labcraft_runtime::simulation::nearest(id, &ids).into_iter().collect();
        CommandError::of("params.invalid", "key", format!("no setting has the key `{id}`")).expecting(&near)
    })
}

/// `settings.set`.
pub(crate) fn set(session: &mut Session, params: &Params) -> Result<Value, CommandError> {
    let key = known(params.text("key")?)?;
    let value = params.get("value").filter(|value| !value.is_null()).cloned();
    if let Some(value) = &value
        && let Some(why) = key.refuses(value)
    {
        return Err(CommandError::of("params.invalid", "value", why));
    }
    let project = params.get("scope").and_then(Value::as_str) == Some("project");
    if project && !key.project {
        return Err(CommandError::of("params.invalid", "scope", format!("`{}` is the user's: a project may not hold it", key.id)));
    }
    if !project && key.project_only() {
        return Err(CommandError::of("params.invalid", "scope", format!("`{}` is the project's: give `\"scope\": \"project\"`", key.id)));
    }
    let (scope, before) = if project {
        let ws = session.ws.clone();
        let root = session.root.clone();
        let keys = ProjectFile::write(&ws, &root, key, value.as_ref())?;
        session.wrote_now.push((PROJECT_FILE.to_owned(), None));
        let before = std::mem::replace(&mut session.settings.stores.project, keys).remove(key.id);
        session.settings.stores.unread = None;
        ("project", before)
    } else {
        ("user", write_user(session, key.id, value)?)
    };
    crate::view::settings_changed(session);
    Ok(json!({ "before": before.unwrap_or(Value::Null), "scope": scope }))
}

/// Writes a key of the user (`None` takes it out), kept by the host first: a store that cannot be written is not
/// changed. Gives what the store held.
pub(crate) fn write_user(session: &mut Session, id: &str, value: Option<Value>) -> Result<Option<Value>, CommandError> {
    let mut user = session.settings.stores.user.clone();
    let before = put_in(&mut user, id, value.clone());
    if let Some(keep) = &mut session.settings.keep {
        keep(&session.settings.stores.user, &user)?;
    }
    session.settings.stores.user = user;
    if let Some(drawn) = &mut session.settings.drawn {
        put_in(drawn, id, value);
    }
    Ok(before)
}

fn put_in(keys: &mut Map<String, Value>, id: &str, value: Option<Value>) -> Option<Value> {
    match value {
        Some(value) => keys.insert(id.to_owned(), value),
        None => keys.remove(id),
    }
}

/// Called with the keys of the user before and after each command that changes them: the host writes those that
/// changed, or says why it cannot (`file.unparsed`, `file.unwritable`), and the keys stay as they were.
pub type KeepUser = Box<dyn FnMut(&Map<String, Value>, &Map<String, Value>) -> Result<(), CommandError> + Send>;

/// What a session holds of the settings.
#[derive(Default)]
pub(crate) struct Held {
    pub(crate) stores: Stores,
    pub(crate) keep: Option<KeepUser>,
    /// The keys of the user that the view follows in a session that does not follow their store (the command line):
    /// those that its commands set. None: it follows `stores.user`.
    pub(crate) drawn: Option<Map<String, Value>>,
}

impl Held {
    pub(crate) fn read(ws: &dyn Workspace, root: &Path) -> Held {
        let (project, unread) = ProjectFile::read(ws, root);
        Held { stores: Stores { project, unread, ..Stores::default() }, keep: None, drawn: None }
    }

    /// The stores that the view follows.
    pub(crate) fn drawn(&self) -> Stores {
        match &self.drawn {
            Some(user) => Stores { user: user.clone(), ..self.stores.clone() },
            None => self.stores.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_is_a_group_and_a_name_its_default_taken() {
        for key in KEYS {
            // The settings of AI are listed with the switch of AI, not in a group of the dialog (ide.md 8).
            assert!(GROUPS.iter().any(|(group, _)| *group == key.group()) || of_ai(key.id), "{}", key.id);
            assert_eq!(key.refuses(&key.default_value()), None, "{}", key.id);
            assert_eq!(key.id.matches('.').count(), 1, "{}", key.id);
        }
    }

    /// `editor.drag_on_wire` on `branch` swaps the two drags on a wire (notation 2.6); `route` is the default.
    #[test]
    fn a_drag_on_a_wire_branches_only_on_branch() {
        let mut stores = Stores::default();
        assert!(!stores.values().branch_on_drag);
        stores.project.insert(DRAG_ON_WIRE.to_owned(), json!("branch"));
        assert!(stores.values().branch_on_drag);
        assert!(find(DRAG_ON_WIRE).unwrap().refuses(&json!("both")).is_some());
    }

    /// `editor.right_click` on `menu` opens a menu before the list (notation 2.7); `list` is the default.
    #[test]
    fn a_right_click_opens_a_menu_only_on_menu() {
        let mut stores = Stores::default();
        assert!(!stores.values().right_click_menu);
        stores.project.insert(RIGHT_CLICK.to_owned(), json!("menu"));
        assert!(stores.values().right_click_menu);
        assert!(find(RIGHT_CLICK).unwrap().refuses(&json!("palette")).is_some());
    }

    /// `editor.click_terminal` (notation 2.7): `select_then_wire` is the default (decision of the owner, 2026-12-20), and a
    /// project that says `wire` or `select` keeps it.
    #[test]
    fn a_click_on_a_terminal_selects_then_wires_but_on_wire_and_on_select() {
        let mut stores = Stores::default();
        assert_eq!(stores.values().click_terminal, ClickTerminal::SelectThenWire);
        for (value, means) in [("wire", ClickTerminal::Wire), ("select", ClickTerminal::Select), ("select_then_wire", ClickTerminal::SelectThenWire)]
        {
            stores.project.insert(CLICK_TERMINAL.to_owned(), json!(value));
            assert_eq!(stores.values().click_terminal, means);
        }
        assert!(find(CLICK_TERMINAL).unwrap().refuses(&json!("drag")).is_some());
    }

    /// `editor.drag_between_frames` on `stay` swaps the two drops over another frame (notation 2.4); `move` is the default.
    #[test]
    fn a_drop_over_another_frame_stays_only_on_stay() {
        let mut stores = Stores::default();
        assert!(!stores.values().stay_between_frames);
        stores.user.insert(DRAG_BETWEEN_FRAMES.to_owned(), json!("stay"));
        assert!(stores.values().stay_between_frames);
        assert!(find(DRAG_BETWEEN_FRAMES).unwrap().refuses(&json!("both")).is_some());
    }

    #[test]
    fn the_project_wins_for_a_key_it_may_hold_only() {
        let mut stores = Stores::default();
        stores.user.insert(DRAG_PANS.to_owned(), json!(false));
        stores.project.insert(DRAG_PANS.to_owned(), json!(true));
        stores.project.insert(THEME.to_owned(), json!("dark"));
        assert_eq!(stores.get(find(DRAG_PANS).unwrap()), (json!(true), From::Project));
        assert_eq!(stores.get(find(THEME).unwrap()), (json!("light"), From::Default));
        assert!(stores.values().drag_pans);
        assert!(!stores.values().dark);
    }

    /// What the system asks for is a default: a key that the user set wins, on the default of the table too.
    #[test]
    fn the_system_gives_the_default_of_a_key_until_the_user_sets_it() {
        let system = Map::from_iter([(THEME.to_owned(), json!("dark")), (REDUCED_MOTION.to_owned(), json!(true))]);
        let mut stores = Stores { system, ..Stores::default() };
        assert_eq!(stores.get(find(THEME).unwrap()), (json!("dark"), From::Default));
        assert!(stores.values().dark && stores.values().reduced_motion);
        stores.user.insert(THEME.to_owned(), json!("light"));
        assert_eq!(stores.get(find(THEME).unwrap()), (json!("light"), From::User));
        assert!(!stores.values().dark && stores.values().reduced_motion);
    }

    #[test]
    fn the_file_of_the_user_keeps_its_comments_and_loses_a_key_taken_out() {
        let text = "# mine\n[appearance]\ntheme = \"dark\" # night\nunknown = 1\n\n[editor]\ndrag_pans = true\n";
        let keys = read_keys(text).unwrap();
        assert_eq!(keys.get(THEME), Some(&json!("dark")));
        assert_eq!(keys.get(DRAG_PANS), Some(&json!(true)));
        let mut after = keys.clone();
        after.remove(DRAG_PANS);
        after.insert(LIBRARY_COLORS.to_owned(), json!({ "visa": "#2563EB" }));
        let written = write_keys(text, &keys, &after).unwrap();
        assert!(written.starts_with("# mine\n[appearance]\ntheme = \"dark\" # night\nunknown = 1\n"), "{written}");
        assert!(!written.contains("drag_pans") && !written.contains("[editor]"), "{written}");
        assert_eq!(read_keys(&written).unwrap(), after);
        assert!(write_keys("[appearance", &keys, &after).is_err(), "a file that does not read is not written over");
    }

    /// commands.md 9.7: "What else a file holds (comments, keys LabCraft does not know) stays as written." The texts expected are
    /// written by hand.
    #[test]
    fn a_value_that_changes_keeps_the_comments_of_its_line() {
        let text = "[editor]\n# the rule of the team\ndrag_pans = true # on\n# between\ndrag_between_frames = \"stay\" # as is\n";
        let before = read_keys(text).unwrap();
        let mut after = before.clone();
        after.insert(DRAG_PANS.to_owned(), json!(false));
        assert_eq!(
            write_keys(text, &before, &after).unwrap(),
            "[editor]\n# the rule of the team\ndrag_pans = false # on\n# between\ndrag_between_frames = \"stay\" # as is\n"
        );
        let mut after = before.clone();
        after.insert(DRAG_BETWEEN_FRAMES.to_owned(), json!("move"));
        assert_eq!(
            write_keys(text, &before, &after).unwrap(),
            "[editor]\n# the rule of the team\ndrag_pans = true # on\n# between\ndrag_between_frames = \"move\" # as is\n"
        );
    }

    /// A key taken out keeps the comment above it, which goes to what follows; the comment at the end of its line goes with it.
    #[test]
    fn a_key_taken_out_leaves_the_comment_above_it() {
        let text = "[editor]\n# the rule of the team\ndrag_pans = true # on\n# between\ndrag_between_frames = \"stay\" # as is\n\n[appearance]\ntheme = \"dark\"\n";
        let before = read_keys(text).unwrap();
        let without = |id: &str| {
            let mut after = before.clone();
            after.remove(id);
            write_keys(text, &before, &after).unwrap()
        };
        // The first: its comment goes above the next key.
        assert_eq!(
            without(DRAG_PANS),
            "[editor]\n# the rule of the team\n# between\ndrag_between_frames = \"stay\" # as is\n\n[appearance]\ntheme = \"dark\"\n"
        );
        // The last of its table: its comment goes above the next table.
        assert_eq!(
            without(DRAG_BETWEEN_FRAMES),
            "[editor]\n# the rule of the team\ndrag_pans = true # on\n# between\n\n[appearance]\ntheme = \"dark\"\n"
        );
        // The last of the file: its comment goes to the end of the file.
        let alone = "[editor]\n# the rule\ndrag_pans = true # on\n";
        let held = read_keys(alone).unwrap();
        assert_eq!(write_keys(alone, &held, &Map::new()).unwrap(), "# the rule\n");
    }

    /// The comment of a last key goes above the next table that has a line of its own, as `[other.deep]` or `[[other]]`.
    #[test]
    fn a_comment_goes_above_the_next_header_that_is_written() {
        let before = Map::from_iter([(DRAG_PANS.to_owned(), json!(true))]);
        for (rest, header) in [("[other.deep]\nx = 1\n", "[other.deep]"), ("[[other]]\nx = 1\n", "[[other]]")] {
            let text = format!("[editor]\n# the rule of the team\ndrag_pans = true\n\n{rest}");
            assert_eq!(write_keys(&text, &before, &Map::new()).unwrap(), format!("# the rule of the team\n\n{header}\nx = 1\n"), "{header}");
        }
    }

    /// commands.md 9.7: a line whose value is wrong is ignored where it is written, and a write changes only its key:
    /// those that another process wrote meanwhile stay.
    #[test]
    fn a_write_of_the_user_changes_only_its_key() {
        let text = "[appearance]\ntheme = \"blue\"\nblock_fill = \"neutral\"\n\n[editor]\ndrag_pans = true\n";
        // What this process read: `drag_pans` was written by another one since.
        let before = Map::from_iter([(BLOCK_FILL.to_owned(), json!("neutral"))]);
        let mut after = before.clone();
        after.insert(MARK_FIXED.to_owned(), json!(false));
        let written = write_keys(text, &before, &after).unwrap();
        assert!(written.starts_with("[appearance]\ntheme = \"blue\"\nblock_fill = \"neutral\"\n\n[editor]\ndrag_pans = true\n"), "{written}");
        assert!(written.contains("mark_fixed = false"), "{written}");
    }

    /// Taking out the last key of a table takes the table out, unless a comment stands above it (commands.md 9.7).
    #[test]
    fn a_table_left_empty_stays_under_its_comment() {
        let before = Map::from_iter([(DRAG_PANS.to_owned(), json!(true))]);
        let commented = "# the rules of the team\n[editor]\ndrag_pans = true\n";
        assert_eq!(write_keys(commented, &before, &Map::new()).unwrap(), "# the rules of the team\n[editor]\n");
        assert_eq!(write_keys("[editor]\ndrag_pans = true\n", &before, &Map::new()).unwrap(), "");
    }

    /// `appearance.channel_color` is a colour or none (commands.md 9.10): none by default, and what the drawings read.
    #[test]
    fn the_channel_color_is_a_colour_or_none() {
        let key = find(CHANNEL_COLOR).unwrap();
        assert_eq!(key.default_value(), Value::Null);
        assert_eq!(key.refuses(&json!("#0b6b57")), None);
        assert_eq!(key.refuses(&Value::Null), None);
        let mut stores = Stores::default();
        assert_eq!(stores.values().channel_color, None);
        stores.user.insert(CHANNEL_COLOR.to_owned(), json!("#0b6b57"));
        assert_eq!(stores.values().channel_color.map(labcraft_graph::Rgb::value), Some(0x0B_6B57));
        for refused in [json!("teal"), json!({ "light": "#0B6B57" }), json!(true)] {
            assert!(key.refuses(&refused).is_some(), "{refused}");
        }
    }

    #[test]
    fn library_colors_take_a_colour_each() {
        let key = find(LIBRARY_COLORS).unwrap();
        assert_eq!(key.refuses(&json!({ "visa": "#2563eb" })), None);
        assert!(key.refuses(&json!({ "visa": "blue" })).is_some());
        assert!(key.refuses(&json!({ "visa": { "light": "#2563EB" } })).is_some());
        assert!(key.refuses(&json!({ "": "#2563EB" })).is_some());
        assert!(key.refuses(&json!(["visa"])).is_some());
    }

    #[test]
    fn a_policy_is_kept_and_forgotten_and_the_last_one_takes_the_key_out() {
        let kept = keep_policy(&Value::Null, "claude", "/p", "edits");
        assert_eq!(kept, json!({ "claude": { "/p": "edits" } }));
        let two = keep_policy(&kept, "claude", "/q", "all");
        assert_eq!(kept_policies(&two), [("claude", "/p", "edits"), ("claude", "/q", "all")]);
        assert_eq!(forget_policy(&two, "claude", "/q"), kept);
        assert_eq!(forget_policy(&kept, "claude", "/p"), Value::Null);
        assert_eq!(forget_policy(&kept, "cursor", "/p"), kept, "another client: as it was");
        assert!(kept_policies(&json!({ "claude": { "/p": "sometimes" } })).is_empty(), "only a policy that is one");
    }

    /// `ai.policies` (ide.md 8): a client, a project, a policy; written as tables of tables, and read back the same.
    #[test]
    fn the_policies_kept_are_written_and_read_back() {
        let key = find(AI_POLICIES).unwrap();
        let policies = json!({ "Claude Code": { "/home/ada/bench": "edits", "D:\\bench": "all" }, "cursor": { "/p": "ask" } });
        assert_eq!(key.refuses(&policies), None);
        assert!(key.refuses(&json!({ "claude": { "/p": "everything" } })).is_some());
        assert!(key.refuses(&json!({ "claude": "edits" })).is_some());
        assert!(key.refuses(&json!({ "": { "/p": "ask" } })).is_some());
        let after = Map::from_iter([(AI_POLICIES.to_owned(), policies.clone())]);
        let written = write_keys("[appearance]\ntheme = \"dark\"\n", &Map::new(), &after).unwrap();
        // No header for `ai` nor `ai.policies`: tables of tables only.
        assert!(written.starts_with("[appearance]\ntheme = \"dark\"\n\n[ai.policies.\"Claude Code\"]\n"), "{written}");
        assert_eq!(read_keys(&written).unwrap().get(AI_POLICIES), Some(&policies), "{written}");
        assert_eq!(kept_policy(&policies, "Claude Code", "/home/ada/bench"), Some("edits"));
        assert_eq!(kept_policy(&policies, "Claude Code", "/elsewhere"), None);
        assert!(of_ai(AI_POLICIES) && !of_ai(THEME));
        assert!(refused_to_agents(AI_POLICIES) && refused_to_agents(UPDATES_CHECK) && refused_to_agents(UPDATES_SKIPPED));
        assert!(!refused_to_agents(THEME));
    }

    /// `ai.projects` (ide.md 8; mcp.md 1): a client, the folder it started in, the project the user chose; written as
    /// tables of tables, read back the same, kept and forgotten as a policy is.
    #[test]
    fn the_projects_kept_are_written_read_back_and_forgotten() {
        let key = find(AI_PROJECTS).unwrap();
        let projects = json!({ "Codex": { "C:\\threads\\t1": "D:\\bench", "/w/thread": "/p/bench" } });
        assert_eq!(key.refuses(&projects), None);
        assert!(key.refuses(&json!({ "Codex": { "/w/thread": "" } })).is_some(), "a project is a folder");
        assert!(key.refuses(&json!({ "Codex": { "/w/thread": true } })).is_some());
        assert!(key.refuses(&json!({ "Codex": "/p/bench" })).is_some());
        assert!(key.refuses(&json!({ "": { "/w": "/p" } })).is_some());
        let after = Map::from_iter([(AI_PROJECTS.to_owned(), projects.clone())]);
        let written = write_keys("", &Map::new(), &after).unwrap();
        assert!(written.starts_with("[ai.projects.Codex]\n"), "{written}");
        assert_eq!(read_keys(&written).unwrap().get(AI_PROJECTS), Some(&projects), "{written}");
        assert_eq!(kept_project(&projects, "Codex", "/w/thread"), Some("/p/bench"));
        assert_eq!(kept_project(&projects, "Codex", "/w/other"), None);
        assert_eq!(kept_project(&projects, "claude", "/w/thread"), None, "another client");
        let one = keep_project(&Value::Null, "Codex", "/w/thread", "/p/bench");
        assert_eq!(one, json!({ "Codex": { "/w/thread": "/p/bench" } }));
        let two = keep_project(&one, "Codex", "/w/thread", "/p/other");
        assert_eq!(kept_projects(&two), [("Codex", "/w/thread", "/p/other")], "a second Work here replaces the first");
        assert_eq!(forget_project(&two, "Codex", "/w/thread"), Value::Null);
        assert!(of_ai(AI_PROJECTS));
    }
}
