//! The constants and the names of the canvas (#741; decisions of the owner, 2026-12-20), from the window to the file: a
//! constant on a `yield`, an `until`, a `next` and the initial value of a carry (notation 2.6), the list of the values of
//! a boolean of a call that writes its types, "Unit…" in the menu of a `core.with_unit`, and a value renamed from the
//! `Inspector` (ide.md 4). Each text expected is written by hand from commands.md 6.7 and spec 14: the line of the input
//! alone changes, and one undo gives the file back byte for byte.

use super::*;
use egui_kittest::kittest::NodeT as _;

/// Holes and constants on the four kinds of input, beside a node whose place on the screen the canvas says. The arm
/// `true` is the one shown.
const PARTS: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64, on: bool) -> (a: f64, b: f64, c: f64) {\n    a = match on {\n        true => yield 1.5\n        false => yield ?\n    }\n    b = loop carry s = 0.5 {\n        next s = 2.5\n        until ?\n    }\n    c = core.mul(x, 3.0)\n}\n";

fn path() -> &'static str {
    "/p/main.lcf"
}

fn on(text: &str) -> Harness<'static, State> {
    let mut harness = harness_with(fake_with(&[(path(), text)]), Prefs::default());
    harness.state().host.send("view.show_function", json!({ "function": "main" })).take().unwrap().unwrap();
    steps(&mut harness, 6);
    harness
}

/// The middle of the box that the input `name` draws, of the arm `arm`, on the screen; `by` is a node and its label.
fn box_of(harness: &Harness<'_, State>, name: &str, arm: &str, by: (&str, &str)) -> egui::Pos2 {
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let port = drawing.ports.iter().find(|port| port.input && port.name == name && port.arm == arm);
    let (x, y, width, height) = port.and_then(|port| port.constant).unwrap_or_else(|| panic!("no box on {name} {arm}"));
    screen_of(harness, by.0, by.1)(egui::pos2((x + width / 2) as f32, (y + height / 2) as f32) / 100.0)
}

fn double_click(harness: &mut Harness<'_, State>, at: egui::Pos2) {
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    harness.input_mut().events.extend([egui::Event::PointerMoved(at), button(true), button(false), button(true), button(false)]);
    steps(harness, 4);
}

/// What replaces the text of the field that has the keyboard, then Enter.
fn retype(harness: &mut Harness<'_, State>, text: &str) {
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    steps(harness, 1);
    type_then_enter(harness, text);
}

/// The line `from` of `text` becomes `to`; undo gives `text` back.
fn one_step(harness: &mut Harness<'_, State>, text: &str, from: &str, to: &str) {
    assert_eq!(text.matches(from).count(), 1, "{from}");
    assert_eq!(text_of(harness, path()), text.replace(from, to));
    undo(harness);
    assert_eq!(text_of(harness, path()), text);
}

const BY: (&str, &str) = ("c", "c, core.mul");

/// A double-click on the box opens the field, and Enter writes the constant there, in the arm of a `yield`.
#[test]
fn a_double_click_writes_a_constant_on_an_input_of_a_structure() {
    for (name, arm, typed, from, to) in [
        ("a", "true", "7.5", "true => yield 1.5", "true => yield 7.5"),
        ("b.s", "", "7.5", "carry s = 0.5", "carry s = 7.5"),
        ("b.next.s", "", "7.5", "next s = 2.5", "next s = 7.5"),
    ] {
        let mut harness = on(PARTS);
        let at = box_of(&harness, name, arm, BY);
        double_click(&mut harness, at);
        shot(&mut harness, &format!("constant-on-{name}-{arm}"));
        retype(&mut harness, typed);
        one_step(&mut harness, PARTS, from, to);
    }
}

/// "Constant…" of the menu: the field of the `yield` of the arm shown, and for an `until`, a boolean, the list of its
/// values.
#[test]
fn the_menu_writes_a_constant_on_an_input_of_a_structure() {
    let mut harness = on(PARTS);
    let at = box_of(&harness, "a", "true", BY);
    click_with(&mut harness, at, egui::PointerButton::Secondary, Modifiers::NONE);
    shot(&mut harness, "constant-menu-on-a-yield");
    menu_entry(&harness, "Constant…").click();
    steps(&mut harness, 4);
    retype(&mut harness, "7.5");
    one_step(&mut harness, PARTS, "true => yield 1.5", "true => yield 7.5");
    let mut harness = on(PARTS);
    let at = box_of(&harness, "b.until", "", BY);
    click_with(&mut harness, at, egui::PointerButton::Secondary, Modifiers::NONE);
    menu_entry(&harness, "Constant…").click();
    steps(&mut harness, 4);
    type_then_enter(&mut harness, "true");
    one_step(&mut harness, PARTS, "until ?", "until true");
}

/// A click on the box then Delete leaves a hole, in its arm, in one step; a `next` too, which the file never leaves out.
#[test]
fn delete_clears_the_constant_of_an_input_of_a_structure() {
    for (name, arm, from, to) in [
        ("a", "true", "true => yield 1.5", "true => yield ?"),
        ("b.s", "", "carry s = 0.5", "carry s = ?"),
        ("b.next.s", "", "next s = 2.5", "next s = ?"),
    ] {
        let mut harness = on(PARTS);
        let at = box_of(&harness, name, arm, BY);
        click_at(&mut harness, at, Modifiers::NONE);
        steps(&mut harness, 2);
        harness.key_press(Key::Delete);
        steps(&mut harness, 4);
        one_step(&mut harness, PARTS, from, to);
    }
}

/// The initial value of a `notifier.new<bool>()` is a boolean, which is picked in a list: its type is the one the call
/// writes, since no wire brings it.
#[test]
fn a_boolean_of_a_type_written_in_the_call_is_picked_in_the_list() {
    let text = "labcraft 1\n\nuse core\nuse notifier\n\nfn main(x: f64) -> (y: f64, n: notifier<bool>) {\n    n = notifier.new<bool>(?)\n    y = core.mul(x, 2.0)\n}\n";
    let mut harness = on(text);
    let at = box_of(&harness, "n.initial", "", ("y", "y, core.mul"));
    double_click(&mut harness, at);
    shot(&mut harness, "constant-of-a-written-type");
    assert!(harness.query_by_label("false").is_some(), "the list of the values of a boolean");
    type_then_enter(&mut harness, "true");
    one_step(&mut harness, text, "notifier.new<bool>(?)", "notifier.new<bool>(true)");
}

/// "Unit…" of the menu of a `core.with_unit` opens the list of the units, as a double-click on its glyph does.
#[test]
fn the_menu_of_a_with_unit_opens_the_list_of_the_units() {
    let text = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64[mV]) {\n    y = core.with_unit(x, [V])\n}\n";
    let mut harness = on(text);
    let (at, _) = canvas_element(&harness, "y, core.with_unit");
    click_with(&mut harness, at, egui::PointerButton::Secondary, Modifiers::NONE);
    assert!(harness.query_by_label("Type…").is_none(), "a unit is no type");
    menu_entry(&harness, "Unit…").click();
    steps(&mut harness, 4);
    type_then_enter(&mut harness, "mV");
    one_step(&mut harness, text, "(x, [V])", "(x, [mV])");
}

/// The text fields of the `Inspector` that hold `value`, on the screen.
fn name_field(harness: &Harness<'_, State>, value: &str) -> Option<egui::Rect> {
    let mut fields = harness.query_all_by_role(egui::accesskit::Role::TextInput);
    fields.find(|node| node.accesskit_node().value().as_deref() == Some(value)).map(|node| node.rect())
}

fn rename(harness: &mut Harness<'_, State>, from: &str, to: &str) {
    let field = name_field(harness, from).unwrap_or_else(|| panic!("no field holds `{from}`"));
    click_at(harness, field.center(), Modifiers::NONE);
    retype(harness, to);
}

const NAMES: &str = "labcraft 1\n\nuse core\nuse string\n\nfn main(x: f64, t: string) -> (y: f64, err: error) {\n    a = core.mul(x, 2.0)\n    n, err = string.to_f64(t)\n    y = core.add(a, n)\n}\n";

/// The only value of a node, renamed from the `Inspector`: the value and its readers in one step, and the node stays
/// selected, so that the field shows its new name. A name already taken is refused, and the file stays.
#[test]
fn the_inspector_renames_the_value_of_a_node() {
    let mut harness = on(NAMES);
    let (at, _) = canvas_element(&harness, "a, core.mul");
    click_at(&mut harness, at, Modifiers::NONE);
    steps(&mut harness, 2);
    rename(&mut harness, "a", "n");
    assert_eq!(text_of(&harness, path()), NAMES, "`n` is taken");
    rename(&mut harness, "a", "gained");
    shot(&mut harness, "inspector-rename");
    assert_eq!(selection(&harness).nodes, ["gained"]);
    assert!(name_field(&harness, "gained").is_some(), "the field shows the new name");
    let renamed = NAMES.replace("a = core.mul", "gained = core.mul").replace("core.add(a, n)", "core.add(gained, n)");
    assert_eq!(text_of(&harness, path()), renamed);
    undo(&mut harness);
    assert_eq!(text_of(&harness, path()), NAMES);
}

/// A node that gives two values has a field for each; that of an output of the function is not edited there.
#[test]
fn the_inspector_gives_a_field_to_each_value_and_none_to_an_output_of_the_function() {
    let mut harness = on(NAMES);
    let (at, _) = canvas_element(&harness, "n, string.to_f64");
    click_at(&mut harness, at, Modifiers::NONE);
    steps(&mut harness, 2);
    shot(&mut harness, "inspector-two-values");
    assert!(name_field(&harness, "err").is_none(), "an output of the function is not edited there");
    assert!(harness.query_all_by_label("err").count() >= 2, "but shown, under its output `err`");
    // Each row under the name of its output.
    assert!(harness.query_all_by_label("value").next().is_some(), "the row of `n`, the output `value`");
    rename(&mut harness, "n", "number");
    assert_eq!(selection(&harness).nodes, ["number"]);
    let renamed = NAMES.replace("n, err = ", "number, err = ").replace("core.add(a, n)", "core.add(a, number)");
    assert_eq!(text_of(&harness, path()), renamed);
    let (at, _) = canvas_element(&harness, "y, core.add");
    click_at(&mut harness, at, Modifiers::NONE);
    steps(&mut harness, 2);
    assert!(harness.query_all_by_label("core.add").next().is_some(), "the inspector shows `y`");
    assert!(name_field(&harness, "y").is_none());
}

/// A constant pasted where its name is taken (commands.md 6.7, `fragment.paste`): one whose name nobody chose takes the
/// next number of that name, `duration2`, one whose name was chosen a suffix, `limit2`, as N-14 numbers it.
#[test]
fn a_constant_pasted_takes_the_next_name_of_its_kind() {
    let text = "labcraft 1\n\nuse core\nuse time\n\nfn main(x: f64) -> (y: f64, z: f64, err: error) {\n    constant9 = 3.5\n    duration = 200 ms\n    limit = 2.5\n    err = time.wait(duration)\n    y = core.add(x, limit)\n    z = core.add(x, constant9)\n}\n";
    // `constant9` gives `constant10`, where a name chosen would give `constant9_2`.
    let cases = [("constant9 = 3.5", "constant10 = 3.5"), ("duration = 200 ms", "duration2 = 200 ms"), ("limit = 2.5", "limit2 = 2.5")];
    for (copied, pasted) in cases {
        let mut harness = on(text);
        let (at, _) = canvas_element(&harness, "y, core.add");
        click_at(&mut harness, at + egui::vec2(0.0, 160.0), Modifiers::NONE);
        steps(&mut harness, 3);
        harness.input_mut().events.push(egui::Event::Paste(format!("labcraft 1\n\nfn clipboard() -> () {{\n    {copied}\n}}\n")));
        steps(&mut harness, 6);
        let body = text_of(&harness, path());
        let body = body.split("\nlayout {").next().unwrap_or_default();
        assert!(body.contains(&format!("\n    {pasted}\n")), "{body}");
        assert_eq!(body.matches(copied).count(), 1, "{body}");
    }
}

/// A `collect` and a `last` take a constant as an `until` does (decision of the owner, 2026-12-20, #741): a double-click
/// on the hole of the `collect` writes it there, Delete on the box of the `last` leaves a hole.
#[test]
fn a_collect_and_a_last_take_a_constant() {
    let text = "labcraft 1\n\nuse array\nuse core\n\nfn main(v: [f64]) -> (n: i32, z: f64) {\n    w, l = for a in v {\n        collect ?\n        last 2.5\n    }\n    n = array.len(w)\n    z = core.add(l, l)\n}\n";
    let by = ("z", "z, core.add");
    let mut harness = on(text);
    let at = box_of(&harness, "w", "", by);
    double_click(&mut harness, at);
    retype(&mut harness, "7.5");
    one_step(&mut harness, text, "collect ?", "collect 7.5");
    let mut harness = on(text);
    let at = box_of(&harness, "l", "", by);
    click_at(&mut harness, at, Modifiers::NONE);
    steps(&mut harness, 2);
    harness.key_press(Key::Delete);
    steps(&mut harness, 4);
    one_step(&mut harness, text, "last 2.5", "last ?");
}

/// "Make an input of the function" on an input of a structure (notation 2.6, #831): the input is added and wired in one
/// step, the constant it held its default and the wire in its place, a `yield` in its arm, a `next` after its carry, a
/// `last` after its output, an `until` named `stop`. Each text expected is written by hand: the input added last in the
/// signature (commands.md, `signature.add`), its name where the constant or the hole was.
#[test]
fn the_menu_makes_an_input_of_a_structure_an_input_of_the_function() {
    let last = "labcraft 1\n\nuse array\nuse core\n\nfn main(v: [f64]) -> (n: i32, z: f64) {\n    w, l = for a in v {\n        collect ?\n        last 2.5\n    }\n    n = array.len(w)\n    z = core.add(l, l)\n}\n";
    let by_z = ("z", "z, core.add");
    let cases = [
        (PARTS, "b.s", "", BY, ("on: bool)", "on: bool, s2: f64 = 0.5)"), ("carry s = 0.5", "carry s = s2")),
        (PARTS, "b.until", "", BY, ("on: bool)", "on: bool, stop: bool)"), ("until ?", "until stop")),
        (PARTS, "a", "true", BY, ("on: bool)", "on: bool, a2: f64 = 1.5)"), ("true => yield 1.5", "true => yield a2")),
        (PARTS, "b.next.s", "", BY, ("on: bool)", "on: bool, s2: f64 = 2.5)"), ("next s = 2.5", "next s = s2")),
        (last, "l", "", by_z, ("v: [f64])", "v: [f64], l2: f64 = 2.5)"), ("last 2.5", "last l2")),
    ];
    for (text, name, arm, by, (signature, signed), (body, wired)) in cases {
        let mut harness = on(text);
        let at = box_of(&harness, name, arm, by);
        click_with(&mut harness, at, egui::PointerButton::Secondary, Modifiers::NONE);
        shot(&mut harness, &format!("make-an-input-of-{name}-{arm}"));
        menu_entry(&harness, "Make an input of the function").click();
        steps(&mut harness, 6);
        assert_eq!(text.matches(signature).count(), 1, "{name}");
        assert_eq!(text.matches(body).count(), 1, "{name}");
        let made = text.replace(signature, signed).replace(body, wired);
        assert_eq!(text_of(&harness, path()), made, "{name}");
        undo(&mut harness);
        assert_eq!(text_of(&harness, path()), text, "{name}");
    }
}
