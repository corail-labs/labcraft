//! A text field behind a dialog (ide.md 2, "Dialogs"). A dialog can come up by itself, and egui takes the keyboard from every
//! field behind it: that ends no edit. The field keeps its text, and has the keyboard again once the dialog is closed, its
//! cursor and its selection as they were. A widget in front that takes the keyboard ends the edit as a click elsewhere does: the
//! search of the command palette at once, that of a list opened in front of the dialog once the dialog is closed. Another window
//! that has the focus ends no edit: [`Behind::goes_on`].

use egui::text::{CCursor, CCursorRange};
use egui::text_edit::{TextEditOutput, TextEditState};

use crate::lines;

/// Whether no dialog, nor the command palette, is in front of what `ui` draws, which egui tells from the frame after the
/// dialog comes.
pub(crate) fn in_front(ui: &egui::Ui) -> bool {
    ui.memory(|memory| memory.allows_interaction(ui.layer_id()))
}

/// Whether the field `id`, just drawn in `ui`, had the keyboard until this frame, in which a dialog in front of it took it. The
/// search of the command palette takes the keyboard in the frame where the palette opens, before the palette is in front:
/// the field has lost it by then.
pub fn shut_out(ui: &egui::Ui, id: egui::Id) -> bool {
    !in_front(ui) && ui.memory(|memory| memory.had_focus_last_frame(id) && !memory.has_focus(id))
}

/// Whether a widget of another layer than that of `ui` has the keyboard, as the search of a list in use: a field that a dialog
/// shut out, or that opens again by itself, leaves it there.
pub fn taken(ui: &egui::Ui) -> bool {
    let taker = ui.memory(|memory| memory.focused()).and_then(|id| ui.ctx().read_response(id));
    taker.is_some_and(|taker| taker.layer_id != ui.layer_id())
}

/// What a text edit keeps while a dialog is in front of it, and the value that its text started from.
#[derive(Clone, Debug, Default)]
pub struct Behind {
    shut_out: bool,
    /// The cursor and the selection when the field last had the keyboard: egui drops the selection of a text edit that has
    /// no keyboard.
    range: Option<CCursorRange>,
    started: Option<String>,
}

impl Behind {
    /// Whether the edit of the field `id` goes on, once [`Behind::follow`] is called: the field has the keyboard, or a dialog shut
    /// it out. The memory of egui is asked, since `Response::has_focus` is false while another window has the focus.
    pub fn goes_on(&self, ui: &egui::Ui, id: egui::Id) -> bool {
        self.shut_out || ui.memory(|memory| memory.has_focus(id))
    }

    /// Selects all of `text` in the field `id`, for the next time it is drawn.
    pub fn select_all(&mut self, ui: &egui::Ui, id: egui::Id, text: &str) {
        self.select(ui, id, CCursorRange::two(CCursor::new(0), CCursor::new(text.chars().count())));
    }

    fn select(&mut self, ui: &egui::Ui, id: egui::Id, range: CCursorRange) {
        self.range = Some(range);
        let mut state = TextEditState::load(ui.ctx(), id).unwrap_or_default();
        state.cursor.set_char_range(self.range);
        state.store(ui.ctx(), id);
    }

    /// Follows the text edit just drawn in `ui`, `output` what it gave. Whether its edit ends: it lost the keyboard, and not
    /// to a dialog, or a widget of another layer has the keyboard once the dialog is closed.
    pub fn follow(&mut self, ui: &egui::Ui, output: &TextEditOutput) -> bool {
        let field = &output.response.response;
        self.range = output.cursor_range.or(self.range);
        self.shut_out |= shut_out(ui, field.id);
        // The field waits for the focus of its window to take the keyboard back.
        if self.shut_out && in_front(ui) && ui.input(|input| input.focused) {
            self.shut_out = false;
            if taken(ui) {
                return true;
            }
            if let Some(range) = self.range {
                self.select(ui, field.id, range);
            }
            lines::focus(ui, field.id);
        }
        field.lost_focus() && !self.shut_out
    }

    /// Once [`Behind::follow`] is called: a `text` left as it started takes `value`, the one that the field shows now, which
    /// another author may have changed meanwhile, all of it selected if the whole text was. A text that the user changed stays.
    pub fn take_value(&mut self, ui: &egui::Ui, id: egui::Id, text: &mut String, value: &str) {
        let started = self.started.get_or_insert_with(|| value.to_owned());
        if started == value || text != started {
            return;
        }
        let whole = CCursorRange::two(CCursor::new(0), CCursor::new(text.chars().count())).as_sorted_char_range();
        let all = !text.is_empty() && self.range.is_some_and(|range| range.as_sorted_char_range() == whole);
        value.clone_into(started);
        value.clone_into(text);
        if all {
            self.select_all(ui, id, value);
        }
    }

    /// The edit goes on from `value`: what it started from was refused, and never came to be the value.
    pub fn start_from(&mut self, value: &str) {
        self.started = Some(value.to_owned());
    }

    /// Whether the edit started from `value`: from the text of the field itself, when the user changed nothing in it.
    pub fn started_from(&self, value: &str) -> bool {
        self.started.as_deref() == Some(value)
    }
}
