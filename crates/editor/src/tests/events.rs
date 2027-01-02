//! The gestures of 0.7.0 on the canvas (notation 2.6, commands.md 9.10; decisions of the owner, 2026-12-09). What is
//! expected is worked out by hand from those rules: the field of the source of an arm of an `events` lists the controls
//! of the panel and the element parameters of the function, in their order, then the notifiers that the frame sees, each
//! while no arm names it (an indicator is no source, spec 6.5); a wire of a `bool` dropped in the 24 above the bottom of
//! the inner right edge of a `for` with no error register asks for its `until`, and higher on that edge, a `collect`;
//! "Type…" is on a call to a generic function, "Remove the types" on a call that writes some.

use super::*;

/// A bench: a notifier `quit` made in the body of the function, a loop that waits in an `events` named `done` on the
/// control `voltage` and on a `timeout`; the panel has two controls and an indicator, the function an element parameter.
const BENCH: &str = "labcraft 1\n\nuse notifier\n\nfn bench(level: element f64) -> (seen: [f64]) {\n    quit = notifier.new<bool>(false)\n    _, seen = loop carry quiet = false {\n        done, x = events {\n            voltage(v) => yield (false, v)\n            timeout 1 s => yield (true, 0.0)\n        }\n        next quiet = done\n        collect x\n        until done\n    }\n}\n\npanel {\n    control voltage: numeric(default: 0.0)\n    control stop: button\n    indicator count: numeric\n}\n";

/// A `for` named `ys` whose body makes a `bool`, `big`, and a `collect`; it has no `until` and no error register.
const EACH: &str = "labcraft 1\n\nuse core\n\nfn main(xs: [f64]) -> (y: [f64]) {\n    ys = for v in xs {\n        big = core.gt(v, 1.0)\n        collect v\n    }\n    y = ys\n}\n";

/// The structure `name`, by its index in [`Drawing::placed`].
fn placed_named(drawing: &Drawing, name: &str) -> usize {
    drawing.placed.iter().position(|node| node.name == name).unwrap_or_else(|| panic!("no node {name}"))
}

/// The sources that the field opened on the structure `done` offers, after `kind`.
fn offered(kind: FieldKind) -> Option<Vec<String>> {
    let drawn = drawing(BENCH, &ViewState::default());
    let (_, mut canvas) = canvas_of(&drawn);
    assert!(canvas.edit_part(placed_named(&drawn, "done"), kind, String::new()));
    canvas.field.as_ref().and_then(|field| field.offers.as_ref()).map(|offers| offers.names.clone())
}

/// "Add arm…" on `done`: `voltage` and the `timeout` have their arms; `count` is an indicator.
#[test]
fn add_arm_offers_the_sources_without_an_arm() {
    let names = offered(FieldKind::AddArm { structure: "done".to_owned() });
    assert_eq!(names, Some(vec!["stop".to_owned(), "level".to_owned(), "quit".to_owned()]));
}

/// The patterns of the arm `voltage(v)`: its own source is offered again.
#[test]
fn the_patterns_of_an_arm_offer_its_own_source_again() {
    let names = offered(FieldKind::Patterns { structure: "done".to_owned(), arm: "voltage(v)".to_owned() });
    assert_eq!(names, Some(vec!["voltage".to_owned(), "stop".to_owned(), "level".to_owned(), "quit".to_owned()]));
}

/// `timeout` is a contextual word (spec 14.1): a control may bear that name, and the arm `timeout 1 s` does not arm it.
#[test]
fn a_control_named_timeout_is_not_armed_by_the_timeout() {
    let text = BENCH.replace("control stop: button", "control timeout: button");
    let drawn = drawing(&text, &ViewState::default());
    let (_, mut canvas) = canvas_of(&drawn);
    assert!(canvas.edit_part(placed_named(&drawn, "done"), FieldKind::AddArm { structure: "done".to_owned() }, String::new()));
    let names = canvas.field.as_ref().and_then(|field| field.offers.as_ref()).map(|offers| offers.names.clone());
    assert_eq!(names, Some(vec!["timeout".to_owned(), "level".to_owned(), "quit".to_owned()]));
}

/// The arms that the list offers for the structure `name` of `text`, each with its group and what its source is.
fn arms_of(text: &str, name: &str) -> Vec<(String, sources::Group, String)> {
    let drawn = drawing(text, &ViewState::default());
    let offers = sources::arms_offered(&drawn, &select::Index::of(&drawn), placed_named(&drawn, name)).expect("an events");
    offers.into_iter().map(|offer| (offer.arm, offer.group, offer.of)).collect()
}

/// The arms alone.
fn texts(text: &str, name: &str) -> Vec<String> {
    arms_of(text, name).into_iter().map(|(arm, ..)| arm).collect()
}

/// Notation 2.7, on `done`: the button without its value (with it when `held`), the parameter and the notifier with theirs, under `x2`, since the
/// second output of `done` is `x` (N-14); no `timeout`, which it has.
#[test]
fn the_list_offers_each_arm_as_it_is_written() {
    use sources::Group::{Control, Notifier, Parameter};
    let arm = |arm: &str, group, of: &str| (arm.to_owned(), group, of.to_owned());
    assert_eq!(
        arms_of(BENCH, "done"),
        [arm("stop", Control, "button"), arm("level(x2)", Parameter, "f64"), arm("quit(x2)", Notifier, "notifier<bool>")]
    );
    let free = BENCH.replace("done, x = events", "done, y = events").replace("collect x\n", "collect y\n");
    assert_eq!(texts(&free, "done"), ["stop", "level(x)", "quit(x)"]);
    // A control named `x`: no value takes the name of an element (R-1).
    let named = free.replace("control stop: button", "control x: numeric(default: 0.0)");
    assert_eq!(texts(&named, "done"), ["x(x2)", "level(x2)", "quit(x2)"]);
    // A value bound by another arm counts, whichever arm is shown.
    let bound = free.replace("voltage(v) => yield (false, v)", "voltage(x) => yield (false, x)");
    assert_eq!(texts(&bound, "done"), ["stop", "level(x2)", "quit(x2)"]);
    // A control named `timeout`, a contextual word (spec 14.1), beside the `timeout` of the structure.
    let timeout = free.replace("control stop: button", "control timeout: numeric(default: 0.0)");
    assert_eq!(texts(&timeout, "done"), ["timeout(x)", "level(x)", "quit(x)"]);
    // A `held` button sends `true` at the press and `false` at the release (spec 6.5): it comes with its value, which tells
    // them apart (decision of the owner, 2026-12-17); a `released` one, whose every event is `true`, without.
    let held = free.replace("control stop: button", "control stop: button(mode: held)");
    assert_eq!(texts(&held, "done"), ["stop(x)", "level(x)", "quit(x)"]);
    let released = free.replace("control stop: button", "control stop: button(mode: released)");
    assert_eq!(texts(&released, "done"), ["stop", "level(x)", "quit(x)"]);
}

/// `timeout 1 s` is last, while the structure has none; every source with its arm, nothing is left but "Type it…", which
/// the host adds.
#[test]
fn a_timeout_is_offered_once_and_nothing_when_every_source_has_its_arm() {
    let waits = BENCH.replace("            timeout 1 s => yield (true, 0.0)\n", "            stop => yield (true, 0.0)\n");
    assert_eq!(texts(&waits, "done"), ["level(x2)", "quit(x2)", "timeout 1 s"]);
    let all = BENCH.replace(
        "            timeout 1 s => yield (true, 0.0)\n",
        "            stop => yield (true, 0.0)\n            level(l) => yield (false, l)\n            quit => yield (true, 0.0)\n            timeout 1 s => yield (true, 0.0)\n",
    );
    assert!(texts(&all, "done").is_empty());
}

/// Two loops that wait each in its `events`: an arm of one takes nothing from the other (spec 6.5).
#[test]
fn two_events_of_a_function_offer_each_its_own() {
    let text = "labcraft 1\n\nfn two() -> () {\n    #a: _ = loop {\n        one = events {\n            stop => yield true\n        }\n        until one\n    }\n    #b: _ = loop {\n        other = events {\n            gain(x) => yield false\n        }\n        until other\n    }\n}\n\npanel {\n    control gain: numeric(default: 0.0)\n    control stop: button\n}\n";
    assert_eq!(texts(text, "one"), ["gain(x2)", "timeout 1 s"]);
    assert_eq!(texts(text, "other"), ["stop", "timeout 1 s"]);
}

/// A container of the panel, kept for later (spec 11.5), holds the place of an element, which the section `panel` still
/// declares (spec 10): a button in a group stays a button.
#[test]
fn a_button_placed_in_a_group_of_the_panel_is_a_button() {
    let text = format!("{BENCH}\nlayout {{\n    group \"Supply\" {{\n        element stop at (8, 8)\n    }}\n}}\n");
    assert_eq!(texts(&text, "done"), ["stop", "level(x2)", "quit(x2)"]);
}

/// R-23: a control that has the name of an input or of an output of the function is read once or written by it, and no
/// `events` waits on it; nor does the field offer it. An element parameter is no such control.
#[test]
fn the_control_of_an_input_or_of_an_output_is_no_source() {
    let text = "labcraft 1\n\nuse core\n\nfn main(gain: f64 = 0.0, go: element bool) -> (seen: bool, shown: f64) {\n    seen = events {\n        timeout 1 s => yield true\n    }\n    shown = core.add(gain, 1.0)\n}\n\npanel {\n    control gain: numeric\n    control shown: numeric\n    control level: numeric(default: 0.0)\n}\n";
    assert_eq!(texts(text, "seen"), ["level(x)", "go(x)"]);
    let drawn = drawing(text, &ViewState::default());
    let (_, mut canvas) = canvas_of(&drawn);
    assert!(canvas.edit_part(placed_named(&drawn, "seen"), FieldKind::AddArm { structure: "seen".to_owned() }, String::new()));
    let names = canvas.field.as_ref().and_then(|field| field.offers.as_ref()).map(|offers| offers.names.clone());
    assert_eq!(names, Some(vec!["level".to_owned(), "go".to_owned()]));
    assert_eq!(canvas.sources_offered(&[]), ["level", "go"], "nor does \"Surround with\"");
}

/// A notifier made from what the structure gives, at once or through other nodes, or from what the loop that holds it
/// gives: waiting on it would close a cycle (spec 5.2, `LC4001`). One that only feeds the structure is offered.
#[test]
fn a_notifier_that_depends_on_the_structure_is_not_offered() {
    let sorted = |text: &str| {
        let mut found = texts(text, "seen");
        found.sort();
        found
    };
    let text = "labcraft 1\n\nuse core\nuse notifier\n\nfn main(early: notifier<bool>) -> (seen: bool) {\n    seen = events {\n        timeout 1 s => yield true\n    }\n    late = notifier.new<bool>(seen)\n    flipped = core.not(seen)\n    later = notifier.new<bool>(flipped)\n    other = notifier.new<bool>(false)\n}\n";
    assert_eq!(sorted(text), ["early(x)", "other(x)"]);
    let held = "labcraft 1\n\nuse notifier\n\nfn main(early: notifier<bool>) -> (done: bool) {\n    done = loop carry last = false {\n        seen = events {\n            timeout 1 s => yield true\n        }\n        inner = notifier.new<bool>(last)\n        next last = seen\n        until seen\n    }\n    late = notifier.new<bool>(done)\n}\n";
    assert_eq!(sorted(held), ["early(x)", "inner(x)"]);
}

/// R-3: a carry that has the name of a notifier outside hides it in its loop, where the name is a number; and a notifier
/// inside hides a number outside.
#[test]
fn a_name_is_that_of_the_innermost_frame() {
    let text = "labcraft 1\n\nuse core\nuse notifier\n\nfn main(level: f64) -> () {\n    quit = notifier.new<bool>(false)\n    #l: _ = loop carry quit = 0.0 {\n        level = notifier.new<bool>(false)\n        seen = events {\n            stop => yield true\n        }\n        next quit = core.add(quit, 1.0)\n        until seen\n    }\n}\n\npanel {\n    control stop: button\n}\n";
    assert_eq!(texts(text, "seen"), ["level(x)", "timeout 1 s"]);
}

/// "Type it…" opens its field with the cursor after what was searched, so that one goes on typing, over the sources that
/// the text leaves; the patterns of an arm open selected, over every source.
#[test]
fn the_field_goes_on_from_what_was_searched() {
    let drawn = drawing(BENCH, &ViewState::default());
    let (ctx, mut canvas) = canvas_of(&drawn);
    assert!(canvas.type_arm("done", "st"));
    let field = canvas.field.as_ref().expect("the field");
    assert_eq!(field.offers.as_ref().map(|offers| offers.rows("st")), Some(vec!["stop".to_owned()]));
    let step = |canvas: &mut Canvas, time: f64, events: Vec<egui::Event>| {
        let mut raw = input(time);
        raw.events = events;
        run_frame(&ctx, canvas, raw, &Shown::default());
    };
    step(&mut canvas, 0.1, Vec::new());
    step(&mut canvas, 0.2, vec![egui::Event::Text("op(y)".to_owned())]);
    assert_eq!(canvas.field.as_ref().map(|field| field.text.as_str()), Some("stop(y)"));
    canvas.close_field();
    let kind = FieldKind::Patterns { structure: "done".to_owned(), arm: "voltage(v)".to_owned() };
    assert!(canvas.edit_part(placed_named(&drawn, "done"), kind, "voltage(v)".to_owned()));
    assert_eq!(canvas.field.as_ref().and_then(|field| field.offers.as_ref()).map(|offers| offers.rows("voltage(v)").len()), Some(4));
    step(&mut canvas, 0.3, Vec::new());
    step(&mut canvas, 0.4, vec![egui::Event::Text("stop".to_owned())]);
    assert_eq!(canvas.field.as_ref().map(|field| field.text.as_str()), Some("stop"));
}

/// "With its value" of each arm (notation 2.7): taken away or given back under a free name; a `timeout` has none, nor has
/// an arm of a `match`.
#[test]
fn with_its_value_takes_it_away_and_gives_it_back() {
    let drawn = drawing(BENCH, &ViewState::default());
    assert_eq!(sources::toggled(&drawn, "voltage(v)"), Some((true, "voltage".to_owned())));
    assert_eq!(sources::toggled(&drawn, "stop"), Some((false, "stop(x2)".to_owned())));
    assert_eq!(sources::toggled(&drawn, "timeout 1 s"), None);
    assert_eq!(sources::toggled(&drawn, "timeout"), Some((false, "timeout(x2)".to_owned())), "an element named `timeout`");
}

/// "With its value" of the last arm `_` of a `handle` (notation 2.6, #828): taken away, or given back under `other`,
/// numbered here since a parameter has that name (N-14). Its arm `ok` has none, nor has the arm `_` of a `match`.
#[test]
fn with_its_value_on_the_last_arm_of_a_handle() {
    let text = "labcraft 1\n\nfn main(e: error, n: i32, other: f64) -> () {\n    #h: _ = handle e {\n        ok => {\n        }\n        _(err) => {\n        }\n    }\n    #m: _ = match n {\n        _ => {\n        }\n    }\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let arms = |name: &str| -> Vec<(bool, String)> {
        let holds = &drawn.placed[placed_named(&drawn, name)].holds;
        holds.iter().map(|&body| (drawn.bodies[body].handle, drawn.bodies[body].arm.clone())).collect()
    };
    assert_eq!(arms("#h"), [(true, "ok".to_owned()), (true, "_(err)".to_owned())]);
    assert_eq!(arms("#m"), [(false, "_".to_owned())]);
    assert_eq!(sources::toggled_other(&drawn, "_(err)"), Some((true, "_".to_owned())));
    assert_eq!(sources::toggled_other(&drawn, "_"), Some((false, "_(other2)".to_owned())));
    assert_eq!(sources::toggled_other(&drawn, "ok"), None);
}

/// R-1: the name of the error given back is never that of a library that the file imports; that name is numbered, as any
/// name taken is (N-14).
#[test]
fn the_error_given_back_leaves_the_name_of_an_imported_library() {
    let text = "labcraft 1\n\nuse other\n\nfn main(e: error) -> () {\n    #h: _ = handle e {\n        ok => {\n        }\n        _ => {\n        }\n    }\n}\n";
    let drawn = drawing_of(&[("main.lcf", text), ("other/g.lcf", IMPORTED)], &ViewState::default());
    assert_eq!(sources::toggled_other(&drawn, "_"), Some((false, "_(other2)".to_owned())));
}

/// R-1: the name of the value given back on an arm of an `events` is never that of a library that the file imports (N-14).
#[test]
fn the_value_given_back_leaves_the_name_of_an_imported_library() {
    let text = "labcraft 1\n\nuse x\n\nfn main() -> () {\n    #l: _ = loop {\n        seen = events {\n            gain => yield false\n            stop => yield true\n        }\n        until seen\n    }\n}\n\npanel {\n    control gain: numeric(default: 0.0)\n    control stop: button\n}\n";
    let drawn = drawing_of(&[("main.lcf", text), ("x/g.lcf", IMPORTED)], &ViewState::default());
    assert_eq!(sources::toggled(&drawn, "gain"), Some((false, "gain(x2)".to_owned())));
}

/// R-1: the name of the error given back is never that of a type of the library, whose variants a path can name; that name is
/// numbered (N-14).
#[test]
fn the_error_given_back_leaves_the_name_of_a_type_of_the_library() {
    let text = "labcraft 1\n\nfn main(e: error) -> () {\n    #h: _ = handle e {\n        ok => {\n        }\n        _ => {\n        }\n    }\n}\n";
    let ty = "labcraft 1\n\ntype other = enum { Fast, Slow }\n";
    let drawn = drawing_of(&[("main.lcf", text), ("other.lct", ty)], &ViewState::default());
    assert_eq!(sources::toggled_other(&drawn, "_"), Some((false, "_(other2)".to_owned())));
}

/// R-1: the name of the value given back on an arm of an `events` is never that of a type of the library (N-14).
#[test]
fn the_value_given_back_leaves_the_name_of_a_type_of_the_library() {
    let text = "labcraft 1\n\nfn main() -> () {\n    #l: _ = loop {\n        seen = events {\n            gain => yield false\n            stop => yield true\n        }\n        until seen\n    }\n}\n\npanel {\n    control gain: numeric(default: 0.0)\n    control stop: button\n}\n";
    let ty = "labcraft 1\n\ntype x = enum { Fast, Slow }\n";
    let drawn = drawing_of(&[("main.lcf", text), ("x.lct", ty)], &ViewState::default());
    assert_eq!(sources::toggled(&drawn, "gain"), Some((false, "gain(x2)".to_owned())));
}

/// A click on the `+` of an `events` asks the host for its list, under the `+`, and opens no field; "Type it…" opens it on
/// what was searched. The `+` of a `match` opens its field, as before.
#[test]
fn the_plus_of_an_events_asks_for_its_list() {
    let tabbed = ViewState { tabs: true, ..ViewState::default() };
    let plus_of = |drawn: &Arc<Drawing>, name: &str| {
        let placed = placed_named(drawn, name);
        let arms = arms_shown(drawn, &Shown::default());
        let tabs = parts::plus_tabs(drawn, &|_| Vec2::ZERO, &|tab| drawn.tab_shown(&arms, tab));
        tabs.into_iter().find(|(found, _)| *found == placed).expect("its `+`").1
    };
    let drawn = drawing(BENCH, &tabbed);
    let (ctx, mut canvas) = canvas_of(&drawn);
    let plus = plus_of(&drawn, "done");
    let origin = canvas.rect.min.to_vec2();
    let (_, intents) = click_with(&ctx, &mut canvas, plus.center() + origin, 0.2, egui::Modifiers::NONE, &Shown::default());
    let asked = intents.into_iter().find_map(|intent| match intent {
        Intent::ListArms { structure, offers, beside } => Some((structure, offers.len(), beside)),
        _ => None,
    });
    assert_eq!(asked, Some(("done".to_owned(), 3, plus.translate(origin))));
    assert!(!canvas.field_open());
    assert!(canvas.type_arm("done", "timeout 5 s"));
    let field = canvas.field.as_ref().map(|field| (field.kind.clone(), field.text.clone()));
    assert_eq!(field, Some((FieldKind::AddArm { structure: "done".to_owned() }, "timeout 5 s".to_owned())));
    assert!(!canvas.type_arm("gone", ""), "a structure that went");

    let drawn = drawing(ARMS, &tabbed);
    let (ctx, mut canvas) = canvas_of(&drawn);
    let at = plus_of(&drawn, "y").center() + canvas.rect.min.to_vec2();
    let (_, intents) = click_with(&ctx, &mut canvas, at, 0.2, egui::Modifiers::NONE, &Shown::default());
    assert!(!intents.iter().any(|intent| matches!(intent, Intent::ListArms { .. })));
    assert!(canvas.field.as_ref().is_some_and(|field| field.kind == FieldKind::AddArm { structure: "y".to_owned() }));
}

/// In the field of "Add arm…", ArrowDown then Enter writes the first row, bare, and the field stays open for `(x)`; Enter
/// again, with no row chosen and the pointer resting over the list, adds the arm (decision of the owner, 2026-12-09).
#[test]
fn enter_on_a_row_writes_its_name_then_enter_adds_the_arm() {
    let drawn = drawing(BENCH, &ViewState::default());
    let (ctx, mut canvas) = canvas_of(&drawn);
    let placed = placed_named(&drawn, "done");
    let kind = FieldKind::AddArm { structure: "done".to_owned() };
    assert!(canvas.edit_part(placed, kind.clone(), String::new()));
    let step = |canvas: &mut Canvas, time: f64, events: Vec<egui::Event>| {
        let mut raw = input(time);
        raw.events = events;
        run_frame(&ctx, canvas, raw, &Shown::default()).2
    };
    let none = egui::Modifiers::NONE;
    // The arrow comes on the frame right after the one that opened the field.
    step(&mut canvas, 0.1, Vec::new());
    assert!(step(&mut canvas, 0.2, vec![key(egui::Key::ArrowDown, none), key(egui::Key::Enter, none)]).is_empty());
    assert_eq!(canvas.field.as_ref().map(|field| field.text.as_str()), Some("stop"));
    assert!(step(&mut canvas, 0.3, Vec::new()).is_empty(), "nothing written before Enter");
    // Over the rows, under the text: where the field opened on a double-click on a tab leaves the pointer.
    let over = crate::parts::field_at(&drawn, placed, &kind) + Vec2::new(40.0, 40.0);
    let intents = step(&mut canvas, 0.4, vec![egui::Event::PointerMoved(over), key(egui::Key::Enter, none)]);
    assert_eq!(intents, [Intent::Field { kind, text: "stop".to_owned() }]);
}

/// The arms of a `match` are typed: no list.
#[test]
fn a_match_has_no_list_of_sources() {
    let drawn = drawing(ARMS, &ViewState::default());
    let (_, mut canvas) = canvas_of(&drawn);
    assert!(canvas.edit_part(placed_named(&drawn, "y"), FieldKind::AddArm { structure: "y".to_owned() }, String::new()));
    assert!(canvas.field.as_ref().is_some_and(|field| field.offers.is_none()));
}

/// Surrounding: the sources that the canvas offers for the frame of the function, none named yet.
#[test]
fn surrounding_offers_every_source_that_the_frame_sees() {
    let drawn = drawing(BENCH, &ViewState::default());
    let (_, canvas) = canvas_of(&drawn);
    let seen = vec![Seen { name: "quit".to_owned(), ty: "notifier<bool>".to_owned() }, Seen { name: "x".to_owned(), ty: "f64".to_owned() }];
    assert_eq!(canvas.sources_offered(&seen), ["voltage", "stop", "level", "quit"]);
}

/// The inner right edge of the body of the `for` `ys`, in units: its x, its bottom, and the index of the body.
fn for_edge(drawing: &Drawing) -> (f32, f32, usize) {
    let (index, body) = drawing.bodies.iter().enumerate().find(|(_, body)| body.each).expect("the body of the for");
    let (x, y, width, height) = body.frame;
    ((x + width) as f32 / 100.0, (y + height) as f32 / 100.0, index)
}

/// `big`, a `bool` of the body, dropped 12 above the bottom of the inner right edge: its `until`; 40 above, outside the
/// corner of 24, a `collect`. `v`, an `f64`, takes no `until`.
#[test]
fn a_bool_dropped_in_the_corner_of_a_for_gives_its_until() {
    let drawn = drawing(EACH, &ViewState::default());
    let (right, bottom, body) = for_edge(&drawn);
    let big = drawn.ports.iter().find(|port| port.name == "big" && !port.input).expect("the output big");
    assert_eq!(big.body, body);
    let corner = Pos2::new(right, bottom - 12.0);
    let until = parts::edge_drop(&drawn, (big, None), corner, 6.0, false, &|_| true);
    assert_eq!(until, Some(Intent::AddUntil { structure: "ys".to_owned(), value: Some("big".to_owned()) }));
    let higher = parts::edge_drop(&drawn, (big, None), Pos2::new(right, bottom - 40.0), 6.0, false, &|_| true);
    // `ys` is there: the nearest place is 24 above it, since the bottom is too near under it.
    let ys = drawn.ports.iter().find(|port| port.name == "ys" && !port.input).expect("the output ys");
    let y = Some(super::height_on_the_grid(&drawn, "ys", ys.y as f32 / 100.0) - 24);
    assert_eq!(higher, Some(Intent::AddCollect { structure: "ys".to_owned(), value: "big".to_owned(), last: false, y }));
    let number = drawn.ports.iter().find(|port| port.name == "v" && !port.input && port.body == body).expect("the value v");
    assert!(parts::until_corner(&drawn, number, corner, 6.0, &|_| true).is_none());
}

/// "Take a field ▸" to the right edge: a loop takes out the field, by its path; an arm yields none.
#[test]
fn a_wire_of_a_field_takes_out_that_field() {
    let looping = "labcraft 1\n\nfn main(xs: [Pair]) -> (y: [Pair]) {\n    ys = for v in xs {\n        collect v\n    }\n    y = ys\n}\n";
    let arms = "labcraft 1\n\nfn main(on: bool, v: Pair) -> (y: Pair) {\n    ys = match on {\n        true => yield v\n        false => yield v\n    }\n    y = ys\n}\n";
    for (text, takes) in [(looping, true), (arms, false)] {
        let files = [("main.lcf", text), ("Pair.lct", "labcraft 1\n\ntype Pair = struct { low: f64, high: f64 }\n")];
        let drawn = drawing_of(&files, &ViewState { tabs: true, ..ViewState::default() });
        let v = drawn.ports.iter().find(|port| port.name == "v" && !port.input && (port.body != 0 || !takes)).expect("the value v");
        let out = |field| parts::out_edge(&drawn, (v, field), false, &|_| true);
        assert_eq!(out(Some("low")).is_some(), takes, "{text}");
        let Some(edge) = out(Some("low")) else { continue };
        let drop = parts::edge_drop(&drawn, (v, Some("low")), Pos2::new(edge.x, edge.top), 6.0, false, &|_| true);
        assert!(matches!(&drop, Some(Intent::AddCollect { value, .. }) if value == "v.low"), "{drop:?}");
    }
}

/// In a `for` that holds no node, the corner of the `until` is near the middle of the edge: the edge shows what it makes all the same, a `collect`,
/// a `last` with Alt, and a drop above the corner makes it.
#[test]
fn the_edge_of_a_small_for_shows_what_a_bool_makes() {
    let text = "labcraft 1\n\nfn main(fs: [bool], e: error) -> (er: error, y: [bool]) {\n    er, ys = for f in fs, carry ec = e {\n        next ec = ec\n        collect f\n    }\n    y = ys\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let f = drawn.ports.iter().find(|port| port.name == "f" && !port.input).expect("the value f");
    for (alt, sign) in [(false, parts::Sign::Collect), (true, parts::Sign::Last)] {
        let edge = parts::out_edge(&drawn, (f, None), alt, &|_| true).expect("the edge");
        assert_eq!(edge.sign, sign);
        let drop = parts::edge_drop(&drawn, (f, None), Pos2::new(edge.x, edge.top), 6.0, alt, &|_| true);
        assert!(matches!(drop, Some(Intent::AddCollect { last, y: Some(_), .. }) if last == alt), "{drop:?}");
    }
}

/// A `for` that has its `until`, and a `for parallel`, have no corner.
#[test]
fn a_for_with_an_until_or_parallel_has_no_corner() {
    for text in [EACH.replace("collect v\n", "collect v\n        until big\n"), EACH.replace("for v in xs", "for parallel v in xs")] {
        let drawn = drawing(&text, &ViewState::default());
        let (right, bottom, _) = for_edge(&drawn);
        let big = drawn.ports.iter().find(|port| port.name == "big" && !port.input).expect("the output big");
        assert!(parts::until_corner(&drawn, big, Pos2::new(right, bottom - 12.0), 6.0, &|_| true).is_none(), "{text}");
    }
}

/// The drawing says what "Type…" and "Remove the types" read: the variable of `notifier.new` (spec A.5) and the type it
/// writes; `core.gt`, of numbers of one variable `T` (A.1), writes none; `core.with_unit` has no variable.
#[test]
fn a_call_says_its_type_variables_and_its_types() {
    let drawn = drawing(BENCH, &ViewState::default());
    let quit = &drawn.placed[placed_named(&drawn, "quit")];
    assert_eq!((quit.generics.as_slice(), quit.types.as_slice()), (["T".to_owned()].as_slice(), ["bool".to_owned()].as_slice()));
    let each = drawing(EACH, &ViewState::default());
    let big = &each.placed[placed_named(&each, "big")];
    assert_eq!((big.generics.as_slice(), big.types.len()), (["T".to_owned()].as_slice(), 0));
    let volts = drawing(
        "labcraft 1

use core

fn main(x: f64) -> (y: f64[V]) {
    y = core.with_unit(x, V)
}
",
        &ViewState::default(),
    );
    let y = volts.placed.iter().find(|node| node.holds.is_empty() && node.name == "y").expect("the call core.with_unit");
    assert!(y.generics.is_empty() && y.types.is_empty());
    // The arms of the `events` say so; those of a loop do not.
    assert!(drawn.bodies.iter().filter(|body| !body.arm.is_empty()).all(|body| body.events));
    assert!(drawn.bodies.iter().filter(|body| body.looping).all(|body| !body.events));
}

/// A notifier that an arm waits on and a node reads: a node dropped on its wire goes into the wire to the node, never into
/// the source of the arm, which the arm writes (commands.md 9.2; decision of the owner, 2026-12-09, #666).
#[test]
fn no_node_goes_into_the_source_of_an_arm() {
    let text = "labcraft 1\n\nuse notifier\n\nfn main(quit: notifier<bool>) -> (y: bool, z: bool) {\n    z = notifier.latest(quit)\n    y = events {\n        quit(q) => yield q\n    }\n}\n";
    let drawing = drawing_of(&[("main.lcf", text)], &ViewState::default());
    let wire = drawing
        .groups
        .iter()
        .filter_map(|group| group.wire.as_ref())
        .find(|wire| wire.value == "quit" && wire.arm_sources.iter().any(Option::is_some))
        .unwrap_or_else(|| panic!("no wire of `quit` to the source"));
    let near = |reader: usize| {
        let path = &wire.readers[reader].1;
        let last = path[path.len() - 1];
        Pos2::new(last.0 as f32 / 100.0, last.1 as f32 / 100.0)
    };
    for (reader, source) in wire.arm_sources.iter().enumerate() {
        let found = crate::quick::nearest_entry(wire, Some(near(reader)), |_| true);
        if source.is_some() {
            assert_eq!(found, None);
        } else {
            assert_eq!(found.as_deref(), Some("quit -> z.notifier"));
        }
    }
    assert_eq!(crate::quick::nearest_entry(wire, None, |_| true).as_deref(), Some("quit -> z.notifier"));
}

/// A function of the palette dropped on the wire of the notifier of an arm (#683): the canvas lights nothing and decides
/// nothing; the drop asks `node.add` with `into` that wire, named as the commands name it, `quit -> y.source.quit`
/// (commands.md 9.2), which the command refuses. Dropped on the wire of `quit` to `notifier.latest`, it goes into that one,
/// which `core.add` takes no more than the source: by its type, it falls free (`into` none). `core.add` takes numbers,
/// not a `notifier<bool>`, so the source is asked whatever the function.
#[test]
fn a_drop_on_the_source_of_an_arm_asks_the_command() {
    let text = "labcraft 1\n\nuse notifier\n\nfn main(quit: notifier<bool>) -> (y: bool, z: bool) {\n    z = notifier.latest(quit)\n    y = events {\n        quit(q) => yield q\n    }\n}\n";
    let drawn = drawing_of(&[("main.lcf", text)], &ViewState::default());
    let group = drawn.groups.iter().position(|group| group.wire.as_ref().is_some_and(|wire| wire.value == "quit")).unwrap();
    let wire = drawn.groups[group].wire.as_ref().unwrap();
    // The diagram names the source as the commands do (commands.md 9.2); the other reader is none.
    let mut sources = wire.arm_sources.clone();
    sources.sort();
    assert_eq!(sources, [None, Some("quit -> y.source.quit".to_owned())]);
    let catalog = Arc::new(insertion::Catalog::new(&[add_listed()]));
    let shown = Shown { into_wire: true, ..Shown::default() };
    let select = Theme::Light.color("select.stroke");
    for (reader, source) in wire.arm_sources.iter().enumerate() {
        let ctx = context();
        let mut canvas = Canvas::new();
        canvas.set_drawing(drawn.clone(), false);
        frame(&ctx, &mut canvas, &shown, input(0.0));
        let (zoom, view) = canvas.viewport();
        // The end of the reader, where no other reader runs.
        let path = &wire.readers[reader].1;
        let last = path[path.len() - 1];
        let pointer = canvas.rect.min + (Vec2::new(last.0 as f32, last.1 as f32) / 100.0 - view) * zoom;
        egui::DragAndDrop::set_payload(&ctx, Dragged::new(catalog.clone(), 0));
        let (painted, _, _) = frame_shown(&ctx, &mut canvas, 0.2, vec![egui::Event::PointerMoved(pointer)], &shown);
        let lit = painted.iter().any(|clipped| matches!(&clipped.shape, Painted::Path(path) if path.stroke.color == egui::epaint::ColorMode::Solid(select) && path.stroke.width == 2.0));
        assert!(!lit, "reader {reader}: no wire is lit");
        let release =
            egui::Event::PointerButton { pos: pointer, button: egui::PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE };
        let (_, _, intents) = frame_shown(&ctx, &mut canvas, 0.4, vec![release], &shown);
        let into = intents.iter().find_map(|intent| match intent {
            Intent::Drop { into, .. } => Some(into.clone()),
            _ => None,
        });
        assert_eq!(into, Some(source.clone()), "reader {reader}");
        egui::DragAndDrop::clear_payload(&ctx);
    }
}

/// A wire dropped on the source of an arm is refused with its reason, and writes nothing (diagram editing 2.5); a
/// drag from that terminal starts no wire (#729).
#[test]
fn a_wire_to_the_source_of_an_arm_is_refused_with_its_reason() {
    let text = "labcraft 1\n\nuse notifier\n\nfn main(quit: notifier<bool>, go: notifier<bool>) -> (y: bool, z: bool) {\n    z = notifier.latest(go)\n    y = events {\n        quit(q) => yield q\n    }\n}\n";
    let drawn = drawing_of(&[("main.lcf", text)], &ViewState::default());
    let events = placed_named(&drawn, "y");
    let port = |found: &dyn Fn(&labcraft_diagram::Port) -> bool| {
        let all: Vec<usize> = (0..drawn.ports.len()).filter(|&at| found(&drawn.ports[at])).collect();
        assert_eq!(all.len(), 1, "{all:?}");
        all[0]
    };
    let go = port(&|port| !port.input && port.name == "go");
    let quit = port(&|port| !port.input && port.name == "quit");
    let source = port(&|port| port.input && !port.order && port.placed == Some(events) && port.name.is_empty());
    let why = "the source of an arm is written in the arm: a double-click on its tab, or the context menu, changes it";
    let invalid = Theme::Light.color("mark.invalid");
    let shown = on_wire();
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    canvas.set_drawing(drawn.clone(), false);
    frame(&ctx, &mut canvas, &shown, input(0.0));
    let (zoom, view) = canvas.viewport();
    let min = canvas.rect.min;
    let at = |port: usize| {
        let port = &drawn.ports[port];
        min + (Vec2::new(port.x as f32, port.y as f32) / 100.0 - view) * zoom
    };
    let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    let (from, to) = (at(go), at(source));
    frame_shown(&ctx, &mut canvas, 1.0, vec![egui::Event::PointerMoved(from), button(from, true)], &shown);
    frame_shown(&ctx, &mut canvas, 1.1, vec![egui::Event::PointerMoved(from + (to - from) / 2.0)], &shown);
    let (painted, _, _) = frame_shown(&ctx, &mut canvas, 1.2, vec![egui::Event::PointerMoved(to)], &shown);
    assert_eq!(canvas.wiring.as_ref().map(|wiring| wiring.over), Some(Some(source)));
    let red = |shape: &Painted| match shape {
        Painted::Path(path) => path.stroke.color == egui::epaint::ColorMode::Solid(invalid),
        Painted::LineSegment { stroke, .. } => stroke.color == invalid,
        _ => false,
    };
    assert!(painted.iter().any(|clipped| red(&clipped.shape)), "no wire in `mark.invalid`");
    let (_, _, intents) = frame_shown(&ctx, &mut canvas, 1.3, vec![button(to, false)], &shown);
    assert_eq!(intents, vec![Intent::Say(Said::message(why.to_owned()))]);

    // No wire starts on the source itself.
    assert!(crate::wiring::Wiring::new(&drawn, source, Pos2::ZERO, crate::wiring::State::Dragging).is_none());
    frame_shown(&ctx, &mut canvas, 3.0, vec![egui::Event::PointerMoved(to), button(to, true)], &shown);
    frame_shown(&ctx, &mut canvas, 3.1, vec![egui::Event::PointerMoved(from + (to - from) / 2.0)], &shown);
    let branch = canvas.wiring.as_ref().map(|wiring| wiring.from);
    assert_eq!(branch, Some(quit), "the drag branches the wire of `quit`, which ends there");
    let (_, _, intents) = frame_shown(&ctx, &mut canvas, 3.2, vec![button(from, false)], &shown);
    assert!(!intents.iter().any(|intent| matches!(intent, Intent::Wire { .. })), "{intents:?}");
}

#[test]
fn on_a_stretch_that_the_source_of_an_arm_shares_the_other_reader_is_nearest() {
    let text = "labcraft 1\n\nuse notifier\n\nfn main(quit: notifier<bool>) -> (y: bool, z: bool) {\n    z = notifier.latest(quit)\n    y = events {\n        quit(q) => yield q\n    }\n}\n";
    let drawn = drawing_of(&[("main.lcf", text)], &ViewState::default());
    let wire = drawn.groups.iter().find_map(|group| group.wire.as_ref().filter(|wire| wire.value == "quit")).unwrap();
    let other = wire.arm_sources.iter().position(Option::is_none).unwrap();
    // Both readers leave from the terminal `quit`: at its point, they are as near as each other.
    let start = wire.readers[0].1[0];
    assert!(wire.readers.iter().all(|(_, path)| path[0] == start));
    let at = Pos2::new(start.0 as f32 / 100.0, start.1 as f32 / 100.0);
    assert_eq!(crate::quick::nearest_entry(wire, Some(at), |_| true), wire.entries[other].clone());
    assert!(wire.entries[other].is_some());
}

/// A note beside the pointer, by hand: whole where it is; left of the edge that it would pass; from the left when the canvas is narrower than it.
#[test]
fn a_note_stays_in_the_canvas() {
    let room = egui::Rangef::new(100.0, 400.0);
    for (x, width, from) in [(150.0, 200.0, 150.0), (300.0, 200.0, 200.0), (300.0, 350.0, 100.0)] {
        assert_eq!(super::super::whole_from(room, x, width), from, "{x} {width}");
    }
}
