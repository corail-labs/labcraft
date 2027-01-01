//! The top bar (ide.md 2): the mark and the name of the IDE, a house that opens the start page, the menus, undo and
//! redo, back and forward; in the middle, the name of the project and the field that opens the command palette, an icon in a narrow
//! window; on the right, segments (the agent, the settings, the help, the version), the toggles of the areas, buttons of the
//! window's interface (the theme) and, where the desktop draws no frame, the buttons of the window. In a window with no room
//! for all of it, the parts of `Part` leave whole, in their order. A window as narrow as a column has its own bar, of rows
//! ([`column`]).
//!
//! The bar is the window's title bar, `craft_ui_shell::shell::TitleBar`: an empty part of it moves the window, a double click
//! acts as the desktop says, and it draws and runs the buttons of the window (Close is reported, the app decides). The
//! menus are data (`craft-menu`), laid out by the host for its platform and drawn here; an entry chosen comes back
//! through the command queue of the runtime, not from the bar.

use kit_i18n::{en, text, tf, tl};
use std::hash::{Hash as _, Hasher as _};

use craft_menu::{MenuBar, MenuBarUi};
use craft_ui_contract::contract::{ShowContainer as _, Tracked};
use craft_ui_shell::layout_components::Stack;
use craft_ui_shell::shell::TitleBar;
use egui::{RichText, Vec2};

use crate::icon::{self, Icon};
use crate::key::Hover;
use crate::status::Segment;
use crate::theme::title_alone;

/// What the bar shows.
pub struct Bar<'a> {
    /// The mark of the IDE, an image drawn 20 points square before its name; none shows only the name. An SVG or a PNG
    /// needs the loaders of [`crate::icon::install`].
    pub mark: Option<egui::ImageSource<'a>>,
    /// The name of the IDE, shown first.
    pub name: &'a str,
    /// The menus, laid out for the platform (`craft_menu::layout`), with their keys and states applied.
    pub menus: &'a Tracked<MenuBar>,
    /// Whether undo and redo can run, and what they would undo or redo.
    pub undo: (bool, Option<String>),
    pub redo: (bool, Option<String>),
    /// Whether Back and Forward have somewhere to go, and what their arrows say on hover.
    pub back: (bool, Hover<'a>),
    pub forward: (bool, Hover<'a>),
    /// The name of the project open, none on the start page.
    pub project: Option<&'a str>,
    /// The whole path of that project, which the hover of its name adds.
    pub path: Option<&'a str>,
    /// The key of the command palette, shown in its field.
    pub palette_key: Option<&'a str>,
    /// The segments of the right. Where the bar has no room, one that opens a menu is among the last parts to leave, and the
    /// others are the first.
    pub right: &'a [Segment],
    /// What the user is offered (a newer version), a button after the segments. It gets shorter, and never leaves.
    pub offer: Option<&'a Offer>,
    /// A button after the offer that is always in sight: to say that something is wrong.
    pub report: Option<&'a Tool>,
    /// The toggles of the areas of the window, in their order, before the buttons; none on the start page.
    pub areas: &'a [AreaToggle],
    /// The window is narrow: the field of the command palette is an icon.
    pub narrow: bool,
    /// The buttons at the right end, before the buttons of the window, the first one rightmost.
    pub tools: &'a [Tool],
}

/// A button filled with the accent, for something new.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub icon: Icon,
    /// What it says where the field of the palette has its room beside it: `Update to 0.10.0`.
    pub text: String,
    /// What it says in less room; in the least, it is its icon. Its hover then says the whole text.
    pub short: String,
    pub command: String,
}

impl Offer {
    /// What it says with this many of its parts gone, none for the icon alone.
    fn says(&self, gone: usize) -> Option<&str> {
        [&self.text, &self.short].get(gone).map(|text| text.as_str())
    }

    fn show(&self, ui: &mut egui::Ui, gone: usize) -> Option<Answer> {
        icon::accent_button(ui, self.icon, self.says(gone), &self.text).clicked().then(|| Answer::Segment(self.command.clone()))
    }

    /// What it takes less each time that it gets shorter.
    fn gains(&self, ui: &egui::Ui) -> [f32; 2] {
        let [text, short, alone] = [0, 1, 2].map(|gone| icon::accent_width(ui, self.says(gone)));
        [text - short, short - alone]
    }
}

/// A button of the right of the bar: an icon that runs a command.
#[derive(Clone, Debug, PartialEq)]
pub struct Tool {
    pub icon: Icon,
    pub hover: String,
    pub command: String,
    /// Whether what it turns on and off is on; none for a button that only does something.
    pub on: Option<bool>,
    /// Greyed when it cannot run here: its hover says why.
    pub enabled: bool,
}

/// The toggle of an area of the window.
#[derive(Clone, Debug, PartialEq)]
pub struct AreaToggle {
    pub icon: Icon,
    pub name: String,
    /// The key that does the same.
    pub key: Option<String>,
    /// What it does, in a sentence.
    pub says: String,
    /// Whether the area is shown; when it has nothing to show, what the hover says instead of the name.
    pub shown: Result<bool, String>,
}

/// What the bar asks for this frame.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    Home,
    Undo,
    Redo,
    Back,
    Forward,
    OpenPalette,
    /// The command of a segment or a tool of the right.
    Segment(String),
    /// The toggle of an area, by its place among those given.
    Area(usize),
    /// The command of a segment that opens a menu, and where the segment is: the menu opens under it.
    Opens(String, egui::Rect),
    /// The button Close of the window was clicked: the bar never closes the window itself.
    Close,
}

/// The parts of the bar that leave, whole, when the window has no room for all of them, the first one first: each has
/// another way, a menu, a key or the command palette. The mark, the menus, the search, the tools that work, the button of the
/// offer and that of the report stay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    /// The segments that only say something.
    Saying,
    Name,
    /// The end of the text of the offer.
    OfferText,
    /// The tools greyed.
    Greyed,
    /// Back and Forward.
    Jumps,
    /// Undo and redo.
    History,
    Areas,
    /// The short text of the offer.
    OfferShort,
    /// The segments that open a menu, which nothing else opens.
    Opening,
    Home,
}

const PARTS: usize = Part::Home as usize + 1;

/// The parts that leave before the field of the palette is an icon, when there is an offer: the name of the project is worth more
/// than they are. With none, the field is an icon first.
const BEFORE_FIELD: usize = Part::OfferText as usize + 1;

/// The parts of the segments.
const SEGMENTS: [Part; 2] = [Part::Saying, Part::Opening];

impl Part {
    fn of(segment: &Segment) -> Part {
        if segment.opens { Part::Opening } else { Part::Saying }
    }
}

/// How the bar fits its window, kept from one frame to the next.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Fit {
    /// How many parts are gone, in the order of [`Part`].
    gone: usize,
    /// The width of each part when it was last drawn.
    widths: [f32; PARTS],
    /// The width of the end of the bar when it was last drawn.
    trailing: f32,
    /// What the segments said then, hashed.
    said: u64,
}

/// The parts drawn at this frame, and the width of what is at each end of the bar, the middle left out.
#[derive(Clone, Copy, Debug, Default)]
struct Drawn {
    fit: Fit,
    leading: f32,
    trailing: f32,
}

impl Drawn {
    /// Forgets the widths of the segments when they say something else: those that are gone are measured again, else a long
    /// text would keep them away once it is short.
    fn say(&mut self, segments: &[Segment]) {
        let mut hasher = std::hash::DefaultHasher::new();
        segments.iter().for_each(|segment| (&segment.text, segment.opens).hash(&mut hasher));
        let said = hasher.finish();
        if std::mem::replace(&mut self.fit.said, said) != said {
            for part in SEGMENTS {
                if let Some(width) = self.fit.widths.get_mut(part as usize) {
                    *width = 0.0;
                }
            }
        }
    }

    /// The widths of the texts of the offer: they are known without drawing it.
    fn offer(&mut self, gains: [f32; 2]) {
        for (part, gain) in [Part::OfferText, Part::OfferShort].into_iter().zip(gains) {
            if let Some(width) = self.fit.widths.get_mut(part as usize) {
                *width = gain;
            }
        }
    }

    /// Forgets the widths of these parts, which are about to be drawn, but of those that are gone.
    fn begin(&mut self, parts: &[Part]) {
        for part in parts.iter().map(|part| *part as usize).filter(|part| *part >= self.fit.gone) {
            if let Some(width) = self.fit.widths.get_mut(part) {
                *width = 0.0;
            }
        }
    }

    fn has(&self, part: Part) -> bool {
        part as usize >= self.fit.gone
    }

    /// Draws a part, or a piece of one, in a row of the bar, unless it is gone.
    fn part(&mut self, ui: &mut egui::Ui, part: Part, body: impl FnOnce(&mut egui::Ui)) {
        if !self.has(part) {
            return;
        }
        let from = ui.cursor().left();
        body(ui);
        if let Some(width) = self.fit.widths.get_mut(part as usize) {
            *width += ui.cursor().left() - from;
        }
    }

    /// How many parts may be gone with the field of the palette still there.
    fn before_field(&self) -> usize {
        let offered = self.fit.widths.get(Part::OfferText as usize).is_some_and(|width| *width > 0.0);
        if offered { BEFORE_FIELD } else { 0 }
    }

    /// What fits in `room`: as few parts gone as leave the field of the palette its room (`field`, unless the window is narrow),
    /// else as few as leave the search as an icon `search` wide, and some empty bar to move the window. It depends on the widths
    /// of the parts alone, not on which of them were drawn: it does not go back and forth.
    fn fitted(&self, room: f32, search: f32, field: bool) -> Fit {
        let gone_now: f32 = self.fit.widths.iter().take(self.fit.gone).sum();
        let ends = self.leading + self.trailing + gone_now;
        let with_field = ends + FIELD_MIN_WIDTH + 2.0 * DRAG_ROOM;
        let with_icon = ends + search + LEAST_DRAG_ROOM;
        let before = self.before_field();
        let left = |gone: usize| self.fit.widths.iter().take(gone).sum::<f32>();
        let kept = (0..=before).find(|gone| field && with_field - left(*gone) <= room);
        let gone = kept.or_else(|| (before..PARTS).find(|gone| with_icon - left(*gone) <= room)).unwrap_or(PARTS);
        Fit { gone, trailing: self.trailing, ..self.fit }
    }
}

/// Shows the bar in `ui`, the room of the top of the window.
pub fn show(ui: &mut egui::Ui, bar: &Bar) -> Vec<Answer> {
    let mut answers = Vec::new();
    let kept = egui::Id::unique("kit-shell-top-bar-fit");
    // Both ends are the body of the title bar, which leaves it the room before the buttons of the window. Its own end region
    // would keep the width that it measured, and miss a part that leaves or a text that changes.
    let output = TitleBar::new()
        .surface(craft_ui_contract::style::SurfaceKind::Background)
        .show(ui, |ui, _| {
            let room = ui.max_rect();
            let fit: Fit = ui.data(|data| data.get_temp(kept)).unwrap_or_default();
            let mut drawn = Drawn { fit, ..Drawn::default() };
            drawn.say(bar.right);
            drawn.offer(bar.offer.map_or([0.0; 2], |offer| offer.gains(ui)));
            // The end stands against the right, as wide as it was drawn last.
            let middle = (room.right() - fit.trailing).max(room.left());
            let start = egui::Rect::from_min_max(room.min, egui::pos2(middle, room.max.y));
            let end = egui::Rect::from_min_max(egui::pos2(middle, room.min.y), room.max);
            let part = |rect: egui::Rect, name: &str| egui::UiBuilder::new().id_salt(name).max_rect(rect);
            answers.extend(ui.scope_builder(part(start, "start"), |ui| leading(ui, bar, &mut drawn)).inner);
            answers.extend(ui.scope_builder(part(end, "end"), |ui| trailing(ui, bar, &mut drawn)).inner);
            // A pass that only measures has no room to fit in.
            let search = ui.spacing().interact_size.y;
            let now =
                if ui.is_sizing_pass() { Fit { trailing: drawn.trailing, ..drawn.fit } } else { drawn.fitted(room.width(), search, !bar.narrow) };
            if now != fit {
                ui.data_mut(|data| data.insert_temp(kept, now));
                if now.gone != fit.gone || now.trailing != fit.trailing {
                    ui.ctx().request_repaint();
                }
            }
        })
        .output;
    if output.close_requested {
        answers.push(Answer::Close);
    }
    answers
}

/// Shows the bar of a window as narrow as a column, in rows: the mark, the name of the project, with its whole path on
/// hover, the report and the buttons of the window; the menus, then undo and redo where they have room, else before the next; the arrows of Back and Forward, the field of the
/// palette, then the tools; and, when there are some, the segments of [`Bar::right`] and the offer. It has no house and no
/// toggles of the areas.
pub fn column(ui: &mut egui::Ui, bar: &Bar) -> Vec<Answer> {
    let mut answers = Vec::new();
    let closes = title_alone(ui, |ui| {
        TitleBar::new()
            .surface(craft_ui_contract::style::SurfaceKind::Background)
            .show(ui, |ui, _| {
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 0.0);
                    if let Some(shown) = &bar.mark {
                        mark(ui, shown, bar.name);
                    }
                    let name = RichText::new(bar.project.unwrap_or(bar.name)).strong();
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        answers.extend(bar.report.and_then(|report| self::tool(ui, report)));
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.add(egui::Label::new(name).truncate().selectable(false).sense(egui::Sense::hover()))
                                .on_hover_text(bar.path.unwrap_or_default());
                        });
                    });
                });
            })
            .output
            .close_requested
    });
    if closes {
        answers.push(Answer::Close);
    }
    let row = |ui: &mut egui::Ui, body: &mut dyn FnMut(&mut egui::Ui)| {
        egui::Frame::new().inner_margin(COLUMN_MARGIN).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 0.0);
                body(ui);
            });
        });
    };
    // Undo and redo go down to the next row where the menus leave them no room.
    let mut under = false;
    row(ui, &mut |ui| {
        // In a `Stack`, the menus that the row has no room for, in a language of longer names, go under their `…`.
        Stack::new().show(ui, |ui, _| {
            let _ = MenuBarUi::new(bar.menus).show(ui);
        });
        under = ui.available_width() < 2.0 * (ui.spacing().interact_size.y + ui.spacing().item_spacing.x);
        if !under {
            history(ui, bar, &mut answers);
        }
    });
    row(ui, &mut |ui| {
        if under {
            history(ui, bar, &mut answers);
        }
        jumps(ui, bar, &mut answers);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            answers.extend(bar.tools.iter().filter_map(|tool| self::tool(ui, tool)));
            let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width().max(0.0), COLUMN_FIELD_HEIGHT), egui::Sense::hover());
            // The project is over it already.
            if Hover::new(text(SEARCH), bar.palette_key).on(field(ui, rect, None, bar.palette_key)).clicked() {
                answers.push(Answer::OpenPalette);
            }
        });
    });
    if !bar.right.is_empty() || bar.offer.is_some() {
        row(ui, &mut |ui| {
            // The offer first, so that a long segment never pushes it out: it is as short as leaves the segments their room.
            if let Some(offer) = bar.offer {
                let font = egui::TextStyle::Small.resolve(ui.style());
                let text = |segment: &Segment| ui.painter().layout_no_wrap(segment.text.clone(), font.clone(), egui::Color32::PLACEHOLDER).size().x;
                let segments: f32 = bar.right.iter().map(|segment| text(segment) + ui.spacing().item_spacing.x).sum();
                let fits = |gone: &usize| icon::accent_width(ui, offer.says(*gone)) + segments <= ui.available_width();
                let gone = (0..2).find(fits).unwrap_or(2);
                answers.extend(offer.show(ui, gone));
            }
            for segment in bar.right {
                answers.extend(self::segment(ui, segment));
            }
        });
    }
    answers
}

/// Undo and redo.
fn history(ui: &mut egui::Ui, bar: &Bar, answers: &mut Vec<Answer>) {
    if icon::button(ui, Icon::Undo, bar.undo.0, &hover(tl!("Undo"), bar.undo.1.as_deref(), tl!("Nothing to undo"))).clicked() {
        answers.push(Answer::Undo);
    }
    if icon::button(ui, Icon::Redo, bar.redo.0, &hover(tl!("Redo"), bar.redo.1.as_deref(), tl!("Nothing to redo"))).clicked() {
        answers.push(Answer::Redo);
    }
}

/// Back and Forward.
fn jumps(ui: &mut egui::Ui, bar: &Bar, answers: &mut Vec<Answer>) {
    if icon::button(ui, Icon::Back, bar.back.0, bar.back.1).clicked() {
        answers.push(Answer::Back);
    }
    if icon::button(ui, Icon::Forward, bar.forward.0, bar.forward.1).clicked() {
        answers.push(Answer::Forward);
    }
}

/// The mark of the IDE, 20 points square as the icons of the bars at the sides, named `NAME logo` for the readers of the screen.
pub(crate) fn mark(ui: &mut egui::Ui, mark: &egui::ImageSource<'_>, name: &str) {
    ui.add(egui::Image::new(mark.clone()).fit_to_exact_size(Vec2::splat(20.0)).alt_text(tf!("{name} logo", name)));
}

/// The start of the bar: the mark, the name, the house, the menus, undo and redo, Back and Forward; then, in
/// the room left before the end of the bar, the field of the palette.
fn leading(ui: &mut egui::Ui, bar: &Bar, drawn: &mut Drawn) -> Vec<Answer> {
    let mut answers = Vec::new();
    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 0.0);
        drawn.begin(&[Part::Name, Part::Home, Part::History, Part::Jumps]);
        let from = ui.cursor().left();
        // The search as an icon comes before any part leaves, but those that an offer sends away first.
        let whole = drawn.fit.gone <= drawn.before_field();
        if let Some(shown) = &bar.mark {
            mark(ui, shown, bar.name);
        }
        drawn.part(ui, Part::Name, |ui| {
            ui.label(RichText::new(bar.name).strong());
        });
        drawn.part(ui, Part::Home, |ui| {
            if icon::button(ui, Icon::Home, true, tl!("Start page")).clicked() {
                answers.push(Answer::Home);
            }
        });
        let _ = MenuBarUi::new(bar.menus).show(ui);
        ui.separator();
        drawn.part(ui, Part::History, |ui| {
            history(ui, bar, &mut answers);
            ui.separator();
        });
        drawn.part(ui, Part::Jumps, |ui| {
            jumps(ui, bar, &mut answers);
            ui.separator();
        });
        drawn.leading = ui.cursor().left() - from;
        // The middle: the project, and the field of the palette.
        // Centred on the window as in VS Code, and narrow enough to leave empty bar on both sides to move the window.
        let hover = Hover { says: bar.path, ..Hover::new(text(SEARCH), bar.palette_key) };
        let room = ui.available_rect_before_wrap();
        // An icon too where the field has no room, in a window that is not narrow: the search is always on the bar.
        let clicked = match field_rect(room, ui.ctx().content_rect().center().x).filter(|_| whole && !bar.narrow) {
            Some(rect) => hover.on(field(ui, rect, bar.project, bar.palette_key)).clicked(),
            None => icon::button(ui, Icon::Search, true, hover).clicked(),
        };
        if clicked {
            answers.push(Answer::OpenPalette);
        }
    });
    answers
}

/// The field of the palette in `rect`: a magnifying glass, the project, and the key at its end.
fn field(ui: &mut egui::Ui, rect: egui::Rect, project: Option<&str>, key: Option<&str>) -> egui::Response {
    let response = ui.interact(rect, ui.scope_id().with("search"), egui::Sense::click());
    let tokens = crate::theme::Tokens::of(ui.ctx());
    let line = if response.has_focus() { tokens.accent } else { tokens.border };
    let ground = if response.hovered() { tokens.hover } else { tokens.chrome };
    let radius = f32::from(crate::theme::RADIUS);
    ui.painter().rect(rect, radius, ground, egui::Stroke::new(1.0, line), egui::StrokeKind::Inside);
    let inside = rect.shrink2(Vec2::new(8.0, 0.0));
    let glass = egui::Rect::from_center_size(egui::pos2(inside.left() + 7.0, inside.center().y), Vec2::splat(14.0));
    icon::paint(ui, glass, Icon::Search, tokens.text_weak);
    let mut room = egui::Rect::from_min_max(egui::pos2(glass.right() + 8.0, inside.top()), inside.max);
    let font = egui::TextStyle::Body.resolve(ui.style());
    let width = |text: &str| ui.painter().layout_no_wrap(text.to_owned(), font.clone(), tokens.text_weak).size().x;
    // What it does is never cut: said shorter, else by the magnifying glass alone. Its hover says it whole, with the key.
    let says = [SEARCH, SEARCH_SHORT].into_iter().map(text).find(|says| width(says) <= room.width()).unwrap_or_default();
    let (text, colour) = project.map_or((says, tokens.text_weak), |project| (project, tokens.text));
    if let Some(key) = key {
        // The project keeps a third of the field at least, and what the field does its whole width.
        let (kept, gap) = if project.is_some() { (room.width() / 3.0, 8.0) } else { (width(says) + 8.0, 0.0) };
        room.max.x -= crate::key::paint_at_end(ui, key, room, room.width() - kept) + gap;
    }
    let mut line = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, colour);
    line.wrap = egui::text::TextWrapping::truncate_at_width(room.width().max(0.0));
    let galley = ui.painter().layout_job(line);
    ui.painter().galley(egui::pos2(room.left(), room.center().y - galley.size().y / 2.0), galley, colour);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, kit_i18n::text(SEARCH)));
    response
}

/// The end of the bar, before the buttons of the window: the segments, then the tools, the first one rightmost.
fn trailing(ui: &mut egui::Ui, bar: &Bar, drawn: &mut Drawn) -> Vec<Answer> {
    let mut answers = Vec::new();
    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 0.0);
        drawn.begin(&SEGMENTS);
        drawn.begin(&[Part::Areas, Part::Greyed]);
        let from = ui.cursor().left();
        for segment in bar.right {
            drawn.part(ui, Part::of(segment), |ui| answers.extend(self::segment(ui, segment)));
        }
        if let Some(offer) = bar.offer {
            let gone = [Part::OfferText, Part::OfferShort].into_iter().filter(|part| !drawn.has(*part)).count();
            answers.extend(offer.show(ui, gone));
        }
        answers.extend(bar.report.and_then(|report| self::tool(ui, report)));
        if !bar.areas.is_empty() {
            drawn.part(ui, Part::Areas, |ui| answers.extend(toggles(ui, bar.areas)));
        }
        if !bar.tools.is_empty() && !(bar.right.is_empty() && bar.areas.is_empty() && bar.offer.is_none()) {
            ui.separator();
        }
        for tool in bar.tools.iter().rev() {
            if tool.enabled {
                answers.extend(self::tool(ui, tool));
            } else {
                drawn.part(ui, Part::Greyed, |ui| answers.extend(self::tool(ui, tool)));
            }
        }
        drawn.trailing = ui.cursor().left() - from;
    });
    answers
}

/// A tool, and what a click on it asks.
fn tool(ui: &mut egui::Ui, tool: &Tool) -> Option<Answer> {
    let response = match tool.on {
        Some(on) => icon::toggle(ui, tool.icon, on, tool.enabled, &tool.hover),
        None => icon::button(ui, tool.icon, tool.enabled, &tool.hover),
    };
    response.clicked().then(|| Answer::Segment(tool.command.clone()))
}

/// A segment of the end of the bar, and what a click on it asks.
fn segment(ui: &mut egui::Ui, segment: &Segment) -> Option<Answer> {
    let mut response = ui.add(egui::Button::new(RichText::new(&segment.text).small()).frame(false));
    if let Some(hover) = &segment.hover {
        response = response.on_hover_text(hover.as_str());
    }
    let command = segment.command.clone().filter(|_| response.clicked())?;
    Some(if segment.opens { Answer::Opens(command, response.rect) } else { Answer::Segment(command) })
}

/// The toggles of the areas, side by side, and the one clicked.
fn toggles(ui: &mut egui::Ui, areas: &[AreaToggle]) -> Option<Answer> {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let mut clicked = None;
        for (at, area) in areas.iter().enumerate() {
            let (shown, hover) = match &area.shown {
                Ok(shown) => (Some(*shown), Hover::new(&area.name, area.key.as_deref()).says(&area.says)),
                Err(why) => (None, Hover::from(why)),
            };
            if icon::area(ui, area.icon, shown, &area.name, hover).clicked() {
                clicked = Some(Answer::Area(at));
            }
        }
        clicked
    })
    .inner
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

fn hover(what: &str, detail: Option<&str>, nothing: &str) -> String {
    match detail {
        Some(detail) => tf!("{what}: {detail}", what, detail),
        None => nothing.to_owned(),
    }
}

/// What the field of the palette does.
const SEARCH: &str = en!("Search or run a command");
/// The same, in a field too narrow for it.
const SEARCH_SHORT: &str = en!("Search");
/// The empty bar kept to move the window, however narrow it is.
const LEAST_DRAG_ROOM: f32 = 32.0;
/// The field of the palette: its widest, its narrowest before it is an icon, its height.
const FIELD_WIDTH: f32 = 360.0;
const FIELD_MIN_WIDTH: f32 = 140.0;
const FIELD_HEIGHT: f32 = 26.0;
/// The height of the field in a window as narrow as a column, on a row of icons.
const COLUMN_FIELD_HEIGHT: f32 = 22.0;
/// The margin around each row of the bar of a column.
const COLUMN_MARGIN: egui::Margin = egui::Margin::symmetric(6, 2);
/// The empty bar kept on each side of the field, to move the window.
const DRAG_ROOM: f32 = 48.0;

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
