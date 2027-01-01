//! The inspector as a list of fields (ide.md 4 and 11): the name of what is selected and what it is, then sections of named
//! values that fold. A field that edits gives back what the user chose ([`Answer`]), and the host calls the command of the
//! same gesture (ide.md 4): an integer or a text typed (Enter or leaving the field), a choice, a button.
//!
//! Every row has the height of a line of a list, and every section the same column of names. Nothing is wider than the
//! panel: what is too long is cut, its whole text on hover, and only a code in its box and a text wrap.

use std::collections::BTreeSet;
use std::sync::Arc;

use egui::{Align, Color32, Id, Layout, Rect, Response, RichText, Role, Sense, Stroke, StrokeKind, TextStyle, UiBuilder, Vec2, WidgetInfo};

use crate::behind::Behind;
use crate::lines;
use crate::theme::Tokens;

/// A named value.
#[derive(Clone, Debug)]
pub struct Field {
    /// In the column of names; for a field that takes the whole width, nothing, or the name that only a reader of the screen
    /// gets.
    pub label: String,
    pub shows: Shows,
    /// What a paste in its text writes instead, when it is not what the clipboard holds ([`Field::pasting`]).
    pub pasting: Option<Pasting>,
}

/// From the text of the clipboard, and that of the field before the place where it goes, the text to paste; `None` to paste
/// it as it is.
pub type Pasting = fn(&str, &str) -> Option<String>;

/// An integer that the user types.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Integer {
    pub key: String,
    /// Before the value, in its field: `X`.
    pub mark: String,
    pub value: i64,
}

/// A text under a name: weak, or in the colour of an error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub text: String,
    pub wrong: bool,
}

/// What a field shows. One that edits has a `key`, which names it in the [`Answer`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shows {
    Value(String),
    /// In the monospace face.
    Code(String),
    /// Code shown whole, in a box under its name.
    Boxed(String),
    /// Under the name, which has the whole width, what is said of it: a text each, whole.
    Noted(Vec<Note>),
    /// Code, whose click opens a list of the host.
    Opens {
        key: String,
        value: String,
    },
    /// Integers, typed, that share the row.
    Integers(Vec<Integer>),
    /// One of a few choices, the one in force by its place, or none: two side by side, more in a list that opens.
    Choice {
        key: String,
        options: Vec<String>,
        chosen: Option<usize>,
    },
    /// A button, its text; `danger`, in the colour of what removes.
    Button {
        key: String,
        text: String,
        danger: bool,
    },
    /// A text typed on one line, with a hint shown while it is empty.
    Text {
        key: String,
        value: String,
        hint: String,
    },
    /// A text typed on several lines (Ctrl+Enter writes it), over the whole width.
    Lines {
        key: String,
        value: String,
        hint: String,
    },
}

/// What the user did to a field that edits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    Integer { key: String, value: i64 },
    Choice { key: String, chosen: usize },
    Pressed { key: String },
    Text { key: String, value: String },
}

impl Field {
    fn of(label: impl Into<String>, shows: Shows) -> Field {
        Field { label: label.into(), shows, pasting: None }
    }

    pub fn new(label: impl Into<String>, value: impl Into<String>) -> Field {
        Field::of(label, Shows::Value(value.into()))
    }

    /// A type, a file, a function: a name of the text of the program.
    pub fn code(label: impl Into<String>, value: impl Into<String>) -> Field {
        Field::of(label, Shows::Code(value.into()))
    }

    /// Code to read whole, a signature.
    pub fn boxed(label: impl Into<String>, value: impl Into<String>) -> Field {
        Field::of(label, Shows::Boxed(value.into()))
    }

    /// A name over the whole width, and under it what is said of it.
    pub fn noted(label: impl Into<String>, notes: Vec<Note>) -> Field {
        Field::of(label, Shows::Noted(notes))
    }

    /// An integer that the user types.
    pub fn integer(label: impl Into<String>, key: impl Into<String>, value: i64) -> Field {
        Field::integers(label, [("", key.into(), value)])
    }

    /// Integers that share a row, each with its mark, its key and its value.
    pub fn integers<K: Into<String>>(label: impl Into<String>, integers: impl IntoIterator<Item = (&'static str, K, i64)>) -> Field {
        let integers = integers.into_iter().map(|(mark, key, value)| Integer { key: key.into(), mark: mark.to_owned(), value });
        Field::of(label, Shows::Integers(integers.collect()))
    }

    /// A choice among `options`, `chosen` the one in force, if one is.
    pub fn choice(label: impl Into<String>, key: impl Into<String>, options: &[&str], chosen: Option<usize>) -> Field {
        let options = options.iter().map(|option| (*option).to_owned()).collect();
        Field::of(label, Shows::Choice { key: key.into(), options, chosen })
    }

    /// A text that the user types on one line; `hint` shows while it is empty.
    pub fn text(label: impl Into<String>, key: impl Into<String>, value: impl Into<String>, hint: impl Into<String>) -> Field {
        Field::of(label, Shows::Text { key: key.into(), value: value.into(), hint: hint.into() })
    }

    /// A text of several lines, a documentation, over the whole width: `label` is only for a reader of the screen.
    pub fn text_lines(label: impl Into<String>, key: impl Into<String>, value: impl Into<String>, hint: impl Into<String>) -> Field {
        Field::of(label, Shows::Lines { key: key.into(), value: value.into(), hint: hint.into() })
    }

    /// This field, of a text, where a paste writes what `pasting` makes of it.
    #[must_use]
    pub fn pasting(self, pasting: Pasting) -> Field {
        Field { pasting: Some(pasting), ..self }
    }

    /// A button.
    pub fn button(label: impl Into<String>, key: impl Into<String>, text: impl Into<String>) -> Field {
        Field::of(label, Shows::Button { key: key.into(), text: text.into(), danger: false })
    }

    /// A button that removes what is selected, over the whole width.
    pub fn danger(key: impl Into<String>, text: impl Into<String>) -> Field {
        Field::of("", Shows::Button { key: key.into(), text: text.into(), danger: true })
    }

    /// A type, whose click opens a list of the host.
    pub fn opens(label: impl Into<String>, key: impl Into<String>, value: impl Into<String>) -> Field {
        Field::of(label, Shows::Opens { key: key.into(), value: value.into() })
    }
}

/// A part of what the inspector shows.
#[derive(Clone, Debug, Default)]
pub struct Section {
    /// Its title folds it; a section with none is always open.
    pub title: Option<String>,
    pub fields: Vec<Field>,
    /// Text under the fields: a documentation.
    pub text: Option<String>,
}

impl Section {
    /// The first section, or the last: with no title.
    pub fn plain(fields: Vec<Field>) -> Section {
        Section { title: None, fields, text: None }
    }

    pub fn titled(title: impl Into<String>, fields: Vec<Field>) -> Section {
        Section { title: Some(title.into()), fields, text: None }
    }
}

/// The panel of the inspector, whatever is selected.
#[derive(Debug)]
pub struct Page<'a> {
    /// Whether the fields edit. The sections fold either way.
    pub enabled: bool,
    /// The titles of the sections folded, whatever is selected.
    pub folded: &'a mut BTreeSet<String>,
}

/// The column of names, with the room after it; less in a panel too narrow for it, and none in one that has room only for the
/// fields.
const NAMES: f32 = 84.0;
const NAMES_PART: f32 = 0.4;
const LEAST_WITH_NAMES: f32 = 72.0;
/// Between two rows, and between the name of a row and its value.
const GAP: f32 = 4.0;
/// Between the edge of a field and its text.
const INSET: f32 = 7.0;
/// Around the line above a section.
const AROUND_LINE: f32 = 4.0;
/// The room of the chevron of a title, and that of a field that opens a list.
const CHEVRON: f32 = 16.0;
/// Two integers narrower than this take a row each.
const LEAST_INTEGER: f32 = 48.0;
/// A room narrower than this shows no text.
const LEAST_TEXT: f32 = 16.0;
/// The options of a choice shown side by side; more are in a list, which keeps the panel narrow.
const SIDE_BY_SIDE: usize = 2;

impl Page<'_> {
    /// Shows the inspector: the `name` of what is selected and `what` it is, then each section; what the user did to a field
    /// that edits. Two answers come in one frame when a click on a field leaves another, where a text was typed.
    pub fn show(&mut self, ui: &mut egui::Ui, (name, what): (&str, &str), sections: &[Section]) -> Vec<Answer> {
        let id = ui.make_persistent_id("kit-shell-inspector");
        let mut answers = Vec::new();
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(0.0, GAP);
            header(ui, name, what);
            for (at, section) in sections.iter().enumerate() {
                if at > 0 || section.title.is_some() {
                    ui.add(egui::Separator::default().horizontal().spacing(2.0 * AROUND_LINE + 1.0));
                }
                if let Some(title) = &section.title {
                    let folded = self.folded.contains(title);
                    if fold(ui, id.with(("section", title)), title, !folded).clicked() && !self.folded.remove(title) {
                        self.folded.insert(title.clone());
                    }
                    if folded {
                        continue;
                    }
                }
                ui.add_enabled_ui(self.enabled, |ui| {
                    for field in &section.fields {
                        answers.extend(show_field(ui, id, field));
                    }
                    if let Some(text) = &section.text {
                        ui.add(egui::Label::new(text.as_str()).wrap());
                    }
                });
            }
        });
        answers
    }
}

/// A row over the whole width.
fn row(ui: &mut egui::Ui) -> Rect {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), lines::HEIGHT), Sense::hover());
    rect
}

/// What is drawn in `rect`, from its left, in the middle of its height.
fn within(ui: &mut egui::Ui, rect: Rect) -> egui::Ui {
    ui.new_child(UiBuilder::new().max_rect(rect).layout(Layout::left_to_right(Align::Center)))
}

/// `text` on one line of `rect`, cut where it ends, whole on hover when it is cut. A room too narrow for one letter has none.
fn cut(ui: &mut egui::Ui, rect: Rect, text: RichText) {
    if rect.width() < LEAST_TEXT {
        return;
    }
    let galley = egui::WidgetText::from(text).into_galley(ui, Some(egui::TextWrapMode::Truncate), rect.width(), TextStyle::Body);
    let response = within(ui, rect).add(egui::Label::new(Arc::clone(&galley)).show_tooltip_when_elided(false));
    whole_on_hover(response, !galley.elided, galley.text());
}

fn width_of(ui: &egui::Ui, text: RichText) -> f32 {
    egui::WidgetText::from(text).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, TextStyle::Body).size().x
}

/// The whole text on hover, in a panel whose fields do not edit too.
fn whole_on_hover(response: Response, fits: bool, whole: &str) -> Response {
    if fits { response } else { response.on_hover_text(whole).on_disabled_hover_text(whole) }
}

/// What is selected on the left, what it is on the right: when both do not fit, the name has at least half of the row.
fn header(ui: &mut egui::Ui, name: &str, what: &str) {
    let rect = row(ui);
    let weak = RichText::new(what).weak();
    let strong = RichText::new(name).strong();
    let room = rect.width() - INSET;
    let left_by_name = room - width_of(ui, strong.clone()).ceil();
    let taken = width_of(ui, weak.clone()).ceil().min(left_by_name.max(room / 2.0));
    let (left, right) = rect.split_left_right_at_x(rect.right() - taken);
    cut(ui, left.with_max_x(left.right() - INSET), strong);
    cut(ui, right, weak);
}

/// The title of a section, given in English and shown in the language of the window: a click folds it, or opens it again.
fn fold(ui: &mut egui::Ui, id: Id, title: &str, open: bool) -> Response {
    let title = kit_i18n::text(title);
    let rect = row(ui);
    let tokens = Tokens::of(ui.ctx());
    let response = ui.interact(rect, id, Sense::click());
    lines::ground(ui.painter(), rect, (false, response.hovered(), response.has_focus()), &tokens);
    lines::chevron(ui.painter(), egui::pos2(rect.left() + CHEVRON / 2.0, rect.center().y), open, tokens.text_weak);
    paint_text(ui, rect.with_min_x(rect.left() + CHEVRON + GAP), RichText::new(title).strong(), Align::Min, tokens.text);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, title));
    ui.ctx().accesskit_node_builder(id, |node| node.set_expanded(open));
    response
}

/// Paints `text` on one line of `rect`, cut where it ends: whether it fits.
fn paint_text(ui: &egui::Ui, rect: Rect, text: RichText, align: Align, colour: Color32) -> bool {
    let galley = egui::WidgetText::from(text.color(colour)).into_galley(ui, Some(egui::TextWrapMode::Truncate), rect.width(), TextStyle::Body);
    let left = if align == Align::Center { rect.center().x - galley.size().x / 2.0 } else { rect.left() };
    let fits = !galley.elided;
    ui.painter().galley(egui::pos2(left, rect.center().y - galley.size().y / 2.0), galley, colour);
    fits
}

/// The text of a value, in the face of a code or of the panel.
fn faced(text: &str, code: bool) -> RichText {
    if code { RichText::new(text).monospace() } else { RichText::new(text) }
}

/// The name of the field `id` for a reader of the screen.
fn named(ui: &egui::Ui, id: Id, name: &str) {
    ui.ctx().accesskit_node_builder(id, |node| node.set_label(name));
}

/// Changes the texts pasted in this frame as `pasting` says, before the field `id` of `value`, which has the keyboard, takes
/// them. One undo gives back the text before such a paste: egui keeps what was typed less than a second before it in the
/// same step.
fn paste(ui: &egui::Ui, id: Id, value: &str, pasting: Pasting) {
    if !ui.input(|input| input.events.iter().any(|event| matches!(event, egui::Event::Paste(_)))) {
        return;
    }
    let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), id) else { return };
    let held = ui.data(|data| data.get_temp::<Typed>(id)).map_or_else(|| value.to_owned(), |typed| typed.text);
    let range = state.cursor.char_range().unwrap_or_default();
    let before: String = held.chars().take(range.primary.index.0.min(range.secondary.index.0)).collect();
    let changed = ui.input_mut(|input| {
        let mut any = false;
        for event in &mut input.events {
            if let egui::Event::Paste(text) = event
                && let Some(changed) = pasting(text, &before)
            {
                *text = changed;
                any = true;
            }
        }
        any
    });
    if changed {
        let mut undoer = state.undoer();
        undoer.add_undo(&(range, held));
        state.set_undoer(undoer);
        state.store(ui.ctx(), id);
    }
}

/// A field, its rows; what the user did to it.
fn show_field(ui: &mut egui::Ui, id: Id, field: &Field) -> Option<Answer> {
    let label = field.label.as_str();
    if let (Some(pasting), Shows::Text { key, value, .. } | Shows::Lines { key, value, .. }) = (field.pasting, &field.shows)
        && ui.memory(|memory| memory.has_focus(id.with(("text", key))))
    {
        paste(ui, id.with(("text", key)), value, pasting);
    }
    match &field.shows {
        Shows::Boxed(value) => {
            let name = row(ui);
            cut(ui, name, RichText::new(label).weak());
            boxed(ui, value);
            None
        }
        Shows::Noted(notes) => {
            let name = row(ui);
            cut(ui, name, RichText::new(label));
            let (weak, wrong) = (Tokens::of(ui.ctx()).text_weak, Tokens::of(ui.ctx()).danger);
            for note in notes {
                ui.add(egui::Label::new(RichText::new(&note.text).color(if note.wrong { wrong } else { weak })).wrap());
            }
            None
        }
        Shows::Lines { key, value, hint } => {
            let id = id.with(("text", key));
            let answer = text(ui, id, (key, value, true), hint);
            named(ui, id, label);
            answer
        }
        shows => {
            let rect = value_of_row(ui, label);
            show_value(ui, id, rect, (label, shows))
        }
    }
}

/// A row, with `label` in the column of names: the room of its value, the whole row with no name, or in a panel that has
/// room only for the fields.
fn value_of_row(ui: &mut egui::Ui, label: &str) -> Rect {
    let rect = row(ui);
    if label.is_empty() || rect.width() < LEAST_WITH_NAMES {
        return rect;
    }
    let (name, value) = rect.split_left_right_at_x(rect.left() + NAMES.min(rect.width() * NAMES_PART));
    cut(ui, name.with_max_x(name.right() - GAP), RichText::new(label).weak());
    value
}

/// What the field `label` shows on one row, in `rect`.
fn show_value(ui: &mut egui::Ui, id: Id, rect: Rect, (label, shows): (&str, &Shows)) -> Option<Answer> {
    match shows {
        Shows::Value(value) => {
            cut(ui, rect, faced(value, false));
            None
        }
        Shows::Code(value) | Shows::Boxed(value) => {
            cut(ui, rect, faced(value, true));
            None
        }
        // Shown by [`show_field`], on rows of its own.
        Shows::Noted(_) => None,
        Shows::Integers(integers) => show_integers(ui, id, rect, (label, integers)),
        Shows::Choice { key, options, chosen } => {
            let id = id.with(("choice", key));
            let chosen = if options.len() > SIDE_BY_SIDE {
                let taken = list(ui, id, rect, options, *chosen);
                named(ui, id, label);
                taken
            } else {
                side_by_side(ui, id, rect, options, *chosen)
            };
            chosen.map(|chosen| Answer::Choice { key: key.clone(), chosen })
        }
        Shows::Button { key, text, danger } => {
            let response = ui.interact(rect, id.with(("button", key)), Sense::click());
            let visuals = *ui.style().interact(&response);
            ui.painter().rect(rect, visuals.corner_radius, visuals.weak_bg_fill, visuals.bg_stroke, StrokeKind::Inside);
            let colour = if *danger { Tokens::of(ui.ctx()).danger } else { visuals.text_color() };
            let fits = paint_text(ui, rect.shrink2(Vec2::new(INSET, 0.0)), RichText::new(text), Align::Center, colour);
            response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), text));
            whole_on_hover(response, fits, text).clicked().then(|| Answer::Pressed { key: key.clone() })
        }
        Shows::Opens { key, value } => {
            let response = opens(ui, id.with(("opens", key)), rect, value, true);
            // Several in one section can have the same value.
            response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), format!("{label}: {value}")));
            response.clicked().then(|| Answer::Pressed { key: key.clone() })
        }
        Shows::Text { key, value, hint } | Shows::Lines { key, value, hint } => {
            let id = id.with(("text", key));
            let answer = text(&mut within(ui, rect), id, (key, value, false), hint);
            named(ui, id, label);
            answer
        }
    }
}

/// Code shown whole, wrapped in a box.
fn boxed(ui: &mut egui::Ui, code: &str) {
    egui::Frame::new()
        .fill(ui.visuals().extreme_bg_color)
        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
        .corner_radius(ui.visuals().widgets.noninteractive.corner_radius)
        .inner_margin(egui::Margin::symmetric(INSET as i8, 5))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(egui::Label::new(RichText::new(code).monospace()).wrap());
        });
}

/// A field that opens a list: its value, cut, and a chevron at its end.
fn opens(ui: &mut egui::Ui, id: Id, rect: Rect, value: &str, code: bool) -> Response {
    let response = ui.interact(rect, id, Sense::click());
    let visuals = *ui.style().interact(&response);
    ui.painter().rect(rect, visuals.corner_radius, ui.visuals().extreme_bg_color, visuals.bg_stroke, StrokeKind::Inside);
    lines::chevron(ui.painter(), egui::pos2(rect.right() - CHEVRON / 2.0 - 2.0, rect.center().y), true, Tokens::of(ui.ctx()).text_weak);
    let room = Rect::from_min_max(rect.min + Vec2::new(INSET, 0.0), rect.max - Vec2::new(CHEVRON + 2.0, 0.0));
    let fits = paint_text(ui, room, faced(value, code), Align::Min, visuals.text_color());
    whole_on_hover(response, fits, value)
}

/// A choice in a list that opens, in the box of [`opens`], which a `ComboBox` does not draw; the one that the user took, if it
/// is another.
fn list(ui: &mut egui::Ui, id: Id, rect: Rect, options: &[String], chosen: Option<usize>) -> Option<usize> {
    let shown = chosen.and_then(|chosen| options.get(chosen)).map_or("", String::as_str);
    let response = opens(ui, id, rect, shown, false);
    response.widget_info(|| {
        let mut info = WidgetInfo::new(Role::ComboBox);
        info.enabled = ui.is_enabled();
        info.current_text_value = Some(shown.to_owned());
        info
    });
    let mut taken = None;
    egui::Popup::menu(&response).show(|ui| {
        // As wide as the field, with its own margins.
        ui.set_min_width(rect.width() - ui.spacing().menu_margin.sum().x);
        for (at, option) in options.iter().enumerate() {
            if ui.selectable_label(chosen == Some(at), option).clicked() {
                taken = Some(at);
            }
        }
    });
    taken.filter(|&at| chosen != Some(at))
}

/// A choice of a few options, side by side in one box; the one that the user took, if it is another.
fn side_by_side(ui: &mut egui::Ui, id: Id, rect: Rect, options: &[String], chosen: Option<usize>) -> Option<usize> {
    let tokens = Tokens::of(ui.ctx());
    let radius = ui.visuals().widgets.inactive.corner_radius;
    ui.painter().rect(rect, radius, tokens.sunken, Stroke::new(1.0, tokens.border), StrokeKind::Inside);
    let inside = rect.shrink(2.0);
    let width = inside.width() / options.len().max(1) as f32;
    // As wide as each other, but where that would cut a word that the box has the room for: then each has the room of its own, and
    // a part of the rest.
    let words: Vec<f32> = options.iter().map(|option| width_of(ui, RichText::new(option)).ceil() + 4.0).collect();
    let rest = (inside.width() - words.iter().sum::<f32>()) / options.len().max(1) as f32;
    let own = rest >= 0.0 && words.iter().any(|word| *word > width);
    let mut left = inside.left();
    let mut taken = None;
    for (at, (option, word)) in options.iter().zip(words).enumerate() {
        let part = Rect::from_min_size(egui::pos2(left, inside.top()), Vec2::new(if own { word + rest } else { width }, inside.height()));
        left = part.right();
        let response = ui.interact(part, id.with(at), Sense::click());
        let on = chosen == Some(at);
        lines::ground(ui.painter(), part, (on, response.hovered(), response.has_focus()), &tokens);
        let colour = if on { tokens.text } else { tokens.text_weak };
        let fits = paint_text(ui, part.shrink2(Vec2::new(2.0, 0.0)), RichText::new(option), Align::Center, colour);
        response.widget_info(|| WidgetInfo::selected(Role::Button, ui.is_enabled(), on, option));
        if whole_on_hover(response, fits, option).clicked() && !on {
            taken = Some(at);
        }
    }
    taken
}

/// Integers in the room of a value, side by side, or under each other when it is too narrow.
fn show_integers(ui: &mut egui::Ui, id: Id, room: Rect, (label, integers): (&str, &[Integer])) -> Option<Answer> {
    let count = integers.len().max(1) as f32;
    let width = (room.width() - (count - 1.0) * GAP) / count;
    let stacked = integers.len() > 1 && width < LEAST_INTEGER;
    let mut answer = None;
    let mut room = room;
    for (at, shown) in integers.iter().enumerate() {
        let rect = if stacked {
            if at > 0 {
                room = row(ui).with_min_x(room.left());
            }
            room
        } else {
            Rect::from_min_size(room.min + Vec2::new(at as f32 * (width + GAP), 0.0), Vec2::new(width, room.height()))
        };
        let id = id.with(("integer", &shown.key));
        answer = integer(&mut within(ui, rect), id, shown).or(answer);
        named(ui, id, format!("{label} {}", shown.mark).trim_end());
    }
    answer
}

/// The text being typed into a field, kept by egui while its edit goes on ([`Behind::goes_on`]).
#[derive(Clone)]
struct Typed {
    text: String,
    behind: Behind,
    /// The frame it was last drawn in: the text of a field that went away does not come back with the next field of its key.
    drawn: u64,
}

/// Where a field of the inspector says that it holds a text changed and not given yet, until the host takes it.
fn typing_id() -> Id {
    Id::unique("kit-shell-inspector-typing")
}

/// A field of the inspector held, since the last call, a text typed that differs from its value and that it has not
/// given yet: for a host that must know when the user is in the middle of an edit. The host calls it once in each
/// frame, after [`Page::show`], in whichever window the inspector was drawn.
pub fn take_typing(ctx: &egui::Context) -> bool {
    ctx.data_mut(|data| data.remove_temp::<bool>(typing_id())).unwrap_or(false)
}

/// The field holds a text that differs from its value: said for [`take_typing`].
fn typed(ui: &egui::Ui) {
    ui.data_mut(|data| data.insert_temp(typing_id(), true));
}

/// The text field `id`, made by `field`, that shows `value`, and the text it gives once Enter, Ctrl+Enter in a text of several
/// `lines`, or leaving the field ends its edit; none for Escape, nor for a text that `changed` says is the value.
fn text_edit(
    ui: &mut egui::Ui,
    (id, value, lines): (Id, &str, bool),
    changed: impl Fn(&str) -> bool,
    field: impl for<'t> FnOnce(&'t mut String) -> egui::TextEdit<'t>,
) -> (Response, Option<String>) {
    let frame = ui.ctx().cumulative_frame_nr();
    let kept = ui.data(|data| data.get_temp::<Typed>(id)).filter(|typed| typed.drawn + 1 >= frame);
    let (mut text, mut behind) = kept.map_or_else(|| (value.to_owned(), Behind::default()), |typed| (typed.text, typed.behind));
    let output = field(&mut text).id(id).show(ui);
    let left = behind.follow(ui, &output);
    let response = output.response.response;
    behind.take_value(ui, id, &mut text, value);
    let written = lines && response.has_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter) && input.modifiers.command);
    if behind.goes_on(ui, id) && !written {
        if changed(&text) {
            typed(ui);
        }
        ui.data_mut(|data| data.insert_temp(id, Typed { text, behind, drawn: frame }));
        return (response, None);
    }
    ui.data_mut(|data| data.remove::<Typed>(id));
    if written {
        response.surrender_focus();
    }
    let escaped = ui.input(|input| input.key_pressed(egui::Key::Escape));
    let given = ((left || written) && !escaped && changed(&text)).then_some(text);
    (response, given)
}

/// A field of one line of `size`, a row.
fn of_one_line(size: Vec2, text: &mut String) -> egui::TextEdit<'_> {
    let field = egui::TextEdit::singleline(text).margin(egui::Margin::symmetric(INSET as i8, 2));
    field.desired_width(size.x).min_size(Vec2::new(0.0, size.y)).align(egui::Align2::LEFT_CENTER)
}

/// An integer that the user types.
fn integer(ui: &mut egui::Ui, id: Id, shown: &Integer) -> Option<Answer> {
    let Integer { key, mark, value } = shown;
    let shown = value.to_string();
    let size = ui.max_rect().size();
    let marked = !mark.is_empty() && size.x >= LEAST_INTEGER;
    let changed = |text: &str| text.trim() != shown;
    let (_, given) = text_edit(ui, (id, &shown, false), changed, |text| {
        let field = of_one_line(size, text);
        if marked { field.prefix(RichText::new(mark).weak()) } else { field }
    });
    // What is no integer goes back to the value.
    let typed = given?.trim().parse::<i64>().ok().filter(|typed| typed != value)?;
    Some(Answer::Integer { key: key.clone(), value: typed })
}

/// A text that the user types, on one line or on several.
fn text(ui: &mut egui::Ui, id: Id, (key, value, lines): (&str, &str, bool), hint: &str) -> Option<Answer> {
    let size = ui.max_rect().size();
    let changed = |text: &str| text.trim_end() != value.trim_end();
    let (response, given) = text_edit(ui, (id, value, lines), changed, |text| {
        let field = if lines {
            egui::TextEdit::multiline(text).margin(egui::Margin::symmetric(INSET as i8, 4)).desired_rows(3).desired_width(f32::INFINITY)
        } else {
            of_one_line(size, text)
        };
        field.hint_text(hint)
    });
    if !lines && !response.has_focus() {
        let shown = if value.is_empty() { hint } else { value };
        let fits = width_of(ui, RichText::new(shown)) <= response.rect.width() - 2.0 * INSET;
        whole_on_hover(response, fits, shown);
    }
    Some(Answer::Text { key: key.to_owned(), value: given?.trim_end().to_owned() })
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT as _, Queryable as _};

    use super::*;

    /// What a test shows: the sections, and what the panel gave and holds.
    #[derive(Default)]
    struct State {
        sections: Vec<Section>,
        folded: BTreeSet<String>,
        disabled: bool,
        answers: Vec<Answer>,
    }

    const LONG: &str = "a_name_much_longer_than_the_panel_is_wide_and_than_any_of_its_columns";

    /// A section of each kind of field, each with a text too long for the panel.
    fn sections() -> Vec<Section> {
        vec![
            Section::plain(vec![
                Field::text("Name", "name", LONG, ""),
                Field::code(LONG, LONG),
                Field::opens("Type", "type", LONG),
                Field::boxed("Signature", format!("fn {LONG}(x: f64) -> (y: f64)")),
                Field::noted(LONG, vec![Note { text: LONG.to_owned(), wrong: false }, Note { text: format!("{LONG} is private"), wrong: true }]),
            ]),
            Section {
                title: Some("Documentation".to_owned()),
                fields: vec![Field::text_lines("Documentation", "doc", LONG, "")],
                text: Some(LONG.to_owned()),
            },
            Section::titled(
                "Placement",
                vec![
                    Field::choice("Position", "position", &["Automatic", "Fixed"], Some(0)),
                    Field::integers("Place", [("X", "x", -123_456), ("Y", "y", 56)]),
                    Field::choice("View", "view", &["Default", "Standard", "Compact"], Some(0)),
                    Field::button("Route", "arrange", LONG),
                ],
            ),
            Section::plain(vec![Field::danger("remove", format!("Remove {LONG}"))]),
        ]
    }

    fn harness(width: f32, state: State) -> Harness<'static, State> {
        let mut harness = Harness::builder().with_size(Vec2::new(width, 700.0)).allow_missing_glyphs().build_ui_state(
            |ui, state: &mut State| {
                let mut page = Page { enabled: !state.disabled, folded: &mut state.folded };
                state.answers.extend(page.show(ui, (LONG, "input of the function"), &state.sections));
            },
            state,
        );
        harness.run();
        harness
    }

    /// At the width of the panel, narrower, and at the least that egui gives a side panel, everything that the panel draws ends
    /// before its edge, and every row has the height of a line of a list.
    #[test]
    fn nothing_passes_the_edge_at_any_width() {
        for width in [280.0, 160.0, 96.0] {
            let harness = harness(width, State { sections: sections(), ..State::default() });
            let mut seen = 0;
            for node in harness.root().children_recursive() {
                // The text that a field scrolls is cut by the field.
                let role = node.accesskit_node().role();
                if role == egui::accesskit::Role::TextRun || node.accesskit_node().bounding_box().is_none() {
                    continue;
                }
                let rect = node.rect();
                assert!(rect.right() <= width + 0.5 && rect.left() >= -0.5, "{role:?} at {rect:?} in {width}");
                seen += 1;
            }
            assert!(seen > 20, "{seen} elements");
            for name in ["Automatic", "Placement"] {
                let height = harness.get_by_label(name).rect().height();
                assert!((20.0..=lines::HEIGHT).contains(&height), "`{name}` is {height} high");
            }
        }
    }

    /// Every section has the same column of names: the fields of two sections start at the same place, and end at the edge.
    #[test]
    fn the_sections_share_one_column() {
        let sections = vec![
            Section::plain(vec![Field::text("Name", "name", "a", "")]),
            Section::titled("Placement", vec![Field::integer("A longer name than the column", "y", 7)]),
        ];
        let harness = harness(280.0, State { sections, ..State::default() });
        let fields: Vec<Rect> = harness.query_all_by_role(egui::accesskit::Role::TextInput).map(|node| node.rect()).collect();
        let [first, second] = fields.as_slice() else { panic!("{} fields", fields.len()) };
        assert_eq!(first.x_range(), second.x_range());
        assert_eq!((first.height(), second.height()), (lines::HEIGHT, lines::HEIGHT));
    }

    /// A click on a title folds its section, for another thing selected too, and a click opens it again: also where the fields
    /// do not edit.
    #[test]
    fn a_section_folds_and_stays_folded() {
        for disabled in [false, true] {
            let mut harness = harness(280.0, State { sections: sections(), disabled, ..State::default() });
            assert!(harness.query_by_label("Automatic").is_some());
            harness.get_by_label("Placement").click();
            harness.run();
            assert!(harness.query_by_label("Automatic").is_none(), "folded");
            assert_eq!(harness.get_by_label("Placement").accesskit_node().data().is_expanded(), Some(false));
            harness.state_mut().sections = vec![Section::titled("Placement", vec![Field::new("Route", "Straight")])];
            harness.run();
            assert!(harness.query_by_label("Straight").is_none(), "folded for the next one too");
            harness.get_by_label("Placement").click();
            harness.run();
            assert!(harness.query_by_label("Straight").is_some(), "open again");
            assert!(harness.state().folded.is_empty() && harness.state().answers.is_empty());
        }
    }

    /// Two options are side by side, three in a list; a click on the one in force answers nothing, and with none in force each
    /// of them answers.
    #[test]
    fn a_choice_answers_with_the_option_taken() {
        let mut harness = harness(280.0, State { sections: sections(), ..State::default() });
        let choice = |key: &str, chosen| Answer::Choice { key: key.to_owned(), chosen };
        harness.get_by_label("Automatic").click();
        harness.run();
        assert_eq!(harness.state().answers, []);
        harness.get_by_label("Fixed").click();
        harness.run();
        assert_eq!(harness.state_mut().answers.split_off(0), [choice("position", 1)]);
        assert!(harness.query_by_label("Compact").is_none());
        harness.get_by_role(egui::accesskit::Role::ComboBox).click();
        harness.run();
        harness.get_by_label("Compact").click();
        harness.run();
        assert_eq!(harness.state_mut().answers.split_off(0), [choice("view", 2)]);
        harness.state_mut().sections = vec![Section::plain(vec![Field::choice("Position", "position", &["Automatic", "Fixed"], None)])];
        harness.run();
        harness.get_by_label("Automatic").click();
        harness.run();
        assert_eq!(harness.state().answers, [choice("position", 0)]);
    }
}

/// The fields that one types in, whose value another author changes.
#[cfg(test)]
mod typing_tests {
    use egui::accesskit::Role;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable as _;

    use super::*;

    struct State {
        field: Field,
        /// Every answer of the inspector, in order.
        answers: Vec<Answer>,
        /// What [`take_typing`] said in the last frame.
        typing: bool,
    }

    /// An inspector of `field` alone, which has the keyboard.
    fn entered(field: Field, role: Role) -> Harness<'static, State> {
        // egui is built without its fonts: the tests give it that of the window.
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::empty();
        let hack = egui::FontData::from_static(include_bytes!("../../../assets/fonts/Hack-Regular.ttf"));
        fonts.font_data.insert("Hack".to_owned(), hack.into());
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            fonts.families.insert(family, vec!["Hack".to_owned()]);
        }
        ctx.set_fonts(fonts);
        // The label beside a field is not its name for egui, whose check of the names would stop the test.
        let builder = Harness::builder().with_size(egui::vec2(400.0, 300.0)).with_context(ctx).with_accessibility_check(false);
        let mut harness = builder.build_ui_state(
            |ui, state: &mut State| {
                let section = Section { title: None, fields: vec![state.field.clone()], text: None };
                let mut page = Page { enabled: true, folded: &mut BTreeSet::new() };
                state.answers.extend(page.show(ui, ("Selection", ""), &[section]));
                state.typing = take_typing(ui.ctx());
            },
            State { field, answers: Vec::new(), typing: false },
        );
        harness.run_steps(3);
        harness.get_by_role(role).focus();
        harness.run_steps(2);
        assert!(harness.get_by_role(role).is_focused(), "CONTROL: the field has the keyboard");
        assert!(!harness.state().typing, "CONTROL: nothing is typed");
        harness
    }

    /// A click on the empty room under the field, in one frame: the field loses the keyboard in it.
    fn leave(harness: &mut Harness<'_, State>, role: Role) {
        let pos = egui::pos2(300.0, 280.0);
        let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        harness.input_mut().events.extend([egui::Event::PointerMoved(pos), button(true), button(false)]);
        harness.run_steps(1);
        assert!(!harness.get_by_role(role).is_focused(), "CONTROL: the field has lost the keyboard");
        harness.run_steps(3);
    }

    /// A field of each kind that one types in.
    struct Kind {
        role: Role,
        /// The field that shows this value.
        field: fn(&str) -> Field,
        before: &'static str,
        /// Its value once an agent changed it.
        after: &'static str,
        /// What is typed after `before`.
        typed: &'static str,
        answer: Answer,
    }

    fn kinds() -> [Kind; 3] {
        let text = |value: &str| Answer::Text { key: "key".to_owned(), value: value.to_owned() };
        [
            Kind {
                role: Role::TextInput,
                field: |value| Field::text("Label", "key", value, ""),
                before: "gain",
                after: "offset",
                typed: "s",
                answer: text("gains"),
            },
            Kind {
                role: Role::MultilineTextInput,
                field: |value| Field::text_lines("Label", "key", value, ""),
                before: "Doubles.",
                after: "Halves.\nRounds.",
                typed: " Twice.",
                answer: text("Doubles. Twice."),
            },
            Kind {
                role: Role::TextInput,
                field: |value| Field::integer("Label", "key", value.parse().unwrap()),
                before: "14",
                after: "20",
                typed: "4",
                answer: Answer::Integer { key: "key".to_owned(), value: 144 },
            },
        ]
    }

    /// A row that went wrong, by the kind of its field, which `before` tells: what the field shows, and the answers.
    fn wrong_row(before: &str, when: &str, shown: &Option<String>, answers: &[Answer]) -> String {
        format!("{before:?}, {when}: the field shows {shown:?}, the answers are {answers:?}")
    }

    /// Entered and left with nothing typed, a field whose value changed meanwhile shows the new one, says no text typed and
    /// answers nothing.
    #[test]
    fn a_field_left_untouched_follows_its_value_and_answers_nothing() {
        let mut wrong = Vec::new();
        for Kind { role, field, before, after, .. } in kinds() {
            let mut harness = entered(field(before), role);
            harness.state_mut().field = field(after);
            harness.run_steps(2);
            assert!(harness.get_by_role(role).is_focused(), "CONTROL: the field has the keyboard still");
            let (shown, typing) = (harness.get_by_role(role).value(), harness.state().typing);
            leave(&mut harness, role);
            let answers = &harness.state().answers;
            if shown.as_deref() != Some(after) || typing || !answers.is_empty() {
                wrong.push(wrong_row(before, &format!("changed while it is open, a text typed: {typing}"), &shown, answers));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// The value changes in the very frame in which the field loses the keyboard.
    #[test]
    fn a_field_left_untouched_as_its_value_changes_answers_nothing() {
        let mut wrong = Vec::new();
        for Kind { role, field, before, after, .. } in kinds() {
            let mut harness = entered(field(before), role);
            harness.state_mut().field = field(after);
            leave(&mut harness, role);
            let (shown, answers) = (harness.get_by_role(role).value(), &harness.state().answers);
            if shown.as_deref() != Some(after) || !answers.is_empty() {
                wrong.push(wrong_row(before, "changed as it is left", &shown, answers));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// What is typed stays when the value changes, before the field is left or as it is, and is the one answer.
    #[test]
    fn a_text_typed_is_answered_over_a_value_that_changed() {
        let mut wrong = Vec::new();
        for Kind { role, field, before, after, typed, answer } in kinds() {
            for (when, frames) in [("changed while it is open", 2), ("changed as it is left", 0)] {
                let mut harness = entered(field(before), role);
                harness.get_by_role(role).type_text(typed);
                harness.run_steps(2);
                assert!(harness.state().typing, "CONTROL: a text is typed");
                harness.state_mut().field = field(after);
                harness.run_steps(frames);
                let shown = harness.get_by_role(role).value();
                leave(&mut harness, role);
                let answers = &harness.state().answers;
                if shown != Some(format!("{before}{typed}")) || answers.as_slice() != std::slice::from_ref(&answer) {
                    wrong.push(wrong_row(before, when, &shown, answers));
                }
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// Another window has the focus for a while, as after Alt+Tab, with a text half typed: nobody pressed Enter nor clicked
    /// elsewhere, so the field keeps the text, as a field in place of the canvas does, and leaving it answers the text.
    #[test]
    fn a_text_half_typed_stays_while_another_window_has_the_focus() {
        let mut wrong = Vec::new();
        for Kind { role, field, before, typed, answer, .. } in kinds() {
            let mut harness = entered(field(before), role);
            harness.get_by_role(role).type_text(typed);
            harness.run_steps(2);
            let half = Some(format!("{before}{typed}"));
            assert!(harness.state().typing && harness.get_by_role(role).value() == half, "CONTROL: a text is typed");
            harness.input_mut().focused = false;
            harness.run_steps(2);
            let away = harness.get_by_role(role).value();
            harness.input_mut().focused = true;
            harness.run_steps(2);
            let back = harness.get_by_role(role).value();
            leave(&mut harness, role);
            let answers = &harness.state().answers;
            if away != half || back != half || *answers != [answer] {
                wrong.push(wrong_row(before, &format!("{away:?} while another window has the focus, then"), &back, answers));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }
}
