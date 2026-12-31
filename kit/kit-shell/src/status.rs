//! The status bar (ide.md 2): short segments on the left (the file shown) and on the right (where a run would go, the
//! colour by type, the zoom), and between them the middle, which says one thing at a time (a message, the gestures under
//! the pointer, the last step). A segment may be tinted with the warning colour of the theme. A segment with a command runs it when clicked; one with a menu opens it, with
//! a slider beside its entries where it has one.

use egui::text::{LayoutJob, TextWrapping};
use egui::{Rect, Response, RichText, Role, Sense, TextStyle, Vec2, WidgetInfo};
use serde_json::Value;

use crate::icon::{self, Icon};
use crate::theme::Tokens;

/// A segment of the bar.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Segment {
    pub text: String,
    pub hover: Option<String>,
    /// What a click runs, by its id; none, the segment only says.
    pub command: Option<String>,
    /// Tinted with the warning colour of the theme, for what the user must not miss (the status bar only).
    pub warn: bool,
    /// In the top bar, a click opens a menu under the segment: the bar answers its command with where it is.
    pub opens: bool,
    /// In the status bar, a click opens these entries, in place of running `command`.
    pub menu: Vec<Entry>,
    /// Along the left side of that menu.
    pub slider: Option<Slider>,
    /// In the middle of the status bar, a mark in the warning colour before the text: a refusal.
    pub alert: bool,
    /// That mark and the text in the colour of an error.
    pub error: bool,
}

/// An entry of the menu of a segment: its text, its key, and the command it runs, with its parameters.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub text: String,
    pub key: Option<String>,
    pub command: String,
    pub params: Value,
    /// Its value on the slider of the menu: it stands beside its mark there. The entries that have one come first, from the
    /// largest to the smallest.
    pub at: Option<f32>,
}

/// The slider of the menu of a segment, a value from `least` at the bottom to `most` at the top, 1 for 100 %, each doubling
/// the same length.
#[derive(Clone, Debug, PartialEq)]
pub struct Slider {
    /// What names it for the readers of the screen.
    pub name: String,
    pub value: f32,
    pub least: f32,
    pub most: f32,
    /// Where a drag stops lightly.
    pub stop: f32,
    /// What a change runs, with the new value as its parameter `param`.
    pub command: String,
    pub param: String,
}

impl Entry {
    pub fn new(text: impl Into<String>, key: Option<String>, command: impl Into<String>, params: Value) -> Entry {
        Entry { text: text.into(), key, command: command.into(), params, at: None }
    }

    /// Beside `value` on the slider of the menu.
    pub fn at(mut self, value: f32) -> Entry {
        self.at = Some(value);
        self
    }
}

impl Segment {
    pub fn new(text: impl Into<String>) -> Segment {
        Segment { text: text.into(), ..Segment::default() }
    }

    pub fn hover(mut self, hover: impl Into<String>) -> Segment {
        self.hover = Some(hover.into());
        self
    }

    pub fn command(mut self, id: impl Into<String>) -> Segment {
        self.command = Some(id.into());
        self
    }

    /// Tinted with the warning colour of the theme.
    pub fn warn(mut self) -> Segment {
        self.warn = true;
        self
    }

    /// A click opens a menu under it (the top bar).
    pub fn opens(mut self) -> Segment {
        self.opens = true;
        self
    }

    /// A mark in the warning colour before the text (the middle of the status bar).
    pub fn alert(mut self) -> Segment {
        self.alert = true;
        self
    }

    /// A mark before the text, both in the colour of an error (the middle of the status bar).
    pub fn error(mut self) -> Segment {
        self.error = true;
        self.alert()
    }

    /// A click opens these entries (the status bar).
    pub fn menu(mut self, entries: Vec<Entry>) -> Segment {
        self.menu = entries;
        self
    }

    /// A slider along the left side of the menu.
    pub fn slider(mut self, slider: Slider) -> Segment {
        self.slider = Some(slider);
        self
    }
}

/// The middle of the bar, which shows one thing at a time: the first that there is, in the order of the fields.
#[derive(Clone, Debug, Default)]
pub struct Middle {
    /// What was just said, and its number: another number is another message, announced even with the same words.
    pub message: Option<(u64, Segment)>,
    /// A line of gestures: the modifiers held have their caps (`Alt+drag: branch`). Not announced.
    pub gestures: Option<Segment>,
    /// What was done last. Announced when it changes, not when it shows again.
    pub last: Option<Segment>,
    /// The bar of another window announces what was done last: this one shows it, and says nothing.
    pub quiet: bool,
}

/// What the user does with the bar.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Answer {
    /// The command of the segment or of the entry clicked, with its parameters (`null` for a segment).
    pub clicked: Option<(String, Value)>,
    /// The pointer is over the message.
    pub held: bool,
}

/// The least room in which the middle shows something.
const LEAST: f32 = 32.0;
/// The side of the mark of a refusal, and the space after it.
const MARK: f32 = 14.0;
const MARK_GAP: f32 = 5.0;
/// The slider of a menu, in points: its least width, that of its track, the radius of its handle and the ring around it, the length
/// of a doubling, which is also the height of an entry beside it, and how close to its stop a drag stops.
const SLIDER: f32 = 18.0;
const TRACK: f32 = 4.0;
const HANDLE: f32 = 7.0;
const RING: f32 = 2.0;
const DOUBLING: f32 = 23.0;
const STOP: f32 = 4.0;

/// Shows the bar in `ui`, a bottom panel. The middle takes the room that the two sides leave, and is cut there.
pub fn show(ui: &mut egui::Ui, left: &[Segment], middle: &Middle, right: &[Segment]) -> Answer {
    let mut answer = Answer::default();
    let clicked = &mut answer.clicked;
    let held = &mut answer.held;
    // The same whatever the sides hold: an element that changes, not another one.
    let id = ui.scope_id();
    let centre = ui.max_rect().center().x;
    ui.horizontal(|ui| {
        // As high with nothing to say as with a segment to click: what is above does not move.
        ui.set_min_height(ui.spacing().interact_size.y);
        for (at, segment) in left.iter().enumerate() {
            if at > 0 {
                ui.separator();
            }
            let asked = one(ui, segment);
            *clicked = clicked.take().or(asked);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            for (at, segment) in right.iter().rev().enumerate() {
                if at > 0 {
                    ui.separator();
                }
                // Each segment is drawn, whatever one before it asks: a drag of a slider asks at every frame.
                let asked = one(ui, segment);
                *clicked = clicked.take().or(asked);
            }
            let speaks = middle.message.is_some() || middle.gestures.is_some() || middle.last.is_some();
            if speaks && !right.is_empty() && ui.available_width() > LEAST {
                ui.separator();
            }
            let room = ui.available_rect_before_wrap();
            let builder = egui::UiBuilder::new().max_rect(room).layout(egui::Layout::left_to_right(egui::Align::Center));
            ui.scope_builder(builder, |ui| {
                if speaks && !left.is_empty() && ui.available_width() > LEAST {
                    ui.separator();
                }
                let room = ui.available_rect_before_wrap();
                let gestures = middle.gestures.as_ref().filter(|_| middle.message.is_none());
                if let Some((number, message)) = &middle.message {
                    let response = say(ui, id.with(("message", number)), message, room, centre, false);
                    announce(ui, id.with(("message", number)));
                    *held = response.hovered();
                    if response.clicked() {
                        *clicked = message.command.clone().map(|command| (command, Value::Null));
                    }
                }
                if let Some(gestures) = gestures
                    && room.width() > LEAST
                {
                    let wide = crate::key::gestures_width(ui, &gestures.text);
                    let place = placed(room, centre, wide);
                    let builder = egui::UiBuilder::new().max_rect(place).layout(egui::Layout::left_to_right(egui::Align::Center));
                    let response = ui.scope_builder(builder, |ui| crate::key::gestures(ui, &gestures.text)).inner;
                    hover(response, gestures, wide > room.width());
                }
                if let Some(last) = &middle.last {
                    let hidden = middle.message.is_some() || gestures.is_some();
                    say(ui, id.with("last"), last, room, centre, hidden);
                    if !middle.quiet {
                        announce(ui, id.with("last"));
                    }
                }
            });
        });
    });
    answer
}

/// The width that the segments of the two sides take in the bar, with a line after each.
pub fn width<'a>(ui: &egui::Ui, segments: impl IntoIterator<Item = &'a Segment>) -> f32 {
    /// As `egui::Separator` takes it by default.
    const LINE: f32 = 6.0;
    let font = TextStyle::Small.resolve(ui.style());
    let around = LINE + 2.0 * ui.spacing().item_spacing.x;
    let text = |segment: &Segment| ui.painter().layout_no_wrap(segment.text.clone(), font.clone(), egui::Color32::PLACEHOLDER).size().x;
    segments.into_iter().map(|segment| text(segment) + around).sum()
}

/// Where something `width` wide goes in `room`: at the centre of the bar where it can.
fn placed(room: Rect, centre: f32, width: f32) -> Rect {
    let width = width.min(room.width());
    let left = (centre - width / 2.0).min(room.right() - width).max(room.left());
    Rect::from_x_y_ranges(left..=left + width, room.y_range())
}

/// The readers of the screen announce the element `id` when its text changes.
fn announce(ui: &egui::Ui, id: egui::Id) {
    ui.ctx().accesskit_node_builder(id, |node| node.set_live(egui::accesskit::Live::Polite));
}

/// Says `segment` in `room`, on one line, cut where the room ends; with no room for a text, its mark alone, whose hover says
/// it. `hidden`, or with no room at all, it is only there for the readers of the screen, so that it is not announced again
/// when it shows again.
fn say(ui: &mut egui::Ui, id: egui::Id, segment: &Segment, room: Rect, centre: f32, hidden: bool) -> Response {
    let text = segment.text.replace(['\r', '\n'], " ");
    let mark = if segment.alert { MARK + MARK_GAP } else { 0.0 };
    let mark_alone = segment.alert && room.width() <= LEAST;
    let hidden = hidden || room.width() <= if mark_alone { MARK } else { LEAST };
    let colour = if segment.error { ui.visuals().error_fg_color } else { ui.visuals().text_color() };
    let mut job = LayoutJob::simple_singleline(text, TextStyle::Small.resolve(ui.style()), colour);
    job.wrap = TextWrapping::truncate_at_width((room.width() - mark).max(0.0));
    let galley = ui.painter().layout_job(job);
    let rect = if hidden {
        Rect::from_min_size(room.left_center(), Vec2::ZERO)
    } else {
        placed(room, centre, if mark_alone { MARK } else { galley.size().x + mark })
    };
    let sense = if segment.command.is_some() && !hidden { Sense::click() } else { Sense::hover() };
    let response = ui.interact(rect, id, sense);
    let role = if segment.command.is_some() { Role::Button } else { Role::Label };
    response.widget_info(|| WidgetInfo::labeled(role, true, &segment.text));
    if hidden {
        return response;
    }
    if segment.alert {
        let place = Rect::from_center_size(egui::pos2(rect.left() + MARK / 2.0, rect.center().y), Vec2::splat(MARK));
        icon::paint(ui, place, Icon::Problems, if segment.error { colour } else { ui.visuals().warn_fg_color });
    }
    if mark_alone {
        return hover(response, segment, true);
    }
    let elided = galley.elided;
    let at = egui::pos2(rect.left() + mark, rect.center().y - galley.size().y / 2.0);
    if segment.command.is_some() && (response.hovered() || response.has_focus()) {
        let line = at.y + galley.size().y;
        ui.painter().hline(at.x..=at.x + galley.size().x, line, egui::Stroke::new(1.0, colour));
    }
    ui.painter().galley(at, galley, colour);
    hover(response, segment, elided)
}

/// What the hover of a part of the middle says: its whole text when the bar cuts it, then its own sentence.
fn hover(response: Response, segment: &Segment, cut: bool) -> Response {
    if !cut && segment.hover.is_none() {
        return response;
    }
    response.on_hover_ui(|ui| {
        if cut {
            ui.label(segment.text.as_str());
        }
        if let Some(hover) = &segment.hover {
            ui.label(hover.as_str());
        }
    })
}

fn one(ui: &mut egui::Ui, segment: &Segment) -> Option<(String, Value)> {
    let mut text = RichText::new(&segment.text).small();
    if segment.warn {
        text = text.color(ui.visuals().warn_fg_color);
    }
    let mut response =
        if segment.command.is_some() || !segment.menu.is_empty() { ui.add(egui::Button::new(text).frame(false)) } else { ui.label(text) };
    if let Some(hover) = &segment.hover {
        response = response.on_hover_text(hover.as_str());
    }
    if segment.menu.is_empty() {
        return segment.command.clone().filter(|_| response.clicked()).map(|command| (command, Value::Null));
    }
    // A click on an entry closes the menu; one on the slider leaves it open.
    let menu = egui::Popup::menu(&response).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        let Some(slider) = &segment.slider else { return entries(ui, &segment.menu) };
        let (beside, under) = segment.menu.split_at(segment.menu.partition_point(|entry| entry.at.is_some()));
        let asked = slide(ui, slider, beside);
        if !under.is_empty() {
            ui.separator();
        }
        let chosen = entries(ui, under);
        asked.or(chosen)
    });
    menu.and_then(|menu| menu.inner)
}

/// The entries of a menu, one under the other: what the one clicked runs.
fn entries(ui: &mut egui::Ui, entries: &[Entry]) -> Option<(String, Value)> {
    let mut chosen = None;
    for entry in entries {
        chosen = line(ui, entry).or(chosen);
    }
    chosen
}

fn line(ui: &mut egui::Ui, entry: &Entry) -> Option<(String, Value)> {
    let mut button = egui::Button::new(entry.text.as_str());
    if let Some(key) = &entry.key {
        button = button.shortcut_text(key.as_str());
    }
    if !ui.add(button).clicked() {
        return None;
    }
    ui.close();
    Some((entry.command.clone(), entry.params.clone()))
}

/// The slider of a menu, each entry of `beside` at the height of its mark: what a drag, a key or a click runs.
fn slide(ui: &mut egui::Ui, slider: &Slider, beside: &[Entry]) -> Option<(String, Value)> {
    let tokens = Tokens::of(ui.ctx());
    let width = ui.text_style_height(&TextStyle::Body).max(SLIDER);
    // `egui::Slider` ends its rail at the radius of a round handle, which it takes from its width.
    let end = width / 2.5;
    let mut asked = None;
    ui.horizontal_top(|ui| {
        let mut value = slider.value;
        let drawn = ui.vertical(|ui| {
            // Room for the upper half of an entry at the top of the slider.
            ui.add_space(DOUBLING / 2.0 - end);
            ui.spacing_mut().interact_size.y = width;
            ui.spacing_mut().slider_width = DOUBLING * (slider.most / slider.least).log2() + 2.0 * end;
            // egui gives the rail and the handle one colour: both are painted below.
            let widgets = &mut ui.visuals_mut().widgets;
            for visuals in [&mut widgets.inactive, &mut widgets.hovered, &mut widgets.active] {
                visuals.bg_fill = egui::Color32::TRANSPARENT;
                visuals.fg_stroke = egui::Stroke::NONE;
            }
            let rail = egui::Slider::new(&mut value, slider.least..=slider.most).vertical().logarithmic(true).show_value(false);
            ui.add(rail.handle_shape(egui::style::HandleShape::Circle))
        });
        let drawn = drawn.inner;
        let height = |value: f32| drawn.rect.bottom() - end - DOUBLING * (value / slider.least).log2();
        // `egui::Slider` also takes the position of the pointer on the frame of its release.
        if drawn.interact_pointer_pos().is_some() && (height(value) - height(slider.stop)).abs() < STOP {
            value = slider.stop;
        }
        ui.ctx().accesskit_node_builder(drawn.id, |node| {
            node.set_label(slider.name.as_str());
            node.set_value(format!("{:.0} %", value * 100.0));
        });
        if drawn.changed() && (value - slider.value).abs() > f32::EPSILON {
            let mut params = serde_json::Map::new();
            params.insert(slider.param.clone(), Value::from(value));
            asked = Some((slider.command.clone(), Value::Object(params)));
        }
        let middle = drawn.rect.center().x;
        let track = Rect::from_x_y_ranges(middle - TRACK / 2.0..=middle + TRACK / 2.0, height(slider.most)..=height(slider.least));
        ui.painter().rect_filled(track, TRACK / 2.0, tokens.edge);
        let handle = egui::pos2(middle, height(value));
        ui.painter().circle_filled(handle, HANDLE, tokens.raised);
        ui.painter().circle_filled(handle, HANDLE - RING, tokens.accent);
        if drawn.has_focus() {
            ui.painter().circle_stroke(handle, HANDLE, egui::Stroke::new(1.5, tokens.accent));
        }
        let ink = egui::Stroke::new(1.0, ui.visuals().weak_text_color());
        for at in beside.iter().filter_map(|entry| entry.at) {
            ui.painter().hline(drawn.rect.right()..=drawn.rect.right() + 4.0, height(at), ink);
        }
        ui.with_layout(egui::Layout::top_down_justified(egui::Align::Min), |ui| {
            let spacing = ui.spacing_mut();
            spacing.item_spacing.y = 0.0;
            spacing.button_padding.y = 0.0;
            spacing.interact_size.y = DOUBLING;
            for entry in beside {
                let top = entry.at.map_or(0.0, height) - DOUBLING / 2.0;
                ui.add_space((top - ui.cursor().top()).max(0.0));
                asked = line(ui, entry).or(asked.take());
            }
        });
    });
    asked
}
