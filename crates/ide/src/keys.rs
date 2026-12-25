//! The menus and the keys of the window (ide.md 1 and 2; notation 2.6): one description of the menus, as data
//! (`craft-menu`), and one keymap (`craft-keymap`), so that a menu entry, a key, a button and the command palette call
//! the same command. Each entry is a command of the session (commands.md 6.7), or an action of the window itself,
//! named `ide.*`, which the window runs and the session never sees.

use craft_keymap::{Binding, CommandDef, CommandRef, Keymap, Platform, Scope, Scopes};
use craft_menu::{Item, Menu, MenuBar, MenuRole, Node};
use serde_json::json;

use crate::areas::AREAS;
use crate::pane::PANELS;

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
pub const REDUCED_MOTION: &str = "ide.reduced_motion";
pub const VALUES: &str = "ide.values";
pub const OPEN_TRACE: &str = "ide.open_trace";
pub const ABOUT: &str = "ide.about";
/// `Connect an AI agent` (ide.md 8): the entry of the MCP server in the MCP clients found, as `labcraft-cli mcp setup`.
pub const CONNECT_AGENT: &str = "ide.connect_agent";
/// `Help > Check for Updates` (ide.md 2): asks GitHub for a newer release at once, and always answers; the desktop only.
pub const CHECK_UPDATES: &str = "ide.check_updates";
/// The inspector and the palette of functions beside the canvas of a detached window (ide.md 9).
pub const DETACHED_INSPECTOR: &str = "ide.detached_inspector";
pub const DETACHED_PALETTE: &str = "ide.detached_palette";
/// Runs on real hardware: no simulation file, in real time (ide.md 4; io.md 9), as the `Run` panel chooses it.
pub const REAL_HARDWARE: &str = "ide.real_hardware";
/// The entries to come, each with its card (ide.md 6).
pub const PLANNED_PAUSE: &str = "ide.planned.pause";
pub const PLANNED_BREAKPOINT: &str = "ide.planned.breakpoint";
pub const PLANNED_WATCH: &str = "ide.planned.watch";
pub const PLANNED_BUILD: &str = "ide.planned.build";
/// Run the function shown, and stop its run (decisions of the owner, 2026-11-16): `run.start` and `run.abort`, which
/// the window follows to the end of the run.
pub const RUN: &str = "ide.run";
pub const STOP: &str = "ide.stop";
/// Whether a run records its values (its trace, `trace: file`), off by default (decision of the owner, 2026-11-16).
pub const RECORD: &str = "ide.record_values";
/// The clock of a run of the window, real time or simulated, real time by default (#578; decision of the owner,
/// 2026-12-06): `run.real_time`.
pub const REAL_TIME: &str = "ide.real_time";
/// Every function in a window of its own, planned (#472).
pub const PLANNED_DETACHED_MODE: &str = "ide.planned.detached_mode";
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
/// F12 in the view `Text`, and Ctrl+click there: where the name at the cursor is defined (decision of the owner,
/// 2026-11-21).
pub const DEFINITION: &str = "ide.go_to_definition";
/// Shift+Alt+F in the view `Text`: "Format file", `file.format` of its file (decision of the owner, 2026-11-21).
/// Cmd+Shift+F on macOS.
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
    use labcraft_engine::settings as keyed;
    Some(match id {
        DARK => keyed::THEME,
        LAB => keyed::LOOK,
        REDUCED_MOTION => keyed::REDUCED_MOTION,
        VALUES => keyed::VALUES_SHOWN,
        RECORD => keyed::RECORD_VALUES,
        REAL_TIME => keyed::REAL_TIME,
        DRAG_PANS => keyed::DRAG_PANS,
        FIX_EVERY_NODE => keyed::FIX_EVERY_NODE,
        MARK_FIXED => keyed::MARK_FIXED,
        COLOR_BY_TYPE => keyed::COLOR_BY_TYPE,
        REPLACE_WITH_ALT => keyed::REPLACE_WITH_ALT,
        ACCEPT_MISMATCH => keyed::ACCEPT_MISMATCH,
        ROUTE_WITH_SHIFT_ALT => keyed::ROUTE_WITH_SHIFT_ALT,
        AUTOPATCH => keyed::AUTOPATCH,
        INTO_WIRE => keyed::INTO_WIRE,
        _ => return None,
    })
}

/// The scope of the keys that act on the canvas that has the focus.
pub const DIAGRAM_SCOPE: &str = "Diagram";
/// The scope of the keys that act on the view `Text` that has the focus.
pub const TEXT_SCOPE: &str = "Text";

/// The actions of the window, with their labels, for the command palette: each `ide.*` once.
pub const WINDOW_ACTIONS: &[(&str, &str)] = &[
    (PALETTE, "Command palette"),
    (HOME, "Start page"),
    (FIT, "Fit the diagram to the view"),
    (ZOOM_ACTUAL, "Actual size: zoom to 100 %"),
    (SETTINGS, "Settings…"),
    (DARK, "Dark theme"),
    (LAB, "Lab look (slate, teal)"),
    (REDUCED_MOTION, "Reduced motion"),
    (VALUES, "Values of the run on the wires"),
    (OPEN_TRACE, "Open a trace…"),
    (RUN, "Run the function shown"),
    (STOP, "Abort the run"),
    (RECORD, "Record the values of a run"),
    (REAL_TIME, "Real time: run on the real clock, else on the simulated clock"),
    (REAL_HARDWARE, "Run on real hardware"),
    (DETACHED_INSPECTOR, "Inspector in detached windows"),
    (DETACHED_PALETTE, "Palette of functions in detached windows"),
    (SELECT_ALL, "Select every node of the frame"),
    (SELECT_UPSTREAM, "Select what feeds the selection"),
    (SELECT_DOWNSTREAM, "Select what the selection feeds"),
    (SELECT_ALL_UPSTREAM, "Select everything upstream"),
    (SELECT_ALL_DOWNSTREAM, "Select everything downstream"),
    (DRAG_PANS, "Drag on the empty canvas pans"),
    (FIX_EVERY_NODE, "Fix every node at the first move"),
    (MARK_FIXED, "Mark the fixed nodes"),
    (COLOR_BY_TYPE, "Color wires by type"),
    (ARRANGE, "Arrange the selection, or the whole function"),
    (WIRE, "Start a wire from the terminal in focus"),
    (REPLACE_WITH_ALT, "Replace a wire only with Alt"),
    (ACCEPT_MISMATCH, "Accept a wire of the wrong type"),
    (ROUTE_WITH_SHIFT_ALT, "Shift+Alt in place of Alt"),
    (QUICK_INSERT, "Quick insertion"),
    (DELETE, "Delete the selection"),
    (RENAME, "Rename the node selected"),
    (DEFINITION, "Go to definition"),
    (FORMAT, "Format file"),
    // Not on the web, where the page holds the project in memory and `Download` saves it (ide.md 12).
    #[cfg(not(target_arch = "wasm32"))]
    (SAVE, "Save"),
    (COPY, "Copy the selection"),
    (CUT, "Cut the selection"),
    (PASTE, "Paste into the frame"),
    (DUPLICATE, "Duplicate the selection"),
    (SURROUND_MATCH, "Surround with match"),
    (SURROUND_HANDLE, "Surround with handle"),
    (SURROUND_FOR, "Surround with for"),
    (SURROUND_LOOP, "Surround with loop"),
    (SURROUND_EVENTS, "Surround with events"),
    (EXTRACT_FUNCTION, "Make a function from the selection"),
    (ADD_ARM, "Add an arm to the structure selected"),
    (ADD_CARRY, "Add a carry to the loop selected"),
    (ADD_CLAUSE, "Add a clause to the for selected"),
    (CONTINUE_ON_ERROR, "Continue on error: the loop selected"),
    (PARALLEL, "Parallel: the for selected"),
    (AUTOPATCH, "Autopatch from the keyboard"),
    (INTO_WIRE, "Insert into a wire on a drop"),
    (ABOUT, "About LabCraft"),
    (CONNECT_AGENT, "Connect an AI agent…"),
    (CHECK_UPDATES, "Check for Updates"),
];

fn binding(text: &str) -> Option<Binding> {
    Binding::parse(text).ok()
}

fn registry_label(id: &'static str) -> &'static str {
    labcraft_engine::registry::command(id).map_or(id, |command| command.label)
}

fn bindable(command: CommandRef, label: &str, keys: &[&str]) -> CommandDef {
    keys.iter().filter_map(|key| binding(key)).fold(CommandDef::new(command, label, Scope::app()), CommandDef::with_default)
}

/// A key that acts on the canvas that has the focus only (notation 2.6: the focus decides).
fn on_canvas(id: &str, label: &str, keys: &[&str]) -> Option<CommandDef> {
    in_scope(DIAGRAM_SCOPE, id, label, keys)
}

/// A key that acts on the view `Text` that has the focus only.
fn on_text(id: &str, label: &str, keys: &[&str]) -> Option<CommandDef> {
    in_scope(TEXT_SCOPE, id, label, keys)
}

fn in_scope(scope: &str, id: &str, label: &str, keys: &[&str]) -> Option<CommandDef> {
    let scope = Scope::new(scope)?;
    Some(keys.iter().filter_map(|key| binding(key)).fold(CommandDef::new(CommandRef::new(id), label, scope), CommandDef::with_default))
}

/// The keymap of the window, with the keys of notation 2.6 by default.
pub fn keymap(platform: Platform) -> Keymap {
    let catalog = vec![
        bindable(CommandRef::new(PALETTE), "Command palette", &["Cmd+Shift+P", "F1"]),
        bindable(CommandRef::new("project.new"), "New project…", &["Cmd+N"]),
        // The areas and the views (ide.md 2).
        bindable(toggle_area("left"), "Left area", &["Cmd+B"]),
        bindable(toggle_area("bottom"), "Bottom area", &["Cmd+J"]),
        bindable(toggle_area("right"), "Right area", &["Cmd+Alt+B"]),
        bindable(show_panel("project"), "Project", &["Cmd+Shift+E"]),
        bindable(show_panel("problems"), "Problems", &["Cmd+Shift+M"]),
        bindable(CommandRef::new("project.open"), "Open folder…", &["Cmd+O"]),
        bindable(CommandRef::new("view.close_function"), "Close the tab", &["Cmd+W"]),
        // The menu of a tab (ide.md 3), without keys; labels come from the engine registry.
        bindable(CommandRef::new("view.close_others"), registry_label("view.close_others"), &[]),
        bindable(CommandRef::new("view.close_to_the_right"), registry_label("view.close_to_the_right"), &[]),
        bindable(CommandRef::new("view.close_all"), registry_label("view.close_all"), &[]),
        bindable(CommandRef::new("history.undo"), "Undo", &["Cmd+Z"]),
        bindable(CommandRef::new("history.redo"), "Redo", &["Cmd+Y", "Cmd+Shift+Z"]),
        bindable(CommandRef::new(FIT), "Fit", &["Cmd+0"]),
        // Not on the web, where Ctrl+1 shows the first tab of the browser: the menu of the zoom gives 100 %.
        bindable(CommandRef::new(ZOOM_ACTUAL), "Actual size", &(if cfg!(target_arch = "wasm32") { vec![] } else { vec!["Cmd+1"] })),
        // Not on the web, where runs cannot go (D-22) and F5 reloads the page.
        bindable(CommandRef::new(RUN), "Run", &(if cfg!(target_arch = "wasm32") { vec![] } else { vec!["F5"] })),
        bindable(CommandRef::new(STOP), "Abort", &(if cfg!(target_arch = "wasm32") { vec![] } else { vec!["Shift+F5"] })),
        // Not on the web, where the browser takes Ctrl+S and `Download` saves the project (ide.md 12).
        bindable(CommandRef::new(SAVE), "Save", &(if cfg!(target_arch = "wasm32") { vec![] } else { vec!["Cmd+S"] })),
    ];
    let canvas = [
        on_canvas(SELECT_ALL, "Select all", &["Cmd+A"]),
        on_canvas(SELECT_UPSTREAM, "Select upstream", &["Alt+Left"]),
        on_canvas(SELECT_DOWNSTREAM, "Select downstream", &["Alt+Right"]),
        on_canvas(SELECT_ALL_UPSTREAM, "Select everything upstream", &["Shift+Alt+Left"]),
        on_canvas(SELECT_ALL_DOWNSTREAM, "Select everything downstream", &["Shift+Alt+Right"]),
        on_canvas(ARRANGE, "Arrange", &["Shift+Alt+F"]),
        on_canvas(WIRE, "Start a wire", &["W"]),
        on_canvas(QUICK_INSERT, "Quick insertion", &["Space"]),
        on_canvas(DELETE, "Delete", &["Delete", "Backspace"]),
        on_canvas(RENAME, "Rename", &["F2"]),
        on_canvas(COPY, "Copy", &["Cmd+C"]),
        on_canvas(CUT, "Cut", &["Cmd+X"]),
        on_canvas(PASTE, "Paste", &["Cmd+V"]),
        on_canvas(DUPLICATE, "Duplicate", &["Cmd+D"]),
        on_text(DEFINITION, "Go to definition", &["F12"]),
        // Shift+Option+F types a character on macOS, and the field keeps it (notation 2.6).
        on_text(FORMAT, "Format file", &[if platform == Platform::Mac { "Cmd+Shift+F" } else { "Shift+Alt+F" }]),
    ];
    let catalog = catalog.into_iter().chain(canvas.into_iter().flatten()).collect();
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

/// The commands of the menu of a tab (`Ide::panel_rows`) with no key and no entry in the menus, and their labels.
const PANEL_ROWS: &[(&str, &str)] = &[("view.detach", "Detach"), ("view.dock", "Dock")];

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
            let mut app = CommandDef::new(def.command.clone(), def.label.clone(), Scope::app()).with_dispatch(Dispatch::App);
            app.defaults.clone_from(&def.defaults);
            defs.push(app);
        }
    }
    let mut states = CommandStates::new();
    for item in bar.items() {
        if seen.insert(item.command.key_text().into_owned()) {
            defs.push(CommandDef::new(item.command.clone(), item.label.clone(), Scope::app()).with_dispatch(Dispatch::App));
        }
        let state = CommandState::new().enabled(item.enabled);
        let state = match item.kind {
            ItemKind::Check(checked) | ItemKind::Radio(checked) => state.checked(checked),
            _ => state,
        };
        states.set(item.command.clone(), state);
    }
    // The rows of the menu of a tab that neither the keymap nor the menus hold: their label comes from here.
    for (id, label) in PANEL_ROWS {
        if seen.insert((*id).to_owned()) {
            defs.push(CommandDef::new(CommandRef::new(*id), *label, Scope::app()).with_dispatch(Dispatch::App));
        }
    }
    // The areas a view moves to, in the menu of its title: one command, named by where it goes.
    for (_, panel, _) in PANELS {
        for (_, area, label) in AREAS {
            defs.push(CommandDef::new(move_panel(panel, area), *label, Scope::app()).with_dispatch(Dispatch::App));
        }
    }
    for (_, area, _) in AREAS {
        defs.push(CommandDef::new(fold_area(area), "Fold", Scope::app()).with_dispatch(Dispatch::App));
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

/// The menus `File`, `Edit`, `View`, `Run`, `Help`, before the layout of the platform: `Connect an AI agent` in `Help`
/// only with `ai`, where the window shows something of AI (ide.md 8); `Download` in `File` only with `in_memory`, where
/// the project is held in memory, as on the web (ide.md 12); `Check for Updates` in `Help` only with `updates`, the
/// desktop (ide.md 2).
pub fn menus(ai: bool, in_memory: bool, hardware: bool, updates: bool) -> MenuBar {
    let item = |id: &str, label: &str| Node::Item(Item::new(CommandRef::new(id), label));
    let file = Menu::new(
        "File",
        vec![item("project.new", "New project…"), item("project.open", "Open folder…")]
            .into_iter()
            .chain(in_memory.then(|| item(DOWNLOAD, "Download")))
            .chain([Node::Separator, item(HOME, "Start page"), item(SETTINGS, "Settings…"), item("view.close_function", "Close the tab")])
            .collect(),
    )
    .role(MenuRole::File);
    let edit = Menu::new(
        "Edit",
        vec![
            item("history.undo", "Undo"),
            item("history.redo", "Redo"),
            Node::Separator,
            item(SELECT_ALL, "Select all"),
            item(SELECT_UPSTREAM, "Select upstream"),
            item(SELECT_DOWNSTREAM, "Select downstream"),
            item(SELECT_ALL_UPSTREAM, "Select everything upstream"),
            item(SELECT_ALL_DOWNSTREAM, "Select everything downstream"),
            Node::Separator,
            item(ARRANGE, "Arrange"),
            item(WIRE, "Start a wire from the terminal"),
            item(QUICK_INSERT, "Quick insertion…"),
            item(CUT, "Cut"),
            item(COPY, "Copy"),
            item(PASTE, "Paste"),
            item(DUPLICATE, "Duplicate"),
            item(DELETE, "Delete"),
            item(RENAME, "Rename…"),
            Node::Separator,
            item(DEFINITION, "Go to definition"),
            item(FORMAT, "Format file"),
            Node::Separator,
            item(SURROUND_MATCH, "Surround with match…"),
            item(SURROUND_HANDLE, "Surround with handle…"),
            item(SURROUND_FOR, "Surround with for…"),
            item(SURROUND_LOOP, "Surround with loop"),
            item(SURROUND_EVENTS, "Surround with events…"),
            item(EXTRACT_FUNCTION, "Make a function…"),
            item(ADD_ARM, "Add arm…"),
            item(ADD_CARRY, "Add carry…"),
            item(ADD_CLAUSE, "Add clause…"),
            item(CONTINUE_ON_ERROR, "Continue on error"),
            item(PARALLEL, "Parallel"),
            Node::Separator,
            item(PALETTE, "Command palette…"),
        ],
    )
    .role(MenuRole::Edit);
    let mut view = Vec::new();
    for (_, name, title) in PANELS {
        view.push(Node::Item(Item::new(toggle_panel(name), *title).check(true)));
    }
    view.push(Node::Item(Item::new(CommandRef::new("view.reset_layout"), "Reset layout")));
    view.push(Node::Separator);
    view.push(Node::Item(Item::new(set_view("diagram", None), "Diagram")));
    view.push(Node::Item(Item::new(set_view("text", None), "Text")));
    view.push(Node::Item(Item::new(set_view("text", Some("diagram")), "Text beside the diagram")));
    view.push(Node::Item(Item::new(set_view("block", None), "Block")));
    view.push(Node::Item(Item::new(set_view("panel", Some("diagram")), "Panel beside the diagram")));
    view.push(Node::Item(Item::new(CommandRef::new("view.operator_window"), "Operator window")));
    view.push(Node::Separator);
    view.push(item(FIT, "Fit"));
    view.push(item(ZOOM_ACTUAL, "Actual size"));
    view.push(item(PLANNED_DETACHED_MODE, "Every function in its window  ·  Planned"));
    view.push(Node::Item(Item::new(CommandRef::new("view.set_standard_view"), "Standard view everywhere").check(false)));
    view.push(Node::Item(Item::new(CommandRef::new(VALUES), "Values on the wires").check(true)));
    view.push(Node::Item(Item::new(CommandRef::new(COLOR_BY_TYPE), "Color wires by type").check(true)));
    view.push(Node::Item(Item::new(CommandRef::new(DARK), "Dark theme").check(false)));
    view.push(Node::Item(Item::new(CommandRef::new(LAB), "Lab look (slate, teal)").check(false)));
    view.push(Node::Item(Item::new(CommandRef::new(REDUCED_MOTION), "Reduced motion").check(false)));
    view.push(Node::Item(Item::new(CommandRef::new(DRAG_PANS), "Drag on the empty canvas pans").check(false)));
    view.push(Node::Item(Item::new(CommandRef::new(FIX_EVERY_NODE), "Fix every node at the first move").check(false)));
    view.push(Node::Item(Item::new(CommandRef::new(MARK_FIXED), "Mark the fixed nodes").check(true)));
    view.push(Node::Item(Item::new(CommandRef::new(REPLACE_WITH_ALT), "Replace a wire only with Alt").check(false)));
    view.push(Node::Item(Item::new(CommandRef::new(ACCEPT_MISMATCH), "Accept a wire of the wrong type").check(false)));
    view.push(Node::Item(Item::new(CommandRef::new(ROUTE_WITH_SHIFT_ALT), "Shift+Alt in place of Alt").check(false)));
    view.push(Node::Item(Item::new(CommandRef::new(AUTOPATCH), "Autopatch from the keyboard").check(true)));
    view.push(Node::Item(Item::new(CommandRef::new(INTO_WIRE), "Insert into a wire on a drop").check(true)));
    let view = Menu::new("View", view).role(MenuRole::View);
    // Real hardware where the host reaches it (io.md 9): not on the web.
    let real_hardware = hardware.then(|| Node::Item(Item::new(CommandRef::new(REAL_HARDWARE), "Real hardware").check(false)));
    let run = Menu::new(
        "Run",
        [
            item(RUN, "Run"),
            item(STOP, "Abort"),
            item(PLANNED_PAUSE, "Pause  ·  Planned, M5"),
            Node::Item(Item::new(CommandRef::new(RECORD), "Record values").check(false)),
            Node::Item(Item::new(CommandRef::new(REAL_TIME), "Real time").check(true)),
            Node::Separator,
            Node::Item(Item::new(CommandRef::with_params("view.open_trace", json!({})), "Values of the last run")),
            item(OPEN_TRACE, "Open a trace…"),
            Node::Separator,
            item(PLANNED_BREAKPOINT, "Toggle a breakpoint  ·  Planned, M5"),
            item(PLANNED_WATCH, "Watch a value  ·  Planned, M5"),
            Node::Separator,
        ]
        .into_iter()
        .chain(real_hardware)
        .chain([item(PLANNED_BUILD, "Build  ·  Planned, M6")])
        .collect(),
    );
    let mut help = Vec::new();
    if ai {
        help.extend([item(CONNECT_AGENT, "Connect an AI agent…"), Node::Separator]);
    }
    if updates {
        help.push(item(CHECK_UPDATES, "Check for Updates"));
    }
    help.push(item(ABOUT, "About LabCraft"));
    let help = Menu::new("Help", help).role(MenuRole::Help);
    MenuBar::new(vec![file, edit, view, run, help])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rows_of_the_menu_of_a_tab_are_commands_of_the_window() {
        let (catalog, _) = runtime_catalog(&keymap(Platform::Windows), &menus(false, false, true, true), &[], 1);
        let catalog = catalog.expect("the catalog of the window");
        for (id, label) in [
            ("view.detach", "Detach"),
            ("view.dock", "Dock"),
            ("view.close_function", "Close the tab"),
            ("view.close_others", "Close Others"),
            ("view.close_to_the_right", "Close to the Right"),
            ("view.close_all", "Close All"),
        ] {
            let def = catalog.defs().iter().find(|def| def.command.id == id);
            assert_eq!(def.map(|def| def.label.as_str()), Some(label), "{id}");
        }
    }

    /// ide.md 2: a view stays in `View` with its key, and a modifier held for a gesture has its cap.
    #[test]
    fn the_keys_of_the_views_show_in_their_menu_and_the_modifiers_have_caps() {
        let (mut bar, keymap) = (menus(false, false, true, true), keymap(Platform::Windows));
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
        let label = WINDOW_ACTIONS.iter().find(|(id, _)| *id == STOP).map(|(_, label)| *label);
        assert_eq!(label, Some("Abort the run"), "the palette and the hover of the button");
        let (catalog, _) = runtime_catalog(&keymap(Platform::Windows), &menus(false, false, true, true), &[], 1);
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
            ["Cmd+Shift+P", "F1"].as_slice(),
            &["Cmd+N"],
            &["Cmd+O"],
            &["Cmd+W"],
            &["Cmd+Z"],
            &["Cmd+Y", "Cmd+Shift+Z"],
            &["Cmd+0", "Cmd+1"],
            &["Cmd+A"],
            &["Alt+Left", "Alt+Right", "Shift+Alt+Left", "Shift+Alt+Right"],
            &["W", "Space", "Delete", "Backspace", "Shift+Alt+F", "F12"],
            &["Cmd+C", "Cmd+X", "Cmd+V", "Cmd+D"],
            &["Cmd+Shift+F"],
            &["Cmd+B", "Cmd+J", "Cmd+Alt+B", "Cmd+Shift+E", "Cmd+Shift+M"],
        ] {
            for key in keys {
                assert!(binding(key).is_some(), "{key}");
            }
        }
    }

    /// "Format file" has one key on each platform: with Cmd on macOS, where Shift+Option+F types `Ï` (notation 2.6).
    #[test]
    fn format_file_is_cmd_shift_f_on_macos_and_shift_alt_f_elsewhere() {
        let chord = |text: &str| craft_keymap::Chord::parse(text).unwrap();
        let format = CommandRef::new(FORMAT);
        let chords = |keymap: &Keymap| -> Vec<_> { keymap.bindings(&format).iter().filter_map(|binding| binding.trigger.chord()).collect() };
        let mac = keymap(Platform::Mac);
        assert_eq!(chords(&mac), [chord("Cmd+Shift+F")]);
        // The glyphs in the order of Apple, Shift then Command, as ⇧⌘P in ide.md 3.
        assert_eq!(key_of(&mac, &format).as_deref(), Some("⇧⌘F"));
        let in_text = mac.catalog().iter().filter(|def| def.scope.is_app() || def.scope.as_str() == TEXT_SCOPE);
        let holders = in_text.filter(|def| def.defaults.iter().any(|binding| binding.trigger.chord() == Some(chord("Cmd+Shift+F"))));
        assert_eq!(holders.map(|def| def.command.id.as_str()).collect::<Vec<_>>(), [FORMAT], "no other command takes it in the view `Text`");
        for platform in [Platform::Windows, Platform::Linux] {
            assert_eq!(chords(&keymap(platform)), [chord("Shift+Alt+F")], "{platform:?}");
        }
    }

    /// `Download`, right after `Open folder…`, only where the project is in memory (ide.md 12).
    #[test]
    fn download_is_in_the_file_menu_of_a_project_in_memory_only() {
        let file = |in_memory: bool| -> Vec<String> {
            let bar = menus(false, in_memory, true, true);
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

    #[test]
    fn the_palette_has_its_two_keys() {
        let keymap = keymap(Platform::Windows);
        assert_eq!(keymap.bindings(&CommandRef::new(PALETTE)).len(), 2);
        assert_eq!(key_of(&keymap, &CommandRef::new(PALETTE)).as_deref(), Some("Ctrl+Shift+P"));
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
