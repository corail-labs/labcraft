//! The scroll bars of the canvas (notation 2.6, "Scroll bars"): where the view is in the drawing, and a drag of a thumb or
//! a click on a track to move it. They move the viewport only: no command, no step of undo.

use egui::{CornerRadius, Id, Painter, Pos2, Rect, Response, Sense, Ui, Vec2};

use crate::Theme;

/// The thickness of a bar, and the room between it and the edge of the canvas, in points.
const THICKNESS: f32 = 8.0;
const MARGIN: f32 = 2.0;
/// The shortest thumb, in points, so that a very large drawing keeps one to grab.
pub const MIN_THUMB: f32 = 24.0;
/// With `view.scroll_bars` on `auto`, the bars stay this long after the pointer leaves the canvas and the view stops
/// moving, then fade out over [`FADE`], in seconds.
pub const LINGER: f64 = 1.0;
pub const FADE: f64 = 0.3;

/// A stretch of one axis, in units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    pub start: f32,
    pub end: f32,
}

impl Span {
    pub fn length(self) -> f32 {
        self.end - self.start
    }
}

/// What the bar of an axis covers: the drawing and the view together; none when the view shows the whole drawing along
/// the axis, missing at most `slack` units at either end, and its bar is hidden.
pub fn extent(drawing: Span, view: Span, slack: f32) -> Option<Span> {
    let whole = view.start <= drawing.start + slack && view.end >= drawing.end - slack;
    (!whole).then(|| Span { start: drawing.start.min(view.start), end: drawing.end.max(view.end) })
}

/// The thumb of a track `length` points long: where it starts on the track and how long it is, in points. Its length is
/// the share of the extent that the view shows, [`MIN_THUMB`] at least.
pub fn thumb(extent: Span, view: Span, length: f32) -> (f32, f32) {
    let size = (length * view.length() / extent.length().max(f32::EPSILON)).max(MIN_THUMB).min(length);
    (travel(extent, view) * (length - size), size)
}

/// How far the view is along the room it has to move in, from 0 to 1.
fn travel(extent: Span, view: Span) -> f32 {
    let room = extent.length() - view.length();
    if room > 0.0 { ((view.start - extent.start) / room).clamp(0.0, 1.0) } else { 0.0 }
}

/// The units that a point of a drag of the thumb moves the view by.
pub fn units_per_point(extent: Span, view: Span, length: f32) -> f32 {
    let (_, size) = thumb(extent, view, length);
    let room = length - size;
    if room > 0.0 { (extent.length() - view.length()) / room } else { 0.0 }
}

/// The start of the view after a click `at` points along the track: one page, the length of the view, toward the click,
/// kept within the extent. A click on the thumb moves nothing.
pub fn page(extent: Span, view: Span, at: f32, length: f32) -> f32 {
    let (from, size) = thumb(extent, view, length);
    let last = (extent.end - view.length()).max(extent.start);
    if at < from {
        (view.start - view.length()).max(extent.start).min(view.start)
    } else if at > from + size {
        (view.start + view.length()).min(last).max(view.start)
    } else {
        view.start
    }
}

/// An axis of the canvas: the horizontal bar moves along x, the vertical one along y.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
}

impl Axis {
    fn of(self, v: Vec2) -> f32 {
        match self {
            Axis::X => v.x,
            Axis::Y => v.y,
        }
    }

    fn set(self, v: &mut Vec2, value: f32) {
        match self {
            Axis::X => v.x = value,
            Axis::Y => v.y = value,
        }
    }
}

/// The drag of a thumb under way: its axis, the extent and the start of the view when it began, so that the thumb stays
/// under the pointer while the extent follows the view.
#[derive(Clone, Copy, Debug)]
struct Held {
    axis: Axis,
    extent: Span,
    from: f32,
    per_point: f32,
    /// The zoom and the drawing when it began: a change of either ends the drag.
    zoom: f32,
    bounds: Rect,
}

/// The bars of a canvas between two frames.
#[derive(Debug)]
pub struct Bars {
    held: Option<Held>,
    /// The axis whose bar is under the pointer.
    hot: Option<Axis>,
    /// When the bars were last wanted, in `auto`: the pointer over the canvas, the view moving, a thumb held.
    wanted: f64,
    /// The pointer is over the canvas or holds a thumb: the bars stay without asking for a frame.
    active: bool,
    /// The view at the frame before, to see it move.
    last: Option<(f32, Vec2)>,
}

impl Default for Bars {
    /// Wanted never yet: a canvas shown at the start, with the pointer elsewhere, shows no bar.
    fn default() -> Bars {
        Bars { held: None, hot: None, wanted: f64::NEG_INFINITY, active: false, last: None }
    }
}

/// A bar of the canvas as a frame finds it: its axis, the view along it, its extent and its track, in points.
pub(crate) struct Bar {
    axis: Axis,
    view: Span,
    extent: Span,
    track: Rect,
}

impl Bar {
    fn length(&self) -> f32 {
        self.axis.of(self.track.size())
    }

    /// Its thumb, in points.
    fn thumb(&self) -> Rect {
        let (from, size) = thumb(self.extent, self.view, self.length());
        match self.axis {
            Axis::X => Rect::from_min_size(self.track.min + Vec2::new(from, 0.0), Vec2::new(size, self.track.height())),
            Axis::Y => Rect::from_min_size(self.track.min + Vec2::new(0.0, from), Vec2::new(self.track.width(), size)),
        }
    }
}

impl Bars {
    /// The bars that show over the canvas `rect` for this view: those whose axis does not show the whole drawing, and
    /// the one whose thumb is held, over the extent it had when the drag began, so that the thumb stays under the
    /// pointer. The second leaves the first the corner. A drawing that the view misses by less than half a point, as
    /// the rounding of a fit leaves it, counts as shown.
    pub(crate) fn bars(&self, rect: Rect, bounds: Rect, (zoom, origin): (f32, Vec2)) -> [Option<Bar>; 2] {
        let end = origin + rect.size() / zoom;
        let found = [Axis::X, Axis::Y].map(|axis| {
            let view = Span { start: axis.of(origin), end: axis.of(end) };
            let drawing = Span { start: axis.of(bounds.min.to_vec2()), end: axis.of(bounds.max.to_vec2()) };
            let held = self.held.filter(|held| held.axis == axis).map(|held| held.extent);
            (axis, view, held.or_else(|| extent(drawing, view, 0.5 / zoom)))
        });
        let both = found.iter().all(|(_, _, extent)| extent.is_some());
        let corner = if both { THICKNESS + MARGIN } else { 0.0 };
        found.map(|(axis, view, extent)| {
            let track = match axis {
                Axis::X => Rect::from_min_max(
                    Pos2::new(rect.min.x + MARGIN, rect.max.y - MARGIN - THICKNESS),
                    Pos2::new(rect.max.x - MARGIN - corner, rect.max.y - MARGIN),
                ),
                Axis::Y => Rect::from_min_max(
                    Pos2::new(rect.max.x - MARGIN - THICKNESS, rect.min.y + MARGIN),
                    Pos2::new(rect.max.x - MARGIN, rect.max.y - MARGIN - corner),
                ),
            };
            Some(Bar { axis, view, extent: extent?, track })
        })
    }

    /// Reads a drag of a thumb and a click on a track, over the bars painted at the frame before, and moves `origin`.
    /// Whether the pointer is over a bar, where the wheel still pans. Called after the canvas `id` took its room, so
    /// that a bar is over it. A bar takes no keyboard focus, and leaves the canvas the focus it had.
    #[allow(clippy::too_many_arguments)]
    pub fn read_input(
        &mut self,
        ui: &Ui,
        id: Id,
        rect: Rect,
        bounds: Rect,
        (zoom, origin): (f32, &mut Vec2),
        now: f64,
        (always, reduced_motion): (bool, bool),
    ) -> bool {
        // A drag ends with the button, on whatever frame it is released, and with a change of the zoom or the drawing.
        let down = ui.input(|input| input.pointer.primary_down());
        self.held = self.held.filter(|held| down && held.zoom == zoom && held.bounds == bounds);
        // The frame of a pointer that leaves the window still finds it over the canvas: it is gone, and the fade starts.
        let gone = ui.input(|input| input.events.iter().any(|event| matches!(event, egui::Event::PointerGone)));
        let over_canvas = !gone && ui.rect_contains_pointer(rect);
        self.hot = None;
        self.active = over_canvas || self.held.is_some();
        if self.active {
            self.wanted = now;
        }
        // Faded out, the bars take no press.
        if !always && self.alpha(now, reduced_motion) <= 0.0 {
            return false;
        }
        let focused = ui.memory(|memory| memory.has_focus(id));
        let mut over = false;
        for bar in self.bars(rect, bounds, (zoom, *origin)).into_iter().flatten() {
            let axis = bar.axis;
            let response: Response = ui.interact(bar.track, id.with(("scroll", axis as u8)), Sense::CLICK | Sense::DRAG);
            over |= response.hovered();
            if focused && response.is_pointer_button_down_on() {
                ui.memory_mut(|memory| memory.request_focus(id));
            }
            if response.hovered() || response.dragged() {
                self.hot = Some(axis);
            }
            // A drag from the thumb; a press on the track pages at its release, and a drag from there does nothing.
            if response.drag_started() && ui.input(|input| input.pointer.press_origin()).is_some_and(|press| bar.thumb().contains(press)) {
                let per_point = units_per_point(bar.extent, bar.view, bar.length());
                self.held = Some(Held { axis, extent: bar.extent, from: bar.view.start, per_point, zoom, bounds });
            }
            if let Some(held) = self.held.filter(|held| held.axis == axis)
                && response.dragged()
                && let (Some(press), Some(at)) = (ui.input(|input| input.pointer.press_origin()), response.interact_pointer_pos())
            {
                let last = (held.extent.end - bar.view.length()).max(held.extent.start);
                axis.set(origin, (held.from + axis.of(at - press) * held.per_point).clamp(held.extent.start, last));
            }
            if response.drag_stopped() {
                self.held = None;
            }
            if response.clicked()
                && let Some(at) = response.interact_pointer_pos()
            {
                axis.set(origin, page(bar.extent, bar.view, axis.of(at - bar.track.min), bar.length()));
            }
        }
        over
    }

    /// How much the bars show in `auto`, from 0 to 1: whole while wanted and for [`LINGER`] after, then fading over
    /// [`FADE`]; with reduced motion, gone at once.
    fn alpha(&self, now: f64, reduced_motion: bool) -> f32 {
        let since = now - self.wanted - LINGER;
        if since <= 0.0 {
            1.0
        } else if reduced_motion {
            0.0
        } else {
            (1.0 - since / FADE).clamp(0.0, 1.0) as f32
        }
    }

    /// Paints the bars that show over the canvas `rect`, from the theme, and asks for the frames of their fade.
    #[allow(clippy::too_many_arguments)]
    pub fn paint(
        &mut self,
        painter: &Painter,
        rect: Rect,
        bounds: Rect,
        view: (f32, Vec2),
        now: f64,
        (always, reduced_motion): (bool, bool),
        theme: Theme,
    ) {
        // A view that moved since the frame before, by a gesture or by the host, shows the bars.
        if self.last.replace(view).is_some_and(|last| last != view) {
            self.wanted = now;
        }
        let bars = self.bars(rect, bounds, view);
        // No bar, nothing to fade.
        if bars.iter().all(Option::is_none) {
            return;
        }
        let alpha = if always { 1.0 } else { self.alpha(now, reduced_motion) };
        // The frames of the fade: none while the pointer stays, one when it may start, each frame while it lasts.
        if !always && !self.active {
            let left = self.wanted + LINGER - now;
            if left > 0.0 {
                painter.ctx().request_repaint_after(std::time::Duration::from_secs_f64(left));
            } else if alpha > 0.0 {
                painter.ctx().request_repaint();
            }
        }
        if alpha <= 0.0 {
            return;
        }
        for bar in bars.into_iter().flatten() {
            let strong = self.hot == Some(bar.axis) || self.held.is_some_and(|held| held.axis == bar.axis);
            paint_bar(painter, (bar.track, bar.thumb()), strong, alpha, theme);
        }
    }
}

/// A scroll bar, its track and its thumb, in the colours of the theme (`ink.muted`, faint for the track), the thumb
/// stronger when it is hovered or held, the whole at `alpha`: those of the canvas, and that of an enlarged array (notation
/// 2.7, "Size").
pub(crate) fn paint_bar(painter: &Painter, (track, thumb): (Rect, Rect), strong: bool, alpha: f32, theme: Theme) {
    let ink = theme.color("ink.muted");
    let round = CornerRadius::same((track.width().min(track.height()) / 2.0).clamp(0.0, f32::from(u8::MAX)) as u8);
    painter.rect_filled(track, round, ink.gamma_multiply(0.08 * alpha));
    painter.rect_filled(thumb, round, ink.gamma_multiply(if strong { 0.7 } else { 0.4 } * alpha));
}
