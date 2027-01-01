//! The menus and the keys of the window (ide.md 1 and 2; notation 2.6): one description of the menus, as data
//! (`craft-menu`), and one keymap (`craft-keymap`), so that a menu entry, a key, a button and the command palette call
//! the same command. Each entry is a command of the session (commands.md 6.7), or an action of the window itself,
//! named `ide.*`, which the window runs and the session never sees. The names and the default keys are those of
//! [`crate::table`].

use craft_keymap::{Binding, CommandDef, CommandRef, Keymap, Platform, Scope, Scopes};
use craft_menu::{Item, Menu, MenuBar, MenuRole, Node};
use kit_i18n::{text, tl};
use labcraft_engine::view::ViewKind;
use serde_json::json;

use crate::areas::AREAS;
use crate::pane::PANELS;
use crate::refused::NoRun;
use crate::table::{self, Acts};

/// `Download`, a command of the window: the project held in memory as a zip, on the web only (ide.md 12).
pub const DOWNLOAD: &str = "project.download";

/// The actions of the window that are not commands of the session.
pub const PALETTE: &str = "ide.palette";
pub const HOME: &str = "ide.home";
pub const FIT: &str = "ide.fit";
/// The canvas at 100 %, around the centre of the view (notation 7, #476).
pub const ZOOM_ACTUAL: &str = "ide.zoom_actual";
/// The canvas at `{ "zoom": 0.5 }` (1 for 100 %), around the centre of the view: the menu of the zoom of the status bar.
pub const ZOOM: &str = "ide.zoom";
pub const DARK: &str = "ide.dark";
/// The `Settings` dialog (ide.md 2).
pub const SETTINGS: &str = "ide.settings";
/// The look Lab (slate, teal) instead of Studio (graphite, indigo), the default.
pub const LAB: &str = "ide.look_lab";
/// The look LabCraft (graphite, yellow) instead of Studio.
pub const LABCRAFT: &str = "ide.look_labcraft";
pub const REDUCED_MOTION: &str = "ide.reduced_motion";
pub const VALUES: &str = "ide.values";
pub const OPEN_TRACE: &str = "ide.open_trace";
/// The dialog of `diagram.export` (ide.md 2).
pub const EXPORT_DIAGRAM: &str = "ide.export_diagram";
pub const ABOUT: &str = "ide.about";
/// The help pages of LabCraft, which open in the browser (ide.md 10): `crate::catalog::HELP_PAGES`.
pub const HELP_EXAMPLE: &str = "ide.help_example";
pub const HELP_PROGRAM: &str = "ide.help_program";
pub const HELP_PANEL: &str = "ide.help_panel";
/// Shows the help of what is selected, with the keyboard, or gives the keyboard back (ide.md 4).
pub const HELP: &str = "ide.help";
/// Shows the help under the `Inspector`, or folds it.
pub const TOGGLE_HELP: &str = "view.toggle_help";
/// The commands of the lines of `Project` (ide.md 4).
pub const COLLAPSE_PROJECT: &str = "view.collapse_project";
pub const SHOW_IN_PROJECT: &str = "view.show_in_project";
/// `Connect an AI agent` (ide.md 8): the entry of the MCP server in the MCP clients found, as `labcraft-cli mcp setup`.
pub const CONNECT_AGENT: &str = "ide.connect_agent";
/// `Help > Check for updates` (ide.md 2): asks GitHub for a newer release at once, and always answers; the desktop only.
pub const CHECK_UPDATES: &str = "ide.check_updates";
/// `Report a bug` (ide.md 2): the form of a report, which the command of the session [`BUG_REPORT`] drafts too.
pub const REPORT_BUG: &str = "ide.report_bug";
pub const BUG_REPORT: &str = "diagnostics.bug_report";
/// The inspector and the palette of functions beside the canvas of a detached window (ide.md 9).
pub const DETACHED_INSPECTOR: &str = "ide.detached_inspector";
pub const DETACHED_PALETTE: &str = "ide.detached_palette";
/// Runs on real hardware: no simulation file, in real time (ide.md 4; io.md 9), as the `Run` panel chooses it.
pub const REAL_HARDWARE: &str = "ide.real_hardware";
/// Run the function shown, and stop its run (decisions of the owner, 2026-11-16): `run.start` and `run.abort`, which
/// the window follows to the end of the run.
pub const RUN: &str = "ide.run";
pub const STOP: &str = "ide.stop";
/// Whether a run records its values (its trace, `trace: file`), off by default (decision of the owner, 2026-11-16).
pub const RECORD: &str = "ide.record_values";
/// The clock of a run of the window, real time or simulated, real time by default (#578; decision of the owner,
/// 2026-12-06): `run.real_time`.
pub const REAL_TIME: &str = "ide.real_time";
/// Every function in a window of its own (ide.md 9): `view.functions_in_windows`.
pub const FUNCTIONS_IN_WINDOWS: &str = "ide.functions_in_windows";
/// The selection on the canvas that has the focus (notation 2.6): every node of its frame, what feeds it, what it feeds.
pub const SELECT_ALL: &str = "ide.select_all";
pub const SELECT_UPSTREAM: &str = "ide.select_upstream";
pub const SELECT_DOWNSTREAM: &str = "ide.select_downstream";
pub const SELECT_ALL_UPSTREAM: &str = "ide.select_all_upstream";
pub const SELECT_ALL_DOWNSTREAM: &str = "ide.select_all_downstream";
/// The setting "drag on the empty canvas pans" (notation 2.6; decision of the owner, 2026-11-17: a setting of the user
/// from step 2, off by default).
pub const DRAG_PANS: &str = "ide.drag_pans";
/// The settings "fix every node at the first move" (off) and "mark the fixed nodes" (on) of notation 2.4: preferences of
/// the user until the card `Settings` of step 6 (decision of the owner, 2026-11-17).
pub const FIX_EVERY_NODE: &str = "ide.fix_every_node";
pub const MARK_FIXED: &str = "ide.mark_fixed";
/// Color by type (notation 4.3): `View`, the status bar and the palette switch `appearance.color_by_type`.
pub const COLOR_BY_TYPE: &str = "ide.color_by_type";
/// Arrange (notation 2.4, 2.6): `layout.arrange` on the selection of the canvas that has the focus, or on the whole
/// function when nothing is selected.
pub const ARRANGE: &str = "ide.arrange";
/// W: a wire from the terminal that has the focus (notation 2.6).
pub const WIRE: &str = "ide.wire";
/// The settings "replace only with Alt" and "accept it" (a wire of the wrong type) of notation 2.4, off by default:
/// preferences of the user until the card `Settings` of step 6, as those of step 2.
pub const REPLACE_WITH_ALT: &str = "ide.replace_with_alt";
pub const ACCEPT_MISMATCH: &str = "ide.accept_mismatch";
/// The modifier of a drag on a wire and on a terminal of a block (notation 2.6): Shift+Alt instead of Alt, for a desktop
/// that keeps Alt and a drag to move windows. Off by default, a preference of the user as the two above.
pub const ROUTE_WITH_SHIFT_ALT: &str = "ide.route_with_shift_alt";
/// Quick insertion (notation 2.6): Space on the canvas, from what has the focus.
pub const QUICK_INSERT: &str = "ide.quick_insert";
/// Delete and Backspace (notation 2.6): the selection, or what the terminal in focus holds, one step.
pub const DELETE: &str = "ide.delete";
/// F2 (notation 2.6): the name of the node selected in a field in place, or its label.
pub const RENAME: &str = "ide.rename";
/// F12: on the canvas, the function of the call selected (notation 2.6); in the view `Text`, and by Ctrl+click there, where the
/// name at the cursor is defined (ide.md 7).
pub const DEFINITION: &str = "ide.go_to_definition";
/// Shift+F12 (ide.md 4, `Search`): every use of the function, the type or the element that its parameters name, as those of
/// `project.uses`; with none, of what the keyboard is on.
pub const USES: &str = "ide.find_uses";
/// Ctrl+F (ide.md 3): a text in the function shown, on its canvas or in its view `Text`.
pub const FIND: &str = "ide.find";
/// F8 and Shift+F8 (notation 2.6): the next problem that `Problems` lists of the function shown, and the one before it.
pub const NEXT_PROBLEM: &str = "ide.next_problem";
pub const PREVIOUS_PROBLEM: &str = "ide.previous_problem";
/// Back and Forward (ide.md 3).
pub const BACK: &str = "view.back";
pub const FORWARD: &str = "view.forward";
/// Shift+Alt+F in the view `Text`: "Format file", `file.format` of its file (decision of the owner, 2026-11-21).
/// Cmd+Option+L on macOS.
pub const FORMAT: &str = "ide.format_file";
/// Ctrl+S (ide.md 2): every change is written as it is made, so the status bar says that nothing is left to write, once the
/// field in place that is open is entered; in the view `Text`, a text that waits for its pause is written at once.
pub const SAVE: &str = "ide.save";
/// Copy, cut, paste and duplicate (notation 2.6): the selection as the text of a function `clipboard` on the clipboard of
/// the system (`fragment.copy`), then `node.delete` for cut; the text of the clipboard into the frame (`fragment.paste`);
/// copy and paste 16 to the right and 16 below, without the clipboard, for duplicate.
pub const COPY: &str = "ide.copy";
pub const CUT: &str = "ide.cut";
pub const PASTE: &str = "ide.paste";
pub const DUPLICATE: &str = "ide.duplicate";
/// The settings "autopatch from the keyboard" and "inserting into a wire" of notation 2.6, on by default: preferences of
/// the user until the card `Settings` of step 6, as those of steps 2 and 3.
pub const AUTOPATCH: &str = "ide.autopatch";
/// "Surround with ▸" (notation 2.6): the nodes selected in a new structure, after the list of values for a `match`, a
/// `handle` or a `for` (`structure.surround`; decision of the owner, 2026-11-18), or the field of the source of the first
/// arm of an `events` (0.7.0).
pub const SURROUND_MATCH: &str = "ide.surround_match";
pub const SURROUND_HANDLE: &str = "ide.surround_handle";
pub const SURROUND_FOR: &str = "ide.surround_for";
pub const SURROUND_LOOP: &str = "ide.surround_loop";
pub const SURROUND_EVENTS: &str = "ide.surround_events";
/// "Make a function…" (notation 2.6): the nodes selected moved into a new function, after the field of its name
/// (`function.extract`, commands.md 9.8; decisions of the owner, 2026-11-24).
pub const EXTRACT_FUNCTION: &str = "ide.extract_function";

/// `New type ▸` (ide.md 4): the field of the name of a struct, of an enum or of an alias, in `Project`.
pub const NEW_STRUCT: &str = "ide.new_struct";
pub const NEW_ENUM: &str = "ide.new_enum";
pub const NEW_ALIAS: &str = "ide.new_alias";

/// The kind of structure of a command "Surround with ▸".
pub fn surround_kind(id: &str) -> Option<&'static str> {
    match id {
        SURROUND_MATCH => Some("match"),
        SURROUND_HANDLE => Some("handle"),
        SURROUND_FOR => Some("for"),
        SURROUND_LOOP => Some("loop"),
        SURROUND_EVENTS => Some("events"),
        _ => None,
    }
}
/// The parts of the one structure selected (notation 2.6).
pub const ADD_ARM: &str = "ide.add_arm";
pub const ADD_CARRY: &str = "ide.add_carry";
pub const ADD_CLAUSE: &str = "ide.add_clause";
pub const CONTINUE_ON_ERROR: &str = "ide.continue_on_error";
pub const PARALLEL: &str = "ide.parallel";

/// The part of a structure that a command of the palette asks for.
pub fn part_asked(id: &str) -> Option<labcraft_editor::PartAsked> {
    use labcraft_editor::PartAsked;
    match id {
        ADD_ARM => Some(PartAsked::AddArm),
        ADD_CARRY => Some(PartAsked::AddCarry),
        ADD_CLAUSE => Some(PartAsked::AddClause),
        CONTINUE_ON_ERROR => Some(PartAsked::ContinueOnError),
        PARALLEL => Some(PartAsked::Parallel),
        _ => None,
    }
}
pub const INTO_WIRE: &str = "ide.into_wire";
/// The key of commands.md 9.7 that a toggle of the menus writes.
pub fn setting_of(id: &str) -> Option<&'static str> {
    table::row_of(id)?.setting
}

/// The scope of the keys that act on the canvas that has the focus.
pub const DIAGRAM_SCOPE: &str = "Diagram";
/// The scope of the keys that act on the view `Text` that has the focus.
pub const TEXT_SCOPE: &str = "Text";

fn binding(text: &str) -> Option<Binding> {
    Binding::parse(text).ok()
}

/// The keymap of the window, with the keys of notation 2.6 by default.
pub fn keymap(platform: Platform) -> Keymap {
    let def = |row: &table::Row| {
        let keys = row.keys(platform);
        let scope = match row.acts {
            Acts::Everywhere => Scope::app(),
            Acts::OnCanvas => Scope::new(DIAGRAM_SCOPE)?,
            Acts::InText => Scope::new(TEXT_SCOPE)?,
        };
        let def = CommandDef::new(row.command.clone(), row.name(), scope);
        (!keys.is_empty()).then(|| keys.iter().filter_map(|key| binding(key)).fold(def, CommandDef::with_default))
    };
    let catalog = table::rows().iter().filter_map(def).collect();
    // A key of the canvas never acts when the canvas does not have the focus, nor one of the view Text out of it.
    // While a field types, only its plain keys wait (off macOS, Shift+Alt+F formats the view `Text`), as craft-keymap
    // did before its default became `CommandKeysOnly`: a key that typed a character (AltGr) stays the field's, except
    // off macOS with the left Alt held, which runs its command (`crate::dispatch`).
    Keymap::new(catalog, Scopes::new().with_panel(DIAGRAM_SCOPE).with_panel(TEXT_SCOPE).with_panel_fallthrough(false), platform)
        .with_typing_rule(craft_keymap::TypingRule::PlainKeysWait)
}

/// The chords the canvas keeps from the Craft runtime (notation 2.6): the arrows it reads with no command of its own (select by
/// the arrows, move by Ctrl and Ctrl+Shift), which would otherwise be the runtime's nudges and moves. Not the keys of the
/// scope `Diagram` in [`keymap`]: the runtime leaves them in egui's input as those of any command that the window runs
/// itself (`runtime_catalog`), and a row of a menu whose key the canvas claims would come to it as that key, not as its
/// command.
static CANVAS_CLAIMS: std::sync::LazyLock<Vec<craft_keymap::Chord>> = std::sync::LazyLock::new(|| {
    let arrows = ["Left", "Right", "Up", "Down"];
    let held = ["", "Cmd+", "Cmd+Shift+"];
    let moves = held.iter().flat_map(|held| arrows.iter().map(move |arrow| format!("{held}{arrow}")));
    moves.filter_map(|text| craft_keymap::Chord::parse(&text).ok()).collect()
});

/// The commands of the keys of the scope `Diagram`, which act on the canvas that has the keyboard only.
static CANVAS_COMMANDS: std::sync::LazyLock<Vec<String>> = std::sync::LazyLock::new(|| {
    keymap(Platform::Windows).catalog().iter().filter(|def| def.scope.as_str() == DIAGRAM_SCOPE).map(|def| def.command.id.clone()).collect()
});

/// Whether `id` is the command of a key of the canvas (notation 2.6), which the view `Panel` that has the keyboard takes
/// in its place (ide.md 3).
pub fn on_canvas_only(id: &str) -> bool {
    CANVAS_COMMANDS.iter().any(|command| command == id)
}

/// The keys of a canvas, as the window declares it to the Craft runtime (`host_canvas`): Tab and Shift+Tab move through
/// its nodes, its claims stay in egui's input for it, and Escape and Enter are its own while it has the focus. So do the
/// copy, the cut and the paste of the platform, which the runtime takes for itself when a canvas does not declare them.
pub fn canvas_keys() -> craft_ui_contract::runtime::focus::KeyUse {
    use craft_behavior::EditCommand;
    use craft_ui_contract::runtime::focus::{EditSet, KeepKeys, KeyUse};
    const CLIPBOARD: EditSet = EditSet::NONE.with(EditCommand::Copy).with(EditCommand::Cut).with(EditCommand::Paste);
    KeyUse::CANVAS.with_keep(KeepKeys::Tab).with_claims(CANVAS_CLAIMS.as_slice()).with_edits(CLIPBOARD)
}

/// What the Craft runtime knows of the window's commands, from the keymap and the menus laid out with their states: each
/// command an app-scope def whose keys the window runs itself (`Dispatch::App`, `crate::dispatch`), so that the menu
/// bar shows their chords and the runtime matches none of them; and the state of each entry of the menus (enabled,
/// checked), which the menu bar reads. `generation` changes when they do. The commands of `silenced`, which other Craft
/// crates linked into the app bind (`foreign_commands`), lose their keys.
pub fn runtime_catalog(
    keymap: &Keymap,
    bar: &MenuBar,
    silenced: &[String],
    generation: u64,
) -> (Option<craft_ui_contract::runtime::commands::AppCatalog>, craft_ui_contract::runtime::commands::CommandStates) {
    use craft_menu::ItemKind;
    use craft_ui_contract::runtime::commands::{AppCatalog, CommandState, CommandStates, Dispatch};
    let mut seen = std::collections::HashSet::new();
    let mut defs = Vec::new();
    for def in keymap.catalog() {
        if seen.insert(def.command.key_text().into_owned()) {
            // In the language of now: the keymap is made once.
            let label = table::find(&def.command).map_or_else(|| def.label.clone(), |row| row.name().to_owned());
            let mut app = CommandDef::new(def.command.clone(), label, Scope::app()).with_dispatch(Dispatch::App);
            app.defaults.clone_from(&def.defaults);
            defs.push(app);
        }
    }
    let mut states = CommandStates::new();
    for item in bar.items() {
        if seen.insert(item.command.key_text().into_owned()) {
            // By its name: in a submenu, an entry may have a shorter one.
            let label = table::find(&item.command).map_or_else(|| item.label.clone(), |row| row.name().to_owned());
            defs.push(CommandDef::new(item.command.clone(), label, Scope::app()).with_dispatch(Dispatch::App));
        }
        let state = CommandState::new().enabled(item.enabled);
        let state = match item.kind {
            ItemKind::Check(checked) | ItemKind::Radio(checked) => state.checked(checked),
            _ => state,
        };
        states.set(item.command.clone(), state);
    }
    // The rows of the menu of a tab that neither the keymap nor the menus hold.
    for id in table::TAB_MENU {
        if seen.insert((*id).to_owned()) {
            defs.push(CommandDef::new(CommandRef::new(*id), table::name(id), Scope::app()).with_dispatch(Dispatch::App));
        }
    }
    // The areas a view moves to, in the menu of its title: one command, named by where it goes.
    for (_, panel, _) in PANELS {
        for (_, area, label) in AREAS {
            defs.push(CommandDef::new(move_panel(panel, area), text(label), Scope::app()).with_dispatch(Dispatch::App));
        }
    }
    for (_, area, _) in AREAS {
        defs.push(CommandDef::new(fold_area(area), tl!("Fold"), Scope::app()).with_dispatch(Dispatch::App));
    }
    let catalog = AppCatalog::new(defs, generation).ok();
    (catalog.map(|catalog| silenced.iter().fold(catalog, |catalog, id| catalog.replace_defaults(id.clone(), Vec::new()))), states)
}

/// The commands of the app scope, and of the scope of the window's region (`ShellRegion::window()`), that the Craft
/// crates linked into the app bind to keys of their own (the blend modes of `craft-ui-patterns` on Shift+Alt+letters,
/// the screen modes of `craft-ui-shell` on F), as the runtime's keymap holds them: none is LabCraft's, so they lose
/// their keys, and the window's keys stay its own. The runtime's own commands stay: Tab, F6, F10, Quit
/// (`window.*`) and the edit commands of its editors (`edit.*`).
pub fn foreign_commands(runtime: &Keymap, own: &craft_ui_contract::runtime::commands::AppCatalog) -> Vec<String> {
    let own: std::collections::HashSet<&str> = own.defs().iter().map(|def| def.command.id.as_str()).collect();
    let mut foreign: Vec<String> = runtime
        .catalog()
        .iter()
        .filter(|def| {
            use craft_ui_contract::runtime::commands::CommandSet as _;
            let window = def.scope.as_str() == craft_ui_shell::shell::ScreenModeCommands::SCOPE.name();
            (def.scope.is_app() || window) && !def.defaults.is_empty()
        })
        .map(|def| def.command.id.as_str())
        .filter(|id| !own.contains(id) && !id.starts_with("window.") && !id.starts_with("edit."))
        .map(str::to_owned)
        .collect();
    foreign.sort();
    foreign.dedup();
    foreign
}

/// The key of a command, as the platform shows it.
pub fn key_of(keymap: &Keymap, command: &CommandRef) -> Option<String> {
    keymap.bindings(command).first().map(|binding| binding.trigger.display(keymap.platform()))
}

/// The command of `view.toggle_panel` for a panel.
pub fn toggle_panel(name: &str) -> CommandRef {
    CommandRef::with_params("view.toggle_panel", json!({ "panel": name }))
}

/// The command of `view.toggle_panel` that shows a panel, and never folds its area.
pub fn show_panel(name: &str) -> CommandRef {
    CommandRef::with_params("view.toggle_panel", json!({ "panel": name, "on": true }))
}

/// The command of `view.toggle_icon` for a panel.
pub fn toggle_icon(name: &str) -> CommandRef {
    CommandRef::with_params("view.toggle_icon", json!({ "panel": name }))
}

/// The command of `view.toggle_area` for an area.
pub fn toggle_area(name: &str) -> CommandRef {
    CommandRef::with_params("view.toggle_area", json!({ "area": name }))
}

/// The command of `view.toggle_area` that folds an area.
pub fn fold_area(name: &str) -> CommandRef {
    CommandRef::with_params("view.toggle_area", json!({ "area": name, "on": false }))
}

/// The command of `view.move_panel` that moves a panel to an area.
pub fn move_panel(name: &str, area: &str) -> CommandRef {
    CommandRef::with_params("view.move_panel", json!({ "panel": name, "area": area }))
}

/// The command of `view.set_view` for the tab shown, as the window fills it.
pub fn set_view(view: &str, split: Option<&str>) -> CommandRef {
    CommandRef::with_params("view.set_view", json!({ "view": view, "split": split }))
}

/// Gives the entry of each view its key. The entry folds the area of a view already shown, and the key only shows the view:
/// two commands, so `craft_menu::apply_keymap` does not find the one from the other.
pub(crate) fn show_view_keys(bar: &mut MenuBar, keymap: &Keymap) {
    for node in bar.menus.iter_mut().flat_map(|menu| &mut menu.children) {
        if let Node::Item(item) = node
            && item.command.id.as_str() == "view.toggle_panel"
            && let Some(name) = item.command.params.get("panel").and_then(serde_json::Value::as_str)
        {
            item.shortcut = keymap.shown_chord(&show_panel(name));
        }
    }
}

/// What this window has to offer, which decides what its menus and its command palette hold.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Offers {
    /// AI is on (ide.md 8): it has the panel `Agent`.
    pub ai: bool,
    /// It connects agents, with AI on (ide.md 8): not on the web.
    pub agents: bool,
    /// The project is held in memory, as on the web (ide.md 12).
    pub in_memory: bool,
    /// It opens windows of the system for its functions (ide.md 9): not on the web.
    pub windows: bool,
    /// Every function has its window now.
    pub in_windows: bool,
    /// The host reaches real hardware (io.md 9): not on the web.
    pub hardware: bool,
    /// It asks for a newer release: the desktop (ide.md 2).
    pub updates: bool,
    /// A tab is shown, of a function, of a type or of a library.
    pub tab_shown: bool,
    /// The views of the tab shown, by what it is of (ide.md 3); those of a function with none.
    pub views: &'static [ViewKind],
    /// Back and Forward have somewhere to go from there (ide.md 3).
    pub back: bool,
    pub forward: bool,
    /// Why the diagram shown cannot be exported now; none when it can.
    pub no_export: Option<&'static str>,
    /// Why `Run` starts no run of the function shown now; none when it does.
    pub no_run: Option<NoRun>,
}

impl Offers {
    /// Whether this window has the command.
    pub fn has(&self, command: &CommandRef) -> bool {
        match command.id.as_str() {
            CONNECT_AGENT => self.agents,
            "view.toggle_panel" => self.ai || command.params.get("panel").and_then(serde_json::Value::as_str) != Some("agent"),
            REAL_HARDWARE => self.hardware,
            CHECK_UPDATES => self.updates,
            "view.set_view" => {
                let param = |name: &str| command.params.get(name).and_then(serde_json::Value::as_str);
                // The tab of a type, or of a library, has no split: only that of a function has a diagram.
                param("view").is_none_or(|view| self.views.iter().any(|kind| kind.as_str() == view))
                    && (param("split").is_none() || self.views.contains(&ViewKind::Diagram))
            }
            _ => true,
        }
    }
}

/// The entry of a command: its name, or the shorter one that it has in a submenu, and its sentence on hover.
fn entry(command: impl Into<CommandRef>) -> Node {
    let command = command.into();
    let Some(row) = table::find(&command) else {
        let (name, says) = table::said(&command);
        return Node::Item(Item::new(command, name).tooltip(says));
    };
    Node::Item(Item::new(command, row.short().unwrap_or_else(|| row.name())).tooltip(row.says()))
}

/// The entries of a menu, in groups with a line between them; those that this window does not have are left out, and so is
/// a group with none.
fn groups(offers: &Offers, groups: Vec<Vec<Node>>) -> Vec<Node> {
    let mut nodes: Vec<Node> = groups.into_iter().flat_map(|group| group.into_iter().chain([Node::Separator])).collect();
    nodes.retain(|node| !matches!(node, Node::Item(item) if !offers.has(&item.command)));
    craft_menu::tidy(&mut nodes);
    nodes
}

fn entries(ids: &[&str]) -> Vec<Node> {
    ids.iter().map(|id| entry(*id)).collect()
}

/// The menus `File`, `Edit`, `View`, `Go`, `Run`, `Help` (ide.md 2), before the layout of the platform. `View` keeps what the
/// user turns on and off while working; what is set once is in the dialog `Settings`.
pub fn menus(offers: &Offers) -> MenuBar {
    let submenu = |title: &str, held: Vec<Vec<Node>>| Node::submenu(title, groups(offers, held));
    let mut file = entries(&["project.new", "project.open"]);
    if offers.in_memory {
        file.push(entry(DOWNLOAD));
    }
    // Greyed where it cannot run, with the reason.
    let or_why = |id: &str, why: Option<&str>| match (entry(id), why) {
        (Node::Item(item), Some(why)) => Node::Item(item.tooltip(why)),
        (node, _) => node,
    };
    let file = vec![file, vec![or_why(EXPORT_DIAGRAM, offers.no_export.map(text))], entries(&[HOME, SETTINGS, "view.close_function"])];
    let edit = vec![
        entries(&["history.undo", "history.redo"]),
        entries(&[CUT, COPY, PASTE, DUPLICATE, DELETE, RENAME]),
        vec![submenu(
            tl!("Select"),
            vec![entries(&[SELECT_ALL]), entries(&[SELECT_UPSTREAM, SELECT_DOWNSTREAM, SELECT_ALL_UPSTREAM, SELECT_ALL_DOWNSTREAM])],
        )],
        entries(&[QUICK_INSERT, WIRE, ARRANGE]),
        vec![
            submenu(tl!("Surround with"), vec![entries(&[SURROUND_MATCH, SURROUND_HANDLE, SURROUND_FOR, SURROUND_LOOP, SURROUND_EVENTS])]),
            submenu(tl!("Structure"), vec![entries(&[ADD_ARM, ADD_CARRY, ADD_CLAUSE]), entries(&[CONTINUE_ON_ERROR, PARALLEL])]),
            entry(EXTRACT_FUNCTION),
        ],
        entries(&[FIND]),
        entries(&[FORMAT]),
    ];
    let in_windows = match entry(FUNCTIONS_IN_WINDOWS) {
        Node::Item(item) if !offers.windows => Node::Item(item.tooltip(text(crate::catalog::NO_WINDOWS))),
        node => node,
    };
    let dock_all = match entry("view.dock_all") {
        Node::Item(item) if offers.in_windows => Node::Item(item.tooltip(text(crate::catalog::DOCKED_BY_THE_MODE))),
        node => node,
    };
    let views = offers.views.iter().map(|view| entry(set_view(view.as_str(), None))).collect();
    let panels = |names: &[&str]| -> Vec<Node> { names.iter().map(|name| entry(toggle_panel(name))).collect() };
    let view = vec![
        entries(&[PALETTE]),
        vec![
            submenu(
                tl!("Appearance"),
                vec![
                    AREAS.iter().map(|(_, name, _)| entry(toggle_area(name))).collect(),
                    entries(&[DARK]),
                    vec![in_windows, dock_all],
                    entries(&["view.reset_layout"]),
                ],
            ),
            submenu(tl!("Editor"), vec![views, vec![entry(set_view("text", Some("diagram"))), entry(set_view("panel", Some("diagram")))]]),
            submenu(tl!("Canvas"), vec![entries(&[VALUES, COLOR_BY_TYPE, "view.set_standard_view"]), entries(&[FIT, ZOOM_ACTUAL])]),
        ],
        panels(&["project", "palette", "search", "inspector"]).into_iter().chain([entry(TOGGLE_HELP)]).collect(),
        panels(&["run", "console", "problems"]),
        panels(&["build", "debug", "agent"]),
        entries(&["view.operator_window"]),
    ];
    let run = vec![
        [or_why(RUN, offers.no_run.as_ref().map(|why| why.said().to_string()).as_deref())]
            .into_iter()
            .chain(entries(&[STOP, RECORD, REAL_TIME]))
            .collect(),
        entries(&["view.open_trace", OPEN_TRACE]),
        // It shows the panel, and never folds it as `View` does.
        vec![entry(REAL_HARDWARE), entry(show_panel("build"))],
    ];
    let help = vec![
        crate::catalog::HELP_PAGES.iter().map(|page| page.command).chain([HELP]).map(entry).collect(),
        entries(&[CONNECT_AGENT]),
        entries(&[REPORT_BUG]),
        entries(&[CHECK_UPDATES, ABOUT]),
    ];
    MenuBar::new(vec![
        Menu::new(tl!("File"), groups(offers, file)).role(MenuRole::File),
        Menu::new(tl!("Edit"), groups(offers, edit)).role(MenuRole::Edit),
        Menu::new(tl!("View"), groups(offers, view)).role(MenuRole::View),
        Menu::new(
            tl!("Go"),
            groups(offers, vec![entries(&[BACK, FORWARD]), entries(&[DEFINITION, USES]), entries(&[NEXT_PROBLEM, PREVIOUS_PROBLEM])]),
        ),
        Menu::new(tl!("Run"), groups(offers, run)),
        Menu::new(tl!("Help"), groups(offers, help)).role(MenuRole::Help),
    ])
}

#[cfg(test)]
mod tests {

    use super::*;
    use labcraft_engine::view::{Opened, VIEWS_OF_A_FUNCTION, views_of};

    const DESKTOP: Offers = Offers {
        ai: true,
        agents: false,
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
    fn the_rows_of_the_menu_of_a_tab_are_commands_of_the_window() {
        let (catalog, _) = runtime_catalog(&keymap(Platform::Windows), &menus(&DESKTOP), &[], 1);
        let catalog = catalog.expect("the catalog of the window");
        for (id, label) in [
            ("view.detach", "Open in a window"),
            ("view.dock", "Dock"),
            ("view.close_function", "Close the tab"),
            ("view.close_others", "Close others"),
            ("view.close_to_the_right", "Close to the right"),
            ("view.close_all", "Close all"),
        ] {
            let def = catalog.defs().iter().find(|def| def.command.id == id);
            assert_eq!(def.map(|def| def.label.as_str()), Some(label), "{id}");
        }
    }

    /// ide.md 2: a view stays in `View` with its key, and a modifier held for a gesture has its cap.
    #[test]
    fn the_keys_of_the_views_show_in_their_menu_and_the_modifiers_have_caps() {
        let (mut bar, keymap) = (menus(&DESKTOP), keymap(Platform::Windows));
        show_view_keys(&mut bar, &keymap);
        let key = |title: &str| {
            let found = bar.items().into_iter().find(|item| item.command.id == "view.toggle_panel" && item.label == title)?;
            found.shortcut.map(|chord| chord.display(Platform::Windows))
        };
        assert_eq!((key("Project").as_deref(), key("Problems").as_deref()), (Some("Ctrl+Shift+E"), Some("Ctrl+Shift+M")));
        assert_eq!(key("Palette"), None);
        for held in [labcraft_editor::CTRL, labcraft_editor::ALT, "Shift"] {
            assert!(kit_shell::key::MODIFIERS.contains(&held), "{held}");
        }
    }

    #[test]
    fn the_command_that_ends_a_run_is_an_abort() {
        // 0.6.0 gives Stop to an element of a program (spec 8.2, ide.md 9): the button of the tab bar, its row in
        // the menu and its entry in the keys say Abort, and only the id `ide.stop` and the key keep their names.
        assert_eq!(table::name(STOP), "Abort", "the palette and the hover of the button");
        let (catalog, _) = runtime_catalog(&keymap(Platform::Windows), &menus(&DESKTOP), &[], 1);
        let catalog = catalog.expect("the catalog of the window");
        let def = catalog.defs().iter().find(|def| def.command.id == STOP).expect("the command of the run");
        assert_eq!(def.label, "Abort", "the menu and the list of keys");
        assert_eq!(key_of(&keymap(Platform::Windows), &CommandRef::new(STOP)).as_deref(), Some("Shift+F5"));
    }

    #[test]
    fn the_canvas_claims_the_arrows_it_moves_by_and_no_key_of_a_command() {
        let claimed = |text: &str| craft_keymap::Chord::parse(text).is_ok_and(|chord| CANVAS_CLAIMS.contains(&chord));
        for held in ["", "Cmd+", "Cmd+Shift+"] {
            assert!(["Left", "Right", "Up", "Down"].iter().all(|arrow| claimed(&format!("{held}{arrow}"))), "{held}");
        }
        for def in keymap(Platform::Windows).catalog() {
            assert!(
                !def.defaults.iter().any(|binding| binding.trigger.chord().is_some_and(|chord| CANVAS_CLAIMS.contains(&chord))),
                "{}",
                def.command.id
            );
        }
    }

    #[test]
    fn every_default_key_reads() {
        for keys in [
            ["Cmd+Shift+P"].as_slice(),
            &["F1"],
            &["Cmd+N"],
            &["Cmd+O"],
            &["Cmd+W"],
            &["Cmd+Z"],
            &["Cmd+Y", "Cmd+Shift+Z"],
            &["Cmd+0", "Cmd+1"],
            &["Cmd+A"],
            &["Alt+Left", "Alt+Right", "Ctrl+-", "Ctrl+Shift+-"],
            &["Shift+Alt+Left", "Shift+Alt+Right", "Cmd+Shift+Alt+Left", "Cmd+Shift+Alt+Right"],
            &["W", "Space", "Delete", "Backspace", "Shift+Alt+F", "F12"],
            &["Cmd+C", "Cmd+X", "Cmd+V", "Cmd+D"],
            &["Cmd+Shift+F", "Cmd+Alt+L"],
            &["Cmd+B", "Cmd+J", "Cmd+Alt+B", "Cmd+Shift+E", "Cmd+Shift+M"],
        ] {
            for key in keys {
                assert!(binding(key).is_some(), "{key}");
            }
        }
    }

    /// "Format file" has one key on each platform: with Cmd on macOS, where Shift+Option+F types `Ï` (notation 2.6). Cmd+Shift+F
    /// shows `Search` wherever the keyboard is, the view `Text` included.
    #[test]
    fn format_file_is_cmd_option_l_on_macos_and_shift_alt_f_elsewhere() {
        let chord = |text: &str| craft_keymap::Chord::parse(text).unwrap();
        let format = CommandRef::new(FORMAT);
        let chords = |keymap: &Keymap| -> Vec<_> { keymap.bindings(&format).iter().filter_map(|binding| binding.trigger.chord()).collect() };
        let mac = keymap(Platform::Mac);
        assert_eq!(chords(&mac), [chord("Cmd+Alt+L")]);
        // The glyphs in the order of Apple, Option then Command.
        assert_eq!(key_of(&mac, &format).as_deref(), Some("⌥⌘L"));
        for platform in [Platform::Windows, Platform::Linux] {
            assert_eq!(chords(&keymap(platform)), [chord("Shift+Alt+F")], "{platform:?}");
        }
        for platform in [Platform::Mac, Platform::Windows, Platform::Linux] {
            for panel in [None, Some(TEXT_SCOPE), Some(DIAGRAM_SCOPE)] {
                let active = craft_keymap::Active { panel, contexts: &[], typing: panel == Some(TEXT_SCOPE) };
                let run = keymap(platform).lookup(&chord("Cmd+Shift+F"), false, &active);
                assert_eq!(run, craft_keymap::Lookup::Run(show_panel("search")), "{platform:?}, {panel:?}");
            }
        }
    }

    /// `Download`, right after `Open folder…`, only where the project is in memory (ide.md 12).
    #[test]
    fn download_is_in_the_file_menu_of_a_project_in_memory_only() {
        let file = |in_memory: bool| -> Vec<String> {
            let bar = menus(&Offers { in_memory, ..DESKTOP });
            let children = bar.menus.first().map(|menu| menu.children.clone()).unwrap_or_default();
            children
                .into_iter()
                .filter_map(|node| match node {
                    Node::Item(item) => Some(item.command.id),
                    _ => None,
                })
                .collect()
        };
        let in_memory = file(true);
        let at = in_memory.iter().position(|id| id == DOWNLOAD).unwrap();
        assert_eq!(in_memory.get(at - 1).map(String::as_str), Some("project.open"));
        assert!(!file(false).iter().any(|id| id == DOWNLOAD));
    }

    /// The path of each entry of a menu: the submenu that holds it, and its label.
    fn paths(offers: &Offers, title: &str) -> Vec<String> {
        fn walk(nodes: &[Node], under: &str, out: &mut Vec<String>) {
            for node in nodes {
                match node {
                    Node::Item(item) => out.push(format!("{under}{}", item.label)),
                    Node::Submenu { label, children, .. } => walk(children, &format!("{label} > "), out),
                    Node::Separator => out.push("-".to_owned()),
                    _ => {}
                }
            }
        }
        let mut out = Vec::new();
        let bar = menus(offers);
        walk(&bar.menus.iter().find(|menu| menu.title == title).expect(title).children, "", &mut out);
        out
    }

    /// The menu `View` as ide.md 2 draws it.
    #[test]
    fn view_has_what_one_turns_on_and_off_while_working() {
        let view = paths(&DESKTOP, "View");
        let expected = [
            "Command palette…",
            "-",
            "Appearance > Left area",
            "Appearance > Bottom area",
            "Appearance > Right area",
            "-",
            "Appearance > Dark theme",
            "-",
            "Appearance > Every function in its window",
            "Appearance > Dock all windows",
            "-",
            "Appearance > Reset panels",
            "Editor > Diagram",
            "Editor > Text",
            "Editor > Block",
            "Editor > Panel",
            "-",
            "Editor > Text beside the diagram",
            "Editor > Panel beside the diagram",
            "Canvas > Values on the wires",
            "Canvas > Color wires by type",
            "Canvas > Standard view everywhere",
            "-",
            "Canvas > Fit",
            "Canvas > Actual size",
            "-",
            "Project",
            "Palette",
            "Search",
            "Inspector",
            "Help",
            "-",
            "Run",
            "Console",
            "Problems",
            "-",
            "Build",
            "Debug",
            "Agent",
            "-",
            "Operator window",
        ];
        assert_eq!(view, expected);
        let of_a_type: Vec<String> = paths(&Offers { views: views_of(&Opened::Type(String::new())), ..DESKTOP }, "View")
            .into_iter()
            .filter(|path| path.starts_with("Editor"))
            .collect();
        assert_eq!(of_a_type, ["Editor > Type", "Editor > Text"]);
    }

    /// `Run` shows the panel of the builds and has nothing greyed because it is to come; without AI, no menu has `Agent`.
    #[test]
    fn run_has_build_and_agent_goes_with_ai() {
        let run = ["Run", "Abort", "Record values", "Real time", "-", "Values of the last run", "Open a trace…", "-", "Real hardware", "Build"];
        assert_eq!(paths(&DESKTOP, "Run"), run);
        let without = Offers { ai: false, ..DESKTOP };
        for menu in menus(&without).menus {
            assert!(!paths(&without, &menu.title).iter().any(|path| path.contains("Agent")), "{}", menu.title);
        }
    }

    /// The submenus of `Edit` (ide.md 2): what is not for everything; `Go` has what goes to another function.
    #[test]
    fn edit_groups_what_is_not_for_everything() {
        let edit = paths(&DESKTOP, "Edit");
        for path in ["Select > Select everything upstream", "Surround with > match…", "Structure > Parallel", "Add a node…", "Make a function…"]
        {
            assert!(edit.iter().any(|found| found == path), "{path}: {edit:?}");
        }
        assert!(!edit.iter().any(|found| found.contains("definition") || found.contains("palette")), "{edit:?}");
        let go = ["Back", "Forward", "-", "Go to definition", "Find every use", "-", "Next problem", "Previous problem"];
        assert_eq!(paths(&DESKTOP, "Go"), go);
        let titles: Vec<String> = menus(&DESKTOP).menus.into_iter().map(|menu| menu.title).collect();
        assert_eq!(titles, ["File", "Edit", "View", "Go", "Run", "Help"]);
    }

    #[test]
    fn f1_is_the_help_and_the_palette_has_its_own_key() {
        let keymap = keymap(Platform::Windows);
        let keys = |id: &str| (keymap.bindings(&CommandRef::new(id)).len(), key_of(&keymap, &CommandRef::new(id)));
        assert_eq!(keys(PALETTE), (1, Some("Ctrl+Shift+P".to_owned())));
        assert_eq!(keys(HELP), (1, Some("F1".to_owned())));
    }

    #[test]
    fn the_keys_of_the_selection_act_on_the_canvas_alone() {
        let keymap = keymap(Platform::Windows);
        assert_eq!(key_of(&keymap, &CommandRef::new(SELECT_ALL)).as_deref(), Some("Ctrl+A"));
        assert_eq!(keymap.bindings(&CommandRef::new(SELECT_UPSTREAM)).len(), 1);
        // Ctrl+A selects on the canvas that has the keyboard, and nowhere else (notation 2.6: the focus decides).
        let chord = craft_keymap::Chord::parse("Cmd+A").unwrap();
        let canvas = craft_keymap::Active { panel: Some(DIAGRAM_SCOPE), contexts: &[], typing: false };
        assert_eq!(keymap.lookup(&chord, false, &canvas), craft_keymap::Lookup::Run(CommandRef::new(SELECT_ALL)));
        assert_eq!(keymap.lookup(&chord, false, &craft_keymap::Active::NONE), craft_keymap::Lookup::None);
    }
}
