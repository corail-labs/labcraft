//! `Search` (ide.md 4): where the project says a text, as `project.search` finds it (commands.md 6.2), or every use of a function,
//! of a type or of an element of a front panel, as `project.uses` lists them: one list, with a line for each function or type that
//! has some, which folds, and under it a line for each place. The list stays as it was found until it is asked again: after a check
//! of the project, a band says that it is of an earlier state.

use std::collections::{BTreeMap, BTreeSet};

use craft_keymap::{CommandRef, Keymap};
use egui::{Id, Key, RichText};
use kit_i18n::{Said, counts, en, says, tf, tl, tn};
use kit_shell::icon::{self, Icon};
use kit_shell::lines::{self, Line, Place, Step, Tone};
use kit_shell::theme::Tokens;
use labcraft_diagram::Placed;
use labcraft_engine::view::{Opened, Published, Selection};
use labcraft_types::Node;
use serde_json::{Map, Value, json};

use crate::host::{Host, Reply};
use crate::panels::{Asked, Callable, call_of};
use crate::structures::library_of;
use crate::{keys, table};

/// The most uses or results that the window asks for: the most that the commands give.
pub(crate) const MOST: u64 = 1000;
/// The most files that do not read that the command lists.
const MOST_UNREAD: usize = 200;
/// How long a use clicked waits for its drawing to be centred on it *(proposed)*.
const COMING_SECONDS: f64 = 10.0;
/// How long after the last letter typed the search is asked *(proposed)*.
pub(crate) const TYPING_SECONDS: f64 = 0.15;
/// The kinds of what is found: as `project.search` names them, as the view does, in English, and their icon.
const KINDS: [(&str, &str, Icon); 3] = [
    ("name", en!("Names"), Icon::Name),
    ("constant", en!("Constants"), Icon::Constant),
    ("documentation", en!("Documentation"), Icon::Documentation),
];

/// A text looked for, and how.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Query {
    text: String,
    match_case: bool,
    whole_word: bool,
    /// Whether each of [`KINDS`] is looked for.
    kinds: [bool; 3],
    libraries: bool,
}

impl Default for Query {
    fn default() -> Query {
        Query { text: String::new(), match_case: false, whole_word: false, kinds: [true; 3], libraries: false }
    }
}

impl Query {
    /// Whether there is something to look for.
    fn asks(&self) -> bool {
        !self.text.trim().is_empty() && self.kinds.contains(&true)
    }

    fn params(&self) -> Value {
        let kinds: Vec<&str> = KINDS.iter().zip(self.kinds).filter(|(_, on)| *on).map(|((kind, ..), _)| *kind).collect();
        json!({
            "text": self.text, "match_case": self.match_case, "whole_word": self.whole_word, "kinds": kinds, "libraries": self.libraries,
        })
    }
}

/// What the list is of.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Looked {
    Uses(Sought),
    Text(Query),
}

/// What is looked for, as `project.uses` names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Sought {
    Function(String),
    Type(String),
    Element { function: String, element: String },
}

impl Sought {
    /// What the parameters of the command name; none when they name nothing.
    pub fn of(params: &Map<String, Value>) -> Option<Sought> {
        let text = |key: &str| params.get(key).and_then(Value::as_str).filter(|name| !name.is_empty()).map(str::to_owned);
        match (text("function"), text("type"), text("element")) {
            (Some(function), _, Some(element)) => Some(Sought::Element { function, element }),
            (Some(function), ..) => Some(Sought::Function(function)),
            (None, ty, _) => ty.map(Sought::Type),
        }
    }

    /// The function or the type of a tab, none for a library. A type is named after its file, as a program of the root writes it.
    pub fn of_tab(tab: &Opened) -> Option<Sought> {
        match tab {
            Opened::Function(function) => Some(Sought::Function(function.clone())),
            Opened::Type(file) => Some(Sought::Type(type_of_file(file))),
            Opened::Library(_) => None,
        }
    }

    pub fn params(&self) -> Value {
        match self {
            Sought::Function(function) => json!({ "function": function }),
            Sought::Type(ty) => json!({ "type": ty }),
            Sought::Element { function, element } => json!({ "function": function, "element": element }),
        }
    }

    /// What an entry of a menu asks of the window.
    pub fn asked(&self) -> Asked {
        Asked::Command(keys::USES.to_owned(), self.params())
    }

    fn name(&self) -> String {
        match self {
            Sought::Function(name) | Sought::Type(name) => name.clone(),
            Sought::Element { function, element } => tf!("{element} of {function}", element, function),
        }
    }

    fn icon(&self) -> Icon {
        match self {
            Sought::Function(_) => Icon::Diagram,
            Sought::Type(_) => Icon::Table,
            Sought::Element { .. } => Icon::Panel,
        }
    }
}

/// The path of a file below what holds the libraries that the project only reads: `visa/open.lcf` for `<labcraft>/visa/open.lcf`.
fn below(file: &str) -> &str {
    labcraft_engine::linked::read_only_path(file).map_or(file, |(_, below)| below)
}

/// The name of the type of a `.lct`, of the project or of a library read only: `bench/Step.lct` is `bench.Step`.
pub(crate) fn type_of_file(file: &str) -> String {
    let file = below(file);
    file.strip_suffix(".lct").unwrap_or(file).replace('/', ".")
}

/// What `name`, written in `file`, names: a function or a type of the library of the file, else from the root of the project. None for
/// anything else.
pub(crate) fn named(name: &str, file: &str, view: &Published, callables: &[Callable]) -> Option<Sought> {
    let library = library_of(below(file));
    let beside = (!library.is_empty() && !name.contains('.')).then(|| format!("{library}.{name}"));
    let known = |name: &str| {
        if view.functions.iter().any(|listed| listed.function == name) {
            return Some(Sought::Function(name.to_owned()));
        }
        if view.types.iter().any(|listed| type_of_file(&listed.file) == name) {
            return Some(Sought::Type(name.to_owned()));
        }
        callables.iter().find(|callable| call_of(callable) == name).and_then(of_callable)
    };
    beside.and_then(|name| known(&name)).or_else(|| known(name))
}

/// A function or a type of the Palette; none for a constant.
pub(crate) fn of_callable(callable: &Callable) -> Option<Sought> {
    match callable.kind.as_str() {
        "function" => Some(Sought::Function(call_of(callable))),
        "type" => Some(Sought::Type(call_of(callable))),
        _ => None,
    }
}

/// The entry "Find every use" of a context menu, with its key: whether it is chosen.
pub(crate) fn entry(ui: &mut egui::Ui, keymap: &Keymap) -> bool {
    let key = keys::key_of(keymap, &CommandRef::new(keys::USES));
    crate::context::entry(ui, keys::USES, key.as_deref(), Ok(()))
}

/// What the drawing or the panel selects of a use.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Part {
    Node,
    Terminal,
    Element,
}

impl Part {
    /// Its key in a use of `project.uses`, and in what `view.select` takes.
    fn keys(self) -> (&'static str, &'static str) {
        match self {
            Part::Node => ("node", "nodes"),
            Part::Terminal => ("terminal", "terminals"),
            Part::Element => ("element", "elements"),
        }
    }

    pub fn selected(self) -> &'static str {
        self.keys().1
    }

    /// What the status bar says when a line clicked in `Search` names something that the file no longer holds.
    pub fn gone(self) -> Said {
        match self {
            Part::Node => says!("This node is no longer there: search again"),
            Part::Terminal => says!("This terminal is no longer there: search again"),
            Part::Element => says!("This element is no longer there: search again"),
        }
    }

    /// Whether `selection` holds this one, `name`, alone.
    fn is_all_of(self, selection: &Selection, name: &str) -> bool {
        let of = match self {
            Part::Node => &selection.nodes,
            Part::Terminal => &selection.terminals,
            Part::Element => &selection.elements,
        };
        selection.len() == 1 && of.first().is_some_and(|only| only == name)
    }
}

/// One use, as `project.uses` gives it, or one result of `project.search`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Use {
    /// The tab that shows it.
    pub tab: Opened,
    pub file: String,
    pub line: u32,
    /// What is selected of it, and its name; none for what draws nothing.
    pub select: Option<(Part, String)>,
    /// It is the function whole: its name, or a line of its documentation.
    pub whole: bool,
    /// The arm of the structure selected that says it, by its rank.
    pub arm: Option<usize>,
    text: String,
    /// What a search found in its text: where it starts and how long it is, in code points.
    found: Option<(usize, usize)>,
    icon: Icon,
}

impl Use {
    pub fn read(found: &Value) -> Option<Use> {
        let text = |key: &str| found.get(key).and_then(Value::as_str).map(str::to_owned);
        let file = text("file")?;
        let tab = text("function").map_or_else(|| Opened::Type(file.clone()), Opened::Function);
        let select = [Part::Node, Part::Terminal, Part::Element].into_iter().find_map(|part| text(part.keys().0).map(|name| (part, name)));
        let line = found.get("line").and_then(Value::as_u64).and_then(|line| u32::try_from(line).ok()).unwrap_or_default();
        let written = text("text").unwrap_or_default();
        // The text of a terminal does not say its side: `output verdict: Verdict`.
        let kind = text("kind").and_then(|kind| KINDS.iter().position(|(name, ..)| *name == kind));
        let of_name = kind.is_none_or(|kind| kind == 0);
        let side = select.as_ref().filter(|(part, _)| of_name && *part == Part::Terminal).and_then(|(_, name)| name.split_once(' '));
        let shift = side.map_or(0, |(side, _)| side.chars().count() + 1);
        let part = |at: usize| found.get("match")?.get(at)?.as_u64().and_then(|part| usize::try_from(part).ok());
        let marked = part(0).zip(part(1)).map(|(start, length)| (start + shift, length));
        let whole = select.is_none() && found.get("value").is_none();
        let written = match side {
            Some((side, _)) => format!("{side} {written}"),
            None if written.is_empty() => select.as_ref().map(|(_, name)| name.clone()).or_else(|| text("value")).unwrap_or_default(),
            None => written,
        };
        let icon = kind.and_then(|kind| KINDS.get(kind)).map_or(Icon::Block, |(.., icon)| *icon);
        let arm = found.get("arm").and_then(Value::as_u64).and_then(|arm| usize::try_from(arm).ok());
        Some(Use { tab, file, line, select, whole, arm, text: written, found: marked, icon })
    }
}

/// The uses of one function or of one type.
#[derive(Debug)]
struct Group {
    /// Its name, from the root of the project.
    name: String,
    uses: Vec<Use>,
}

/// What an answer holds.
#[derive(Debug)]
struct Found {
    /// The functions, then the types, each by its name; those of the shipped libraries after those of the project.
    groups: Vec<Group>,
    /// The programs that do not read.
    unread: Vec<String>,
    /// `5 uses in 2 functions and 1 type`.
    says: Said,
}

impl Found {
    fn read(answer: &Value, looked: &Looked) -> Found {
        let list = |key: &str| answer.get(key).and_then(Value::as_array).into_iter().flatten();
        let mut groups: BTreeMap<(bool, bool, String), Vec<Use>> = BTreeMap::new();
        for found in list("uses").chain(list("results")).filter_map(Use::read) {
            let shipped = labcraft_engine::shipped::is_shipped_file(&found.file);
            let key = match &found.tab {
                Opened::Function(function) => (shipped, false, function.clone()),
                Opened::Type(file) | Opened::Library(file) => (shipped, true, type_of_file(file)),
            };
            groups.entry(key).or_default().push(found);
        }
        for uses in groups.values_mut() {
            uses.sort_by_key(|found| found.line);
        }
        let cut = answer.get("truncated").and_then(Value::as_bool).unwrap_or(false);
        let groups: Vec<Group> = groups.into_iter().map(|((.., name), uses)| Group { name, uses }).collect();
        let mut says = said(&groups, cut, looked);
        if answer.get("timed_out").and_then(Value::as_bool).unwrap_or(false) {
            says = says!("{found}: the search took too long and stopped there", found = says);
        }
        Found { groups, unread: list("unread").filter_map(Value::as_str).map(str::to_owned).collect(), says }
    }
}

/// What the header says of these uses, of which there are more when they are `cut`.
fn said(groups: &[Group], cut: bool, looked: &Looked) -> Said {
    let uses: usize = groups.iter().map(|group| group.uses.len()).sum();
    if uses == 0 {
        return match looked {
            Looked::Uses(_) => says!("No use in the project"),
            Looked::Text(query) if query.libraries => says!("No result in the project or the shipped libraries"),
            Looked::Text(_) => says!("No result in the project"),
        };
    }
    let types = groups.iter().filter(|group| group.is_type()).count();
    let functions = groups.len() - types;
    let mut places = Vec::new();
    if functions > 0 {
        places.push(counts!(functions, "{n} function", "{n} functions"));
    }
    if types > 0 {
        places.push(counts!(types, "{n} type", "{n} types"));
    }
    let places = kit_i18n::list(places);
    // `truncated` is of the files that do not read too.
    match (looked, cut && uses as u64 >= MOST) {
        (Looked::Uses(_), false) => counts!(uses, "{n} use in {places}", "{n} uses in {places}", places),
        (Looked::Uses(_), true) => counts!(uses, "The first {n} use in {places}", "The first {n} uses in {places}", places),
        (Looked::Text(_), false) => counts!(uses, "{n} result in {places}", "{n} results in {places}", places),
        (Looked::Text(_), true) => counts!(uses, "The first {n} result in {places}", "The first {n} results in {places}", places),
    }
}

impl Group {
    fn is_type(&self) -> bool {
        matches!(self.uses.first(), Some(Use { tab: Opened::Type(_), .. }))
    }
}

/// What a line is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum What {
    Group(usize),
    /// A use, by its group and its place in it.
    Use(usize, usize),
    /// That files do not read, and one of them.
    Unread,
    File(usize),
}

/// A line of the list.
#[derive(Debug)]
struct Held {
    what: What,
    /// The same when the search is made again: which line is folded, and which has the keyboard.
    key: String,
    place: Place,
}

/// A use, or a problem of `Problems`, gone to, until its drawing shows it.
#[derive(Debug)]
struct Coming {
    function: String,
    wanted: Wanted,
    /// As [`Use::arm`].
    arm: Option<usize>,
    until: f64,
    /// The arms that hide it were asked to show.
    turned: bool,
    /// In the middle of the view, seen already or not; else only when it is not seen.
    centred: bool,
}

#[derive(Debug)]
enum Wanted {
    /// As [`Use::select`], on its diagram: selected already, or asked to be.
    Selected((Part, String)),
    /// The node that a problem names, and the line of the problem: the drawing says how it is selected.
    Named(Node, u32),
    /// The node that the drawing names so, which the session does not select: only brought into view.
    Seen(String),
}

/// Whether the list takes the keyboard once it is there.
#[derive(Clone, Copy, Debug, Default)]
enum TakesKeys {
    #[default]
    No,
    /// Asked, before a frame said what had it.
    Asked,
    /// Unless something else than this has it by then.
    From(Option<Id>),
}

/// The panel: what was looked for last, and what was found.
#[derive(Default)]
pub(crate) struct Search {
    /// What the field at the top holds.
    query: Query,
    /// When the search of the field is to be asked: it is not that of the list.
    due: Option<f64>,
    /// The field takes the keyboard once it is there.
    pub takes_field: bool,
    looked: Option<Looked>,
    /// The check of the project that it was asked at.
    checks: u64,
    reply: Option<Reply>,
    found: Option<Result<Found, String>>,
    folded: BTreeSet<String>,
    held: Vec<Held>,
    at: Option<usize>,
    takes_keys: TakesKeys,
    /// The keyboard went to another line.
    pub moved: bool,
    coming: Option<Coming>,
}

/// What the panel is given besides its lines.
pub(crate) struct Given<'a> {
    pub view: &'a Published,
    pub keymap: &'a Keymap,
    pub host: &'a dyn Host,
    pub now: f64,
}

fn id_of(key: &str) -> Id {
    Id::unique(("search-line", key))
}

impl Search {
    /// Asks the session for the uses of `sought`, in place of the text of the field.
    pub fn ask(&mut self, host: &dyn Host, sought: Sought, checks: u64) {
        self.query.text.clear();
        self.due = None;
        self.takes_keys = TakesKeys::Asked;
        self.send(host, Looked::Uses(sought), checks);
    }

    fn send(&mut self, host: &dyn Host, looked: Looked, checks: u64) {
        let (command, mut params) = match &looked {
            Looked::Uses(sought) => ("project.uses", sought.params()),
            Looked::Text(query) => ("project.search", query.params()),
        };
        if let Some(params) = params.as_object_mut() {
            params.insert("limit".to_owned(), json!(MOST));
        }
        self.reply = Some(host.send(command, params));
        // The same search again keeps its lines until the new ones come, and so does one more letter.
        if self.looked.as_ref() != Some(&looked) {
            self.folded.clear();
            self.at = None;
            if !matches!((&self.looked, &looked), (Some(Looked::Text(_)), Looked::Text(_))) {
                self.found = None;
                self.held.clear();
            }
        }
        self.looked = Some(looked);
        self.checks = checks;
    }

    /// Once a frame, shown or not: the answer that came, then the search typed, one at a time, so that a slow session is never sent
    /// a search for each letter. Whether something is still to come.
    pub fn follow(&mut self, host: &dyn Host, checks: u64, now: f64) -> bool {
        if let Some(answer) = self.reply.as_ref().and_then(Reply::take) {
            self.reply = None;
            // With another one to be asked, the answer to a text is no longer that of the field; the uses are, if it is emptied.
            if let Some(looked) = self.looked.as_ref().filter(|looked| self.due.is_none() || matches!(looked, Looked::Uses(_))) {
                self.found = Some(answer.map(|answer| Found::read(&answer, looked)).map_err(|error| error.message));
                self.make();
            }
        }
        if self.reply.is_none() && self.due.is_some_and(|due| now >= due) {
            self.due = None;
            self.send(host, Looked::Text(self.query.clone()), checks);
        }
        self.reply.is_some() || self.due.is_some()
    }

    /// The field or one of its options changed: the search is to be asked at `due`.
    fn typed(&mut self, due: f64) {
        self.due = self.query.asks().then_some(due);
        // The uses listed stay until a text takes their place.
        if self.due.is_none() && !matches!(self.looked, Some(Looked::Uses(_))) {
            self.looked = None;
            self.found = None;
            self.held.clear();
            self.at = None;
        }
    }

    /// The field, its options and the kinds to look in.
    fn field(&mut self, ui: &mut egui::Ui, now: f64) {
        let tokens = Tokens::of(ui.ctx());
        let id = Id::unique("search-field");
        let before = self.query.clone();
        let focused = ui.memory(|memory| memory.has_focus(id));
        // Into the list, as from the field of the command palette.
        let first = self.held.iter().position(|held| held.place.stop);
        let down = focused && first.is_some() && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, Key::ArrowDown));
        let edge = if focused { tokens.accent } else { tokens.border };
        let field = egui::Frame::new()
            .fill(tokens.sunken)
            .stroke(egui::Stroke::new(1.0, edge))
            .corner_radius(egui::CornerRadius::same(kit_shell::theme::RADIUS))
            .inner_margin(egui::Margin { left: 6, right: 2, top: 2, bottom: 2 });
        let entered = field
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    icon::leading(ui, Icon::Search, tokens.text_weak);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        for (icon, on, hover) in [
                            (Icon::WholeWord, &mut self.query.whole_word, tl!("Whole word")),
                            (Icon::MatchCase, &mut self.query.match_case, tl!("Match case")),
                        ] {
                            if icon::toggle(ui, icon, *on, true, hover).clicked() {
                                *on = !*on;
                            }
                        }
                        let response = line(ui, id, &mut self.query.text, tl!("Text to find"), std::mem::take(&mut self.takes_field));
                        // Taken: the line that it goes to does not open.
                        response.lost_focus() && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, Key::Enter))
                    })
                    .inner
                })
                .inner
            })
            .inner;
        ui.add_space(2.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
            let kinds = KINDS.iter().zip(&mut self.query.kinds).map(|((_, name, _), on)| (*name, on, ""));
            let libraries = (
                en!("Libraries"),
                &mut self.query.libraries,
                en!("Look in the shipped libraries too, but those of primitives, which have no diagram"),
            );
            for (name, on, hover) in kinds.chain(std::iter::once(libraries)) {
                let mut chip = chip(ui, kit_i18n::text(name), *on);
                if !hover.is_empty() {
                    chip = chip.on_hover_text(kit_i18n::text(hover));
                }
                if chip.clicked() {
                    *on = !*on;
                }
            }
        });
        ui.add_space(4.0);
        if self.query.text != before.text {
            self.typed(now + TYPING_SECONDS);
        } else if self.query != before {
            self.typed(now);
        }
        if entered && self.query.asks() {
            // At once, and the list takes the keyboard when it comes.
            self.due = self.due.map(|_| now);
            self.takes_keys = TakesKeys::Asked;
        }
        if let Some(at) = first.filter(|_| down) {
            self.go_to(ui, at);
        }
    }

    /// Whether a line has the keyboard: it takes no text, and leaves the window its keys.
    pub fn has_keyboard(&self, ctx: &egui::Context) -> bool {
        self.at.and_then(|at| self.held.get(at)).is_some_and(|held| ctx.memory(|memory| memory.has_focus(id_of(&held.key))))
    }

    /// Makes the lines, the line that has the keyboard kept.
    fn make(&mut self) {
        let before = self.at.and_then(|at| self.held.get(at)).map(|held| held.key.clone());
        self.held.clear();
        let Some(Ok(found)) = &self.found else {
            self.at = None;
            return;
        };
        for (nth, group) in found.groups.iter().enumerate() {
            // A function and a type can have one name (`LC2013`).
            let key = if group.is_type() { format!("type {}", group.name) } else { group.name.clone() };
            let open = !self.folded.contains(&key);
            self.held.push(Held { what: What::Group(nth), key: key.clone(), place: Place { depth: 0, open: Some(open), stop: true } });
            if open {
                let held = |(at, found): (usize, &Use)| Held {
                    what: What::Use(nth, at),
                    key: format!("{key}:{at}:{}", found.line),
                    place: Place { depth: 1, open: None, stop: true },
                };
                self.held.extend(group.uses.iter().enumerate().map(held));
            }
        }
        if !found.unread.is_empty() {
            self.held.push(Held { what: What::Unread, key: String::new(), place: Place { depth: 0, open: None, stop: false } });
            let file = |(at, file): (usize, &String)| Held {
                what: What::File(at),
                key: format!("<unread>/{file}"),
                place: Place { depth: 1, open: None, stop: true },
            };
            self.held.extend(found.unread.iter().enumerate().map(file));
        }
        self.at = before.and_then(|key| self.held.iter().position(|held| held.key == key));
    }

    fn turn(&mut self, at: usize) {
        let Some(held) = self.held.get(at).filter(|held| held.place.open.is_some()) else { return };
        if !self.folded.remove(&held.key) {
            self.folded.insert(held.key.clone());
        }
        self.make();
    }

    fn use_of(&self, what: What) -> Option<&Use> {
        let (What::Use(group, at), Some(Ok(found))) = (what, &self.found) else { return None };
        found.groups.get(group)?.uses.get(at)
    }

    /// What Enter, a click or a double click on a line asks: `keep`, the tab stays and takes the keyboard.
    fn opens(&self, what: What, keep: bool) -> Option<Asked> {
        match what {
            What::Use(..) => self.use_of(what).map(|found| Asked::ShowUse { found: Box::new(found.clone()), keep }),
            // Where its error is.
            What::File(at) => {
                let Some(Ok(found)) = &self.found else { return None };
                found.unread.get(at).map(|file| Asked::ShowText { file: file.clone() })
            }
            What::Group(_) | What::Unread => None,
        }
    }

    /// The keys, while a line has the keyboard. `true`: another line has it, and is scrolled to.
    fn keys(&mut self, ui: &egui::Ui, asked: &mut Vec<Asked>) -> bool {
        let Some(mut at) = self.at.filter(|_| self.has_keyboard(ui.ctx())) else { return false };
        if !ui.memory(|memory| memory.allows_interaction(ui.layer_id())) {
            return false;
        }
        let page = ((ui.clip_rect().height() / lines::HEIGHT) as usize).saturating_sub(1);
        let mut moved = false;
        while let Some((key, _, _)) = lines::next_key(ui, &[Key::Enter]) {
            let Some(held) = self.held.get(at) else { break };
            if key == Key::Enter {
                match held.place.open {
                    Some(_) => self.turn(at),
                    None => asked.extend(self.opens(held.what, true)),
                }
                break;
            }
            let places: Vec<Place> = self.held.iter().map(|held| held.place).collect();
            match lines::step(&places, at, key, page) {
                Some(Step::Go(to)) => {
                    at = to;
                    self.go_to(ui, to);
                    self.moved = true;
                    moved = true;
                }
                Some(Step::Turn) => self.turn(at),
                None => {}
            }
        }
        moved
    }

    fn go_to(&mut self, ui: &egui::Ui, at: usize) {
        if let Some(held) = self.held.get(at) {
            lines::focus(ui, id_of(&held.key));
            self.at = Some(at);
        }
    }

    /// Whether the list is of this check of the project.
    pub fn is_of(&self, checks: u64) -> bool {
        self.checks == checks
    }

    /// The panel.
    pub fn show(&mut self, ui: &mut egui::Ui, given: &Given<'_>) -> Vec<Asked> {
        let mut asked = Vec::new();
        self.field(ui, given.now);
        let pending = self.reply.is_some() || self.due.is_some();
        let Some(looked) = &self.looked else {
            if pending {
                says(ui, tl!("Searching…"));
            } else if !self.query.text.trim().is_empty() {
                says(ui, tl!("Choose what to look in"));
            } else {
                // A low window has not the room of the whole of it.
                asked.extend(egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| nothing_yet(ui, given.keymap)).inner);
            }
            return asked;
        };
        let found = match &self.found {
            Some(Ok(found)) => found.says.to_string(),
            Some(Err(_)) => String::new(),
            None => tl!("Searching…").to_owned(),
        };
        match looked {
            Looked::Uses(sought) => header(ui, sought, &found),
            Looked::Text(_) => says(ui, &found),
        }
        if self.found.is_some() && !pending && !self.is_of(given.view.checks) && changed(ui) {
            self.takes_keys = TakesKeys::Asked;
            self.send(given.host, looked.clone(), given.view.checks);
        }
        if let Some(Err(why)) = &self.found {
            ui.add(egui::Label::new(RichText::new(kit_i18n::message(why)).color(ui.visuals().warn_fg_color)).wrap());
            return asked;
        }
        // Once the list is there, unless the user went elsewhere meanwhile.
        let focused = ui.memory(|memory| memory.focused());
        let mut reveal = false;
        if matches!(self.takes_keys, TakesKeys::Asked) {
            self.takes_keys = TakesKeys::From(focused);
        }
        if let TakesKeys::From(had) = self.takes_keys
            && self.reply.is_none()
            && self.due.is_none()
        {
            self.takes_keys = TakesKeys::No;
            let first = self.held.iter().position(|held| matches!(held.what, What::Use(..)));
            if let Some(at) = self.at.or(first).filter(|_| focused.is_none() || focused == had) {
                self.go_to(ui, at);
                reveal = true;
            }
        }
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            reveal |= self.keys(ui, &mut asked);
            ui.spacing_mut().item_spacing.y = 0.0;
            let (room, seen) = lines::room(ui, self.held.len());
            if let Some(at) = self.at.filter(|_| reveal) {
                ui.scroll_to_rect(lines::place(room, at), None);
            }
            let out_of_sight = self.at.filter(|at| !seen.contains(at) && self.has_keyboard(ui.ctx()));
            let mut turned = None;
            for at in seen.chain(out_of_sight) {
                if self.one(ui, at, lines::place(room, at), given, &mut asked) {
                    turned = Some(at);
                }
            }
            if let Some(at) = turned {
                self.turn(at);
                ui.ctx().request_repaint();
            }
        });
        asked
    }

    /// Draws a line; whether it is to be opened or folded.
    fn one(&mut self, ui: &mut egui::Ui, at: usize, rect: egui::Rect, given: &Given<'_>, asked: &mut Vec<Asked>) -> bool {
        let (Some(held), Some(Ok(found))) = (self.held.get(at), &self.found) else { return false };
        let (tail, name);
        let plain = |icon, name| Line { depth: held.place.depth, open: held.place.open, ..Line::new(icon, name) };
        let (line, file) = match held.what {
            What::Group(nth) => {
                let Some(group) = found.groups.get(nth) else { return false };
                tail = group.uses.len().to_string();
                let icon = if group.is_type() { Icon::Table } else { Icon::Diagram };
                (Line { tail: Some(&tail), ..plain(icon, &group.name) }, group.uses.first().map(|found| (&found.file, None)))
            }
            What::Use(..) => {
                let Some(found) = self.use_of(held.what) else { return false };
                tail = found.line.to_string();
                // Of the results of one node, the one clicked.
                let on = self.at.and_then(|at| self.use_of(self.held.get(at)?.what)).filter(|on| on.tab == found.tab && on.select == found.select);
                // One of the function itself is so once it was clicked: before, nothing selected says nothing of it.
                let shown = is_selected(given.view, found) && on.map_or(!found.whole, |on| std::ptr::eq(on, found));
                let line = Line { tail: Some(&tail), tone: Tone::Holder, shown, found: found.found, ..plain(found.icon, &found.text) };
                (line, Some((&found.file, Some(found))))
            }
            What::Unread => {
                let count = found.unread.len();
                name = match (matches!(self.looked, Some(Looked::Text(_))), count >= MOST_UNREAD) {
                    (false, false) => tn!(count, "{n} file does not read: its uses are missing", "{n} files do not read: their uses are missing"),
                    (false, true) => {
                        tn!(count, "{n} or more file does not read: its uses are missing", "{n} or more files do not read: their uses are missing")
                    }
                    (true, false) => {
                        tn!(count, "{n} file does not read: its results are missing", "{n} files do not read: their results are missing")
                    }
                    (true, true) => tn!(
                        count,
                        "{n} or more file does not read: its results are missing",
                        "{n} or more files do not read: their results are missing"
                    ),
                };
                (Line { tone: Tone::Warn, ..plain(Icon::Problems, &name) }, None)
            }
            What::File(nth) => {
                let Some(file) = found.unread.get(nth) else { return false };
                (Line { tone: Tone::Warn, ..plain(Icon::File, file) }, None)
            }
        };
        if !held.place.stop {
            // The name is cut in a narrow area.
            lines::title(ui, rect, &line).on_hover_text(line.name);
            return false;
        }
        let id = id_of(&held.key);
        let mut response = lines::show(ui, id, rect, &line);
        if let Some((file, of)) = file {
            response = response.on_hover_ui(|ui| {
                let whole = |found: &Use| format!("{}\n{}", found.text, tf!("{file}, line {line}", file, line = found.line));
                ui.label(of.map_or_else(|| file.clone(), whole));
            });
        }
        if response.clicked() {
            lines::focus(ui, id);
        }
        // The first click of a double one showed it already, in preview.
        if response.double_clicked() {
            asked.extend(self.opens(held.what, true));
        } else if response.clicked() {
            asked.extend(self.opens(held.what, false));
        }
        let turned = response.clicked() && held.place.open.is_some();
        if response.has_focus() || response.clicked() {
            self.at = Some(at);
        }
        turned
    }

    /// `select` of `function` was asked to be selected: its drawing is to be `centred` on it once it is, or brought to it if it does not
    /// show.
    pub fn comes(&mut self, function: &str, (select, arm): ((Part, String), Option<usize>), centred: bool, now: f64) {
        self.wants(function, Wanted::Selected(select), arm, centred, now);
    }

    /// Drops a pending jump to `function` when its selection was refused because the item is gone.
    pub fn drop_coming(&mut self, function: &str) {
        if self.coming.as_ref().is_some_and(|coming| coming.function == function) {
            self.coming = None;
        }
    }

    /// The session names no node of `function` by its line, since canonical form would move one (commands.md 9.2): the node that comes is
    /// shown all the same.
    pub fn names_no_line(&mut self, function: &str) {
        if let Some(coming) = self.coming.as_mut().filter(|coming| coming.function == function)
            && let Wanted::Selected((Part::Node, name)) = &coming.wanted
            && name.starts_with('@')
        {
            coming.wanted = Wanted::Seen(name.clone());
        }
    }

    /// The node that a problem on `line` of `function` names is to be selected once it is drawn, and brought into view.
    pub fn comes_to(&mut self, function: &str, node: Node, line: u32, now: f64) {
        self.wants(function, Wanted::Named(node, line), None, false, now);
    }

    fn wants(&mut self, function: &str, wanted: Wanted, arm: Option<usize>, centred: bool, now: f64) {
        self.coming = Some(Coming { function: function.to_owned(), wanted, arm, until: now + COMING_SECONDS, turned: false, centred });
    }

    /// The nodes and the terminals of `function` that the text of the list was found in, by their names: those of the lines listed.
    pub fn marks(&self, function: &str, checks: u64) -> impl Iterator<Item = &(Part, String)> {
        let of_a_text = matches!(self.looked, Some(Looked::Text(_)));
        let groups = self.found.iter().flatten().filter(move |_| of_a_text).flat_map(|found| &found.groups);
        let found = groups.flat_map(|group| &group.uses).filter(move |found| found.tab.function() == Some(function));
        // `@8` is the line 8 of what the search read: another node can be there now.
        let known = self.is_of(checks);
        found.filter_map(|found| found.select.as_ref()).filter(move |(_, name)| known || !name.starts_with('@'))
    }

    /// Whether the node that a problem names is still to be selected in `function`.
    pub fn awaits_node(&self, function: &str) -> bool {
        self.coming.as_ref().is_some_and(|coming| coming.function == function && matches!(coming.wanted, Wanted::Named(..)))
    }

    /// The user does something else, or it is too late.
    pub fn stays(&mut self, ctx: &egui::Context, now: f64) {
        let acts = ctx.input(|input| input.pointer.any_pressed());
        self.coming.take_if(|coming| acts || now > coming.until);
    }

    /// What the canvas of `function`, whose selection and arms shown are those of `shown`, does for a use or a problem that comes:
    /// the node that a problem names selected; then the arms to show, which hide it, asked once; then the selection in view.
    /// `drawn`: the drawing is that of the file.
    pub fn land(&mut self, function: &str, canvas: &mut labcraft_editor::Canvas, shown: &labcraft_editor::Shown, drawn: bool) -> Option<Asked> {
        let coming = self.coming.as_mut().filter(|coming| coming.function == function)?;
        let seen = matches!(coming.wanted, Wanted::Seen(_));
        let (part, name) = match &coming.wanted {
            Wanted::Selected((part, name)) => (part, name),
            Wanted::Seen(name) => (&Part::Node, name),
            Wanted::Named(node, line) => {
                if !drawn {
                    return None;
                }
                let Some((name, arm)) = canvas.drawing().and_then(|drawing| problem_at(node, *line, drawing)) else {
                    self.coming = None;
                    return None;
                };
                coming.arm = arm;
                let nodes = vec![name.clone()];
                coming.wanted = Wanted::Selected((Part::Node, name));
                return Some(Asked::Select(function.to_owned(), labcraft_editor::Selection { nodes, ..Default::default() }));
            }
        };
        let selected = if *part == Part::Node { &shown.selection.nodes } else { &shown.selection.terminals };
        if !seen && !matches!(selected.as_slice(), [only] if only == name) {
            return None;
        }
        let mut arms = if *part == Part::Node { canvas.arms_around(name) } else { Vec::new() };
        arms.extend(coming.arm.and_then(|arm| Some((canvas.structure_in_tabs(name)?, arm))));
        let hidden: Map<String, Value> = arms
            .into_iter()
            .filter(|(structure, arm)| shown.arms.get(structure).copied().unwrap_or(0) != *arm)
            .map(|(structure, arm)| (structure, json!(arm)))
            .collect();
        if hidden.is_empty() {
            if seen {
                canvas.reveal_node(name);
            } else if coming.centred {
                canvas.centre_selection();
            } else {
                canvas.reveal_selection();
            }
            self.coming = None;
            return None;
        }
        (!std::mem::replace(&mut coming.turned, true))
            .then(|| Asked::Command("view.set_state".to_owned(), json!({ "function": function, "state": { "arms": hidden } })))
    }
}

/// The text of a field that finds, in the room left. `takes_keys`: it takes the keyboard, with what it holds selected, so that
/// another text typed takes its place.
pub(crate) fn line(ui: &mut egui::Ui, id: Id, text: &mut String, hint: &str, takes_keys: bool) -> egui::Response {
    let height = ui.spacing().interact_size.y;
    let edit = egui::TextEdit::singleline(text).id(id).frame(egui::Frame::NONE).hint_text(hint);
    let mut output = edit.desired_width(f32::INFINITY).min_size(egui::vec2(0.0, height)).align(egui::Align2::LEFT_CENTER).show(ui);
    if takes_keys {
        output.response.request_focus();
        output.state.cursor.set_char_range(Some(egui::text::CCursorRange::select_all(&output.galley)));
        output.state.store(ui.ctx(), id);
    }
    output.response.response
}

/// What a problem on `line` that names `node` selects, by its name for `view.select`; for one on a `yield`, which is no node, its
/// structure with the rank of its arm, when its arms are in tabs.
fn problem_at(node: &Node, line: u32, drawing: &labcraft_diagram::Drawing) -> Option<(String, Option<usize>)> {
    let arm = drawing.arm_of_yield(line).and_then(|arm| drawing.arms.get(arm));
    let of_arm = arm.and_then(|arm| {
        let structure = drawing.placed.iter().find(|placed| placed.key == arm.structure && !placed.name.is_empty())?;
        Some((structure.name.clone(), Some(arm.arm)))
    });
    of_arm.or_else(|| Some((name_of(node, line, &drawing.placed)?, None)))
}

/// The name by which `view.select` takes the node that a problem on `line` names: the drawing calls a node by its line when it has no
/// name, or one that another line has. None when the drawing has no such node.
fn name_of(node: &Node, line: u32, placed: &[Placed]) -> Option<String> {
    // A diagnostic writes a label without its `#`.
    let bears = |placed: &&Placed| node.name.as_deref() == Some(placed.name.trim_start_matches('#'));
    let found = placed.iter().find(|placed| placed.line == line).or_else(|| placed.iter().find(bears))?;
    Some(found.name.clone()).filter(|name| !name.is_empty())
}

/// Whether the window of the function of a use has it selected, alone.
fn is_selected(view: &Published, found: &Use) -> bool {
    let Some(function) = found.tab.function() else { return view.main.type_file.as_deref() == Some(found.file.as_str()) };
    let Some(window) = view.window_of(function) else { return false };
    match &found.select {
        Some((part, name)) => window.selection.function == function && part.is_all_of(&window.selection, name),
        // The function itself shows with nothing selected.
        None => found.whole && (window.selection.function != function || window.selection.is_empty()),
    }
}

/// What is looked for, and how many uses it has.
fn header(ui: &mut egui::Ui, sought: &Sought, says: &str) {
    let tokens = Tokens::of(ui.ctx());
    egui::Frame::new().inner_margin(egui::Margin { left: 6, right: 6, top: 2, bottom: 4 }).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 7.0;
            icon::leading(ui, sought.icon(), tokens.text);
            ui.label(RichText::new(sought.name()).strong());
            ui.label(RichText::new(says).small().color(tokens.text_weak));
        });
    });
}

/// How many results a text has.
fn says(ui: &mut egui::Ui, says: &str) {
    egui::Frame::new().inner_margin(egui::Margin { left: 6, right: 6, top: 0, bottom: 4 }).show(ui, |ui| {
        ui.label(RichText::new(says).small().color(Tokens::of(ui.ctx()).text_weak));
    });
}

/// A kind to look in, on or off.
fn chip(ui: &mut egui::Ui, name: &str, on: bool) -> egui::Response {
    let tokens = Tokens::of(ui.ctx());
    let (ink, fill, edge) =
        if on { (tokens.text, tokens.accent_soft, tokens.accent) } else { (tokens.text_weak, egui::Color32::TRANSPARENT, tokens.border) };
    let button = egui::Button::new(RichText::new(name).small().color(ink)).fill(fill).stroke(egui::Stroke::new(1.0, edge));
    let response = ui.add(button.corner_radius(9).min_size(egui::vec2(0.0, 18.0)));
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, name));
    response
}

/// The band of a list that a check of the project came after: whether to search again.
fn changed(ui: &mut egui::Ui) -> bool {
    let tokens = Tokens::of(ui.ctx());
    let band = egui::Frame::new()
        .stroke(egui::Stroke::new(1.0, tokens.border))
        .corner_radius(egui::CornerRadius::same(kit_shell::theme::RADIUS))
        .inner_margin(egui::Margin::symmetric(6, 4));
    let clicked = band.show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(tl!("The project changed since this search.")).small().color(tokens.text_weak));
            ui.button(tl!("Search again")).clicked()
        })
        .inner
    });
    ui.add_space(4.0);
    clicked.inner
}

/// Before any search: how to make one.
fn nothing_yet(ui: &mut egui::Ui, keymap: &Keymap) -> Option<Asked> {
    let mut asked = None;
    egui::Frame::new().inner_margin(egui::Margin::symmetric(6, 4)).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        ui.label(tl!("Type a text to find it in the names, the constants and the documentation of the project."));
        ui.label(tl!("Or find every use of a function, a type or an element of the front panel."));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            ui.label(tf!("Select a call, or right-click its name in {project}, then", project = tl!("Project")));
            if ui.link(table::name(keys::USES)).clicked() {
                asked = Some(Asked::Window(keys::USES));
            }
            if let Some(key) = keys::key_of(keymap, &CommandRef::new(keys::USES)) {
                kit_shell::key::show(ui, &key);
            }
        });
    });
    asked
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The functions then the types, each by its name, their uses by their line, and what the header says of them.
    #[test]
    fn an_answer_is_grouped_by_function_then_by_type() {
        let answer = json!({
            "uses": [
                { "type": "Report", "file": "Report.lct", "line": 3, "text": "type Report = struct {" },
                { "function": "soak.warm", "file": "soak/warm.lcf", "node": "b", "line": 9, "text": "b = f(x)" },
                { "function": "check", "file": "check.lcf", "node": "@8", "line": 8, "text": "v = f(x)" },
                { "function": "check", "file": "check.lcf", "terminal": "output verdict", "line": 3, "text": "verdict: Verdict" },
                { "function": "check", "file": "check.lcf", "value": "k", "line": 9 },
            ],
            "unread": ["bad.lcf"],
            "truncated": false,
        });
        let uses = Looked::Uses(Sought::Function("f".to_owned()));
        let found = Found::read(&answer, &uses);
        let names: Vec<&str> = found.groups.iter().map(|group| group.name.as_str()).collect();
        assert_eq!(names, ["check", "soak.warm", "Report"]);
        let lines: Vec<(&str, u32)> = found.groups[0].uses.iter().map(|found| (found.text.as_str(), found.line)).collect();
        assert_eq!(lines, [("output verdict: Verdict", 3), ("v = f(x)", 8), ("k", 9)]);
        assert_eq!(found.groups[0].uses[1].select, Some((Part::Node, "@8".to_owned())));
        assert_eq!(found.says.english(), "5 uses in 2 functions and 1 type");
        assert_eq!(Found::read(&json!({}), &uses).says.english(), "No use in the project");
    }

    #[test]
    fn the_header_says_each_case_in_a_whole_sentence() {
        let uses = Looked::Uses(Sought::Function("f".to_owned()));
        let text = |libraries| Looked::Text(Query { text: "a".to_owned(), libraries, ..Query::default() });
        let says = |answer: Value, looked: &Looked| Found::read(&answer, looked).says.english();
        assert_eq!(says(json!({}), &text(false)), "No result in the project");
        assert_eq!(says(json!({}), &text(true)), "No result in the project or the shipped libraries");
        let one = json!({ "results": [{ "type": "Report", "file": "Report.lct", "line": 3 }], "timed_out": true });
        assert_eq!(says(one, &text(false)), "1 result in 1 type: the search took too long and stopped there");
        let found: Vec<Value> = (0..MOST).map(|line| json!({ "function": "f", "file": "f.lcf", "line": line })).collect();
        assert_eq!(says(json!({ "uses": found, "truncated": true }), &uses), "The first 1000 uses in 1 function");
        assert_eq!(says(json!({ "results": found, "truncated": true }), &text(false)), "The first 1000 results in 1 function");
    }

    #[test]
    fn a_type_is_named_after_its_file() {
        for (file, name) in [("Step.lct", "Step"), ("bench/cell/Step.lct", "bench.cell.Step"), ("<labcraft>/visa/Session.lct", "visa.Session")] {
            assert_eq!(type_of_file(file), name);
        }
    }
}
