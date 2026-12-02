//! The border of the window, when the app draws its frame (`WindowChrome::Integrated`): a thin line, so that the window
//! does not melt into the desktop. The Craft runtime resizes the window from its edges (`ShellRegion::window()`) and
//! the top bar is its title bar (`top_bar`). As the other Craft apps do on Windows (craft-anything, vectorcraft).

use craft_host::target::WindowChrome;
use egui::Stroke;

/// Once a frame: the line of the border of the window. Nothing when the system draws the frame, nor when the window is
/// maximized or full screen.
pub fn border(ctx: &egui::Context) {
    let integrated = craft_ui_contract::runtime::windows::shell_of(ctx, ctx.viewport_id()).window.chrome == WindowChrome::Integrated;
    let maximized = ctx.input(|input| input.viewport().maximized.unwrap_or(false) || input.viewport().fullscreen.unwrap_or(false));
    if !integrated || maximized {
        return;
    }
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("kit-shell-frame")));
    let stroke = Stroke::new(1.0, ctx.global_style().visuals.widgets.noninteractive.bg_stroke.color);
    let border = ctx.content_rect().shrink(0.5);
    // Windows draws a line of its own along the top of a window without a frame: a second one would be twice as thick.
    if !cfg!(windows) {
        painter.hline(border.x_range(), border.top(), stroke);
    }
    painter.hline(border.x_range(), border.bottom(), stroke);
    painter.vline(border.left(), border.y_range(), stroke);
    painter.vline(border.right(), border.y_range(), stroke);
}
