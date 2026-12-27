//! A node added from the context menu of a terminal or of a wire (notation 2.6, "The context menus", #937): what the list
//! holds, which is what Space holds there, and the file after a choice, which one undo gives back byte for byte. Each text is
//! written by hand from commands.md 6.7 and 9.2 and spec 5.2; a place is worked out from the click, on the grid of 8.

use super::*;
use super::{canvas_menus, constants, dialogs, structures::redrawn};

/// `a` feeds `b`, and `c`, whose value goes nowhere else, is beside them.
const THREE: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64, on: bool) -> (y: f64, z: bool) {\n    a = core.add(x, 1.0)\n    y = core.mul(a, 2.0)\n    z = core.not(on)\n}\n\nlayout {\n    node a at (96, 40)\n    node y at (320, 40)\n    node z at (320, 200)\n}\n";
const FILE: &str = "/p/main.lcf";

fn on_three() -> Harness<'static, State> {
    let mut harness = harness(fake_with(&[(FILE, THREE)]));
    steps(&mut harness, 6);
    harness
}

fn drawn(harness: &Harness<'_, State>) -> std::sync::Arc<labcraft_diagram::Drawing> {
    harness.state().host.session.borrow().view().main.drawing.clone().unwrap()
}

/// The terminal that a command names `name`, in units of the drawing.
fn terminal(harness: &Harness<'_, State>, name: &str, input: bool) -> egui::Pos2 {
    let drawing = drawn(harness);
    let port = drawing.ports.iter().find(|port| port.input == input && port.name == name).unwrap_or_else(|| panic!("no `{name}`"));
    egui::pos2(port.x as f32, port.y as f32) / 100.0
}

/// A point of the wire of `a`, in units of the drawing: on its last segment, across, 40 before `y`.
fn on_the_wire(harness: &Harness<'_, State>) -> egui::Pos2 {
    terminal(harness, "y.a", true) - egui::vec2(40.0, 0.0)
}

/// A point of the drawing, in units of the frame of the function.
fn framed(harness: &Harness<'_, State>, at: egui::Pos2) -> egui::Pos2 {
    let (x, y) = drawn(harness).bodies[0].origin;
    at - egui::vec2(x as f32, y as f32) / 100.0
}

/// Right-clicks `at`, in units of the drawing, and chooses `entry`.
fn choose(harness: &mut Harness<'_, State>, at: egui::Pos2, entry: &str) {
    let at = screen_of(harness, "a", "a, core.add")(at);
    right_click(harness, at);
    canvas_menus::choose(harness, entry);
}

/// The functions that the list open shows, in its order.
fn rows(harness: &Harness<'_, State>) -> Vec<String> {
    let row = |label: &String| label.starts_with("core.") || label.starts_with("string.");
    let labels = harness.query_all_by_role(egui::accesskit::Role::Button).filter_map(|node| {
        use egui_kittest::kittest::NodeT as _;
        node.accesskit_node().label()
    });
    labels.filter(row).collect()
}

/// The body of the file, without its `layout`.
fn body(harness: &Harness<'_, State>) -> String {
    dialogs::body_of(&text_of(harness, FILE)).to_owned()
}

/// The `at` that `layout` gives the node `name`.
fn place(harness: &Harness<'_, State>, name: &str) -> (i64, i64) {
    let text = text_of(harness, FILE);
    let start = format!("    node {name} at (");
    let line = text.lines().find_map(|line| line.strip_prefix(&start)).unwrap_or_else(|| panic!("`{name}` is not fixed:\n{text}"));
    let (x, y) = line.trim_end_matches(')').split_once(", ").unwrap();
    (x.parse().unwrap(), y.parse().unwrap())
}

fn on_grid(at: egui::Pos2) -> (i64, i64) {
    let snap = |value: f32| ((value / 8.0).round() * 8.0) as i64;
    (snap(at.x), snap(at.y))
}

fn undone(harness: &mut Harness<'_, State>) {
    undo(harness);
    assert_eq!(text_of(harness, FILE), THREE, "one step");
    redrawn(harness);
}

fn space(harness: &mut Harness<'_, State>) {
    harness.key_press(Key::Space);
    steps(harness, 4);
}

/// From an output, what takes its value; from an input, what gives it one, in place of what it holds; from an input and an
/// output of the function too. The list is that of Space on the terminal, and the node falls where Space puts it: 48 to the
/// right of an output, 144 to the left of an input.
#[test]
fn a_node_from_a_terminal() {
    let mut harness = on_three();
    let a = terminal(&harness, "a", false);
    choose(&mut harness, a, "Add a node…");
    let from_the_menu = rows(&harness);
    assert!(from_the_menu.iter().any(|row| row == "core.abs") && !from_the_menu.iter().any(|row| row == "core.not"), "{from_the_menu:?}");
    shot(&mut harness, "add-a-node-list");
    // Escape writes nothing and gives the keyboard back to the canvas, where Space opens the same list.
    harness.key_press(Key::Escape);
    steps(&mut harness, 4);
    assert!(rows(&harness).is_empty());
    space(&mut harness);
    assert_eq!(rows(&harness), from_the_menu, "the list of Space");
    harness.key_press(Key::Escape);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, FILE), THREE);

    choose(&mut harness, a, "Add a node…");
    type_then_enter(&mut harness, "abs");
    assert!(body(&harness).contains("    abs = core.abs(a)\n"), "{}", body(&harness));
    assert_eq!(place(&harness, "abs"), on_grid(framed(&harness, terminal(&harness, "a", false)) + egui::vec2(48.0, 0.0)));
    undone(&mut harness);

    for (input, before, after) in
        [("y.b", "core.mul(a, 2.0)", "core.mul(a, neg)"), ("y.a", "core.mul(a, 2.0)", "core.mul(neg, 2.0)"), ("z.a", "core.not(on)", "core.not(not)")]
    {
        let at = terminal(&harness, input, true);
        choose(&mut harness, at, "Add a node…");
        let listed = rows(&harness);
        // `core.gt` gives a boolean.
        let boolean = input == "z.a";
        assert_eq!((listed.iter().any(|row| row == "core.not"), listed.iter().any(|row| row == "core.gt")), (true, boolean), "{listed:?}");
        type_then_enter(&mut harness, if boolean { "core.not" } else { "neg" });
        let written = body(&harness);
        assert!(written.contains(after) && !written.contains(before), "{input}: {written}");
        let name = if boolean { "not" } else { "neg" };
        assert_eq!(place(&harness, name), on_grid(framed(&harness, at) - egui::vec2(144.0, 0.0)), "{input}");
        undone(&mut harness);
    }
}

/// From an input of the function, and back from an output of it.
#[test]
fn a_node_from_a_terminal_of_the_function() {
    let mut harness = on_three();
    let x = terminal(&harness, "x", false);
    choose(&mut harness, x, "Add a node…");
    type_then_enter(&mut harness, "abs");
    assert!(body(&harness).contains("    abs = core.abs(x)\n"), "{}", body(&harness));
    undone(&mut harness);

    let y = terminal(&harness, "output y", true);
    choose(&mut harness, y, "Add a node…");
    assert!(rows(&harness).iter().any(|row| row == "core.abs"));
    type_then_enter(&mut harness, "abs");
    let written = body(&harness);
    assert!(written.contains(" = core.abs()\n") && written.contains(" = core.mul(a, 2.0)\n"), "{written}");
    undone(&mut harness);
}

/// Into a wire, what takes its value and gives one back, its middle where the click was; the list is that of Space on the
/// wire.
#[test]
fn a_node_into_a_wire() {
    let mut harness = on_three();
    let at = on_the_wire(&harness);
    choose(&mut harness, at, "Insert a node…");
    let from_the_menu = rows(&harness);
    // `core.gt` takes the number, and gives a boolean.
    assert!(from_the_menu.iter().any(|row| row == "core.neg") && !from_the_menu.iter().any(|row| row == "core.gt"), "{from_the_menu:?}");
    harness.key_press(Key::Escape);
    steps(&mut harness, 4);
    space(&mut harness);
    assert_eq!(rows(&harness), from_the_menu, "the list of Space");
    harness.key_press(Key::Escape);
    steps(&mut harness, 4);

    let clicked = framed(&harness, at);
    choose(&mut harness, at, "Insert a node…");
    type_then_enter(&mut harness, "neg");
    let written = body(&harness);
    assert!(written.contains("    neg = core.neg(a)\n") && written.contains("    y = core.mul(neg, 2.0)\n"), "{written}");
    redrawn(&mut harness);
    let drawing = drawn(&harness);
    let neg = drawing.placed.iter().find(|placed| placed.name == "neg").unwrap();
    let middle = egui::pos2((neg.x + neg.width / 2) as f32, (neg.y + neg.height / 2) as f32) / 100.0;
    let off = framed(&harness, middle) - clicked;
    assert!(off.x.abs() <= 4.0 && off.y.abs() <= 4.0, "within half a step of the grid: {off:?}");
    let (x, y) = place(&harness, "neg");
    assert_eq!((x % 8, y % 8), (0, 0));
    shot(&mut harness, "insert-a-node");
    undone(&mut harness);
}

/// A wire inside a loop, from the notch of a value from outside: the node goes into it, or on a branch of it, in the loop.
#[test]
fn a_node_on_a_wire_inside_a_loop() {
    let text = "labcraft 1\n\nuse core\n\nfn main(xs: [f64], k: f64) -> (y: f64) {\n    y = for x in xs {\n        a = core.add(x, k)\n        last a\n    }\n}\n";
    for (entry, line) in [("Insert a node…", "        neg = core.neg(k)\n"), ("Branch to a new node…", "        neg = core.neg(k)\n")] {
        let mut harness = harness(fake_with(&[(FILE, text)]));
        steps(&mut harness, 6);
        let drawing = drawn(&harness);
        let wire = drawing.groups.iter().filter_map(|group| group.wire.as_ref()).find(|wire| wire.entries == [Some("k -> a.b".to_owned())]).unwrap();
        // The middle of its last segment.
        let [.., from, to] = wire.readers[0].1.as_slice() else { panic!("no segment") };
        let at = egui::pos2((from.0 + to.0) as f32, (from.1 + to.1) as f32) / 200.0;
        choose(&mut harness, at, entry);
        type_then_enter(&mut harness, "neg");
        let written = body(&harness);
        let read = if entry.starts_with("Insert") { "core.add(x, neg)" } else { "core.add(x, k)" };
        assert!(written.contains(line) && written.contains(read), "{entry}: {written}");
    }
}

/// On a branch, everything that takes the value; the branch starts where the click was, on the grid of 8, and the node falls
/// 48 to the right of the click and 48 under it. The other reader keeps its wire.
#[test]
fn a_node_on_a_branch() {
    let mut harness = on_three();
    let at = on_the_wire(&harness);
    choose(&mut harness, at, "Branch to a new node…");
    let listed = rows(&harness);
    assert!(listed.iter().any(|row| row == "core.gt") && !listed.iter().any(|row| row == "core.not"), "{listed:?}");
    type_then_enter(&mut harness, "abs");
    let written = body(&harness);
    assert!(written.contains("    abs = core.abs(a)\n") && written.contains("    y = core.mul(a, 2.0)\n"), "{written}");
    let clicked = framed(&harness, at);
    assert_eq!(place(&harness, "abs"), on_grid(clicked + egui::vec2(48.0, 48.0)));
    let text = text_of(&harness, FILE);
    let junction = (on_grid(clicked).0, clicked.y.round() as i64);
    let route = format!("    wire a -> abs via ({}, {})\n", junction.0, junction.1);
    assert!(text.contains(&route), "no `{route}` in {text}");
    redrawn(&mut harness);
    shot(&mut harness, "branch-to-a-node");
    undone(&mut harness);
}

/// The menus as a person sees them, for the pull request.
#[test]
fn the_entries_come_first() {
    let themes: &[&str] = if std::env::var_os("LABCRAFT_IDE_SHOT").is_some() { &["light", "dark"] } else { &["light"] };
    for theme in themes {
        let mut harness = harness_with(fake_with(&[(FILE, THREE)]), prefs_with("appearance.theme", json!(theme)));
        steps(&mut harness, 6);
        for (at, name, entries) in [
            (terminal(&harness, "a", false), "terminal", &["Add a node…", "Start a wire"][..]),
            (on_the_wire(&harness), "wire", &["Insert a node…", "Branch to a new node…", "Arrange this wire"]),
        ] {
            let at = screen_of(&harness, "a", "a, core.add")(at);
            right_click(&mut harness, at);
            let tops: Vec<f32> = entries.iter().map(|entry| menu_entry(&harness, entry).rect().min.y).collect();
            assert!(tops.is_sorted(), "{name}: {tops:?}");
            shot(&mut harness, &format!("menu-{name}-{theme}"));
            harness.key_press(Key::Escape);
            steps(&mut harness, 3);
        }
    }
}

/// Escape in the list gives the keyboard back to the canvas, whose Ctrl+A selects the nodes: from a terminal, from a wire, and
/// when a value half typed in its box was written by the right-click.
#[test]
fn escape_gives_the_keyboard_back_to_the_canvas() {
    for (typed, entry) in
        [(false, "Add a node…"), (false, "Insert a node…"), (false, "Branch to a new node…"), (true, "Add a node…"), (true, "Insert a node…")]
    {
        let mut harness = on_three();
        if typed {
            let port = terminal(&harness, "y.b", true);
            let drawing = drawn(&harness);
            let found = drawing.ports.iter().find(|port| port.name == "y.b").unwrap();
            let (x, y, width, height) = found.constant.unwrap();
            assert!(port.x > x as f32 / 100.0, "the box is before its terminal");
            let middle = egui::pos2((x + width / 2) as f32, (y + height / 2) as f32) / 100.0;
            let on_the_box = screen_of(&harness, "a", "a, core.add")(middle);
            constants::double_click(&mut harness, on_the_box);
            harness.event(egui::Event::Text("3.5".to_owned()));
            steps(&mut harness, 2);
        }
        let at = if entry.starts_with("Add") { terminal(&harness, "a", false) } else { on_the_wire(&harness) };
        choose(&mut harness, at, entry);
        assert!(!rows(&harness).is_empty(), "{typed} {entry}: the list is open");
        assert_eq!(body(&harness).contains("core.mul(a, 3.5)"), typed, "{typed} {entry}");
        harness.key_press(Key::Escape);
        steps(&mut harness, 4);
        assert!(rows(&harness).is_empty(), "{typed} {entry}: the list is closed");
        harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
        steps(&mut harness, 3);
        assert_eq!(selection(&harness).nodes, ["a", "y", "z"], "{typed} {entry}");
    }
}

/// A branch to a node that falls in a loop is one step that the session takes, whatever `k` already gives the loop: nothing, a
/// value read inside, or the start of its carry.
#[test]
fn a_node_on_a_branch_that_enters_a_loop() {
    for (carry, line, routed) in [("", "t = core.abs(x)", true), ("", "t = core.mul(x, k)", false), (", carry acc = k", "t = core.abs(x)", false)] {
        let text = format!(
            "labcraft 1\n\nuse core\n\nfn main(k: f64, xs: [f64]) -> (z: f64) {{\n    #all: _ = for x in xs{carry} {{\n        {line}\n    }}\n    z = core.abs(k)\n}}\n\nlayout {{\n    node #all at (240, 80)\n    node z at (600, 40)\n}}\n"
        );
        let mut harness = harness(fake_with(&[(FILE, &text)]));
        steps(&mut harness, 6);
        let drawing = drawn(&harness);
        let (left, top, width, height) = drawing.bodies[1].frame;
        let inside =
            egui::Rect::from_min_size(egui::pos2(left as f32, top as f32) / 100.0, egui::vec2(width as f32, height as f32) / 100.0).shrink(4.0);
        let wire = drawing.groups.iter().filter_map(|group| group.wire.as_ref()).find(|wire| wire.value == "k" && wire.starts).unwrap();
        let point = |(x, y): (i64, i64)| egui::pos2(x as f32, y as f32) / 100.0;
        let points = wire.readers.iter().flat_map(|(_, path)| path.windows(2)).flat_map(|pair| {
            let (a, b) = (point(pair[0]), point(pair[1]));
            (1..20).map(move |step| a + (b - a) * step as f32 / 20.0)
        });
        let at = points.into_iter().find(|&at| inside.contains(at + egui::Vec2::splat(48.0))).unwrap_or_else(|| panic!("no point: {text}"));
        let at = screen_of(&harness, "z", "z, core.abs")(at);
        right_click(&mut harness, at);
        canvas_menus::choose(&mut harness, "Branch to a new node…");
        type_then_enter(&mut harness, "neg");
        let after = text_of(&harness, FILE);
        assert!(after.contains("        neg = core.neg(k)\n"), "in the loop: {after}");
        assert_eq!(after.contains("wire k -> #all via"), routed, "{after}");
    }
}

/// A wire read only by a second name (`m = a`) has both entries, and Space on a wire that no node goes into says so.
#[test]
fn a_wire_with_a_second_name_and_one_that_takes_no_node() {
    let text = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (z: f64) {\n    a = core.abs(x)\n    m = a\n    z = core.add(m, 1.0)\n}\n";
    for (entry, read) in [("Insert a node…", "core.add(neg, 1.0)"), ("Branch to a new node…", "core.add(m, 1.0)")] {
        let mut harness = harness(fake_with(&[(FILE, text)]));
        steps(&mut harness, 6);
        let at = (terminal(&harness, "a", false) + terminal(&harness, "z.a", true).to_vec2()) / 2.0;
        let at = screen_of(&harness, "a", "a, core.abs")(at);
        right_click(&mut harness, at);
        canvas_menus::choose(&mut harness, entry);
        type_then_enter(&mut harness, "neg");
        let written = body(&harness);
        assert!(written.contains("neg = core.neg(") && written.contains(read), "{entry}: {written}");
    }

    let carried = "labcraft 1\n\nuse core\n\nfn main(xs: [f64]) -> (y: f64) {\n    y = for x in xs, carry acc = 0.0 {\n        s = core.add(acc, x)\n        next acc = s\n    }\n}\n";
    let mut harness = harness(fake_with(&[(FILE, carried)]));
    steps(&mut harness, 6);
    let drawing = drawn(&harness);
    let wire = drawing.groups.iter().filter_map(|group| group.wire.as_ref()).find(|wire| wire.value == "s").unwrap();
    let [.., from, to] = wire.readers[0].1.as_slice() else { panic!("no segment") };
    let at = egui::pos2((from.0 + to.0) as f32, (from.1 + to.1) as f32) / 200.0;
    let at = screen_of(&harness, "s", "s, core.add")(at);
    click_at(&mut harness, at, Modifiers::NONE);
    space(&mut harness);
    assert!(rows(&harness).is_empty());
    assert!(harness.query_all_by_label_contains("No node goes into this wire").next().is_some());
}
