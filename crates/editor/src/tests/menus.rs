//! The context menus of the canvas (notation 2.6, "The context menus"): what each opens on, its groups and their order,
//! what is greyed and what is selected. What is expected is worked out by hand from the table of that section. A test
//! gives no words to the canvas, so that an entry shows as its variant of [`Entry`].

use super::*;
use crate::menu::{Line, Target};

/// `a` feeds `b`, which feeds the output; `c` is beside them.
const THREE: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64, z: f64) {\n    a = core.add(x, 1.0)\n    b = core.mul(a, 2.0)\n    c = core.abs(x)\n    y = b\n    z = c\n}\n";

/// A right click at `at`, in units, the host showing `shown`: the canvas, and what the click asked for.
fn right_click_on(drawn: &Arc<Drawing>, at: Pos2, shown: &Shown) -> (Canvas, Vec<Intent>) {
    let (ctx, mut canvas) = canvas_of(drawn);
    frame_shown(&ctx, &mut canvas, 0.05, Vec::new(), shown);
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed, modifiers: egui::Modifiers::NONE };
    let (_, _, mut intents) = frame_shown(&ctx, &mut canvas, 0.1, vec![egui::Event::PointerMoved(at), button(true)], shown);
    intents.extend(frame_shown(&ctx, &mut canvas, 0.15, vec![button(false)], shown).2);
    (canvas, intents)
}

/// What a right click at `at` is on, and the groups of its menu, nothing being selected before.
pub(super) fn right_clicked(drawn: &Arc<Drawing>, at: Pos2) -> (Target, Vec<Vec<Line>>) {
    let shown = Shown::default();
    let (canvas, _) = right_click_on(drawn, at, &shown);
    let target = canvas.menu.as_ref().unwrap_or_else(|| panic!("no menu at {at:?}")).target.clone();
    (target, canvas.menu_shown())
}

/// The entries of each group, with the value of its name; `!` after one that is greyed.
fn said(groups: &[Vec<Line>]) -> Vec<Vec<String>> {
    let one = |line: &Line| {
        let name = if line.value.is_empty() { format!("{:?}", line.entry) } else { format!("{:?} {}", line.entry, line.value) };
        if line.why.is_some() { name + "!" } else { name }
    };
    groups.iter().map(|group| group.iter().map(one).collect()).collect()
}

/// The groups written as one text each, their entries between commas.
fn groups(texts: &[&str]) -> Vec<Vec<String>> {
    let one = |text: &&str| text.split(", ").filter(|entry| !entry.is_empty()).map(str::to_owned).collect();
    texts.iter().map(one).collect()
}

/// The line of `entry`, in the menu or in its submenus.
fn line_of(groups: &[Vec<Line>], entry: Entry) -> Line {
    fn find(groups: &[Vec<Line>], entry: Entry) -> Option<Line> {
        groups.iter().flatten().find_map(|line| if line.entry == entry { Some(line.clone()) } else { find(&line.inside, entry) })
    }
    find(groups, entry).unwrap_or_else(|| panic!("no {entry:?} in {:?}", said(groups)))
}

const COMMON: &str = "Cut, Copy, Paste, Duplicate, Delete";
const NOTHING_SELECTED: &str = "Cut!, Copy!, Paste, Duplicate!, Delete!";

#[test]
fn the_menu_of_a_node_has_its_entries_the_common_group_and_the_definition() {
    let drawn = drawing(THREE, &ViewState::default());
    let (target, menu) = right_clicked(&drawn, centre_of(&drawn, "a"));
    assert!(matches!(target, Target::Node { arm: None, .. }), "{target:?}");
    let own = "Rename, Label, Type, RemoveTypes!, Arrange!, SurroundWith, Extract";
    assert_eq!(said(&menu), groups(&[own, COMMON, "Definition!"]));
    let surround = line_of(&menu, Entry::SurroundWith);
    assert_eq!(said(&surround.inside), groups(&["Match, Handle, For, Loop, Events"]));
    // Each greyed entry says why.
    assert_eq!(line_of(&menu, Entry::RemoveTypes).why.as_deref(), Some("It writes no type"));
    assert!(line_of(&menu, Entry::Definition).why.is_some_and(|why| why.contains("a primitive of the language")));
    // One node fixed by the file: "Arrange" acts.
    let fixed = drawing(&format!("{THREE}\nlayout {{\n    node a at (200, 40)\n}}\n"), &ViewState::default());
    let (_, menu) = right_clicked(&fixed, centre_of(&fixed, "a"));
    assert_eq!(line_of(&menu, Entry::Arrange).why, None);
}

/// The common group would act on the node while Delete acts on the terminal: the menu of the node is a submenu.
#[test]
fn the_menu_of_a_terminal_has_its_node_in_a_submenu() {
    let drawn = drawing(THREE, &ViewState::default());
    let terminal = drawn.ports.iter().position(|port| port.name == "a.b").unwrap();
    let (target, menu) = right_clicked(&drawn, port_of(&drawn, "a.b", true));
    assert_eq!(target, Target::Port(terminal));
    assert_eq!(said(&menu), groups(&["Constant, StartWire, RemoveConstant, DetachConstant", "OfNode core.add", "Definition!"]));
    let node = line_of(&menu, Entry::OfNode);
    assert_eq!(said(&node.inside), groups(&["Rename, Label, Type, RemoveTypes!, Arrange!, SurroundWith, Extract", COMMON]));
    // On an output, and on an input that holds a wire.
    let (_, menu) = right_clicked(&drawn, port_of(&drawn, "a", false));
    assert_eq!(said(&menu), groups(&["StartWire", "OfNode core.add", "Definition!"]));
    let (_, menu) = right_clicked(&drawn, port_of(&drawn, "b.a", true));
    assert_eq!(said(&menu), groups(&["Constant, StartWire", "OfNode core.mul", "Definition!"]));
}

/// The terminal of a carry is a terminal: its own entries, then the loop in a submenu. The header of the loop has the menu
/// of the loop.
#[test]
fn the_terminal_of_a_part_has_its_entries_then_its_structure() {
    let text = "labcraft 1\n\nuse core\n\nfn main(xs: [f64], k: f64) -> (y: f64) {\n    n, y = for x in xs, carry n = k {\n        t = core.add(x, n)\n        next n = t\n        last t\n    }\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let carry = drawn.ports.iter().find(|port| port.frame && port.part == "carry n" && !port.input).unwrap();
    let (_, menu) = right_clicked(&drawn, Pos2::new(carry.x as f32, carry.y as f32) / 100.0);
    assert_eq!(said(&menu[..1]), groups(&["Constant, StartWire, MakeNotch, Type, RemoveCarry n"]));
    let own = "AddCarry, AddClause, AddUntil, Parallel!, Rename, Label, Arrange!, RemoveSize!, SurroundWith, Extract";
    let node = line_of(&menu, Entry::OfNode);
    assert_eq!((node.value.as_str(), said(&node.inside)), ("for", groups(&[own, COMMON])));
    let placed = drawn.placed.iter().find(|placed| placed.name == "n").unwrap();
    let header = Pos2::new(placed.x as f32, placed.y as f32) / 100.0 + Vec2::new(60.0, 8.0);
    let (target, menu) = right_clicked(&drawn, header);
    assert!(matches!(target, Target::Node { .. }), "{target:?}");
    assert_eq!(said(&menu), groups(&[own, COMMON, ""]));
}

/// What a structure has but cannot do now is greyed: a `for parallel` takes no carry and no `until`, a `match` of one arm
/// keeps it.
#[test]
fn a_structure_greys_what_it_cannot_do() {
    let parallel = "labcraft 1\n\nuse core\n\nfn main(xs: [f64]) -> (all: [f64]) {\n    all = for parallel x in xs {\n        t = core.abs(x)\n        collect t\n    }\n}\n";
    let drawn = drawing(parallel, &ViewState::default());
    let header = |name: &str, drawn: &Drawing| {
        let placed = drawn.placed.iter().find(|placed| placed.name == name).unwrap();
        Pos2::new(placed.x as f32, placed.y as f32) / 100.0 + Vec2::new(60.0, 8.0)
    };
    let (_, menu) = right_clicked(&drawn, header("all", &drawn));
    assert_eq!(said(&menu)[0][..4], groups(&["AddCarry!, AddClause, AddUntil!, Parallel"])[0]);
    let one = "labcraft 1\n\nfn main(n: i32) -> (y: f64) {\n    y = match n {\n        _ => yield 1.0\n    }\n}\n";
    let drawn = drawing(one, &ViewState { tabs: true, ..ViewState::default() });
    let (_, menu) = right_clicked(&drawn, header("y", &drawn));
    assert_eq!(said(&menu)[0][..3], groups(&["AddArm, EditPatterns other, RemoveArm other!"])[0]);
}

#[test]
fn a_right_click_on_a_node_selected_with_others_keeps_the_three() {
    let drawn = drawing(THREE, &ViewState::default());
    let shown = showing(&selecting(&["a", "b", "c"], &[], &[]));
    let (canvas, intents) = right_click_on(&drawn, centre_of(&drawn, "b"), &shown);
    assert!(intents.iter().all(|intent| !matches!(intent, Intent::Select(_))), "the selection stays: {intents:?}");
    assert_eq!(canvas.menu.as_ref().unwrap().target, Target::Nodes);
    assert_eq!(said(&canvas.menu_shown()), groups(&["Arrange!, SurroundWith, Extract", COMMON]));
    // On a node out of the selection, that node alone.
    let shown = showing(&selecting(&["a", "b"], &[], &[]));
    let (canvas, intents) = right_click_on(&drawn, centre_of(&drawn, "c"), &shown);
    assert!(intents.contains(&selecting(&["c"], &[], &[])), "{intents:?}");
    assert!(matches!(canvas.menu.unwrap().target, Target::Node { .. }));
}

/// A wire of one reader has its menu. A branch alone goes by `Delete`; with the whole wire selected before, "Remove this
/// branch" is there, and `Delete` takes the wire.
#[test]
fn the_menu_of_a_wire_has_its_branch_when_the_whole_wire_is_selected() {
    let drawn = drawing(THREE, &ViewState::default());
    let between = |from: &str, to: &str| {
        let (from, to) = (port_of(&drawn, from, false), port_of(&drawn, to, true));
        Pos2::new(to.x - 8.0, if from.y == to.y { from.y } else { to.y })
    };
    let (target, menu) = right_clicked(&drawn, between("a", "b.a"));
    assert!(matches!(target, Target::Wire { .. }), "{target:?}");
    assert_eq!(said(&menu), groups(&["ArrangeWire!", "Cut!, Copy!, Paste, Duplicate!, Delete"]));
    // The branch of `x` that goes to `c`, alone, then with the whole wire selected.
    let (canvas, intents) = right_click_on(&drawn, between("x", "c.x"), &Shown::default());
    let branch = WireName::new("x -> c.x");
    assert!(intents.contains(&selecting(&[], std::slice::from_ref(&branch), &[])), "{intents:?}");
    assert_eq!(said(&canvas.menu_shown())[0], groups(&["ArrangeWire!"])[0]);
    let whole = showing(&selecting(&[], &[WireName::new("x -> a.a"), branch], &[]));
    let (canvas, _) = right_click_on(&drawn, between("x", "c.x"), &whole);
    assert_eq!(said(&canvas.menu_shown())[0], groups(&["ArrangeWire!, RemoveThisBranch c"])[0]);
}

#[test]
fn a_terminal_of_the_frame_and_its_edge_have_their_menus() {
    let drawn = drawing(THREE, &ViewState::default());
    let (target, menu) = right_clicked(&drawn, port_of(&drawn, "x", false));
    assert!(matches!(target, Target::Terminal(_)), "{target:?}");
    let own = "Rename, Type, Default, MakeRequired!, OnPanel, RemovePlace!, AddInput, AddOutput";
    let common = "Cut!, Copy!, Paste, Duplicate!, Delete";
    assert_eq!(said(&menu), groups(&[own, common]));
    let (_, menu) = right_clicked(&drawn, port_of(&drawn, "output y", true));
    assert_eq!(said(&menu), groups(&["Rename, Type, OnPanel, RemovePlace!, AddInput, AddOutput", common]));
    let (x, y, _, height) = drawn.bodies[0].frame;
    let edge = Pos2::new(x as f32, (y + height) as f32 - 1000.0) / 100.0;
    let (target, menu) = right_clicked(&drawn, edge);
    assert_eq!(target, Target::Edge);
    assert_eq!(said(&menu), groups(&["AddInput, AddOutput, RemoveSize!", NOTHING_SELECTED]));
}

/// The empty canvas, on `menu`: what was selected no longer is, as after a click, and only `Paste` of the common group acts.
#[test]
fn the_menu_of_the_empty_canvas_clears_the_selection() {
    let drawn = drawing(THREE, &ViewState::default());
    let shown = Shown { right_click_menu: true, ..showing(&selecting(&["a"], &[], &[])) };
    let at = Pos2::new(2.0, 500.0);
    let (canvas, intents) = right_click_on(&drawn, at, &shown);
    assert!(intents.contains(&selecting(&[], &[], &[])), "{intents:?}");
    assert_eq!(said(&canvas.menu_shown()), groups(&["AddNode, SelectAll, Arrange, Fit", NOTHING_SELECTED]));
    // On `list`, the list of quick insertion, and the selection goes too.
    let shown = showing(&selecting(&["a"], &[], &[]));
    let (canvas, intents) = right_click_on(&drawn, at, &shown);
    assert!(canvas.menu.is_none() && intents.contains(&selecting(&[], &[], &[])), "{intents:?}");
    assert!(intents.iter().any(|intent| matches!(intent, Intent::QuickInsert(_))), "{intents:?}");
}

/// A function that is only read: what edits is greyed and says so; `Copy` and "Go to definition" act.
#[test]
fn a_function_only_read_greys_what_edits() {
    let drawn = drawing_of(&[("main.lcf", BLOCK_MAIN), ("g.lcf", BLOCK_CALLEE)], &ViewState::default());
    let shown = Shown { read_only: Some("read only"), right_click_menu: true, ..Shown::default() };
    let (canvas, _) = right_click_on(&drawn, centre_of(&drawn, "r"), &shown);
    let menu = canvas.menu_shown();
    let acts: Vec<Entry> = menu.iter().flatten().filter(|line| line.why.is_none()).map(|line| line.entry).collect();
    assert_eq!(acts, [Entry::Copy, Entry::Definition]);
    assert_eq!(line_of(&menu, Entry::Rename).why.as_deref(), Some("read only"));
    // The submenu of the node of a terminal opens, for its `Copy`.
    let (canvas, _) = right_click_on(&drawn, port_of(&drawn, "r.x", true), &shown);
    let menu = canvas.menu_shown();
    assert_eq!((line_of(&menu, Entry::OfNode).why, line_of(&menu, Entry::Copy).why), (None, None));
    assert_eq!(line_of(&menu, Entry::StartWire).why.as_deref(), Some("read only"));
    let (canvas, _) = right_click_on(&drawn, Pos2::new(2.0, 500.0), &shown);
    let menu = canvas.menu_shown();
    let acts: Vec<Entry> = menu.iter().flatten().filter(|line| line.why.is_none()).map(|line| line.entry).collect();
    assert_eq!(acts, [Entry::SelectAll, Entry::Fit]);
}

/// "Arrange" acts on a node when all that the file fixes of it is the route of its open wire, which `layout.arrange` makes
/// straight again (commands.md 9.1).
#[test]
fn arrange_acts_on_a_node_whose_open_wire_has_bends() {
    let open = |via: &str| format!("{THREE}\nlayout {{\n    wire b -> ?{via} at (700, 300)\n}}\n");
    for (via, acts) in [("", false), (" via (600, 260) (600, 300)", true)] {
        let drawn = drawing(&open(via), &ViewState::default());
        let (_, menu) = right_clicked(&drawn, centre_of(&drawn, "b"));
        assert_eq!(line_of(&menu, Entry::Arrange).why.is_none(), acts, "{via}");
        let (_, menu) = right_clicked(&drawn, centre_of(&drawn, "c"));
        assert!(line_of(&menu, Entry::Arrange).why.is_some(), "its neighbour");
    }
}

/// A menu closed with nothing chosen is forgotten, and Escape, which closed it, changes nothing else.
#[test]
fn a_menu_closed_is_forgotten() {
    let drawn = drawing(THREE, &ViewState::default());
    let (ctx, mut canvas) = canvas_of(&drawn);
    let shown = Shown::default();
    let at = port_of(&drawn, "a.b", true);
    frame_shown(&ctx, &mut canvas, 0.05, Vec::new(), &shown);
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed, modifiers: egui::Modifiers::NONE };
    frame_shown(&ctx, &mut canvas, 0.1, vec![egui::Event::PointerMoved(at), button(true)], &shown);
    for time in [0.15, 0.2, 0.25] {
        let events = if time < 0.2 { vec![button(false)] } else { Vec::new() };
        frame_shown(&ctx, &mut canvas, time, events, &shown);
        assert!(canvas.menu.is_some(), "open at {time}");
    }
    let escape = |pressed| egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE };
    frame_shown(&ctx, &mut canvas, 0.3, vec![escape(true)], &shown);
    frame_shown(&ctx, &mut canvas, 0.35, vec![escape(false)], &shown);
    frame_shown(&ctx, &mut canvas, 0.4, Vec::new(), &shown);
    assert!(canvas.menu.is_none());
    assert_eq!(canvas.port_focus, drawn.ports.iter().position(|port| port.name == "a.b"));
}

/// A right click is on what a click there would take: on a grid of points over nodes, constants, wires, an open wire, notches
/// and the terminals of a loop, at 100 % and at a small zoom, both select the same thing or give the same thing the focus.
#[test]
fn a_right_click_takes_what_a_click_takes() {
    let text = "labcraft 1\n\nuse core\n\nfn main(xs: [f64], k: f64) -> (y: f64) {\n    a = core.add(k, 1.5)\n    s, y = for x in xs, carry s = a {\n        t = core.mul(x, k)\n        next s = core.add(s, t)\n        last t\n    }\n}\n\nlayout {\n    wire a -> ? at (200, 300)\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let shown = Shown { right_click_menu: true, ..Shown::default() };
    // One context for all, whose fonts take the time; each press comes long after the last one.
    let (ctx, _) = canvas_of(&drawn);
    let mut now = 0.0;
    let mut taken = |at: Pos2, zoom: f32, by: egui::PointerButton| {
        now += 10.0;
        let mut canvas = Canvas::new();
        canvas.set_drawing(drawn.clone(), false);
        canvas.set_viewport(zoom, Vec2::ZERO);
        let at = (at.to_vec2() * zoom).to_pos2();
        frame_shown(&ctx, &mut canvas, now, Vec::new(), &shown);
        let button = |pressed| egui::Event::PointerButton { pos: at, button: by, pressed, modifiers: egui::Modifiers::NONE };
        let mut intents = frame_shown(&ctx, &mut canvas, now + 0.05, vec![egui::Event::PointerMoved(at), button(true)], &shown).2;
        intents.extend(frame_shown(&ctx, &mut canvas, now + 0.1, vec![button(false)], &shown).2);
        let selected = intents.into_iter().rev().find_map(|intent| if let Intent::Select(selection) = intent { Some(selection) } else { None });
        format!("{:?} port {:?} open {:?} notch {:?}", selected.unwrap_or_default(), canvas.port_focus, canvas.open_focus, canvas.notch_focus)
    };
    let (x, y, width, height) = drawn.bodies[0].frame;
    let steps = |from: i64, length: i64, step: usize| (from / 100 - 20..(from + length) / 100 + 20).step_by(step);
    let mut found = std::collections::BTreeSet::new();
    let mut apart = Vec::new();
    for (zoom, across, down) in [(1.0, 13, 7), (0.4, 31, 11)] {
        for x in steps(x, width, across) {
            for y in steps(y, height, down) {
                let at = Pos2::new(x as f32, y as f32);
                let (click, right_click) = (taken(at, zoom, egui::PointerButton::Primary), taken(at, zoom, egui::PointerButton::Secondary));
                if click != right_click {
                    apart.push(format!("{at:?} at {zoom}\n  click       {click}\n  right click {right_click}"));
                }
                found.insert(click);
            }
        }
    }
    assert!(apart.is_empty(), "{} points apart:\n{}", apart.len(), apart.join("\n"));
    assert!(found.len() > 15, "the grid is over enough things: {}", found.len());
}

/// The keys shown are those that do what the entry does: the terminal right-clicked has the focus, so in the submenu of its
/// node only F2 does. A notch takes no focus, so its "Start a wire" shows none.
#[test]
fn the_submenu_of_a_node_shows_only_the_key_that_acts_on_it() {
    let drawn = drawing(THREE, &ViewState::default());
    let (_, menu) = right_clicked(&drawn, port_of(&drawn, "a.b", true));
    assert_eq!(line_of(&menu, Entry::RemoveConstant).key, Some(Entry::Delete));
    let inside = line_of(&menu, Entry::OfNode).inside;
    let keyed: Vec<Entry> = inside.iter().flatten().filter_map(|line| line.key).collect();
    assert_eq!(keyed, [Entry::Rename]);
    // On the node itself, each its own.
    let (_, menu) = right_clicked(&drawn, centre_of(&drawn, "a"));
    assert_eq!((line_of(&menu, Entry::Delete).key, line_of(&menu, Entry::Arrange).key), (Some(Entry::Delete), Some(Entry::Arrange)));
    let text = "labcraft 1\n\nuse core\n\nfn main(n: i32, k: f64) -> (y: f64) {\n    y = match n {\n        0 => yield 1.0\n        _ => {\n            t = core.abs(k)\n            yield t\n        }\n    }\n}\n\nlayout {\n    wire k -> y via (40, 200) (40, 220)\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let notch = drawn.ports.iter().find(|port| crate::wiring::is_notch(&drawn, port) && port.caption == "k").unwrap();
    let (_, menu) = right_clicked(&drawn, crate::wiring::centre(notch));
    assert_eq!(line_of(&menu, Entry::StartWire).key, None);
}

/// Nodes of two frames are not copied together (commands.md 6.7): the entries say so. `Delete` takes them.
#[test]
fn nodes_of_two_frames_are_not_copied() {
    let text = "labcraft 1\n\nuse core\n\nfn main(xs: [f64], k: f64) -> (y: f64) {\n    a = core.abs(k)\n    y = for x in xs {\n        t = core.add(x, a)\n        last t\n    }\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let shown = showing(&selecting(&["a", "t"], &[], &[]));
    let (canvas, _) = right_click_on(&drawn, centre_of(&drawn, "a"), &shown);
    let menu = canvas.menu_shown();
    assert_eq!(said(&menu), groups(&["Arrange!, SurroundWith!, Extract!", "Cut!, Copy!, Paste, Duplicate!, Delete"]));
    assert!(line_of(&menu, Entry::Copy).why.is_some_and(|why| why.contains("in one frame")));
}

/// "Arrange" removes the route of a wire between two nodes selected: that of another branch of the same value is no reason.
#[test]
fn arrange_reads_the_route_of_each_branch() {
    let text = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64, z: f64) {\n    a = core.abs(x)\n    b = core.neg(a)\n    c = core.neg(a)\n    y = b\n    z = c\n}\n\nlayout {\n    wire a -> c.x via (300, 200) (300, 260)\n}\n";
    let drawn = drawing(text, &ViewState::default());
    for (nodes, acts) in [(["a", "b"], false), (["a", "c"], true)] {
        let (canvas, _) = right_click_on(&drawn, centre_of(&drawn, "a"), &showing(&selecting(&nodes, &[], &[])));
        assert_eq!(line_of(&canvas.menu_shown(), Entry::Arrange).why.is_none(), acts, "{nodes:?}");
    }
}

/// The menu of a terminal of the frame acts on it alone: of two selected, the one right-clicked stays.
#[test]
fn a_terminal_of_the_frame_is_selected_alone() {
    let drawn = drawing(THREE, &ViewState::default());
    let both = ["input x", "output y"];
    let (_, intents) = right_click_on(&drawn, port_of(&drawn, "x", false), &showing(&selecting(&[], &[], &both)));
    assert!(intents.contains(&selecting(&[], &[], &both[..1])), "{intents:?}");
}

/// While nodes glide they are drawn away from their place: a right click where the drawing has nothing opens nothing, and
/// keeps the selection.
#[test]
fn a_right_click_while_nodes_glide_opens_no_list() {
    let (ctx, mut canvas) = canvas_of(&drawing(THREE, &ViewState::default()));
    let moved = drawing(&format!("{THREE}\nlayout {{\n    node c at (900, 700)\n}}\n"), &ViewState::default());
    canvas.set_drawing(moved, true);
    let shown = showing(&selecting(&["a"], &[], &[]));
    frame_shown(&ctx, &mut canvas, 1.0, Vec::new(), &shown);
    let at = Pos2::new(2.0, 500.0);
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed, modifiers: egui::Modifiers::NONE };
    let mut intents = frame_shown(&ctx, &mut canvas, 1.01, vec![egui::Event::PointerMoved(at), button(true)], &shown).2;
    intents.extend(frame_shown(&ctx, &mut canvas, 1.02, vec![button(false)], &shown).2);
    assert!(canvas.gliding(), "the click came during the glide");
    assert!(intents.is_empty() && canvas.menu.is_none(), "{intents:?}");
}

/// A constant clicked while a node was selected takes the focus once the host answers, but not after a right click elsewhere.
#[test]
fn a_right_click_forgets_the_focus_that_the_last_click_was_to_give() {
    let drawn = drawing(THREE, &ViewState::default());
    let (ctx, mut canvas) = canvas_of(&drawn);
    let selected = showing(&selecting(&["c"], &[], &[]));
    frame_shown(&ctx, &mut canvas, 0.05, Vec::new(), &selected);
    let mut press = |at: Pos2, button: egui::PointerButton, time: f64| {
        let event = |pressed| egui::Event::PointerButton { pos: at, button, pressed, modifiers: egui::Modifiers::NONE };
        frame_shown(&ctx, &mut canvas, time, vec![egui::Event::PointerMoved(at), event(true)], &selected);
        frame_shown(&ctx, &mut canvas, time + 0.05, vec![event(false)], &selected);
    };
    press(port_of(&drawn, "a.b", true), egui::PointerButton::Primary, 0.1);
    let (x, y, _, height) = drawn.bodies[0].frame;
    press(Pos2::new(x as f32, (y + height) as f32 - 1000.0) / 100.0, egui::PointerButton::Secondary, 1.0);
    // The host answers: nothing is selected.
    frame_shown(&ctx, &mut canvas, 1.2, Vec::new(), &Shown::default());
    assert_eq!(canvas.port_focus, None);
}

/// F12 on the canvas: the function of the one call selected, or of the call whose terminal has the focus.
#[test]
fn the_definition_is_that_of_the_one_call_selected() {
    let drawn = drawing_of(&[("main.lcf", BLOCK_MAIN), ("g.lcf", BLOCK_CALLEE)], &ViewState::default());
    let (_, canvas) = canvas_of(&drawn);
    let of = |canvas: &Canvas, nodes: &[&str]| canvas.definition_of(&showing(&selecting(nodes, &[], &[])).selection);
    assert_eq!(of(&canvas, &["r"]), Ok("g".to_owned()));
    assert_eq!(of(&canvas, &[]), Err(NO_CALL));
    let (canvas, _) = right_click_on(&drawn, port_of(&drawn, "r.x", true), &Shown::default());
    assert_eq!(of(&canvas, &[]), Ok("g".to_owned()));
    let (_, canvas) = canvas_of(&drawing(THREE, &ViewState::default()));
    assert_eq!(of(&canvas, &["a", "b"]), Err(NO_CALL));
    assert!(of(&canvas, &["a"]).is_err_and(|why| why.contains("a primitive of the language")));
}
