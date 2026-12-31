//! The frame of a list opened on the canvas (notation 2.7): a search field, the lines, a foot, opened downward or upward
//! where there is room. Quick insertion ([`crate::insert`]) and the arms of an `events` ([`crate::arms`]) are both this
//! list, so they look and behave alike.

use egui::{Align2, Color32, FontId, Pos2, Rect, RichText, TextStyle, TextWrapMode, Ui, Vec2, WidgetText};

pub const ROW: f32 = 22.0;
pub const TITLE: f32 = 20.0;
/// The room of the rows is at most this high.
pub const MOST: f32 = 420.0;
/// What stands around the rows: the search field, the foot, the margins.
const AROUND: f32 = 88.0;

/// The rows under the search field of a type or value list. The area remembers the height of its last
/// search, so offer the rows their full height again, less the room the heading and field need on a small screen.
pub fn choices(ui: &Ui) -> egui::ScrollArea {
    let above = ui.cursor().top() - ui.min_rect().top();
    let margins = egui::Frame::popup(ui.style()).total_margin().sum().y;
    let room = (ui.ctx().content_rect().height() - above - margins).clamp(0.0, 280.0);
    egui::ScrollArea::vertical().max_height(room).min_scrolled_height(room)
}

/// A list to show.
pub struct Popup<'a> {
    pub id: &'static str,
    /// What it opens under, on the screen, or over when it opens upward, without covering it: a point, or a button.
    pub beside: Rect,
    pub width: f32,
    /// The room that its rows ask for, at least and at most: with less than the least below, it opens upward when there is
    /// more room above.
    pub least: f32,
    pub most: f32,
    /// What the search field says while it is empty.
    pub hint: &'a str,
    /// The line at the bottom, which stays whatever the search: its text, its key if it has one, whether it is chosen.
    pub foot: Option<(&'a str, Option<String>, bool)>,
    /// What the keys do, at the bottom right: each key and what it does.
    pub keys: &'a [(&'a str, &'a str)],
}

/// What a list says after a frame.
pub struct Shown {
    /// The search field.
    pub field: egui::Id,
    /// What is searched changed.
    pub typed: bool,
    /// The line at the bottom clicked.
    pub foot: bool,
    /// A click elsewhere, not on a dialog in front of the list: it closes the list.
    pub elsewhere: bool,
}

impl Popup<'_> {
    /// Draws the list, its rows by `rows`. `focused`: whether its search field took the keyboard already, at its first frame.
    pub fn show(self, ctx: &egui::Context, query: &mut String, focused: &mut bool, rows: impl FnOnce(&mut Ui)) -> Shown {
        let window = ctx.content_rect();
        let (below, above) = (window.max.y - self.beside.max.y - AROUND, self.beside.min.y - window.min.y - AROUND);
        let upward = below < self.least && above > below;
        let room = (if upward { above } else { below }).clamp(3.0 * ROW, MOST).min(self.most);
        let x = self.beside.min.x.min(window.max.x - self.width - 24.0).max(window.min.x);
        // Opened upward, it keeps its height, so that the search field does not move as the answers change.
        let (pivot, corner) =
            if upward { (Align2::LEFT_BOTTOM, Pos2::new(x, self.beside.min.y)) } else { (Align2::LEFT_TOP, Pos2::new(x, self.beside.max.y)) };
        // The first frame still sees the click that opened the list, a right-click or the entry of a menu.
        let first = !*focused;
        let (mut typed, mut foot_clicked) = (false, false);
        let area = egui::Area::new(egui::Id::unique(self.id)).order(egui::Order::Foreground).pivot(pivot).fixed_pos(corner);
        let area = area.show(ctx, |ui| {
            let popup = egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_width(self.width);
                let before = query.clone();
                let field = ui.add(egui::TextEdit::singleline(query).hint_text(self.hint).desired_width(f32::INFINITY));
                if !*focused {
                    focus(ctx, field.id);
                    *focused = true;
                }
                typed = *query != before;
                // `min_scrolled_height`: an area is drawn in the room it took at its last frame, where a list cut short by a
                // search would otherwise keep its few rows for good.
                let scroll = egui::ScrollArea::vertical().max_height(room).min_scrolled_height(room).auto_shrink([false, !upward]);
                scroll.show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    rows(ui);
                });
                ui.separator();
                ui.horizontal(|ui| {
                    if let Some((text, key, chosen)) = self.foot {
                        let button = egui::Button::selectable(chosen, text);
                        let button = if let Some(key) = key { button.shortcut_text(key) } else { button };
                        foot_clicked = ui.add(button).clicked();
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        kit_shell::key::legend(ui, self.keys);
                    });
                });
                field.id
            });
            popup.inner
        });
        let elsewhere = !first && labcraft_editor::sources::clicked_elsewhere(ctx, &area.response);
        Shown { field: area.inner, typed, foot: foot_clicked, elsewhere }
    }
}

/// Gives the keyboard to the search field: an arrow on the next frame is already the list's, and never moves the focus.
pub fn focus(ctx: &egui::Context, field: egui::Id) {
    ctx.memory_mut(|memory| memory.request_focus_with_filter(field, labcraft_editor::sources::ARROWS));
}

/// The line chosen among `count` once Down or Up is read, round from an end to the other.
pub fn step(chosen: usize, count: usize, (down, up): (bool, bool)) -> usize {
    let last = count.saturating_sub(1);
    let chosen = if down && chosen >= last { 0 } else { chosen + usize::from(down) };
    let chosen = if up { chosen.checked_sub(1).unwrap_or(last) } else { chosen };
    chosen.min(last)
}

/// The title of what follows: nothing chooses it.
pub fn title(ui: &mut Ui, title: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), TITLE), egui::Sense::hover());
    let font = FontId::proportional(11.0);
    ui.painter().text(rect.left_bottom() + Vec2::new(4.0, -3.0), Align2::LEFT_BOTTOM, title, font, ui.visuals().weak_text_color());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, title));
    response
}

/// The room of a line that can be chosen, its ground, and its response, named `title` for a screen reader.
pub fn row(ui: &mut Ui, chosen: bool, title: &str) -> (Rect, egui::Response) {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), egui::Sense::click());
    if ui.is_rect_visible(rect) && (chosen || response.hovered()) {
        let visuals = ui.visuals();
        let fill = if chosen { visuals.selection.bg_fill } else { visuals.widgets.hovered.weak_bg_fill };
        ui.painter().rect_filled(rect, 3.0, fill);
    }
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, chosen, title));
    (rect, response)
}

/// A row of two columns, which can be chosen: `main` at its left, in `ink`, and `side` at its right, small and weak, each
/// cut to its room. Both show whole on hover when one is cut, or always with `explain`.
pub fn two_columns(ui: &mut Ui, chosen: bool, (main, side): (&str, &str), ink: Color32, explain: bool) -> egui::Response {
    let (rect, response) = row(ui, chosen, main);
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let cut = |ui: &Ui, text: RichText, room: f32| WidgetText::from(text).into_galley(ui, Some(TextWrapMode::Truncate), room, TextStyle::Monospace);
    let of = cut(ui, RichText::new(side).font(FontId::proportional(11.0)), rect.width() * 0.5);
    let right = Align2::RIGHT_CENTER.anchor_size(Pos2::new(rect.max.x - 8.0, rect.center().y), of.size());
    let left = cut(ui, RichText::new(main).monospace().size(13.0), right.min.x - rect.min.x - 20.0);
    let whole = explain || left.elided || of.elided;
    ui.painter().galley(right.min, of, ui.visuals().weak_text_color());
    ui.painter().galley(Pos2::new(rect.min.x + 12.0, rect.center().y) - Vec2::new(0.0, left.size().y / 2.0), left, ink);
    if whole { response.on_hover_text(format!("{main}  {side}")) } else { response }
}
