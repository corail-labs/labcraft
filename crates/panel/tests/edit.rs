//! The gestures of the panel outside a run (ide.md 3), driven by `egui_kittest`: what each gives back as intents. The
//! host is played by the test: it takes a selection at once, and changes no place.

mod common;

use egui::{DragAndDrop, Event, Key, Modifiers, PointerButton, Pos2, Rect, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{By, Queryable};
use labcraft_diagram::DraggedElement;
use labcraft_panel::{Element, Intent, Panel, Theme};

use common::{context, element};

struct Editing {
    panel: Panel,
    elements: Vec<Element>,
    selected: Vec<String>,
    intents: Vec<Intent>,
    /// Where the diagram of `f` is, beside the panel.
    diagram: Option<Rect>,
}

/// `a` at (0, 0) and `b` at (160, 0), two `numeric` of 144 by 48, on a ground with room under them.
fn editing(selected: &[&str]) -> Harness<'static, Editing> {
    let elements = vec![element("a", "numeric", true, (0, 0), None), element("b", "numeric", false, (160, 0), None)];
    let selected = selected.iter().map(|name| (*name).to_owned()).collect();
    let state = Editing { panel: Panel::default(), elements, selected, intents: Vec::new(), diagram: None };
    let mut harness = Harness::builder().with_size(vec2(480.0, 240.0)).with_context(context()).with_pixels_per_point(1.0).build_ui_state(
        |ui, state: &mut Editing| {
            let (intents, _) =
                state.panel.edit(ui, &state.elements, Theme::Light, &state.selected, state.diagram.map(|area| ("f", area)), |_, _| false);
            for intent in intents {
                if let Intent::Select(names) = &intent {
                    state.selected.clone_from(names);
                }
                state.intents.push(intent);
            }
        },
        state,
    );
    harness.run_steps(2);
    harness
}

fn rect(harness: &Harness<'_, Editing>, label: &str) -> Rect {
    let label = label.to_owned();
    harness.get(By::new().predicate(move |node| node.label().as_deref() == Some(label.as_str()))).rect()
}

/// The intents other than a selection, since the last call.
fn changes(harness: &mut Harness<'_, Editing>) -> Vec<Intent> {
    std::mem::take(&mut harness.state_mut().intents).into_iter().filter(|intent| !matches!(intent, Intent::Select(_))).collect()
}

fn press(harness: &mut Harness<'_, Editing>, at: Pos2, pressed: bool, modifiers: Modifiers) {
    harness.hover_at(at);
    harness.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers });
    harness.run_steps(1);
}

/// A click, with `modifiers` held, which the system says by an event before it.
fn click(harness: &mut Harness<'_, Editing>, at: Pos2, modifiers: Modifiers) {
    harness.event(Event::ModifiersChanged(modifiers));
    harness.event(Event::PointerMoved(at));
    harness.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: true, modifiers });
    harness.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: false, modifiers });
    harness.run_steps(2);
    harness.event(Event::ModifiersChanged(Modifiers::NONE));
    harness.run_steps(1);
}

/// A press, a drag to `to` in four moves; released unless `hold`.
fn drag(harness: &mut Harness<'_, Editing>, from: Pos2, to: Pos2, hold: bool) {
    press(harness, from, true, Modifiers::NONE);
    for step in 1..=4 {
        harness.hover_at(from + (to - from) * (step as f32 / 4.0));
        harness.run_steps(1);
    }
    if !hold {
        press(harness, to, false, Modifiers::NONE);
        harness.run_steps(1);
    }
}

/// The handle of the corner of the element selected alone resizes it on the grid; worked out by hand: 144 + 21 = 165,
/// nearest 168; 48 + 13 = 61, nearest 64.
#[test]
fn the_handle_of_the_corner_resizes_on_the_grid() {
    let mut harness = editing(&["a"]);
    let corner = rect(&harness, "a").max;
    drag(&mut harness, corner, corner + vec2(21.0, 13.0), false);
    assert_eq!(changes(&mut harness), vec![Intent::Resize { element: "a".to_owned(), size: (168, 64) }]);
}

/// A drag on the ground selects what its rectangle touches, and moves nothing.
#[test]
fn a_rectangle_selects_what_it_touches() {
    let mut harness = editing(&[]);
    let (a, b) = (rect(&harness, "a"), rect(&harness, "b"));
    drag(&mut harness, a.left_bottom() + vec2(8.0, 40.0), b.center(), false);
    assert_eq!(harness.state().selected, vec!["a".to_owned(), "b".to_owned()]);
    assert_eq!(changes(&mut harness), vec![]);
}

/// A click selects one element; Shift adds another, and takes it away again.
#[test]
fn shift_adds_to_the_selection_and_takes_away() {
    let mut harness = editing(&[]);
    let (a, b) = (rect(&harness, "a").center(), rect(&harness, "b").center());
    click(&mut harness, a, Modifiers::NONE);
    assert_eq!(harness.state().selected, vec!["a".to_owned()]);
    click(&mut harness, b, Modifiers::SHIFT);
    assert_eq!(harness.state().selected, vec!["a".to_owned(), "b".to_owned()]);
    click(&mut harness, a, Modifiers::SHIFT);
    assert_eq!(harness.state().selected, vec!["b".to_owned()]);
}

/// Ctrl and an arrow move the selection by 8; presses closer than a second make one move, asked after the pause (a step
/// of the harness is a quarter of a second).
#[test]
fn the_keys_of_a_move_make_one_move_after_a_pause() {
    let mut harness = editing(&[]);
    let a = rect(&harness, "a").center();
    click(&mut harness, a, Modifiers::NONE);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::ArrowRight);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::ArrowRight);
    harness.run_steps(1);
    assert_eq!(changes(&mut harness), vec![], "nothing asked during the run of the keys");
    harness.run_steps(6);
    assert_eq!(changes(&mut harness), vec![Intent::Move { elements: vec!["a".to_owned()], by: (16, 0) }]);
}

/// Escape during a drag drops it: nothing is asked, and the selection stays.
#[test]
fn escape_drops_a_drag() {
    let mut harness = editing(&["a"]);
    let a = rect(&harness, "a").center();
    drag(&mut harness, a, a + vec2(80.0, 64.0), true);
    harness.key_press(Key::Escape);
    harness.run_steps(1);
    press(&mut harness, a + vec2(80.0, 64.0), false, Modifiers::NONE);
    harness.run_steps(1);
    assert_eq!(changes(&mut harness), vec![]);
    assert_eq!(harness.state().selected, vec!["a".to_owned()]);
}

/// A drag moves the selection, the element grabbed on the grid; worked out by hand: 0 + 83 = 83, nearest 80; 0 + 61,
/// nearest 64.
#[test]
fn a_drag_moves_the_element_on_the_grid() {
    let mut harness = editing(&[]);
    let a = rect(&harness, "a").center();
    drag(&mut harness, a, a + vec2(83.0, 61.0), false);
    assert_eq!(changes(&mut harness), vec![Intent::Move { elements: vec!["a".to_owned()], by: (80, 64) }]);
    assert_eq!(harness.state().selected, vec!["a".to_owned()]);
}

/// With the diagram beside the panel, over the right 160 of the window (#575): the drag carries the element grabbed, also when
/// it is not the first of the selection. Released over the diagram, it moves nothing; on the panel, it moves as it does alone.
#[test]
fn a_drag_over_the_diagram_names_the_element_grabbed_and_moves_nothing() {
    let mut harness = editing(&["a", "b"]);
    harness.state_mut().diagram = Some(Rect::from_min_max(egui::pos2(320.0, 0.0), egui::pos2(480.0, 240.0)));
    let (b, over) = (rect(&harness, "b"), egui::pos2(400.0, 120.0));
    drag(&mut harness, b.center(), over, true);
    let carried = DragAndDrop::payload::<DraggedElement>(&harness.ctx);
    assert_eq!(carried.as_deref(), Some(&DraggedElement { function: "f".to_owned(), element: "b".to_owned() }));
    assert_eq!(rect(&harness, "b"), b, "it is shown where it was");
    press(&mut harness, over, false, Modifiers::NONE);
    harness.run_steps(1);
    assert_eq!(changes(&mut harness), vec![]);
    assert!(!DragAndDrop::has_any_payload(&harness.ctx));

    drag(&mut harness, b.center(), b.center() + vec2(0.0, 80.0), false);
    assert_eq!(changes(&mut harness), vec![Intent::Move { elements: vec!["b".to_owned(), "a".to_owned()], by: (0, 80) }]);
}

/// Escape drops a drag that the diagram beside the panel could take too.
#[test]
fn escape_drops_a_drag_beside_the_diagram() {
    let mut harness = editing(&["a"]);
    harness.state_mut().diagram = Some(Rect::from_min_max(egui::pos2(320.0, 0.0), egui::pos2(480.0, 240.0)));
    let a = rect(&harness, "a").center();
    drag(&mut harness, a, a + vec2(80.0, 64.0), true);
    harness.key_press(Key::Escape);
    harness.run_steps(1);
    assert!(!DragAndDrop::has_any_payload(&harness.ctx));
    press(&mut harness, a + vec2(80.0, 64.0), false, Modifiers::NONE);
    harness.run_steps(1);
    assert_eq!(changes(&mut harness), vec![]);
    assert_eq!(harness.state().selected, vec!["a".to_owned()]);
}
