//! The lines of an enlarged array whose elements do not all hold (notation 2.7, "Size"): the wheel, the thumb of its scroll
//! bar and a click on its track move them up and down in its box. They move the view only: no command, no step of undo.
//! Where they are is the window's, by the name of the constant: a file opened again shows its first line on top
//! (decisions of the owner, 2026-12-17). The drawing says what goes where ([`ArrayScroll`]); the window keeps the offset.

use std::collections::HashMap;

use egui::{Pos2, Rect, Vec2};
use labcraft_diagram::{Area, ArrayScroll, Drawing, Placed};

use crate::fields::units;
use crate::wiring::hundredths_of as hundredths;

/// How far the band that takes a press on the track reaches out of it on each side, in units: the track is thin.
const TRACK_GRAB: f32 = 1.5;

/// The lines of `node` that scroll, when it is an enlarged array whose elements do not all hold.
pub(crate) fn scroll_of(node: &Placed) -> Option<&ArrayScroll> {
    node.array.as_ref()?.scroll.as_ref()
}

/// Where the lines of each enlarged array are.
#[derive(Default)]
pub(crate) struct Arrays {
    /// How far the lines of each array went up, by the name of its constant, in hundredths.
    offsets: HashMap<String, i64>,
    /// The thumb held: its array, its offset when it was taken, and the height of the pointer then, in units.
    held: Option<(String, i64, f32)>,
    /// An element to show once the drawing has it, the array by its name and the element by its place: the one that its
    /// `+` adds.
    reveal: Option<(String, usize)>,
}

impl Arrays {
    /// How far the lines of `node` went up, kept within its lines as the drawing has them now; 0 when they do not scroll.
    pub fn offset(&self, node: &Placed) -> i64 {
        scroll_of(node).map_or(0, |scroll| scroll.clamped(self.offsets.get(&node.name).copied().unwrap_or(0)))
    }

    /// Moves the lines of `node` to `offset`, kept within them; whether they moved.
    fn set(&mut self, node: &Placed, offset: i64) -> bool {
        let Some(scroll) = scroll_of(node) else { return false };
        let offset = scroll.clamped(offset);
        if offset == self.offset(node) {
            return false;
        }
        self.offsets.insert(node.name.clone(), offset);
        true
    }

    /// Where element `place` of `node` shows, in hundredths: its line, cut to what the box holds of it; none when it is
    /// out of the box. That of an array that does not scroll, as the drawing puts it.
    pub fn element_area(&self, node: &Placed, place: usize) -> Option<Area> {
        let area = node.array.as_ref()?.elements.get(place)?.area;
        match scroll_of(node) {
            Some(scroll) => scroll.visible(area, self.offset(node)),
            None => Some(area),
        }
    }

    /// Moves the lines of `node` the least that shows element `place` whole.
    pub fn show(&mut self, node: &Placed, place: usize) {
        if let Some(scroll) = scroll_of(node) {
            let offset = scroll.showing(self.offset(node), place);
            self.set(node, offset);
        }
    }

    /// Element `place` of the array named `name`, which the next drawings will have: shown once one has it.
    pub fn reveal(&mut self, name: &str, place: usize) {
        self.reveal = Some((name.to_owned(), place));
    }

    /// The element to reveal, when the drawing has it now.
    pub fn revealed(&mut self, drawing: &Drawing) {
        let Some((name, place)) = &self.reveal else { return };
        let found = drawing.placed.iter().find(|node| node.name == *name && node.array.as_ref().is_some_and(|array| array.count > *place));
        if let Some(node) = found {
            let place = *place;
            self.reveal = None;
            self.show(node, place);
        }
    }

    /// Forgets the element to reveal: the field that was to add it closed without writing.
    pub fn forget_reveal(&mut self) {
        self.reveal = None;
    }

    /// The wheel over the canvas at `unit`, `dy` units down: the lines of the array under it go up as far as they can,
    /// then the canvas pans (decision of the owner, 2026-12-17). Whether the array took it.
    pub fn wheel(&mut self, drawing: &Drawing, unit: Pos2, dy: f32, shown: &dyn Fn(usize) -> bool) -> bool {
        let Some((node, _)) = hit(drawing, unit, shown, |scroll| units(scroll.area)) else { return false };
        let offset = self.offset(node) + hundredths(dy);
        self.set(node, offset)
    }

    /// A press at `unit` on the thumb of an array takes it; on its track elsewhere, its lines move a box toward the press.
    /// Whether the press was on a track.
    pub fn press(&mut self, drawing: &Drawing, unit: Pos2, shown: &dyn Fn(usize) -> bool) -> bool {
        let Some((node, scroll)) = on_track(drawing, unit, shown) else { return false };
        let offset = self.offset(node);
        if grabbed(scroll.thumb(offset)).contains(unit) {
            self.held = Some((node.name.clone(), offset, unit.y));
        } else {
            self.set(node, scroll.paged(offset, hundredths(unit.y)));
        }
        true
    }

    /// Whether a thumb is held.
    pub fn holds(&self) -> bool {
        self.held.is_some()
    }

    /// The thumb held, the pointer at the height `y`, in units: the lines follow it.
    pub fn drag_to(&mut self, drawing: &Drawing, y: f32) {
        let Some((name, from, start)) = &self.held else { return };
        let (from, start) = (*from, *start);
        let Some(node) = drawing.placed.iter().find(|node| node.name == *name) else { return };
        if let Some(scroll) = scroll_of(node) {
            let offset = scroll.dragged(from, hundredths(y - start));
            self.set(node, offset);
        }
    }

    pub fn release(&mut self) {
        self.held = None;
    }

    /// Whether the thumb of `node` is held, which paints it stronger.
    pub fn held(&self, node: &Placed) -> bool {
        self.held.as_ref().is_some_and(|(name, ..)| *name == node.name)
    }
}

/// A part of the scroll bar, in units, a little wider than it is drawn: the track is thin.
fn grabbed(area: Area) -> Rect {
    units(area).expand2(Vec2::new(TRACK_GRAB, 0.0))
}

/// The enlarged array shown that scrolls, the last drawn first, whose `part` holds `unit`, with its lines.
fn hit<'a>(
    drawing: &'a Drawing,
    unit: Pos2,
    shown: &dyn Fn(usize) -> bool,
    part: impl Fn(&ArrayScroll) -> Rect,
) -> Option<(&'a Placed, &'a ArrayScroll)> {
    drawing.placed.iter().enumerate().rev().find_map(|(placed, node)| {
        let scroll = scroll_of(node).filter(|_| shown(placed))?;
        part(scroll).contains(unit).then_some((node, scroll))
    })
}

/// The enlarged array whose track `unit` is on, with its lines.
pub(crate) fn on_track<'a>(drawing: &'a Drawing, unit: Pos2, shown: &dyn Fn(usize) -> bool) -> Option<(&'a Placed, &'a ArrayScroll)> {
    hit(drawing, unit, shown, |scroll| grabbed(scroll.track()))
}
