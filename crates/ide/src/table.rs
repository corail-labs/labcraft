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
//! A name and a sentence are whole texts, never put together from pieces, so that a translation can give each one. The table holds
//! them in English ([`en!`]); what reads it gets them in the language of the window ([`Row::name`], [`Row::says`], [`said`], [`name`]).

use std::sync::LazyLock;

use craft_keymap::{CommandRef, Keymap, Platform};
use kit_i18n::{Said, en, text};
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
    /// Its one name, in English.
    label: &'static str,
    /// What it is called in a submenu whose title says the rest, in English: `match…` in `Surround with ▸`.
    label_in_submenu: Option<&'static str>,
    /// What it does, in a sentence, in English.
    sentence: &'static str,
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
    /// Its one name.
    pub fn name(&self) -> &'static str {
        // The rows of one command that give it other parameters have other names.
        if self.params().is_some() { text(self.label) } else { kit_i18n::command(self.command.id.as_str(), self.label) }
    }

    /// What it is called in a submenu whose title says the rest: `match…` in `Surround with ▸`.
    pub fn short(&self) -> Option<&'static str> {
        self.label_in_submenu.map(text)
    }

    /// What it does, in a sentence.
    pub fn says(&self) -> &'static str {
        text(self.sentence)
    }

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

    fn in_submenu(mut self, label: &'static str) -> Row {
        self.label_in_submenu = Some(label);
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

fn row(command: impl Into<CommandRef>, label: &'static str, sentence: &'static str) -> Row {
    Row {
        command: command.into(),
        label,
        label_in_submenu: None,
        sentence,
        acts: Acts::Everywhere,
        keys: &[],
        mac: None,
        setting: None,
        in_palette: true,
    }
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
        "project" => en!("Show the functions and the types of the project"),
        "palette" => en!("Show the functions and the structures to place"),
        "search" => en!("Search the names, the constants and the documentation of the project"),
        "build" => en!("Planned: make a program that starts without LabCraft"),
        "debug" => en!("Planned: stop a run at a node, then go on step by step"),
        "agent" => en!("Planned: talk with an AI agent here, in the window"),
        "inspector" => en!("Show what is selected, and change it"),
        "problems" => en!("Show the errors and the warnings of the project"),
        "console" => en!("Show the lines that a run writes with console.write_line"),
        "run" => en!("Show the runs and their results"),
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
        row(HOME, en!("Start page"), en!("Show the recent projects and the examples")),
        row(SETTINGS, en!("Settings…"), en!("Change the settings of the user and of the project")),
        session("view.close_function").keyed(&["Cmd+W"]),
        row("function.create", en!("New function…"), en!("Make an empty function in the project")),
        row(keys::NEW_STRUCT, en!("New struct type…"), en!("Make a type that holds fields, each with its name and its type"))
            .in_submenu(en!("Struct…")),
        row(keys::NEW_ENUM, en!("New enum type…"), en!("Make a type that is one of a few names")).in_submenu(en!("Enum…")),
        row(keys::NEW_ALIAS, en!("New type alias…"), en!("Give a name to a type, chosen in a list")).in_submenu(en!("Alias…")),
        row("library.create", en!("New library…"), en!("Make a library: a folder of the project with its page, and no function yet")),
        row("library.add", en!("Add library…"), en!("Use a library of another project, by a link to its folder or a copy")),
        row("library.set_folder", en!("Choose another folder…"), en!("Say where a library of another folder is now")),
        // Editing.
        session("history.undo").keyed(&["Cmd+Z"]),
        session("history.redo").keyed(&["Cmd+Y", "Cmd+Shift+Z"]),
        row(CUT, en!("Cut"), en!("Cut the selection")).on_canvas(&["Cmd+X"]),
        row(COPY, en!("Copy"), en!("Copy the selection")).on_canvas(&["Cmd+C"]),
        row(PASTE, en!("Paste"), en!("Paste into the frame")).on_canvas(&["Cmd+V"]),
        row(DUPLICATE, en!("Duplicate"), en!("Copy the selection beside itself")).on_canvas(&["Cmd+D"]),
        row(DELETE, en!("Delete"), en!("Delete the selection")).on_canvas(&["Delete", "Backspace"]),
        row(RENAME, en!("Rename…"), en!("Rename the node selected, or give it a label")).on_canvas(&["F2"]),
        row(SELECT_ALL, en!("Select all"), en!("Select every node of the frame")).on_canvas(&["Cmd+A"]),
        row(SELECT_UPSTREAM, en!("Select upstream"), en!("Add to the selection what feeds it")).on_canvas(&["Shift+Alt+Left"]),
        row(SELECT_DOWNSTREAM, en!("Select downstream"), en!("Add to the selection what it feeds")).on_canvas(&["Shift+Alt+Right"]),
        row(SELECT_ALL_UPSTREAM, en!("Select everything upstream"), en!("Add to the selection what feeds it, at every level"))
            .on_canvas(&["Cmd+Shift+Alt+Left"]),
        row(SELECT_ALL_DOWNSTREAM, en!("Select everything downstream"), en!("Add to the selection what it feeds, at every level"))
            .on_canvas(&["Cmd+Shift+Alt+Right"]),
        row(QUICK_INSERT, en!("Add a node…"), en!("Search a function, a structure or a constant, and place it")).on_canvas(&["Space"]),
        row(WIRE, en!("Start a wire"), en!("Start a wire from the terminal in focus")).on_canvas(&["W"]),
        row(ARRANGE, en!("Arrange"), en!("Place the selection automatically, or the whole function when nothing is selected"))
            .on_canvas(&["Shift+Alt+F"]),
        row(SURROUND_MATCH, en!("Surround with match…"), en!("Put the nodes selected in a match")).in_submenu(en!("match…")),
        row(SURROUND_HANDLE, en!("Surround with handle…"), en!("Put the nodes selected in a handle")).in_submenu(en!("handle…")),
        row(SURROUND_FOR, en!("Surround with for…"), en!("Put the nodes selected in a for")).in_submenu(en!("for…")),
        row(SURROUND_LOOP, en!("Surround with loop"), en!("Put the nodes selected in a loop")).in_submenu(en!("loop")),
        row(SURROUND_EVENTS, en!("Surround with events…"), en!("Put the nodes selected in an events")).in_submenu(en!("events…")),
        row(ADD_ARM, en!("Add arm…"), en!("Add an arm to the structure selected")),
        row(ADD_CARRY, en!("Add carry…"), en!("Add a carry to the loop selected")),
        row(ADD_CLAUSE, en!("Add clause…"), en!("Add a clause to the for selected")),
        row(CONTINUE_ON_ERROR, en!("Continue on error"), en!("Let the loop selected go on after an error, or stop at it")),
        row(PARALLEL, en!("Parallel"), en!("Run the iterations of the for selected at the same time, or one after the other")),
        row(EXTRACT_FUNCTION, en!("Make a function…"), en!("Move the nodes selected into a new function, and call it in their place")),
        row(FIND, en!("Find…"), en!("Find a text in the function shown, on its diagram or in its text")).keyed_on_desktop(&["Cmd+F"]),
        // Shift+Option+F types a character on macOS, and the field keeps it (notation 2.6); Cmd+Shift+F shows `Search`.
        row(FORMAT, en!("Format file"), en!("Write the text of the file in its canonical form")).in_text(&["Shift+Alt+F"]).on_mac(&["Cmd+Alt+L"]),
        // Alt+Left and Alt+Right move by a word in a text of a Mac, and are the browser's on the web.
        session(BACK).keyed_on_desktop(&["Alt+Left"]).on_mac(&["Ctrl+-"]),
        session(FORWARD).keyed_on_desktop(&["Alt+Right"]).on_mac(&["Ctrl+Shift+-"]),
        // The call selected on the canvas, or the name at the cursor of the view `Text`: the window tells which.
        row(DEFINITION, en!("Go to definition"), en!("Open the function of the call selected, or show where the name at the cursor is defined"))
            .keyed(&["F12"]),
        row(USES, en!("Find every use"), en!("List every use of the call selected, of the element selected, or of the function or the type shown"))
            .keyed(&["Shift+F12"]),
        row(NEXT_PROBLEM, en!("Next problem"), en!("Go to the next problem of the function shown, on the node that it names")).keyed(&["F8"]),
        row(PREVIOUS_PROBLEM, en!("Previous problem"), en!("Go to the previous problem of the function shown, on the node that it names"))
            .keyed(&["Shift+F8"]),
        // The window.
        row(PALETTE, en!("Command palette…"), en!("Search every command, and run it")).keyed(&["Cmd+Shift+P"]),
        area(Area::Left, en!("Show the left area, or fold it")).keyed(&["Cmd+B"]),
        area(Area::Bottom, en!("Show the bottom area, or fold it")).keyed(&["Cmd+J"]),
        area(Area::Right, en!("Show the right area, or fold it")).keyed(&["Cmd+Alt+B"]),
        row(DARK, en!("Dark theme"), en!("Draw the window and the canvas on a dark ground")).writes(keyed::THEME),
        row(LAB, en!("Lab look"), en!("Slate and teal, in place of graphite and indigo")).writes(keyed::LOOK),
        row(LABCRAFT, en!("LabCraft look"), en!("Graphite and yellow, in place of graphite and indigo")).writes(keyed::LOOK),
        row(
            FUNCTIONS_IN_WINDOWS,
            en!("Every function in its window"),
            en!("Open each function in a window of its own, beside a narrow window of the project"),
        )
        .writes(keyed::FUNCTIONS_IN_WINDOWS),
        row(set_view("diagram", None), en!("Diagram"), en!("Show the diagram of the function")),
        row(set_view("text", None), en!("Text"), en!("Show the text of the file")),
        row(set_view("block", None), en!("Block"), en!("Show the block that a call of the function draws")),
        row(set_view("panel", None), en!("Panel"), en!("Show the front panel of the function")),
        row(set_view("type", None), en!("Type"), en!("Show the form of the type")),
        row(set_view("page", None), en!("Page"), en!("Show the page of the library: its fields, its functions and its types")),
        row(set_view("text", Some("diagram")), en!("Text beside the diagram"), en!("Show the text and the diagram side by side")),
        row(set_view("panel", Some("diagram")), en!("Panel beside the diagram"), en!("Show the front panel and the diagram side by side")),
        row(FIT, en!("Fit"), en!("Show the whole diagram in the view")).keyed(&["Cmd+0"]),
        // In a browser, Ctrl+1 shows its first tab: the menu of the zoom gives 100 %.
        row(ZOOM_ACTUAL, en!("Actual size"), en!("Zoom the diagram to 100 %")).keyed_on_desktop(&["Cmd+1"]),
        row(DETACHED_INSPECTOR, en!("Inspector in this window"), en!("Show the Inspector beside the canvas of this detached window, or hide it")),
        row(DETACHED_PALETTE, en!("Palette in this window"), en!("Show the Palette beside the canvas of this detached window, or hide it")),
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
        row(RUN, en!("Run"), en!("Run the function shown")).keyed_on_desktop(&["F5"]),
        row(STOP, en!("Abort"), en!("End the run now")).keyed_on_desktop(&["Shift+F5"]),
        row(REAL_HARDWARE, en!("Real hardware"), en!("Run on the real instruments and devices, or on the simulation again")),
        row(OPEN_ZIP, en!("Open a zip…"), en!("Open the folder that a zip holds, such as one that Download saved")),
        row(OPEN_TRACE, en!("Open a trace…"), en!("Show the values that a trace file holds")),
        row(EXPORT_DIAGRAM, en!("Export the diagram…"), en!("Write the diagram of the function, whole, in a PNG or an SVG file")),
        // Help.
        row(HELP, en!("Help for this panel"), en!("Show the help of what is selected, or go back from it to where the keyboard was")).keyed(&["F1"]),
        session(TOGGLE_HELP),
        row(HELP_EXAMPLE, en!("Install and run an example"), en!("Read in the browser how to install LabCraft, run an example and read its result")),
        row(HELP_PROGRAM, en!("Draw your first program"), en!("Read in the browser how to draw a small program with the mouse, and run it")),
        row(
            HELP_PANEL,
            en!("Give it a panel and run it"),
            en!("Read in the browser how to make the panel of that program, and run it as its operator"),
        ),
        row(CONNECT_AGENT, en!("Connect an AI agent…"), en!("Add LabCraft to the MCP clients of this computer")),
        row(REPORT_BUG, en!("Report a bug…"), en!("Write a report, see exactly what it says, then open it as a GitHub issue or copy it")),
        row(CHECK_UPDATES, en!("Check for updates"), en!("Ask GitHub for a newer release")),
        row(ABOUT, en!("About LabCraft"), en!("Show the version, the licences and the address of the project")),
    ];
    // Not in a browser, where the page holds the project in memory and `Download` saves it (ide.md 12).
    if !cfg!(target_arch = "wasm32") {
        table.push(row(SAVE, en!("Save"), en!("Enter the field that is open: every change is already written, as you make it")).keyed(&["Cmd+S"]));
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
    find(command).map(|row| (row.name(), row.says())).or_else(|| registry::command(&command.id).map(of_registry)).unwrap_or_default()
}

/// The name of a command of the session and the sentence that says what it does.
pub fn of_registry(command: &'static registry::Command) -> (&'static str, &'static str) {
    (kit_i18n::command(command.id, command.label), text(command.summary))
}

/// The name of a command with no parameters.
pub fn name(id: &str) -> &'static str {
    row_of(id).map(Row::name).or_else(|| registry::command(id).map(|command| of_registry(command).0)).unwrap_or_default()
}

/// [`name`] as a sentence kept takes it.
pub fn name_kept(id: &str) -> Said {
    let label = row_of(id).map(|row| row.label).or_else(|| registry::command(id).map(|command| command.label));
    Said::command(id.to_owned(), label.unwrap_or_default())
}

/// The name of a command with no parameters in a context menu: the shorter one that it has in a submenu, if any.
pub fn short(id: &str) -> &'static str {
    row_of(id).and_then(Row::short).unwrap_or_else(|| name(id))
}

/// What opens the folder of a library of another folder in the window of its project (ide.md 4).
pub const EDIT_ORIGINAL: &str = en!("Edit the original in its window");

/// The entries of a line of the view `Type` (ide.md 3).
pub const MOVE_UP: &str = en!("Move up");
pub const MOVE_DOWN: &str = en!("Move down");
pub const REMOVE_THE_VALUE: &str = en!("Remove the value");
/// The submenu of the kinds of a new type.
pub const NEW_TYPE: &str = en!("New type");
/// `Help for this panel` in a context menu: the help of what the menu is on (ide.md 4).
pub const HELP_HERE: &str = en!("Help");
/// Of a node, a terminal or an element of a panel, which is then placed automatically.
pub const REMOVE_THE_POSITION: &str = en!("Remove the fixed position");

/// What an entry of a context menu of the canvas is called.
enum Named {
    /// As the command that it runs, whose key it shows.
    Command(&'static str),
    /// As the command that it runs, whose key it shows, by a name of its own.
    Called(&'static str, &'static str),
    /// In its own words, `{name}` where the name of a value, of an arm or of a part goes.
    Own(&'static str),
    /// In its own words, with a key that the canvas itself reads.
    Keyed(&'static str, &'static str),
}

/// The name of each entry of the context menus of the canvas (notation 2.6).
fn entry_name(entry: Entry) -> Named {
    use Named::{Called, Command, Keyed, Own};
    match entry {
        Entry::Constant => Keyed(en!("Constant…"), "Enter"),
        Entry::Element => Keyed(en!("Element…"), "Enter"),
        Entry::StartWire => Command(keys::WIRE),
        Entry::RemoveConstant => Own(en!("Remove the constant")),
        Entry::RemoveValue => Own(en!("Remove value")),
        Entry::RemoveElement => Own(en!("Remove the element")),
        Entry::DetachConstant => Own(en!("Detach the constant")),
        Entry::TakeField => Own(en!("Take a field")),
        Entry::Field => Own("{name}"),
        Entry::MakeInput => Own(en!("Make an input of the function")),
        Entry::MakeOutput => Own(en!("Make an output of the function")),
        Entry::OfNode => Own(en!("Node {name}")),
        Entry::InsertNode => Own(en!("Insert a node…")),
        Entry::BranchToNode => Own(en!("Branch to a new node…")),
        Entry::ArrangeWire => Own(en!("Arrange this wire")),
        Entry::RemoveThisBranch => Own(en!("Remove this branch")),
        Entry::RemoveBranchTo => Own(en!("Remove the branch to `{name}`")),
        Entry::RemoveABranch => Own(en!("Remove a branch")),
        Entry::BranchTo => Own("`{name}`"),
        Entry::Rename => Command(keys::RENAME),
        Entry::Label => Own(en!("Label…")),
        Entry::Unit => Own(en!("Unit…")),
        Entry::Type => Own(en!("Type…")),
        Entry::RemoveTypes => Own(en!("Remove the types")),
        Entry::Attach => Own(en!("Attach to its input")),
        Entry::Unfold => Own(en!("Unfold")),
        Entry::Fold => Own(en!("Fold")),
        Entry::Arrange => Command(keys::ARRANGE),
        Entry::RemoveSize => Own(en!("Remove the fixed size")),
        Entry::ResetBlock => Own(en!("Reset the terminals of this block")),
        Entry::SurroundWith => Own(en!("Surround with")),
        Entry::Match => Command(keys::SURROUND_MATCH),
        Entry::Handle => Command(keys::SURROUND_HANDLE),
        Entry::For => Command(keys::SURROUND_FOR),
        Entry::Loop => Command(keys::SURROUND_LOOP),
        Entry::Events => Command(keys::SURROUND_EVENTS),
        Entry::Extract => Command(keys::EXTRACT_FUNCTION),
        Entry::AddArm => Command(keys::ADD_ARM),
        Entry::EditPatterns => Own(en!("Edit patterns of `{name}`…")),
        Entry::WithItsValue => Own(en!("With its value")),
        Entry::RemoveArm => Own(en!("Remove arm `{name}`")),
        Entry::AddCarry => Command(keys::ADD_CARRY),
        Entry::AddClause => Command(keys::ADD_CLAUSE),
        Entry::AddUntil => Own(en!("Add until")),
        Entry::RemoveUntil => Own(en!("Remove until")),
        Entry::MakeNotch => Own(en!("Make it a notch")),
        Entry::MakeCarry => Own(en!("Make it a carry")),
        Entry::MakeCollect => Own(en!("Make it a collect")),
        Entry::MakeLast => Own(en!("Make it a last")),
        Entry::RemoveCarry => Own(en!("Remove carry `{name}`")),
        Entry::RemoveClause => Own(en!("Remove clause `{name}`")),
        Entry::RemoveCollect => Own(en!("Remove collect `{name}`")),
        Entry::RemoveLast => Own(en!("Remove last `{name}`")),
        Entry::ContinueOnError => Command(keys::CONTINUE_ON_ERROR),
        Entry::Parallel => Command(keys::PARALLEL),
        Entry::Default => Own(en!("Default…")),
        Entry::MakeRequired => Own(en!("Make required")),
        Entry::OnPanel => Own(en!("Add to the front panel")),
        Entry::RemovePlace => Own(REMOVE_THE_POSITION),
        Entry::AddInput => Own(en!("Add input")),
        Entry::AddOutput => Own(en!("Add output")),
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
    find(&keys::set_view(kind.as_str(), None)).map_or("", Row::name)
}

/// The name of an entry of the context menus of the canvas, for a text that says where it is.
pub fn entry(entry: Entry) -> &'static str {
    match entry_name(entry) {
        Named::Command(id) => name(id),
        Named::Own(name) | Named::Keyed(name, _) | Named::Called(_, name) => text(name),
    }
}

/// The names and the keys of the entries of the context menus of the canvas (notation 2.6): those of the command that an
/// entry runs, by its short name in a submenu whose title says the rest, else its own.
pub fn menu_words(keymap: &Keymap) -> Words {
    let word = |entry: &Entry| {
        let (name, key) = match entry_name(*entry) {
            Named::Command(id) => (row_of(id).map_or(id, |_| short(id)), keys::key_of(keymap, &CommandRef::new(id))),
            Named::Called(id, name) => (text(name), keys::key_of(keymap, &CommandRef::new(id))),
            Named::Own(name) => (text(name), None),
            Named::Keyed(name, key) => (text(name), Some(key.to_owned())),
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
    use labcraft_engine::view::{Opened, views_of};

    /// The commands in no menu and no setting, by their domain (ide.md 2): an agent, a script, a gesture of the canvas or a
    /// panel runs them, and the command palette lists them.
    const PALETTE_ONLY: &[(&str, &str)] = &[
        ("ide", "save detached_inspector detached_palette"),
        ("guide", "read"),
        ("functions", "list block"),
        ("project", "describe uses search"),
        ("file", "read write rename delete format"),
        ("library", "check describe look rename set_manifest set_private set_mask"),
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
        "library.create",
        "library.add",
        "library.copy_into_project",
        "library.set_folder",
        "library.unlink",
        "library.move",
        "function.rename",
        "type.rename",
    ];

    /// Over the tab of a function, of a type and of a library.
    fn all_offers() -> [Offers; 3] {
        [Opened::Function, Opened::Type, Opened::Library].map(|tab| Offers {
            ai: true,
            agents: true,
            in_memory: true,
            windows: true,
            in_windows: false,
            hardware: true,
            updates: true,
            tab_shown: true,
            views: views_of(&tab(String::new())),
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
        let names = rows().iter().flat_map(|row| [Some(row.name()), row.short()]).flatten();
        for name in names.chain(registry::commands().iter().map(|command| command.label)) {
            let capitals: Vec<&str> =
                name.split_whitespace().skip(1).filter(|word| word.starts_with(char::is_uppercase)).filter(|word| *word != "LabCraft").collect();
            // `Shift+Alt in place of Alt` names a key, and `an AI agent` is written so.
            let allowed = capitals.iter().all(|word| ["AI", "Alt"].contains(word));
            assert!(allowed, "{name}: {capitals:?}");
        }
        // The short name of a submenu is the word of the language: `match…`.
        for name in rows().iter().map(|row| row.name()).chain(registry::commands().iter().map(|command| command.label)) {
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
            (Entry::RemoveArm, "Remove arm `{name}`", None),
        ] {
            let word = &words[&entry];
            assert_eq!((word.name.as_str(), word.key.as_deref()), (name, key), "{entry:?}");
        }
        for entry in Entry::ALL {
            let word = &words[entry];
            assert!(!word.name.is_empty() && !word.name.contains("ide."), "{entry:?}: {}", word.name);
            assert!(word.name.matches("{name}").count() < 2, "{entry:?}: one value at most, {}", word.name);
        }
    }

    #[test]
    fn each_row_has_a_name_and_a_sentence() {
        for row in rows() {
            assert!(!row.name().is_empty() && !row.says().is_empty(), "{:?}", row.command);
            assert!(!row.name().contains('.') && !row.says().ends_with(". "), "{:?}: {}", row.command, row.name());
        }
    }

    /// The history names a step by the registry: the same name, but for the "…" of what the window asks first.
    #[test]
    fn a_command_of_the_session_has_the_name_of_the_registry() {
        for row in rows().iter().filter(|row| row.params().is_none()) {
            let Some(command) = registry::command(&row.command.id) else { continue };
            assert_eq!(row.name().trim_end_matches('…'), command.label.trim_end_matches('…'), "{}", command.id);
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
