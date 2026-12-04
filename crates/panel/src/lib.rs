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

pub mod list;
mod paint;
pub mod plot;
pub mod value;
pub mod widgets;

use egui::{Color32, Event, EventFilter, Id, ImeEvent, Key, Rect, Sense, Ui, Vec2, vec2};
use labcraft_diagram::style;
use labcraft_types::panel::{self, Kind, Role, Widget};
use serde_json::Value;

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

/// An element of the panel, as the host gives it.
#[derive(Clone, Debug, PartialEq)]
pub struct Element {
    pub name: String,
    pub kind: String,
    /// A control; an indicator otherwise.
    pub control: bool,
    /// The arguments written, each as text: a text (`label:`) without its quotes, a word (`mode:`) or a constant as
    /// written.
    pub arguments: Vec<(String, String)>,
    /// Where it is on the panel and at what size: its entry of `layout`, or its automatic place (`types::panel::places`).
    pub place: panel::Rect,
    /// Its value, in the JSON of commands.md 5: of the run when there is one, otherwise its starting value, or none. For a
    /// `chart`, its history: an array of the values set, oldest first, its starting value too, `[0.0]` ([`plot`]).
    pub value: Option<Value>,
}

impl Element {
    pub fn argument(&self, name: &str) -> Option<&str> {
        self.arguments.iter().find(|(written, _)| written == name).map(|(_, value)| value.as_str())
    }

    /// The text shown with the element: its `label:`, or its name (spec 10).
    pub fn label(&self) -> &str {
        self.argument("label").unwrap_or(&self.name)
    }

    /// The role of its widget in the AccessKit tree, from the table of the kinds; a kind that the table does not hold, or
    /// in a direction it does not take, is a label.
    pub fn role(&self) -> Role {
        self.kind().and_then(|kind| if self.control { kind.control } else { kind.indicator }).unwrap_or(Role::Label)
    }

    /// The widget that draws it, from the table of the kinds; none for a kind that the table does not hold.
    pub fn widget(&self) -> Option<Widget> {
        self.kind().map(|kind| kind.widget)
    }

    fn kind(&self) -> Option<&'static Kind> {
        panel::kind(&self.kind)
    }

    /// Whether a user operates it: a control of a kind that the table holds as a control.
    fn operable(&self) -> bool {
        self.control && self.kind().is_some_and(|kind| kind.control.is_some())
    }

    /// The top-left corner of its box, from the (0, 0) of the panel.
    fn corner(&self) -> Vec2 {
        vec2(self.place.x as f32, self.place.y as f32)
    }

    fn intent(&self, act: Act) -> Intent {
        Intent::Operate { element: self.name.clone(), act }
    }
}

/// What a gesture on the panel asks for; the host makes it a command.
#[derive(Clone, Debug, PartialEq)]
pub enum Intent {
    /// A control operated during a run: `run.set_element` (commands.md 6.4).
    Operate { element: String, act: Act },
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
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Panel {
    /// The element being typed into, and what is typed.
    typed: Option<(String, String)>,
    /// The `button` held down, by the pointer or by Space.
    held: Option<String>,
}

impl Panel {
    /// Shows the panel at the top-left corner of the room left in `ui`, at its size: nothing is scaled. With `operable`,
    /// during a run, its controls are operated; otherwise they show their values and take no gesture.
    pub fn show(&mut self, ui: &mut Ui, elements: &[Element], theme: Theme, operable: bool) -> Vec<Intent> {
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
            intents.extend(entered(element, &typed).map(|act| element.intent(act)));
        }
        // Interacted with in the order of their places, top to bottom then left to right, which is the order of Tab.
        let mut order: Vec<&Element> = elements.iter().collect();
        order.sort_by_key(|element| (element.place.y, element.place.x));
        for element in order {
            let rect = Rect::from_min_size(origin + element.corner(), place_size(element));
            let id = element_id(ui.scope_id(), &element.name);
            let operated = operable && element.operable();
            let response = ui.interact(rect, id, if operated { Sense::click() } else { Sense::hover() });
            accessible(ui, &response, element);
            if operated {
                self.operate(ui, &response, (rect, element, elements), &mut intents);
            }
        }
        let focus = ui.memory(|memory| memory.focused());
        if self.held.as_ref().is_some_and(|held| !elements.iter().any(|element| element.name == *held)) {
            self.held = None;
        }
        if !operable {
            // A run that ends takes the gestures with it: a value typed and not entered is not sent to the next one.
            self.held = None;
            self.typed = None;
        }
        let painter = ui.painter_at(ground);
        painter.rect_filled(ground, 0.0, theme.color("panel.fill"));
        let texts = paint::has_fonts(&painter);
        for element in elements {
            let look = Look {
                focused: operable && element.operable() && focus == Some(element_id(ui.scope_id(), &element.name)),
                held: self.held.as_deref() == Some(element.name.as_str()),
                typed: self.typed.as_ref().filter(|(name, _)| *name == element.name).map(|(_, typed)| typed.as_str()),
            };
            paint::paint(&painter, origin + element.corner(), &display_list(element, look), (theme, texts));
        }
        intents
    }

    /// The gestures on a control that has the focus or the pointer.
    fn operate(&mut self, ui: &Ui, response: &egui::Response, (rect, element, elements): (Rect, &Element, &[Element]), intents: &mut Vec<Intent>) {
        if response.clicked() || response.is_pointer_button_down_on() {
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
            _ => {}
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
                if let Some(moved) = element.value.as_ref().and_then(|value| value::step(value, up)) {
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
                        intents.extend(entered(element, &typed).map(|act| element.intent(act)));
                    }
                }
                Event::Key { key: Key::Escape, pressed: true, .. } if typing => self.typed = None,
                Event::Key { key: key @ (Key::ArrowUp | Key::ArrowDown), pressed: true, .. } if numeric && !typing => {
                    if let Some(moved) = element.value.as_ref().and_then(|value| value::step(value, key == Key::ArrowUp)) {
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

/// What a value typed into a control sends: a number or a literal for a `numeric`, the text for a `text_box`; nothing for a
/// `numeric` left empty, which is no value and cancels, as Escape does.
fn entered(element: &Element, typed: &str) -> Option<Act> {
    if element.widget() != Some(Widget::Numeric) {
        return Some(Act::Set(Value::String(typed.to_owned())));
    }
    (!typed.trim().is_empty()).then(|| Act::Set(value::typed_number(typed)))
}

/// The node of an element in the AccessKit tree: the role of its kind, the name of its label, and its value.
fn accessible(ui: &Ui, response: &egui::Response, element: &Element) {
    // The role and the state through egui, which places the node; the name and the value on the node, since egui gives a
    // label its text as its value. Each is built only when AccessKit is on.
    response.widget_info(|| {
        let mut info = egui::WidgetInfo::new(egui_role(element.role()));
        info.selected = (element.widget() == Some(Widget::Switch)).then(|| value::flag(element.value.as_ref()));
        info
    });
    let _ = ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_label(element.label());
        match &element.value {
            Some(shown) => node.set_value(widgets::spoken(element, shown)),
            None => node.clear_value(),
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

/// The id of the node of an element, from its name: stable from one frame to the next, and from one run to the next.
pub fn element_id(parent: Id, name: &str) -> Id {
    parent.with(("labcraft-panel", name))
}

#[cfg(test)]
mod tests;
