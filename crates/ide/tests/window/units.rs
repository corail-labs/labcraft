//! The unit of `core.with_unit` and `core.unitless` (notation 2.7, #378; scenario 4, point 6 of acceptance-0.8.0.md): the
//! list of the units opens when the node is inserted, and on a double-click on its glyph; Enter writes the unit chosen
//! with `node.set_unit`, one step; Escape writes nothing. Each text expected is written by hand from commands.md 6.7
//! (`node.set_unit`) and spec A.1, which writes the unit by position after the value.

use super::*;

const MAIN: &str = "labcraft 1\n\nuse core\n\nfn main(raw: f64) -> (y: f64) {\n    gained = core.mul(raw, 2.0)\n    y = gained\n}\n";

/// The body of `main.lcf`, without its `layout`.
fn body(harness: &Harness<'_, State>) -> String {
    text_of(harness, "/p/main.lcf").split("\nlayout {").next().unwrap_or_default().to_owned()
}

fn says(harness: &Harness<'_, State>, text: &str) -> bool {
    harness.query_all_by_label_contains(text).next().is_some()
}

/// A press and a release, twice in one frame, as a quick double-click gives them.
fn double_click(harness: &mut Harness<'_, State>, at: egui::Pos2) {
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    harness.input_mut().events.extend([egui::Event::PointerMoved(at), button(true), button(false), button(true), button(false)]);
    steps(harness, 6);
}

/// `core.with_unit` inserted by quick insertion, on the empty canvas below `gained`: the list of its units is open.
fn inserted() -> Harness<'static, State> {
    let mut harness = harness(fake_with(&[("/p/main.lcf", MAIN)]));
    steps(&mut harness, 4);
    let (gained, _) = canvas_element(&harness, "gained, core.mul");
    click_at(&mut harness, gained + egui::vec2(0.0, 160.0), Modifiers::NONE);
    harness.key_press(Key::Space);
    steps(&mut harness, 3);
    type_then_enter(&mut harness, "with_unit");
    redrawn(&mut harness);
    harness
}

/// The session draws the file again, as the watcher of the app asks it to once a command wrote it.
fn redrawn(harness: &mut Harness<'_, State>) {
    harness.state().host.session.borrow_mut().files_changed();
    steps(harness, 10);
}

/// Scenario 4, point 6: `with_unit` inserted, `V` chosen, gives its unit in one step; the hole of its value stays (9.1).
#[test]
fn the_list_of_the_units_opens_when_a_with_unit_is_inserted() {
    let mut harness = inserted();
    let added = body(&harness);
    let line = added.lines().find(|line| line.contains("core.with_unit(")).map(str::to_owned).unwrap_or_else(|| panic!("{added}"));
    assert!(line.ends_with(" = core.with_unit()"), "{line}");
    let node = line.trim().split(" = ").next().unwrap_or_default().to_owned();
    assert!(says(&harness, &format!("The unit of {node}")), "the list is open");
    shot(&mut harness, "units_on_insertion");
    type_then_enter(&mut harness, "V");
    redrawn(&mut harness);
    shot(&mut harness, "units_chosen");
    assert_eq!(body(&harness), added.replace(&line, &format!("    {node} = core.with_unit(?, [V])")));
    assert!(!says(&harness, "The unit of"), "the list closed");
    // One step: undo gives the node without its unit back.
    undo(&mut harness);
    assert_eq!(body(&harness), added);
}

/// Escape closes the list and writes nothing: the node stays without its unit, a hole in its glyph (notation 2.7).
#[test]
fn escape_leaves_the_with_unit_inserted_without_a_unit() {
    let mut harness = inserted();
    let added = body(&harness);
    assert!(says(&harness, "The unit of"), "the list is open");
    harness.key_press(Key::Escape);
    steps(&mut harness, 4);
    assert!(!says(&harness, "The unit of"), "the list closed");
    assert_eq!(body(&harness), added);
}

/// A double-click on the glyph of a `core.with_unit` and of a `core.unitless` opens the list of the units; the one typed
/// replaces the unit in its place. A unit that is no unit is refused, and the file stays.
#[test]
fn a_double_click_on_the_glyph_changes_the_unit() {
    let main = "labcraft 1\n\nuse core\n\nfn main(raw: f64) -> (y: f64[mV], n: f64) {\n    m = core.unitless(raw, [V])\n    v = core.with_unit(raw, [V])\n    y = v\n    n = m\n}\n";
    let mut harness = harness(fake_with(&[("/p/main.lcf", main)]));
    steps(&mut harness, 4);
    let (on_v, _) = canvas_element(&harness, "v, core.with_unit");
    double_click(&mut harness, on_v);
    assert!(says(&harness, "The unit of v"), "the list is open");
    shot(&mut harness, "units_double_click");
    type_then_enter(&mut harness, "mV");
    let changed = main.replace("v = core.with_unit(raw, [V])", "v = core.with_unit(raw, [mV])");
    assert_eq!(body(&harness), changed);
    let (on_m, _) = canvas_element(&harness, "m, core.unitless");
    double_click(&mut harness, on_m);
    assert!(says(&harness, "The unit of m"), "the list is open");
    type_then_enter(&mut harness, "Vx");
    assert_eq!(body(&harness), changed, "no unit: nothing written");
    assert!(says(&harness, "unknown unit `Vx`"), "the message of check");
}
