//! The panel outside a run, which the developer edits (ide.md 3): a click selects an element, a drag moves the selection
//! on the grid of 8, the handles of the element selected alone resize it, a drag on the ground selects what its rectangle
//! touches, a kind dragged from the `Palette` drops a new element, and the keys of the canvas select and move (notation
//! 2.6). Each gesture comes back as an [`Intent`]; the host makes it a `panel.*` command or `view.select`, and F2 and
//! Delete are its keys. The selection
//! is the host's, given at each frame; a move or a resize asked is shown where it lands until the host gives the elements
//! back changed, or [`Panel::cancel`] says it was refused.

use egui::{DragAndDrop, Event, EventFilter, Id, Key, Modifiers, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use labcraft_diagram::DraggedElement;
use labcraft_types::panel::{GAP, OTHER_LEAST, OTHER_SIZE, Size};

use crate::behind::{Behind, in_front, taken};
use crate::{Element, Hosted, Intent, Look, Panel, Theme, display_list, element_id, paint, place_size, widgets};

/// The grid of the editor (spec 11.5).
const GRID: i64 = GAP;
/// A move by the keys: by the grid, or by 64 with Shift (notation 2.6).
const KEY_STEP: i64 = 8;
const KEY_STEP_LONG: i64 = 64;
/// Presses of the keys of a move closer than this make one move, one step of the history (notation 2.6).
const RUN_SECONDS: f64 = 1.0;
/// The side of a handle, and the band around it that takes the pointer.
const HANDLE: f32 = 7.0;
const HANDLE_GRAB: f32 = 12.0;

/// The keys that the panel keeps while it has the keyboard.
const KEYS: EventFilter = EventFilter { horizontal_arrows: true, vertical_arrows: true, tab: true, escape: true };

/// A kind dragged from the `Palette` of the view `Panel`: the payload of egui's drag and drop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dragged {
    pub kind: &'static str,
    pub control: bool,
}

/// Which edge of the element selected a handle drags.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grip {
    Right,
    Bottom,
    Corner,
}

impl Grip {
    const ALL: [Grip; 3] = [Grip::Right, Grip::Bottom, Grip::Corner];

    /// Where its handle is on the box of the element.
    fn at(self, rect: Rect) -> Pos2 {
        match self {
            Grip::Right => pos2(rect.max.x, rect.center().y),
            Grip::Bottom => pos2(rect.center().x, rect.max.y),
            Grip::Corner => rect.max,
        }
    }

    fn cursor(self) -> egui::CursorIcon {
        match self {
            Grip::Right => egui::CursorIcon::ResizeHorizontal,
            Grip::Bottom => egui::CursorIcon::ResizeVertical,
            Grip::Corner => egui::CursorIcon::ResizeNwSe,
        }
    }
}

/// A change of places that a gesture makes or has asked for.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Change {
    /// `elements` names first the one grabbed, which lands on the grid.
    Move {
        elements: Vec<String>,
        by: (i64, i64),
    },
    Resize {
        element: String,
        size: (i64, i64),
    },
}

impl Change {
    fn intent(&self) -> Intent {
        match self {
            Change::Move { elements, by } => Intent::Move { elements: elements.clone(), by: *by },
            Change::Resize { element, size } => Intent::Resize { element: element.clone(), size: *size },
        }
    }

    /// An element as it is once the change is made; none for one that the change leaves where it is.
    fn applied(&self, element: &Element) -> Option<Element> {
        let mut changed = element.clone();
        match self {
            Change::Move { elements, by } if elements.contains(&element.name) => {
                changed.place.x = changed.place.x.saturating_add(by.0);
                changed.place.y = changed.place.y.saturating_add(by.1);
            }
            Change::Resize { element: name, size } if *name == element.name => {
                changed.place.size = Size { width: size.0, height: size.1 };
            }
            _ => return None,
        }
        Some(changed)
    }
}

/// A gesture of the editor in progress.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Gesture {
    /// The selection dragged.
    Move {
        change: Change,
        from: Pos2,
    },
    /// A handle dragged.
    Resize {
        change: Change,
        grip: Grip,
        from: Pos2,
    },
    Rectangle {
        from: Pos2,
        to: Pos2,
        adding: bool,
    },
    /// Presses of the keys of a move, gathered into one move until a pause: `pressed` is how far the keys went, and the
    /// change lands the first element on the grid, as a drag does.
    Keys {
        change: Change,
        pressed: (i64, i64),
        last: f64,
    },
}

impl Gesture {
    fn change(&self) -> Option<&Change> {
        match self {
            Gesture::Move { change, .. } | Gesture::Resize { change, .. } | Gesture::Keys { change, .. } => Some(change),
            Gesture::Rectangle { .. } => None,
        }
    }
}

/// A change asked of the host, and the places the elements had when it was asked: it is shown while they have them.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Asked {
    change: Change,
    places: Vec<labcraft_types::panel::Rect>,
}

impl Asked {
    /// Whether the host gives the elements as they were when the change was asked: not yet changed, not refused.
    fn waits(&self, elements: &[Element]) -> bool {
        self.places.len() == elements.len() && self.places.iter().zip(elements).all(|(place, element)| *place == element.place)
    }
}

/// The field of the name of an element, open in place over its label: after a drop, or on F2.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Naming {
    element: String,
    text: String,
    focused: bool,
    /// The host enters it at the next frame that shows it.
    entered: bool,
    behind: Behind,
}

/// The menu of an element right-clicked, while it is open.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Menu {
    element: String,
    /// What it acts on: the selection when it holds the element, else the element alone.
    on: Vec<String>,
}

impl Panel {
    /// Shows the panel to edit it, outside a run, with `selected` the elements of the selection of the host. A control is
    /// not operated: a press selects it. The response is that of the ground, which has the keyboard of the panel. `menu`: the
    /// entries of the menu that a right click on an element opens, given the elements that it acts on, and whether one is chosen;
    /// an element outside the selection is selected first. `diagram`: the function, and where its diagram is on the screen, when
    /// it shows beside the panel: a drag goes on there as a [`DraggedElement`], which names the element grabbed, and moves
    /// nothing.
    pub fn edit(
        &mut self,
        ui: &mut Ui,
        elements: &[Element],
        theme: Theme,
        selected: &[String],
        diagram: Option<(&str, Rect)>,
        menu: impl FnOnce(&mut Ui, &[String]) -> bool,
    ) -> (Vec<Intent>, egui::Response) {
        self.held = None;
        self.typed = None;
        self.open = None;
        let now = ui.input(|input| input.time);
        let mut intents = Vec::new();
        // What the host gave back changed: a change asked is in the elements now, or was refused.
        if self.asked.as_ref().is_some_and(|asked| !asked.waits(elements)) {
            self.asked = None;
        }
        // Escape goes to the payload of a drag before the keys of the panel.
        if DragAndDrop::aborted_by_escape(ui.ctx()) && matches!(self.gesture, Some(Gesture::Move { .. })) {
            self.gesture = None;
        }
        // The elements that a gesture or a change asked moves, as they will be: those alone are copied, not a whole panel
        // whose `chart` may hold a long history.
        let change = self.gesture.as_ref().and_then(Gesture::change).or(self.asked.as_ref().map(|asked| &asked.change)).cloned();
        let changed: Vec<Element> = change.iter().flat_map(|change| elements.iter().filter_map(|element| change.applied(element))).collect();
        let shown: Vec<&Element> =
            elements.iter().map(|element| changed.iter().find(|moved| moved.name == element.name).unwrap_or(element)).collect();
        let (panel_size, zero) = crate::bounds(shown.iter().copied());
        // The panel takes the room left, so that a drop and a rectangle reach past its elements.
        let room = ui.available_size().max(panel_size);
        let (ground, ground_response) = ui.allocate_exact_size(room, Sense::click_and_drag());
        let origin = ground.min + zero;
        let rect_of = |element: &Element| Rect::from_min_size(origin + element.corner(), place_size(element));
        let ground_id = ground_response.id;
        let modifiers = ui.input(|input| input.modifiers);
        let adding = modifiers.shift || modifiers.command;

        // The elements, top to bottom then left to right, each a target of the pointer.
        let mut order = shown.clone();
        order.sort_by_key(|element| (element.place.y, element.place.x));
        let mut pressed: Option<&Element> = None;
        let mut clicked: Option<&Element> = None;
        // The right button opens menus, and drags nothing.
        let right = ui.input(|input| input.pointer.secondary_down());
        let mut under_menu = None;
        for element in &order {
            let response = ui.interact(rect_of(element), element_id(ui.scope_id(), &element.name), Sense::click_and_drag());
            crate::accessible(ui, &response, element, (None, None));
            if response.drag_started() && !right {
                pressed = Some(element);
            }
            if response.clicked() {
                clicked = Some(element);
            }
            if response.secondary_clicked() {
                let kept = selected.contains(&element.name);
                let on = if kept { selected.to_vec() } else { vec![element.name.clone()] };
                if !kept {
                    intents.push(Intent::Select(on.clone()));
                }
                ui.memory_mut(|memory| memory.request_focus(ground_id));
                self.menu = Some(Menu { element: element.name.clone(), on });
            }
            if self.menu.as_ref().is_some_and(|menu| menu.element == element.name) {
                under_menu = Some(response);
            }
        }
        // The handles of the element selected alone, over it.
        let mut grabbed = None;
        if let [one] = selected
            && let Some(element) = shown.iter().find(|element| element.name == *one)
        {
            for grip in Grip::ALL {
                let at = Rect::from_center_size(grip.at(rect_of(element)), Vec2::splat(HANDLE_GRAB));
                let response = ui.interact(at, ground_id.with(("grip", grip as u8)), Sense::drag());
                if response.hovered() || response.dragged() {
                    ui.ctx().set_cursor_icon(grip.cursor());
                }
                if response.drag_started() && !right {
                    grabbed = Some((element, grip));
                }
            }
        }
        let (pointer, from, released, press) = ui.input(|input| {
            let pointer = &input.pointer;
            (pointer.interact_pos(), pointer.press_origin().unwrap_or_default(), pointer.any_released(), pointer.any_pressed())
        });
        if ground_response.clicked() || ground_response.drag_started() || pressed.is_some() || clicked.is_some() {
            ui.memory_mut(|memory| memory.request_focus(ground_id));
        }

        // A press ends a run of the keys at once, so that its move is asked before a drag starts.
        if press && let Some(Gesture::Keys { last, .. }) = &mut self.gesture {
            *last = f64::NEG_INFINITY;
        }
        // A gesture starts; a move or a resize waits for the one asked to come back, since it starts from the places the host
        // gives.
        let waiting = self.asked.is_some();
        if let Some((element, grip)) = grabbed.filter(|_| !waiting) {
            let size = (element.place.size.width, element.place.size.height);
            self.gesture = Some(Gesture::Resize { change: Change::Resize { element: element.name.clone(), size }, grip, from });
        } else if let Some(element) = pressed {
            let name = element.name.clone();
            let elements = if selected.contains(&name) {
                // The one grabbed first, then the rest of the selection.
                std::iter::once(name.clone()).chain(selected.iter().filter(|other| **other != name).cloned()).collect()
            } else {
                intents.push(Intent::Select(vec![name.clone()]));
                vec![name]
            };
            if !waiting {
                self.gesture = Some(Gesture::Move { change: Change::Move { elements, by: (0, 0) }, from });
                if let Some((function, _)) = diagram {
                    DragAndDrop::set_payload(ui.ctx(), DraggedElement { function: function.to_owned(), element: element.name.clone() });
                }
            }
        } else if ground_response.drag_started() && !right {
            self.gesture = Some(Gesture::Rectangle { from, to: from, adding });
        }

        // A gesture goes on, or ends: a change that ends is asked of the host.
        let mut ends = None;
        match &mut self.gesture {
            Some(Gesture::Move { change: Change::Move { elements: moving, by }, from }) => {
                // Over the diagram, the element stays where it was: the drop there is the canvas's.
                let here = pointer.filter(|pointer| !diagram.is_some_and(|(_, area)| area.contains(*pointer)));
                *by = here.map(|pointer| landing(elements, moving, pointer - *from)).unwrap_or((0, 0));
                if released {
                    ends = Some((*by != (0, 0)).then(|| Change::Move { elements: moving.clone(), by: *by }));
                }
            }
            Some(Gesture::Resize { change: Change::Resize { element, size }, grip, from }) => {
                let start = elements.iter().find(|shown| shown.name == *element).map(|shown| shown.place.size);
                if let (Some(start), Some(pointer)) = (start, pointer) {
                    *size = resized(elements, element, start, *grip, pointer - *from);
                }
                if released {
                    let changed = start.is_some_and(|start| (start.width, start.height) != *size);
                    ends = Some(changed.then(|| Change::Resize { element: element.clone(), size: *size }));
                }
            }
            Some(Gesture::Rectangle { from, to, adding }) => {
                *to = pointer.unwrap_or(*from);
                if released {
                    let area = Rect::from_two_pos(*from, *to);
                    let touched = order.iter().filter(|element| rect_of(element).intersects(area)).map(|element| element.name.clone());
                    let kept = if *adding { selected.to_vec() } else { Vec::new() };
                    intents.push(Intent::Select(merged(kept, touched)));
                    ends = Some(None);
                }
            }
            Some(Gesture::Keys { change, last, .. }) => {
                if now - *last > RUN_SECONDS {
                    // Keys that come back to where they started ask nothing.
                    ends = Some(Some(change.clone()).filter(|change| !matches!(change, Change::Move { by: (0, 0), .. })));
                } else {
                    ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(RUN_SECONDS - (now - *last)));
                }
            }
            _ => {}
        }
        if let Some(change) = ends {
            self.gesture = None;
            if let Some(change) = change {
                intents.push(change.intent());
                self.asked = Some(Asked { change, places: elements.iter().map(|element| element.place).collect() });
            }
        }

        // A click selects, Shift or Ctrl adds to the selection or takes away from it; on the ground, it clears it.
        if let Some(element) = clicked {
            let name = element.name.clone();
            let chosen = match adding {
                true if selected.contains(&name) => selected.iter().filter(|other| **other != name).cloned().collect(),
                true => merged(selected.to_vec(), [name]),
                false => vec![name],
            };
            intents.push(Intent::Select(chosen));
        } else if ground_response.clicked() && !adding && !selected.is_empty() {
            intents.push(Intent::Select(Vec::new()));
        }

        // A kind from the `Palette`: its ghost is the element itself, on the grid, and the release drops it.
        let dragged = DragAndDrop::payload::<Dragged>(ui.ctx());
        let over = pointer.filter(|pointer| ground.contains(*pointer) && ui.rect_contains_pointer(ground));
        let ghost = dragged.as_deref().zip(over).map(|(dragged, pointer)| {
            let size = default_size(dragged.kind);
            let corner = pointer - origin - vec2(size.width as f32, size.height as f32) / 2.0;
            let at = (snap(corner.x).max(0), snap(corner.y).max(0));
            (ghost_element(dragged, at, size), at)
        });
        if let Some((ghost, at)) = &ghost
            && released
            && DragAndDrop::take_payload::<Dragged>(ui.ctx()).is_some()
        {
            intents.push(Intent::Drop { kind: ghost.kind.clone(), control: ghost.control, at: *at });
        }

        if self.menu.is_some() {
            // The menu has the keys: Escape closes it and leaves the selection.
            ui.memory_mut(|memory| memory.set_focus_lock_filter(ground_id, KEYS));
        } else if ground_response.has_focus() {
            self.keys(ui, ground_id, (elements, &order), selected, now, &mut intents);
        }

        // Drawn: the ground, the elements, the selection and its handles, the rectangle, the ghost.
        let painter = ui.painter_at(ground);
        painter.rect_filled(ground, 0.0, theme.color("panel.fill"));
        let texts = paint::has_fonts(&painter);
        for element in &shown {
            paint::paint(&painter, origin + element.corner(), &display_list(element, Look::default()), (theme, texts));
        }
        let stroke = theme.color("select.stroke");
        for element in shown.iter().filter(|element| selected.contains(&element.name)) {
            let rect = rect_of(element);
            painter.rect_stroke(rect.expand(2.0), 2.0, Stroke::new(1.5, stroke), StrokeKind::Outside);
            if selected.len() == 1 {
                for grip in Grip::ALL {
                    let handle = Rect::from_center_size(grip.at(rect), Vec2::splat(HANDLE));
                    painter.rect_filled(handle, 1.0, theme.color("panel.fill"));
                    painter.rect_stroke(handle, 1.0, Stroke::new(1.5, stroke), StrokeKind::Inside);
                }
            }
        }
        if let Some(Gesture::Rectangle { from, to, .. }) = &self.gesture {
            let area = Rect::from_two_pos(*from, *to);
            painter.rect_filled(area, 0.0, stroke.gamma_multiply(0.12));
            painter.rect_stroke(area, 0.0, Stroke::new(1.0, stroke), StrokeKind::Inside);
        }
        if let Some((ghost, _)) = &ghost {
            let mut faded = painter.clone();
            faded.set_opacity(0.6);
            paint::paint(&faded, origin + ghost.corner(), &display_list(ghost, Look::default()), (theme, texts));
            painter.rect_stroke(rect_of(ghost), 2.0, Stroke::new(1.0, stroke), StrokeKind::Outside);
        }
        self.show_menu(ui, ground_id, under_menu, menu);
        if let Some(naming) = self.naming.take() {
            self.naming = self.name_field(ui, origin, &shown, naming, &mut intents);
        }
        (intents, ground_response)
    }

    /// The menu open on the element of `response`, its entries drawn by `menu`. Closed, by an entry or by Escape, the keyboard is
    /// back on the panel: a click on an entry takes it.
    fn show_menu(&mut self, ui: &Ui, ground: Id, response: Option<egui::Response>, menu: impl FnOnce(&mut Ui, &[String]) -> bool) {
        let Some((on, response)) = self.menu.take().zip(response) else { return };
        let mut chosen = false;
        let shown = response.context_menu(|ui| chosen = menu(ui, &on.on)).is_some();
        if chosen || (shown && ui.input(|input| input.key_pressed(Key::Escape))) {
            ui.memory_mut(|memory| memory.request_focus_with_filter(ground, KEYS));
        } else if shown {
            self.menu = Some(on);
        }
    }

    /// Opens the field of the name of `element`, in place over its label, holding `text` selected: its name after a drop
    /// (ide.md 3) or on F2, the text typed when the host refused it.
    pub fn name(&mut self, element: &str, text: &str) {
        self.naming = Some(Naming { element: element.to_owned(), text: text.to_owned(), focused: false, entered: false, behind: Behind::default() });
    }

    /// Whether the field of a name is open: the keys of the window then type into it.
    pub fn is_naming(&self) -> bool {
        self.naming.is_some()
    }

    /// The field of a name holds a text typed and not written yet.
    pub fn typing(&self) -> bool {
        self.naming.as_ref().is_some_and(|naming| naming.text.trim() != naming.element)
    }

    /// Enters the field of a name at the next frame that shows it, with what is typed by then, as Enter does; `false` takes
    /// that back, when no frame showed it.
    pub fn enter_name(&mut self, enter: bool) {
        if let Some(naming) = &mut self.naming {
            naming.entered = enter;
        }
    }

    /// The field of a name is about to be entered ([`Panel::enter_name`]).
    pub fn entering(&self) -> bool {
        self.naming.as_ref().is_some_and(|naming| naming.entered)
    }

    /// A move or a resize asked was refused: the elements go back to the places the host gives.
    pub fn cancel(&mut self) {
        self.asked = None;
    }

    /// The gesture in progress, as `view.get_state` names it (commands.md 9.1): `rectangle`, `move`, `resize`, `field`.
    pub fn gesture(&self) -> Option<&'static str> {
        match (&self.gesture, &self.naming) {
            (_, Some(_)) => Some("field"),
            (Some(Gesture::Rectangle { .. }), _) => Some("rectangle"),
            (Some(Gesture::Move { .. } | Gesture::Keys { .. }), _) => Some("move"),
            (Some(Gesture::Resize { .. }), _) => Some("resize"),
            (None, None) => None,
        }
    }

    /// The keys of the canvas on the panel that has the focus (notation 2.6): Tab and Shift+Tab go through the elements in
    /// the order of their places, the arrows select the nearest element that way, Ctrl and an arrow move the selection by 8
    /// (by 64 with Shift), and Escape drops the gesture in progress, or else clears the selection. `elements` are the host's,
    /// `order` as they are shown.
    fn keys(&mut self, ui: &Ui, ground: Id, (elements, order): (&[Element], &[&Element]), selected: &[String], now: f64, intents: &mut Vec<Intent>) {
        ui.memory_mut(|memory| {
            memory.set_focus_lock_filter(ground, KEYS);
        });
        let keys: Vec<(Key, Modifiers)> = ui.input(|input| {
            input
                .events
                .iter()
                .filter_map(|event| if let Event::Key { key, pressed: true, modifiers, .. } = event { Some((*key, *modifiers)) } else { None })
                .collect()
        });
        for (key, modifiers) in keys {
            let step = if modifiers.shift { KEY_STEP_LONG } else { KEY_STEP };
            let direction = match key {
                Key::ArrowLeft => Some((-1, 0)),
                Key::ArrowRight => Some((1, 0)),
                Key::ArrowUp => Some((0, -1)),
                Key::ArrowDown => Some((0, 1)),
                _ => None,
            };
            match (key, direction) {
                // A move waits for the one asked to come back, as a drag does.
                (_, Some((dx, dy))) if modifiers.command && !selected.is_empty() && self.asked.is_none() => {
                    let (moving, pressed) = match self.gesture.take() {
                        Some(Gesture::Keys { change: Change::Move { elements, .. }, pressed, .. }) => (elements, pressed),
                        _ => (selected.to_vec(), (0, 0)),
                    };
                    let pressed = (pressed.0 + dx * step, pressed.1 + dy * step);
                    let by = landing(elements, &moving, vec2(pressed.0 as f32, pressed.1 as f32));
                    self.gesture = Some(Gesture::Keys { change: Change::Move { elements: moving, by }, pressed, last: now });
                }
                (_, Some(_)) if modifiers.command => {}
                (_, Some(direction)) => {
                    if let Some(next) = nearest(order, selected, direction) {
                        intents.push(Intent::Select(vec![next]));
                    }
                }
                (Key::Tab, None) => {
                    let at = order.iter().position(|element| selected.last() == Some(&element.name));
                    let count = order.len();
                    let next = match at {
                        _ if count == 0 => None,
                        Some(at) if modifiers.shift => Some((at + count - 1) % count),
                        Some(at) => Some((at + 1) % count),
                        None if modifiers.shift => Some(count - 1),
                        None => Some(0),
                    };
                    if let Some(element) = next.and_then(|next| order.get(next)) {
                        intents.push(Intent::Select(vec![element.name.clone()]));
                    }
                }
                (Key::Escape, None) if self.gesture.is_some() => self.gesture = None,
                (Key::Escape, None) if !selected.is_empty() => intents.push(Intent::Select(Vec::new())),
                _ => {}
            }
        }
    }

    /// The field of a name, over the label of its element: Enter, [`Panel::enter_name`], or the focus that leaves it, but
    /// for a dialog (ide.md 2), renames the element when the name changed; Escape closes it and keeps the name.
    fn name_field(&mut self, ui: &mut Ui, origin: Pos2, shown: &[&Element], mut naming: Naming, intents: &mut Vec<Intent>) -> Option<Naming> {
        let element = shown.iter().find(|element| element.name == naming.element)?;
        let width = (element.place.size.width as f32).max(96.0);
        let rect = Rect::from_min_size(origin + element.corner() - vec2(0.0, 2.0), vec2(width, widgets::LABEL + 4.0));
        let id = element_id(ui.scope_id(), &element.name).with("name");
        let edit = egui::TextEdit::singleline(&mut naming.text).id(id).desired_width(width).font(egui::TextStyle::Body);
        // An Escape of the frame in which the field takes the keyboard back was pressed for what was in front.
        let waited = naming.behind.shut_out(ui, id);
        let (response, left) = naming.behind.put(ui, rect, edit);
        // A name refused, which opens the field again with the text typed, leaves the keyboard to the search of the command palette
        // or of a list in use.
        let refused = !naming.focused && naming.text != naming.element;
        let front = in_front(ui) && !(refused && taken(ui));
        if front && !naming.focused {
            response.request_focus();
            naming.behind.select_all(ui, id, &naming.text);
            naming.focused = true;
            return Some(naming);
        }
        // Whether it has the keyboard or not: egui takes the keyboard away from a field whose view was not shown for a moment.
        if front && !waited && ui.input(|input| input.key_pressed(Key::Escape)) {
            return None;
        }
        if naming.entered {
            response.surrender_focus();
        }
        if naming.entered || left {
            let name = naming.text.trim();
            if !name.is_empty() && name != naming.element {
                intents.push(Intent::Rename { element: naming.element.clone(), name: name.to_owned() });
            }
            return None;
        }
        Some(naming)
    }
}

/// `kept`, then each of `added` that it does not hold.
fn merged(mut kept: Vec<String>, added: impl IntoIterator<Item = String>) -> Vec<String> {
    for name in added {
        if !kept.contains(&name) {
            kept.push(name);
        }
    }
    kept
}

/// To the nearest point of the grid.
fn snap(units: f32) -> i64 {
    let grid = GRID as f32;
    ((units / grid).round() * grid) as i64
}

/// How far a drag of `dragged` moves the elements: the first one named lands on the grid, the others by as much, as
/// `panel.move` does (commands.md 9.9).
fn landing(elements: &[Element], moving: &[String], dragged: Vec2) -> (i64, i64) {
    let Some(first) = moving.first().and_then(|first| elements.iter().find(|element| element.name == *first)) else { return (0, 0) };
    let (x, y) = (first.place.x as f32 + dragged.x, first.place.y as f32 + dragged.y);
    (snap(x).saturating_sub(first.place.x), snap(y).saturating_sub(first.place.y))
}

/// The size a handle gives: on the grid, at least the least size of the kind (spec 11.5).
fn resized(elements: &[Element], name: &str, start: Size, grip: Grip, dragged: Vec2) -> (i64, i64) {
    let least = elements.iter().find(|element| element.name == name).and_then(Element::kind).map_or(OTHER_LEAST, |kind| kind.least);
    let width = if grip == Grip::Bottom { start.width } else { snap(start.width as f32 + dragged.x).max(least.width) };
    let height = if grip == Grip::Right { start.height } else { snap(start.height as f32 + dragged.y).max(least.height) };
    (width, height)
}

fn default_size(kind: &str) -> Size {
    labcraft_types::panel::kind(kind).map_or(OTHER_SIZE, |kind| kind.size)
}

/// The element that a drop would add, drawn as the ghost.
fn ghost_element(dragged: &Dragged, (x, y): (i64, i64), size: Size) -> Element {
    let mut element = crate::sample(dragged.kind, dragged.control, size);
    element.place.x = x;
    element.place.y = y;
    element
}

/// The element nearest the one selected last, in `direction`: among those whose centre lies that way, the nearest by the
/// distance along the direction plus twice the distance across it. With nothing selected, the first in the order.
fn nearest(order: &[&Element], selected: &[String], (dx, dy): (i64, i64)) -> Option<String> {
    let center = |element: &Element| {
        let place = element.place;
        (place.x as f32 + place.size.width as f32 / 2.0, place.y as f32 + place.size.height as f32 / 2.0)
    };
    let Some(from) = selected.last().and_then(|last| order.iter().find(|element| element.name == *last)) else {
        return order.first().map(|element| element.name.clone());
    };
    let (fx, fy) = center(from);
    order
        .iter()
        .filter(|element| element.name != from.name)
        .filter_map(|element| {
            let (x, y) = center(element);
            let (along, across) = if dx != 0 { ((x - fx) * dx as f32, (y - fy).abs()) } else { ((y - fy) * dy as f32, (x - fx).abs()) };
            (along > 0.0).then_some((along + 2.0 * across, element))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, element)| element.name.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(name: &str, x: i64, y: i64) -> Element {
        Element { name: name.to_owned(), ..ghost_element(&Dragged { kind: "numeric", control: true }, (x, y), Size { width: 144, height: 48 }) }
    }

    /// The first element grabbed lands on the grid, from a place off it; worked out by hand: 3 + 10 = 13, nearest 16.
    #[test]
    fn a_drag_lands_the_first_element_on_the_grid() {
        let elements = [at("a", 3, 0), at("b", 0, 56)];
        assert_eq!(landing(&elements, &["a".to_owned(), "b".to_owned()], vec2(10.0, 3.0)), (13, 0));
        assert_eq!(landing(&elements, &["b".to_owned()], vec2(-3.0, 13.0)), (0, 16));
    }

    /// A handle never makes an element smaller than the least size of its kind: (64, 40) for a `numeric` (spec 11.5).
    #[test]
    fn a_handle_stops_at_the_least_size() {
        let elements = [at("a", 0, 0)];
        let start = Size { width: 144, height: 48 };
        assert_eq!(resized(&elements, "a", start, Grip::Corner, vec2(-200.0, -200.0)), (64, 40));
        assert_eq!(resized(&elements, "a", start, Grip::Right, vec2(21.0, 50.0)), (168, 48));
        assert_eq!(resized(&elements, "a", start, Grip::Bottom, vec2(50.0, 13.0)), (144, 64));
    }

    /// The arrows go to the nearest element that way; with nothing selected, to the first in the order.
    #[test]
    fn the_arrows_go_to_the_nearest_element() {
        let (a, b, c) = (at("a", 0, 0), at("b", 160, 0), at("c", 0, 56));
        let order = [&a, &b, &c];
        assert_eq!(nearest(&order, &["a".to_owned()], (1, 0)), Some("b".to_owned()));
        assert_eq!(nearest(&order, &["a".to_owned()], (0, 1)), Some("c".to_owned()));
        assert_eq!(nearest(&order, &["a".to_owned()], (-1, 0)), None);
        assert_eq!(nearest(&order, &[], (0, 1)), Some("a".to_owned()));
    }
}
