//! A click on a wire of several branches (#962). What is expected is read from notation 2.5 and 2.6, not from the program:
//! a click on a segment of one branch alone selects that branch, a second one there the whole value; a trunk or a junction
//! gives the whole value at once; Shift+click and Ctrl+click add or remove by the same rule. A branch is named as
//! `wire.disconnect` takes it (commands.md 9.2).

use super::*;

use crate::hints::{ALT, CTRL};

/// `raw` read by `a` and by `v`, the example of the issue.
pub(super) const TWO: &str =
    "labcraft 1\n\nuse core\n\nfn main(raw: f64) -> (a: f64, v: f64[V]) {\n    a = core.mul(raw, 2.0)\n    v = core.with_unit(raw, [V])\n}\n";

/// `raw` read by three nodes.
const THREE: &str = "labcraft 1\n\nuse core\n\nfn main(raw: f64) -> (a: f64, b: f64, c: f64) {\n    a = core.mul(raw, 2.0)\n    b = core.add(raw, 1.0)\n    c = core.sub(raw, 3.0)\n}\n";

/// Near the end, away from the terminal, of the shortest first segment of the paths of `wire`: the readers whose path goes on straight have a longer one.
pub(super) fn trunk_of(wire: &labcraft_diagram::WireOf) -> Pos2 {
    let first = |points: &[(i64, i64)]| (points[0], points[1]);
    let ((x0, y0), (x1, y1)) =
        wire.readers.iter().map(|(_, points)| first(points)).min_by_key(|(a, b)| (b.0 - a.0).abs() + (b.1 - a.1).abs()).unwrap();
    units_of((x0 + (x1 - x0) * 9 / 10, y0 + (y1 - y0) * 9 / 10))
}

/// The path of `raw` to the terminal `form` (`v.x`).
fn path_of_raw(drawn: &Drawing, form: &str) -> Vec<(i64, i64)> {
    let mut wires = drawn.groups.iter().filter_map(|group| group.wire.as_ref()).filter(|wire| wire.value == "raw");
    wires.find_map(|wire| wire.readers.iter().find(|(to, _)| to.as_deref() == Some(form)).map(|(_, points)| points.clone())).unwrap()
}

/// On the last segment of the branch of `raw` to `form`, which no other shares.
pub(super) fn alone(drawn: &Drawing, form: &str) -> Pos2 {
    let path = path_of_raw(drawn, form);
    let (a, b) = (path[path.len() - 2], path[path.len() - 1]);
    units_of(((a.0 + b.0) / 2, (a.1 + b.1) / 2))
}

struct Bench {
    ctx: egui::Context,
    canvas: Canvas,
    drawn: Arc<Drawing>,
    shown: Shown,
    time: f64,
}

impl Bench {
    fn new(text: &str) -> Bench {
        let drawn = drawing(text, &ViewState::default());
        let (ctx, canvas) = canvas_of(&drawn);
        Bench { ctx, canvas, drawn, shown: Shown::default(), time: 1.0 }
    }

    fn path(&self, form: &str) -> Vec<(i64, i64)> {
        path_of_raw(&self.drawn, form)
    }

    fn alone(&self, form: &str) -> Pos2 {
        alone(&self.drawn, form)
    }

    /// On the first segment out of `raw`, before the first branch leaves it: every branch shares it.
    fn trunk(&self) -> Pos2 {
        trunk_of(self.drawn.groups.iter().filter_map(|group| group.wire.as_ref()).find(|wire| wire.value == "raw").unwrap())
    }

    /// A click at `at`, the host then showing what it asks for: the wires selected.
    fn click(&mut self, at: Pos2, modifiers: egui::Modifiers) -> Vec<String> {
        self.click_after(at, modifiers, 1.0)
    }

    /// The same, `later` seconds after the last one.
    fn click_after(&mut self, at: Pos2, modifiers: egui::Modifiers, later: f64) -> Vec<String> {
        self.time += later;
        let (_, intents) = click_with(&self.ctx, &mut self.canvas, at, self.time, modifiers, &self.shown);
        if let Some(asked) = intents.iter().rfind(|intent| matches!(intent, Intent::Select(_))) {
            self.shown = showing(asked);
        }
        self.wires()
    }

    fn wires(&self) -> Vec<String> {
        self.shown.selection.wires.iter().map(|name| name.wire.clone()).collect()
    }

    fn hint(&mut self, at: Pos2) -> String {
        self.time += 1.0;
        let mut raw = input(self.time);
        raw.events = vec![egui::Event::PointerMoved(at)];
        let shown = Shown { gesture_hints: true, ..self.shown.clone() };
        run_frame(&self.ctx, &mut self.canvas, raw, &shown);
        self.canvas.hint().unwrap_or_default().to_owned()
    }
}

const NONE: egui::Modifiers = egui::Modifiers::NONE;
const BOTH: [&str; 2] = ["raw -> a.a", "raw -> v.x"];

#[test]
fn a_click_on_a_branch_selects_it_alone_and_a_second_one_the_whole_value() {
    let mut bench = Bench::new(TWO);
    let at = bench.alone("v.x");
    assert_eq!(bench.click(at, NONE), ["raw -> v.x"]);
    assert_eq!(bench.click(at, NONE), BOTH);
    assert_eq!(bench.click(at, NONE), ["raw -> v.x"], "a third click, the wire whole: the branch again");
    let other = bench.alone("a.a");
    assert_eq!(bench.click(other, NONE), ["raw -> a.a"], "the other branch, though one is selected");
}

/// Two clicks as fast as a double-click are two clicks.
#[test]
fn a_double_click_on_a_branch_selects_the_whole_value() {
    let mut bench = Bench::new(TWO);
    let at = bench.alone("v.x");
    bench.click(at, NONE);
    assert_eq!(bench.click_after(at, NONE, 0.12), BOTH);
}

#[test]
fn a_click_on_the_trunk_or_on_a_junction_selects_the_whole_value() {
    let mut bench = Bench::new(TWO);
    let trunk = bench.trunk();
    assert_eq!(bench.click(trunk, NONE), BOTH);
    // The junction: the last point that the two paths share, from the source.
    let (a, v) = (bench.path("a.a"), bench.path("v.x"));
    let on = |path: &[(i64, i64)], at: (i64, i64)| path.windows(2).any(|pair| labcraft_diagram::on_segment(pair[0], pair[1], at));
    let mut points = Vec::new();
    for pair in v.windows(2) {
        let ((x0, y0), (x1, y1)) = (pair[0], pair[1]);
        let length = (x1 - x0).abs().max((y1 - y0).abs());
        points.extend((0..=length).map(|along| (x0 + (x1 - x0).signum() * along, y0 + (y1 - y0).signum() * along)));
    }
    let junction = points.into_iter().take_while(|&at| on(&a, at)).last().unwrap();
    bench.click(Pos2::new(1.0, 1.0), NONE);
    assert!(bench.wires().is_empty());
    assert_eq!(bench.click(units_of(junction), NONE), BOTH);
}

/// A wire of one reader, as before: the wire, at each click.
#[test]
fn a_click_on_a_wire_of_one_reader_selects_it() {
    let mut bench = Bench::new("labcraft 1\n\nuse core\n\nfn main(raw: f64) -> (a: f64) {\n    a = core.mul(raw, 2.0)\n}\n");
    let at = bench.alone("a.a");
    assert_eq!(bench.click(at, NONE), ["raw -> a.a"]);
    assert_eq!(bench.click(at, NONE), ["raw -> a.a"]);
}

#[test]
fn shift_and_ctrl_add_a_branch_or_remove_it() {
    for held in [egui::Modifiers::SHIFT, egui::Modifiers::COMMAND | egui::Modifiers::CTRL] {
        let mut bench = Bench::new(THREE);
        let (a, b, c, trunk) = (bench.alone("a.a"), bench.alone("b.a"), bench.alone("c.a"), bench.trunk());
        assert_eq!(bench.click(a, NONE), ["raw -> a.a"]);
        assert_eq!(bench.click(c, held), ["raw -> a.a", "raw -> c.a"], "added");
        assert_eq!(bench.click(a, held), ["raw -> c.a"], "removed");
        assert!(bench.click(c, held).is_empty(), "the last one removed");
        bench.click(a, held);
        bench.click(b, held);
        assert_eq!(bench.click(c, held), ["raw -> a.a", "raw -> b.a", "raw -> c.a"], "each one: the whole value");
        assert_eq!(bench.click(b, held), ["raw -> a.a", "raw -> c.a"], "one out of the whole value");
        assert_eq!(bench.click(trunk, held), ["raw -> a.a", "raw -> b.a", "raw -> c.a"], "the trunk adds the rest");
        assert!(bench.click(trunk, held).is_empty(), "and removes the whole value");
    }
}

/// The halo is that of the branch from the frame of the click, before the host answers (architecture.md 12.7), and does not
/// change when it does.
#[test]
fn the_halo_of_a_click_does_not_wait_for_the_host() {
    let mut bench = Bench::new(TWO);
    let (branch, trunk) = (bench.alone("v.x"), bench.trunk());
    let painted = |bench: &mut Bench, shown: &Shown| {
        bench.time += 1.0;
        let away = vec![egui::Event::PointerMoved(Pos2::new(1.0, 1.0))];
        let (shapes, _, _) = frame_shown(&bench.ctx, &mut bench.canvas, bench.time, away, shown);
        shapes.iter().map(|clipped| format!("{:?}", clipped.shape)).collect::<Vec<String>>()
    };
    let none = Shown::default();
    let bare = painted(&mut bench, &none);
    let mut halos = Vec::new();
    for at in [branch, branch, trunk] {
        let before = bench.shown.clone();
        bench.click(at, NONE);
        let after = bench.shown.clone();
        let waiting = painted(&mut bench, &before);
        let answered = painted(&mut bench, &after);
        assert!(waiting != bare && waiting == answered, "the halo changes when the host answers");
        halos.push(answered);
    }
    assert_ne!(halos[0], halos[1], "the branch, then the whole value");
}

/// With some branches selected, Space goes into the nearest of those, not into one just taken out.
#[test]
fn space_leaves_out_a_branch_taken_out() {
    let mut bench = Bench::new(THREE);
    let (trunk, b) = (bench.trunk(), bench.alone("b.a"));
    bench.click(trunk, NONE);
    assert_eq!(bench.click(b, egui::Modifiers::COMMAND | egui::Modifiers::CTRL), ["raw -> a.a", "raw -> c.a"]);
    let quick = bench.canvas.quick_insert(&bench.shown, true, Some(b)).unwrap();
    assert!(matches!(&quick.source, crate::quick::Source::Wire { name, .. } if name == "raw -> a.a" || name == "raw -> c.a"), "{:?}", quick.source);
}

/// A click on one of two branches selected, without a modifier, selects that one alone.
#[test]
fn a_click_on_one_of_two_branches_selected_selects_it_alone() {
    let mut bench = Bench::new(THREE);
    let (a, c) = (bench.alone("a.a"), bench.alone("c.a"));
    bench.click(a, NONE);
    bench.click(c, egui::Modifiers::SHIFT);
    assert_eq!(bench.click(a, NONE), ["raw -> a.a"]);
}

/// What the status bar says before each click (notation 2.6).
#[test]
fn the_hint_says_the_branch_then_the_whole_wire() {
    let hint = |what: &str| format!("drag: move a segment · {ALT}+drag: branch · click: {what} · Shift+click: add · {CTRL}+click: add");
    let mut bench = Bench::new(TWO);
    let (at, trunk) = (bench.alone("v.x"), bench.trunk());
    assert_eq!(bench.hint(at), hint("select this branch"));
    assert_eq!(bench.hint(trunk), hint("select"));
    bench.click(at, NONE);
    assert_eq!(bench.hint(at), hint("select the whole wire"));
    bench.click(at, NONE);
    assert_eq!(bench.hint(at), hint("select this branch"));
}

/// Space on a branch selected alone puts the node into that branch, wherever the pointer is (notation 2.7).
#[test]
fn space_goes_into_the_branch_selected() {
    for (form, wire) in [("a.a", "raw -> a.a"), ("v.x", "raw -> v.x")] {
        let mut bench = Bench::new(TWO);
        bench.shown = showing(&selecting(&[], &[WireName::new(wire)], &[]));
        bench.time += 1.0;
        // The pointer on the other branch.
        let other = bench.alone(if form == "a.a" { "v.x" } else { "a.a" });
        frame_shown(&bench.ctx, &mut bench.canvas, bench.time, vec![egui::Event::PointerMoved(other)], &bench.shown);
        let quick = bench.canvas.quick_insert(&bench.shown, true, Some(other)).unwrap();
        assert!(matches!(&quick.source, crate::quick::Source::Wire { name, .. } if name == wire), "{:?}", quick.source);
    }
}

/// What feeds a branch is its source, what it feeds the one node that reads it.
#[test]
fn downstream_of_a_branch_is_its_reader() {
    let mut bench = Bench::new(THREE);
    let at = bench.alone("b.a");
    bench.click(at, NONE);
    let next = bench.canvas.step_selection(Step::Downstream { every: false }, &bench.shown).unwrap();
    assert!(next.nodes.contains(&"b".to_owned()), "{next:?}");
    assert!(!next.nodes.contains(&"a".to_owned()) && !next.nodes.contains(&"c".to_owned()), "{next:?}");
}
