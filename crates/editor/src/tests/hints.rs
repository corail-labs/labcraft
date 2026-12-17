//! The hint of the status bar (#357; notation 2.6, ide.md 2). What is expected is read from the table of gestures of
//! notation 2.6, not from the program: on a wire, a drag moves its segment, Alt and a drag starts a branch, a click
//! selects it, Shift or Ctrl with a click adds it; "drag on a wire" on `branch` swaps the first two; Shift+Alt can be the
//! modifier; a modifier held keeps its rows; the setting `view.gesture_hints` off leaves no hint.

use super::*;

use crate::hints::{ALT, CTRL};

/// The hint of a wire, the keys as the platform says them.
fn plain() -> String {
    format!("drag: move a segment · {ALT}+drag: branch · click: select · Shift+click: add · {CTRL}+click: add")
}

/// A point on the first wire of `CHAIN`, off every node and terminal.
fn on_the_wire(drawn: &Drawing) -> Pos2 {
    let (path, _) = path_of(drawn, "a");
    let ((sx, sy), (rx, _)) = (path[0], path[1]);
    units_of((sx + (rx - sx) / 2 + 300, sy + 200))
}

/// The hint after a frame with the pointer at `at` and `held` down, the host showing `shown`.
fn hint_at(ctx: &egui::Context, canvas: &mut Canvas, at: Pos2, time: f64, held: egui::Modifiers, shown: &Shown) -> Option<String> {
    let mut raw = input(time);
    raw.events = vec![egui::Event::ModifiersChanged(held), egui::Event::PointerMoved(at)];
    run_frame(ctx, canvas, raw, shown);
    canvas.hint().map(str::to_owned)
}

fn shown_hints() -> Shown {
    Shown { gesture_hints: true, ..Shown::default() }
}

fn wire_canvas() -> (egui::Context, Canvas, Pos2) {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = drawing(CHAIN, &ViewState::default());
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &shown_hints());
    let at = on_the_wire(&drawn);
    (ctx, canvas, at)
}

#[test]
fn a_wire_hovered_gives_its_hint_and_empty_canvas_gives_none() {
    let (ctx, mut canvas, at) = wire_canvas();
    let shown = shown_hints();
    assert_eq!(hint_at(&ctx, &mut canvas, at, 0.1, egui::Modifiers::NONE, &shown).as_deref(), Some(plain().as_str()));
    let away = Pos2::new(1.0, 1.0);
    assert_eq!(hint_at(&ctx, &mut canvas, away, 0.2, egui::Modifiers::NONE, &shown), None);
}

#[test]
fn alt_held_over_a_wire_leaves_only_the_alt_rows() {
    let (ctx, mut canvas, at) = wire_canvas();
    let shown = shown_hints();
    assert_eq!(hint_at(&ctx, &mut canvas, at, 0.1, egui::Modifiers::ALT, &shown).as_deref(), Some(format!("{ALT}+drag: branch").as_str()));
}

#[test]
fn the_modifier_set_to_shift_alt_is_said_so_and_a_swapped_drag_follows() {
    let (ctx, mut canvas, at) = wire_canvas();
    let shifted = Shown { route_with_shift_alt: true, ..shown_hints() };
    let said = hint_at(&ctx, &mut canvas, at, 0.1, egui::Modifiers::NONE, &shifted);
    assert_eq!(said.as_deref(), Some(plain().replace(&format!("{ALT}+drag"), &format!("Shift+{ALT}+drag")).as_str()));
    let both = egui::Modifiers::ALT | egui::Modifiers::SHIFT;
    assert_eq!(hint_at(&ctx, &mut canvas, at, 0.2, both, &shifted).as_deref(), Some(format!("Shift+{ALT}+drag: branch").as_str()));
    let branch = Shown { branch_on_drag: true, ..shown_hints() };
    let swapped = format!("{ALT}+drag: move a segment · drag: branch · click: select · Shift+click: add · {CTRL}+click: add");
    assert_eq!(hint_at(&ctx, &mut canvas, at, 0.3, egui::Modifiers::NONE, &branch).as_deref(), Some(swapped.as_str()));
}

#[test]
fn the_setting_off_leaves_no_hint() {
    let (ctx, mut canvas, at) = wire_canvas();
    assert!(hint_at(&ctx, &mut canvas, at, 0.1, egui::Modifiers::NONE, &shown_hints()).is_some());
    let off = Shown::default();
    assert_eq!(hint_at(&ctx, &mut canvas, at, 0.2, egui::Modifiers::NONE, &off), None);
}

/// Notation 2.6: a drag on an input draws a wire, Ctrl+drag takes the end of the wire of a wired terminal, a click
/// selects; the row of Ctrl is there for a wired input only (`y.a` is fed by `a`, `y.b` holds a constant), and Alt, with
/// no block, names nothing.
#[test]
fn a_terminal_says_only_the_rows_that_hold_for_it() {
    let (ctx, mut canvas, _) = wire_canvas();
    let shown = shown_hints();
    let drawn = canvas.drawing().cloned().unwrap();
    let at_of = |name: &str| {
        let port = drawn.ports.iter().find(|port| port.name == name).unwrap();
        units_of((port.x, port.y))
    };
    let wired = at_of("y.a");
    let said = format!("drag: wire · {CTRL}+drag: move the end of its wire · click: start a wire");
    assert_eq!(hint_at(&ctx, &mut canvas, wired, 0.1, egui::Modifiers::NONE, &shown).as_deref(), Some(said.as_str()));
    assert_eq!(hint_at(&ctx, &mut canvas, wired, 0.2, egui::Modifiers::ALT, &shown), None);
    let free = at_of("y.b");
    let said = hint_at(&ctx, &mut canvas, free, 0.3, egui::Modifiers::NONE, &shown);
    assert!(said.is_some_and(|said| !said.contains("move the end")));
}

/// The canvas branches with Shift+Alt as it does with Alt unless the setting asks for both: the hint says so.
#[test]
fn shift_alt_held_over_a_wire_says_the_branch() {
    let (ctx, mut canvas, at) = wire_canvas();
    let both = egui::Modifiers::ALT | egui::Modifiers::SHIFT;
    let said = hint_at(&ctx, &mut canvas, at, 0.1, both, &shown_hints());
    assert_eq!(said.as_deref(), Some(format!("{ALT}+drag: branch").as_str()));
}
