//! A wire dropped on the left edge of a structure brings its value in before anything there reads it (notation 2.6, "An outer value brought
//! in"; #787). Every text expected is written by hand: the height from the grid of 8 and the 24 between two squares of an edge, the entries from
//! spec 11 and the canonical order of spec 5.2.

use super::dialogs::says;
use super::structures::redrawn;
use super::*;

pub(super) const PATH: &str = "/p/main.lcf";
const LAYOUT: [&str; 3] = ["frame out size (240, 200)", "node gain at (64, 160)", "node out at (200, 40)"];
pub(super) const FOR: &str = "    out = for v in xs {\n        collect v\n    }\n";
pub(super) const LOOP: &str = "    out = loop {\n        last x\n        until true\n    }\n";
pub(super) const MATCH: &str = "    out = match on {\n        true => yield 1.0\n        false => yield x\n    }\n";
pub(super) const HANDLE: &str = "    out = handle e {\n        ok => yield 1.0\n        _ => yield x\n    }\n";
pub(super) const EVENTS: &str = "    out = events {\n        stop => yield 1.0\n        timeout 1 s => yield x\n    }\n";

/// `gain`, given by a node, beside the structure `out`, with these entries of `layout` in canonical order.
pub(super) fn text(structure: &str, entries: &[&str]) -> String {
    let entries: String = entries.iter().map(|entry| format!("    {entry}\n")).collect();
    format!(
        "labcraft 1\n\nuse core\n\nfn main(xs: [f64], x: f64, on: bool, e: error, stop: notifier<bool>) -> () {{\n    gain = core.abs(x)\n{structure}}}\n\nlayout {{\n{entries}}}\n"
    )
}

/// [`LAYOUT`] with `more` after the size of the frame: the place of the entries of the notches.
fn with(more: &[&str]) -> Vec<String> {
    LAYOUT.iter().take(1).chain(more).chain(LAYOUT.iter().skip(1)).map(|entry| (*entry).to_owned()).collect()
}

pub(super) fn placed(structure: &str, more: &[&str]) -> String {
    let entries = with(more);
    text(structure, &entries.iter().map(String::as_str).collect::<Vec<_>>())
}

/// Where a gesture goes, on the screen.
type Place = fn(&Harness<'_, State>) -> egui::Pos2;

pub(super) fn window(text: &str) -> Harness<'static, State> {
    let mut harness = harness(fake_with(&[(PATH, text)]));
    steps(&mut harness, 4);
    harness
}

pub(super) fn drawing(harness: &Harness<'_, State>) -> std::sync::Arc<labcraft_diagram::Drawing> {
    harness.state().host.session.borrow().view().main.drawing.clone().unwrap()
}

pub(super) fn to_screen(harness: &Harness<'_, State>) -> impl Fn(egui::Pos2) -> egui::Pos2 + use<> {
    screen_from(harness, "core.abs")
}

/// [`to_screen`], for a `gain` that `call` gives.
pub(super) fn screen_from(harness: &Harness<'_, State>, call: &str) -> impl Fn(egui::Pos2) -> egui::Pos2 + use<> {
    screen_of(harness, "gain", &format!("gain, {call}"))
}

/// The first terminal that `wanted` takes, on the screen.
pub(super) fn terminal(harness: &Harness<'_, State>, wanted: impl Fn(&labcraft_diagram::Port) -> bool) -> egui::Pos2 {
    let drawing = drawing(harness);
    let port = drawing.ports.iter().find(|port| wanted(port)).expect("the terminal");
    to_screen(harness)(egui::pos2(port.x as f32, port.y as f32) / 100.0)
}

fn output(harness: &Harness<'_, State>, name: &str) -> egui::Pos2 {
    terminal(harness, |port| !port.input && !port.notch && port.name == name)
}

/// A point of the left edge of `out`, `y` from the origin of its frame.
pub(super) fn edge(harness: &Harness<'_, State>, y: f32) -> egui::Pos2 {
    let drawing = drawing(harness);
    let out = drawing.placed.iter().find(|node| node.name == "out").expect("the structure");
    let corner = out.corner();
    to_screen(harness)(egui::pos2(corner.0 as f32 / 100.0, corner.1 as f32 / 100.0 + y))
}

/// How many points of the screen a unit takes.
fn scale(harness: &Harness<'_, State>) -> f32 {
    let to = to_screen(harness);
    to(egui::pos2(1.0, 0.0)).x - to(egui::Pos2::ZERO).x
}

/// The middle of the longest level segment of the wire that leaves the output `name`, in units.
pub(super) fn on_the_wire(drawing: &labcraft_diagram::Drawing, name: &str) -> egui::Pos2 {
    let output = drawing.ports.iter().find(|port| !port.input && !port.notch && port.name == name).expect("the output");
    let wire = output.group.and_then(|group| drawing.groups[group].wire.as_ref()).expect("its wire");
    let level = wire.readers[0].1.windows(2).filter(|pair| pair[0].1 == pair[1].1);
    let longest = level.max_by_key(|pair| (pair[1].0 - pair[0].0).abs()).unwrap();
    egui::pos2((longest[0].0 + longest[1].0) as f32 / 200.0, longest[0].1 as f32 / 100.0)
}

/// The middle of the square of the notch of `value` on `out`.
pub(super) fn square(harness: &Harness<'_, State>, value: &str, second: bool) -> egui::Pos2 {
    let drawing = drawing(harness);
    let found = drawing.ports.iter().filter(|port| port.input && !port.frame && port.name.is_empty() && port.caption == value);
    let port = found.clone().find(|port| port.second_name.is_empty() != second).expect("the notch");
    let (x, y, width, height) = port.square.expect("its square");
    to_screen(harness)(egui::pos2((x + width / 2) as f32, (y + height / 2) as f32) / 100.0)
}

/// A drag from `from` to `to`; the Alt of each step: at the press, on the way, at the drop.
pub(super) fn drag_with_alt(harness: &mut Harness<'_, State>, from: egui::Pos2, to: egui::Pos2, alt: [bool; 3], shown: &str) {
    let held = |alt: bool| if alt { Modifiers::ALT } else { Modifiers::NONE };
    let button = |at, pressed, alt| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: held(alt) };
    let [first, way, last] = alt;
    let moved = egui::Event::PointerMoved;
    let frames = [
        (first, vec![moved(from), button(from, true, first)]),
        (first, vec![moved(from + (to - from) / 4.0)]),
        (way, vec![moved(from + (to - from) / 2.0)]),
        (last, vec![moved(to)]),
        (last, vec![moved(to), button(to, false, last)]),
    ];
    for (at, (alt, events)) in frames.into_iter().enumerate() {
        harness.input_mut().events.push(egui::Event::ModifiersChanged(held(alt)));
        harness.input_mut().events.extend(events);
        steps(harness, 1);
        if at == 3 {
            shot(harness, shown);
        }
    }
    harness.input_mut().events.push(egui::Event::ModifiersChanged(Modifiers::NONE));
    steps(harness, 5);
}

/// A drag from `from` to `to`, put back by Escape before the button goes up.
pub(super) fn drag_then_escape(harness: &mut Harness<'_, State>, from: egui::Pos2, to: egui::Pos2) {
    let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    let moved = egui::Event::PointerMoved;
    for events in [vec![moved(from), button(from, true)], vec![moved(from.lerp(to, 0.5))], vec![moved(to)]] {
        harness.input_mut().events.extend(events);
        steps(harness, 1);
    }
    harness.key_press(Key::Escape);
    steps(harness, 2);
    harness.input_mut().events.push(button(to, false));
    steps(harness, 5);
}

fn delete(harness: &mut Harness<'_, State>, at: egui::Pos2) {
    click_at(harness, at, Modifiers::NONE);
    steps(harness, 2);
    harness.key_press(Key::Delete);
    steps(harness, 4);
    redrawn(harness);
}

/// 149 is nearest to 152 on the grid. Nothing else stands within 24 of it.
#[test]
fn a_wire_enters_each_structure_and_delete_takes_it_away() {
    for (name, structure) in [("for", FOR), ("loop", LOOP), ("match", MATCH), ("handle", HANDLE), ("events", EVENTS)] {
        let before = placed(structure, &[]);
        let entered = placed(structure, &["input out.gain at 152"]);
        let mut harness = window(&before);
        let (from, to) = (output(&harness, "gain"), edge(&harness, 149.0));
        drag_with_alt(&mut harness, from, to, [false; 3], &format!("entering-{name}-before"));
        assert_eq!(text_of(&harness, PATH), entered, "{name}");
        redrawn(&mut harness);
        shot(&mut harness, &format!("entering-{name}-done"));
        undo(&mut harness);
        assert_eq!(text_of(&harness, PATH), before, "one step, {name}");
        // By its square, by its terminal inside, then by its wire.
        let ways: [(&str, Place); 3] = [
            ("its square", |harness| square(harness, "gain", false)),
            ("its terminal inside", |harness| terminal(harness, |port| port.notch && port.frame && port.caption == "gain")),
            ("its wire", |harness| to_screen(harness)(on_the_wire(&drawing(harness), "gain"))),
        ];
        for (way, at) in ways {
            let mut harness = window(&entered);
            let at = at(&harness);
            delete(&mut harness, at);
            assert_eq!(text_of(&harness, PATH), before, "Delete on {way}, {name}");
        }
    }
}

/// An array on a `for` is a clause, and with Alt at the drop it enters whole; Escape writes nothing.
#[test]
fn an_array_on_a_for_is_a_clause_and_with_alt_a_notch() {
    let before = placed(FOR, &[]);
    let input = |harness: &Harness<'_, State>| terminal(harness, |port| port.frame && port.placed.is_none() && port.name == "xs");
    let clause = before.replace("for v in xs {", "for v in xs, x2 in xs {");
    let whole = placed(FOR, &["input out.xs at 152"]);
    for (alt, after, shown) in [([false; 3], None, "entering-clause"), ([false, false, true], Some(&whole), "entering-whole")] {
        let mut harness = window(&before);
        let (from, to) = (input(&harness), edge(&harness, 149.0));
        drag_with_alt(&mut harness, from, to, alt, shown);
        let found = text_of(&harness, PATH);
        match after {
            Some(after) => assert_eq!(&found, after),
            // The name of its element is that of N-14, which the command gives.
            None => assert!(found.contains("for v in xs, x2 in xs {") && !found.contains("input out"), "{found}\n{clause}"),
        }
        undo(&mut harness);
        assert_eq!(text_of(&harness, PATH), before, "one step");
    }
    let mut harness = window(&before);
    let (from, to) = (output(&harness, "gain"), edge(&harness, 149.0));
    drag_then_escape(&mut harness, from, to);
    assert_eq!(text_of(&harness, PATH), before, "Escape");
}

/// The text without the route of `wire`, which has one point: the junction, at the height of the wire where the branch started, on the grid of 8.
fn without_the_junction(found: &str, wire: &str, drawing: &labcraft_diagram::Drawing, start: egui::Pos2) -> String {
    let height = (start.y - drawing.bodies[0].origin.1 as f32 / 100.0).round() as i64;
    let entry = format!("    wire {wire} via (");
    let route = found.lines().find(|line| line.starts_with(&entry)).unwrap_or_else(|| panic!("no route\n{found}"));
    let point = route.trim_start_matches(&entry).trim_end_matches(')');
    let (x, y) = point.split_once(", ").unwrap_or_else(|| panic!("{route}"));
    assert_eq!((x.parse::<i64>().unwrap() % 8, y.parse::<i64>().unwrap()), (0, height), "{route}");
    found.lines().filter(|line| *line != route).map(|line| format!("{line}\n")).collect()
}

/// A branch of the wire of `gain`, whose Alt does not count while it stays down, goes down from its junction to the notch.
#[test]
fn a_branch_enters_with_its_junction() {
    let structure = format!("    #low: core.abs(gain)\n{FOR}");
    let entries = ["frame out size (240, 200)", "node #low at (560, 320)", "node gain at (64, 280)", "node out at (200, 40)"];
    let before = text(&structure, &entries);
    let mut harness = window(&before);
    let drawing = drawing(&harness);
    let start = on_the_wire(&drawing, "gain");
    let from = to_screen(&harness)(start);
    let to = edge(&harness, 149.0);
    drag_with_alt(&mut harness, from, to, [true; 3], "entering-branch");
    let rest = without_the_junction(&text_of(&harness, PATH), "gain -> out", &drawing, start);
    assert_eq!(rest, text(&structure, &["frame out size (240, 200)", "input out.gain at 152", entries[1], entries[2], entries[3]]));
    undo(&mut harness);
    assert_eq!(text_of(&harness, PATH), before, "one step");
}

/// Where a second name of the value enters already, the branch enters by its own name, whose wire keeps the junction (spec 11).
#[test]
fn a_branch_enters_beside_a_second_name() {
    let structure = format!("    #low: core.abs(gain)\n    m = gain\n{MATCH}");
    let of_m = placed(&structure, &["input out.m at 104"]);
    let mut harness = window(&of_m);
    let drawing = drawing(&harness);
    let start = on_the_wire(&drawing, "gain");
    let from = to_screen(&harness)(start);
    let to = edge(&harness, 149.0);
    drag_with_alt(&mut harness, from, to, [true; 3], "entering-branch-beside");
    let rest = without_the_junction(&text_of(&harness, PATH), "gain -> out.gain", &drawing, start);
    assert_eq!(rest, placed(&structure, &["input out.gain at 152", "input out.m at 104"]));
}

/// What depends on the structure, or what it hides in all its bodies, does not come in: nothing is written, and the status bar says why.
#[test]
fn a_value_that_cannot_enter_writes_nothing() {
    let after_it = placed(&format!("{MATCH}    n = core.abs(out)\n"), &[]);
    let hidden = placed("    out = for gain in xs {\n        collect gain\n    }\n", &[]);
    for (before, value, why) in [(after_it, "n", "would close a cycle"), (hidden, "gain", "hides the value outside")] {
        let mut harness = window(&before);
        let (from, to) = (output(&harness, value), edge(&harness, 149.0));
        drag_with_alt(&mut harness, from, to, [false; 3], &format!("entering-refused-{value}"));
        assert_eq!(text_of(&harness, PATH), before, "{value}");
        assert!(says(&harness, why), "{value}: the status bar says why");
    }
}

/// The same in the frame of a loop, for a value of the function.
#[test]
fn a_value_that_is_in_a_nested_structure_writes_nothing() {
    let inner =
        MATCH.replace("    ", "        ").replace("                true", "            true").replace("                false", "            false");
    let structure = format!("    all = loop {{\n{inner}        last out\n        until true\n    }}\n");
    let entries = ["frame all size (480, 320)", "input out.gain at 104", "node all at (200, 40)", "node gain at (64, 160)", "node out at (120, 64)"];
    let before = text(&structure, &entries);
    let mut harness = window(&before);
    let (from, to) = (output(&harness, "gain"), edge(&harness, 144.0));
    drag_with_alt(&mut harness, from, to, [false; 3], "entering-already-nested");
    assert_eq!(text_of(&harness, PATH), before);
    assert!(says(&harness, "`gain` enters there already"));
}

/// The value is in already: nothing is written, and its notch is selected, which Delete then takes away.
#[test]
fn a_value_that_is_in_shows_its_notch() {
    let (before, entered) = (placed(MATCH, &[]), placed(MATCH, &["input out.gain at 104"]));
    let mut harness = window(&entered);
    let (from, to) = (output(&harness, "gain"), edge(&harness, 168.0));
    drag_with_alt(&mut harness, from, to, [false; 3], "entering-already");
    assert_eq!(text_of(&harness, PATH), entered);
    assert!(says(&harness, "`gain` enters there already"));
    harness.key_press(Key::Delete);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, PATH), before);
}

/// From the hollow terminal to an input inside, and back from the input: a wire as any other, and the entry stays (Q3 of #787).
#[test]
fn a_node_inside_is_wired_to_the_hollow_terminal() {
    let of_a_for = "    out = for v in xs {\n        w = core.add(v)\n        collect w\n    }\n";
    let of_a_match =
        "    out = match on {\n        true => {\n            w = core.add(x)\n            yield w\n        }\n        false => yield x\n    }\n";
    for (name, structure, call, wired) in
        [("for", of_a_for, "core.add(v)", "core.add(v, gain)"), ("match", of_a_match, "core.add(x)", "core.add(x, gain)")]
    {
        let before = placed(structure, &["input out.gain at 152"]);
        for back in [false, true] {
            let mut harness = window(&before);
            let hollow = terminal(&harness, |port| port.notch && port.frame && port.unread && port.caption == "gain");
            let input = terminal(&harness, |port| port.input && port.name == "w.b");
            let (from, to) = if back { (input, hollow) } else { (hollow, input) };
            drag_with_alt(&mut harness, from, to, [false; 3], &format!("entering-inside-{name}-{back}"));
            assert_eq!(text_of(&harness, PATH), before.replace(call, wired), "{name}, back from the input: {back}");
            redrawn(&mut harness);
            shot(&mut harness, &format!("entering-inside-{name}-{back}-done"));
        }
    }
}

/// From the terminal inside to the inner right edge, the value goes out again, as one made there does: a `collect`, a `last` with Alt, a `yield`
/// of the arm shown, the other arm yielding a hole. The names are those of N-14, `gain` being taken outside.
#[test]
fn a_value_brought_in_goes_out_by_the_right_edge() {
    let for_out = "    out, gain2 = for v in xs {\n        collect v\n        collect gain\n    }\n";
    let loop_out = "    out, gain2 = loop {\n        last x\n        last gain\n        until true\n    }\n";
    let match_out = "    out, gain2 = match on {\n        true => yield (1.0, gain)\n        false => yield (x, ?)\n    }\n";
    let handle_out = "    out, gain2 = handle e {\n        ok => yield (1.0, gain)\n        _ => yield (x, ?)\n    }\n";
    let events_out = "    out, gain2 = events {\n        stop => yield (1.0, gain)\n        timeout 1 s => yield (x, ?)\n    }\n";
    for (name, structure, alt, after) in [
        ("for", FOR, false, for_out),
        ("loop", LOOP, true, loop_out),
        ("match", MATCH, false, match_out),
        ("handle", HANDLE, false, handle_out),
        ("events", EVENTS, false, events_out),
    ] {
        let entry = ["input out.gain at 152"];
        let mut harness = window(&placed(structure, &entry));
        let hollow = terminal(&harness, |port| port.notch && port.frame && port.unread);
        let right = edge(&harness, 152.0) + (egui::vec2(240.0, 0.0) * scale(&harness));
        drag_with_alt(&mut harness, hollow, right, [false, alt, alt], &format!("entering-out-{name}"));
        assert_eq!(text_of(&harness, PATH), placed(after, &["input out.gain at 152", "output out.gain2 at 152"]), "{name}");
        undo(&mut harness);
        assert_eq!(text_of(&harness, PATH), placed(structure, &entry), "one step, {name}");
    }
}

/// The output of a node that only gives the `next` of a loop has no name yet (commands.md 9.2): its wire enters a structure of the loop, a branch
/// with its junction, and goes out by the right edge of the loop. The value takes the name of N-14, `sum`.
#[test]
fn an_output_that_only_gives_a_next_enters_and_goes_out() {
    let of = |outputs: &str, lines: &str, entries: &[&str]| {
        let around = ["frame out size (240, 160)", "frame total size (640, 400)"];
        let nodes = ["node #acc at (24, 280)", "node gain at (64, 600)", "node out at (240, 40)", "node total at (64, 40)"];
        let entries: String = around.iter().chain(entries).chain(&nodes).map(|entry| format!("    {entry}\n")).collect();
        format!(
            "labcraft 1\n\nuse core\n\nfn main(a: f64, on: bool) -> () {{\n    gain = core.abs(a)\n    {outputs} = for i in 0..5, carry t = 0.0 {{\n        out = match on {{\n            true => yield 1.0\n            false => yield 2.0\n        }}\n{lines}    }}\n}}\n\nlayout {{\n{entries}}}\n"
        )
    };
    let before = of("total", "        #acc: next t = core.add(t, a)\n", &[]);
    let named = "        #acc: sum = core.add(t, a)\n        next t = sum\n";
    let start = |harness: &Harness<'_, State>| terminal(harness, |port| !port.input && port.name == "#acc.result");

    let mut harness = window(&before);
    let (from, to) = (start(&harness), edge(&harness, 101.0));
    drag_with_alt(&mut harness, from, to, [false; 3], "entering-next");
    assert_eq!(text_of(&harness, PATH), of("total", named, &["input out.sum at 104"]));
    undo(&mut harness);
    assert_eq!(text_of(&harness, PATH), before, "one step");
    redrawn(&mut harness);

    let from = to_screen(&harness)(on_the_wire(&drawing(&harness), "#acc.result"));
    drag_with_alt(&mut harness, from, to, [true; 3], "entering-next-branch");
    let found = text_of(&harness, PATH);
    let route = found.lines().find(|line| line.starts_with("    wire sum -> out via (")).unwrap_or_else(|| panic!("no route\n{found}"));
    let rest: String = found.lines().filter(|line| *line != route).map(|line| format!("{line}\n")).collect();
    assert_eq!(rest, of("total", named, &["input out.sum at 104"]));
    undo(&mut harness);
    redrawn(&mut harness);

    let drawn = drawing(&harness);
    let total = drawn.placed.iter().find(|node| node.name == "total").expect("the loop");
    // Far from the carry.
    let right = egui::pos2((total.x + total.width) as f32 / 100.0, total.corner().1 as f32 / 100.0 + 339.0);
    let right = to_screen(&harness)(right);
    for (alt, part) in [(false, "collect"), (true, "last")] {
        let from = start(&harness);
        drag_with_alt(&mut harness, from, right, [false, alt, alt], &format!("leaving-next-{part}"));
        let lines = format!("{named}        {part} sum\n");
        assert_eq!(text_of(&harness, PATH), of("total, sum2", &lines, &["output total.sum2 at 336"]), "{part}");
        undo(&mut harness);
        assert_eq!(text_of(&harness, PATH), before, "one step, {part}");
        redrawn(&mut harness);
    }
}

/// A wire from the hollow terminal of `m = gain` reads `m`, the name that entered, and no second notch appears.
#[test]
fn the_hollow_terminal_of_a_second_name_gives_that_name() {
    for (structure, call, wired) in [
        ("    out = for v in xs {\n        w = core.add(v)\n        collect w\n    }\n", "core.add(v)", "core.add(v, m)"),
        (
            "    out = match on {\n        true => {\n            w = core.add(x)\n            yield w\n        }\n        false => yield x\n    }\n",
            "core.add(x)",
            "core.add(x, m)",
        ),
    ] {
        let before = placed(&format!("    m = gain\n{structure}"), &["input out.m at 152"]);
        let mut harness = window(&before);
        let hollow = terminal(&harness, |port| port.notch && port.frame && port.unread);
        let input = terminal(&harness, |port| port.input && port.name == "w.b");
        drag_with_alt(&mut harness, hollow, input, [false; 3], "entering-inside-second");
        assert_eq!(text_of(&harness, PATH), before.replace(call, wired));
    }
}

/// Two names of one value have a notch each: that of `m` does not count for `k`, and Delete on one leaves the other.
#[test]
fn two_names_of_a_value_have_a_notch_each() {
    let structure = format!("    m = gain\n{MATCH}");
    let (of_m, both) = (placed(&structure, &["input out.m at 104"]), placed(&structure, &["input out.gain at 152", "input out.m at 104"]));
    let mut harness = window(&of_m);
    let (from, to) = (output(&harness, "gain"), edge(&harness, 149.0));
    drag_with_alt(&mut harness, from, to, [false; 3], "entering-two-names");
    assert_eq!(text_of(&harness, PATH), both);
    redrawn(&mut harness);
    let at = square(&harness, "gain", false);
    delete(&mut harness, at);
    assert_eq!(text_of(&harness, PATH), of_m);
    let mut harness = window(&both);
    let at = square(&harness, "gain", true);
    delete(&mut harness, at);
    assert_eq!(text_of(&harness, PATH), placed(&structure, &["input out.gain at 152"]));
}
