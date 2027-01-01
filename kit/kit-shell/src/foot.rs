//! A panel at the foot of another, folded or shown (ide.md 4, "The help"): a line under what is above it, a header that folds it, and its
//! body. Its height is a part of the room of the two, which the user changes by dragging the line, and never depends on what
//! it holds: a longer body scrolls.

use egui::{Align, CursorIcon, EventFilter, Id, Key, Rect, RichText, Role, Sense, Stroke, StrokeKind, UiBuilder, WidgetInfo};
use kit_i18n::tf;

use crate::theme::Tokens;
use crate::{key, lines};

/// The height of the header, all that shows of a panel folded.
pub const HEADER: f32 = 30.0;
/// The part of the room that the panel takes until the user drags its line, and that a double click on it gives back.
pub const PART: f32 = 0.4;
/// The least heights of what is above, and of the panel shown.
const LEAST_ABOVE: f32 = 120.0;
const LEAST: f32 = 90.0;
/// What the pointer takes of the line, and the room of the chevron.
const GRIP: f32 = 6.0;
const CHEVRON: f32 = 16.0;
/// A room narrower than this shows no text.
const LEAST_TEXT: f32 = 16.0;
/// How far an arrow scrolls the body.
const STEP: f32 = 40.0;

/// The panel, at one frame.
pub struct Foot<'a> {
    pub title: &'a str,
    /// What it speaks of now, after its title.
    pub about: &'a str,
    /// What tells its body from another that says the same about: each starts from its top.
    pub page: Id,
    /// The key that gives it the keyboard.
    pub key: Option<&'a str>,
    pub folded: bool,
    /// The part of the room that it takes when it is shown.
    pub part: f32,
    /// The widget that has the keyboard for the whole panel.
    pub id: Id,
    /// How far what the panel is in keeps its content from its edges: the line goes to the edges.
    pub margin: f32,
}

/// What the user did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Answer {
    /// A click on the header: the panel folds, or shows again.
    Turned,
    /// The line dragged, or put back at [`PART`] by a double click: the part of the room from now on.
    Sized(f32),
}

/// How long the keyboard asked for waits for the panel to be drawn, in seconds: its window may come first.
const WAIT: f64 = 1.0;

/// The keyboard that a key of the host gives to a panel, and back: [`Foot::id`] names the panel.
#[derive(Debug, Default)]
pub struct Keyboard {
    /// The panel that it was asked for, and when.
    asked: Option<(Id, f64)>,
    /// The widget that had the keyboard before the panel took it.
    before: Option<Id>,
}

impl Keyboard {
    /// The key was pressed for the panel `id`, at the time `now`.
    pub fn ask(&mut self, id: Id, now: f64) {
        self.asked = Some((id, now));
    }

    /// Gives the keyboard to the panel `id`, about to be drawn in `ui`, when it was asked for, or gives it back to what had it when the
    /// panel has it already. A text field keeps it, and so does a text of the host that is no field of egui (`typing`): nothing of
    /// what is typed is lost.
    pub fn follow(&mut self, ui: &egui::Ui, id: Id, now: f64, typing: bool) {
        let Some((_, since)) = self.asked.take_if(|(asked, _)| *asked == id) else { return };
        if now - since > WAIT {
            return;
        }
        let focused = ui.memory(|memory| memory.focused());
        if focused == Some(id) {
            ui.memory_mut(|memory| match self.before.take() {
                Some(before) => memory.request_focus(before),
                None => memory.surrender_focus(id),
            });
        } else if !typing && !ui.ctx().text_edit_focused() {
            self.before = focused;
            ui.memory_mut(|memory| memory.request_focus(id));
        }
        ui.ctx().request_repaint();
    }
}

/// Where the parts are, and what the user did.
pub struct Shown {
    pub above: Rect,
    /// None while the panel is folded.
    pub body: Option<Rect>,
    pub answer: Option<Answer>,
}

/// The height of the panel in a room `room` high: its part, both kept at their least heights, and at least its header.
fn height(room: f32, folded: bool, part: f32) -> f32 {
    if folded { HEADER.min(room) } else { (room * part).max(LEAST).min(room - LEAST_ABOVE).max(HEADER.min(room)) }
}

/// The title of the panel and what it speaks of, in `room`.
fn title(ui: &mut egui::Ui, foot: &Foot<'_>, room: Rect, tokens: &Tokens) {
    let mut inside = ui.new_child(UiBuilder::new().max_rect(room).layout(egui::Layout::left_to_right(Align::Center)));
    inside.spacing_mut().item_spacing.x = 6.0;
    inside.add(egui::Label::new(RichText::new(foot.title).strong()).truncate().selectable(false).sense(Sense::empty()));
    if !foot.about.is_empty() {
        inside
            .add(egui::Label::new(RichText::new(foot.about).monospace().color(tokens.text_weak)).truncate().selectable(false).sense(Sense::empty()));
    }
}

/// Draws the line and the header of the panel at the foot of the whole room of `ui`. The host then draws what is above, and
/// the body with [`body`].
pub fn show(ui: &mut egui::Ui, foot: &Foot<'_>) -> Shown {
    let room = ui.available_rect_before_wrap();
    let tokens = Tokens::of(ui.ctx());
    let top = room.bottom() - height(room.height(), foot.folded, foot.part);
    let header = Rect::from_min_max(egui::pos2(room.left(), top), egui::pos2(room.right(), (top + HEADER).min(room.bottom())));
    let mut answer = None;

    let response = ui.interact(header, foot.id.with("header"), Sense::click());
    lines::ground(ui.painter(), header.shrink2(egui::vec2(0.0, 3.0)), (false, response.hovered(), response.has_focus()), &tokens);
    lines::chevron(ui.painter(), egui::pos2(header.left() + CHEVRON / 2.0, header.center().y), !foot.folded, tokens.text_weak);
    let capped = foot.key.map_or(0.0, |key| key::paint_at_end(ui, key, header, header.width() / 2.0));
    let text =
        Rect::from_min_max(egui::pos2(header.left() + CHEVRON + 4.0, header.top()), egui::pos2(header.right() - capped - 6.0, header.bottom()));
    // A panel too narrow for a letter shows the mark alone.
    if text.width() >= LEAST_TEXT {
        title(ui, foot, text, &tokens);
    }
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, foot.title));
    ui.ctx().accesskit_node_builder(response.id, |node| node.set_expanded(!foot.folded));
    if response.clicked() {
        answer = Some(Answer::Turned);
    }

    let across = room.x_range().expand(foot.margin);
    let mut stroke = Stroke::new(1.0, tokens.border);
    if !foot.folded {
        let grip = Rect::from_x_y_ranges(room.x_range(), top - GRIP / 2.0..=top + GRIP / 2.0);
        let line = ui.interact(grip, foot.id.with("line"), Sense::click_and_drag());
        line.widget_info(|| WidgetInfo::labeled(Role::Splitter, true, tf!("Height of {title}", title = foot.title)));
        if line.hovered() || line.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
            stroke = Stroke::new(2.0, tokens.accent);
        }
        if line.double_clicked() {
            answer = Some(Answer::Sized(PART));
        } else if line.dragged()
            && let Some(pointer) = line.interact_pointer_pos()
            && room.height() >= LEAST_ABOVE + LEAST
        {
            let wanted = (room.bottom() - pointer.y).clamp(LEAST, room.height() - LEAST_ABOVE);
            answer = Some(Answer::Sized(wanted / room.height()));
        }
    }
    ui.painter().hline(across, top, stroke);
    ui.advance_cursor_after_rect(room);
    let body = Rect::from_min_max(header.left_bottom(), room.max);
    Shown { above: Rect::from_min_max(room.min, egui::pos2(room.right(), top - GRIP / 2.0)), body: (!foot.folded).then_some(body), answer }
}

/// Draws the body in `room`, as [`show`] gives it: it scrolls, by the arrows too while the panel has the keyboard, and starts from its
/// top for each `page`. The widget `foot.id` takes the keyboard for the whole panel, which a ring says.
pub fn body(ui: &mut egui::Ui, foot: &Foot<'_>, room: Rect, add: impl FnOnce(&mut egui::Ui)) {
    let taker = ui.interact(room, foot.id, Sense::focusable_noninteractive());
    taker.widget_info(|| WidgetInfo::labeled(Role::Label, true, format!("{} {}", foot.title, foot.about)));
    let has_it = ui.memory(|memory| memory.has_focus(foot.id));
    let mut scrolled = 0.0;
    if has_it {
        ui.memory_mut(|memory| {
            memory.set_focus_lock_filter(foot.id, EventFilter { vertical_arrows: true, ..EventFilter::default() });
        });
        let page = (room.height() - STEP).max(STEP);
        while let Some((key, _, _)) = lines::next_key(ui, &[]) {
            scrolled += match key {
                Key::ArrowDown => -STEP,
                Key::ArrowUp => STEP,
                Key::PageDown => -page,
                Key::PageUp => page,
                Key::End => -1e6,
                Key::Home => 1e6,
                _ => 0.0,
            };
        }
    }
    let mut inside = ui.new_child(UiBuilder::new().max_rect(room));
    inside.shrink_clip_rect(room);
    egui::ScrollArea::vertical().id_salt((foot.id, foot.page)).auto_shrink([false, false]).min_scrolled_height(0.0).show(&mut inside, |ui| {
        if scrolled != 0.0 {
            ui.scroll_with_delta_animation(egui::vec2(0.0, scrolled), egui::style::ScrollAnimation::none());
        }
        add(ui);
    });
    if has_it {
        let ring = room.with_min_y(room.top() - HEADER).expand2(egui::vec2(foot.margin - 3.0, -1.0));
        ui.painter().rect_stroke(ring, f32::from(crate::theme::RADIUS), Stroke::new(1.5, Tokens::of(ui.ctx()).accent), StrokeKind::Inside);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Worked out by hand: the part of the room, 90 points at least for the panel and 120 for what is above, and the header
    /// alone in a room too low for both, or folded.
    #[test]
    fn the_panel_and_what_is_above_keep_their_least_heights() {
        for (room, folded, part, expected) in [
            (600.0, false, 0.5, 300.0),
            (600.0, false, 0.05, 90.0),
            (600.0, false, 0.95, 480.0),
            (600.0, true, 0.5, HEADER),
            (180.0, false, 0.5, 60.0),
            (130.0, false, 0.5, HEADER),
            (20.0, false, 0.5, 20.0),
            (0.0, true, 0.5, 0.0),
        ] {
            assert_eq!(height(room, folded, part), expected, "{room} {folded} {part}");
        }
    }
}
