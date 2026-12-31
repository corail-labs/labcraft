//! The look of the shell: colour tokens, radii, spacing and type, for a dark and a light theme. Widgets read
//! [`Tokens::of`] rather than colours of their own, and [`install`] gives egui the same values, so that its widgets and
//! the docking of `craft-ui` follow. Only defaults: the user changes them (ide.md 10).

use std::sync::Arc;

use craft_theme::{AppSizes, ColorToken, Size, SizeValue, ThemeDef, ThemeId};
use craft_ui_contract::contract::{ShowContainer, ThemeScope};
use craft_ui_shell::layout_components::Stack;
use egui::{Color32, CornerRadius, FontFamily, FontId, Rect, Shadow, Stroke, TextStyle, Theme, Vec2};

/// A look: the same layout, other colours.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Look {
    /// Neutral graphite, indigo accent.
    #[default]
    Studio,
    /// Blue slate, teal accent.
    Lab,
    /// Warm graphite, the yellow of the mark of LabCraft as the accent: a dark gold in the light theme, where yellow is too pale.
    LabCraft,
}

impl Look {
    /// The name of the look, as the settings keep it.
    pub fn name(self) -> &'static str {
        match self {
            Look::Studio => "studio",
            Look::Lab => "lab",
            Look::LabCraft => "labcraft",
        }
    }

    /// The look named `name`: `studio`, `lab` or `labcraft`.
    pub fn named(name: &str) -> Option<Look> {
        match name.trim() {
            "studio" => Some(Look::Studio),
            "lab" => Some(Look::Lab),
            "labcraft" => Some(Look::LabCraft),
            _ => None,
        }
    }
}

/// The colours of a theme.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tokens {
    pub dark: bool,
    /// Behind everything: the top bar, the status bar and the bars of icons are of it, and only the panels stand out of it.
    pub window: Color32,
    /// The panels of the window, with their headers and their toolbars.
    pub chrome: Color32,
    /// What is no panel of the window: the start page alone.
    pub base: Color32,
    /// Under the content: the canvas around the drawing, the fields.
    pub sunken: Color32,
    /// Above the panels: buttons, cards, menus, windows.
    pub raised: Color32,
    pub border: Color32,
    /// Around the controls that stand on `raised`, those of a dialog, where `border` is not seen in the dark theme.
    pub edge: Color32,
    pub hover: Color32,
    pub text: Color32,
    pub text_weak: Color32,
    pub accent: Color32,
    /// The background of what is selected.
    pub accent_soft: Color32,
    /// Text on the accent.
    pub on_accent: Color32,
    pub danger: Color32,
    /// Text on the danger.
    pub on_danger: Color32,
    pub warn: Color32,
    /// Text on the warning colour.
    pub on_warn: Color32,
    /// Behind what a search found in a text.
    pub found: Color32,
    /// Text on it.
    pub on_found: Color32,
    /// Around what a search found in a drawing.
    pub found_edge: Color32,
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

impl Tokens {
    /// The tokens of `look` in the dark or light theme.
    pub const fn new(look: Look, dark: bool) -> Tokens {
        match (look, dark) {
            (Look::Studio, true) => Tokens {
                dark,
                window: rgb(0x27282d),
                chrome: rgb(0x18191c),
                base: rgb(0x27282d),
                sunken: rgb(0x141518),
                raised: rgb(0x2a2b31),
                border: rgb(0x303238),
                edge: rgb(0x565963),
                hover: rgb(0x33353c),
                text: rgb(0xe4e5e9),
                text_weak: rgb(0xa0a2ab),
                accent: rgb(0x7c8cff),
                accent_soft: rgb(0x2c3260),
                on_accent: rgb(0x0d1030),
                danger: rgb(0xf5827a),
                on_danger: rgb(0x2a0705),
                warn: rgb(0xe0a23a),
                on_warn: rgb(0x241600),
                found: rgb(0x7a5b00),
                on_found: rgb(0xfff3cf),
                found_edge: rgb(0xd9a300),
            },
            (Look::Studio, false) => Tokens {
                dark,
                window: rgb(0xe8e9ee),
                chrome: rgb(0xfbfbfc),
                base: rgb(0xe8e9ee),
                sunken: rgb(0xffffff),
                raised: rgb(0xffffff),
                border: rgb(0xdedfe4),
                edge: rgb(0xdedfe4),
                hover: rgb(0xdcdde5),
                text: rgb(0x1c1d22),
                text_weak: rgb(0x5d6069),
                accent: rgb(0x4f5bd5),
                accent_soft: rgb(0xdfe2fb),
                on_accent: rgb(0xffffff),
                danger: rgb(0xb02a21),
                on_danger: rgb(0xffffff),
                warn: rgb(0x7d4e00),
                on_warn: rgb(0xffffff),
                found: rgb(0xffd866),
                on_found: rgb(0x1c1d22),
                found_edge: rgb(0xf2b705),
            },
            (Look::Lab, true) => Tokens {
                dark,
                window: rgb(0x212b37),
                chrome: rgb(0x131920),
                base: rgb(0x212b37),
                sunken: rgb(0x10151b),
                raised: rgb(0x222c38),
                border: rgb(0x2a3542),
                edge: rgb(0x4b5c70),
                hover: rgb(0x2c3846),
                text: rgb(0xdce5ee),
                text_weak: rgb(0x97a6b8),
                accent: rgb(0x2fbfae),
                accent_soft: rgb(0x173f3e),
                on_accent: rgb(0x06201d),
                danger: rgb(0xf5827a),
                on_danger: rgb(0x2a0705),
                warn: rgb(0xe0a23a),
                on_warn: rgb(0x241600),
                found: rgb(0x7a5b00),
                on_found: rgb(0xfff3cf),
                found_edge: rgb(0xd9a300),
            },
            (Look::Lab, false) => Tokens {
                dark,
                window: rgb(0xe2e8ef),
                chrome: rgb(0xfafcfd),
                base: rgb(0xe2e8ef),
                sunken: rgb(0xffffff),
                raised: rgb(0xffffff),
                border: rgb(0xd3dbe4),
                edge: rgb(0xd3dbe4),
                hover: rgb(0xd5dde6),
                text: rgb(0x16202b),
                text_weak: rgb(0x536070),
                accent: rgb(0x0a7267),
                accent_soft: rgb(0xd3efeb),
                on_accent: rgb(0xffffff),
                danger: rgb(0xb02a21),
                on_danger: rgb(0xffffff),
                warn: rgb(0x7d4e00),
                on_warn: rgb(0xffffff),
                found: rgb(0xffd866),
                on_found: rgb(0x1c1d22),
                found_edge: rgb(0xf2b705),
            },
            (Look::LabCraft, true) => Tokens {
                dark,
                window: rgb(0x292826),
                chrome: rgb(0x191918),
                base: rgb(0x292826),
                sunken: rgb(0x131313),
                raised: rgb(0x2b2a28),
                border: rgb(0x35332f),
                edge: rgb(0x5b5850),
                hover: rgb(0x37352f),
                text: rgb(0xebe9e4),
                text_weak: rgb(0xb4b0a6),
                accent: rgb(0xf7b500),
                accent_soft: rgb(0x4a3a0e),
                on_accent: rgb(0x1c1c1c),
                danger: rgb(0xf5827a),
                on_danger: rgb(0x2a0705),
                warn: rgb(0xf0954f),
                on_warn: rgb(0x241000),
                found: rgb(0x8a6600),
                on_found: rgb(0xfff3cf),
                found_edge: rgb(0xd9a300),
            },
            (Look::LabCraft, false) => Tokens {
                dark,
                window: rgb(0xe9e8e5),
                chrome: rgb(0xfcfbf9),
                base: rgb(0xe9e8e5),
                sunken: rgb(0xffffff),
                raised: rgb(0xffffff),
                border: rgb(0xdfddd7),
                edge: rgb(0xdfddd7),
                hover: rgb(0xdedcd5),
                text: rgb(0x1c1c1c),
                text_weak: rgb(0x5f5b52),
                accent: rgb(0x7a5a00),
                accent_soft: rgb(0xffe9a6),
                on_accent: rgb(0xffffff),
                danger: rgb(0xb02a21),
                on_danger: rgb(0xffffff),
                warn: rgb(0x9c4400),
                on_warn: rgb(0xffffff),
                found: rgb(0xf7b500),
                on_found: rgb(0x1c1c1c),
                found_edge: rgb(0xf2b705),
            },
        }
    }

    /// Each colour that the Craft runtime paints in the window, with the one of these that it takes. The close button under
    /// the pointer keeps the red of the system, which is none of them (`caption.close_hover`, `caption.close_text`).
    pub fn runtime_colours(&self) -> [(ColorToken, Color32); 17] {
        [
            // The strip of the tabs, which is of their panel.
            (ColorToken::SurfaceBackground, self.chrome),
            (ColorToken::SurfacePanel, self.chrome),
            // The bar of a detached window.
            (ColorToken::SurfaceChrome, self.chrome),
            // The plate of the tab shown.
            (ColorToken::SurfaceControl, self.accent_soft),
            (ColorToken::SurfaceShadow, Color32::from_black_alpha(popup_shadow_alpha(self.dark))),
            // The dock draws a line around each panel, and has no setting for none: in the colour of the window, it is not seen.
            (ColorToken::LineBorder, self.window),
            (ColorToken::LineDivider, self.border),
            (ColorToken::LineFocus, self.accent),
            (ColorToken::TextNormal, self.text),
            (ColorToken::TextMuted, self.text_weak),
            // The buttons of a window that has no focus.
            (ColorToken::TextFaint, self.text_weak),
            (ColorToken::TextDisabled, self.chrome.lerp_to_gamma(self.text_weak, 0.6)),
            (ColorToken::TextOnAccentFill, self.text),
            // The row of a menu under the pointer and the title of the open menu: as what is selected.
            (ColorToken::AccentFill, self.accent_soft),
            (ColorToken::AccentIndicator, self.accent),
            (ColorToken::StateHover, self.hover),
            (ColorToken::StatePressed, self.accent_soft),
        ]
    }

    /// The tokens of the theme `ctx` shows.
    pub fn of(ctx: &egui::Context) -> Tokens {
        let look = ctx.data(|data| data.get_temp::<Look>(egui::Id::unique("kit-shell-look"))).unwrap_or_default();
        Tokens::new(look, ctx.theme() == Theme::Dark)
    }
}

/// The theme of the Craft runtime with the colours of `look`, for the root of a window: what the runtime paints itself (the
/// title bar, the dock, its menus and its tips) takes [`Tokens::runtime_colours`], as egui takes them in [`install`]. Made
/// once for a look: the runtime resolves a theme again when it is given another one. None when the runtime has lost its
/// default theme.
pub fn craft(look: Look) -> Option<Arc<ThemeDef>> {
    let mut theme = craft_theme::builtins().iter().find(|theme| theme.id == ThemeId::suite_default())?.clone();
    for (dark, pins) in [(false, &mut theme.pins.light), (true, &mut theme.pins.dark)] {
        for (token, colour) in Tokens::new(look, dark).runtime_colours() {
            pins.colors.insert(token, colour.into());
            // A reference of the theme would take the place of the colour.
            pins.refs.remove(&token);
        }
    }
    Some(Arc::new(theme))
}

/// The theme of the top bar and of its menus, which the window gives the bar's room: that of [`craft`], with the background of
/// the window under the bar, and the menus as those that egui draws, filled with [`Tokens::raised`], a line around them. The
/// runtime fills its popups with the colour of its panels.
pub fn menus(look: Look) -> Option<Arc<ThemeDef>> {
    let mut theme = Arc::unwrap_or_clone(craft(look)?);
    for (dark, pins) in [(false, &mut theme.pins.light), (true, &mut theme.pins.dark)] {
        let tokens = Tokens::new(look, dark);
        pins.colors.insert(ColorToken::SurfaceBackground, tokens.window.into());
        pins.colors.insert(ColorToken::SurfacePanel, tokens.raised.into());
        pins.colors.insert(ColorToken::LineBorder, tokens.border.into());
    }
    Some(Arc::new(theme))
}

/// How dark the shadow under a menu or a popup is, in the dark or light theme.
const fn popup_shadow_alpha(dark: bool) -> u8 {
    if dark { 90 } else { 30 }
}

/// Radii, in points.
pub const RADIUS: u8 = 6;

/// The background of the window between two panels, in points, with the line that the dock draws inside the edge of each one
/// ([`EDGE`]), which has the colour of the window.
const PANEL_GAP: f32 = 6.0;

/// The width of that line, in points.
pub(crate) const EDGE: f32 = 1.0;

/// The height of the top bar of the window of the project, in points.
const TOP_BAR: f32 = 36.0;

/// The height of a bar that has a title alone, in points: that of a detached window, and of the window as narrow as a column.
pub(crate) const TITLE_ALONE: f32 = 32.0;

/// The sizes of the runtime that the shell sets: the gap between the panels of the dock, and the height of a title bar in each
/// of its two size sets, which [`title_alone`] chooses from.
pub fn sizes() -> AppSizes {
    let set = |sizes: &[(&str, f32)]| sizes.iter().map(|&(name, size)| (name.to_owned(), SizeValue::Number(size))).collect();
    AppSizes {
        all: set(&[("size.pane.gap", PANEL_GAP - 2.0 * EDGE)]),
        compact: set(&[("size.bar.title", TOP_BAR)]),
        // The spaces of the compact set, so that the mark starts as far from the edge as in the top bar.
        comfortable: set(&[("size.bar.title", TITLE_ALONE), ("space.pad.regular", 8.0), ("space.gap.item", 8.0), ("space.gap.tight", 2.0)]),
        ..AppSizes::default()
    }
}

/// Shows in `ui` a title bar of the runtime that has a title alone, lower than the top bar, and says whether its Close was
/// clicked, as `bar` returns it. The runtime has no size of one bar: this one takes the other size set.
pub fn title_alone(ui: &mut egui::Ui, mut bar: impl FnMut(&mut egui::Ui) -> bool) -> bool {
    let room = Stack::new().fill_width().theme(ThemeScope::new().density(Size::Comfortable));
    ShowContainer::show(room, ui, |ui, _| bar(ui)).inner.unwrap_or_default()
}

/// Rounds the corners of `panel`, drawn before in `ui` with square ones, inside the line that the dock draws: what is outside
/// of them takes the colour of the window. egui clips to a rectangle alone, so what a panel holds goes to its corners.
pub fn round_corners(ui: &egui::Ui, panel: Rect) {
    cut_corners(ui, panel.shrink(EDGE), Tokens::of(ui.ctx()).window);
}

/// Paints in `outside` what is out of the rounded corners of `rect`.
fn cut_corners(ui: &egui::Ui, rect: Rect, outside: Color32) {
    const STEPS: u8 = 8;
    let radius = f32::from(RADIUS);
    let corners = [(rect.left_top(), 1.0, 1.0), (rect.right_top(), -1.0, 1.0), (rect.left_bottom(), 1.0, -1.0), (rect.right_bottom(), -1.0, -1.0)];
    for (corner, right, down) in corners {
        // A fan from the corner to the arc.
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(corner, outside);
        for step in 0..=STEPS {
            let (sin, cos) = (std::f32::consts::FRAC_PI_2 * f32::from(step) / f32::from(STEPS)).sin_cos();
            mesh.colored_vertex(corner + Vec2::new(right * radius * (1.0 - cos), down * radius * (1.0 - sin)), outside);
            if step > 0 {
                mesh.add_triangle(0, u32::from(step), u32::from(step) + 1);
            }
        }
        ui.painter().add(mesh);
    }
}

/// Half the room between the plates of two tabs, in points.
const TAB_MARGIN: f32 = 3.0;

/// Where the dock puts the button “…” at the end of the strip of `panel`, `strip` high: a square `side` wide, against the edge.
pub fn menu_button(panel: Rect, strip: f32, side: f32) -> Rect {
    Rect::from_center_size(egui::pos2(panel.right() - side / 2.0, panel.top() + strip / 2.0), Vec2::splat(side))
}

/// Draws that button again over the one of the dock, as far from the edge of the panel as from its top. The press stays that of
/// the dock. `open` while its menu is; with the `keyboard`, the ring that the runtime draws around its own button stays.
pub fn draw_menu_button(ui: &egui::Ui, panel: Rect, strip: f32, side: f32, open: bool, keyboard: bool) {
    let (painter, tokens) = (ui.painter(), Tokens::of(ui.ctx()));
    let button = menu_button(panel, strip, side);
    let inside = button.intersect(panel.shrink(EDGE));
    if keyboard {
        painter.rect_filled(button.shrink(2.0), 0.0, tokens.chrome);
    } else {
        painter.rect_filled(button.with_min_x(inside.right()), 0.0, tokens.window);
        painter.rect_filled(inside, 0.0, tokens.chrome);
    }
    let plate = button.translate(Vec2::new(-(strip - side) / 2.0, 0.0));
    let hovered = ui.rect_contains_pointer(button);
    if open || hovered {
        painter.rect_filled(plate, f32::from(RADIUS), if open { tokens.accent_soft } else { tokens.hover });
    }
    let ink = if open || hovered { tokens.text } else { tokens.text_weak };
    crate::icon::paint(ui, Rect::from_center_size(plate.center(), Vec2::splat(14.0)), crate::icon::Icon::More, ink);
}

/// How a tab is, for [`tab_plate`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tab {
    /// Its panel shows it.
    pub shown: bool,
    /// It has the focus of the keyboard.
    pub focus: bool,
}

/// Finishes the tab that the dock drew in `rect`, on a strip of `panel`. The dock lays the tabs against each other and against the edge of the panel,
/// and draws a plate, `height` high, on the tab shown and on the one under the pointer alone. Here each tab gets a plate, apart
/// from the others, and that of the tab shown an edge in the accent colour. All of it goes over the name, so nearly clear.
/// Around a tab that has the focus without being shown, the ring that the runtime draws stays whole.
pub fn tab_plate(ui: &egui::Ui, panel: Rect, rect: Rect, height: f32, Tab { shown, focus }: Tab) {
    let tokens = Tokens::of(ui.ctx());
    let drawn = Rect::from_center_size(rect.center(), Vec2::new(rect.width(), height));
    let band = drawn.intersect(panel.shrink(EDGE));
    let plate = band.shrink2(Vec2::new(TAB_MARGIN, 0.0));
    let painter = ui.painter();
    // The plate of the first tab goes under the line of the dock, which covers it in part on a screen at 150 %.
    if drawn.left() < band.left() {
        painter.rect_filled(drawn.with_max_x(band.left()), 0.0, tokens.window);
    }
    let beside = band.shrink2(Vec2::new(if focus && !shown { TAB_MARGIN - 1.0 } else { 0.0 }, 0.0));
    painter.rect_filled(beside.with_max_x(plate.left()), 0.0, tokens.chrome);
    painter.rect_filled(beside.with_min_x(plate.right()), 0.0, tokens.chrome);
    cut_corners(ui, plate, tokens.chrome);
    let edge = if shown { tokens.accent } else { tokens.border };
    // The dock drew a plate under the name already, for these two.
    let fill = if shown || ui.rect_contains_pointer(rect) { Color32::TRANSPARENT } else { tokens.text.gamma_multiply(0.06) };
    painter.rect(plate, f32::from(RADIUS), fill, Stroke::new(1.0, edge), egui::StrokeKind::Inside);
}

/// The button of the main action of a dialog: filled with the accent, its text in [`Tokens::on_accent`].
pub fn primary_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let tokens = Tokens::of(ui.ctx());
    ui.add(egui::Button::new(egui::RichText::new(text).color(tokens.on_accent)).fill(tokens.accent))
}

/// Gives egui the look, in both themes; [`Tokens::of`] gives it back.
pub fn install(ctx: &egui::Context, look: Look) {
    ctx.data_mut(|data| data.insert_temp(egui::Id::unique("kit-shell-look"), look));
    for theme in [Theme::Dark, Theme::Light] {
        let tokens = Tokens::new(look, theme == Theme::Dark);
        ctx.style_mut_of(theme, |style| apply(style, &tokens));
    }
}

fn apply(style: &mut egui::Style, t: &Tokens) {
    let radius = CornerRadius::same(RADIUS);
    let mut visuals = if t.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    visuals.panel_fill = t.base;
    visuals.window_fill = t.raised;
    visuals.window_stroke = Stroke::new(1.0, t.border);
    visuals.window_corner_radius = CornerRadius::same(RADIUS + 2);
    visuals.menu_corner_radius = radius;
    visuals.window_shadow = Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(if t.dark { 110 } else { 40 }) };
    visuals.popup_shadow = Shadow { offset: [0, 4], blur: 12, spread: 0, color: Color32::from_black_alpha(popup_shadow_alpha(t.dark)) };
    visuals.extreme_bg_color = t.sunken;
    visuals.faint_bg_color = t.hover;
    visuals.code_bg_color = t.raised;
    visuals.hyperlink_color = t.accent;
    visuals.warn_fg_color = t.warn;
    visuals.error_fg_color = t.danger;
    visuals.selection.bg_fill = t.accent_soft;
    visuals.selection.stroke = Stroke::new(1.0, t.text);
    visuals.indent_has_left_vline = false;
    let widgets = &mut visuals.widgets;
    widgets.noninteractive.bg_fill = t.base;
    widgets.noninteractive.weak_bg_fill = t.base;
    widgets.noninteractive.bg_stroke = Stroke::new(1.0, t.border);
    widgets.noninteractive.fg_stroke = Stroke::new(1.0, t.text);
    widgets.inactive.bg_fill = t.raised;
    widgets.inactive.weak_bg_fill = t.raised;
    // A line around a field, a check box or a button at rest: in the light theme, `raised` is near the panel behind it, and
    // a check box without it is not seen.
    widgets.inactive.bg_stroke = Stroke::new(1.0, t.border);
    widgets.inactive.fg_stroke = Stroke::new(1.0, t.text);
    widgets.hovered.bg_fill = t.hover;
    widgets.hovered.weak_bg_fill = t.hover;
    widgets.hovered.bg_stroke = Stroke::new(1.0, t.border);
    widgets.hovered.fg_stroke = Stroke::new(1.5, t.text);
    widgets.hovered.expansion = 0.0;
    widgets.active.bg_fill = t.accent_soft;
    widgets.active.weak_bg_fill = t.accent_soft;
    widgets.active.bg_stroke = Stroke::new(1.0, t.accent);
    widgets.active.fg_stroke = Stroke::new(1.5, t.text);
    widgets.active.expansion = 0.0;
    widgets.open.bg_fill = t.hover;
    widgets.open.weak_bg_fill = t.hover;
    widgets.open.bg_stroke = Stroke::new(1.0, t.border);
    widgets.open.fg_stroke = Stroke::new(1.0, t.text);
    for state in [&mut widgets.noninteractive, &mut widgets.inactive, &mut widgets.hovered, &mut widgets.active, &mut widgets.open] {
        state.corner_radius = radius;
    }
    visuals.weak_text_color = Some(t.text_weak);
    style.visuals = visuals;

    let spacing = &mut style.spacing;
    spacing.item_spacing = Vec2::new(8.0, 6.0);
    spacing.button_padding = Vec2::new(8.0, 4.0);
    spacing.interact_size.y = 24.0;
    spacing.menu_margin = egui::Margin::same(6);
    spacing.window_margin = egui::Margin::same(12);
    spacing.indent = 16.0;

    style.text_styles = [
        (TextStyle::Small, FontId::new(11.5, FontFamily::Proportional)),
        (TextStyle::Body, FontId::new(13.5, FontFamily::Proportional)),
        (TextStyle::Button, FontId::new(13.5, FontFamily::Proportional)),
        (TextStyle::Heading, FontId::new(17.0, FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(13.0, FontFamily::Monospace)),
    ]
    .into();
}

/// A frame for the status bar, in the colour of the window, as the top bar, which is the title bar of the runtime.
pub fn bar_frame(t: &Tokens) -> egui::Frame {
    egui::Frame::new().fill(t.window)
}

#[cfg(test)]
mod tests {
    use super::*;
    use craft_theme::{Appearance, Contrast, Mode, resolve};

    const LOOKS: [Look; 3] = [Look::Studio, Look::Lab, Look::LabCraft];

    /// The colour tokens of the runtime that no part of the window paints: it has no canvas of the runtime, no control of
    /// its own that takes an accent, a status or a selection, no field, table, chart or bevel, and its title bar takes the
    /// colour of the chrome. A part that comes into the window brings its tokens to [`Tokens::runtime_colours`], and the test
    /// below fails on a token that craft-libs adds.
    const UNPAINTED: &[&str] = &[
        "surface.canvas",
        "surface.canvas_pattern",
        "surface.page",
        "surface.menu_bar",
        "surface.options_bar",
        "surface.tool_bar",
        "surface.status_bar",
        "surface.lane",
        "surface.title",
        "surface.raised",
        "surface.sunken",
        "surface.primary",
        "surface.primary_hover",
        "surface.primary_pressed",
        "surface.primary_disabled",
        "surface.knob",
        "surface.scrim",
        "surface.inverse",
        "text.on_accent_indicator",
        "text.on_picture",
        "text.on_primary",
        "text.on_status",
        "text.on_selected",
        "text.on_inverse",
        "line.control_edge",
        "line.button_edge",
        "line.knob_edge",
        "line.frame",
        "line.mark",
        "line.grip",
        "line.focus_weak",
        "line.default_edge",
        "accent.indicator_hover",
        "accent.indicator_pressed",
        "accent.fill_hover",
        "accent.fill_pressed",
        "accent.soft",
        "accent.border",
        "accent.text",
        "accent.on_soft",
        "status.good.text",
        "status.good.on_neutral",
        "status.good.soft",
        "status.good.border",
        "status.good.solid",
        "status.good.solid_hover",
        "status.good.solid_pressed",
        "status.warn.text",
        "status.warn.on_neutral",
        "status.warn.soft",
        "status.warn.border",
        "status.warn.solid",
        "status.warn.solid_hover",
        "status.warn.solid_pressed",
        "status.bad.text",
        "status.bad.on_neutral",
        "status.bad.soft",
        "status.bad.border",
        "status.bad.solid",
        "status.bad.solid_hover",
        "status.bad.solid_pressed",
        "status.info.text",
        "status.info.on_neutral",
        "status.info.soft",
        "status.info.border",
        "status.info.solid",
        "status.info.solid_hover",
        "status.info.solid_pressed",
        "state.selected",
        "state.selected_hover",
        "state.disabled_fill",
        "state.text_selection",
        "state.text_selection_ink",
        "state.match",
        "state.match_current",
        "state.stripe",
        "overlay.stroke",
        "overlay.cursor",
        "overlay.line",
        "overlay.ghost",
        "overlay.caret",
        "overlay.halo",
        "overlay.handle_fill",
        "overlay.handle_stroke",
        "overlay.marquee",
        "overlay.guide",
        "overlay.grid",
        "overlay.checker_light",
        "overlay.checker_dark",
        "data.series.0",
        "data.series.1",
        "data.series.2",
        "data.series.3",
        "data.series.4",
        "data.series.5",
        "data.series.6",
        "data.series.7",
        "data.red",
        "data.green",
        "data.blue",
        "data.luma",
        "data.cyan",
        "data.magenta",
        "data.yellow",
        "data.scope",
        "data.key_white",
        "data.key_black",
        "data.playhead",
        "bevel.light",
        "bevel.midlight",
        "bevel.shadow",
        "bevel.dark",
    ];

    /// Kept as the theme of the runtime has them: the close button under the pointer is the red of the system.
    const KEPT: &[&str] = &["caption.close_hover", "caption.close_text"];

    fn appearance(mode: Mode) -> Appearance {
        Appearance { mode, contrast: Contrast::Standard, size: Default::default(), text_size: Default::default(), reduced_motion: false }
    }

    #[test]
    fn the_runtime_takes_the_colours_of_the_shell_in_each_look_and_mode() {
        for look in LOOKS {
            let theme = craft(look).unwrap();
            for (dark, mode) in [(false, Mode::Light), (true, Mode::Dark)] {
                let resolved = resolve(&theme, appearance(mode), None).tokens;
                for (token, colour) in Tokens::new(look, dark).runtime_colours() {
                    assert_eq!(resolved.color(token), colour.into(), "{} of {look:?}, dark {dark}", token.path());
                }
            }
        }
    }

    #[test]
    fn every_colour_token_of_the_runtime_is_placed() {
        let ours = Tokens::new(Look::Studio, false).runtime_colours();
        for &token in ColorToken::ALL {
            let places = usize::from(ours.iter().any(|(given, _)| *given == token))
                + usize::from(UNPAINTED.contains(&token.path()))
                + usize::from(KEPT.contains(&token.path()));
            assert_eq!(places, 1, "{}", token.path());
        }
        for path in UNPAINTED.iter().chain(KEPT) {
            assert!(ColorToken::from_path(path).is_some(), "{path} is no token");
        }
    }

    #[test]
    fn the_menus_of_the_bar_are_raised() {
        for look in LOOKS {
            let theme = menus(look).unwrap();
            for (dark, mode) in [(false, Mode::Light), (true, Mode::Dark)] {
                let resolved = resolve(&theme, appearance(mode), None).tokens;
                assert_eq!(resolved.color(ColorToken::SurfacePanel), Tokens::new(look, dark).raised.into(), "{look:?}, dark {dark}");
            }
        }
    }

    /// The contrast of WCAG 2: of the text, 4.5, and of a mark that carries a meaning, 3.
    #[test]
    fn the_text_reads_on_its_grounds_and_the_accent_is_seen() {
        fn light(c: Color32) -> f64 {
            let channel = |v: u8| {
                let v = f64::from(v) / 255.0;
                if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * channel(c.r()) + 0.7152 * channel(c.g()) + 0.0722 * channel(c.b())
        }
        let contrast = |a, b| {
            let (a, b) = (light(a), light(b));
            (a.max(b) + 0.05) / (a.min(b) + 0.05)
        };
        for look in LOOKS {
            for dark in [false, true] {
                let t = Tokens::new(look, dark);
                for (fg, bg) in [
                    (t.text, t.window),
                    (t.text, t.chrome),
                    (t.text, t.accent_soft),
                    (t.text, t.hover),
                    (t.text_weak, t.window),
                    (t.text_weak, t.chrome),
                    (t.text, t.raised),
                    (t.text_weak, t.raised),
                    (t.text_weak, t.accent_soft),
                    (t.text_weak, t.hover),
                    (t.danger, t.window),
                    (t.danger, t.chrome),
                    (t.warn, t.window),
                    (t.warn, t.chrome),
                    (t.warn, t.hover),
                    (t.danger, t.raised),
                    (t.danger, t.hover),
                    // The links.
                    (t.accent, t.window),
                    (t.accent, t.chrome),
                    (t.on_accent, t.accent),
                    (t.on_danger, t.danger),
                    (t.on_warn, t.warn),
                    (t.on_found, t.found),
                ] {
                    assert!(contrast(fg, bg) >= 4.5, "{fg:?} on {bg:?}: {look:?}, dark {dark}");
                }
                // A control of a dialog is seen at least as one of a panel.
                assert!(contrast(t.edge, t.raised) >= contrast(t.border, t.chrome), "the edge of a control: {look:?}, dark {dark}");
                for bg in [t.window, t.chrome, t.sunken] {
                    assert!(contrast(t.accent, bg) >= 3.0, "the accent on {bg:?}: {look:?}, dark {dark}");
                }
            }
        }
    }
}
