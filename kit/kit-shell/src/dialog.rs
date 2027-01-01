//! A dialog: the line of its title, its place, the edges of its controls, and its room and that of its last row: it stays in its window, which may be as narrow
//! as a column (ide.md 9).

use kit_i18n::tl;

use crate::theme::{RADIUS, Tokens};

/// The room kept between a dialog and the edges of its window, its margins included.
const AROUND: f32 = 32.0;

/// Between a title, or a field, and its help.
pub const TIGHT: f32 = 4.0;
/// Between two rows of a group.
pub const ROW: f32 = 6.0;
/// Between two groups.
pub const GROUP: f32 = 12.0;
/// Between the content of a dialog and its row of buttons.
pub const FOOTER: f32 = 16.0;
/// Inside the edges of a dialog.
pub const MARGIN: f32 = 16.0;
/// Above the line of the title of a dialog, and at the right of its cross: with the room that this line has around its words and
/// around the cross, what is seen is about [`MARGIN`] from the edges.
pub(crate) const TITLE_MARGIN: f32 = 8.0;
/// The size of the title of a dialog.
pub const TITLE: f32 = 16.0;
/// The size of the title of a group.
pub const GROUP_TITLE: f32 = 15.0;

/// Adds the room that `gap` still needs after what the style puts between two widgets.
pub fn gap(ui: &mut egui::Ui, gap: f32) {
    ui.add_space((gap - ui.spacing().item_spacing.y).max(0.0));
}

/// The frame of a dialog that follows the layout rules: that of a popup, with [`MARGIN`] inside, less above its [`title`].
pub fn frame(ctx: &egui::Context) -> egui::Frame {
    let margin = egui::Margin { top: egui::Margin::from(TITLE_MARGIN).top, ..egui::Margin::from(MARGIN) };
    egui::Frame::popup(&ctx.global_style()).inner_margin(margin)
}

/// The room for the content of a dialog with [`frame`]: `most` wide and `share` of the height of its window, and in a small
/// window all that its margins leave.
pub fn room(ctx: &egui::Context, most: f32, share: f32) -> egui::Vec2 {
    let screen = ctx.content_rect().size();
    let left = screen - egui::Vec2::splat(AROUND / 2.0) - egui::vec2(2.0 * MARGIN, TITLE_MARGIN + MARGIN);
    // Under 520 points of height, a share of it would leave too little for a page that scrolls.
    let height = if screen.y < 520.0 { left.y } else { (screen.y * share).min(left.y) };
    egui::vec2(most.min(left.x), height).max(egui::Vec2::ZERO)
}

/// The width of a dialog that is `most` wide where the window has the room.
pub fn width(ctx: &egui::Context, most: f32) -> f32 {
    most.min(ctx.content_rect().width() - AROUND).max(0.0)
}

/// Shows `modal` with what `add` puts in it, its controls with [`edges`].
pub fn show<T>(ctx: &egui::Context, modal: egui::Modal, add: impl FnOnce(&mut egui::Ui) -> T) -> egui::ModalResponse<T> {
    modal.show(ctx, |ui| {
        edges(ui);
        add(ui)
    })
}

/// The controls drawn next in `ui`, which has the ground of a dialog, get an edge that is seen on it ([`Tokens::edge`]).
pub fn edges(ui: &mut egui::Ui) {
    let edge = Tokens::of(ui.ctx()).edge;
    let widgets = &mut ui.visuals_mut().widgets;
    for state in [&mut widgets.inactive, &mut widgets.hovered, &mut widgets.open] {
        state.bg_stroke.color = edge;
    }
}

/// A ring in the accent colour around the control that has the keyboard, brought into view when it gets it: the edge that the
/// style gives it is that of a control at rest in another colour, which is hardly seen.
pub fn ring(ui: &egui::Ui, response: &egui::Response) {
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    if response.has_focus() {
        let stroke = egui::Stroke::new(2.0, Tokens::of(ui.ctx()).accent);
        ui.painter().rect_stroke(response.rect.expand(2.0), f32::from(RADIUS) + 2.0, stroke, egui::StrokeKind::Inside);
    }
}

/// Where a dialog is: at the centre of its window as it opens, then where a drag of its [`title`] leaves it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Place {
    /// From the centre of the window.
    moved: egui::Vec2,
    /// `moved` as the drag began.
    from: egui::Vec2,
}

impl Place {
    /// The area of the dialog `id`, named `name`: whole in its window, also once the window is smaller.
    pub fn area(&mut self, ctx: &egui::Context, id: egui::Id, name: &str) -> egui::Area {
        // Not drawn yet, it is at the centre.
        if let Some(rect) = ctx.memory(|memory| memory.area_rect(id)) {
            let most = ((ctx.content_rect().size() - rect.size()) / 2.0).max(egui::Vec2::ZERO);
            self.moved = self.moved.clamp(-most, most);
        }
        egui::Modal::default_area(id).anchor(egui::Align2::CENTER_CENTER, self.moved).accessible_name(name)
    }

    /// Follows a drag that begins in `handle`.
    fn follow(&mut self, ui: &egui::Ui, handle: egui::Rect) {
        let response = ui.interact(handle, ui.scope_id().with("move the dialog"), egui::Sense::DRAG);
        if response.drag_started_by(egui::PointerButton::Primary) {
            self.from = self.moved;
        }
        // From where the drag began, so that the dialog is under the pointer again when it comes back from beyond an edge.
        if response.dragged_by(egui::PointerButton::Primary)
            && let Some(dragged) = response.total_drag_delta()
        {
            self.moved = self.from + dragged;
            ui.ctx().request_repaint();
        }
    }
}

/// The first line of a dialog: its title, cut with `…` when it is too long, and at its right end the cross that closes it: whether it was pressed. A drag of the
/// line, or of the margin around it, moves the dialog.
pub fn title(ui: &mut egui::Ui, title: &str, place: &mut Place) -> bool {
    title_line(ui, title, true, |ui, handle| place.follow(ui, handle))
}

/// [`title`], with its cross or not; `follow` takes the drag of the handle it is given.
pub(crate) fn title_line(ui: &mut egui::Ui, title: &str, crossed: bool, follow: impl FnOnce(&egui::Ui, egui::Rect)) -> bool {
    let line = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(ui.available_width(), ui.spacing().interact_size.y));
    // Before the cross, which is over it.
    follow(ui, egui::Rect::from_min_max(line.min - egui::vec2(MARGIN, TITLE_MARGIN), line.max + egui::vec2(MARGIN, 0.0)));
    ui.horizontal(|ui| {
        ui.set_max_width((line.width() - line.height()).max(0.0));
        // Selectable, its words would take the drag.
        ui.add(egui::Label::new(egui::RichText::new(title).strong().size(TITLE)).selectable(false).truncate());
    });
    if !crossed {
        return false;
    }
    // Partly in the margin, which must not make the dialog wider: a child that its parent does not count.
    let corner = egui::Rect::from_min_max(line.min, line.max + egui::vec2(MARGIN - TITLE_MARGIN, 0.0));
    let mut end = ui.new_child(egui::UiBuilder::new().max_rect(corner).layout(egui::Layout::right_to_left(egui::Align::Center)));
    // Not named as the button `Close` of the last row, so that a reader of the screen tells them apart.
    let cross = crate::icon::button(&mut end, crate::icon::Icon::Close, true, tl!("Close (Esc)"));
    ring(&end, &cross);
    cross.clicked()
}

/// Adds `text` in at most `most` points, cut with `…` and whole on hover: the width it took.
pub fn cut(ui: &mut egui::Ui, text: egui::RichText, most: f32) -> f32 {
    let label = ui.scope(|ui| {
        ui.set_max_width(most.max(0.0));
        ui.add(egui::Label::new(text).truncate())
    });
    label.inner.rect.width()
}

/// The keyboard of a dialog: its first field takes it as the dialog opens, and what had it before has it again once the dialog is
/// closed.
#[derive(Clone, Copy, Debug, Default)]
pub struct Keyboard {
    /// The frames before the first field takes it, once: at the first one, a field behind the dialog does not know yet that a
    /// dialog is in front of it.
    enter: Option<u8>,
    before: Option<egui::Id>,
    /// What had it before is known: a dialog in a window of its own is drawn a frame or more after what is behind it lost it.
    known: bool,
}

impl Keyboard {
    /// The dialog opens. `again`: it was open already, and still gives the keyboard back to what had it before.
    pub fn open(&mut self, again: bool) {
        self.enter = Some(if again { 0 } else { 1 });
        self.known &= again;
    }

    /// Before the dialog is drawn: what is behind it loses the keyboard from its second frame on.
    pub fn before(&mut self, ctx: &egui::Context) {
        if !std::mem::replace(&mut self.known, true) {
            self.before = ctx.memory(|memory| memory.focused());
        }
    }

    /// The dialog goes to another window: its first field takes the keyboard there.
    pub fn moves(&mut self) {
        self.enter.get_or_insert(0);
    }

    /// Follows `field`, the first one of the dialog.
    pub fn enter(&mut self, field: &egui::Response) {
        self.enter = match self.enter {
            Some(0) => {
                field.request_focus();
                None
            }
            Some(frames) => {
                field.ctx.request_repaint();
                Some(frames - 1)
            }
            None => None,
        };
    }

    /// The dialog closes. Its button pressed by a key would else keep the keyboard one frame more, and [`Keyboard::give_back`]
    /// leave it there.
    pub fn close(&self, ctx: &egui::Context) {
        ctx.memory_mut(|memory| {
            if let Some(focused) = memory.focused() {
                memory.surrender_focus(focused);
            }
        });
    }

    /// Gives the keyboard back, at the first frame without the dialog: egui keeps it from what was behind the dialog until then.
    /// What took it meanwhile keeps it.
    pub fn give_back(&mut self, ctx: &egui::Context) {
        if let Some(before) = self.before.take() {
            ctx.memory_mut(|memory| {
                if memory.focused().is_none() {
                    memory.request_focus(before);
                }
            });
        }
    }
}

/// Under this width, what a dialog has side by side goes one under the other.
const NARROW: f32 = 400.0;

/// Whether the dialog that `ui` draws is in a window as narrow as a column.
pub fn is_narrow(ui: &egui::Ui) -> bool {
    ui.available_width() < NARROW
}

/// The last row of a dialog whose buttons fit on one line whatever the width of its window: `add` draws each of `buttons`, the main
/// one first, which is the last of the row. They sit at its right end, and Tab goes through them from left to right.
pub fn end<B: Copy>(ui: &mut egui::Ui, buttons: &[B], add: impl FnMut(&mut egui::Ui, B)) {
    ui.horizontal(|ui| at_end(ui, buttons, add));
}

/// The last row of a dialog: `add` draws each button, those at the `start` of the row from the left, those at its `end` with the
/// main one first, which is the last of the row. In a narrow window each has a line, the main one first. Tab goes through them as
/// they read.
pub fn buttons<B: Copy>(ui: &mut egui::Ui, start: &[B], end: &[B], mut add: impl FnMut(&mut egui::Ui, B)) {
    if is_narrow(ui) {
        ui.vertical(|ui| {
            for &button in end.iter().chain(start) {
                add(ui, button);
            }
        });
        return;
    }
    ui.horizontal(|ui| {
        for &button in start {
            add(ui, button);
        }
        at_end(ui, end, add);
    });
}

/// Draws `buttons` at the right end of a row, the first one the rightmost. Tab follows the order in which egui gets the widgets, so
/// they are added from left to right, from where their width in the last pass says that they start. With no last pass, they are not
/// seen in this one.
fn at_end<B: Copy>(ui: &mut egui::Ui, buttons: &[B], mut add: impl FnMut(&mut egui::Ui, B)) {
    let row = ui.available_rect_before_wrap();
    let id = egui::Id::unique(("dialog-end", ui.layer_id()));
    let before: Option<f32> = ui.data(|data| data.get_temp(id));
    let left = before.map_or(row.left(), |width| row.right() - width);
    let place = egui::Rect::from_min_max(egui::pos2(left, row.top()), row.max);
    let layout = egui::Layout::left_to_right(egui::Align::Center);
    let mut group = ui.new_child(egui::UiBuilder::new().max_rect(place).layout(layout));
    if before.is_none() {
        group.set_opacity(0.0);
    }
    for &button in buttons.iter().rev() {
        add(&mut group, button);
    }
    let drawn = group.min_rect();
    if before.is_none_or(|width| (width - drawn.width()).abs() > 0.1) {
        ui.data_mut(|data| data.insert_temp(id, drawn.width()));
        ui.ctx().request_repaint();
    }
    // The row alone: a pass with another width does not stretch the dialog.
    ui.advance_cursor_after_rect(egui::Rect::from_x_y_ranges(row.x_range(), drawn.y_range()));
}
