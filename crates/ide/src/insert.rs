//! Quick insertion (notation 2.6, 2.7): one list, opened where the work is by Space, a right-click on the empty canvas and
//! a wire dropped on it; one catalog with the panel `Palette`; and the commands that a choice makes, one step of undo. The
//! node and its wire come in one `commands.batch`, the wire naming the node by `$0` (commands.md 6.7; decision of the
//! owner, 2026-11-17). A structure is not placed here: it becomes the tool of two points ([`crate::structures`]).

use std::collections::BTreeSet;

use egui::{Align2, FontId, Key, Modifiers, Pos2, Rect, RichText, TextWrapMode, Vec2, WidgetText};
use labcraft_diagram::StructureKind;
use labcraft_editor::insertion::{Catalog, Entry, EntryKind, Row, SlotTy, Wanted, by_library, constant_type};
use labcraft_editor::{CTRL, Quick, Source, Theme};
use labcraft_types::FitKey;
use serde_json::{Map, Value, json};

use crate::structures;

/// The list of quick insertion, open on a function.
pub struct QuickList {
    pub function: String,
    pub file: String,
    pub quick: Quick,
    pub query: String,
    /// The line chosen with the arrows, among those that can be.
    chosen: usize,
    /// The structures that can be chosen: any from nothing; from a wire, those that take its value (notation 2.7).
    offered: Vec<StructureKind>,
    /// The one of them chosen with Left and Right, in the row of their buttons.
    button: Option<StructureKind>,
    /// The libraries unfolded, by their names.
    open: BTreeSet<String>,
    /// The canvas that had the keyboard, which gets it back when the list closes.
    pub canvas: Option<egui::Id>,
    focused: bool,
}

/// What a line inserts.
#[derive(Clone, Debug, PartialEq)]
pub enum Picked {
    /// A constant: typed text that reads as one, or a variant without values (`constant.add`).
    Constant(String),
    Entry(Entry),
    /// A structure: the tool of two points draws it (notation 2.7).
    Structure(StructureKind),
}

/// What the list says after a frame.
pub enum Closed {
    Open,
    Cancelled,
    Picked(Picked),
    /// "Paste", at the bottom of the list that a right-click opens.
    Paste,
}

/// The rows the list shows at most *(proposed)*: the search narrows them.
const SHOWN: usize = 200;
/// The functions inserted last that the list shows at rest (notation 2.7).
const RECENT: usize = 4;
/// The width of the list, the height of a row, of a title and of the buttons of the structures, in points *(proposed)*.
const WIDTH: f32 = 480.0;
const ROW: f32 = 22.0;
const TITLE: f32 = 20.0;
const BUTTONS: f32 = 30.0;
/// The room of the rows: at most this high, and at least ten rows under their titles and the buttons, when the window has
/// it on a side of the pointer (notation 2.7).
const MOST: f32 = 420.0;
const LEAST: f32 = 10.0 * ROW + BUTTONS + 2.0 * TITLE;
/// What stands around the rows: the search field, the foot, the margins.
const AROUND: f32 = 76.0;

/// One line of the list, in its order.
#[derive(Clone, Debug, PartialEq)]
enum Line {
    /// The title of what follows: nothing chooses it.
    Title(&'static str),
    /// The five structures, in one row of buttons.
    Structures,
    Row(Row),
    /// A library, with how many entries it has, unfolded or not.
    Library {
        name: String,
        count: usize,
        open: bool,
    },
    Paste,
}

/// Paints the block of an entry in a box.
pub type PaintBlock<'a> = dyn FnMut(&egui::Ui, &Entry, Rect) + 'a;

/// What the list is drawn with: the functions, what this user inserted last, the theme of the canvas, and what paints the
/// block of an entry in a box.
pub struct Shows<'a> {
    pub catalog: &'a Catalog,
    pub recent: &'a [String],
    pub theme: Theme,
    pub block: &'a mut PaintBlock<'a>,
}

impl QuickList {
    pub fn new(function: String, file: String, quick: Quick, canvas: Option<egui::Id>) -> QuickList {
        QuickList {
            function,
            file,
            quick,
            query: String::new(),
            chosen: 0,
            offered: Vec::new(),
            button: None,
            open: BTreeSet::new(),
            canvas,
            focused: false,
        }
    }

    /// The structures that the list offers, with what the catalog says now.
    fn structures_offered(&self, catalog: &Catalog) -> Vec<StructureKind> {
        let library = structures::library_of(&self.file);
        let offers = |kind: StructureKind| match &self.quick.source {
            Source::Nothing => true,
            Source::Terminal { wanted, .. } | Source::Node { wanted, .. } => structures::takes(kind, wanted, catalog, &library),
            // A node goes into a wire, not a structure.
            Source::Wire { .. } => false,
        };
        StructureKind::ALL.into_iter().filter(|&kind| offers(kind)).collect()
    }

    /// The rows for the search, in their order: for a wire to go into, only what goes into it.
    fn rows(&self, catalog: &Catalog, recent: &[String]) -> Vec<Row> {
        let mut rows = match &self.quick.source {
            Source::Nothing => catalog.rows_with(&self.query, None, recent, &self.offered),
            Source::Terminal { wanted, .. } | Source::Node { wanted, .. } => catalog.rows_with(&self.query, Some(wanted), recent, &self.offered),
            Source::Wire { wanted, .. } => catalog
                .rows(&self.query, None, recent)
                .into_iter()
                .filter(|row| match row {
                    Row::Entry(index) => catalog.entries.get(*index).is_some_and(|entry| catalog.goes_into(entry, wanted)),
                    Row::Typed(_) | Row::Structure(_) => false,
                })
                .collect(),
        };
        rows.truncate(SHOWN);
        rows
    }

    /// The lines of the list now: at rest, the structures, then from nothing the functions inserted last and the libraries,
    /// folded, or from a wire what takes it; once something is typed, the answers alone.
    fn lines(&self, catalog: &Catalog, recent: &[String]) -> Vec<Line> {
        let mut lines = Vec::new();
        if !self.query.trim().is_empty() {
            lines.extend(self.rows(catalog, recent).into_iter().map(Line::Row));
        } else {
            lines.extend([Line::Title("Structures"), Line::Structures]);
            if self.quick.source == Source::Nothing {
                let nodes = |index: &usize| catalog.entries.get(*index).is_some_and(|entry| entry.kind != EntryKind::Constant);
                let last: Vec<usize> = recent.iter().filter_map(|call| catalog.index_of(call)).filter(nodes).take(RECENT).collect();
                if !last.is_empty() {
                    lines.push(Line::Title("Recent"));
                    lines.extend(last.into_iter().map(|index| Line::Row(Row::Entry(index))));
                }
                lines.push(Line::Title("Functions"));
                for (library, mut entries) in by_library(catalog) {
                    entries.retain(nodes);
                    let open = self.open.contains(library);
                    if !entries.is_empty() {
                        lines.push(Line::Library { name: library.to_owned(), count: entries.len(), open });
                    }
                    if open {
                        lines.extend(entries.into_iter().take(SHOWN).map(|index| Line::Row(Row::Entry(index))));
                    }
                }
            } else {
                let rows = self.rows(catalog, recent);
                if !rows.is_empty() {
                    lines.push(Line::Title("Functions"));
                    lines.extend(rows.into_iter().map(Line::Row));
                }
            }
        }
        if self.quick.paste {
            lines.push(Line::Paste);
        }
        lines
    }

    /// The lines that the arrows go through, by their index: the structures only when one can be chosen.
    fn choosable(&self, lines: &[Line]) -> Vec<usize> {
        let can = |line: &Line| match line {
            Line::Title(_) => false,
            Line::Structures => !self.offered.is_empty(),
            Line::Row(_) | Line::Library { .. } | Line::Paste => true,
        };
        lines.iter().enumerate().filter(|(_, line)| can(line)).map(|(index, _)| index).collect()
    }

    /// What choosing a line does: what it inserts, or a library unfolded or folded.
    fn choose(&mut self, line: &Line, catalog: &Catalog) -> Closed {
        match line {
            Line::Title(_) => Closed::Open,
            Line::Structures => match self.button.filter(|kind| self.offered.contains(kind)) {
                Some(kind) => Closed::Picked(Picked::Structure(kind)),
                None => Closed::Open,
            },
            Line::Row(Row::Structure(kind)) => Closed::Picked(Picked::Structure(*kind)),
            Line::Row(Row::Typed(text)) => Closed::Picked(Picked::Constant(text.clone())),
            Line::Row(Row::Entry(index)) => match catalog.entries.get(*index) {
                Some(entry) if entry.kind == EntryKind::Constant => Closed::Picked(Picked::Constant(entry.call.clone())),
                Some(entry) => Closed::Picked(Picked::Entry(entry.clone())),
                None => Closed::Cancelled,
            },
            Line::Library { name, open, .. } => {
                self.fold(name, !open);
                Closed::Open
            }
            Line::Paste => Closed::Paste,
        }
    }

    fn fold(&mut self, library: &str, open: bool) {
        if open {
            self.open.insert(library.to_owned());
        } else {
            self.open.remove(library);
        }
    }

    /// Left and Right, at rest: along the buttons of the structures; on a library, folds and unfolds it, and on a function
    /// in it, Left folds it and chooses it.
    fn sideways(&mut self, forward: bool, lines: &[Line], at: Option<usize>) -> Option<usize> {
        match at.and_then(|at| lines.get(at)) {
            Some(Line::Structures) => {
                let last = self.offered.len().saturating_sub(1);
                let button = self.offered.iter().position(|&kind| self.button == Some(kind)).unwrap_or(0);
                let next = if !forward {
                    button.checked_sub(1).unwrap_or(last)
                } else if button < last {
                    button + 1
                } else {
                    0
                };
                self.button = self.offered.get(next).copied();
                at
            }
            Some(Line::Library { name, .. }) => {
                self.fold(name, forward);
                at
            }
            Some(Line::Row(_)) if !forward => {
                let before = lines.get(..at?)?.iter().rposition(|line| matches!(line, Line::Library { .. }))?;
                if let Some(Line::Library { name, .. }) = lines.get(before) {
                    self.fold(name, false);
                }
                Some(before)
            }
            _ => at,
        }
    }

    /// Draws the list at the pointer: a search field, then the lines. The arrows move in the list, Enter inserts, Escape or
    /// a click elsewhere closes it.
    pub fn show(&mut self, ctx: &egui::Context, shows: Shows<'_>) -> Closed {
        let Shows { catalog, recent, theme, block } = shows;
        let rest = self.query.trim().is_empty();
        let key = |key: Key| ctx.input_mut(|input| input.consume_key(Modifiers::NONE, key));
        let (down, up, enter, escape) = (key(Key::ArrowDown), key(Key::ArrowUp), key(Key::Enter), key(Key::Escape));
        // Once something is typed, Left and Right are those of the field.
        let (left, right) = if rest { (key(Key::ArrowLeft), key(Key::ArrowRight)) } else { (false, false) };
        if escape {
            return Closed::Cancelled;
        }
        self.offered = self.structures_offered(catalog);
        self.button = self.button.or(self.offered.first().copied());
        let mut lines = self.lines(catalog, recent);
        let mut choosable = self.choosable(&lines);
        if left || right {
            let at = choosable.get(self.chosen).copied();
            let now = self.sideways(right, &lines, at);
            lines = self.lines(catalog, recent);
            choosable = self.choosable(&lines);
            self.chosen = choosable.iter().position(|&line| Some(line) == now).unwrap_or(self.chosen);
        }
        let count = choosable.len();
        if down && count > 0 {
            self.chosen = (self.chosen + 1) % count;
        }
        if up && count > 0 {
            self.chosen = self.chosen.checked_sub(1).unwrap_or(count - 1);
        }
        self.chosen = self.chosen.min(count.saturating_sub(1));
        let at = choosable.get(self.chosen).copied();
        let moved = down || up || left || right;
        // Below the pointer when ten rows hold there, else above when there is more room.
        let window = ctx.content_rect();
        let screen = self.quick.screen;
        let (below, above) = (window.max.y - screen.y - AROUND, screen.y - window.min.y - AROUND);
        let upward = below < LEAST && above > below;
        let room = (if upward { above } else { below }).clamp(3.0 * ROW, MOST);
        let x = screen.x.min(window.max.x - WIDTH - 24.0).max(window.min.x);
        // Opened upward, it keeps its height, so that the search field does not move as the answers change.
        let corner = Pos2::new(x, if upward { screen.y - room - AROUND } else { screen.y });
        // The first frame still sees the click that opened the list, a right-click or the entry of a menu.
        let first = !self.focused;
        let mut clicked: Option<Line> = None;
        let mut search = None;
        let area = egui::Area::new(egui::Id::unique("labcraft-quick-insertion")).order(egui::Order::Foreground).fixed_pos(corner).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_width(WIDTH);
                let before = self.query.clone();
                let field = ui.add(egui::TextEdit::singleline(&mut self.query).hint_text(hint(&self.quick.source)).desired_width(f32::INFINITY));
                search = Some(field.id);
                if !self.focused {
                    field.request_focus();
                    self.focused = true;
                }
                if self.query != before {
                    self.chosen = 0;
                }
                let (listed, foot) = match lines.split_last() {
                    Some((Line::Paste, listed)) => (listed, true),
                    _ => (lines.as_slice(), false),
                };
                // `min_scrolled_height`: an area is drawn in the room it took at its last frame, where a list cut short by a
                // search would otherwise keep its few rows for good.
                let scroll = egui::ScrollArea::vertical().max_height(room).min_scrolled_height(room).auto_shrink([false, !upward]);
                scroll.show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for (index, line) in listed.iter().enumerate() {
                        let is_chosen = at == Some(index);
                        let response = self.line(ui, line, is_chosen, (catalog, theme, &mut *block));
                        if is_chosen && moved {
                            response.scroll_to_me(None);
                        }
                        if response.clicked() {
                            clicked = Some(line.clone());
                        }
                    }
                    if !listed.iter().any(|line| matches!(line, Line::Row(_) | Line::Library { .. })) {
                        ui.label(RichText::new(nothing(&self.quick.source)).weak());
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    if foot && paste_button(ui, at == Some(listed.len())).clicked() {
                        clicked = Some(Line::Paste);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new("Enter insert   Esc close").small().weak());
                    });
                });
            });
        });
        if let Some(line) = clicked.or_else(|| enter.then(|| at.and_then(|at| lines.get(at)).cloned()).flatten()) {
            let does = self.choose(&line, catalog);
            // A library that a click folds or unfolds becomes the line chosen, and the search field keeps the keyboard.
            if let (Closed::Open, Line::Library { name: folded, .. }) = (&does, &line) {
                let lines = self.lines(catalog, recent);
                let is_it = |&at: &usize| matches!(lines.get(at), Some(Line::Library { name, .. }) if name == folded);
                self.chosen = self.choosable(&lines).iter().position(is_it).unwrap_or(0);
                if let Some(field) = search {
                    ctx.memory_mut(|memory| memory.request_focus(field));
                }
            }
            return does;
        }
        let clicked_elsewhere = ctx.input(|input| input.pointer.any_click().then(|| input.pointer.interact_pos()).flatten());
        if !first && clicked_elsewhere.is_some_and(|at| !area.response.rect.contains(at)) {
            return Closed::Cancelled;
        }
        Closed::Open
    }

    /// One line of the list. The response of the structures is that of the button clicked.
    fn line(
        &mut self,
        ui: &mut egui::Ui,
        line: &Line,
        chosen: bool,
        (catalog, theme, block): (&Catalog, Theme, &mut PaintBlock<'_>),
    ) -> egui::Response {
        match line {
            Line::Title(title) => {
                let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), TITLE), egui::Sense::hover());
                let font = FontId::proportional(11.0);
                ui.painter().text(rect.left_bottom() + Vec2::new(4.0, -3.0), Align2::LEFT_BOTTOM, title, font, ui.visuals().weak_text_color());
                response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, *title));
                response
            }
            Line::Structures => self.buttons(ui, chosen, theme),
            Line::Library { name, count, open } => {
                let title = if name.is_empty() { "This project" } else { name };
                let (rect, response) = row(ui, chosen, title);
                let colour = ui.visuals().text_color();
                let centre = Pos2::new(rect.min.x + 14.0, rect.center().y);
                let arrow = if *open { [(-4.0, -2.0), (0.0, 2.5), (4.0, -2.0)] } else { [(-2.0, -4.0), (2.5, 0.0), (-2.0, 4.0)] };
                let arrow = arrow.into_iter().map(|(x, y)| centre + Vec2::new(x, y)).collect();
                ui.painter().add(egui::Shape::line(arrow, egui::Stroke::new(1.2, ui.visuals().weak_text_color())));
                ui.painter().text(Pos2::new(rect.min.x + 30.0, rect.center().y), Align2::LEFT_CENTER, title, FontId::monospace(13.0), colour);
                let font = FontId::proportional(11.0);
                let right = Pos2::new(rect.max.x - 8.0, rect.center().y);
                ui.painter().text(right, Align2::RIGHT_CENTER, count.to_string(), font, ui.visuals().weak_text_color());
                response
            }
            Line::Row(found) => {
                let entry = match found {
                    Row::Entry(index) => catalog.entries.get(*index),
                    Row::Typed(_) | Row::Structure(_) => None,
                };
                let title = match found {
                    Row::Typed(text) => format!("constant {text}"),
                    Row::Structure(kind) => kind.keyword().to_owned(),
                    Row::Entry(_) => entry.map(|entry| entry.call.clone()).unwrap_or_default(),
                };
                let (rect, response) = row(ui, chosen, &title);
                if !ui.is_rect_visible(rect) {
                    return response;
                }
                let icon = Rect::from_center_size(Pos2::new(rect.min.x + 18.0, rect.center().y), Vec2::new(24.0, ROW - 4.0));
                let library = match (found, entry) {
                    (Row::Structure(kind), _) => {
                        labcraft_editor::paint_structure_mark(ui.painter(), theme, *kind, icon.center(), 13.0, 1.0);
                        "structure"
                    }
                    (_, Some(entry)) => {
                        block(ui, entry, icon);
                        if entry.library.is_empty() { "this project" } else { entry.library.as_str() }
                    }
                    _ => "",
                };
                let weak = ui.visuals().weak_text_color();
                let right =
                    ui.painter().text(Pos2::new(rect.max.x - 8.0, rect.center().y), Align2::RIGHT_CENTER, library, FontId::proportional(11.0), weak);
                let mut x = rect.min.x + 36.0;
                let names = entry.map(names_alone).unwrap_or_default();
                for (text, size, colour) in [(title, 13.0, ui.visuals().text_color()), (names, 11.5, weak)] {
                    let room = right.min.x - 8.0 - x;
                    if text.is_empty() || room <= 0.0 {
                        continue;
                    }
                    let text = WidgetText::from(RichText::new(text).monospace().size(size));
                    let galley = text.into_galley(ui, Some(TextWrapMode::Truncate), room, egui::TextStyle::Monospace);
                    let wide = galley.size().x;
                    ui.painter().galley(Pos2::new(x, rect.center().y - galley.size().y / 2.0), galley, colour);
                    x += wide + 8.0;
                }
                match entry {
                    Some(entry) if !entry.signature.is_empty() => response.on_hover_text(&entry.signature),
                    _ => response,
                }
            }
            Line::Paste => ui.allocate_response(Vec2::ZERO, egui::Sense::hover()),
        }
    }

    /// The five structures, each a button with its mark; those that a wire does not keep greyed, with why on hover. A click
    /// chooses its button.
    fn buttons(&mut self, ui: &mut egui::Ui, chosen: bool, theme: Theme) -> egui::Response {
        const GAP: f32 = 6.0;
        let (rect, mut whole) = ui.allocate_exact_size(Vec2::new(ui.available_width(), BUTTONS), egui::Sense::hover());
        let count = StructureKind::ALL.len() as f32;
        let wide = (rect.width() - 8.0 - GAP * (count - 1.0)) / count;
        for (index, kind) in StructureKind::ALL.into_iter().enumerate() {
            let word = kind.keyword();
            let left = rect.min.x + 4.0 + (wide + GAP) * index as f32;
            let area = Rect::from_min_size(Pos2::new(left, rect.min.y + 2.0), Vec2::new(wide, BUTTONS - 4.0));
            let offered = self.offered.contains(&kind);
            let sense = if offered { egui::Sense::click() } else { egui::Sense::hover() };
            let response = ui.interact(area, ui.scope_id().with(("labcraft-structure", word)), sense);
            let is_chosen = chosen && self.button == Some(kind);
            let visuals = ui.visuals();
            let fill = match (is_chosen, offered && response.hovered()) {
                (true, _) => visuals.selection.bg_fill,
                (false, true) => visuals.widgets.hovered.weak_bg_fill,
                (false, false) => visuals.widgets.inactive.weak_bg_fill.gamma_multiply(if offered { 1.0 } else { 0.4 }),
            };
            let edge = if is_chosen { visuals.selection.stroke } else { visuals.widgets.noninteractive.bg_stroke };
            let opacity = if offered { 1.0 } else { 0.35 };
            let ink = visuals.text_color().gamma_multiply(opacity);
            ui.painter().rect(area, 4.0, fill, egui::Stroke::new(1.0, edge.color.gamma_multiply(opacity)), egui::StrokeKind::Inside);
            labcraft_editor::paint_structure_mark(ui.painter(), theme, kind, area.left_center() + Vec2::new(17.0, 0.0), 13.0, opacity);
            ui.painter().text(area.left_center() + Vec2::new(32.0, 0.0), Align2::LEFT_CENTER, word, FontId::monospace(12.5), ink);
            response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, offered, is_chosen, word));
            if response.clicked() {
                self.button = Some(kind);
                whole = response;
            } else if !offered {
                response.on_hover_text(match &self.quick.source {
                    Source::Wire { .. } => "A structure does not go into a wire",
                    Source::Terminal { wanted, .. } if !wanted.from_output => "A structure gives no value yet: draw a wire from a value",
                    _ => structures::looks_at(kind),
                });
            }
        }
        whole
    }
}

/// The room of a line that can be chosen, its ground, and its response, named `title` for a screen reader.
fn row(ui: &mut egui::Ui, chosen: bool, title: &str) -> (Rect, egui::Response) {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), egui::Sense::click());
    if ui.is_rect_visible(rect) && (chosen || response.hovered()) {
        let visuals = ui.visuals();
        let fill = if chosen { visuals.selection.bg_fill } else { visuals.widgets.hovered.weak_bg_fill };
        ui.painter().rect_filled(rect, 3.0, fill);
    }
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, chosen, title));
    (rect, response)
}

fn paste_button(ui: &mut egui::Ui, chosen: bool) -> egui::Response {
    ui.add(egui::Button::selectable(chosen, "Paste").shortcut_text(format!("{CTRL}+V")))
}

/// The signature with its names alone, `err` left out (notation 2.7): `(session, command) → session, response`.
fn names_alone(entry: &Entry) -> String {
    let inputs: Vec<String> = entry
        .inputs
        .iter()
        .filter(|input| !input.name.is_empty() && input.name != "err")
        .map(|input| if input.variadic { format!("{}…", input.name) } else { input.name.clone() })
        .collect();
    let outputs: Vec<&str> = match entry.kind {
        EntryKind::Function => entry.outputs.iter().map(|output| output.name.as_str()).filter(|name| !name.is_empty() && *name != "err").collect(),
        _ => Vec::new(),
    };
    if inputs.is_empty() && entry.kind != EntryKind::Function {
        return String::new();
    }
    let gives = if outputs.is_empty() { String::new() } else { format!(" → {}", outputs.join(", ")) };
    format!("({}){gives}", inputs.join(", "))
}

/// What the list says when nothing is in it.
fn nothing(source: &Source) -> &'static str {
    match source {
        Source::Nothing => "Nothing matches",
        Source::Terminal { wanted, .. } if !wanted.from_output => "Nothing here gives this input its value",
        Source::Terminal { .. } | Source::Node { .. } => "Nothing here takes this value",
        Source::Wire { .. } => "Nothing here goes into this wire",
    }
}

/// What the search field says while it is empty.
fn hint(source: &Source) -> &'static str {
    match source {
        Source::Nothing => "A function, a type or a value: 240 V",
        Source::Terminal { wanted, .. } if !wanted.from_output => "What gives this input its value",
        Source::Terminal { .. } | Source::Node { .. } => "What takes this value",
        Source::Wire { .. } => "What goes into this wire",
    }
}

/// What a choice gives to the input that the list was opened from, for the arms of a `match`: none when its type makes no
/// arms, or from another place.
pub fn gives(quick: &Quick, picked: &Picked, catalog: &Catalog) -> Option<Wanted> {
    let Source::Terminal { wanted, .. } = &quick.source else { return None };
    match picked {
        _ if wanted.from_output => None,
        Picked::Entry(entry) => value_of(&entry.outputs.get(catalog.fits(entry, wanted)?)?.ty),
        Picked::Constant(text) => constant_value(text, catalog),
        Picked::Structure(_) => None,
    }
}

/// The names that inserting `picked` may give to the values of the new node (N-14), beside `taken`, those that the
/// drawing shows: the arms that come with it take none of them.
pub fn names_with(picked: &Picked, mut taken: BTreeSet<String>) -> BTreeSet<String> {
    if let Picked::Entry(entry) = picked {
        let call = entry.call.rsplit('.').next().unwrap_or_default();
        for base in entry.outputs.iter().map(|output| output.name.as_str()).chain([call]) {
            taken.insert(labcraft_editor::fresh(base, &taken));
        }
    }
    taken
}

/// What the constant `text` gives, as [`gives`] says it.
pub fn constant_value(text: &str, catalog: &Catalog) -> Option<Wanted> {
    match catalog.entry(text) {
        Some(entry) => value_of(&entry.outputs.first()?.ty),
        None => value_of(&constant_type(text)?),
    }
}

/// A value of type `ty`, when a `match` makes arms of it: a boolean, an enumeration.
fn value_of(ty: &SlotTy) -> Option<Wanted> {
    let (key, text) = match ty {
        SlotTy::Key(FitKey::Bool) => (Some(FitKey::Bool), "bool".to_owned()),
        SlotTy::Named(name) => (None, name.clone()),
        _ => return None,
    };
    Some(Wanted { from_output: true, key, text, family: String::new() })
}

/// The command that a choice makes, `(id, params)`: one `node.add` or `constant.add`, or a `commands.batch` of it, its
/// wire and `after`, the arms that come with the first wire of a `match` (notation 2.7), one step (notation 2.6). None for
/// a structure, which the tool of two points draws.
pub fn command(file: &str, quick: &Quick, picked: &Picked, catalog: &Catalog, after: Vec<Value>) -> Option<(String, Value)> {
    let mut add = Map::new();
    add.insert("file".to_owned(), json!(file));
    let (id, entry) = match picked {
        Picked::Structure(_) => return None,
        Picked::Constant(value) => {
            add.insert("value".to_owned(), json!(value));
            ("constant.add", None)
        }
        Picked::Entry(entry) => {
            add.insert("call".to_owned(), json!(entry.call));
            ("node.add", Some(entry))
        }
    };
    if let Some((x, y)) = quick.at {
        add.insert("at".to_owned(), json!([x, y]));
    }
    // In the frame under the point: an arm or a loop body (commands.md 6.7). A node into a wire goes in the frame of the
    // wire.
    if !matches!(quick.source, Source::Wire { .. })
        && let Some(inside) = &quick.within.inside
    {
        add.insert("inside".to_owned(), json!(inside));
        if let Some(arm) = &quick.within.arm {
            add.insert("arm".to_owned(), json!(arm));
        }
    }
    let wire = match (&quick.source, entry) {
        (Source::Wire { name, .. }, Some(_)) => {
            add.insert("into".to_owned(), json!(name));
            None
        }
        (Source::Terminal { name, wanted, .. } | Source::Node { name, wanted }, Some(entry)) if wanted.from_output => {
            catalog.fits(entry, wanted).map(|at| json!({ "file": file, "from": name, "to": input_of(entry, at) }))
        }
        (Source::Terminal { name, arm, wanted, replace }, Some(entry)) => catalog
            .fits(entry, wanted)
            .map(|at| with_arm(json!({ "file": file, "from": output_of(entry, at), "to": name, "replace": replace }), arm.as_deref())),
        // A constant drawn back from an input.
        (Source::Terminal { name, arm, wanted, replace }, None) if !wanted.from_output => {
            Some(with_arm(json!({ "file": file, "from": "$0", "to": name, "replace": replace }), arm.as_deref()))
        }
        _ => None,
    };
    Some(match wire {
        None => (id.to_owned(), Value::Object(add)),
        Some(wire) => {
            let mut commands = vec![json!({ "id": id, "params": Value::Object(add) }), json!({ "id": "wire.connect", "params": wire })];
            commands.extend(after);
            ("commands.batch".to_owned(), json!({ "commands": commands, "label": "Insert Node" }))
        }
    })
}

/// The calls whose type quick insertion and a drop from the `Palette` ask for next, in the list of types of "Type…"
/// (notation 2.6, 0.7.0): a queue and a notifier have no value to take it from.
pub const TYPED_AT_DROP: [&str; 2] = ["queue.new", "notifier.new"];

/// An insertion that waits for the type of its call (notation 2.6): the command it sends, with the call as it is, which
/// [`Untyped::typed`] gives its types.
pub struct Untyped {
    pub function: String,
    pub id: String,
    pub params: Value,
    pub call: String,
}

impl Untyped {
    /// The command with the call given `types` (`queue.new<f64[A]>`); none leaves it as it is, which `check` reports
    /// (`LC3019`) until "Type…" gives one. The call is that of `node.add`, alone or first in its `commands.batch`.
    pub fn typed(mut self, types: &[String]) -> (String, Value) {
        if !types.is_empty() {
            let call = format!("{}<{}>", self.call, types.join(", "));
            let add = match self.params.get_mut("commands") {
                Some(commands) => commands.get_mut(0).and_then(|first| first.get_mut("params")),
                None => Some(&mut self.params),
            };
            if let Some(object) = add.and_then(Value::as_object_mut) {
                object.insert("call".to_owned(), json!(call));
            }
        }
        (self.id, self.params)
    }
}

/// The parameters with `arm`, the arm of a `yield`, when there is one: a parameter is never `null`.
pub(crate) fn with_arm(mut params: Value, arm: Option<&str>) -> Value {
    if let (Some(arm), Some(object)) = (arm, params.as_object_mut()) {
        object.insert("arm".to_owned(), json!(arm));
    }
    params
}

/// The parameters with `inside` and `arm`, the frame of `within`, for what goes into a structure.
pub(crate) fn within(mut params: Value, within: &labcraft_editor::InFrame) -> Value {
    if let (Some(inside), Some(object)) = (&within.inside, params.as_object_mut()) {
        object.insert("inside".to_owned(), json!(inside));
        if let Some(arm) = &within.arm {
            object.insert("arm".to_owned(), json!(arm));
        }
    }
    params
}

/// The input `at` of the new node, as `wire.connect` names it through `$0`: `$0.a`, or for a value of a variant, which
/// has no name, `$0` when it is alone and `$0.1` otherwise.
fn input_of(entry: &Entry, at: usize) -> String {
    match entry.inputs.get(at) {
        Some(input) if !input.name.is_empty() => format!("$0.{}", input.name),
        _ if entry.inputs.iter().filter(|input| input.name.is_empty()).count() == 1 => "$0".to_owned(),
        _ => format!("$0.{at}"),
    }
}

/// The output `at` of the new node: its first output is the node itself, the others `$0.err`.
fn output_of(entry: &Entry, at: usize) -> String {
    match entry.outputs.get(at) {
        Some(output) if at > 0 => format!("$0.{}", output.name),
        _ => "$0".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use labcraft_editor::insertion::{Catalog, Listed};
    use serde_json::json;

    use super::{Picked, Untyped, names_with};

    /// By hand from N-14: the output `value` of a call takes `value`, or `value2` when it is taken, so that the arms of its
    /// type bind `value3`.
    #[test]
    fn the_arms_leave_the_names_of_the_new_node() {
        let listed = Listed {
            name: "read".to_owned(),
            library: String::new(),
            kind: "function".to_owned(),
            signature: String::new(),
            typed: serde_json::from_value(json!({ "outputs": [{ "name": "value", "type": "f64" }] })).unwrap(),
        };
        let entry = Catalog::new(&[listed]).entry("read").cloned().unwrap();
        let names = |taken: &[&str]| names_with(&Picked::Entry(entry.clone()), taken.iter().map(|&name| name.to_owned()).collect());
        assert_eq!(names(&[]).into_iter().collect::<Vec<_>>(), ["read", "value"]);
        assert_eq!(names(&["value"]).into_iter().collect::<Vec<_>>(), ["read", "value", "value2"]);
    }

    /// By hand, from notation 2.6 and commands.md 6.7: the type chosen goes into the call of `node.add`, alone or first in
    /// its `commands.batch`, as the text writes it (`queue.new<f64[A]>`); none leaves the call as it was.
    #[test]
    fn the_type_chosen_goes_into_the_call() {
        let alone = Untyped {
            function: "main".to_owned(),
            id: "node.add".to_owned(),
            params: json!({ "file": "main.lcf", "call": "queue.new", "at": [16, 24] }),
            call: "queue.new".to_owned(),
        };
        assert_eq!(
            alone.typed(&["f64[A]".to_owned()]),
            ("node.add".to_owned(), json!({ "file": "main.lcf", "call": "queue.new<f64[A]>", "at": [16, 24] }))
        );
        let wired = json!({ "commands": [
            { "id": "node.add", "params": { "file": "main.lcf", "call": "notifier.new" } },
            { "id": "wire.connect", "params": { "file": "main.lcf", "from": "stop", "to": "$0.initial" } },
        ], "label": "Insert Node" });
        let batch = Untyped { function: "main".to_owned(), id: "commands.batch".to_owned(), params: wired.clone(), call: "notifier.new".to_owned() };
        let (id, params) = batch.typed(&["bool".to_owned()]);
        assert_eq!(id, "commands.batch");
        assert_eq!(params.pointer("/commands/0/params/call"), Some(&json!("notifier.new<bool>")));
        assert_eq!(params.pointer("/commands/1"), wired.pointer("/commands/1"));
        let none = Untyped { function: "main".to_owned(), id: "commands.batch".to_owned(), params: wired.clone(), call: "notifier.new".to_owned() };
        assert_eq!(none.typed(&[]), ("commands.batch".to_owned(), wired));
    }
}
