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

/// The menu of the lines of the list `of`, drawn once after them: `Copy`, and `Help`, with its key `help`, on a line that has one, which is
/// given back once chosen. `clicked`, the text of the line right-clicked in this frame, and what its help is on: kept from the click,
/// since the lines can go or change under the menu.
pub fn line_menu(ui: &Ui, of: &str, clicked: Option<(String, Option<Topic>)>, help: Option<&str>) -> Option<Topic> {
    let id = Id::unique(("labcraft-copy", of));
    let (mut count, mut line) = ui.data(|data| data.get_temp::<(u64, (String, Option<Topic>))>(id)).unwrap_or_default();
    let opened = clicked.is_some();
    if let Some(clicked) = clicked {
        // A menu of its own for each click: egui closes an open one on a click, so a click on another line would only close it.
        (count, line) = (count.wrapping_add(1), clicked);
        ui.data_mut(|data| data.insert_temp(id, (count, line.clone())));
    }
    let (text, about) = line;
    let mut chosen = None;
    menu_at_pointer(ui, id.with(count), opened, |ui| {
        if entry(ui, keys::COPY, None, Ok(())) {
            ui.ctx().copy_text(text);
        }
        if let Some(about) = about {
            ui.separator();
            if named(ui, table::HELP_HERE, help, Ok(())) {
                chosen = Some(about);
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
