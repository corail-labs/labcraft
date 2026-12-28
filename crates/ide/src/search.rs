//! `Search` (ide.md 4): every use of a function, of a type or of an element of a front panel, as `project.uses` lists them
//! (commands.md 6.2): a line for each function or type that has some, which folds, and under it a line for each node. The list
//! stays as it was found until it is asked again: after a check of the project, a band says that it is of an earlier state.

use std::collections::{BTreeMap, BTreeSet};

use craft_keymap::{CommandRef, Keymap};
use egui::{Id, Key, RichText};
use kit_shell::icon::{self, Icon};
use kit_shell::lines::{self, Line, Place, Step, Tone};
use kit_shell::theme::Tokens;
use labcraft_engine::view::{Opened, Published, Selection};
use serde_json::{Map, Value, json};

use crate::host::{Host, Reply};
use crate::panels::{Asked, Callable, call_of, counted};
use crate::structures::library_of;
use crate::{keys, table};

/// The most uses that the window asks for: the most that the command gives.
const MOST: u64 = 1000;
/// The most files that do not read that the command lists.
const MOST_UNREAD: usize = 200;
/// How long a use clicked waits for its drawing to be centred on it *(proposed)*.
const COMING_SECONDS: f64 = 10.0;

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

    /// The function or the type of a tab. A type is named after its file, as a program of the root writes it.
    pub fn of_tab(tab: &Opened) -> Sought {
        match tab {
            Opened::Function(function) => Sought::Function(function.clone()),
            Opened::Type(file) => Sought::Type(type_of_file(file)),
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
            Sought::Element { function, element } => format!("{element} of {function}"),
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

/// The name of the type of a `.lct`, of the project or of a shipped library: `bench/Step.lct` is `bench.Step`.
pub(crate) fn type_of_file(file: &str) -> String {
    let file = file.strip_prefix(labcraft_engine::shipped::PREFIX).unwrap_or(file);
    file.strip_suffix(".lct").unwrap_or(file).replace('/', ".")
}

/// What `name`, written in `file`, names: a function or a type of the library of the file, else from the root of the project. None for
/// anything else.
pub(crate) fn named(name: &str, file: &str, view: &Published, callables: &[Callable]) -> Option<Sought> {
    let library = library_of(file.strip_prefix(labcraft_engine::shipped::PREFIX).unwrap_or(file));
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

/// One use, as `project.uses` gives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Use {
    /// The tab that shows it.
    pub tab: Opened,
    pub file: String,
    pub line: u32,
    /// What is selected of it, and its name; none for what draws nothing.
    pub select: Option<(Part, String)>,
    text: String,
}

impl Use {
    fn read(found: &Value) -> Option<Use> {
        let text = |key: &str| found.get(key).and_then(Value::as_str).map(str::to_owned);
        let file = text("file")?;
        let tab = text("function").map_or_else(|| Opened::Type(file.clone()), Opened::Function);
        let select = [Part::Node, Part::Terminal, Part::Element].into_iter().find_map(|part| text(part.keys().0).map(|name| (part, name)));
        let line = found.get("line").and_then(Value::as_u64).and_then(|line| u32::try_from(line).ok()).unwrap_or_default();
        let written = text("text").unwrap_or_default();
        // The text of a terminal does not say its side: `output verdict: Verdict`.
        let side = select.as_ref().filter(|(part, _)| *part == Part::Terminal).and_then(|(_, name)| name.split_once(' '));
        let written = match side {
            Some((side, _)) => format!("{side} {written}"),
            None if written.is_empty() => select.as_ref().map(|(_, name)| name.clone()).or_else(|| text("value")).unwrap_or_default(),
            None => written,
        };
        Some(Use { tab, file, line, select, text: written })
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
#[derive(Debug, Default)]
struct Found {
    /// The functions, then the types, each by its name.
    groups: Vec<Group>,
    /// The programs that do not read.
    unread: Vec<String>,
    /// `5 uses in 2 functions and 1 type`.
    says: String,
}

impl Found {
    fn read(answer: &Value) -> Found {
        let list = |key: &str| answer.get(key).and_then(Value::as_array).into_iter().flatten();
        let mut groups: BTreeMap<(bool, String), Vec<Use>> = BTreeMap::new();
        for found in list("uses").filter_map(Use::read) {
            let key = match &found.tab {
                Opened::Function(function) => (false, function.clone()),
                Opened::Type(file) => (true, type_of_file(file)),
            };
            groups.entry(key).or_default().push(found);
        }
        for uses in groups.values_mut() {
            uses.sort_by_key(|found| found.line);
        }
        let cut = answer.get("truncated").and_then(Value::as_bool).unwrap_or(false);
        let groups: Vec<Group> = groups.into_iter().map(|((_, name), uses)| Group { name, uses }).collect();
        let says = said(&groups, cut);
        Found { groups, unread: list("unread").filter_map(Value::as_str).map(str::to_owned).collect(), says }
    }
}

/// What the header says of these uses, of which there are more when they are `cut`.
fn said(groups: &[Group], cut: bool) -> String {
    let uses: usize = groups.iter().map(|group| group.uses.len()).sum();
    if uses == 0 {
        return "No use in the project".to_owned();
    }
    let types = groups.iter().filter(|group| group.is_type()).count();
    let places: Vec<String> = [(groups.len() - types, "function"), (types, "type")]
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, what)| counted(count as u64, what))
        .collect();
    // `truncated` is of the files that do not read too.
    let first = if cut && uses as u64 >= MOST { "The first " } else { "" };
    format!("{first}{} in {}", counted(uses as u64, "use"), places.join(" and "))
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

/// A use clicked, until its drawing is centred on it.
#[derive(Debug)]
struct Coming {
    function: String,
    /// As [`Use::select`], on its diagram.
    select: (Part, String),
    until: f64,
    /// The arms that hide it were asked to show.
    turned: bool,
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
    sought: Option<Sought>,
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
}

fn id_of(key: &str) -> Id {
    Id::unique(("search-line", key))
}

impl Search {
    /// Asks the session for the uses of `sought`.
    pub fn ask(&mut self, host: &dyn Host, sought: Sought, checks: u64) {
        let mut params = sought.params();
        if let Some(params) = params.as_object_mut() {
            params.insert("limit".to_owned(), json!(MOST));
        }
        self.reply = Some(host.send("project.uses", params));
        // The same search again keeps its lines until the new ones come.
        if self.sought.as_ref() != Some(&sought) {
            self.found = None;
            self.folded.clear();
            self.held.clear();
            self.at = None;
        }
        self.sought = Some(sought);
        self.checks = checks;
        self.takes_keys = TakesKeys::Asked;
    }

    /// Once a frame, shown or not: the answer that came. Whether one is still to come.
    pub fn follow(&mut self) -> bool {
        if let Some(answer) = self.reply.as_ref().and_then(Reply::take) {
            self.reply = None;
            self.found = Some(answer.map(|answer| Found::read(&answer)).map_err(|error| error.message));
            self.make();
        }
        self.reply.is_some()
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
        let Some(sought) = &self.sought else {
            asked.extend(nothing_yet(ui, given.keymap));
            return asked;
        };
        let says = match &self.found {
            None => "Searching…",
            Some(Ok(found)) => &found.says,
            Some(Err(_)) => "",
        };
        header(ui, sought, says);
        if self.found.is_some() && self.reply.is_none() && !self.is_of(given.view.checks) && changed(ui) {
            self.ask(given.host, sought.clone(), given.view.checks);
        }
        if let Some(Err(why)) = &self.found {
            ui.add(egui::Label::new(RichText::new(why).color(ui.visuals().warn_fg_color)).wrap());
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
                let shown = is_selected(given.view, found);
                let line = Line { tail: Some(&tail), tone: Tone::Holder, shown, ..plain(Icon::Block, &found.text) };
                (line, Some((&found.file, Some(found))))
            }
            What::Unread => {
                let count = found.unread.len();
                name = if count == 1 {
                    "1 file does not read: its uses are missing".to_owned()
                } else {
                    let more = if count >= MOST_UNREAD { " or more" } else { "" };
                    format!("{count}{more} files do not read: their uses are missing")
                };
                (Line { tone: Tone::Warn, ..plain(Icon::Problems, &name) }, None)
            }
            What::File(nth) => {
                let Some(file) = found.unread.get(nth) else { return false };
                (Line { tone: Tone::Warn, ..plain(Icon::File, file) }, None)
            }
        };
        if !held.place.stop {
            lines::title(ui, rect, &line);
            return false;
        }
        let id = id_of(&held.key);
        let mut response = lines::show(ui, id, rect, &line);
        if let Some((file, of)) = file {
            response = response.on_hover_ui(|ui| {
                ui.label(of.map_or_else(|| file.clone(), |found| format!("{}\n{file}, line {}", found.text, found.line)));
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

    /// `select` of `function` was asked to be selected: its drawing is to be centred on it once it is.
    pub fn comes(&mut self, function: &str, select: (Part, String), now: f64) {
        self.coming = Some(Coming { function: function.to_owned(), select, until: now + COMING_SECONDS, turned: false });
    }

    /// The user does something else, or it is too late.
    pub fn stays(&mut self, ctx: &egui::Context, now: f64) {
        let acts = ctx.input(|input| input.pointer.any_pressed());
        self.coming.take_if(|coming| acts || now > coming.until);
    }

    /// What the canvas of `function`, whose selection and arms shown are those of `shown`, does for a use that comes: the arms
    /// to show first, which hide it, asked once; then the selection centred.
    pub fn land(&mut self, function: &str, canvas: &mut labcraft_editor::Canvas, shown: &labcraft_editor::Shown) -> Option<Asked> {
        let coming = self.coming.as_mut().filter(|coming| coming.function == function)?;
        let (part, name) = &coming.select;
        let selected = if *part == Part::Node { &shown.selection.nodes } else { &shown.selection.terminals };
        if !matches!(selected.as_slice(), [only] if only == name) {
            return None;
        }
        let arms = if *part == Part::Node { canvas.arms_around(name) } else { Vec::new() };
        let hidden: Map<String, Value> = arms
            .into_iter()
            .filter(|(structure, arm)| shown.arms.get(structure).copied().unwrap_or(0) != *arm)
            .map(|(structure, arm)| (structure, json!(arm)))
            .collect();
        if hidden.is_empty() {
            canvas.centre_selection();
            self.coming = None;
            return None;
        }
        (!std::mem::replace(&mut coming.turned, true))
            .then(|| Asked::Command("view.set_state".to_owned(), json!({ "function": function, "state": { "arms": hidden } })))
    }
}

/// Whether the window of the function of a use has it selected, alone.
fn is_selected(view: &Published, found: &Use) -> bool {
    let Some(function) = found.tab.function() else { return view.main.type_file.as_deref() == Some(found.file.as_str()) };
    let (Some(window), Some((part, name))) = (view.window_of(function), &found.select) else { return false };
    window.selection.function == function && part.is_all_of(&window.selection, name)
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

/// The band of a list that a check of the project came after: whether to search again.
fn changed(ui: &mut egui::Ui) -> bool {
    let tokens = Tokens::of(ui.ctx());
    let band = egui::Frame::new()
        .stroke(egui::Stroke::new(1.0, tokens.border))
        .corner_radius(egui::CornerRadius::same(kit_shell::theme::RADIUS))
        .inner_margin(egui::Margin::symmetric(6, 4));
    let clicked = band.show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("The project changed since this search.").small().color(tokens.text_weak));
            ui.button("Search again").clicked()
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
        ui.label("Find every use of a function, a type or an element of the front panel.");
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            ui.label("Select a call, or right-click its name in Project, then");
            if ui.link(table::name(keys::USES)).clicked() {
                asked = Some(Asked::Window(keys::USES));
            }
            if let Some(key) = keys::key_of(keymap, &CommandRef::new(keys::USES)) {
                kit_shell::key::show(ui, &key);
            }
        });
        ui.weak("Searching for a text comes later.");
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
        let found = Found::read(&answer);
        let names: Vec<&str> = found.groups.iter().map(|group| group.name.as_str()).collect();
        assert_eq!(names, ["check", "soak.warm", "Report"]);
        let lines: Vec<(&str, u32)> = found.groups[0].uses.iter().map(|found| (found.text.as_str(), found.line)).collect();
        assert_eq!(lines, [("output verdict: Verdict", 3), ("v = f(x)", 8), ("k", 9)]);
        assert_eq!(found.groups[0].uses[1].select, Some((Part::Node, "@8".to_owned())));
        assert_eq!(found.says, "5 uses in 2 functions and 1 type");
        assert_eq!(Found::read(&json!({})).says, "No use in the project");
    }

    #[test]
    fn a_type_is_named_after_its_file() {
        for (file, name) in [("Step.lct", "Step"), ("bench/cell/Step.lct", "bench.cell.Step"), ("<labcraft>/visa/Session.lct", "visa.Session")] {
            assert_eq!(type_of_file(file), name);
        }
    }
}
