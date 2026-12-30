//! The entries of the context menus outside the canvas (ide.md 1, "One name for one thing"): a line of `Project`, of the view
//! `Type`, of `Problems` and of `Console`, an element of the view `Panel`, the view `Text`. Their names are those of
//! [`crate::table`].

use egui::{Id, Popup, Rect, SetOpenCommand, Ui};

use crate::help_on::Topic;
use crate::{keys, table};

/// The keys that a line or an element which has the keyboard reads itself, whatever the keymap gives to the canvas.
pub const RENAME_KEY: &str = "F2";
pub const DELETE_KEY: &str = "Delete";

/// An entry by the name of its command, greyed with the reason on hover when it cannot be done now. Whether it is chosen, which
/// closes the menu.
pub fn entry(ui: &mut Ui, id: &str, key: Option<&str>, can: Result<(), String>) -> bool {
    named(ui, table::short(id), key, can)
}

/// [`entry`] greyed for an error of the program, `why`: chosen all the same, it leads there.
pub fn leading(ui: &mut Ui, id: &str, key: Option<&str>, why: &str) -> bool {
    let button = egui::Button::new(egui::RichText::new(table::short(id)).color(ui.visuals().weak_text_color()));
    let button = if let Some(key) = key { button.shortcut_text(key) } else { button };
    let chosen = ui.add(button).on_hover_text(why).clicked();
    if chosen {
        ui.close();
    }
    chosen
}

/// [`entry`] by a name of its own.
pub fn named(ui: &mut Ui, name: &str, key: Option<&str>, can: Result<(), String>) -> bool {
    let button = egui::Button::new(name);
    let button = if let Some(key) = key { button.shortcut_text(key) } else { button };
    let response = ui.add_enabled(can.is_ok(), button);
    let chosen = response.clicked();
    if let Err(why) = can {
        response.on_disabled_hover_text(why);
    }
    if chosen {
        ui.close();
    }
    chosen
}

/// The menu of a right click that no single widget takes, which `clicked` says for this frame.
pub fn menu_at_pointer(ui: &Ui, id: Id, clicked: bool, entries: impl FnOnce(&mut Ui)) {
    let opened = clicked.then_some(SetOpenCommand::Bool(true));
    Popup::menu(&ui.response()).id(id).open_memory(opened).at_pointer_fixed().show(entries);
}

/// The menu of what a list drew, drawn once after it. `clicked`, what was right-clicked in this frame: kept from the click for `entries`,
/// since the list can change under the menu.
pub fn menu_of_clicked<T: Clone + Send + Sync + 'static>(ui: &Ui, id: Id, clicked: Option<T>, entries: impl FnOnce(&mut Ui, T)) {
    let opened = clicked.is_some();
    if let Some(clicked) = clicked {
        // A menu of its own for each click: egui closes an open one on a click, so a click on another line would only close it.
        ui.data_mut(|data| {
            let count = data.get_temp::<(u64, T)>(id).map_or(1, |(count, _)| count.wrapping_add(1));
            data.insert_temp(id, (count, clicked));
        });
    }
    if let Some((count, kept)) = ui.data(|data| data.get_temp::<(u64, T)>(id)) {
        menu_at_pointer(ui, id.with(count), opened, |ui| entries(ui, kept));
    }
}

/// What the menu of a line gives back.
pub enum OfLine {
    /// Its help, on this.
    Help(Topic),
    /// A report of what it says.
    Report(String),
}

/// The menu of the lines of the list `of`, drawn once after them: `Copy`; on a line that has a help, `Report a bug…`, then `Help`, with its
/// key `help`, which are given back once chosen. `clicked`, the text of the line right-clicked in this frame, and what its help is on.
pub fn line_menu(ui: &Ui, of: &str, clicked: Option<(String, Option<Topic>)>, help: Option<&str>) -> Option<OfLine> {
    let mut chosen = None;
    menu_of_clicked(ui, Id::unique(("labcraft-copy", of)), clicked, |ui, (text, about)| {
        if entry(ui, keys::COPY, None, Ok(())) {
            ui.ctx().copy_text(text.clone());
        }
        if let Some(about) = about {
            if entry(ui, keys::REPORT_BUG, None, Ok(())) {
                chosen = Some(OfLine::Report(text));
            }
            ui.separator();
            if named(ui, table::HELP_HERE, help, Ok(())) {
                chosen = Some(OfLine::Help(about));
            }
        }
    });
    chosen
}

/// Whether `area`, of a line made of several widgets, was right-clicked in this frame.
pub fn right_clicked(ui: &Ui, area: Rect) -> bool {
    ui.input(|input| input.pointer.secondary_clicked()) && ui.rect_contains_pointer(area)
}

/// The line drawn from `top` down to the cursor of `ui`, its blank end included.
pub fn line_from(ui: &Ui, top: f32) -> Rect {
    Rect::from_x_y_ranges(ui.max_rect().x_range(), top..=ui.cursor().top())
}

/// Whether that line was right-clicked in this frame, anywhere on it.
pub fn line_clicked(ui: &Ui, top: f32) -> bool {
    right_clicked(ui, line_from(ui, top))
}
