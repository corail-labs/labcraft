//! The icons of the shell: SVG files of Lucide (`assets/icons/lucide/`), tinted when they are drawn. Not glyphs: a glyph
//! that no installed face has would stop egui, and the web has no fonts of the system to fall back on. A host calls
//! [`install`] once on its context before the first icon is drawn; without it no icon shows.

use std::sync::OnceLock;

use egui::{Color32, Rect, Response, Sense, Vec2};
use std::collections::HashMap;
use std::sync::Arc;

use crate::key::Hover;

/// An icon of the shell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Home,
    /// An arrow pointing left: back to the window that this one comes from, or to where the last jump started.
    Back,
    /// An arrow pointing right: to where Back left.
    Forward,
    /// An arrow pointing up: the one before, of what a search found.
    Previous,
    /// An arrow pointing down: the next one.
    Next,
    Undo,
    Redo,
    Close,
    /// The views of a tab (ide.md 3): two nodes and a wire.
    Diagram,
    /// Lines of text.
    Text,
    /// A table with a column of names: the form of a type (#277).
    Table,
    /// Two columns of dots: the grip that drags a line (#277).
    Grip,
    /// A box with its terminals.
    Block,
    /// Two columns: the text beside the diagram.
    Split,
    /// Two columns, a knob in the left one: the panel beside the diagram.
    PanelSplit,
    /// A front panel: a window with a knob and a gauge.
    Panel,
    /// Four corners: fit the diagram to the view.
    Fit,
    /// A frame with an arrow leaving it at its top right: move the tab into a window of its own.
    Detach,
    /// A frame with an arrow coming into it: move the window back among the tabs.
    Dock,
    /// Three sliders: the inspector, the settings of what is selected.
    Inspector,
    /// Four squares: the palette of functions.
    Palette,
    /// A triangle in a circle: the panel of the runs.
    Runs,
    /// An exclamation mark in a circle: the panel of the problems.
    Problems,
    /// An exclamation mark in a triangle: a warning.
    Warning,
    /// A window with a column on its left, a strip at its bottom, a column on its right: the areas beside the canvas.
    AreaLeft,
    AreaBottom,
    AreaRight,
    /// Three dots in a line: more of what is before it.
    More,
    /// Three dots in a column: the menu of a view.
    Menu,
    /// A magnifying glass.
    Search,
    /// A box: the panel of the builds.
    Build,
    /// A frame with a prompt in it: the lines that a program writes.
    Console,
    /// A bug: the panel of the debugger.
    Debug,
    /// The head of a robot: the panel of the AI agent.
    Agent,
    /// A frame with an arrow leaving it: a link that opens in the browser.
    Browser,
    /// A triangle pointing right: run the function.
    Run,
    /// A square: stop the run.
    Stop,
    /// A line of a signal: record the values of a run.
    Record,
    /// A clock: the clock of a run, real or simulated.
    Clock,
    /// Two windows side by side: every function in a window of its own.
    DetachedMode,
    /// A gear: the `Settings` dialog (ide.md 2).
    Settings,
    /// A sun: the light theme.
    Sun,
    /// A crescent moon: the dark theme.
    Moon,
    /// A folder, in a tree of files.
    Folder,
    /// A file of code, in a tree of files.
    File,
    /// A plus sign: what a view can make.
    Add,
    /// A line at the height of the middle: fold the area of a view.
    Fold,
    /// Two chevrons that point at each other: fold every folder of a tree.
    CollapseAll,
    /// A target: find in a tree what the window shows.
    Locate,
    /// A closed padlock: kept for the files beside it.
    Lock,
    /// Two small letters: a name, among the results of a search.
    Name,
    /// Quotation marks: a constant.
    Constant,
    /// The mark of a paragraph: a line of documentation.
    Documentation,
    /// A capital and a small letter: a search that tells them apart.
    MatchCase,
    /// Two letters over a bracket: a search of whole words.
    WholeWord,
    /// An arrow pointing down into a tray: a newer version to install.
    Update,
    /// An exclamation mark in a square bubble: say that something is wrong.
    Report,
}

/// A button showing an icon that can be on, as one of a group (the views of a tab): its hover text names it; the one on
/// has the background of the selection and a line of the accent under it.
pub fn toggle<'a>(ui: &mut egui::Ui, icon: Icon, on: bool, enabled: bool, hover: impl Into<Hover<'a>>) -> Response {
    let hover = hover.into();
    drawn_toggle(ui, icon, None, hover.text, on, enabled, hover)
}

/// A toggle showing an icon then a short text that says its state, for a choice that must read without a hover: drawn
/// as [`toggle`], on or off; `name` names it for the readers of the screen, whatever its state.
pub fn toggle_text(ui: &mut egui::Ui, icon: Icon, text: &str, name: &str, on: bool, enabled: bool, hover: Hover<'_>) -> Response {
    drawn_toggle(ui, icon, Some(text), name, on, enabled, hover)
}

/// [`toggle`] and [`toggle_text`]: the icon, then the text if there is one.
fn drawn_toggle(ui: &mut egui::Ui, icon: Icon, text: Option<&str>, name: &str, on: bool, enabled: bool, hover: Hover<'_>) -> Response {
    let visuals = ui.visuals();
    let colour = if !enabled {
        visuals.weak_text_color().gamma_multiply(0.6)
    } else if on {
        visuals.strong_text_color()
    } else {
        visuals.weak_text_color()
    };
    let height = ui.spacing().interact_size.y;
    let galley = text.map(|text| ui.painter().layout_no_wrap(text.to_owned(), egui::TextStyle::Button.resolve(ui.style()), colour));
    let size = match &galley {
        Some(galley) => Vec2::new(width_with(galley), height),
        None => Vec2::new(toggle_width(ui, None), height),
    };
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    if ui.is_rect_visible(rect) {
        let visuals = ui.visuals();
        if on {
            ui.painter().rect_filled(rect, visuals.widgets.active.corner_radius, visuals.selection.bg_fill);
            let line = egui::Rect::from_min_max(egui::pos2(rect.left() + 5.0, rect.bottom() - 2.0), egui::pos2(rect.right() - 5.0, rect.bottom()));
            ui.painter().rect_filled(line, 1.0, visuals.hyperlink_color);
        } else if response.hovered() && enabled {
            ui.painter().rect_filled(rect, visuals.widgets.hovered.corner_radius, visuals.widgets.hovered.weak_bg_fill);
        }
        match galley {
            Some(galley) => paint_with(ui, rect, icon, galley, colour),
            None => paint(ui, Rect::from_center_size(rect.center(), Vec2::splat(16.0)), icon, colour),
        }
    }
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, on, name));
    hover.on(response)
}

/// `text` as a button writes it.
fn laid(ui: &egui::Ui, text: &str) -> Arc<egui::Galley> {
    ui.painter().layout_no_wrap(text.to_owned(), egui::TextStyle::Button.resolve(ui.style()), Color32::PLACEHOLDER)
}

/// The width of [`toggle`], or of [`toggle_text`] with `text`.
pub(crate) fn toggle_width(ui: &egui::Ui, text: Option<&str>) -> f32 {
    text.map_or_else(|| ui.spacing().interact_size.y + 4.0, |text| width_with(&laid(ui, text)))
}

/// The room at the two sides of the text of a [`text_button`].
const TEXT_PAD: f32 = 12.0;

/// The width of [`text_button`].
pub(crate) fn text_button_width(ui: &egui::Ui, text: &str) -> f32 {
    laid(ui, text).size().x + TEXT_PAD
}

/// The width of a button showing an icon then `text`.
fn width_with(text: &egui::Galley) -> f32 {
    6.0 + 16.0 + 4.0 + text.size().x + 8.0
}

/// Paints `icon` then `text` in `rect`, the rect of a button as wide as [`width_with`] says.
fn paint_with(ui: &egui::Ui, rect: Rect, icon: Icon, text: Arc<egui::Galley>, colour: Color32) {
    let place = Rect::from_center_size(egui::pos2(rect.left() + 6.0 + 8.0, rect.center().y), Vec2::splat(16.0));
    paint(ui, place, icon, colour);
    let at = egui::pos2(place.right() + 4.0, rect.center().y - text.size().y / 2.0);
    ui.painter().galley(at, text, colour);
}

/// The toggle of an area of the window ([`Icon::AreaLeft`] and the two others), named `name`: its part of the icon is filled
/// while the area is shown. With no state, the area has nothing to show: the toggle is greyed, and its hover says why.
pub fn area<'a>(ui: &mut egui::Ui, icon: Icon, shown: Option<bool>, name: &str, hover: impl Into<Hover<'a>>) -> Response {
    let size = Vec2::splat(ui.spacing().interact_size.y);
    let sense = if shown.is_some() { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact(&response);
        if shown.is_some() && (response.hovered() || response.has_focus()) {
            ui.painter().rect_filled(rect, visuals.corner_radius, visuals.weak_bg_fill);
        }
        let colour = if shown.is_some() { visuals.fg_stroke.color } else { ui.visuals().weak_text_color().gamma_multiply(0.6) };
        let place = Rect::from_center_size(rect.center(), Vec2::splat(16.0));
        if let Some(part) = icon.part().filter(|_| shown == Some(true)) {
            // Drawn on the grid of 24 of the icon.
            let on_grid = |at: egui::Pos2| place.min + at.to_vec2() * (place.width() / 24.0);
            ui.painter().rect_filled(Rect::from_min_max(on_grid(part.min), on_grid(part.max)), 0.0, colour);
        }
        paint(ui, place, icon, colour);
    }
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, shown.is_some(), shown.unwrap_or_default(), name));
    hover.into().on(response)
}

/// A button showing an icon, named by its hover text; greyed when not enabled.
pub fn button<'a>(ui: &mut egui::Ui, icon: Icon, enabled: bool, hover: impl Into<Hover<'a>>) -> Response {
    let hover = hover.into();
    named_button(ui, icon, enabled, hover.text, hover)
}

/// [`button`], named `name` for the readers of the screen where its hover says something else: why it is greyed.
pub fn named_button(ui: &mut egui::Ui, icon: Icon, enabled: bool, name: &str, hover: Hover<'_>) -> Response {
    let size = Vec2::splat(ui.spacing().interact_size.y);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact(&response);
        if response.hovered() && enabled {
            ui.painter().rect_filled(rect, visuals.corner_radius, visuals.weak_bg_fill);
        }
        let colour = if enabled { visuals.fg_stroke.color } else { ui.visuals().weak_text_color() };
        paint(ui, Rect::from_center_size(rect.center(), Vec2::splat(16.0)), icon, colour);
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, name));
    hover.on(response)
}

/// A button showing `text` alone, named by its hover text; greyed when not enabled.
pub fn text_button(ui: &mut egui::Ui, text: &str, enabled: bool, hover: Hover<'_>) -> Response {
    let galley = ui.painter().layout_no_wrap(text.to_owned(), egui::TextStyle::Button.resolve(ui.style()), Color32::PLACEHOLDER);
    let size = Vec2::new(galley.size().x + TEXT_PAD, ui.spacing().interact_size.y);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact(&response);
        if enabled && (response.hovered() || response.has_focus()) {
            ui.painter().rect_filled(rect, visuals.corner_radius, visuals.weak_bg_fill);
        }
        let colour = if enabled { visuals.fg_stroke.color } else { ui.visuals().weak_text_color() };
        ui.painter().galley(rect.center() - galley.size() / 2.0, galley, colour);
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, hover.text));
    hover.on(response)
}

/// [`named_button`] greyed, which a click still works: what it does cannot be done, and the click leads to why. A dot of the colour
/// `mark` at its corner sets it apart from one that does nothing.
pub fn marked_button(ui: &mut egui::Ui, icon: Icon, mark: Color32, name: &str, hover: Hover<'_>) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(ui.spacing().interact_size.y), Sense::click());
    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact(&response);
        if response.hovered() || response.has_focus() {
            ui.painter().rect_filled(rect, visuals.corner_radius, visuals.weak_bg_fill);
        }
        let drawn = Rect::from_center_size(rect.center(), Vec2::splat(16.0));
        paint(ui, drawn, icon, ui.visuals().weak_text_color());
        ui.painter().circle_filled(drawn.right_bottom() - Vec2::splat(2.0), 3.5, mark);
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    hover.on(response)
}

/// A button showing an icon then `text`, cut where it is wider than `most`, and named by its hover text.
pub fn button_text(ui: &mut egui::Ui, icon: Icon, text: &str, most: f32, hover: Hover<'_>) -> Response {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, Color32::PLACEHOLDER);
    job.wrap = egui::text::TextWrapping::truncate_at_width(most);
    let galley = ui.painter().layout_job(job);
    let size = Vec2::new(width_with(&galley), ui.spacing().interact_size.y);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact(&response);
        if response.hovered() || response.has_focus() {
            ui.painter().rect_filled(rect, visuals.corner_radius, visuals.weak_bg_fill);
        }
        paint_with(ui, rect, icon, galley, visuals.fg_stroke.color);
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, hover.text));
    hover.on(response)
}

/// The width of [`accent_button`] with `text`.
pub(crate) fn accent_width(ui: &egui::Ui, text: Option<&str>) -> f32 {
    let text = text.map(|text| ui.painter().layout_no_wrap(text.to_owned(), egui::TextStyle::Button.resolve(ui.style()), Color32::PLACEHOLDER));
    text.map_or(ui.spacing().interact_size.y, |text| width_with(&text))
}

/// A button filled with the accent: an icon, then `text` if there is one. `name` names it for the readers of the screen, and is
/// its hover where it does not show whole.
pub(crate) fn accent_button(ui: &mut egui::Ui, icon: Icon, text: Option<&str>, name: &str) -> Response {
    let tokens = crate::theme::Tokens::of(ui.ctx());
    let size = Vec2::new(accent_width(ui, text), ui.spacing().interact_size.y);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        // Towards the text of the theme: away from what is written on the accent, which stays as easy to read.
        let fill = if response.hovered() { tokens.accent.lerp_to_gamma(tokens.text, 0.15) } else { tokens.accent };
        let radius = f32::from(crate::theme::RADIUS);
        ui.painter().rect_filled(rect, radius, fill);
        if response.has_focus() {
            ui.painter().rect_stroke(rect, radius, egui::Stroke::new(2.0, tokens.text), egui::StrokeKind::Inside);
        }
        match text {
            Some(text) => {
                let galley = ui.painter().layout_no_wrap(text.to_owned(), egui::TextStyle::Button.resolve(ui.style()), tokens.on_accent);
                paint_with(ui, rect, icon, galley, tokens.on_accent);
            }
            None => paint(ui, Rect::from_center_size(rect.center(), Vec2::splat(16.0)), icon, tokens.on_accent),
        }
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    if text == Some(name) { response } else { response.on_hover_text(name) }
}

/// An icon before the label of a line (a tree of files): 14 points, in `colour`, the height of a line.
pub fn leading(ui: &mut egui::Ui, icon: Icon, colour: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(16.0, ui.spacing().interact_size.y), Sense::hover());
    if ui.is_rect_visible(rect) {
        paint(ui, Rect::from_center_size(rect.center(), Vec2::splat(14.0)), icon, colour);
    }
}

/// The SVG files of Lucide that the icons are, and one drawn after them (ISC, `assets/icons/lucide/`, `ATTRIBUTION.md`), by
/// their name.
const LUCIDE: &[(&str, &[u8])] = &[
    ("activity", include_bytes!("../../../assets/icons/lucide/activity.svg")),
    ("app-window", include_bytes!("../../../assets/icons/lucide/app-window.svg")),
    ("arrow-down", include_bytes!("../../../assets/icons/lucide/arrow-down.svg")),
    ("arrow-left", include_bytes!("../../../assets/icons/lucide/arrow-left.svg")),
    ("arrow-right", include_bytes!("../../../assets/icons/lucide/arrow-right.svg")),
    ("arrow-up", include_bytes!("../../../assets/icons/lucide/arrow-up.svg")),
    ("bot", include_bytes!("../../../assets/icons/lucide/bot.svg")),
    ("box", include_bytes!("../../../assets/icons/lucide/box.svg")),
    ("bug", include_bytes!("../../../assets/icons/lucide/bug.svg")),
    ("case-lower", include_bytes!("../../../assets/icons/lucide/case-lower.svg")),
    ("case-sensitive", include_bytes!("../../../assets/icons/lucide/case-sensitive.svg")),
    ("chevrons-down-up", include_bytes!("../../../assets/icons/lucide/chevrons-down-up.svg")),
    ("circle-alert", include_bytes!("../../../assets/icons/lucide/circle-alert.svg")),
    ("circle-play", include_bytes!("../../../assets/icons/lucide/circle-play.svg")),
    ("clock", include_bytes!("../../../assets/icons/lucide/clock.svg")),
    ("columns-2", include_bytes!("../../../assets/icons/lucide/columns-2.svg")),
    ("columns-2-knob", include_bytes!("../../../assets/icons/lucide/columns-2-knob.svg")),
    ("download", include_bytes!("../../../assets/icons/lucide/download.svg")),
    ("ellipsis", include_bytes!("../../../assets/icons/lucide/ellipsis.svg")),
    ("ellipsis-vertical", include_bytes!("../../../assets/icons/lucide/ellipsis-vertical.svg")),
    ("file-code", include_bytes!("../../../assets/icons/lucide/file-code.svg")),
    ("folder", include_bytes!("../../../assets/icons/lucide/folder.svg")),
    ("gauge", include_bytes!("../../../assets/icons/lucide/gauge.svg")),
    ("grip-vertical", include_bytes!("../../../assets/icons/lucide/grip-vertical.svg")),
    ("house", include_bytes!("../../../assets/icons/lucide/house.svg")),
    ("layout-grid", include_bytes!("../../../assets/icons/lucide/layout-grid.svg")),
    ("locate-fixed", include_bytes!("../../../assets/icons/lucide/locate-fixed.svg")),
    ("lock", include_bytes!("../../../assets/icons/lucide/lock.svg")),
    ("message-square-warning", include_bytes!("../../../assets/icons/lucide/message-square-warning.svg")),
    ("minus", include_bytes!("../../../assets/icons/lucide/minus.svg")),
    ("moon", include_bytes!("../../../assets/icons/lucide/moon.svg")),
    ("panel-bottom", include_bytes!("../../../assets/icons/lucide/panel-bottom.svg")),
    ("panel-left", include_bytes!("../../../assets/icons/lucide/panel-left.svg")),
    ("panel-right", include_bytes!("../../../assets/icons/lucide/panel-right.svg")),
    ("pilcrow", include_bytes!("../../../assets/icons/lucide/pilcrow.svg")),
    ("play", include_bytes!("../../../assets/icons/lucide/play.svg")),
    ("plus", include_bytes!("../../../assets/icons/lucide/plus.svg")),
    ("quote", include_bytes!("../../../assets/icons/lucide/quote.svg")),
    ("redo-2", include_bytes!("../../../assets/icons/lucide/redo-2.svg")),
    ("scan", include_bytes!("../../../assets/icons/lucide/scan.svg")),
    ("search", include_bytes!("../../../assets/icons/lucide/search.svg")),
    ("sliders-horizontal", include_bytes!("../../../assets/icons/lucide/sliders-horizontal.svg")),
    ("square", include_bytes!("../../../assets/icons/lucide/square.svg")),
    ("square-arrow-down-left", include_bytes!("../../../assets/icons/lucide/square-arrow-down-left.svg")),
    ("square-arrow-out-up-right", include_bytes!("../../../assets/icons/lucide/square-arrow-out-up-right.svg")),
    ("square-function", include_bytes!("../../../assets/icons/lucide/square-function.svg")),
    ("square-terminal", include_bytes!("../../../assets/icons/lucide/square-terminal.svg")),
    ("settings", include_bytes!("../../../assets/icons/lucide/settings.svg")),
    ("sun", include_bytes!("../../../assets/icons/lucide/sun.svg")),
    ("table-properties", include_bytes!("../../../assets/icons/lucide/table-properties.svg")),
    ("text", include_bytes!("../../../assets/icons/lucide/text.svg")),
    ("triangle-alert", include_bytes!("../../../assets/icons/lucide/triangle-alert.svg")),
    ("undo-2", include_bytes!("../../../assets/icons/lucide/undo-2.svg")),
    ("whole-word", include_bytes!("../../../assets/icons/lucide/whole-word.svg")),
    ("workflow", include_bytes!("../../../assets/icons/lucide/workflow.svg")),
    ("x", include_bytes!("../../../assets/icons/lucide/x.svg")),
];

impl Icon {
    /// The part of the icon of an area that stands for the area, on the grid of 24 of the icon.
    fn part(self) -> Option<Rect> {
        let part = |left, top, right, bottom| Some(Rect::from_min_max(egui::pos2(left, top), egui::pos2(right, bottom)));
        match self {
            Icon::AreaLeft => part(4.0, 4.0, 9.0, 20.0),
            Icon::AreaBottom => part(4.0, 15.0, 20.0, 20.0),
            Icon::AreaRight => part(15.0, 4.0, 20.0, 20.0),
            _ => None,
        }
    }

    /// The name of its file in `assets/icons/lucide/`: a Lucide icon, or one drawn after one.
    pub fn lucide(self) -> &'static str {
        match self {
            Icon::Home => "house",
            Icon::Back => "arrow-left",
            Icon::Forward => "arrow-right",
            Icon::Previous => "arrow-up",
            Icon::Next => "arrow-down",
            Icon::Undo => "undo-2",
            Icon::Redo => "redo-2",
            Icon::Close => "x",
            Icon::Diagram => "workflow",
            Icon::Text => "text",
            Icon::Table => "table-properties",
            Icon::Grip => "grip-vertical",
            Icon::Block => "square-function",
            Icon::Split => "columns-2",
            Icon::PanelSplit => "columns-2-knob",
            Icon::Panel => "gauge",
            Icon::Fit => "scan",
            Icon::Detach => "square-arrow-out-up-right",
            Icon::Dock => "square-arrow-down-left",
            Icon::Inspector => "sliders-horizontal",
            Icon::Palette => "layout-grid",
            Icon::Runs => "circle-play",
            Icon::Problems => "circle-alert",
            Icon::Warning => "triangle-alert",
            Icon::AreaLeft => "panel-left",
            Icon::AreaBottom => "panel-bottom",
            Icon::AreaRight => "panel-right",
            Icon::More => "ellipsis",
            Icon::Menu => "ellipsis-vertical",
            Icon::Search => "search",
            Icon::Build => "box",
            Icon::Console => "square-terminal",
            Icon::Debug => "bug",
            Icon::Agent => "bot",
            Icon::Browser => "square-arrow-out-up-right",
            Icon::Run => "play",
            Icon::Stop => "square",
            Icon::Record => "activity",
            Icon::Clock => "clock",
            Icon::DetachedMode => "app-window",
            Icon::Settings => "settings",
            Icon::Sun => "sun",
            Icon::Moon => "moon",
            Icon::Folder => "folder",
            Icon::File => "file-code",
            Icon::Add => "plus",
            Icon::Fold => "minus",
            Icon::CollapseAll => "chevrons-down-up",
            Icon::Locate => "locate-fixed",
            Icon::Lock => "lock",
            Icon::Name => "case-lower",
            Icon::Constant => "quote",
            Icon::Documentation => "pilcrow",
            Icon::MatchCase => "case-sensitive",
            Icon::WholeWord => "whole-word",
            Icon::Update => "download",
            Icon::Report => "message-square-warning",
        }
    }
}

/// The SVG of each icon, by its Lucide name, with the URI the image loader keys it by: made once for the life of the
/// app, so that a paint does not allocate it again.
type Icons = HashMap<&'static str, (&'static str, Arc<[u8]>)>;

/// The icons, prepared once: white, so that a tint gives each its colour, with a stroke a little thinner than Lucide's 2.
fn icons() -> &'static Icons {
    static ICONS: OnceLock<Icons> = OnceLock::new();
    ICONS.get_or_init(|| {
        LUCIDE
            .iter()
            .map(|(name, bytes)| {
                let text = String::from_utf8_lossy(bytes).replace("currentColor", "white").replace("stroke-width=\"2\"", "stroke-width=\"1.75\"");
                let uri: &'static str = Box::leak(format!("bytes://kit-shell/lucide/{name}.svg").into_boxed_str());
                (*name, (uri, Arc::from(text.into_bytes())))
            })
            .collect()
    })
}

/// The image of the icon named `name`, or of `x` for a name the set does not hold; none if neither is there.
fn source(name: &str) -> Option<egui::ImageSource<'static>> {
    let (uri, bytes) = icons().get(name).or_else(|| icons().get("x"))?;
    Some(egui::ImageSource::Bytes { uri: (*uri).into(), bytes: egui::load::Bytes::Shared(Arc::clone(bytes)) })
}

/// The image of `icon`, white, for a widget that draws and tints it itself.
pub(crate) fn image(icon: Icon) -> Option<egui::Image<'static>> {
    source(icon.lucide()).map(egui::Image::new)
}

/// Installs the loader of the SVG files of the icons on the context: once, before the first icon is drawn.
pub fn install(ctx: &egui::Context) {
    egui_extras::install_image_loaders(ctx);
}

/// Paints `icon` within `rect`, in `colour`.
pub fn paint(ui: &egui::Ui, rect: Rect, icon: Icon, colour: Color32) {
    if let Some(source) = source(icon.lucide()) {
        egui::Image::new(source).tint(colour).fit_to_exact_size(rect.size()).paint_at(ui, rect);
    }
}
