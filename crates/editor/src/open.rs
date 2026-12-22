//! An open wire on the canvas (notation 2.7, "An open wire"): a click on its end takes it up again, its bends kept; a
//! drag of its end moves it, or wires it on a terminal that takes it; a click on its line selects it, and Delete removes
//! it (decisions of the owner, 2026-12-17).

use egui::Pos2;
use labcraft_diagram::Drawing;

use crate::InFrame;

/// An open wire as `wire.disconnect` names it (commands.md 6.7): `value -> ?`, with the place of its end, in units of the
/// frame of its value, as `at` gives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenEnd {
    pub value: String,
    pub at: (i64, i64),
}

impl OpenEnd {
    /// The wire, as the commands name it: `value -> ?`.
    pub fn wire(&self) -> String {
        format!("{} -> ?", self.value)
    }
}

/// A wire left open (notation 2.7): `wire.leave` of `from`, in the frame of its value (`within`, for a value that a frame
/// gives its body), its end at `at` and its bends `via`, in units of that frame; `moved`, the open wire it was taken from,
/// which `wire.disconnect` removes first, in the same step (commands.md 9.11).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Leave {
    pub from: String,
    pub within: InFrame,
    pub at: (i64, i64),
    pub via: Vec<(i64, i64)>,
    pub moved: Option<OpenEnd>,
}

/// An open wire that the drawing shows: its group, the body of its value, its end, and its bends in units of that frame.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Open {
    pub group: usize,
    pub body: usize,
    pub end: OpenEnd,
    pub via: Vec<(i64, i64)>,
}

/// Units from hundredths, to the nearest: a point that the file writes with a fraction has no `at` that a command takes.
fn units((x, y): (i64, i64)) -> (i64, i64) {
    (crate::rerouting::unit(x), crate::rerouting::unit(y))
}

/// The open wire that the group `group` draws, if it draws one.
pub(crate) fn of_group(drawing: &Drawing, group: usize) -> Option<Open> {
    let wire = drawing.groups.get(group)?.wire.as_ref()?;
    let points = wire.open.as_ref()?;
    Some(Open {
        group,
        body: wire.body,
        end: OpenEnd { value: wire.value.clone(), at: units(points.at) },
        via: points.via.iter().map(|&point| units(point)).collect(),
    })
}

/// Its free end on the canvas, in units.
pub(crate) fn end_on_canvas(drawing: &Drawing, open: &Open) -> Pos2 {
    let origin = drawing.bodies.get(open.body).map_or((0, 0), |body| body.origin);
    crate::wiring::unit((origin.0 + open.end.at.0 * 100, origin.1 + open.end.at.1 * 100))
}

/// Its path as the drawing shows it, in hundredths.
pub(crate) fn path(drawing: &Drawing, group: usize) -> &[(i64, i64)] {
    drawing.groups.get(group).map(|group| group.open_line()).unwrap_or_default()
}

/// The trunk of the open wire that the group `group` draws, when it is a branch (notation 2.4): the wire of its value up
/// to its junction, where its line starts, in hundredths, as the drawing found it (#853); none for one from its source.
pub(crate) fn trunk(drawing: &Drawing, group: usize) -> Option<Vec<(i64, i64)>> {
    let wire = drawing.groups.get(group)?.wire.as_ref()?;
    let trunk = &wire.open.as_ref()?.trunk;
    let origin = drawing.bodies.get(wire.body)?.origin;
    (!trunk.is_empty()).then(|| trunk.iter().map(|&(x, y)| (origin.0 + x, origin.1 + y)).collect())
}

/// The open wire under the pointer at `at`, among `groups`, shown: its end within `end_reach`, which comes first, or its
/// line within `reach`; and whether it is its end.
pub(crate) fn find(
    drawing: &Drawing,
    groups: &[usize],
    at: Pos2,
    (end_reach, reach): (f32, f32),
    visible: &dyn Fn(Option<usize>) -> bool,
) -> Option<(Open, bool)> {
    let opens: Vec<Open> = groups
        .iter()
        .filter(|&&group| drawing.groups.get(group).is_some_and(|found| visible(found.within)))
        .filter_map(|&group| of_group(drawing, group))
        .collect();
    let nearest_end = opens
        .iter()
        .map(|open| (open, end_on_canvas(drawing, open).distance(at)))
        .filter(|(_, distance)| *distance <= end_reach)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(open, _)| (open.clone(), true));
    nearest_end.or_else(|| {
        opens
            .into_iter()
            .find(|open| path(drawing, open.group).windows(2).any(|pair| matches!(pair, [a, b] if crate::select::near_segment(at, *a, *b, reach))))
            .map(|open| (open, false))
    })
}

/// The same open wire on a new drawing, found by its value and its end; none when it is gone.
pub(crate) fn again(new: &Drawing, open: &Open) -> Option<Open> {
    (0..new.groups.len()).filter_map(|group| of_group(new, group)).find(|found| found.end == open.end)
}

/// The terminal that gives its value, by its index in [`Drawing::ports`]: where a wire taken up from it starts.
pub(crate) fn source(drawing: &Drawing, open: &Open) -> Option<usize> {
    drawing
        .ports
        .iter()
        .position(|port| !port.input && !port.notch && port.body == open.body && port.value == open.end.value && !port.name.is_empty())
}
