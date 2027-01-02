//! The tab of a library (ide.md 3, "The page of a library"): its page, with the fields of its manifest, its functions and its
//! types, the text of that manifest, read only, and what `Inspector` says of it. What it shows is asked of the session
//! (`library.describe`) once for each check and after each of its own writes: the window never waits for it (architecture
//! 12.7). Each field is one command, one step of undo, sent when it is left. The page of a library of another folder is read only: it
//! sends nothing that writes.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;

use egui::{Color32, Id, Key, Rect, RichText, Vec2};
use kit_i18n::{Said, en, says, tf, tl, tn};
use kit_shell::behind::Behind;
use kit_shell::icon::{self, Icon};
use kit_shell::inspector::{Field, Note, Page as Inspected, Section};
use kit_shell::theme::Tokens;
use labcraft_editor::Theme;

use labcraft_engine::linked::is_linked_file;
use labcraft_engine::view::{LinkedLibrary, Opened, Published};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::block::{Picked, picker, swatch_of};
use crate::host::{Host, Reply};
use crate::linking;
use crate::panels::{Asked, Blocks};
use crate::table;
use crate::type_view::READ_WAIT;

/// The column of the names of the fields, and the least width of a page that has it and the hints after the fields *(proposed)*.
const NAMES: f32 = 96.0;
const LEAST_WIDE: f32 = 520.0;
/// The widest that the page is drawn, so that a line stays short enough to read *(proposed)*.
const WIDEST: f32 = 820.0;
/// The room of the bar that scrolls the page, at its right.
const BAR: f32 = 12.0;
/// The width of a short field: a version, a band.
const SHORT: f32 = 120.0;
/// The room of the block of a function; a page narrower than [`LEAST_WITH_BLOCKS`] has none.
const BLOCK: Vec2 = Vec2::new(84.0, 48.0);
const LEAST_WITH_BLOCKS: f32 = 300.0;
/// A line of a function or of a type, and each line more, for who names a private one.
const LINE: f32 = 58.0;
const MORE: f32 = 18.0;
/// The title over the functions or the types.
const TITLE: f32 = 40.0;
/// At most this many lines for who names a private function *(proposed)*.
const MOST_OUTSIDE: usize = 3;
/// The room of the box `Private` at the end of a line.
const BOX: f32 = 88.0;

/// A function or a type of the library.
#[derive(Clone, Debug, Deserialize, PartialEq)]
struct Member {
    name: String,
    file: String,
    doc: Option<String>,
    private: bool,
    reads: bool,
    /// The first who name it from outside, when it is private, and how many do.
    outside: Vec<User>,
    outside_count: usize,
}

/// A function or a type outside the library that names something of it.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
struct User {
    function: Option<String>,
    #[serde(rename = "type")]
    ty: Option<String>,
    errors: u64,
    names: Vec<String>,
    private: Vec<String>,
}

impl User {
    fn name(&self) -> String {
        match (&self.function, &self.ty) {
            (Some(function), _) => function.clone(),
            (None, Some(name)) => tf!("type {name}", name),
            (None, None) => String::new(),
        }
    }
}

/// A library that this one uses.
#[derive(Clone, Debug, Deserialize, PartialEq)]
struct Used {
    library: String,
    from: String,
    folder: Option<String>,
}

/// Where a copy comes from.
#[derive(Clone, Debug, Deserialize, PartialEq)]
struct Copied {
    path: Option<String>,
    version: Option<String>,
}

/// What `library.describe` gives.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub(crate) struct Described {
    folder: String,
    name: Option<String>,
    /// Its manifest as it is now; none without one.
    text: Option<String>,
    unread: Option<String>,
    version: Option<String>,
    description: Option<String>,
    license: Option<String>,
    band: Option<String>,
    color: Option<String>,
    copied_from: Option<Copied>,
    functions: Vec<Member>,
    types: Vec<Member>,
    uses: Vec<Used>,
    used_by: Vec<User>,
    truncated: bool,
}

impl Described {
    fn name(&self) -> &str {
        self.name.as_deref().unwrap_or_default()
    }

    /// A file that its blocks can be drawn in: one of its own, where each goes by its own name.
    fn drawn_in(&self) -> Option<&str> {
        self.functions.iter().find(|function| function.reads).map(|function| function.file.as_str())
    }
}

/// A field of the head.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Part {
    Name,
    Description,
    Version,
    Licence,
    Band,
}

impl Part {
    fn of(self, described: &Described) -> &str {
        let value = match self {
            Part::Name => &described.name,
            Part::Description => &described.description,
            Part::Version => &described.version,
            Part::Licence => &described.license,
            Part::Band => &described.band,
        };
        value.as_deref().unwrap_or_default()
    }

    fn label(self) -> &'static str {
        match self {
            Part::Name => tl!("Name"),
            Part::Description => tl!("Description"),
            Part::Version => tl!("Version"),
            Part::Licence => tl!("Licence"),
            Part::Band => tl!("Blocks"),
        }
    }

    /// The command that writes `text`, trimmed, without its folder: a field emptied takes its key out of the manifest.
    fn command(self, text: &str) -> (&'static str, Value) {
        let value = (!text.is_empty()).then_some(text);
        match self {
            Part::Name => ("library.rename", json!({ "name": text })),
            Part::Description => ("library.set_manifest", json!({ "description": value })),
            Part::Version => ("library.set_manifest", json!({ "version": value })),
            Part::Licence => ("library.set_manifest", json!({ "license": value })),
            Part::Band => ("library.set_mask", json!({ "band": value })),
        }
    }
}

/// The text of a field while it is typed, or once it is refused.
#[derive(Clone, Debug, Default)]
struct Edit {
    text: String,
    behind: Behind,
    /// Why it was refused, until it changes: it stays in its field.
    refused: Option<Said>,
    /// Refused just now: its field takes the keyboard back, unless the user went on to another.
    again: bool,
}

impl Edit {
    /// It holds a text that the user changed, not sent yet.
    fn is_typed(&self) -> bool {
        self.refused.is_none() && !self.behind.started_from(&self.text)
    }
}

/// What a command of the page writes.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Of {
    Field(Part),
    /// The box of this function, or of this type.
    Private(String),
    Colour,
}

/// What the page wrote, shown in place of what it knows until an answer to a question after the command has it.
#[derive(Clone, Debug)]
struct Written {
    value: Value,
    /// The last question before the answer of the command; none while it has no answer.
    after: Option<u64>,
}

/// A line of the lists, drawn when it shows.
#[derive(Clone, Copy, Debug)]
enum Row {
    /// The title of the functions, or of the types.
    Title {
        types: bool,
    },
    /// There is no function.
    Nothing,
    Member {
        types: bool,
        at: usize,
    },
}

/// What the tab asks of the window after a frame.
pub(crate) enum Wanted {
    /// This function or this type shown.
    Show(Opened),
    /// The field of a new function, in this folder.
    NewFunction(String),
    ShowText,
    /// This file of the disk, in the editor of the system.
    OpenFile(PathBuf),
    /// What the page of a library of another folder offers.
    Linked(Asked),
}

/// The tab of one library.
pub(crate) struct LibraryPage {
    /// Its manifest, which names the tab.
    file: String,
    folder: String,
    /// What the ids of its widgets are made of: the same once the library is renamed, so that the keyboard stays.
    number: u64,
    described: Option<Result<Rc<Described>, String>>,
    /// The lines of the lists and where each starts, for `described`.
    rows: Rc<Vec<(Row, f32)>>,
    height: f32,
    /// The check that it was asked for, its questions counted, and the last one while it has no answer.
    asked_for: Option<u64>,
    asks: u64,
    asking: Option<Reply>,
    edits: BTreeMap<Part, Edit>,
    sent: Vec<(Of, Reply)>,
    /// What waits for the answer of a rename to know the folder: its command, and its parameters without it.
    held: Vec<(Of, &'static str, Value)>,
    /// What the status bar is to say of an edit that the window ended.
    said: Vec<Said>,
    written: BTreeMap<Of, Written>,
    /// The colour in the picker, and whether it changed.
    picking: Option<(Color32, bool)>,
    /// The manifest once the rename sent is done.
    goes_to: Option<String>,
    /// `Save` enters the field that has the keyboard at the next frame that shows it.
    entered: bool,
    /// How many frames passed since one drew it.
    hidden: u8,
    blocks: Blocks,
}

fn folder_of(file: &str) -> &str {
    Some(crate::project::split_file(file).0).filter(|folder| !folder.is_empty()).unwrap_or(".")
}

impl LibraryPage {
    fn new(file: &str, number: u64) -> LibraryPage {
        LibraryPage {
            file: file.to_owned(),
            folder: folder_of(file).to_owned(),
            number,
            described: None,
            rows: Rc::default(),
            height: 0.0,
            asked_for: None,
            asks: 0,
            asking: None,
            edits: BTreeMap::new(),
            sent: Vec::new(),
            held: Vec::new(),
            said: Vec::new(),
            written: BTreeMap::new(),
            picking: None,
            goes_to: None,
            entered: false,
            hidden: 0,
            blocks: Blocks::from_outside(),
        }
    }

    fn id(&self, of: impl std::hash::Hash + std::fmt::Debug) -> Id {
        Id::unique(("labcraft-library-page", self.number, of))
    }

    fn known(&self) -> Option<&Rc<Described>> {
        self.described.as_ref().and_then(|described| described.as_ref().ok())
    }

    /// Of a library of another folder: nothing of it is written from here (ide.md 4).
    fn is_read_only(&self) -> bool {
        is_linked_file(&self.file)
    }

    /// A rename was sent and has no answer: the folder is the one before or the one after.
    fn is_renaming(&self) -> bool {
        self.sent.iter().any(|(of, _)| *of == Of::Field(Part::Name))
    }

    /// What `of` was last given by the page, as long as what it knows is from before.
    fn written(&self, of: &Of) -> Option<&Value> {
        self.written.get(of).map(|written| &written.value)
    }

    /// The value of a field: what the page wrote, else what the manifest says.
    fn value(&self, part: Part) -> String {
        let written = self.written(&Of::Field(part)).and_then(Value::as_str);
        written.or_else(|| self.known().map(|described| part.of(described))).unwrap_or_default().to_owned()
    }

    fn colour_written(&self) -> Option<String> {
        match self.written(&Of::Colour) {
            Some(written) => written.as_str().map(str::to_owned),
            None => self.known().and_then(|described| described.color.clone()),
        }
    }

    /// Writes `value`, with the command `id` and its parameters without the folder.
    fn write_value(&mut self, host: &dyn Host, of: Of, value: Value, (id, params): (&'static str, Value)) {
        self.written.insert(of.clone(), Written { value, after: None });
        self.send(host, of, id, params);
    }

    /// Sends a command on the library, once it is known which folder it has.
    fn send(&mut self, host: &dyn Host, of: Of, id: &'static str, mut params: Value) {
        if self.is_read_only() {
            return;
        }
        if self.is_renaming() {
            self.held.push((of, id, params));
            return;
        }
        if of == Of::Field(Part::Name) {
            self.goes_to = params.get("name").and_then(Value::as_str).and_then(|name| self.renamed_to(name));
        }
        if let Some(params) = params.as_object_mut() {
            params.insert("folder".to_owned(), json!(self.folder));
        }
        self.sent.push((of, host.send(id, params)));
    }

    /// The manifest of the library once it has this name; none for one opened alone, which keeps its folder.
    fn renamed_to(&self, name: &str) -> Option<String> {
        let above = match self.folder.rsplit_once('/') {
            Some((above, _)) => format!("{above}/"),
            None if self.folder == "." => return None,
            None => String::new(),
        };
        Some(format!("{above}{name}/labcraft.toml")).filter(|to| *to != self.file)
    }

    /// The rename sent is done, or refused.
    fn rename_answered(&mut self, done: bool) {
        if !done {
            self.goes_to = None;
        } else if let Some(to) = &self.goes_to {
            folder_of(to).clone_into(&mut self.folder);
        }
    }

    fn send_held(&mut self, host: &dyn Host) {
        if !self.is_renaming() {
            for (of, id, params) in std::mem::take(&mut self.held) {
                self.send(host, of, id, params);
            }
        }
    }

    /// Asks the session again once it checked the project, and after each write of the page.
    fn ask(&mut self, host: &dyn Host, checks: u64) {
        if self.asked_for == Some(checks) || self.asking.is_some() || self.is_renaming() {
            return;
        }
        self.asked_for = Some(checks);
        self.asks += 1;
        self.asking = Some(host.send("library.describe", json!({ "folder": self.folder })));
    }

    fn take(&mut self, answer: Result<Value, String>) {
        let described = answer.and_then(|answer| serde_json::from_value::<Described>(answer).map_err(|error| error.to_string()));
        self.described = Some(described.map(Rc::new));
        self.written.retain(|_, written| !written.after.is_some_and(|after| self.asks > after));
        self.lay_out();
    }

    /// Where each line of the lists starts.
    fn lay_out(&mut self) {
        let mut rows = Vec::new();
        let mut top = 0.0;
        if let Some(described) = self.known() {
            let mut add = |row: Row, height: f32| {
                rows.push((row, top));
                top += height;
            };
            for (types, members) in [(false, &described.functions), (true, &described.types)] {
                if types && members.is_empty() {
                    continue;
                }
                add(Row::Title { types }, TITLE);
                if members.is_empty() {
                    add(Row::Nothing, MORE + 6.0);
                }
                for (at, member) in members.iter().enumerate() {
                    add(Row::Member { types, at }, LINE + MORE * member.outside_count.min(MOST_OUTSIDE + 1) as f32);
                }
            }
        }
        self.height = top;
        self.rows = Rc::new(rows);
    }

    /// Once a frame, shown or not: the answers that came. What the status bar is to say: why a command was refused that no
    /// field says. `open`: it has a tab.
    fn follow(&mut self, host: &dyn Host, open: bool) -> Vec<Said> {
        // Its tab is closed, or hidden for some frames: what is typed is written, as when the user leaves the field.
        self.hidden = self.hidden.saturating_add(1);
        if !open || self.hidden > 2 {
            self.leave(host);
        }
        if let Some(answer) = self.asking.as_ref().and_then(Reply::take) {
            self.asking = None;
            self.take(answer.map_err(|error| error.message));
        }
        let mut said = std::mem::take(&mut self.said);
        let mut answered = Vec::new();
        for (of, reply) in std::mem::take(&mut self.sent) {
            match reply.take() {
                None => self.sent.push((of, reply)),
                Some(answer) => {
                    if of == Of::Field(Part::Name) {
                        self.rename_answered(answer.is_ok());
                    }
                    answered.push((of, answer));
                }
            }
        }
        for (of, answer) in answered {
            // What the user wrote again after it waits for its own answer.
            let last = !self.sent.iter().map(|(of, _)| of).chain(self.held.iter().map(|(of, _, _)| of)).any(|pending| *pending == of);
            match answer {
                Ok(_) => {
                    self.asked_for = None;
                    if let Some(written) = self.written.get_mut(&of).filter(|_| last) {
                        written.after = Some(self.asks);
                    }
                }
                Err(error) => {
                    let why = Said::message(error.message);
                    let text = if last { self.written.remove(&of) } else { None };
                    match (of, text.as_ref().and_then(|written| written.value.as_str())) {
                        (Of::Field(part), Some(text)) if open && !self.edits.get(&part).is_some_and(Edit::is_typed) => {
                            self.edits.insert(part, Edit { text: text.to_owned(), refused: Some(why), again: true, ..Edit::default() });
                        }
                        (Of::Field(part), _) => {
                            // What the user types after it goes on from the value that stays.
                            let value = self.value(part);
                            if let Some(edit) = self.edits.get_mut(&part) {
                                edit.behind.start_from(&value);
                            }
                            said.push(why);
                        }
                        _ => said.push(why),
                    }
                }
            }
        }
        self.send_held(host);
        said
    }

    /// Before the app ends, when no frame comes any more: [`LibraryPage::leave`], and waits for a rename that what follows waits for.
    /// For the desktop: on the web a thread cannot wait.
    fn finish(&mut self, host: &dyn Host) {
        self.leave(host);
        while !self.held.is_empty() {
            let Some(at) = self.sent.iter().position(|(of, _)| *of == Of::Field(Part::Name)) else { return };
            let (_, reply) = self.sent.remove(at);
            let Some(answer) = reply.wait(READ_WAIT) else { return };
            self.rename_answered(answer.is_ok());
            self.send_held(host);
        }
    }

    /// Ends the edit of each field when no frame draws them: what is typed is written, as when the user leaves the field. The colour
    /// chosen is written too.
    pub fn leave(&mut self, host: &dyn Host) {
        let typed: Vec<Part> = self.edits.iter().filter(|(_, edit)| edit.refused.is_none()).map(|(part, _)| *part).collect();
        for part in typed {
            if let Some(edit) = self.edits.remove(&part) {
                self.write(host, part, &edit);
            }
        }
        if let Some((colour, true)) = self.picking.take() {
            self.write_colour(host, Some(crate::block::hex(colour)));
        }
    }

    fn write_colour(&mut self, host: &dyn Host, colour: Option<String>) {
        if self.known().is_some() && self.colour_written() != colour {
            self.write_value(host, Of::Colour, json!(colour), ("library.set_mask", json!({ "color": colour })));
        }
    }

    /// Sends the text of a field left, when the user changed it and it is not what the manifest says; a name emptied comes back. What
    /// another author wrote in that key since the edit started stays, and the status bar says so.
    fn write(&mut self, host: &dyn Host, part: Part, edit: &Edit) {
        let mut text = edit.text.trim().to_owned();
        if part == Part::Name {
            // As `library.rename` writes it.
            text = labcraft_types::normalize(&text).into_owned();
        }
        let value = self.value(part);
        if !edit.is_typed() || value.trim() == text || (part == Part::Name && text.is_empty()) {
            return;
        }
        if self.known().is_none() || !edit.behind.started_from(&value) {
            self.said.push(says!("{field} changed in the manifest meanwhile: `{text}` is not written", field = part.label(), text));
            return;
        }
        let command = part.command(&text);
        self.write_value(host, Of::Field(part), json!(text), command);
    }

    /// It waits for an answer.
    fn waiting(&self) -> bool {
        self.asking.is_some() || !self.sent.is_empty() || !self.held.is_empty()
    }

    /// `Save` (ide.md 2): enters the field that has the keyboard at the next frame that shows it; `false` takes that back.
    pub fn enter(&mut self, enter: bool) {
        self.entered = enter && self.edits.values().any(Edit::is_typed);
    }

    /// A field is about to be entered, or a command sent has no answer yet.
    pub fn writing(&self) -> bool {
        self.entered || !self.sent.is_empty() || !self.held.is_empty() || !self.said.is_empty()
    }

    /// A field or the picker holds what the manifest does not.
    pub fn typing(&self) -> bool {
        self.in_gesture() || self.edits.values().any(|edit| edit.refused.is_some())
    }

    /// The user types in a field, or chooses a colour: what an agent writes waits (commands.md 9.1). A text refused holds nobody.
    pub fn in_gesture(&self) -> bool {
        self.edits.values().any(Edit::is_typed) || self.picking.is_some_and(|(_, changed)| changed)
    }

    /// What the page knows, asked again when it must be; while it knows nothing, `ui` says so.
    fn described(&mut self, ui: &mut egui::Ui, given: &Given<'_>) -> Option<Rc<Described>> {
        self.hidden = 0;
        self.ask(given.host, given.view.checks);
        // No field is drawn: none holds an agent, which may be the one that mends the manifest.
        if self.known().is_none_or(|described| described.unread.is_some()) {
            self.leave(given.host);
        }
        match &self.described {
            None => {
                ui.label(RichText::new(tl!("Reading…")).weak());
                None
            }
            Some(Err(why)) => {
                ui.add(egui::Label::new(RichText::new(kit_i18n::message(why)).weak()).wrap());
                None
            }
            Some(Ok(described)) => Some(Rc::clone(described)),
        }
    }

    /// The page, in `ui`.
    pub fn show(&mut self, ui: &mut egui::Ui, given: &Given<'_>) -> Vec<Wanted> {
        self.blocks.refresh(given.host, given.view.checks, &given.view.settings);
        let mut wanted = Vec::new();
        let linked = given.view.linked_of(&self.file);
        if let Some(linked) = linked.filter(|linked| linked.place.is_none()) {
            not_found(ui, linked, given.reads_folders, &mut wanted);
            // `Inspector` says no more what it called, and the page asks again once it is there.
            (self.described, self.asking, self.asked_for) = (None, None, None);
            return wanted;
        }
        let Some(described) = self.described(ui, given) else { return wanted };
        if let Some(why) = &described.unread {
            ui.add_space(8.0);
            if let Some(linked) = linked {
                original(ui, linked, &mut wanted);
            }
            ui.label(RichText::new(tl!("This manifest does not read, so its page cannot be shown:")).strong());
            ui.add(egui::Label::new(RichText::new(kit_i18n::message(why)).weak()).wrap());
            if ui.button(tl!("Show the text")).clicked() {
                wanted.push(Wanted::ShowText);
            }
            return wanted;
        }
        let entered = std::mem::take(&mut self.entered);
        egui::ScrollArea::vertical().id_salt(self.id("scroll")).auto_shrink([false, false]).show(ui, |ui| {
            ui.set_max_width(WIDEST.min(ui.available_width() - BAR));
            ui.add_space(6.0);
            self.head(ui, given, &described, entered, &mut wanted);
            ui.add_space(8.0);
            ui.separator();
            self.lists(ui, given, &described, &mut wanted);
        });
        wanted
    }

    /// Its name, where it comes from, and the fields of its manifest.
    fn head(&mut self, ui: &mut egui::Ui, given: &Given<'_>, described: &Described, entered: bool, wanted: &mut Vec<Wanted>) {
        ui.horizontal_wrapped(|ui| {
            icon::leading(ui, Icon::Folder, ui.visuals().text_color());
            ui.label(RichText::new(described.name()).heading().strong());
            let alone = self.folder == ".";
            let of = if self.is_read_only() {
                tl!("library of another folder: read only").to_owned()
            } else if alone {
                tl!("library").to_owned()
            } else {
                tf!("library of {project}", project = given.project)
            };
            ui.label(RichText::new(of).weak());
        });
        if let Some(linked) = given.view.linked_of(&self.file) {
            original(ui, linked, wanted);
        }
        if let Some(copied) = &described.copied_from {
            let path = copied.path.as_deref().unwrap_or("?");
            let from = match &copied.version {
                Some(version) => tf!("Copied from {path}, version {version}", path, version),
                None => tf!("Copied from {path}", path),
            };
            ui.add(egui::Label::new(RichText::new(from).weak()).wrap());
        }
        ui.add_space(6.0);
        let none = tl!("None");
        if self.is_read_only() {
            for part in [Part::Description, Part::Version, Part::Licence, Part::Band] {
                self.said(ui, described, part);
            }
            return;
        }
        self.row(ui, given, (Part::Name, ""), entered, None);
        self.row(ui, given, (Part::Description, tl!("One sentence that says what it is for")), entered, None);
        self.row(ui, given, (Part::Version, none), entered, Some(tl!("Change it when you give the library to someone")));
        self.row(ui, given, (Part::Licence, none), entered, None);
        self.row(ui, given, (Part::Band, described.name()), entered, Some(tl!("Written on its blocks, and their colour")));
    }

    /// What the manifest says of a field, which is not written from here.
    fn said(&self, ui: &mut egui::Ui, described: &Described, part: Part) {
        ui.horizontal_top(|ui| {
            name_cell(ui, part);
            let value = match part.of(described) {
                "" if part == Part::Band => RichText::new(described.name()),
                "" => RichText::new(tl!("None")).weak(),
                value => RichText::new(value),
            };
            let colour = described.color.as_deref().filter(|_| part == Part::Band).and_then(labcraft_editor::swatch);
            if let Some(colour) = colour {
                let (area, _) = ui.allocate_exact_size(Vec2::splat(ui.spacing().interact_size.y), egui::Sense::hover());
                ui.painter().rect_filled(area.shrink(3.0), 3.0, colour);
            }
            // On the line of its name, also on more lines than one.
            ui.vertical(|ui| {
                ui.add_space((ui.spacing().interact_size.y - ui.text_style_height(&egui::TextStyle::Body)).max(0.0) / 2.0);
                ui.add(egui::Label::new(value).wrap());
            });
        });
    }

    /// A field after its name; `says`, what a short one is for, after it, or on hover where there is no room.
    fn row(&mut self, ui: &mut egui::Ui, given: &Given<'_>, (part, hint): (Part, &str), entered: bool, says: Option<&str>) {
        let wide = ui.available_width() >= LEAST_WIDE;
        ui.horizontal(|ui| {
            name_cell(ui, part);
            let short = says.is_some();
            let room = (ui.available_width() - if part == Part::Band { 46.0 } else { 0.0 }).max(24.0);
            let field = self.field(ui, given.host, (part, hint), if short { SHORT.min(room) } else { room }, entered);
            if part == Part::Band {
                self.colour(ui, given.host);
            }
            match says {
                Some(says) if wide => {
                    ui.add(egui::Label::new(RichText::new(says).weak()).truncate());
                }
                Some(says) => {
                    field.on_hover_text(says);
                }
                None => {}
            }
        });
        if let Some(why) = self.edits.get(&part).and_then(|edit| edit.refused.as_ref()) {
            // Under the field, not under its name.
            ui.horizontal_top(|ui| {
                ui.add_space(NAMES.min(ui.available_width() * 0.35) + ui.spacing().item_spacing.x);
                ui.add(egui::Label::new(RichText::new(why.to_string()).small().color(ui.visuals().error_fg_color)).wrap());
            });
        }
    }

    fn field(&mut self, ui: &mut egui::Ui, host: &dyn Host, (part, hint): (Part, &str), width: f32, entered: bool) -> egui::Response {
        let value = self.value(part);
        let id = self.id(part);
        let mut edit = self.edits.remove(&part).unwrap_or_else(|| Edit { text: value.clone(), ..Edit::default() });
        let margin = egui::Margin::symmetric(6, 3);
        let field = egui::TextEdit::singleline(&mut edit.text).id(id).desired_width(width).margin(margin).hint_text(hint);
        let output = field.show(ui);
        let mut left = edit.behind.follow(ui, &output);
        let response = output.response.response;
        ui.ctx().accesskit_node_builder(id, |node| node.set_label(part.label()));
        edit.behind.take_value(ui, id, &mut edit.text, &value);
        if response.changed() {
            edit.refused = None;
        }
        if std::mem::take(&mut edit.again) && ui.memory(|memory| memory.focused().is_none()) {
            response.request_focus();
        }
        if entered && ui.memory(|memory| memory.has_focus(id)) {
            ui.memory_mut(|memory| memory.surrender_focus(id));
            left = true;
        }
        if !left && edit.behind.goes_on(ui, id) {
            self.edits.insert(part, edit);
        } else if left && ui.input(|input| input.key_pressed(Key::Escape)) {
            // The value of the manifest comes back.
        } else if edit.refused.is_none() {
            self.write(host, part, &edit);
        } else {
            self.edits.insert(part, edit);
        }
        response
    }

    /// The colour of the blocks: a swatch, which opens a picker.
    fn colour(&mut self, ui: &mut egui::Ui, host: &dyn Host) {
        let written = self.colour_written();
        let written = written.as_deref();
        let shown = self.picking.map(|(colour, _)| colour).or_else(|| written.and_then(labcraft_editor::swatch));
        let swatch = swatch_of(ui, shown).on_hover_text(tl!("The colour of its blocks"));
        swatch.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ColorWell, true, tl!("The colour of its blocks")));
        let was_open = self.picking.is_some();
        if swatch.clicked() && !was_open {
            self.picking = Some((shown.unwrap_or(crate::block::FIRST_COLOUR), false));
        }
        let id = self.id("picker");
        let Some((colour, changed)) = &mut self.picking else { return };
        if let Picked::Closed(chosen) = picker(ui, id, &swatch, was_open, (colour, changed), written.map(|_| tl!("None"))) {
            self.picking = None;
            if let Some(colour) = chosen {
                self.write_colour(host, colour);
            }
        }
    }

    /// The functions then the types: only the lines that show are drawn, since a library can have thousands.
    fn lists(&mut self, ui: &mut egui::Ui, given: &Given<'_>, described: &Described, wanted: &mut Vec<Wanted>) {
        let rows = Rc::clone(&self.rows);
        let of_the_project = || given.view.functions.iter().find(|listed| listed.misread.is_none()).map(|listed| listed.file.as_str());
        let drawn_in = if self.is_read_only() { of_the_project() } else { described.drawn_in() };
        let (_, room) = ui.allocate_space(Vec2::new(ui.available_width(), self.height));
        for nth in seen(&rows, self.height, room, ui.clip_rect()) {
            let Some((row, top)) = rows.get(nth).copied() else { continue };
            let bottom = rows.get(nth + 1).map_or(self.height, |(_, next)| *next);
            let rect = Rect::from_x_y_ranges(room.x_range(), room.top() + top..=room.top() + bottom);
            match row {
                Row::Title { types } => self.title(ui, rect, types, wanted),
                Row::Nothing => {
                    let mut ui = ui.new_child(egui::UiBuilder::new().id_salt(nth).max_rect(rect));
                    ui.label(RichText::new(tl!("No function yet")).weak());
                }
                Row::Member { types, at } => {
                    let members = if types { &described.types } else { &described.functions };
                    if let Some(member) = members.get(at) {
                        self.member(ui, rect, given, (described, drawn_in), (member, types), wanted);
                    }
                }
            }
        }
        // Their ids do not follow the number of the lines drawn above, which a scroll changes.
        let below = egui::UiBuilder::new().scope_id(self.id("below"));
        ui.scope_builder(below, |ui| {
            if described.functions.iter().any(|function| function.private) {
                ui.add_space(6.0);
                let says = tf!("Only the functions of {library} can call a private function.", library = described.name());
                ui.add(egui::Label::new(RichText::new(says).weak()).wrap());
            }
            if described.truncated {
                ui.add(egui::Label::new(RichText::new(tl!("The library has more than this page shows.")).weak()).wrap());
            }
        });
        ui.add_space(12.0);
    }

    fn title(&self, ui: &mut egui::Ui, rect: Rect, types: bool, wanted: &mut Vec<Wanted>) {
        let builder =
            egui::UiBuilder::new().id_salt(self.id(("title", types))).max_rect(rect).layout(egui::Layout::left_to_right(egui::Align::Center));
        let mut ui = ui.new_child(builder);
        ui.label(RichText::new(if types { tl!("Types") } else { tl!("Functions") }).strong());
        if !types && !self.is_read_only() {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add_enabled(!self.is_renaming(), egui::Button::new(crate::table::name("function.create"))).clicked() {
                    wanted.push(Wanted::NewFunction(if self.folder == "." { String::new() } else { self.folder.clone() }));
                }
            });
        }
    }

    /// A function or a type: its block, its name, its documentation, who names it against `private`, and its box.
    fn member(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        given: &Given<'_>,
        (described, drawn_in): (&Described, Option<&str>),
        (member, is_type): (&Member, bool),
        wanted: &mut Vec<Wanted>,
    ) {
        let tokens = Tokens::of(ui.ctx());
        ui.painter().hline(rect.x_range(), rect.top(), egui::Stroke::new(1.0, tokens.border));
        let mut left = rect.left();
        if rect.width() >= LEAST_WITH_BLOCKS {
            let area = Rect::from_min_size(egui::pos2(left, rect.top() + (LINE - BLOCK.y) / 2.0), BLOCK);
            if is_type {
                icon::paint(ui, Rect::from_center_size(area.center(), Vec2::splat(20.0)), Icon::Table, tokens.text_weak);
            } else {
                // Those of a library of another folder are drawn in a file of the project, by the name that it gives them.
                let call = if self.is_read_only() { format!("{}.{}", described.name(), member.name) } else { member.name.clone() };
                self.blocks.paint(ui, &call, true, area, drawn_in.filter(|_| member.reads), given.theme);
            }
            left = area.right() + 12.0;
        }
        let private = self.written(&Of::Private(member.name.clone())).and_then(Value::as_bool).unwrap_or(member.private);
        let end = rect.right() - BOX;
        // The box first would take the keyboard before the name: they read from left to right.
        let texts = Rect::from_min_max(egui::pos2(left, rect.top() + 9.0), egui::pos2(end - 8.0, rect.bottom()));
        let mut lines = ui.new_child(egui::UiBuilder::new().id_salt(self.id(("member", &member.name, is_type))).max_rect(texts));
        lines.spacing_mut().item_spacing.y = 2.0;
        lines.spacing_mut().button_padding = Vec2::ZERO;
        lines.spacing_mut().interact_size.y = MORE;
        let name = RichText::new(&member.name).strong().color(if private { tokens.text_weak } else { tokens.text });
        let name = lines.add(egui::Button::new(name).frame(false).truncate());
        if name.on_hover_text(&member.file).clicked() {
            let tab = given.view.tab_of_file(&member.file);
            // The session lists those of a library of another folder once one is shown.
            let of_it = || {
                let name = format!("{}.{}", described.name(), member.name);
                if is_type { Opened::Type(member.file.clone()) } else { Opened::Function(name) }
            };
            wanted.extend(tab.or_else(|| self.is_read_only().then(of_it)).map(Wanted::Show));
        }
        let (doc, colour) = match &member.doc {
            _ if !member.reads => (tl!("Its text does not read"), tokens.danger),
            Some(doc) => (doc.as_str(), tokens.text_weak),
            None => ("", tokens.text_weak),
        };
        lines.add(egui::Label::new(RichText::new(doc).color(colour)).truncate());
        // Under the box, to the end of the line: each says its number of errors first, which a narrow page must not cut.
        let under = Rect::from_min_max(egui::pos2(left, lines.min_rect().bottom() + 2.0), rect.right_bottom());
        let mut lines = ui.new_child(egui::UiBuilder::new().id_salt(self.id(("outside", &member.name, is_type))).max_rect(under));
        lines.spacing_mut().item_spacing.y = 2.0;
        lines.spacing_mut().interact_size.y = MORE;
        for user in member.outside.iter().take(MOST_OUTSIDE) {
            let (who, library) = (user.name(), described.name());
            let says = tn!(user.errors, "{n} error: {who} is outside {library}", "{n} errors: {who} is outside {library}", who, library);
            lines.add(egui::Label::new(RichText::new(says).color(tokens.danger)).truncate());
        }
        if let Some(more) = member.outside_count.checked_sub(MOST_OUTSIDE).filter(|more| *more > 0) {
            let says = tn!(more, "{n} more in {problems}", "{n} more in {problems}", problems = tl!("Problems"));
            lines.add(egui::Label::new(RichText::new(says).color(tokens.danger)).truncate());
        }
        let mut ticked = private;
        let at = Rect::from_min_size(egui::pos2(end, rect.top()), Vec2::new(BOX, LINE));
        let builder = egui::UiBuilder::new().id_salt(self.id(("private", &member.name, is_type))).max_rect(at);
        let mut side = ui.new_child(builder.layout(egui::Layout::right_to_left(egui::Align::Center)));
        if self.is_read_only() {
            if private {
                side.label(RichText::new(tl!("Private")).weak());
                icon::leading(&mut side, Icon::Lock, tokens.text_weak);
            }
            return;
        }
        let response = side.add(egui::Checkbox::new(&mut ticked, tl!("Private")));
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, ticked, tf!("Private: {name}", name = member.name)));
        if response.changed() {
            let params = json!({ "name": member.name, "private": ticked });
            self.write_value(given.host, Of::Private(member.name.clone()), json!(ticked), ("library.set_private", params));
        }
    }

    /// The view `Text`: the manifest as it is on the disk, read only, with why it does not read.
    pub fn text(&mut self, ui: &mut egui::Ui, given: &Given<'_>, on_disk: Option<PathBuf>) -> Vec<Wanted> {
        let mut wanted = Vec::new();
        let Some(described) = self.described(ui, given) else { return wanted };
        // The fields of the page are left.
        self.leave(given.host);
        if let Some(why) = &described.unread {
            let why = tf!("This manifest does not read: {why}", why = kit_i18n::message(why));
            ui.add(egui::Label::new(RichText::new(why).color(ui.visuals().error_fg_color)).wrap());
        }
        let Some(text) = described.text.as_deref() else {
            if described.unread.is_some() {
                return wanted;
            }
            if self.is_read_only() {
                ui.add(egui::Label::new(RichText::new(tl!("This library has no manifest")).weak()).wrap());
                return wanted;
            }
            let view = tl!("Page");
            ui.add(egui::Label::new(RichText::new(tf!("This library has no manifest: a field of its {view} makes one", view)).weak()).wrap());
            return wanted;
        };
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(tl!("Read only here: the page follows when the file is saved")).weak());
            if let Some(path) = on_disk
                && ui.button(tl!("Open the file")).on_hover_text(path.display().to_string()).clicked()
            {
                wanted.push(Wanted::OpenFile(path));
            }
        });
        egui::ScrollArea::both().id_salt(self.id("text-scroll")).auto_shrink([false, false]).show(ui, |ui| {
            let mut shown = text;
            let id = self.id("text");
            egui::TextEdit::multiline(&mut shown).id(id).code_editor().desired_width(f32::INFINITY).show(ui);
            ui.ctx().accesskit_node_builder(id, |node| node.set_label(tf!("Text of {file}", file = self.file)));
        });
        wanted
    }

    /// `Inspector` of the tab (ide.md 3): its folder, `path`, what it calls and who calls it.
    fn inspector(&self, ui: &mut egui::Ui, path: &str, folded: &mut BTreeSet<String>) {
        let Some(described) = self.known() else {
            Inspected { enabled: true, folded }.show(ui, (tl!("Nothing shown"), ""), &[]);
            return;
        };
        let weak = |text: String| vec![Note { text, wrong: false }];
        let mut calls = Vec::new();
        for (from, says) in [
            ("project", tl!("In this project")),
            ("labcraft", tl!("Shipped with LabCraft")),
            ("lib_path", tl!("In a folder of libraries given to LabCraft")),
        ] {
            let names: Vec<&str> = described.uses.iter().filter(|used| used.from == from).map(|used| used.library.as_str()).collect();
            if !names.is_empty() {
                calls.push(Field::noted(names.join(", "), weak(says.to_owned())));
            }
        }
        for used in &described.uses {
            match used.from.as_str() {
                "linked" => calls.push(Field::noted(&used.library, weak(used.folder.clone().unwrap_or_default()))),
                "missing" => calls.push(Field::noted(&used.library, vec![Note { text: tl!("Not found").to_owned(), wrong: true }])),
                _ => {}
            }
        }
        let by = described.used_by.iter().map(|user| {
            let mut notes = Vec::new();
            if !user.names.is_empty() {
                notes.push(Note { text: user.names.join(", "), wrong: false });
            }
            if !user.private.is_empty() {
                let names = user.private.join(", ");
                let text = if user.private.len() == 1 { tf!("{names}, which is private", names) } else { tf!("{names}, which are private", names) };
                notes.push(Note { text, wrong: true });
            }
            Field::noted(user.name(), notes)
        });
        let by: Vec<Field> = by.collect();
        let titled = |title: &str, fields: Vec<Field>, none: &str| {
            let text = fields.is_empty().then(|| none.to_owned());
            Section { title: Some(title.to_owned()), fields, text }
        };
        let sections = [
            Section::plain(vec![Field::boxed(tl!("Folder"), path)]),
            titled(en!("It calls"), calls, tl!("No other library")),
            titled(en!("Called by"), by, tl!("Nothing yet")),
        ];
        Inspected { enabled: true, folded }.show(ui, (described.name(), tl!("library")), &sections);
    }
}

/// `Inspector` of a library that the project cannot use now: where it is looked for, `path`, and why it is not used.
pub(crate) fn lost_inspector(ui: &mut egui::Ui, linked: &LinkedLibrary, path: &str, folded: &mut BTreeSet<String>) {
    let state = match &linked.refused {
        Some(why) => Field::noted(tl!("Not linked"), vec![Note { text: kit_i18n::message(why), wrong: true }]),
        None => Field::noted(tl!("Not found"), vec![Note { text: tl!("No library is there").to_owned(), wrong: true }]),
    };
    let sections = [Section::plain(vec![Field::boxed(tl!("Folder"), path), state])];
    Inspected { enabled: true, folded }.show(ui, (linked.page.name.as_str(), tl!("library")), &sections);
}

/// The name of a field, in the column of the names.
fn name_cell(ui: &mut egui::Ui, part: Part) {
    let names = NAMES.min(ui.available_width() * 0.35);
    let (name, _) = ui.allocate_exact_size(Vec2::new(names, ui.spacing().interact_size.y), egui::Sense::hover());
    let mut label = ui.new_child(egui::UiBuilder::new().max_rect(name).layout(egui::Layout::left_to_right(egui::Align::Center)));
    label.add(egui::Label::new(RichText::new(part.label()).weak()).truncate());
}

/// Where a library of another folder is, and what opens it there.
fn original(ui: &mut egui::Ui, linked: &LinkedLibrary, wanted: &mut Vec<Wanted>) {
    ui.horizontal_wrapped(|ui| {
        let place = linked.shown_place().unwrap_or_default();
        let path = linked.path.as_deref().unwrap_or(&place);
        ui.add(egui::Label::new(RichText::new(path).weak()).truncate()).on_hover_text(&place);
        if let Some(place) = &linked.place
            && ui.button(kit_i18n::text(table::EDIT_ORIGINAL)).on_hover_text(tl!("Changes are made there, in the project where it lives")).clicked()
        {
            wanted.push(Wanted::Linked(Asked::Linked(linking::Asked::Edit(place.clone()))));
        }
    });
}

/// The page of a library that is not where its entry says, or that the project cannot use, and what can be done. `reads_folders`: the window can choose one.
fn not_found(ui: &mut egui::Ui, linked: &LinkedLibrary, reads_folders: bool, wanted: &mut Vec<Wanted>) {
    let name = &linked.page.name;
    ui.add_space(8.0);
    if let Some(why) = &linked.refused {
        ui.add(egui::Label::new(RichText::new(tf!("The library {name} is not linked:", name)).strong()).wrap());
        ui.add(egui::Label::new(RichText::new(kit_i18n::message(why)).weak()).wrap());
        if ui.button(table::name("library.unlink")).clicked() {
            wanted.push(Wanted::Linked(linking::remove(name)));
        }
        return;
    }
    let path = linked.path.as_deref().unwrap_or("?");
    ui.add(egui::Label::new(RichText::new(tf!("The library {name} is not at {path}.", name, path)).strong()).wrap());
    if reads_folders {
        ui.add(egui::Label::new(RichText::new(linking::ask_for(name).to_string()).weak()).wrap());
    }
    ui.horizontal_wrapped(|ui| {
        if reads_folders && ui.button(kit_i18n::text(linking::CHOOSE_ITS_FOLDER)).clicked() {
            wanted.push(Wanted::Linked(Asked::Linked(linking::Asked::Choose(name.clone()))));
        }
        if ui.button(table::name("library.unlink")).clicked() {
            wanted.push(Wanted::Linked(linking::remove(name)));
        }
    });
}

/// The lines of `rows` that show in `clip`, `height` high in all, of a list that has the room `room`.
fn seen(rows: &[(Row, f32)], height: f32, room: Rect, clip: Rect) -> Range<usize> {
    let (from, to) = (clip.top() - room.top(), clip.bottom() - room.top());
    if to <= 0.0 || from >= height {
        return 0..0;
    }
    // The line that `from` is in, then those that start before `to`.
    let first = rows.partition_point(|(_, top)| *top <= from).saturating_sub(1);
    first..rows.partition_point(|(_, top)| *top < to)
}

/// What the tab of a library is given at each frame.
pub(crate) struct Given<'a> {
    pub host: &'a dyn Host,
    pub view: &'a Published,
    /// The name of the project.
    pub project: &'a str,
    /// The window reads folders of the disk, as that of the web does not.
    pub reads_folders: bool,
    pub theme: Theme,
}

/// The tabs of the libraries, by their manifests.
#[derive(Default)]
pub(crate) struct Pages {
    pages: HashMap<String, LibraryPage>,
    /// How many were made: the number of the last one.
    made: u64,
}

impl Pages {
    /// The page of the library of this manifest.
    pub fn of(&mut self, file: &str) -> &mut LibraryPage {
        let made = &mut self.made;
        self.pages.entry(file.to_owned()).or_insert_with(|| {
            *made += 1;
            LibraryPage::new(file, *made)
        })
    }

    pub fn in_gesture(&self) -> bool {
        self.pages.values().any(LibraryPage::in_gesture)
    }

    pub fn clear(&mut self) {
        self.pages.clear();
    }

    /// The pages: the answers that came, and what the status bar says, each with its tab when it is open. A page whose library is
    /// renamed goes on under the new name; that of a closed tab goes once what was typed in it is written or refused. Whether one
    /// waits for an answer.
    pub fn follow(&mut self, host: &dyn Host, view: &Published) -> (Vec<(Option<Opened>, Said)>, bool) {
        let tab = |file: &str| Opened::Library(file.to_owned());
        // The tab of a library that has that name already is not the one renamed: the rename is then refused.
        let arrived = |page: &LibraryPage| {
            let new = |to: &str| view.has_tab(&tab(to)) && !view.has_tab(&tab(&page.file)) && !self.pages.contains_key(to);
            page.goes_to.as_deref().is_some_and(new)
        };
        let moved: Vec<String> = self.pages.iter().filter(|(_, page)| arrived(page)).map(|(file, _)| file.clone()).collect();
        for file in moved {
            if let Some(mut page) = self.pages.remove(&file)
                && let Some(to) = page.goes_to.take()
            {
                page.folder = folder_of(&to).to_owned();
                page.asked_for = None;
                page.file.clone_from(&to);
                self.pages.insert(to, page);
            }
        }
        let mut said = Vec::new();
        let mut waiting = false;
        for (file, page) in &mut self.pages {
            let open = view.has_tab(&tab(file));
            for why in page.follow(host, open) {
                let why = if open { why } else { says!("{file}: {why}", file, why) };
                said.push((open.then(|| tab(file)), why));
            }
            waiting |= page.waiting();
        }
        self.pages.retain(|file, page| view.has_tab(&tab(file)) || page.writing());
        (said, waiting)
    }

    /// Before the app ends, when no frame comes any more.
    pub fn finish(&mut self, host: &dyn Host) {
        self.pages.values_mut().for_each(|page| page.finish(host));
    }

    pub fn enter(&mut self, enter: bool) {
        self.pages.values_mut().for_each(|page| page.enter(enter));
    }

    pub fn writing(&self) -> bool {
        self.pages.values().any(LibraryPage::writing)
    }

    pub fn typing(&self) -> bool {
        self.pages.values().any(LibraryPage::typing)
    }

    /// `Inspector` of the tab of this library, whose folder is `path`.
    pub fn inspector(&self, ui: &mut egui::Ui, file: &str, path: &str, folded: &mut BTreeSet<String>) {
        match self.pages.get(file) {
            Some(page) => page.inspector(ui, path, folded),
            None => {
                Inspected { enabled: true, folded }.show(ui, (tl!("Nothing shown"), ""), &[]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Four lines 10 high from 100: those that a clip from 112 to 131 cuts are the second, the third and the fourth.
    #[test]
    fn only_the_lines_that_show_are_drawn() {
        let rows: Vec<(Row, f32)> = (0..4u8).map(|nth| (Row::Nothing, f32::from(nth) * 10.0)).collect();
        let at = |top: f32, bottom: f32| Rect::from_min_max(egui::pos2(0.0, top), egui::pos2(50.0, bottom));
        let of = |clip: Rect| seen(&rows, 40.0, at(100.0, 140.0), clip);
        assert_eq!(of(at(112.0, 131.0)), 1..4);
        assert_eq!(of(at(0.0, 500.0)), 0..4);
        assert_eq!(of(at(0.0, 100.0)), 0..0);
        assert_eq!(of(at(140.0, 200.0)), 0..0);
        assert_eq!(of(at(120.0, 130.0)), 2..3);
    }
}
