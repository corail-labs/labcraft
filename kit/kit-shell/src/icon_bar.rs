//! A bar of icons at a side of the window (ide.md 2): a column with the views of an area at its top, those of another at its
//! bottom, and "…", which chooses the icons that it has. A click on an icon is said to the host, which shows the view or
//! folds its area; so is a drag of an icon, which the host makes a move of the view.

use egui::{Rect, Response, Sense, Vec2};
use kit_i18n::{tf, tl};

use crate::icon::{self, Icon};
use crate::key::Hover;
use crate::theme::Tokens;

/// The width of a bar.
pub const WIDTH: f32 = 44.0;
/// The side of a button, and of the icon in it.
const BUTTON: f32 = 34.0;
const ICON: f32 = 20.0;
const GAP: f32 = 8.0;
/// The least height of a button, when a low window has not the room of all of them.
const LEAST: f32 = 24.0;

/// A view that the bar serves.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    /// What tells it from the others of its bar, whatever the language of its name.
    pub id: String,
    pub icon: Icon,
    pub name: String,
    /// What it shows, in a sentence.
    pub says: String,
    /// The key that shows it.
    pub key: Option<String>,
    /// Whether the user sees the view: its icon is highlighted.
    pub shown: bool,
    /// Whether the user keeps its icon on the bar: checked in the list of "…". A view shown without it has its icon as long
    /// as it is shown.
    pub kept: bool,
    /// At the bottom of the bar, not at its top.
    pub bottom: bool,
    pub badge: Option<Badge>,
}

/// A number on an icon, and what it counts, for the readers of the screen (`3 errors`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Badge {
    pub count: u64,
    /// In the warning colour, not in red: nothing that it counts is an error.
    pub warn: bool,
    pub said: String,
}

impl Badge {
    /// What the badge writes: two digits at most.
    fn text(&self) -> String {
        if self.count > 99 { "99+".to_owned() } else { self.count.to_string() }
    }
}

/// What the bar asks for, an item by its place in the list given.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Answer {
    /// The icon was clicked.
    Clicked(usize),
    /// A drag of the icon started, from this widget.
    Dragged(usize, egui::Id),
    /// The other state was chosen for whether the bar keeps the icon.
    Kept(usize),
    /// `Reset the bar`.
    Reset,
}

/// Shows the bar in the whole of `ui`, named `name` for the readers of the screen. `reset`: whether an icon is off a bar.
pub fn show(ui: &mut egui::Ui, name: &str, items: &[Item], reset: bool) -> Option<Answer> {
    let room = ui.max_rect();
    let mut answer = None;
    // Under the icons, so that they take their own clicks.
    let ground = ui.interact(room, ui.scope_id().with("ground"), Sense::click());
    ground.widget_info(|| egui::WidgetInfo::labeled(egui::Role::GenericContainer, true, name));
    ground.context_menu(|ui| choose(ui, items, reset, &mut answer));
    let on_bar = |bottom: bool| items.iter().enumerate().filter(move |(_, item)| (item.kept || item.shown) && item.bottom == bottom);
    // In a low window they come closer, then get smaller: those of the bottom do not go over those of the top.
    let all = on_bar(false).count() + 1 + on_bar(true).count();
    let step = ((room.height() - GAP) / all as f32).clamp(LEAST, BUTTON + GAP);
    let side = BUTTON.min(step);
    let slot = |top: f32, nth: usize| {
        let centre = egui::pos2(room.center().x, top + GAP + side / 2.0 + nth as f32 * step);
        Rect::from_center_size(centre, Vec2::splat(side))
    };
    let from_bottom = room.bottom() - GAP - on_bar(true).count() as f32 * step;
    for (bottom, top) in [(false, room.top()), (true, from_bottom)] {
        for (nth, (at, item)) in on_bar(bottom).enumerate() {
            let response = one(ui, item, slot(top, nth));
            response.context_menu(|ui| choose(ui, items, reset, &mut answer));
            if response.clicked() {
                answer = Some(Answer::Clicked(at));
            } else if response.drag_started_by(egui::PointerButton::Primary) {
                answer = Some(Answer::Dragged(at, response.id));
            }
        }
    }
    let more = more(ui, name, slot(room.top(), on_bar(false).count()));
    egui::Popup::menu(&more).show(|ui| choose(ui, items, reset, &mut answer));
    answer
}

fn one(ui: &mut egui::Ui, item: &Item, rect: Rect) -> Response {
    let response = ui.interact(rect, ui.scope_id().with(("icon", item.id.as_str())), Sense::click_and_drag());
    let tokens = Tokens::of(ui.ctx());
    button(ui, &response, rect, item.icon, item.shown, &tokens);
    if let Some(badge) = &item.badge {
        let (ground, ink) = if badge.warn { (tokens.warn, tokens.on_warn) } else { (tokens.danger, tokens.on_danger) };
        let galley = ui.painter().layout_no_wrap(badge.text(), egui::FontId::proportional(10.0), ink);
        let size = Vec2::new((galley.size().x + 8.0).max(15.0), 15.0);
        let place = Rect::from_min_size(rect.max + Vec2::splat(3.0) - size, size);
        ui.painter().rect_filled(place, 7.5, ground);
        ui.painter().galley(place.center() - galley.size() / 2.0, galley, ink);
    }
    let said = match &item.badge {
        Some(badge) => format!("{}, {}", item.name, badge.said),
        None => item.name.clone(),
    };
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, item.shown, &said));
    Hover::new(&said, item.key.as_deref()).says(&item.says).on(response)
}

/// The ground of a button and its icon.
fn button(ui: &egui::Ui, response: &Response, rect: Rect, icon: Icon, shown: bool, tokens: &Tokens) {
    let radius = f32::from(crate::theme::RADIUS);
    if shown {
        ui.painter().rect_filled(rect, radius, tokens.accent_soft);
    } else if response.hovered() {
        ui.painter().rect_filled(rect, radius, tokens.hover);
    }
    if response.has_focus() {
        ui.painter().rect_stroke(rect, radius, egui::Stroke::new(1.5, tokens.accent), egui::StrokeKind::Inside);
    }
    let colour = if shown || response.hovered() { tokens.text } else { tokens.text_weak };
    icon::paint(ui, Rect::from_center_size(rect.center(), Vec2::splat(ICON)), icon, colour);
}

/// "…", after the views at the top of the bar.
fn more(ui: &mut egui::Ui, bar: &str, rect: Rect) -> Response {
    let response = ui.interact(rect, ui.scope_id().with("more"), Sense::click());
    button(ui, &response, rect, Icon::More, false, &Tokens::of(ui.ctx()));
    let name = tf!("Icons of the {bar}", bar = bar.to_lowercase());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
    response.on_hover_text(name)
}

/// The list of "…" and of a right click: each view of the bar, checked when the bar keeps its icon, then `Reset the bar`.
fn choose(ui: &mut egui::Ui, items: &[Item], reset: bool, answer: &mut Option<Answer>) {
    for (at, item) in items.iter().enumerate() {
        let mut kept = item.kept;
        if ui.checkbox(&mut kept, item.name.as_str()).clicked() {
            *answer = Some(Answer::Kept(at));
            ui.close();
        }
    }
    if !items.is_empty() {
        ui.separator();
    }
    if ui.add_enabled(reset, egui::Button::new(tl!("Reset the bar"))).clicked() {
        *answer = Some(Answer::Reset);
        ui.close();
    }
}
