//! The help under the `Inspector` (ide.md 4): it explains what is selected, and changes nothing. The panel itself, its line, its
//! header, its scroll and its keyboard, is `kit_shell::foot`; here is what it says of each subject, whose texts are in
//! [`help_texts`]. What F1 is on is in [`crate::help_on`].
//!
//! What it says of a function is what `functions.list` gives, and its block what `functions.block` draws: the window has the first
//! already, and never waits for the second (architecture 12.7).

use craft_keymap::{CommandRef, Keymap};
use egui::{Frame, RichText, Sense};
use kit_i18n::{en, tc, tf, tl};
use kit_shell::theme::{RADIUS, Tokens};
use kit_shell::{key, prose};
use labcraft_diagram::{Drawing, Holds, StructureKind};
use labcraft_editor::NamedCall;
use labcraft_engine::view::window::tab_of;
use labcraft_engine::view::{LinkedLibrary, Published, Selection, Shown, ViewKind};
use labcraft_types::listing::{Slot, SlotFit};
use labcraft_types::{Bound, FitKey};

use crate::help_on::{Problem, Said, Topic};
use crate::help_texts::{Carries, Text};
use crate::inspect::Selected;
use crate::pane::Pane;
use crate::panels::{Asked, Callable, Callables, call_of};
use crate::project::{ADDED_LIBRARIES, SHIPPED_LIBRARIES};
use crate::{catalog, help_texts, keys, table};

/// The name of the panel, in its header.
pub(crate) const TITLE: &str = en!("Help");

/// The panel of the window of the project, or of the detached one of a function.
pub(crate) fn panel_id(detached: Option<&str>) -> egui::Id {
    egui::Id::unique(("ide-help", detached))
}

/// What the help speaks of.
#[derive(Clone, Debug)]
pub(crate) enum Subject<'a> {
    /// A node that calls this function, or gives a value of this type; a function or a type of `Project` or of `Palette`.
    Node(&'a Callable),
    /// A call to a function that nothing declares, by its name.
    Unknown(&'a str),
    /// A diagram with nothing selected; `edits`: whether the function is one that the user can change.
    Diagram { edits: bool },
    /// No function is shown.
    Nothing,
    /// A thing that has its text in [`help_texts`]: its name after the title of the panel, the text, and the unit that it names.
    Says { about: String, text: Text, unit: Option<&'a str> },
    /// A panel still to come: its name, and what it will do.
    Planned(String, &'static [&'static str]),
    /// A line of `Problems`.
    Problem(&'a Problem),
    /// What the help says nothing of its own about.
    Other,
}

/// What a wire carries, by the terminal where it starts, whose family the drawing gives, and its unit.
fn carried(drawing: &Drawing, group: usize) -> (Carries, Option<&str>) {
    let of_group = || drawing.ports.iter().filter(|port| port.group == Some(group));
    let Some(wire) = drawing.groups.get(group).and_then(|group| group.wire.as_ref()) else { return (Carries::Unknown, None) };
    // The terminal that gives the value, else one that takes it.
    let port = of_group().find(|port| !port.input).or_else(|| of_group().find(|port| !port.order));
    // A value read as an order alone carries nothing to its readers, whatever its type. No parameter can be called `after` (R-15).
    if !wire.to.is_empty() && wire.to.len() == wire.readers.len() && wire.to.iter().all(|to| to.ends_with(".after")) {
        return (Carries::Order, None);
    }
    if wire.error {
        return (Carries::Error, None);
    }
    let Some(port) = port else { return (Carries::Unknown, None) };
    let (family, dimensions) = port.family.split_once('/').unwrap_or((&port.family, "0"));
    if dimensions != "0" {
        return (Carries::Array, None);
    }
    let carries = match (family, port.ty.and_then(|ty| drawing.type_keys.get(ty))) {
        (_, Some(FitKey::Duration)) => Carries::Duration,
        (_, Some(FitKey::Timestamp)) => Carries::Timestamp,
        (_, Some(FitKey::Bytes)) => Carries::Bytes,
        ("Number", _) => Carries::Number { unit: port.unit.is_some() },
        ("Bool", _) => Carries::Bool,
        ("Text", _) => Carries::Text,
        ("Enum", _) => Carries::Enum,
        ("Struct", _) if wire.ty.starts_with("waveform<") => Carries::Waveform,
        ("Struct", _) => Carries::Struct,
        ("Session", _) => Carries::Session,
        ("Queue", _) => Carries::Queue,
        ("Notifier", _) => Carries::Notifier,
        ("Function", _) => Carries::Function,
        _ => Carries::Unknown,
    };
    (carries, port.unit.as_deref())
}

/// A part of a loop as its tooltip on the canvas names it: a clause by that word.
fn said_of(part: &str) -> String {
    part.strip_prefix("in ").map_or_else(|| part.to_owned(), |name| tf!("clause {name}", name))
}

/// What is said of a library of another folder, which the project may not find, or not be able to use.
fn linked_text(linked: Option<&LinkedLibrary>) -> Text {
    if linked.is_some_and(|linked| linked.place.is_none()) { help_texts::LINKED_LOST } else { help_texts::LINKED }
}

/// The subject of a text that names no unit.
fn says<'a>(about: impl Into<String>, text: Text) -> Subject<'a> {
    Subject::Says { about: about.into(), text, unit: None }
}

impl<'a> Subject<'a> {
    /// What the help of the window `shown` speaks of: the `topic` that F1 gave it, else what is selected.
    pub fn of(topic: Option<&'a Topic>, published: &'a Published, shown: &'a Shown, callables: &'a Callables) -> Subject<'a> {
        match topic {
            None => Subject::selected(&shown.selection, published, shown, callables),
            Some(Topic::Terminal { part: Some(part), .. }) if let Some(text) = help_texts::part(part) => says(said_of(part), text),
            Some(Topic::Selected(selection) | Topic::Terminal { node: selection, .. }) => Subject::selected(selection, published, shown, callables),
            Some(Topic::Panel(pane)) => match help_texts::panel(pane) {
                Some(text) => says(pane.title(), text),
                None => Subject::Planned(pane.title(), crate::planned::will(pane)),
            },
            Some(Topic::View(kind)) => Subject::view(*kind, true),
            Some(Topic::Folder(name)) => says(name.as_str(), help_texts::FOLDER),
            Some(Topic::Library(name)) => says(if name == SHIPPED_LIBRARIES { kit_i18n::text(SHIPPED_LIBRARIES) } else { name }, help_texts::LIBRARY),
            Some(Topic::Linked(name)) if name == ADDED_LIBRARIES => says(kit_i18n::text(ADDED_LIBRARIES), help_texts::LINKED),
            Some(Topic::Linked(name)) => says(name, linked_text(published.linked.iter().find(|linked| linked.page.name == *name))),
            Some(Topic::Callable { name, file }) => {
                let found = callables.list.iter().find(|callable| callable.name == *name && callable.file == *file);
                match found {
                    Some(callable) => Subject::Node(callable),
                    None if callables.is_whole() => Subject::Unknown(name),
                    None => says(name.as_str(), help_texts::NOT_LISTED),
                }
            }
            Some(Topic::Structure(kind)) => says(kind.keyword(), help_texts::structure(*kind)),
            Some(Topic::Problem(problem)) => Subject::Problem(problem),
            Some(Topic::OpenWire) => says(tc!("a line of the diagram", "wire"), help_texts::OPEN_WIRE),
        }
    }

    /// A view of a tab with nothing selected; `edits`, for its diagram.
    fn view(kind: ViewKind, edits: bool) -> Subject<'a> {
        help_texts::view(kind).map_or(Subject::Diagram { edits }, |text| says(table::name_of_view(kind), text))
    }

    /// What `selection` is, in the window `shown`.
    fn selected(selection: &'a Selection, published: &'a Published, shown: &'a Shown, callables: &'a Callables) -> Subject<'a> {
        let Some(function) = shown.function.as_deref() else {
            if let Some(file) = &shown.library {
                let linked = published.linked_of(file);
                let text = if linked.is_some() { linked_text(linked) } else { help_texts::PAGE };
                return says(Pane::Library(file.clone()).title_in(published), text);
            }
            let Some(file) = &shown.type_file else { return Subject::Nothing };
            return says(Pane::Type(file.clone()).title(), help_texts::TYPE);
        };
        if selection.function != function || selection.is_empty() {
            let tab = tab_of(published, function);
            let drawn = tab.view == ViewKind::Diagram || tab.split == Some(ViewKind::Diagram);
            return Subject::view(if drawn { ViewKind::Diagram } else { tab.view }, !published.is_shipped(function));
        }
        if let [element, ..] = selection.elements.as_slice() {
            return if selection.elements.len() == 1 {
                says(element.as_str(), help_texts::ELEMENT)
            } else {
                says(tl!("selection"), help_texts::SEVERAL)
            };
        }
        // Said before the wires are looked for in the drawing: all of a large one can be selected.
        let named = selection.nodes.len() + selection.terminals.len();
        if named > 1 || (named == 1 && !selection.wires.is_empty()) {
            return says(tl!("selection"), help_texts::SEVERAL);
        }
        let Some(drawing) = shown.drawing.as_deref() else { return Subject::Other };
        let node = match Selected::of(selection, drawing) {
            Selected::Node(node) => node,
            Selected::Wire(group) => {
                let ty = drawing.groups.get(group).and_then(|group| group.wire.as_ref()).map_or("", |wire| wire.ty.as_str());
                let (carries, unit) = carried(drawing, group);
                return Subject::Says {
                    about: if ty.is_empty() { tc!("a line of the diagram", "wire") } else { ty }.to_owned(),
                    text: help_texts::wire(carries),
                    unit,
                };
            }
            Selected::Terminal(terminal) => {
                let about = match terminal.split_once(' ') {
                    Some(("input", name)) => tf!("input {name}", name),
                    Some(("output", name)) => tf!("output {name}", name),
                    _ => terminal.to_string(),
                };
                return says(about, help_texts::terminal(terminal.starts_with("input ")));
            }
            // A selection of what the drawing has no more.
            Selected::Several(0, 0, 0) => return Subject::Other,
            Selected::Several(..) => return says(tl!("selection"), help_texts::SEVERAL),
        };
        let Some((_, placed, title)) = crate::inspect::node_of(drawing, node) else { return Subject::Other };
        if !placed.holds.is_empty()
            && let Some(kind) = StructureKind::ALL.into_iter().find(|kind| kind.keyword() == placed.what)
        {
            return says(kind.keyword(), help_texts::structure(kind));
        }
        if placed.constant.is_some() {
            return says(placed.what.as_str(), help_texts::constant(placed.box_size.is_some()));
        }
        let shipped = published.read_only(function) == Some(labcraft_engine::linked::ReadOnlyKind::Shipped);
        // A variant is of its type: `Mode.Every` of `Mode`.
        let of_variant = || callables.called(placed, title.rsplit_once('.').filter(|_| !placed.calls)?.0, shipped);
        match callables.called(placed, title, shipped).or_else(of_variant) {
            Some(callable) => Subject::Node(callable),
            // The call names nothing, when the list has come and nothing is left out of it.
            None if placed.calls && callables.is_whole() => Subject::Unknown(title),
            None => Subject::Other,
        }
    }

    /// What it is, after the title of the panel.
    pub fn about(&self) -> String {
        match self {
            Subject::Node(callable) => call_of(callable),
            Subject::Unknown(name) => (*name).to_owned(),
            Subject::Diagram { .. } => tl!("Diagram").to_owned(),
            Subject::Says { about, .. } | Subject::Planned(about, _) => about.clone(),
            Subject::Problem(problem) => match problem.of {
                Said::Check(code) => code.as_str().to_owned(),
                Said::Unwritten | Said::LabCraft => Pane::Problems.title(),
            },
            Subject::Nothing | Subject::Other => String::new(),
        }
    }
}

/// What [`Subject::about`] says in English, whatever the language shown: for the id of its page.
pub fn about_in_english(topic: Option<&Topic>, published: &Published, shown: &Shown, callables: &Callables) -> String {
    kit_i18n::in_english(|| Subject::of(topic, published, shown, callables).about())
}

/// The terminal that the help of its node marks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Marked<'a> {
    terminal: &'a str,
    input: bool,
}

impl<'a> Marked<'a> {
    pub fn of(topic: Option<&'a Topic>) -> Option<Marked<'a>> {
        let Some(Topic::Terminal { terminal, input, .. }) = topic else { return None };
        Some(Marked { terminal, input: *input })
    }

    /// Whether it is `slot`, or one of its values when it takes several.
    fn is(self, slot: &Slot, input: bool) -> bool {
        self.input == input && self.terminal == slot.name
    }
}

/// What the help is drawn with.
pub(crate) struct Given<'a> {
    /// The drawing of the block of the function: none until it comes, and none in it when there is none to come.
    pub block: Option<Option<&'a Drawing>>,
    pub marked: Option<Marked<'a>>,
    /// The line of the terminal marked comes into view at this frame.
    pub comes: bool,
    pub keymap: &'a Keymap,
    pub theme: labcraft_editor::Theme,
}

/// Draws what the help says of `subject`; the page to open, when its link was clicked.
pub(crate) fn show(ui: &mut egui::Ui, subject: &Subject<'_>, given: &Given<'_>) -> Option<Asked> {
    let tokens = Tokens::of(ui.ctx());
    ui.spacing_mut().item_spacing.y = 4.0;
    match subject {
        Subject::Node(callable) => return of_callable(ui, callable, given),
        Subject::Unknown(_) => {
            let says = tf!(
                "No function of this name is found: it is gone, its library is not in the `use` lines of the file, or its own file does not read. `{problems}` says which.",
                problems = tl!("Problems"),
            );
            prose::show(ui, &says, tokens.text);
        }
        Subject::Diagram { edits } => {
            prose::show(ui, &tf!("Nothing is selected: the `{inspector}` shows the function itself.", inspector = tl!("Inspector")), tokens.text);
            if *edits {
                let add = CommandRef::new(keys::QUICK_INSERT);
                ui.add_space(4.0);
                match keys::key_of(given.keymap, &add) {
                    Some(space) => key::show(ui, &space),
                    None => gesture(ui, table::name(keys::QUICK_INSERT)),
                }
                prose::show(ui, tl!("Adds a node: type a few letters of its name."), tokens.text_weak);
                gesture(ui, tl!("Drag from a terminal"));
                prose::show(ui, tl!("Draws a wire to another terminal."), tokens.text_weak);
            }
            gesture(ui, tl!("Click a node, a wire or a terminal"));
            prose::show(ui, tl!("Its settings show above, its help here."), tokens.text_weak);
            let page = catalog::help_page(keys::HELP_PROGRAM)?;
            return link(ui, page.address(crate::VERSION));
        }
        Subject::Nothing => {
            prose::show(ui, &tf!("No function is shown: click one in `{project}` to open it.", project = tl!("Project")), tokens.text);
        }
        Subject::Says { text, unit, .. } => {
            let says = kit_i18n::text(text.says).replace("{unit}", unit.unwrap_or_default());
            prose::show(ui, &help_texts::fill(&says, given.keymap), tokens.text);
            if !text.also.is_empty() {
                ui.add_space(4.0);
                prose::show(ui, &help_texts::fill(kit_i18n::text(text.also), given.keymap), tokens.text_weak);
            }
            return link(ui, catalog::page(crate::VERSION, text.page));
        }
        Subject::Planned(_, will) => {
            prose::show(ui, tl!("Still to come. What it will do:"), tokens.text);
            for sentence in *will {
                prose::show(ui, kit_i18n::text(sentence), tokens.text_weak);
            }
            return link(ui, catalog::page(crate::VERSION, help_texts::PLANNED));
        }
        Subject::Problem(problem) => return of_problem(ui, problem, given),
        Subject::Other => {
            prose::show(ui, &tf!("The `{inspector}` shows what is selected, and changes it.", inspector = tl!("Inspector")), tokens.text);
        }
    }
    None
}

/// The help of a line of `Problems`: its message, what to do, its fixes when it brings some, then what its code means.
fn of_problem(ui: &mut egui::Ui, problem: &Problem, given: &Given<'_>) -> Option<Asked> {
    let tokens = Tokens::of(ui.ctx());
    prose::show(ui, &problem.message.to_string(), tokens.text);
    let (to_do, page, meaning) = match problem.of {
        Said::Check(code) => {
            let (says, page) = help_texts::what_to_do(code);
            (says, page, help_texts::meaning(code))
        }
        Said::Unwritten => (help_texts::UNWRITTEN.says, help_texts::UNWRITTEN.page.to_owned(), ""),
        Said::LabCraft => (help_texts::OF_LABCRAFT.says, help_texts::OF_LABCRAFT.page.to_owned(), ""),
    };
    part(ui, tl!("What to do"));
    if problem.fixes.is_empty() {
        prose::show(ui, &help_texts::fill(kit_i18n::text(to_do), given.keymap), tokens.text);
    }
    for fix in &problem.fixes {
        prose::show(ui, fix, tokens.text);
    }
    if !meaning.is_empty() {
        part(ui, tl!("What the code means"));
        prose::show(ui, meaning, tokens.text_weak);
    }
    link(ui, catalog::page(crate::VERSION, &page))
}

/// What the user does, before what it gives.
fn gesture(ui: &mut egui::Ui, what: &str) {
    ui.add_space(4.0);
    ui.label(RichText::new(what).strong());
}

/// The help of a function, or of a type that a node gives: its block, its documentation, its inputs and its outputs.
fn of_callable(ui: &mut egui::Ui, callable: &Callable, given: &Given<'_>) -> Option<Asked> {
    let tokens = Tokens::of(ui.ctx());
    let function = callable.kind == "function";
    let call = call_of(callable);
    let drawing = given.block;
    if function {
        block(ui, &call, drawing, given);
    }
    match callable.doc.as_deref().filter(|doc| !doc.trim().is_empty()) {
        Some(doc) => {
            prose::show(ui, doc, tokens.text);
        }
        None if callable.doc_left_out => {
            prose::show(ui, tl!("Its documentation is too long to show here: open its file."), tokens.text_weak);
        }
        // A primitive has none that `functions.list` gives, and nobody can write it here.
        None if callable.shipped() => {}
        None => {
            prose::show(ui, tl!("It has no documentation yet."), tokens.text_weak);
        }
    }
    // The drawing has the default of each input; without one, the list says only that there is one.
    let default = |slot: &Slot| match drawing {
        Some(Some(drawing)) => {
            let port = drawing.ports.iter().find(|port| port.input && !port.order && port.caption == slot.name)?;
            match &port.holds {
                Holds::Default(default) => Some(Some(default.to_string())),
                _ => None,
            }
        }
        Some(None) if !slot.required && !slot.variadic => Some(None),
        _ => None,
    };
    let typed = &callable.typed;
    variables(ui, typed.inputs.iter().chain(&typed.outputs).chain(&typed.fields), &tokens);
    for (title, slots) in [(en!("Inputs"), &typed.inputs), (en!("Outputs"), &typed.outputs), (en!("Fields"), &typed.fields)] {
        if slots.is_empty() {
            continue;
        }
        part(ui, kit_i18n::text(title));
        for slot in slots {
            let marked = given.marked.is_some_and(|marked| marked.is(slot, title != "Outputs"));
            let place = terminal(ui, slot, if title == "Inputs" { default(slot) } else { None }, marked, &tokens);
            if marked && given.comes {
                // Clear of the fade at the edges.
                ui.scroll_to_rect(place.expand(8.0), None);
            }
        }
    }
    if !typed.variants.is_empty() {
        part(ui, tl!("Variants"));
        for variant in &typed.variants {
            let values: Vec<&str> = variant.values.iter().map(|value| value.ty.as_str()).collect();
            let values = if values.is_empty() { String::new() } else { format!("({})", values.join(", ")) };
            ui.label(RichText::new(format!("{}{values}", variant.name)).monospace());
        }
    }
    if let Some(is) = &typed.is {
        part(ui, tl!("Another name of"));
        ui.label(RichText::new(&is.ty).monospace());
    }
    if typed.truncated {
        prose::show(ui, tl!("The rest is left out: its file has them all."), tokens.text_weak);
    }
    link(ui, page_of(callable)?)
}

/// The title of a part of the help.
fn part(ui: &mut egui::Ui, title: &str) {
    ui.add_space(6.0);
    ui.label(RichText::new(title).strong());
}

/// What each type variable of these terminals stands for, once each: `T` of `core.and`, which only the signature says otherwise.
fn variables<'a>(ui: &mut egui::Ui, slots: impl Iterator<Item = &'a Slot>, tokens: &Tokens) {
    let mut said: Vec<&str> = Vec::new();
    for slot in slots {
        let mut fit = slot.fit.as_ref();
        while let Some(SlotFit::Array { array, .. }) = fit {
            fit = Some(array);
        }
        let Some(SlotFit::Variable { variable, bound }) = fit else { continue };
        if said.contains(&variable.as_str()) {
            continue;
        }
        said.push(variable);
        let says = match bound.as_deref().and_then(Bound::from_name) {
            None => tf!("`{variable}` stands for any type. Each call has its own.", variable),
            // `described` leaves out the duration, which counts as a number of seconds (spec 3.5).
            Some(Bound::Number) => {
                tf!(
                    "`{variable}` stands for a type: any number, or a `duration` (a length of time, such as `500 ms`). Each call has its own.",
                    variable
                )
            }
            Some(bound) => tf!("`{variable}` stands for a type: {kind}. Each call has its own.", variable, kind = kit_i18n::text(bound.described())),
        };
        prose::show(ui, &says, tokens.text_weak);
    }
}

/// An input, an output or a field: its name, its type and its default, then its description; on a ground of its own, its name stronger,
/// when it is `marked`. `default`: its value as drawn, or none for an input that is only optional. Gives its place.
fn terminal(ui: &mut egui::Ui, slot: &Slot, default: Option<Option<String>>, marked: bool, tokens: &Tokens) -> egui::Rect {
    let mut ty = slot.ty.clone();
    if slot.variadic {
        ty.push_str("...");
    }
    match default {
        Some(Some(default)) => ty.push_str(&format!(" = {default}")),
        Some(None) => ty = tf!("{ty}, optional", ty),
        None => {}
    }
    ui.add_space(2.0);
    // A line as high as its text, so that the description is beside what it describes.
    ui.spacing_mut().interact_size.y = 0.0;
    // Drawn before the texts, once their place is known.
    let ground = ui.painter().add(egui::Shape::Noop);
    let place = ui.scope(|ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let name = RichText::new(&slot.name).monospace();
            let said = ui.label(if marked { name.strong() } else { name });
            if marked {
                said.widget_info(|| egui::WidgetInfo::selected(egui::Role::Label, true, true, &slot.name));
            }
            ui.label(RichText::new(ty).monospace().color(tokens.text_weak));
        });
        if !slot.doc.is_empty() {
            prose::show(ui, &slot.doc, tokens.text_weak);
        }
    });
    let place = place.response.rect.with_max_x(ui.max_rect().right()).expand2(egui::vec2(4.0, 2.0));
    if marked {
        ui.painter().set(ground, egui::Shape::rect_filled(place, 3.0, tokens.accent_soft));
    }
    place
}

/// The block of `call` with a wire and a name at each terminal, on the ground of the canvas; the room of a small one until its drawing
/// comes, and nothing for a call that gives no block.
fn block(ui: &mut egui::Ui, call: &str, drawing: Option<Option<&Drawing>>, given: &Given<'_>) {
    let theme = given.theme;
    if drawing == Some(None) {
        return;
    }
    let tokens = Tokens::of(ui.ctx());
    let stroke = egui::Stroke::new(1.0, tokens.border);
    Frame::new().fill(theme.color("canvas.fill")).stroke(stroke).corner_radius(RADIUS).inner_margin(egui::Margin::symmetric(4, 8)).show(ui, |ui| {
        let width = ui.available_width();
        let named = drawing.flatten().and_then(|drawing| NamedCall::new(ui.ctx(), theme, drawing, width));
        let size = named.as_ref().map_or(egui::vec2(width, 64.0), NamedCall::size);
        let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
        let what = if named.is_some() { tf!("The block of {call}", call) } else { tf!("The block of {call} is coming", call) };
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, &what));
        if let Some(named) = named.filter(|_| ui.is_rect_visible(rect)) {
            let marked = given.marked.map(|marked| (marked.terminal, marked.input));
            named.paint(ui.painter(), theme, rect.min, marked, tokens.accent_soft);
        }
    });
    ui.add_space(2.0);
}

/// The link to the page on the same subject, at the end of a help.
fn link(ui: &mut egui::Ui, address: String) -> Option<Asked> {
    ui.add_space(6.0);
    prose::link(ui, tl!("Read more on GitHub"), &address).then_some(Asked::Link(address))
}

/// The pages of the shipped libraries: each its own, or the section of the spec that gives its signatures.
const PAGES: &[(&str, &str)] = &[
    ("core", "docs/language-spec-v0.md#a1-core"),
    ("array", "docs/language-spec-v0.md#a2-array-string-time-errors-ui-bytes"),
    ("string", "docs/language-spec-v0.md#a2-array-string-time-errors-ui-bytes"),
    ("time", "docs/language-spec-v0.md#a2-array-string-time-errors-ui-bytes"),
    ("errors", "docs/language-spec-v0.md#a2-array-string-time-errors-ui-bytes"),
    ("ui", "docs/language-spec-v0.md#a2-array-string-time-errors-ui-bytes"),
    ("bytes", "docs/language-spec-v0.md#a2-array-string-time-errors-ui-bytes"),
    ("scpi", "docs/language-spec-v0.md#a3-visa-and-scpi"),
    ("queue", "docs/language-spec-v0.md#a5-queue-and-notifier"),
    ("notifier", "docs/language-spec-v0.md#a5-queue-and-notifier"),
    ("console", "libs/console/README.md"),
    ("csv", "libs/csv/README.md"),
    ("file", "libs/file/README.md"),
    ("net", "libs/net/README.md"),
    ("serial", "libs/serial/README.md"),
    ("visa", "libs/visa/README.md"),
];

/// The page on a function of a shipped library: none for one of the project.
fn page_of(callable: &Callable) -> Option<String> {
    let (_, page) = PAGES.iter().find(|(library, _)| *library == callable.library && callable.shipped())?;
    Some(catalog::page(crate::VERSION, page))
}

/// The anchor that GitHub gives a heading: its letters in lower case, its spaces as `-`, and no other sign.
#[cfg(test)]
pub(crate) fn anchor(heading: &str) -> String {
    let kept = heading.trim_start_matches('#').trim().chars().filter(|c| c.is_alphanumeric() || " -_".contains(*c));
    kept.collect::<String>().to_lowercase().replace(' ', "-")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The page of a panel has one id in every language, though its title changes.
    #[cfg(debug_assertions)]
    #[test]
    fn the_id_of_a_page_does_not_follow_the_language() {
        let (topic, view, shown, callables) = (Topic::Panel(Pane::Problems), Published::default(), Shown::default(), Callables::default());
        kit_i18n::set_language(kit_i18n::Lang::PSEUDO);
        let said = Subject::of(Some(&topic), &view, &shown, &callables).about();
        let id = about_in_english(Some(&topic), &view, &shown, &callables);
        kit_i18n::set_language(kit_i18n::Lang::EN);
        assert_eq!((said.as_str(), id.as_str()), ("⟦Problems⟧", "Problems"));
    }

    /// Each page is a file of the repository, and each anchor one of its headings, which names the library.
    #[test]
    fn each_shipped_library_has_a_page_that_exists() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for (library, page) in PAGES {
            let (file, wanted) = page.split_once('#').map_or((*page, None), |(file, anchor)| (file, Some(anchor)));
            let text = std::fs::read_to_string(root.join(file)).unwrap_or_else(|error| panic!("{file}: {error}"));
            if let Some(wanted) = wanted {
                let heading = text.lines().find(|line| line.starts_with('#') && anchor(line) == wanted);
                assert!(heading.is_some_and(|heading| heading.contains(&format!("`{library}`"))), "{library}: {page}");
            }
        }
        for entry in std::fs::read_dir(root.join("libs")).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if path.join("labcraft.toml").exists() {
                assert!(PAGES.iter().any(|(library, _)| *library == name), "`{name}` has no page in `PAGES`");
            }
        }
    }
}
