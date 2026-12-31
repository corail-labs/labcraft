//! A dialog: the edges of its controls, and its room and that of its last row: it stays in its window, which may be as narrow
//! as a column (ide.md 9).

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
/// The size of the title of a dialog.
pub const TITLE: f32 = 16.0;
/// The size of the title of a group.
pub const GROUP_TITLE: f32 = 15.0;

/// Adds the room that `gap` still needs after what the style puts between two widgets.
pub fn gap(ui: &mut egui::Ui, gap: f32) {
    ui.add_space((gap - ui.spacing().item_spacing.y).max(0.0));
}

/// The frame of a dialog that follows the layout rules: that of a popup, with [`MARGIN`] inside.
pub fn frame(ctx: &egui::Context) -> egui::Frame {
    egui::Frame::popup(&ctx.global_style()).inner_margin(MARGIN)
}

/// The room for the content of a dialog with [`frame`]: `most` wide and `share` of the height of its window, and in a small
/// window all that its margins leave.
pub fn room(ctx: &egui::Context, most: f32, share: f32) -> egui::Vec2 {
    let screen = ctx.content_rect().size();
    let left = screen - egui::Vec2::splat(AROUND / 2.0 + 2.0 * MARGIN);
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

/// The first line of a dialog: its title, and at its right end the cross that closes it, whether it was pressed.
pub fn title(ui: &mut egui::Ui, title: &str) -> bool {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(title).strong().size(TITLE));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // Not named as the button `Close` of the last row, so that a reader of the screen tells them apart.
            let cross = crate::icon::button(ui, crate::icon::Icon::Close, true, "Close (Esc)");
            ring(ui, &cross);
            cross.clicked()
        })
        .inner
    })
    .inner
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
}

impl Keyboard {
    /// The dialog opens. `again`: it was open already, and still gives the keyboard back to what had it before.
    pub fn open(&mut self, again: bool) {
        self.enter = Some(if again { 0 } else { 1 });
    }

    /// Before the dialog is drawn: what is behind it loses the keyboard from its second frame on.
    pub fn before(&mut self, ctx: &egui::Context) {
        if self.enter == Some(1) {
            self.before = ctx.memory(|memory| memory.focused());
        }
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

/// A side of the last row of a dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Start,
    End,
}

/// The last row of a dialog: `add` puts the buttons of each side, those of the end with the main one first, which is the last
/// of the row. In a narrow window each has a line, the main one first.
pub fn buttons(ui: &mut egui::Ui, mut add: impl FnMut(&mut egui::Ui, Side)) {
    if is_narrow(ui) {
        ui.vertical(|ui| {
            add(ui, Side::End);
            add(ui, Side::Start);
        });
        return;
    }
    ui.horizontal(|ui| {
        add(ui, Side::Start);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| add(ui, Side::End));
    });
}
