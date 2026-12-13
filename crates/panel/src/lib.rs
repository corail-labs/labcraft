//! L7: draws and operates the front panel of a function, as `editor` draws and edits a diagram (`docs/architecture.md`,
//! 13.4). It depends on `types`, `diagram` (the tokens of the theme) and egui only: no engine, so that the executable of
//! M6 draws a panel with it (D-13, D-15).
//!
//! It takes the elements of a function, each placed (spec 11.5) and with its value of the run when there is one, in the
//! JSON of `run.panel` (commands.md 5, 9.9). Each widget turns an element into a display list ([`list`]), which one
//! painter turns into egui shapes; each element is a node of the AccessKit tree, with the role of its kind. What a
//! gesture asks for comes back as an [`Intent`], which the host makes a command (`run.set_element`). A gesture in
//! progress, a value typed and not entered or a `button` held, is the only state of its own.
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable,
    clippy::indexing_slicing,
    clippy::string_slice
)]
#![forbid(unsafe_code)]

mod edit;
pub mod list;
mod paint;
pub mod plot;
pub mod value;
pub mod widgets;

use egui::{Color32, Event, EventFilter, Id, ImeEvent, Key, Rect, Sense, Ui, Vec2, vec2};
use labcraft_diagram::style;
use labcraft_types::panel::{Role, Widget};
use serde_json::Value;

pub use edit::{Dragged, Grip};
pub use widgets::{Look, display_list};

/// The room around the elements of a panel (spec 11.5).
pub const MARGIN: i64 = 16;

/// The colours of the theme tokens (notation 8): those of the style in force in `diagram`, light or dark.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Theme {
    #[default]
    Light,
    Dark,
}

impl Theme {
    /// The colour of a token; an unknown token is magenta, which a test of every widget keeps from happening.
    pub fn color(self, token: &str) -> Color32 {
        let Some(rgb) = style::color(token, self == Theme::Dark) else { return Color32::from_rgb(255, 0, 255) };
        let [_, red, green, blue] = rgb.to_be_bytes();
        Color32::from_rgb(red, green, blue)
    }
}

/// An element of the panel, as the host gives it: the session computes it with the drawing of the function.
pub use labcraft_diagram::panel::Element;

/// What the panel reads of an element beside what [`Element`] says of itself.
trait Hosted {
    /// Whether a user operates it: a control of a kind that the table holds as a control.
    fn operable(&self) -> bool;
    /// The top-left corner of its box, from the (0, 0) of the panel.
    fn corner(&self) -> Vec2;
    fn intent(&self, act: Act) -> Intent;
    /// A `dropdown` set to its variant at `index`.
    fn choose(&self, index: usize) -> Option<Intent>;
}

impl Hosted for Element {
    fn operable(&self) -> bool {
        self.control && self.kind().is_some_and(|kind| kind.control.is_some())
    }

    fn corner(&self) -> Vec2 {
        vec2(self.place.x as f32, self.place.y as f32)
    }

    fn intent(&self, act: Act) -> Intent {
        Intent::Operate { element: self.name.clone(), act }
    }

    fn choose(&self, index: usize) -> Option<Intent> {
        self.variants.get(index).map(|variant| self.intent(Act::Set(Value::String(variant.clone()))))
    }
}

/// What a gesture on the panel asks for; the host makes it a command.
#[derive(Clone, Debug, PartialEq)]
pub enum Intent {
    /// A control operated during a run: `run.set_element` (commands.md 6.4).
    Operate { element: String, act: Act },
    /// The selection, outside a run: `view.select` with `elements` (commands.md 9.1).
    Select(Vec<String>),
    /// The elements dragged, or moved by the keys: `panel.move` (commands.md 9.9), the first one named landing on the grid.
    Move { elements: Vec<String>, by: (i64, i64) },
    /// A handle of an element dragged: `panel.resize`.
    Resize { element: String, size: (i64, i64) },
    /// A kind of the `Palette` dropped at `at`, on the grid: `panel.add`.
    Drop { kind: String, control: bool, at: (i64, i64) },
    /// A name typed in the field of the name of an element: `panel.rename`.
    Rename { element: String, name: String },
    /// What the host says to the user, as a command refused is said: a value typed that the panel refuses (ide.md 3).
    Say(String),
}

/// What is written to a control.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// A value, in the JSON of an argument (commands.md 5).
    Set(Value),
    /// A `button` pressed: `true`.
    Press,
    /// A `button` released: `false`, for a `held` or a `released` button only.
    Release,
}

/// The size of a panel, in the units of the canvas: the box that holds (0, 0) and all its elements, with a margin of 16
/// around it (spec 11.5); and where its (0, 0) is in that box.
pub fn size(elements: &[Element]) -> (Vec2, Vec2) {
    bounds(elements.iter())
}

/// [`size`] of elements that are not in one slice: some of them as a gesture of the editor moves them.
fn bounds<'a>(elements: impl Iterator<Item = &'a Element>) -> (Vec2, Vec2) {
    let (mut least, mut most) = ((0_i64, 0_i64), (0_i64, 0_i64));
    for element in elements {
        let place = element.place;
        least = (least.0.min(place.x), least.1.min(place.y));
        most = (most.0.max(place.x.saturating_add(place.size.width)), most.1.max(place.y.saturating_add(place.size.height)));
    }
    let units = |n: i64| n as f32;
    let size =
        vec2(units(most.0.saturating_sub(least.0).saturating_add(2 * MARGIN)), units(most.1.saturating_sub(least.1).saturating_add(2 * MARGIN)));
    (size, vec2(units(MARGIN.saturating_sub(least.0)), units(MARGIN.saturating_sub(least.1))))
}

/// The gestures in progress on a panel: the only state the panel keeps, as a gesture of the canvas.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Panel {
    /// The element being typed into, and what is typed.
    typed: Option<(String, String)>,
    /// The `button` held down, by the pointer or by Space.
    held: Option<String>,
    /// The `dropdown` whose list is open.
    open: Option<Open>,
    /// A gesture of the editor in progress: a drag, a handle, a rectangle, a run of keys.
    gesture: Option<edit::Gesture>,
    /// A move or a resize asked of the host, shown where it lands until the host has it.
    asked: Option<edit::Asked>,
    /// The field of the name of an element, open.
    naming: Option<edit::Naming>,
}

/// The list of a `dropdown`, open: the variant lit in it, the first one shown, what the wheel scrolled short of a row, and
/// where its field was on the screen the frame before.
#[derive(Clone, Debug, PartialEq)]
struct Open {
    element: String,
    lit: usize,
    first: usize,
    scrolled: f32,
    field: Option<Rect>,
}

impl Open {
    /// Lights `lit`, and scrolls the list as little as it takes to show it.
    fn light(&mut self, lit: usize) {
        self.lit = lit;
        self.first = self.first.min(lit).max((lit + 1).saturating_sub(widgets::ROWS));
    }

    /// Scrolls the list down by `rows`, up when negative, within its `count` variants; what is short of a row waits for the
    /// next turn of the wheel.
    fn scroll(&mut self, rows: f32, count: usize) {
        self.scrolled += rows;
        let whole = self.scrolled.trunc();
        self.scrolled -= whole;
        self.first = self.first.saturating_add_signed(whole as isize).min(count.saturating_sub(widgets::ROWS));
    }
}

impl Panel {
    /// Shows the panel at the top-left corner of the room left in `ui`, at its size: nothing is scaled. With `operable`,
    /// during a run, its controls are operated; otherwise they show their values and take no gesture.
    pub fn show(&mut self, ui: &mut Ui, elements: &[Element], theme: Theme, operable: bool) -> Vec<Intent> {
        // A run that starts takes the gestures of the editor with it.
        self.gesture = None;
        self.naming = None;
        let (size, zero) = size(elements);
        let (ground, _) = ui.allocate_exact_size(size, Sense::hover());
        let origin = ground.min + zero;
        let mut intents = Vec::new();
        // A value typed is entered when the focus has left it (ide.md 3), before another control takes what is typed; it
        // is forgotten when its element is gone.
        let focus = ui.memory(|memory| memory.focused());
        if let Some((name, typed)) = self.typed.take_if(|(name, _)| focus != Some(element_id(ui.scope_id(), name)))
            && let Some(element) = elements.iter().find(|element| element.name == name).filter(|_| operable)
        {
            intents.extend(entered(element, &typed));
        }
        // Interacted with in the order of their places, top to bottom then left to right, which is the order of Tab.
        let mut order: Vec<&Element> = elements.iter().collect();
        order.sort_by_key(|element| (element.place.y, element.place.x));
        for element in order {
            let rect = Rect::from_min_size(origin + element.corner(), place_size(element));
            let id = element_id(ui.scope_id(), &element.name);
            let operated = operable && element.operable();
            let response = ui.interact(rect, id, if operated { Sense::click() } else { Sense::hover() });
            let lit = self.open.as_ref().filter(|open| open.element == element.name).map(|open| open.lit);
            accessible(ui, &response, element, lit);
            if operated {
                self.operate(ui, &response, (rect, element, elements), &mut intents);
            }
        }
        let focus = ui.memory(|memory| memory.focused());
        if self.held.as_ref().is_some_and(|held| !elements.iter().any(|element| element.name == *held)) {
            self.held = None;
        }
        // A list closes when its element is gone, or when the focus goes anywhere but its field or its rows (Tab); a press on
        // a row, which egui may take the focus from the field for, keeps it open.
        if let Some(open) = &self.open {
            let field = element_id(ui.scope_id(), &open.element);
            let gone = !elements.iter().any(|element| element.name == open.element);
            let mine = |id: Id| id == field || (0..open.first + widgets::ROWS).any(|row| id == field.with("list").with(row));
            if gone || focus.is_some_and(|focus| !mine(focus)) {
                self.open = None;
            }
        }
        if !operable {
            // A run that ends takes the gestures with it: a value typed and not entered is not sent to the next one.
            self.held = None;
            self.typed = None;
            self.open = None;
        }
        let painter = ui.painter_at(ground);
        painter.rect_filled(ground, 0.0, theme.color("panel.fill"));
        let texts = paint::has_fonts(&painter);
        for element in elements {
            let look = Look {
                focused: operable && element.operable() && focus == Some(element_id(ui.scope_id(), &element.name)),
                held: self.held.as_deref() == Some(element.name.as_str()),
                typed: self.typed.as_ref().filter(|(name, _)| *name == element.name).map(|(_, typed)| typed.as_str()),
                open: self.is_open(element),
            };
            paint::paint(&painter, origin + element.corner(), &display_list(element, look), (theme, texts));
        }
        if let Some(element) = self.open.as_ref().and_then(|open| elements.iter().find(|element| element.name == open.element)) {
            self.list(ui, origin, element, (theme, texts), &mut intents);
        }
        intents
    }

    /// The element whose typed value is not entered yet and would be entered: what `Run` of a window counts as set (#613).
    pub fn pending<'a>(&self, elements: &'a [Element]) -> Option<&'a str> {
        let (name, typed) = self.typed.as_ref()?;
        let element = elements.iter().find(|element| element.name == *name)?;
        entered(element, typed).map(|_| element.name.as_str())
    }

    /// A value typed and not entered yet is entered now, as the focus leaving its field would (ide.md 3): for a caller that
    /// is about to read the controls on a gesture of its own (`Run`), which the focus may not have left on this frame (#613).
    pub fn enter_typed(&mut self, elements: &[Element]) -> Vec<Intent> {
        if self.pending(elements).is_none() {
            return Vec::new();
        }
        let Some((name, typed)) = self.typed.take() else { return Vec::new() };
        elements.iter().find(|element| element.name == name).and_then(|element| entered(element, &typed)).into_iter().collect()
    }

    fn is_open(&self, element: &Element) -> bool {
        self.open.as_ref().is_some_and(|open| open.element == element.name)
    }

    /// The list of the open `dropdown`, under its field and over the rest of the panel, on a layer of its own, or over its
    /// field where the window has more room there: a click on a variant sends it and gives the focus back to the field, the
    /// pointer over one lights it, the wheel scrolls it, and a press anywhere else closes it, as does a field that moves (what
    /// holds the panel scrolled).
    fn list(&mut self, ui: &Ui, origin: egui::Pos2, element: &Element, (theme, texts): (Theme, bool), intents: &mut Vec<Intent>) {
        let Some(open) = self.open.as_mut() else { return };
        let corner = origin + element.corner();
        let field = Rect::from_min_size(corner, place_size(element));
        if open.field.replace(field).is_some_and(|before| before != field) {
            self.open = None;
            return;
        }
        let count = element.variants.len();
        // The variants may have changed while the list was open.
        open.first = open.first.min(count.saturating_sub(widgets::ROWS));
        open.lit = open.lit.min(count.saturating_sub(1));
        let shown = widgets::rows_shown(element, open.first);
        let on_screen = |area: list::Area| Rect::from_min_size(corner + vec2(area.x, area.y), vec2(area.width, area.height));
        let window = ui.ctx().content_rect();
        let below = on_screen(widgets::list_area(element, shown, false));
        let above = below.max.y > window.max.y && field.min.y - window.min.y > window.max.y - field.max.y;
        let area = widgets::list_area(element, shown, above);
        let list = on_screen(area);
        if ui.rect_contains_pointer(list) {
            // Down the list for a wheel turned down, one row for each row of its distance, before its rows are hit; the list
            // takes the wheel, so that what holds the panel does not scroll with it.
            let wheel = ui.ctx().input_mut(|input| std::mem::take(&mut input.smooth_scroll_delta.y));
            open.scroll(-wheel / widgets::ROW, count);
        }
        let id = element_id(ui.scope_id(), &element.name).with("list");
        let mut chosen = None;
        // Not moved by egui to stay in the window: what is hit and what is drawn are where the list is.
        egui::Area::new(id).order(egui::Order::Foreground).fixed_pos(list.min).constrain(false).interactable(true).show(ui.ctx(), |ui| {
            let _ = ui.allocate_exact_size(list.size(), Sense::hover());
            for row in 0..shown {
                let index = open.first + row;
                let response = ui.interact(on_screen(widgets::row_area(area, row)), id.with(index), Sense::click());
                // The pointer lights what it moves over: one at rest leaves the arrows to light another.
                if response.hovered() && ui.input(|input| input.pointer.delta() != Vec2::ZERO) {
                    open.lit = index;
                }
                if response.clicked() {
                    chosen = Some(index);
                }
            }
            paint::paint(ui.painter(), corner, &widgets::variant_list(element, open.lit, open.first, above), (theme, texts));
        });
        if let Some(index) = chosen {
            self.open = None;
            intents.extend(element.choose(index));
            // egui gives up the focus on a press elsewhere: it goes back to the field, as on a combo box of the system.
            ui.memory_mut(|memory| memory.request_focus(element_id(ui.scope_id(), &element.name)));
            return;
        }
        let pressed = ui.input(|input| input.pointer.any_pressed().then(|| input.pointer.interact_pos()).flatten());
        if pressed.is_some_and(|at| !list.contains(at) && !field.contains(at)) {
            self.open = None;
        }
    }

    /// The gestures on a control that has the focus or the pointer.
    fn operate(&mut self, ui: &Ui, response: &egui::Response, (rect, element, elements): (Rect, &Element, &[Element]), intents: &mut Vec<Intent>) {
        if response.clicked() || response.is_pointer_button_down_on() {
            // A value typed elsewhere is entered before this click acts, so that a program that ends on it reads it (#613).
            if let Some((name, typed)) = self.typed.take_if(|(name, _)| *name != element.name)
                && let Some(other) = elements.iter().find(|other| other.name == name)
            {
                intents.extend(entered(other, &typed));
            }
            response.request_focus();
        }
        match element.widget() {
            Some(Widget::Button) => {
                let keys = response.has_focus() && ui.input(|input| input.key_down(Key::Space) || input.key_down(Key::Enter));
                // The primary button only: a right click looks for a menu, it presses nothing.
                let pointer = response.is_pointer_button_down_on() && ui.input(|input| input.pointer.primary_down());
                let down = pointer || keys;
                let held = self.held.as_deref() == Some(element.name.as_str());
                if down && !held {
                    // One button held at a time: the one held before is released, so that the run never keeps it down.
                    if let Some(before) = self.held.replace(element.name.clone())
                        && let Some(before) = elements.iter().find(|other| other.name == before)
                        && widgets::takes_a_release(before)
                    {
                        intents.push(before.intent(Act::Release));
                    }
                    intents.push(element.intent(Act::Press));
                } else if !down && !held && response.clicked() {
                    // A press and its release in one frame (a tap, a busy frame, the action of a screen reader): both.
                    intents.push(element.intent(Act::Press));
                    if widgets::takes_a_release(element) {
                        intents.push(element.intent(Act::Release));
                    }
                } else if !down && held {
                    self.held = None;
                    if widgets::takes_a_release(element) {
                        intents.push(element.intent(Act::Release));
                    }
                }
            }
            Some(Widget::Switch) => {
                if response.clicked() {
                    intents.push(element.intent(Act::Set(Value::Bool(!value::flag(element.value.as_ref())))));
                }
            }
            Some(Widget::Numeric | Widget::TextBox) => self.type_into(ui, response, rect, element, intents),
            Some(Widget::Dropdown) => self.choose(ui, response, element, intents),
            _ => {}
        }
    }

    /// A `dropdown`: a click, Space or Enter opens its list, or closes it, Space and Enter sending the variant lit; the
    /// arrows send the variant before or after the one chosen, or light another when the list is open; Escape closes it.
    fn choose(&mut self, ui: &Ui, response: &egui::Response, element: &Element, intents: &mut Vec<Intent>) {
        let count = element.variants.len();
        let chosen = || value::chosen(&element.variants, element.value.as_ref());
        // egui makes a click of Space or Enter on the element that has the focus, and of the action of a screen reader.
        if response.clicked() {
            let keys = ui.input(|input| input.key_pressed(Key::Space) || input.key_pressed(Key::Enter));
            match self.open.take_if(|open| open.element == element.name) {
                Some(open) if keys => intents.extend(element.choose(open.lit)),
                Some(_) => {}
                None if count > 0 => {
                    let mut open = Open { element: element.name.clone(), lit: 0, first: 0, scrolled: 0.0, field: None };
                    open.light(chosen().unwrap_or(0));
                    self.open = Some(open);
                }
                None => {}
            }
        }
        if !response.has_focus() {
            return;
        }
        let is_open = self.is_open(element);
        ui.memory_mut(|memory| {
            memory.set_focus_lock_filter(response.id, EventFilter { horizontal_arrows: false, vertical_arrows: true, tab: false, escape: is_open });
        });
        let keys: Vec<Key> = ui.input(|input| {
            input.events.iter().filter_map(|event| if let Event::Key { key, pressed: true, .. } = event { Some(*key) } else { None }).collect()
        });
        let mut from = chosen();
        for key in keys {
            let up = match key {
                Key::ArrowUp => true,
                Key::ArrowDown => false,
                Key::Escape => {
                    self.open = None;
                    continue;
                }
                _ => continue,
            };
            match self.open.as_mut().filter(|open| open.element == element.name) {
                Some(open) => open.light(if up { open.lit.saturating_sub(1) } else { (open.lit + 1).min(count.saturating_sub(1)) }),
                // Closed, it goes from the variant chosen to its neighbour, and stops at either end; from none, to the first
                // going down and to the last going up.
                None => {
                    let next = match from {
                        Some(index) if up => index.checked_sub(1),
                        Some(index) => Some(index + 1).filter(|next| *next < count),
                        None if up => count.checked_sub(1),
                        None => (count > 0).then_some(0),
                    };
                    if let Some(next) = next {
                        // Several arrows in one frame go on from the variant sent, which the run has not given back yet.
                        from = Some(next);
                        intents.extend(element.choose(next));
                    }
                }
            }
        }
    }

    /// Typing into a `numeric` or a `text_box`, its arrows and the arrow keys of a `numeric`.
    fn type_into(&mut self, ui: &Ui, response: &egui::Response, rect: Rect, element: &Element, intents: &mut Vec<Intent>) {
        let numeric = element.widget() == Some(Widget::Numeric);
        // A click of the pointer, not the click that egui makes of Space or Enter on a focused field.
        if numeric && response.clicked() && ui.input(|input| input.pointer.primary_released()) {
            // The arrows at the end of the field: the upper half up, the lower one down.
            let field = Rect::from_min_max(rect.min + vec2(0.0, widgets::LABEL), rect.max);
            let arrows = Rect::from_min_max(egui::pos2(field.max.x - widgets::ARROWS - 2.0, field.min.y), field.max);
            if let Some(pointer) = response.interact_pointer_pos().filter(|pointer| arrows.contains(*pointer)) {
                let up = pointer.y < field.center().y;
                if let Some(moved) = value::step_shown(element, up) {
                    intents.push(element.intent(Act::Set(moved)));
                }
            }
        }
        if !response.has_focus() {
            return;
        }
        ui.memory_mut(|memory| {
            // Escape cancels what is typed; with nothing typed, it leaves the field, as egui does.
            let escape = self.typed.as_ref().is_some_and(|(name, _)| *name == element.name);
            memory.set_focus_lock_filter(response.id, EventFilter { horizontal_arrows: true, vertical_arrows: true, tab: false, escape });
        });
        // Only the events that typing reads: the others stay with egui.
        let events: Vec<Event> = ui.input(|input| {
            input
                .events
                .iter()
                .filter(|event| matches!(event, Event::Text(_) | Event::Paste(_) | Event::Ime(_) | Event::Key { .. }))
                .cloned()
                .collect()
        });
        for event in events {
            let typing = self.typed.as_ref().is_some_and(|(name, _)| *name == element.name);
            match event {
                Event::Text(text) | Event::Paste(text) | Event::Ime(ImeEvent::Commit(text)) => {
                    let line: String = text.chars().filter(|c| !c.is_control()).collect();
                    match self.typed.as_mut().filter(|_| typing) {
                        Some((_, typed)) => typed.push_str(&line),
                        None => self.typed = Some((element.name.clone(), line)),
                    }
                }
                Event::Key { key: Key::Backspace, pressed: true, .. } if typing => {
                    if let Some((_, typed)) = self.typed.as_mut() {
                        typed.pop();
                    }
                }
                Event::Key { key: Key::Enter, pressed: true, .. } if typing => {
                    if let Some((_, typed)) = self.typed.take() {
                        intents.extend(entered(element, &typed));
                    }
                }
                Event::Key { key: Key::Escape, pressed: true, .. } if typing => self.typed = None,
                Event::Key { key: key @ (Key::ArrowUp | Key::ArrowDown), pressed: true, .. } if numeric && !typing => {
                    if let Some(moved) = value::step_shown(element, key == Key::ArrowUp) {
                        intents.push(element.intent(Act::Set(moved)));
                    }
                }
                _ => {}
            }
        }
    }
}

/// The size an element is drawn at.
fn place_size(element: &Element) -> Vec2 {
    vec2(element.place.size.width as f32, element.place.size.height as f32)
}

/// What a value typed into a control asks for: for a `numeric`, a number or a literal ([`value::typed_value`]), or what is
/// said of a unit that it refuses; for a `text_box`, the text; nothing for a `numeric` left empty, which is no value and
/// cancels, as Escape does.
fn entered(element: &Element, typed: &str) -> Option<Intent> {
    if element.widget() != Some(Widget::Numeric) {
        return Some(element.intent(Act::Set(Value::String(typed.to_owned()))));
    }
    if typed.trim().is_empty() {
        return None;
    }
    Some(match value::typed_value(element, typed) {
        Ok(value) => element.intent(Act::Set(value)),
        Err(said) => Intent::Say(format!("{}: {said}", element.label())),
    })
}

/// The node of an element in the AccessKit tree: the role of its kind, the name of its label, and its value; a `dropdown`
/// control says whether its list is open, and while it is, gives the variant lit in it (`lit`) as its value, so that a
/// screen reader says what Enter would send.
fn accessible(ui: &Ui, response: &egui::Response, element: &Element, lit: Option<usize>) {
    // The role and the state through egui, which places the node; the name and the value on the node, since egui gives a
    // label its text as its value. Each is built only when AccessKit is on.
    response.widget_info(|| {
        let mut info = egui::WidgetInfo::new(egui_role(element.role()));
        info.selected = (element.widget() == Some(Widget::Switch)).then(|| value::flag(element.value.as_ref()));
        info
    });
    let _ = ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_label(element.label());
        match (lit.and_then(|lit| element.variants.get(lit)), &element.value) {
            (Some(variant), _) => node.set_value(value::short_name(variant)),
            (None, Some(shown)) => node.set_value(widgets::spoken(element, shown)),
            (None, None) => node.clear_value(),
        }
        if element.control && element.widget() == Some(Widget::Dropdown) {
            node.set_expanded(lit.is_some());
        }
    });
}

fn egui_role(role: Role) -> egui::accesskit::Role {
    use egui::accesskit::Role as Ak;
    match role {
        Role::SpinButton => Ak::SpinButton,
        Role::TextInput => Ak::TextInput,
        Role::Button => Ak::Button,
        Role::Switch => Ak::Switch,
        Role::ComboBox => Ak::ComboBox,
        Role::Label => Ak::Label,
        Role::Status => Ak::Status,
        Role::Figure => Ak::Figure,
    }
}

/// Draws an element at rest with its top-left corner at `corner`, out of a panel: a kind of the `Palette` of the view
/// `Panel` (ide.md 4).
pub fn draw(painter: &egui::Painter, corner: egui::Pos2, element: &Element, theme: Theme) {
    paint::paint(painter, corner, &display_list(element, Look::default()), (theme, paint::has_fonts(painter)));
}

/// An element of `kind` at `size`, at (0, 0) and with no value: the ghost of a drop, a kind drawn in the `Palette`.
pub fn sample(kind: &str, control: bool, size: labcraft_types::panel::Size) -> Element {
    Element {
        name: kind.to_owned(),
        kind: kind.to_owned(),
        control,
        arguments: Vec::new(),
        place: labcraft_types::panel::Rect { x: 0, y: 0, size },
        value: None,
        text: None,
        unit: None,
        variants: std::sync::Arc::from([]),
        kinds: std::sync::Arc::from([]),
        fixed: true,
    }
}

/// The id of the node of an element, from its name: stable from one frame to the next, and from one run to the next.
pub fn element_id(parent: Id, name: &str) -> Id {
    parent.with(("labcraft-panel", name))
}

#[cfg(test)]
mod tests;
