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
    let until = parts::edge_drop(&drawn, big, corner, 6.0, false, &|_| true);
    assert_eq!(until, Some(Intent::AddUntil { structure: "ys".to_owned(), value: Some("big".to_owned()) }));
    let higher = parts::edge_drop(&drawn, big, Pos2::new(right, bottom - 40.0), 6.0, false, &|_| true);
    assert_eq!(higher, Some(Intent::AddCollect { structure: "ys".to_owned(), value: "big".to_owned(), last: false }));
    let number = drawn.ports.iter().find(|port| port.name == "v" && !port.input && port.body == body).expect("the value v");
    assert!(parts::until_corner(&drawn, number, corner, 6.0, &|_| true).is_none());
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
/// writes; `core.gt`, of numbers of one variable `N` (A.1), writes none; `core.with_unit` has no variable.
#[test]
fn a_call_says_its_type_variables_and_its_types() {
    let drawn = drawing(BENCH, &ViewState::default());
    let quit = &drawn.placed[placed_named(&drawn, "quit")];
    assert_eq!((quit.generics.as_slice(), quit.types.as_slice()), (["T".to_owned()].as_slice(), ["bool".to_owned()].as_slice()));
    let each = drawing(EACH, &ViewState::default());
    let big = &each.placed[placed_named(&each, "big")];
    assert_eq!((big.generics.as_slice(), big.types.len()), (["N".to_owned()].as_slice(), 0));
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
        let found = crate::quick::nearest_entry(wire, Some(near(reader)));
        if source.is_some() {
            assert_eq!(found, None);
        } else {
            assert_eq!(found.as_deref(), Some("quit -> z.notifier"));
        }
    }
    assert_eq!(crate::quick::nearest_entry(wire, None).as_deref(), Some("quit -> z.notifier"));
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
    assert_eq!(crate::quick::nearest_entry(wire, Some(at)), wire.entries[other].clone());
    assert!(wire.entries[other].is_some());
}
