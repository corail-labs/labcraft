//! The top bar (ide.md 2): the mark and the name of the IDE, a house that opens the start page, the menus, undo and redo, the
//! workspaces; in the middle, the name of the project and the field that opens the command palette; on the
//! right, segments (the agent, the settings, the help, the version), buttons of the window's interface (the theme) and,
//! where the desktop draws no frame, the buttons of the window.
//!
//! The bar is the window's title bar, `craft_ui_shell::shell::TitleBar`: an empty part of it moves the window, a double click
//! acts as the desktop says, and it draws and runs the buttons of the window (Close is reported, the app decides). The
//! menus are data (`craft-menu`), laid out by the host for its platform and drawn here; an entry chosen comes back
//! through the command queue of the runtime, not from the bar.

use std::cell::RefCell;

use craft_menu::{MenuBar, MenuBarUi};
use craft_ui_contract::contract::Tracked;
use craft_ui_shell::shell::TitleBar;
use egui::{RichText, Vec2};

use crate::icon::{self, Icon};
use crate::status::Segment;
use crate::workspaces::{self, Asked, Workspace};

/// What the bar shows.
pub struct Bar<'a> {
    /// The mark of the IDE, an image drawn 16 points square before its name; none shows only the name. An SVG or a PNG
    /// needs the loaders of [`crate::icon::install`].
    pub mark: Option<egui::ImageSource<'a>>,
    /// The name of the IDE, shown first.
    pub name: &'a str,
    /// The menus, laid out for the platform (`craft_menu::layout`), with their keys and states applied.
    pub menus: &'a Tracked<MenuBar>,
    /// Whether undo and redo can run, and what they would undo or redo.
    pub undo: (bool, Option<String>),
    pub redo: (bool, Option<String>),
    pub workspaces: &'a [Workspace],
    pub workspace: &'a str,
    /// The project open, none on the start page.
    pub project: Option<&'a str>,
    /// The key of the command palette, shown in its field.
    pub palette_key: Option<&'a str>,
    pub right: &'a [Segment],
    /// The buttons at the right end, before the buttons of the window, the first one rightmost.
    pub tools: &'a [Tool],
}

/// A button of the right of the bar: an icon that runs a command, or opens the card of an entry to come.
#[derive(Clone, Debug, PartialEq)]
pub struct Tool {
    pub icon: Icon,
    pub hover: String,
    pub command: String,
    /// An entry to come (ide.md 6): drawn greyed, a click still runs its command, which opens its card.
    pub planned: bool,
}

/// What the bar asks for this frame.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    Home,
    Undo,
    Redo,
    Workspace(Asked),
    OpenPalette,
    /// The command of a segment or a tool of the right.
    Segment(String),
    /// The command of a segment that opens a menu, and where the segment is: the menu opens under it.
    Opens(String, egui::Rect),
    /// The button Close of the window was clicked: the bar never closes the window itself.
    Close,
}

/// The width of the dot of a segment ([`Segment::dot`]).
const DOT: f32 = 6.0;

/// Shows the bar in `ui`, the room of the top of the window.
pub fn show(ui: &mut egui::Ui, bar: &Bar) -> Vec<Answer> {
    // The two ends are drawn by two bodies of the bar, each of which says what was clicked in it.
    let answers = RefCell::new(Vec::new());
    let output = TitleBar::new().show_fitted(
        ui,
        |ui, _| {
            let shown = leading(ui, bar);
            answers.borrow_mut().extend(shown);
        },
        |ui, _| {
            let shown = trailing(ui, bar);
            answers.borrow_mut().extend(shown);
        },
    );
    let mut answers = answers.into_inner();
    if output.close_requested {
        answers.push(Answer::Close);
    }
    answers
}

/// The mark of the IDE, 16 points square, named `NAME logo` for the readers of the screen.
pub(crate) fn mark(ui: &mut egui::Ui, mark: &egui::ImageSource<'_>, name: &str) {
    ui.add(egui::Image::new(mark.clone()).fit_to_exact_size(Vec2::splat(16.0)).alt_text(format!("{name} logo")));
}

/// The start of the bar: the mark, the name, the house, the menus, undo and redo, the workspaces; then, in the room
/// left before the end of the bar, the field of the palette.
fn leading(ui: &mut egui::Ui, bar: &Bar) -> Vec<Answer> {
    let mut answers = Vec::new();
    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 0.0);
        if let Some(shown) = &bar.mark {
            mark(ui, shown, bar.name);
        }
        ui.label(RichText::new(bar.name).strong());
        if icon::button(ui, Icon::Home, true, "Start page").clicked() {
            answers.push(Answer::Home);
        }
        let _ = MenuBarUi::new(bar.menus).show(ui);
        ui.separator();
        if icon::button(ui, Icon::Undo, bar.undo.0, &hover("Undo", bar.undo.1.as_deref())).clicked() {
            answers.push(Answer::Undo);
        }
        if icon::button(ui, Icon::Redo, bar.redo.0, &hover("Redo", bar.redo.1.as_deref())).clicked() {
            answers.push(Answer::Redo);
        }
        ui.separator();
        // The buttons of the workspaces when they leave the middle its room, the selector otherwise.
        let asked = if ui.available_width() - workspaces::buttons_width(ui, bar.workspaces) >= MIDDLE_ROOM {
            workspaces::buttons(ui, bar.workspaces, bar.workspace)
        } else {
            workspaces::selector(ui, bar.workspaces, bar.workspace)
        };
        if let Some(asked) = asked {
            answers.push(Answer::Workspace(asked));
        }
        // The middle: the project, and the field of the palette.
        // Centred on the window as in VS Code, and narrow enough to leave empty bar on both sides to move the window.
        if let Some(rect) = field_rect(ui.available_rect_before_wrap(), ui.ctx().content_rect().center().x) {
            let text = match (bar.project, bar.palette_key) {
                (Some(project), Some(key)) => format!("{project}  —  search  ({key})"),
                (Some(project), None) => format!("{project}  —  search"),
                (None, Some(key)) => format!("Search or run a command  ({key})"),
                (None, None) => "Search or run a command".to_owned(),
            };
            let field = egui::Button::new(RichText::new(text).weak()).truncate();
            if ui.put(rect, field).on_hover_text("Search or run a command").clicked() {
                answers.push(Answer::OpenPalette);
            }
        }
    });
    answers
}

/// The end of the bar, before the buttons of the window: the segments, then the tools, the first one rightmost.
fn trailing(ui: &mut egui::Ui, bar: &Bar) -> Vec<Answer> {
    let mut answers = Vec::new();
    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 0.0);
        for segment in bar.right {
            let mut response = ui.add(egui::Button::new(RichText::new(&segment.text).small()).frame(false));
            if segment.dot {
                // Painted, not a glyph that a face may lack; the readers of the screen hear what the hover says.
                let said = format!("{}, {}", segment.text, segment.hover.as_deref().unwrap_or_default());
                response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, said.clone()));
                let (dot, _) = ui.allocate_exact_size(Vec2::new(DOT, response.rect.height()), egui::Sense::hover());
                ui.painter().circle_filled(dot.center(), DOT / 2.0, crate::theme::Tokens::of(ui.ctx()).accent);
            }
            if let Some(hover) = &segment.hover {
                response = response.on_hover_text(hover.as_str());
            }
            if response.clicked()
                && let Some(command) = &segment.command
            {
                answers.push(if segment.opens { Answer::Opens(command.clone(), response.rect) } else { Answer::Segment(command.clone()) });
            }
        }
        if !bar.tools.is_empty() && !bar.right.is_empty() {
            ui.separator();
        }
        for tool in bar.tools.iter().rev() {
            let response = if tool.planned { icon::planned(ui, tool.icon, &tool.hover) } else { icon::button(ui, tool.icon, true, &tool.hover) };
            if response.clicked() {
                answers.push(Answer::Segment(tool.command.clone()));
            }
        }
    });
    answers
}

/// Where the field of the palette goes in `free`, the part of the bar left in the middle: as wide as `FIELD_WIDTH` at
/// most, `DRAG_ROOM` of empty bar kept on each side, centred on `window_centre` as far as it can be. None when it would
/// be narrower than `FIELD_MIN_WIDTH`.
fn field_rect(free: egui::Rect, window_centre: f32) -> Option<egui::Rect> {
    let width = (free.width() - 2.0 * DRAG_ROOM).min(FIELD_WIDTH);
    if width.is_nan() || width < FIELD_MIN_WIDTH {
        return None;
    }
    let half = width / 2.0;
    let lowest = free.left() + DRAG_ROOM + half;
    // Rounding can put the highest a hair under the lowest, where `clamp` would panic.
    let highest = (free.right() - DRAG_ROOM - half).max(lowest);
    let centre = window_centre.max(lowest).min(highest);
    Some(egui::Rect::from_center_size(egui::pos2(centre, free.center().y), Vec2::new(width, FIELD_HEIGHT)))
}

fn hover(what: &str, detail: Option<&str>) -> String {
    match detail {
        Some(detail) => format!("{what}: {detail}"),
        None => format!("Nothing to {}", what.to_lowercase()),
    }
}

/// The field of the palette: its widest, its narrowest before it is left out, its height.
const FIELD_WIDTH: f32 = 360.0;
const FIELD_MIN_WIDTH: f32 = 140.0;
const FIELD_HEIGHT: f32 = 22.0;
/// The empty bar kept on each side of the field, to move the window.
const DRAG_ROOM: f32 = 48.0;
/// What the middle of the bar needs before the workspaces show as buttons: the field at its narrowest with its room on
/// both sides. The end of the bar (segments, tools, buttons of the window) has its own room.
const MIDDLE_ROOM: f32 = FIELD_MIN_WIDTH + 2.0 * DRAG_ROOM;

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Rect, pos2};

    #[test]
    fn the_field_keeps_room_to_move_the_window_and_never_panics_on_rounding() {
        // The review found `clamp` panicking for about 0.7 % of these: lowest above highest by one ulp.
        let mut shown = 0;
        for left in 0..500 {
            for width in 0..600 {
                let left = 200.0 + left as f32 * 1.0013;
                let free = Rect::from_min_max(pos2(left, 0.0), pos2(left + width as f32 * 0.7731, 34.0));
                let Some(rect) = field_rect(free, 700.0) else {
                    assert!(free.width() - 2.0 * DRAG_ROOM < FIELD_MIN_WIDTH + 0.01, "{free:?}");
                    continue;
                };
                shown += 1;
                // From its centre and size: the width can move by rounding.
                assert!(rect.width() <= FIELD_WIDTH + 0.01 && rect.width() >= FIELD_MIN_WIDTH - 0.01, "{rect:?}");
                assert!(rect.left() >= free.left() + DRAG_ROOM - 0.01, "{free:?} {rect:?}");
                assert!(rect.right() <= free.right() - DRAG_ROOM + 0.01, "{free:?} {rect:?}");
            }
        }
        assert!(shown > 0);
    }

    #[test]
    fn the_field_is_centred_on_the_window_when_there_is_room() {
        let free = Rect::from_min_max(pos2(300.0, 0.0), pos2(1100.0, 34.0));
        assert_eq!(field_rect(free, 640.0).map(|rect| rect.center().x), Some(640.0));
        // Pushed right when the window's centre is too near the left of the free part.
        assert_eq!(field_rect(free, 310.0).map(|rect| rect.left()), Some(300.0 + DRAG_ROOM));
    }
}
