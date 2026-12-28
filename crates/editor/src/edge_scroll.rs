//! The view that scrolls by itself while a gesture holds the pointer near an edge of the canvas (notation 2.6, "Scrolling at
//! an edge"; #941). It moves the view only: no command, no step of undo.

use egui::{Pos2, Rect, Vec2};

/// The pointer scrolls the view from this near an edge, in points *(proposed)*.
pub(crate) const REACH: f32 = 32.0;
/// The speed at the edge itself and past it, in points a second *(proposed)*.
pub(crate) const FASTEST: f32 = 1200.0;
/// The longest time that one frame counts, in seconds: after a slow frame, the view does not jump.
pub(crate) const LONGEST_FRAME: f64 = 0.1;

/// How the pointer scrolls the view at the edges, from one frame to the next.
#[derive(Default)]
pub(crate) struct EdgeScroll {
    /// The edges that the pointer has been away from since the gesture began: left, top, right, bottom. The others do not
    /// scroll yet, so that a wire started from a terminal near an edge does not run away.
    armed: [bool; 4],
    /// The last frame that found the pointer near an armed edge, by the time of egui.
    since: Option<f64>,
    /// The gesture under way is a drag, which began with a press of its own.
    drags: bool,
    /// A wire by clicks scrolls nothing before then, by the time of egui: a click, and a second one after it, fall where
    /// they are aimed.
    clicked_until: f64,
    /// Tab leads the wire by clicks, until the pointer moves.
    keys_lead: bool,
}

impl EdgeScroll {
    /// No gesture is under way; `from`: where one would start.
    pub fn rest(&mut self, rect: Rect, from: Option<Pos2>) {
        *self = EdgeScroll { armed: from.map_or([false; 4], |from| away(rect, from)), ..EdgeScroll::default() };
    }

    /// A drag is under way, pressed at `from`: it may have given up a wire by clicks, whose edges are not its own.
    pub fn drag(&mut self, rect: Rect, from: Option<Pos2>) {
        if !self.drags {
            self.rest(rect, from);
            self.drags = true;
        }
    }

    /// A button is pressed, held or released during a wire by clicks: nothing scrolls until `until`.
    pub fn click(&mut self, until: f64) {
        self.clicked_until = until;
    }

    /// How long a click still holds the view, in seconds.
    pub fn held_for(&self, now: f64) -> Option<f64> {
        Some(self.clicked_until - now).filter(|left| *left > 0.0)
    }

    /// The view has no room to go that way: the time spent there does not count when it has some again.
    pub fn stop(&mut self) {
        self.since = None;
    }

    /// The keys take the wire by clicks: a pointer left near an edge neither scrolls nor takes the wire back.
    pub fn keys_lead(&mut self) {
        self.keys_lead = true;
    }

    /// Whether the keys still lead the wire by clicks: the pointer did not move since.
    pub fn led_by_keys(&self) -> bool {
        self.keys_lead
    }

    /// The speed of the view for the gesture under way, in points a second, and the time to count for this frame, in
    /// seconds. `at`: the pointer, none when it leads nothing; `moved`: whether it moved since the frame before.
    pub fn pace(&mut self, rect: Rect, at: Option<Pos2>, moved: bool, now: f64) -> (Vec2, f32) {
        self.keys_lead &= !moved;
        let speed = at.filter(|_| !self.keys_lead).map_or(Vec2::ZERO, |at| {
            for (armed, away) in self.armed.iter_mut().zip(away(rect, at)) {
                *armed |= away;
            }
            speed(rect, at, self.armed)
        });
        if speed == Vec2::ZERO {
            self.since = None;
            return (speed, 0.0);
        }
        let since = self.since.replace(now).unwrap_or(now);
        (speed, (now - since).clamp(0.0, LONGEST_FRAME) as f32)
    }
}

/// How far `at` is inside each edge of `rect`: left, top, right, bottom; negative past it.
fn inside(rect: Rect, at: Pos2) -> [f32; 4] {
    [at.x - rect.min.x, at.y - rect.min.y, rect.max.x - at.x, rect.max.y - at.y]
}

/// Whether `at` is away from each edge.
fn away(rect: Rect, at: Pos2) -> [bool; 4] {
    inside(rect, at).map(|inside| inside >= REACH)
}

/// The speed of the view for a pointer at `at`, in points a second: nothing at [`REACH`] from an edge, [`FASTEST`] at the
/// edge and past it, in proportion between the two; both ways near a corner.
pub(crate) fn speed(rect: Rect, at: Pos2, armed: [bool; 4]) -> Vec2 {
    let mut pulls = inside(rect, at).map(|inside| ((REACH - inside) / REACH).clamp(0.0, 1.0) * FASTEST);
    for (pull, armed) in pulls.iter_mut().zip(armed) {
        *pull = if armed { *pull } else { 0.0 };
    }
    let [left, top, right, bottom] = pulls;
    Vec2::new(right - left, bottom - top)
}

/// Of a move `by` of a view whose middle is at `middle`, in units, what leaves the middle over `bounds`, what the drawing
/// covers; nothing, and not back, when the view is past them already.
pub(crate) fn within(bounds: Rect, middle: Pos2, by: Vec2) -> Vec2 {
    // A rest under a hundredth of a unit is the rounding of the last step: the view is there.
    let rest = |rest: f32| if rest < 0.01 { 0.0 } else { rest };
    let axis = |by: f32, middle: f32, low: f32, high: f32| {
        if by > 0.0 { by.min(rest(high - middle)) } else { by.max(-rest(middle - low)) }
    };
    Vec2::new(axis(by.x, middle.x, bounds.min.x, bounds.max.x), axis(by.y, middle.y, bounds.min.y, bounds.max.y))
}
