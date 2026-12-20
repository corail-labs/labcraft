//! The setting "click on a terminal" (notation 2.6, 2.7; decision of the owner, 2026-12-20, #741). What is expected is
//! worked out by hand from the rule: on `select_then_wire`, the default, a first click selects a terminal, a `?`, a notch
//! or the end of an open wire and nothing else, and a click on it once selected, by a click or by the keys, starts a wire;
//! on `wire` the first click starts it; on `select` no click does. A drag draws a wire at once on the three, a wire under
//! way ends on a terminal in one click, and a double-click opens a constant where there is one to open.

use super::*;

/// What a wire may start from: a terminal of the function, `x`; of a node, `a` and `b.a`; a hole, `b.b`; the value of an
/// arm, `v`; the notch of `x` on `y`; the end of an open wire of `x`.
const STARTS: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64, on: bool, xs: [f64]) -> (y: f64, z: [f64]) {\n    a = core.abs(x)\n    b = core.add(a, ?)\n    y = match on {\n        true => {\n            c = core.abs(x)\n            yield c\n        }\n        false => yield b\n    }\n    z = for v in xs {\n        d = core.neg(v)\n        collect d\n    }\n}\n\nlayout {\n    wire x -> ? via (16, 40) at (56, 40)\n}\n";

const CLICKS: [ClickTerminal; 3] = [ClickTerminal::SelectThenWire, ClickTerminal::Wire, ClickTerminal::Select];

fn on(click_terminal: ClickTerminal) -> Shown {
    Shown { click_terminal, ..Shown::default() }
}

fn starts_of(drawn: &Drawing) -> Vec<(&'static str, Pos2)> {
    let port = |name: &str, input: bool, frame: bool| {
        let found = drawn.ports.iter().find(|port| port.name == name && port.input == input && port.frame == frame && !port.latent);
        found.map(wiring::centre).unwrap_or_else(|| panic!("no terminal {name}"))
    };
    let hole = drawn.ports.iter().find(|port| port.name == "b.b").and_then(|port| port.constant).map(fields::units).expect("the `?` of `b`");
    let notch = drawn.ports.iter().find(|port| port.input && !port.frame && port.name.is_empty() && port.caption == "x").map(wiring::centre);
    let origin = drawn.bodies[0].origin;
    vec![
        ("a terminal of the function", port("x", false, true)),
        ("an output of a node", port("a", false, false)),
        ("an input of a node", port("b.a", true, false)),
        ("a hole", Pos2::new(hole.min.x + 2.0, hole.center().y)),
        ("the value of a clause", port("v", false, true)),
        ("a notch", notch.expect("the notch of `x`")),
        ("the end of an open wire", Pos2::new(origin.0 as f32 / 100.0 + 56.0, origin.1 as f32 / 100.0 + 40.0)),
    ]
}

/// The host of a canvas: it holds the selection that the canvas asks for, as the window does.
struct Held {
    ctx: egui::Context,
    canvas: Canvas,
    shown: Shown,
}

impl Held {
    fn new(drawn: &Arc<Drawing>, click_terminal: ClickTerminal) -> Held {
        let (ctx, canvas) = canvas_of(drawn);
        Held { ctx, canvas, shown: on(click_terminal) }
    }

    fn holds(&mut self, intents: &[Intent]) {
        for intent in intents {
            if let Intent::Select(selection) = intent {
                self.shown.selection = selection.clone();
            }
        }
    }

    fn tap(&mut self, at: Pos2, time: f64) -> Vec<Intent> {
        let intents = click_with(&self.ctx, &mut self.canvas, at, time, egui::Modifiers::NONE, &self.shown).1;
        self.holds(&intents);
        intents
    }

    fn press(&mut self, pressed: egui::Key, time: f64) {
        let intents = frame_shown(&self.ctx, &mut self.canvas, time, vec![key(pressed, egui::Modifiers::NONE)], &self.shown).2;
        self.holds(&intents);
    }

    fn hint_at(&mut self, at: Pos2, time: f64) -> String {
        self.shown.gesture_hints = true;
        frame_shown(&self.ctx, &mut self.canvas, time, vec![egui::Event::PointerMoved(at)], &self.shown);
        self.canvas.hint().unwrap_or_default().to_owned()
    }

    /// Whether one terminal alone is selected, however the canvas or the host holds it: no node and no wire.
    fn one_selected(&self) -> bool {
        let selection = &self.shown.selection;
        let held =
            [self.canvas.port_focus.is_some(), self.canvas.notch_focus.is_some(), self.canvas.open_focus.is_some(), selection.terminals.len() == 1];
        selection.nodes.is_empty() && selection.wires.is_empty() && held.iter().filter(|held| **held).count() == 1
    }
}

/// The first click selects, the second one starts a wire; on `wire` the first starts it; on `select` neither does. A node
/// selected before goes with the first click, so that Delete never takes it.
#[test]
fn the_first_click_selects_and_the_second_starts_a_wire() {
    let drawn = drawing(STARTS, &ViewState::default());
    for click in CLICKS {
        for (what, at) in starts_of(&drawn) {
            for selected in [None, Some("d")] {
                let mut held = Held::new(&drawn, click);
                held.shown.selection.nodes.extend(selected.map(str::to_owned));
                held.tap(at, 1.0);
                assert_eq!(held.canvas.wiring_by_clicks(), click == ClickTerminal::Wire, "{what}, {click:?}, the first click");
                if click != ClickTerminal::Wire {
                    assert!(held.one_selected(), "{what}, {click:?}: {:?}", held.shown.selection);
                    held.tap(at, 2.0);
                    assert_eq!(held.canvas.wiring_by_clicks(), click == ClickTerminal::SelectThenWire, "{what}, {click:?}, the second click");
                }
            }
        }
    }
}

/// A click elsewhere takes the selection away: the next click on the terminal selects it again.
#[test]
fn a_click_elsewhere_between_the_two_starts_no_wire() {
    let drawn = drawing(STARTS, &ViewState::default());
    let starts = starts_of(&drawn);
    let origin = drawn.bodies[0].origin;
    let empty = Pos2::new(origin.0 as f32 / 100.0 + 120.0, origin.1 as f32 / 100.0 + 120.0);
    for (at, (what, start)) in starts.iter().enumerate() {
        for (other, between) in [("the empty canvas", empty), ("another", starts[(at + 1) % starts.len()].1)] {
            let mut held = Held::new(&drawn, ClickTerminal::SelectThenWire);
            held.tap(*start, 1.0);
            held.tap(between, 2.0);
            assert_eq!(held.one_selected(), other == "another", "{what}, then {other}");
            held.tap(*start, 3.0);
            assert!(!held.canvas.wiring_by_clicks() && held.one_selected(), "{what}, {other} between");
        }
    }
}

/// Where a wire from the start `what` ends, and the input it wires: an output for an input and a hole, the input of the
/// body for the value of the clause, else the hole.
fn end_for(drawn: &Drawing, what: &str) -> (Pos2, &'static str) {
    let at = |name: &str| starts_of(drawn).into_iter().find(|(found, _)| *found == name).unwrap().1;
    match what {
        "an input of a node" => (at("a terminal of the function"), "b.a"),
        "a hole" => (at("a terminal of the function"), "b.b"),
        "the value of a clause" => (drawn.ports.iter().find(|port| port.name == "d.x").map(wiring::centre).unwrap(), "d.x"),
        _ => (at("a hole"), "b.b"),
    }
}

/// A wire under way ends on a terminal in one click, selected or not; a click on its start gives it up, and so does Escape,
/// which leaves the start selected: one click starts again.
#[test]
fn a_wire_under_way_ends_in_one_click_and_its_start_gives_it_up() {
    let drawn = drawing(STARTS, &ViewState::default());
    for (what, at) in starts_of(&drawn) {
        let (end, input) = end_for(&drawn, what);
        let mut held = Held::new(&drawn, ClickTerminal::SelectThenWire);
        held.tap(at, 1.0);
        held.tap(at, 2.0);
        let intents = held.tap(end, 3.0);
        assert!(intents.iter().any(|intent| matches!(intent, Intent::Wire { to, .. } if to == input)), "{what}: {intents:?}");
        let mut held = Held::new(&drawn, ClickTerminal::SelectThenWire);
        held.tap(at, 1.0);
        held.tap(at, 2.0);
        held.tap(at, 3.0);
        assert!(!held.canvas.wiring_by_clicks() && held.one_selected(), "{what}: a click on its start gives it up");
        held.tap(at, 4.0);
        assert!(held.canvas.wiring_by_clicks(), "{what}: still selected");
        held.press(egui::Key::Escape, 5.0);
        assert!(!held.canvas.wiring_by_clicks() && held.one_selected(), "{what}: Escape");
        held.tap(at, 6.0);
        assert!(held.canvas.wiring_by_clicks(), "{what}: after Escape");
    }
}

/// Escape with no wire under way lets go what the canvas holds selected: the next click selects again.
#[test]
fn escape_lets_the_selection_go() {
    let drawn = drawing(STARTS, &ViewState::default());
    for (what, at) in starts_of(&drawn) {
        let mut held = Held::new(&drawn, ClickTerminal::SelectThenWire);
        held.tap(at, 1.0);
        held.press(egui::Key::Escape, 2.0);
        assert!(!held.one_selected(), "{what}");
        held.tap(at, 3.0);
        assert!(!held.canvas.wiring_by_clicks(), "{what}");
    }
}

/// A drag draws a wire at once, whatever the setting.
#[test]
fn a_drag_draws_a_wire_at_once_on_the_three() {
    let drawn = drawing(STARTS, &ViewState::default());
    for click in CLICKS {
        for (what, at) in starts_of(&drawn) {
            let (end, input) = end_for(&drawn, what);
            let mut held = Held::new(&drawn, click);
            let intents = drag_with(&held.ctx, &mut held.canvas, (at, end), 0.2, &held.shown);
            assert!(intents.iter().any(|intent| matches!(intent, Intent::Wire { to, .. } if to == input)), "{what}, {click:?}: {intents:?}");
        }
    }
}

/// On `wire` and on `select`, a double-click starts no wire: on `wire` its second click is on the start of the wire, and
/// gives it up; a hole opens its constant on both.
#[test]
fn a_double_click_on_wire_and_on_select_leaves_no_wire() {
    let drawn = drawing(STARTS, &ViewState::default());
    for click in [ClickTerminal::Wire, ClickTerminal::Select] {
        for (what, at) in starts_of(&drawn) {
            let mut held = Held::new(&drawn, click);
            held.tap(at, 1.0);
            let intents = held.tap(at, 1.15);
            assert!(!held.canvas.wiring_by_clicks(), "{what}, {click:?}");
            assert_eq!(held.canvas.field.is_some(), what == "a hole", "{what}, {click:?}");
            assert!(intents.iter().all(|intent| matches!(intent, Intent::Select(_))), "{what}, {click:?}: {intents:?}");
        }
    }
}

/// A double-click is the two clicks where no constant opens, whether or not the terminal was selected before; on a hole it
/// opens its constant, and starts no wire.
#[test]
fn a_double_click_starts_a_wire_but_where_it_opens_a_constant() {
    let drawn = drawing(STARTS, &ViewState::default());
    for (what, at) in starts_of(&drawn) {
        for before in [false, true] {
            let mut held = Held::new(&drawn, ClickTerminal::SelectThenWire);
            if before {
                held.tap(at, 1.0);
            }
            held.tap(at, 3.0);
            let intents = held.tap(at, 3.15);
            let opens = what == "a hole";
            assert_eq!(held.canvas.field.is_some(), opens, "{what}, selected before: {before}");
            assert_eq!(held.canvas.wiring_by_clicks(), !opens, "{what}, selected before: {before}, {intents:?}");
            assert!(intents.iter().all(|intent| matches!(intent, Intent::Select(_))), "{what}, selected before: {before}, {intents:?}");
        }
    }
}

/// A terminal that the keys gave the focus to is selected: one click starts a wire (decision of the owner, 2026-12-20).
#[test]
fn a_terminal_in_focus_by_the_keys_takes_one_click() {
    let drawn = drawing(STARTS, &ViewState::default());
    let at = |name: &str| drawn.ports.iter().find(|port| port.name == name && port.placed.is_some()).map(wiring::centre).unwrap();
    for (click, wires) in [(ClickTerminal::SelectThenWire, true), (ClickTerminal::Select, false)] {
        let mut held = Held::new(&drawn, click);
        held.tap(centre_of(&drawn, "b"), 0.5);
        held.press(egui::Key::Enter, 1.0);
        assert_eq!(held.canvas.port_focus(), Some(("b.a".to_owned(), true)));
        held.tap(at("b.a"), 2.0);
        assert_eq!(held.canvas.wiring_by_clicks(), wires, "{click:?}");
        // The arrows moved the focus: the terminal left takes two clicks again.
        let mut held = Held::new(&drawn, click);
        held.tap(centre_of(&drawn, "b"), 0.5);
        held.press(egui::Key::Enter, 1.0);
        held.press(egui::Key::ArrowDown, 1.5);
        held.tap(at("b.a"), 2.0);
        assert!(!held.canvas.wiring_by_clicks(), "{click:?}");
    }
}

/// A notch selected holds nothing that Delete removes, and the structure and the wire under it stay unselected; Escape lets
/// it go, and so does a new drawing, as for a terminal clicked.
#[test]
fn a_notch_is_selected_alone() {
    let drawn = drawing(STARTS, &ViewState::default());
    let (_, at) = starts_of(&drawn).into_iter().find(|(what, _)| *what == "a notch").unwrap();
    let mut held = Held::new(&drawn, ClickTerminal::SelectThenWire);
    held.tap(at, 1.0);
    assert!(held.shown.selection.nodes.is_empty() && held.shown.selection.wires.is_empty(), "{:?}", held.shown.selection);
    assert!(held.canvas.port_focus().is_none() && held.canvas.wires_of_terminal(None).is_empty(), "Delete has nothing to remove");
    held.press(egui::Key::Escape, 2.0);
    assert!(held.canvas.notch_focus.is_none(), "Escape");
    held.tap(at, 3.0);
    held.canvas.set_drawing(drawing(&STARTS.replace("core.neg", "core.abs"), &ViewState::default()), false);
    assert!(held.canvas.notch_focus.is_none(), "a new drawing");
}

/// A new drawing lets a terminal clicked go, whatever stands at its place in it: no other terminal takes its ring, which
/// Delete would empty.
#[test]
fn a_new_drawing_gives_the_focus_to_no_other_terminal() {
    let drawn = drawing(STARTS, &ViewState::default());
    let at = starts_of(&drawn).into_iter().find(|(what, _)| *what == "an output of a node").unwrap().1;
    for selected in [None, Some("d")] {
        let mut held = Held::new(&drawn, ClickTerminal::SelectThenWire);
        held.shown.selection.nodes.extend(selected.map(str::to_owned));
        held.tap(at, 1.0);
        assert_eq!(held.canvas.port_focus(), Some(("a".to_owned(), false)));
        held.canvas.set_drawing(drawing(&STARTS.replace("    a = core", "    e = core.abs(x)\n    a = core"), &ViewState::default()), false);
        frame_shown(&held.ctx, &mut held.canvas, 2.0, Vec::new(), &held.shown);
        assert_eq!(held.canvas.port_focus(), None, "{selected:?}");
    }
}

/// What another arm hides is not selected any more.
#[test]
fn another_arm_shown_takes_the_selection_away() {
    let drawn = drawing(STARTS, &ViewState { tabs: true, ..ViewState::default() });
    let at = drawn.ports.iter().find(|port| port.name == "c" && !port.input).map(wiring::centre).unwrap();
    let mut held = Held::new(&drawn, ClickTerminal::SelectThenWire);
    held.tap(at, 1.0);
    assert_eq!(held.canvas.port_focus(), Some(("c".to_owned(), false)));
    held.shown.arms = [("y".to_owned(), 1)].into_iter().collect();
    frame_shown(&held.ctx, &mut held.canvas, 2.0, Vec::new(), &held.shown);
    assert_eq!(held.canvas.port_focus(), None);
}

/// The status bar names the click that comes: "select", then "start a wire"; for an open wire, "take it up".
#[test]
fn the_hint_names_the_click_that_comes() {
    let drawn = drawing(STARTS, &ViewState::default());
    for click in CLICKS {
        let name = starts_of(&drawn)[0].1 + Vec2::new(15.0, 0.0);
        assert!(signature::terminal_by_name(&drawn, name).is_some() && port_at(&drawn, name, 6.0, &|_| true).is_none());
        for (what, at) in starts_of(&drawn).into_iter().chain([("the name of a terminal of the function", name)]) {
            let wires = if what == "the end of an open wire" { "take it up" } else { "start a wire" };
            let mut held = Held::new(&drawn, click);
            let said = if click == ClickTerminal::Wire { wires } else { "select" };
            let hint = held.hint_at(at, 0.5);
            assert!(hint.contains(&format!("click: {said}")), "{what}, {click:?}: {hint}");
            if click != ClickTerminal::Wire {
                held.tap(at, 1.0);
                let said = if click == ClickTerminal::SelectThenWire { wires } else { "select" };
                let hint = held.hint_at(at, 2.0);
                assert!(hint.contains(&format!("click: {said}")), "{what}, {click:?}, selected: {hint}");
            }
        }
    }
}
