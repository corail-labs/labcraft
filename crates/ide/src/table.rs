//! The table of the commands of the window (ide.md 1, "One name for one thing"): the name of each command, the sentence that
//! its hover says, and its default keys, written once. The menus ([`keys::menus`]), the keymap ([`keys::keymap`]), the
//! command palette ([`crate::catalog::palette_entries`]) and the hovers of the icons read it, and none of them writes a name.
//!
//! A command of the session that has no row here has the name and the sentence of the registry of `engine`; a command that
//! turns a setting on and off has the title and the help of its setting.
//!
//! The entries of the context menus of the canvas have their names here too ([`menu_words`]), and so have those of the other
//! context menus that run no command of the window ([`MOVE_UP`] and the next).
//!
//! A name and a sentence are whole texts, never put together from pieces, so that a translation can give each one (#263).

use std::sync::LazyLock;

use craft_keymap::{CommandRef, Keymap, Platform};
use labcraft_editor::{Entry, Word, Words};
use labcraft_engine::settings as keyed;
use labcraft_engine::{registry, settings};

use crate::areas::Area;
use crate::keys;
use crate::pane::PANELS;

/// Where the keys of a command act (notation 2.6: the focus decides).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Acts {
    Everywhere,
    /// On the canvas that has the focus.
    OnCanvas,
    /// On the view `Text` that has the focus.
    InText,
}

/// A command of the window.
#[derive(Clone, Debug)]
pub struct Row {
    pub command: CommandRef,
    /// Its one name.
    pub name: &'static str,
    /// What it is called in a submenu whose title says the rest: `match…` in `Surround with ▸`.
    pub short: Option<&'static str>,
    /// What it does, in a sentence.
    pub says: &'static str,
    pub acts: Acts,
    keys: &'static [&'static str],
    /// Its keys on macOS, where they are others.
    mac: Option<&'static [&'static str]>,
    /// The key of commands.md 9.7 that it writes.
    pub setting: Option<&'static str>,
    /// It is a row of the command palette. The entry of a view in the menus is not: the palette has the one that shows it.
    pub in_palette: bool,
}

impl Row {
    /// Its default keys.
    pub fn keys(&self, platform: Platform) -> &'static [&'static str] {
        self.mac.filter(|_| platform == Platform::Mac).unwrap_or(self.keys)
    }

    /// The parameters that it gives to its command.
    pub fn params(&self) -> Option<&serde_json::Map<String, serde_json::Value>> {
        self.command.params.as_object().filter(|params| !params.is_empty())
    }

    fn keyed(mut self, keys: &'static [&'static str]) -> Row {
        self.keys = keys;
        self
    }

    /// The keys that the desktop alone has: in a browser, they are the browser's.
    fn keyed_on_desktop(self, keys: &'static [&'static str]) -> Row {
        if cfg!(target_arch = "wasm32") { self } else { self.keyed(keys) }
    }

    fn on_canvas(mut self, keys: &'static [&'static str]) -> Row {
        self.acts = Acts::OnCanvas;
        self.keyed(keys)
    }

    fn in_text(mut self, keys: &'static [&'static str]) -> Row {
        self.acts = Acts::InText;
        self.keyed(keys)
    }

    fn on_mac(mut self, keys: &'static [&'static str]) -> Row {
        self.mac = Some(keys);
        self
    }

    fn short(mut self, short: &'static str) -> Row {
        self.short = Some(short);
        self
    }

    fn writes(mut self, setting: &'static str) -> Row {
        self.setting = Some(setting);
        self
    }

    fn in_menus_only(mut self) -> Row {
        self.in_palette = false;
        self
    }
}

fn row(command: impl Into<CommandRef>, name: &'static str, says: &'static str) -> Row {
    Row { command: command.into(), name, short: None, says, acts: Acts::Everywhere, keys: &[], mac: None, setting: None, in_palette: true }
}

/// A command of the session, by the name of the registry, for its keys.
fn session(id: &'static str) -> Row {
    let (name, says) = registry::command(id).map_or((id, ""), |command| (command.label, command.summary));
    row(id, name, says)
}

/// A command that turns a setting on and off, by the title of the setting.
fn setting(id: &'static str, key: &'static str) -> Row {
    let (name, says) = settings::find(key).map_or((id, ""), |key| (key.title, key.help));
    row(id, name, says).writes(key)
}

/// What a view of the areas shows.
fn view_says(name: &str) -> &'static str {
    match name {
        "project" => "Show the functions and the types of the project",
        "palette" => "Show the functions and the structures to place",
        "search" => "Search the names, the constants and the documentation of the project",
        "build" => "Planned: make a program that starts without LabCraft",
        "debug" => "Planned: stop a run at a node, then go on step by step",
        "agent" => "Planned: talk with an AI agent here, in the window",
        "inspector" => "Show what is selected, and change it",
        "problems" => "Show the errors and the warnings of the project",
        "console" => "Show the lines that a run writes with console.write_line",
        "run" => "Show the runs and their results",
        _ => "",
    }
}

fn area(area: Area, says: &'static str) -> Row {
    row(keys::toggle_area(area.name()), area.label(), says)
}

static TABLE: LazyLock<Vec<Row>> = LazyLock::new(|| {
    use crate::keys::*;
    let mut table = vec![
        // The project and the window.
        session("project.new").keyed(&["Cmd+N"]),
        session("project.open").keyed(&["Cmd+O"]),
        row(HOME, "Start page", "Show the recent projects and the examples"),
        row(SETTINGS, "Settings…", "Change the settings of the user and of the project"),
        session("view.close_function").keyed(&["Cmd+W"]),
        row("function.create", "New function…", "Make an empty function in the project"),
        row(keys::NEW_STRUCT, "New struct type…", "Make a type that holds fields, each with its name and its type").short("Struct…"),
        row(keys::NEW_ENUM, "New enum type…", "Make a type that is one of a few names").short("Enum…"),
        row(keys::NEW_ALIAS, "New type alias…", "Give a name to a type, chosen in a list").short("Alias…"),
        // Editing.
        session("history.undo").keyed(&["Cmd+Z"]),
        session("history.redo").keyed(&["Cmd+Y", "Cmd+Shift+Z"]),
        row(CUT, "Cut", "Cut the selection").on_canvas(&["Cmd+X"]),
        row(COPY, "Copy", "Copy the selection").on_canvas(&["Cmd+C"]),
        row(PASTE, "Paste", "Paste into the frame").on_canvas(&["Cmd+V"]),
        row(DUPLICATE, "Duplicate", "Copy the selection beside itself").on_canvas(&["Cmd+D"]),
        row(DELETE, "Delete", "Delete the selection").on_canvas(&["Delete", "Backspace"]),
        row(RENAME, "Rename…", "Rename the node selected, or give it a label").on_canvas(&["F2"]),
        row(SELECT_ALL, "Select all", "Select every node of the frame").on_canvas(&["Cmd+A"]),
        row(SELECT_UPSTREAM, "Select upstream", "Add to the selection what feeds it").on_canvas(&["Shift+Alt+Left"]),
        row(SELECT_DOWNSTREAM, "Select downstream", "Add to the selection what it feeds").on_canvas(&["Shift+Alt+Right"]),
        row(SELECT_ALL_UPSTREAM, "Select everything upstream", "Add to the selection what feeds it, at every level")
            .on_canvas(&["Cmd+Shift+Alt+Left"]),
        row(SELECT_ALL_DOWNSTREAM, "Select everything downstream", "Add to the selection what it feeds, at every level")
            .on_canvas(&["Cmd+Shift+Alt+Right"]),
        row(QUICK_INSERT, "Add a node…", "Search a function, a structure or a constant, and place it").on_canvas(&["Space"]),
        row(WIRE, "Start a wire", "Start a wire from the terminal in focus").on_canvas(&["W"]),
        row(ARRANGE, "Arrange", "Place the selection automatically, or the whole function when nothing is selected").on_canvas(&["Shift+Alt+F"]),
        row(SURROUND_MATCH, "Surround with match…", "Put the nodes selected in a match").short("match…"),
        row(SURROUND_HANDLE, "Surround with handle…", "Put the nodes selected in a handle").short("handle…"),
        row(SURROUND_FOR, "Surround with for…", "Put the nodes selected in a for").short("for…"),
        row(SURROUND_LOOP, "Surround with loop", "Put the nodes selected in a loop").short("loop"),
        row(SURROUND_EVENTS, "Surround with events…", "Put the nodes selected in an events").short("events…"),
        row(ADD_ARM, "Add arm…", "Add an arm to the structure selected"),
        row(ADD_CARRY, "Add carry…", "Add a carry to the loop selected"),
        row(ADD_CLAUSE, "Add clause…", "Add a clause to the for selected"),
        row(CONTINUE_ON_ERROR, "Continue on error", "Let the loop selected go on after an error, or stop at it"),
        row(PARALLEL, "Parallel", "Run the iterations of the for selected at the same time, or one after the other"),
        row(EXTRACT_FUNCTION, "Make a function…", "Move the nodes selected into a new function, and call it in their place"),
        row(FIND, "Find…", "Find a text in the function shown, on its diagram or in its text").keyed_on_desktop(&["Cmd+F"]),
        // Shift+Option+F types a character on macOS, and the field keeps it (notation 2.6); Cmd+Shift+F shows `Search`.
        row(FORMAT, "Format file", "Write the text of the file in its canonical form").in_text(&["Shift+Alt+F"]).on_mac(&["Cmd+Alt+L"]),
        // Alt+Left and Alt+Right move by a word in a text of a Mac, and are the browser's on the web.
        session(BACK).keyed_on_desktop(&["Alt+Left"]).on_mac(&["Ctrl+-"]),
        session(FORWARD).keyed_on_desktop(&["Alt+Right"]).on_mac(&["Ctrl+Shift+-"]),
        // The call selected on the canvas, or the name at the cursor of the view `Text`: the window tells which.
        row(DEFINITION, "Go to definition", "Open the function of the call selected, or show where the name at the cursor is defined")
            .keyed(&["F12"]),
        row(USES, "Find every use", "List every use of the call selected, of the element selected, or of the function or the type shown")
            .keyed(&["Shift+F12"]),
        row(NEXT_PROBLEM, "Next problem", "Go to the next problem of the function shown, on the node that it names").keyed(&["F8"]),
        row(PREVIOUS_PROBLEM, "Previous problem", "Go to the previous problem of the function shown, on the node that it names").keyed(&["Shift+F8"]),
        // The window.
        row(PALETTE, "Command palette…", "Search every command, and run it").keyed(&["Cmd+Shift+P"]),
        area(Area::Left, "Show the left area, or fold it").keyed(&["Cmd+B"]),
        area(Area::Bottom, "Show the bottom area, or fold it").keyed(&["Cmd+J"]),
        area(Area::Right, "Show the right area, or fold it").keyed(&["Cmd+Alt+B"]),
        row(DARK, "Dark theme", "Draw the window and the canvas on a dark ground").writes(keyed::THEME),
        row(LAB, "Lab look", "Slate and teal, in place of graphite and indigo").writes(keyed::LOOK),
        row(LABCRAFT, "LabCraft look", "Graphite and yellow, in place of graphite and indigo").writes(keyed::LOOK),
        row(FUNCTIONS_IN_WINDOWS, "Every function in its window", "Open each function in a window of its own, beside a narrow window of the project")
            .writes(keyed::FUNCTIONS_IN_WINDOWS),
        row(set_view("diagram", None), "Diagram", "Show the diagram of the function"),
        row(set_view("text", None), "Text", "Show the text of the file"),
        row(set_view("block", None), "Block", "Show the block that a call of the function draws"),
        row(set_view("panel", None), "Panel", "Show the front panel of the function"),
        row(set_view("type", None), "Type", "Show the form of the type"),
        row(set_view("text", Some("diagram")), "Text beside the diagram", "Show the text and the diagram side by side"),
        row(set_view("panel", Some("diagram")), "Panel beside the diagram", "Show the front panel and the diagram side by side"),
        row(FIT, "Fit", "Show the whole diagram in the view").keyed(&["Cmd+0"]),
        // In a browser, Ctrl+1 shows its first tab: the menu of the zoom gives 100 %.
        row(ZOOM_ACTUAL, "Actual size", "Zoom the diagram to 100 %").keyed_on_desktop(&["Cmd+1"]),
        row(DETACHED_INSPECTOR, "Inspector in this window", "Show the Inspector beside the canvas of this detached window, or hide it"),
        row(DETACHED_PALETTE, "Palette in this window", "Show the Palette beside the canvas of this detached window, or hide it"),
        // The settings that a command turns on and off.
        setting(VALUES, keyed::VALUES_SHOWN),
        setting(COLOR_BY_TYPE, keyed::COLOR_BY_TYPE),
        setting(REDUCED_MOTION, keyed::REDUCED_MOTION),
        setting(DRAG_PANS, keyed::DRAG_PANS),
        setting(FIX_EVERY_NODE, keyed::FIX_EVERY_NODE),
        setting(MARK_FIXED, keyed::MARK_FIXED),
        setting(REPLACE_WITH_ALT, keyed::REPLACE_WITH_ALT),
        setting(ACCEPT_MISMATCH, keyed::ACCEPT_MISMATCH),
        setting(ROUTE_WITH_SHIFT_ALT, keyed::ROUTE_WITH_SHIFT_ALT),
        setting(AUTOPATCH, keyed::AUTOPATCH),
        setting(INTO_WIRE, keyed::INTO_WIRE),
        setting(RECORD, keyed::RECORD_VALUES),
        setting(REAL_TIME, keyed::REAL_TIME),
        // Runs: not in a browser, where runs cannot go (D-22) and F5 reloads the page.
        row(RUN, "Run", "Run the function shown").keyed_on_desktop(&["F5"]),
        row(STOP, "Abort", "End the run now").keyed_on_desktop(&["Shift+F5"]),
        row(REAL_HARDWARE, "Real hardware", "Run on the real instruments and devices, or on the simulation again"),
        row(OPEN_TRACE, "Open a trace…", "Show the values that a trace file holds"),
        row(EXPORT_DIAGRAM, "Export the diagram…", "Write the diagram of the function, whole, in a PNG or an SVG file"),
        // Help.
        row(HELP, "Help for this panel", "Show the help of what is selected, or go back from it to where the keyboard was").keyed(&["F1"]),
        session(TOGGLE_HELP),
        row(HELP_EXAMPLE, "Install and run an example", "Read in the browser how to install LabCraft, run an example and read its result"),
        row(HELP_PROGRAM, "Draw your first program", "Read in the browser how to draw a small program with the mouse, and run it"),
        row(HELP_PANEL, "Give it a panel and run it", "Read in the browser how to make the panel of that program, and run it as its operator"),
        row(CONNECT_AGENT, "Connect an AI agent…", "Add LabCraft to the MCP clients of this computer"),
        row(REPORT_BUG, "Report a bug…", "Write a report, see exactly what it says, then open it as a GitHub issue or copy it"),
        row(CHECK_UPDATES, "Check for updates", "Ask GitHub for a newer release"),
        row(ABOUT, "About LabCraft", "Show the version, the licences and the address of the project"),
    ];
    // Not in a browser, where the page holds the project in memory and `Download` saves it (ide.md 12).
    if !cfg!(target_arch = "wasm32") {
        table.push(row(SAVE, "Save", "Enter the field that is open: every change is already written, as you make it").keyed(&["Cmd+S"]));
    }
    for (_, name, title) in PANELS {
        // The entry of a menu folds the area of a view already shown; the key and the palette only show it.
        table.push(row(toggle_panel(name), title, view_says(name)).in_menus_only());
        let shows = row(show_panel(name), title, view_says(name));
        table.push(match *name {
            "project" => shows.keyed(&["Cmd+Shift+E"]),
            "problems" => shows.keyed(&["Cmd+Shift+M"]),
            "search" => shows.keyed(&["Cmd+Shift+F"]),
            _ => shows,
        });
    }
    table
});

/// Every row of the table.
pub fn rows() -> &'static [Row] {
    &TABLE
}

/// The row of a command, by its id and its parameters; one whose parameters no row gives (a tab, a folder) has the row of
/// its id alone.
pub fn find(command: &CommandRef) -> Option<&'static Row> {
    TABLE.iter().find(|row| row.command == *command).or_else(|| row_of(&command.id))
}

/// The row of a command with no parameters, by its id.
pub fn row_of(id: &str) -> Option<&'static Row> {
    TABLE.iter().find(|row| row.command.id == *id && row.params().is_none())
}

/// The name of a command and the sentence that says what it does: those of its row, else those of the registry.
pub fn said(command: &CommandRef) -> (&'static str, &'static str) {
    find(command)
        .map(|row| (row.name, row.says))
        .or_else(|| registry::command(&command.id).map(|command| (command.label, command.summary)))
        .unwrap_or_default()
}

/// The name of a command with no parameters.
pub fn name(id: &str) -> &'static str {
    row_of(id).map(|row| row.name).or_else(|| registry::command(id).map(|command| command.label)).unwrap_or_default()
}

/// The name of a command with no parameters in a context menu: the shorter one that it has in a submenu, if any.
pub fn short(id: &str) -> &'static str {
    row_of(id).and_then(|row| row.short).unwrap_or_else(|| name(id))
}

/// The entries of a line of the view `Type` (ide.md 3).
pub const MOVE_UP: &str = "Move up";
pub const MOVE_DOWN: &str = "Move down";
pub const REMOVE_THE_VALUE: &str = "Remove the value";
/// The submenu of the kinds of a new type.
pub const NEW_TYPE: &str = "New type";
/// `Help for this panel` in a context menu: the help of what the menu is on (ide.md 4).
pub const HELP_HERE: &str = "Help";
/// Of a node, a terminal or an element of a panel, which is then placed automatically.
pub const REMOVE_THE_POSITION: &str = "Remove the fixed position";

/// What an entry of a context menu of the canvas is called.
enum Named {
    /// As the command that it runs, whose key it shows.
    Command(&'static str),
    /// As the command that it runs, whose key it shows, by a name of its own.
    Called(&'static str, &'static str),
    /// In its own words, `{}` where the name of a value, of an arm or of a part goes.
    Own(&'static str),
    /// In its own words, with a key that the canvas itself reads.
    Keyed(&'static str, &'static str),
}

/// The name of each entry of the context menus of the canvas (notation 2.6).
fn entry_name(entry: Entry) -> Named {
    use Named::{Called, Command, Keyed, Own};
    match entry {
        Entry::Constant => Keyed("Constant…", "Enter"),
        Entry::Element => Keyed("Element…", "Enter"),
        Entry::StartWire => Command(keys::WIRE),
        Entry::RemoveConstant => Own("Remove the constant"),
        Entry::RemoveValue => Own("Remove value"),
        Entry::RemoveElement => Own("Remove the element"),
        Entry::DetachConstant => Own("Detach the constant"),
        Entry::TakeField => Own("Take a field"),
        Entry::Field => Own("{}"),
        Entry::MakeInput => Own("Make an input of the function"),
        Entry::MakeOutput => Own("Make an output of the function"),
        Entry::OfNode => Own("Node {}"),
        Entry::InsertNode => Own("Insert a node…"),
        Entry::BranchToNode => Own("Branch to a new node…"),
        Entry::ArrangeWire => Own("Arrange this wire"),
        Entry::RemoveThisBranch => Own("Remove this branch"),
        Entry::RemoveBranchTo => Own("Remove the branch to `{}`"),
        Entry::RemoveABranch => Own("Remove a branch"),
        Entry::BranchTo => Own("`{}`"),
        Entry::Rename => Command(keys::RENAME),
        Entry::Label => Own("Label…"),
        Entry::Unit => Own("Unit…"),
        Entry::Type => Own("Type…"),
        Entry::RemoveTypes => Own("Remove the types"),
        Entry::Attach => Own("Attach to its input"),
        Entry::Unfold => Own("Unfold"),
        Entry::Fold => Own("Fold"),
        Entry::Arrange => Command(keys::ARRANGE),
        Entry::RemoveSize => Own("Remove the fixed size"),
        Entry::ResetBlock => Own("Reset the terminals of this block"),
        Entry::SurroundWith => Own("Surround with"),
        Entry::Match => Command(keys::SURROUND_MATCH),
        Entry::Handle => Command(keys::SURROUND_HANDLE),
        Entry::For => Command(keys::SURROUND_FOR),
        Entry::Loop => Command(keys::SURROUND_LOOP),
        Entry::Events => Command(keys::SURROUND_EVENTS),
        Entry::Extract => Command(keys::EXTRACT_FUNCTION),
        Entry::AddArm => Command(keys::ADD_ARM),
        Entry::EditPatterns => Own("Edit patterns of `{}`…"),
        Entry::WithItsValue => Own("With its value"),
        Entry::RemoveArm => Own("Remove arm `{}`"),
        Entry::AddCarry => Command(keys::ADD_CARRY),
        Entry::AddClause => Command(keys::ADD_CLAUSE),
        Entry::AddUntil => Own("Add until"),
        Entry::RemoveUntil => Own("Remove until"),
        Entry::MakeNotch => Own("Make it a notch"),
        Entry::MakeCarry => Own("Make it a carry"),
        Entry::MakeCollect => Own("Make it a collect"),
        Entry::MakeLast => Own("Make it a last"),
        Entry::RemoveCarry => Own("Remove carry `{}`"),
        Entry::RemoveClause => Own("Remove clause `{}`"),
        Entry::RemoveCollect => Own("Remove collect `{}`"),
        Entry::RemoveLast => Own("Remove last `{}`"),
        Entry::ContinueOnError => Command(keys::CONTINUE_ON_ERROR),
        Entry::Parallel => Command(keys::PARALLEL),
        Entry::Default => Own("Default…"),
        Entry::MakeRequired => Own("Make required"),
        Entry::OnPanel => Own("Add to the front panel"),
        Entry::RemovePlace => Own(REMOVE_THE_POSITION),
        Entry::AddInput => Own("Add input"),
        Entry::AddOutput => Own("Add output"),
        Entry::AddNode => Command(keys::QUICK_INSERT),
        Entry::SelectAll => Command(keys::SELECT_ALL),
        Entry::Fit => Command(keys::FIT),
        Entry::Cut => Command(keys::CUT),
        Entry::Copy => Command(keys::COPY),
        Entry::Paste => Command(keys::PASTE),
        Entry::Duplicate => Command(keys::DUPLICATE),
        Entry::Delete => Command(keys::DELETE),
        Entry::Definition => Command(keys::DEFINITION),
        Entry::Uses => Command(keys::USES),
        Entry::Help => Called(keys::HELP, HELP_HERE),
    }
}

/// The name of a view of a tab.
pub fn name_of_view(kind: labcraft_engine::view::ViewKind) -> &'static str {
    find(&keys::set_view(kind.as_str(), None)).map_or("", |row| row.name)
}

/// The name of an entry of the context menus of the canvas, for a text that says where it is.
pub fn entry(entry: Entry) -> &'static str {
    match entry_name(entry) {
        Named::Command(id) => name(id),
        Named::Own(name) | Named::Keyed(name, _) | Named::Called(_, name) => name,
    }
}

/// The names and the keys of the entries of the context menus of the canvas (notation 2.6): those of the command that an
/// entry runs, by its short name in a submenu whose title says the rest, else its own.
pub fn menu_words(keymap: &Keymap) -> Words {
    let word = |entry: &Entry| {
        let (name, key) = match entry_name(*entry) {
            Named::Command(id) => (row_of(id).map_or(id, |row| row.short.unwrap_or(row.name)), keys::key_of(keymap, &CommandRef::new(id))),
            Named::Called(id, name) => (name, keys::key_of(keymap, &CommandRef::new(id))),
            Named::Own(name) => (name, None),
            Named::Keyed(name, key) => (name, Some(key.to_owned())),
        };
        (*entry, Word { name: name.to_owned(), key })
    };
    Entry::ALL.iter().map(word).collect()
}

/// The commands of the menu of the tab of a function or of a type (ide.md 3).
pub const TAB_MENU: &[&str] =
    &["view.detach", "view.dock", "view.close_function", "view.close_others", "view.close_to_the_right", "view.close_all", keys::USES];

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::keys::Offers;

    /// The commands in no menu and no setting, by their domain (ide.md 2): an agent, a script, a gesture of the canvas or a
    /// panel runs them, and the command palette lists them.
    const PALETTE_ONLY: &[(&str, &str)] = &[
        ("ide", "save detached_inspector detached_palette"),
        ("guide", "read"),
        ("functions", "list block"),
        ("project", "describe uses search"),
        ("file", "read write rename delete format"),
        ("library", "add check copy_into_project create move rename set_folder set_manifest set_private set_mask unlink"),
        ("simulation", "describe"),
        ("run", "start wait status panel set_element abort trace queues"),
        ("diagram", "svg export"),
        ("commands", "list describe execute batch"),
        ("history", "list"),
        ("diagnostics", "bug_report"),
        ("node", "add delete set_template set_unit set_types move place reframe set_view set_label resize"),
        ("constant", "add set"),
        ("value", "rename"),
        ("wire", "connect disconnect enter leave route"),
        ("input", "set_constant clear_constant set_element add_value remove_value"),
        ("layout", "arrange"),
        ("frame", "resize"),
        ("terminal", "move"),
        ("block", "set_terminal set_size set_band set_color set_fill set_stroke set_outline reset"),
        ("panel", "add delete move free resize rename set_kind set_argument"),
        (
            "structure",
            "surround add_arm set_patterns add_carry add_clause add_collect add_last add_until add_yield remove_part set_passage \
             inline_carry set_carry_type set_option",
        ),
        ("function", "extract set_doc"),
        ("signature", "add remove rename set_type update_readers set_default set_doc"),
        ("type", "create add_member rename_member set_member move_member remove_member set_alias set_doc uses"),
        ("fragment", "copy paste"),
        ("settings", "get set"),
        ("view", "open show_function show_file set_state get_state select move_tab close_operator_window"),
        ("agents", "disconnect set_policy answer_consent answer_project"),
        ("text", "save recovered discard"),
    ];

    /// The commands that a menu outside the bar has: a tab, a view, a bar of icons, a line of `Project`.
    const OTHER_MENUS: &[&str] = &[
        "view.move_panel",
        "view.toggle_icon",
        "view.reset_bar",
        keys::COLLAPSE_PROJECT,
        keys::SHOW_IN_PROJECT,
        "function.create",
        keys::NEW_STRUCT,
        keys::NEW_ENUM,
        keys::NEW_ALIAS,
        "function.rename",
        "type.rename",
    ];

    fn all_offers() -> [Offers; 2] {
        [false, true].map(|type_shown| Offers {
            ai: true,
            agents: true,
            in_memory: true,
            windows: true,
            in_windows: false,
            hardware: true,
            updates: true,
            tab_shown: true,
            type_shown,
            back: true,
            forward: true,
            no_export: None,
            no_run: None,
        })
    }

    /// Scenario 3 of acceptance-0.9.0.md, point 1 (#929).
    #[test]
    fn each_command_is_in_a_menu_in_the_settings_or_in_the_palette_alone() {
        let bars = all_offers().map(|offers| keys::menus(&offers));
        let mut placed: BTreeSet<String> = bars.iter().flat_map(|bar| bar.items()).map(|item| item.command.id.clone()).collect();
        placed.extend(TAB_MENU.iter().chain(OTHER_MENUS).map(|id| (*id).to_owned()));
        placed.extend(rows().iter().filter(|row| row.setting.is_some()).map(|row| row.command.id.clone()));
        let alone: BTreeSet<String> =
            PALETTE_ONLY.iter().flat_map(|(domain, verbs)| verbs.split_whitespace().map(move |verb| format!("{domain}.{verb}"))).collect();
        let every: BTreeSet<String> =
            registry::commands().iter().map(|command| command.id.to_owned()).chain(rows().iter().map(|row| row.command.id.clone())).collect();
        let nowhere: Vec<&String> = every.iter().filter(|id| !placed.contains(*id) && !alone.contains(*id)).collect();
        assert!(nowhere.is_empty(), "no place: put each in a menu (`keys::menus`), or in `PALETTE_ONLY`: {nowhere:?}");
        let twice: Vec<&String> = alone.intersection(&placed).collect();
        assert!(twice.is_empty(), "in a menu, so not in `PALETTE_ONLY`: {twice:?}");
        let gone: Vec<&String> = alone.difference(&every).collect();
        assert!(gone.is_empty(), "no command of this name: {gone:?}");
    }

    /// Scenario 3, point 2: one name, with a capital on its first word alone.
    #[test]
    fn a_name_has_a_capital_on_its_first_word_alone() {
        let names = rows().iter().flat_map(|row| [Some(row.name), row.short]).flatten();
        for name in names.chain(registry::commands().iter().map(|command| command.label)) {
            let capitals: Vec<&str> =
                name.split_whitespace().skip(1).filter(|word| word.starts_with(char::is_uppercase)).filter(|word| *word != "LabCraft").collect();
            // `Shift+Alt in place of Alt` names a key, and `an AI agent` is written so.
            let allowed = capitals.iter().all(|word| ["AI", "Alt"].contains(word));
            assert!(allowed, "{name}: {capitals:?}");
        }
        // The short name of a submenu is the word of the language: `match…`.
        for name in rows().iter().map(|row| row.name).chain(registry::commands().iter().map(|command| command.label)) {
            assert!(name.starts_with(char::is_uppercase), "{name}");
        }
    }

    /// Scenario 4 of acceptance-0.9.0.md, point 5: an entry of the context menus that runs a command has its name and its key.
    #[test]
    fn an_entry_of_the_canvas_has_the_name_and_the_key_of_its_command() {
        let words = menu_words(&keys::keymap(Platform::Windows));
        for (entry, name, key) in [
            (Entry::Rename, "Rename…", Some("F2")),
            (Entry::StartWire, "Start a wire", Some("W")),
            // As the menu bar writes it.
            (Entry::Arrange, "Arrange", Some("Alt+Shift+F")),
            (Entry::Cut, "Cut", Some("Ctrl+X")),
            (Entry::Delete, "Delete", Some("Delete")),
            (Entry::Definition, "Go to definition", Some("F12")),
            (Entry::Uses, "Find every use", Some("Shift+F12")),
            (Entry::AddNode, "Add a node…", Some("Space")),
            (Entry::Extract, "Make a function…", None),
            // Its submenu says the rest.
            (Entry::Match, "match…", None),
            (Entry::Constant, "Constant…", Some("Enter")),
            (Entry::RemoveArm, "Remove arm `{}`", None),
        ] {
            let word = &words[&entry];
            assert_eq!((word.name.as_str(), word.key.as_deref()), (name, key), "{entry:?}");
        }
        for entry in Entry::ALL {
            let word = &words[entry];
            assert!(!word.name.is_empty() && !word.name.contains("ide."), "{entry:?}: {}", word.name);
            assert!(word.name.matches("{}").count() < 2, "{entry:?}: one value at most, {}", word.name);
        }
    }

    #[test]
    fn each_row_has_a_name_and_a_sentence() {
        for row in rows() {
            assert!(!row.name.is_empty() && !row.says.is_empty(), "{:?}", row.command);
            assert!(!row.name.contains('.') && !row.says.ends_with(". "), "{:?}: {}", row.command, row.name);
        }
    }

    /// The history names a step by the registry: the same name, but for the "…" of what the window asks first.
    #[test]
    fn a_command_of_the_session_has_the_name_of_the_registry() {
        for row in rows().iter().filter(|row| row.params().is_none()) {
            let Some(command) = registry::command(&row.command.id) else { continue };
            assert_eq!(row.name.trim_end_matches('…'), command.label.trim_end_matches('…'), "{}", command.id);
        }
    }

    /// Two rows for one command would be two names again.
    #[test]
    fn a_command_has_one_row() {
        for (at, row) in rows().iter().enumerate() {
            assert!(!rows().iter().skip(at + 1).any(|other| other.command == row.command), "{:?}", row.command);
        }
    }
}
