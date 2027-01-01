//! The context menus of the canvas (notation 2.6, "The context menus"): what each opens on, its groups and their order,
//! what is greyed and what is selected. What is expected is worked out by hand from the table of that section. A test
//! gives no words to the canvas, so that an entry shows as its variant of [`Entry`].

use super::*;
use crate::menu::{Line, Target};
use kit_i18n::says;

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
    assert_eq!(said(&menu), groups(&[own, COMMON, "Definition!, Uses, Help"]));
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
    assert_eq!(said(&menu), groups(&["AddNode, Constant, StartWire, RemoveConstant, DetachConstant", "OfNode core.add", "Definition!, Uses, Help"]));
    let node = line_of(&menu, Entry::OfNode);
    assert_eq!(said(&node.inside), groups(&["Rename, Label, Type, RemoveTypes!, Arrange!, SurroundWith, Extract", COMMON]));
    // On an output, and on an input that holds a wire.
    let (_, menu) = right_clicked(&drawn, port_of(&drawn, "a", false));
    assert_eq!(said(&menu), groups(&["AddNode, StartWire", "OfNode core.add", "Definition!, Uses, Help"]));
    let (_, menu) = right_clicked(&drawn, port_of(&drawn, "b.a", true));
    assert_eq!(said(&menu), groups(&["AddNode, Constant, StartWire", "OfNode core.mul", "Definition!, Uses, Help"]));
}

/// The terminals of a carry are terminals: their own entries, then the loop in a submenu; the one outside, where the initial
/// value enters, takes a constant. The header of the loop has the menu of the loop.
#[test]
fn the_terminal_of_a_part_has_its_entries_then_its_structure() {
    let text = "labcraft 1\n\nuse core\n\nfn main(xs: [f64], k: f64) -> (y: f64) {\n    n, y = for x in xs, carry n = k {\n        t = core.add(x, n)\n        next n = t\n        last t\n    }\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let carry = drawn.ports.iter().find(|port| port.frame && port.part == "carry n" && !port.input).unwrap();
    let (_, menu) = right_clicked(&drawn, Pos2::new(carry.x as f32, carry.y as f32) / 100.0);
    assert_eq!(said(&menu[..1]), groups(&["AddNode, StartWire, MakeNotch, Type, RemoveCarry n"]));
    let initial = &drawn.ports[carry.facing.unwrap()];
    let (_, menu) = right_clicked(&drawn, Pos2::new(initial.x as f32, initial.y as f32) / 100.0);
    assert_eq!(said(&menu[..1]), groups(&["AddNode, Constant, StartWire, MakeNotch, Type, RemoveCarry n"]));
    let own = "AddCarry, AddClause, AddUntil, Parallel!, Rename, Label, Arrange!, RemoveSize!, SurroundWith, Extract";
    let node = line_of(&menu, Entry::OfNode);
    assert_eq!((node.value.as_str(), said(&node.inside)), ("for", groups(&[own, COMMON])));
    let placed = drawn.placed.iter().find(|placed| placed.name == "n").unwrap();
    let header = Pos2::new(placed.x as f32, placed.y as f32) / 100.0 + Vec2::new(60.0, 8.0);
    let (target, menu) = right_clicked(&drawn, header);
    assert!(matches!(target, Target::Node { .. }), "{target:?}");
    assert_eq!(said(&menu), groups(&[own, COMMON, "Help"]));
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
    assert_eq!(said(&canvas.menu_shown()), groups(&["Arrange!, SurroundWith, Extract", COMMON, "Help"]));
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
    assert_eq!(said(&menu), groups(&["InsertNode, BranchToNode, ArrangeWire!", "Cut!, Copy!, Paste, Duplicate!, Delete", "Help"]));
    // The branch of `x` that goes to `c`, alone, then with the whole wire selected.
    let (canvas, intents) = right_click_on(&drawn, between("x", "c.x"), &Shown::default());
    let branch = WireName::new("x -> c.x");
    assert!(intents.contains(&selecting(&[], std::slice::from_ref(&branch), &[])), "{intents:?}");
    assert_eq!(said(&canvas.menu_shown())[0], groups(&["InsertNode, BranchToNode, ArrangeWire!"])[0]);
    let whole = showing(&selecting(&[], &[WireName::new("x -> a.a"), branch], &[]));
    let (canvas, _) = right_click_on(&drawn, between("x", "c.x"), &whole);
    assert_eq!(said(&canvas.menu_shown())[0], groups(&["InsertNode, BranchToNode, ArrangeWire!, RemoveThisBranch c"])[0]);
}

#[test]
fn a_terminal_of_the_frame_and_its_edge_have_their_menus() {
    let drawn = drawing(THREE, &ViewState::default());
    let (target, menu) = right_clicked(&drawn, port_of(&drawn, "x", false));
    assert!(matches!(target, Target::Terminal(_)), "{target:?}");
    let own = "AddNode, Rename, Type, Default, MakeRequired!, OnPanel, RemovePlace!, AddInput, AddOutput";
    let common = "Cut!, Copy!, Paste, Duplicate!, Delete";
    assert_eq!(said(&menu), groups(&[own, common, "Help"]));
    let (_, menu) = right_clicked(&drawn, port_of(&drawn, "output y", true));
    assert_eq!(said(&menu), groups(&["AddNode, Rename, Type, OnPanel, RemovePlace!, AddInput, AddOutput", common, "Help"]));
    let (x, y, _, height) = drawn.bodies[0].frame;
    let edge = Pos2::new(x as f32, (y + height) as f32 - 1000.0) / 100.0;
    let (target, menu) = right_clicked(&drawn, edge);
    assert_eq!(target, Target::Edge);
    assert_eq!(said(&menu), groups(&["AddInput, AddOutput, RemoveSize!", NOTHING_SELECTED, "Help"]));
}

/// The catalog of one function `f`, whose input `a` and output `b` are of these types.
fn catalog_of(input: &str, output: &str) -> Arc<insertion::Catalog> {
    let slot = |name: &str, ty: &str| serde_json::json!({ "name": name, "type": ty, "fit": { "base": ty } });
    let typed = serde_json::json!({ "inputs": [slot("a", input)], "outputs": [slot("b", output)] });
    let listed =
        insertion::Listed { name: "f".to_owned(), kind: "function".to_owned(), typed: serde_json::from_value(typed).unwrap(), ..Default::default() };
    Arc::new(insertion::Catalog::new(&[listed]))
}

/// "Add a node…", "Insert a node…" and "Branch to a new node…" are greyed, and say why, when nothing in the catalog fits:
/// here `f(string) -> bool`, then `f(bool) -> string`, on the boolean from `a` to `y`. Nothing is greyed before the catalog comes.
#[test]
fn an_entry_that_would_open_an_empty_list_is_greyed() {
    let text = "labcraft 1\n\nuse core\n\nfn main(on: bool) -> (y: f64) {\n    a = core.not(on)\n    y = core.select(a, 1.0, 2.0)\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let (output, input) = (port_of(&drawn, "a", false), port_of(&drawn, "y.condition", true));
    let wire = port_of(&drawn, "y.condition", true) - Vec2::new(8.0, 0.0);
    let (takes, gives, into) = ("No node takes this value", "No node gives this input its value", "No node goes into this wire");
    for (catalog, expected) in [
        (catalog_of("string", "bool"), [Some(takes), None, Some(into), Some(takes)]),
        (catalog_of("bool", "string"), [None, Some(gives), Some(into), None]),
        (catalog_of("bool", "bool"), [None; 4]),
        (Arc::default(), [None; 4]),
    ] {
        let shown = Shown { catalog, ..Shown::default() };
        let why = |at: Pos2, entry: Entry| line_of(&right_click_on(&drawn, at, &shown).0.menu_shown(), entry).why;
        let found = [why(output, Entry::AddNode), why(input, Entry::AddNode), why(wire, Entry::InsertNode), why(wire, Entry::BranchToNode)];
        assert_eq!(found.each_ref().map(Option::as_deref), expected);
    }
}

/// Space shows beside what it does too: on the terminal, which has the focus, and on the wire, which is selected; not on a
/// terminal of the frame, where it opens the whole list. `after:` carries no value: no entry.
#[test]
fn the_entries_that_add_a_node_show_the_key_that_does_the_same() {
    let drawn = drawing(THREE, &ViewState::default());
    let key = |at: Pos2, entry: Entry| line_of(&right_clicked(&drawn, at).1, entry).key;
    assert_eq!(key(port_of(&drawn, "a", false), Entry::AddNode), Some(Entry::AddNode));
    assert_eq!(key(port_of(&drawn, "x", false), Entry::AddNode), None);
    let wire = port_of(&drawn, "b.a", true) - Vec2::new(8.0, 0.0);
    assert_eq!((key(wire, Entry::InsertNode), key(wire, Entry::BranchToNode)), (Some(Entry::AddNode), Some(Entry::BranchToNode)));
    // Selected with a node, Space opens the whole list.
    let whole = [WireName::new("a -> b.a")];
    let with_a_node = showing(&selecting(&["c"], &whole, &[]));
    let menu = right_click_on(&drawn, wire, &with_a_node).0.menu_shown();
    assert_eq!(line_of(&menu, Entry::InsertNode).key, None);

    let ordered = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    a = core.abs(x)\n    y = core.neg(x, after: a)\n}\n";
    let drawn = drawing(ordered, &ViewState::default());
    let order = drawn.ports.iter().find(|port| port.input && port.order).unwrap();
    let (_, menu) = right_clicked(&drawn, crate::wiring::centre(order));
    assert!(menu.iter().flatten().all(|line| line.entry != Entry::AddNode), "{:?}", said(&menu));
}

/// The middle of the last segment of the wire that `layout` names `name`, and its group.
pub(super) fn on_wire_named(drawn: &Drawing, name: &str) -> (Pos2, usize) {
    let found = drawn.groups.iter().enumerate().find_map(|(group, found)| {
        let wire = found.wire.as_ref()?;
        let rank = wire.entries.iter().position(|entry| entry.as_deref() == Some(name))?;
        let path = &wire.readers[rank].1;
        let (from, to) = (path[path.len() - 2], path[path.len() - 1]);
        Some((Pos2::new((from.0 + to.0) as f32, (from.1 + to.1) as f32) / 200.0, group))
    });
    let names = || drawn.groups.iter().filter_map(|group| Some(group.wire.as_ref()?.entries.clone())).collect::<Vec<_>>();
    found.unwrap_or_else(|| panic!("no wire `{name}`: {:?}", names()))
}

/// `k` enters the loop `y` and is read there; `s` is what the loop carries.
const CARRIED: &str = "labcraft 1\n\nuse core\n\nfn main(xs: [f64], k: f64) -> (y: f64) {\n    y = for x in xs, carry acc = 0.0 {\n        t = core.mul(x, k)\n        s = core.add(acc, t)\n        next acc = s\n    }\n}\n";

/// A wire that `node.add` refuses in `into` (commands.md 9.2) greys "Insert a node…": to the `next` of a carry, and to the
/// edge of a structure, which no command names. The wire inside, from the notch, is a wire as the others.
#[test]
fn a_node_goes_into_the_wires_that_the_command_takes() {
    let drawn = drawing(CARRIED, &ViewState::default());
    for (wire, into) in [("s -> y.acc", None), ("k -> y.k", None), ("k -> t.b", Some("k -> t.b")), ("t -> s.b", Some("t -> s.b"))] {
        let (at, group) = on_wire_named(&drawn, wire);
        let (canvas, _) = right_click_on(&drawn, at, &Shown::default());
        let menu = canvas.menu_shown();
        assert_eq!(line_of(&menu, Entry::InsertNode).why.is_none(), into.is_some(), "{wire}");
        assert_eq!(line_of(&menu, Entry::BranchToNode).why, None, "{wire}");
        let quick = canvas.quick_into(&drawn, canvas.asked_found.as_ref().unwrap_or(&canvas.found), group, at);
        let name = quick.map(|quick| match quick.source {
            Source::Wire { name, .. } => name,
            other => panic!("{other:?}"),
        });
        assert_eq!(name.as_deref(), into, "{wire}");
        // A drop from the `Palette` asks the command, which refuses it and says why.
        let dropped = canvas.dragged_over(&Dragged::new(catalog_of("f64", "f64"), 0), at, Some(group), true).unwrap();
        assert_eq!((dropped.name.as_str(), dropped.source), (wire, false));
    }
}

/// A node before an input, when the point beside it is in a structure whose value the input reads, goes in the frame of the
/// input, placed automatically: from inside the structure, it would give the input nothing.
#[test]
fn a_node_before_an_input_stays_out_of_the_structure_beside_it() {
    let text = CARRIED.replace("-> (y: f64)", "-> (z: f64)").replace("next acc = s\n    }\n", "next acc = s\n    }\n    z = core.abs(y)\n");
    let drawn = drawing(&text, &ViewState::default());
    let port = drawn.ports.iter().position(|port| port.input && port.name.starts_with("z.")).unwrap();
    let at = crate::wiring::centre(&drawn.ports[port]);
    let (canvas, _) = right_click_on(&drawn, at, &Shown::default());
    let (under, _) = canvas.frame_under(&drawn, &|_| true, at - Vec2::new(144.0, 0.0));
    assert_eq!(under.inside.as_deref(), Some("y"), "the point beside the input is in the loop");
    let quick = canvas.quick_from(&drawn, &|_| true, port).unwrap();
    assert_eq!((quick.within.inside, quick.at), (None, None));
}

/// A branch leaves a vertical across, 16 from its junction, as a branch by a drag does (notation 2.4).
#[test]
fn a_branch_from_a_vertical_goes_across_first() {
    let text = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    a = core.abs(x)\n    y = core.neg(a)\n}\n\nlayout {\n    node a at (96, 40)\n    node y at (320, 240)\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let group = on_wire_named(&drawn, "a -> y.x").1;
    let path = &drawn.groups[group].wire.as_ref().unwrap().readers[0].1;
    let vertical = path.windows(2).find(|pair| pair[0].0 == pair[1].0 && (pair[0].1 - pair[1].1).abs() > 8_000).unwrap();
    let at = Pos2::new(vertical[0].0 as f32, (vertical[0].1 + vertical[1].1) as f32 / 2.0) / 100.0;
    let (canvas, _) = right_click_on(&drawn, at, &Shown::default());
    let bends = canvas.quick_branch(&drawn, &|_| true, group, at).unwrap().bends.unwrap();
    let [(None, via)] = bends.frames.as_slice() else { panic!("{bends:?}") };
    let [(x, y), across] = via.as_slice() else { panic!("{via:?}") };
    assert_eq!(*across, (x + 16, *y));
    let origin = drawn.bodies[0].origin;
    let junction = Pos2::new(*x as f32 + origin.0 as f32 / 100.0, *y as f32 + origin.1 as f32 / 100.0);
    assert!(junction.x == at.x && (junction.y - at.y).abs() <= 4.0, "{junction:?} for {at:?}");
}

/// A branch to a node that falls in a structure: it starts at the click when it is the first to enter there; when the value
/// enters already, its wire keeps its own route.
#[test]
fn a_branch_into_a_structure_leaves_the_route_of_the_value_that_enters() {
    let main = |body: &str| {
        format!(
            "labcraft 1\n\nuse core\n\nfn main(k: f64, xs: [f64]) -> (y: f64, z: f64) {{\n{body}    z = core.abs(k)\n}}\n\nlayout {{\n    node y at (240, 80)\n    node z at (600, 40)\n}}\n"
        )
    };
    let enters = main("    y = for x in xs {\n        t = core.mul(x, k)\n        last t\n    }\n");
    let beside = main("    y = for x in xs {\n        t = core.abs(x)\n        last t\n    }\n");
    for (text, starts) in [(enters, false), (beside, true)] {
        let drawn = drawing(&text, &ViewState::default());
        let group = on_wire_named(&drawn, "k -> z.x").1;
        let (left, top, ..) = drawn.bodies[1].frame;
        // Any point of the wire from which 48 to the right and 48 under is in the loop.
        let (canvas, _) = right_click_on(&drawn, Pos2::new(left as f32, top as f32) / 100.0, &Shown::default());
        let inside = |at: Pos2| canvas.frame_under(&drawn, &|_| true, at + Vec2::splat(48.0)).0.inside.as_deref() == Some("y");
        let points = drawn.groups[group].wire.as_ref().unwrap().readers.iter().flat_map(|(_, path)| {
            path.windows(2).flat_map(|pair| {
                let (a, b) = (Pos2::new(pair[0].0 as f32, pair[0].1 as f32) / 100.0, Pos2::new(pair[1].0 as f32, pair[1].1 as f32) / 100.0);
                (1..20).map(move |step| a + (b - a) * step as f32 / 20.0)
            })
        });
        let at = points.into_iter().find(|&at| inside(at)).unwrap_or_else(|| {
            panic!("no point beside the loop {:?}: {:?}", drawn.bodies[1].frame, drawn.groups[group].wire.as_ref().map(|wire| &wire.readers))
        });
        let quick = canvas.quick_branch(&drawn, &|_| true, group, at).unwrap();
        assert_eq!(quick.within.inside.as_deref(), Some("y"));
        let into = quick.bends.map(|bends| bends.frames[0].0.clone());
        assert_eq!(into, starts.then(|| Some("y".to_owned())), "{text}");
    }
}

/// The notifier of an arm of an `events` takes no node (commands.md 9.2): "Insert a node…" is greyed on its wire, and a
/// branch of the same value is not.
#[test]
fn no_node_goes_into_the_notifier_of_an_arm() {
    let text = "labcraft 1\n\nfn main(quit: notifier<bool>) -> (y: f64) {\n    y = events {\n        quit => yield 2.0\n        timeout 1 s => yield 0.0\n    }\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let wire = drawn.groups.iter().filter_map(|group| group.wire.as_ref()).find(|wire| wire.arm_sources.iter().any(Option::is_some)).unwrap();
    let path = &wire.readers[0].1;
    let (from, to) = (path[path.len() - 2], path[path.len() - 1]);
    let (target, menu) = right_clicked(&drawn, Pos2::new((from.0 + to.0) as f32, (from.1 + to.1) as f32) / 200.0);
    assert!(matches!(target, Target::Wire { .. }), "{target:?}");
    assert_eq!(line_of(&menu, Entry::InsertNode).why.as_deref(), Some("No node goes into this wire"));
    assert_eq!(line_of(&menu, Entry::BranchToNode).why, None);
}

/// From a notch, the node reads the value that enters there, inside the structure (notation 5, "Outer values"): of a loop,
/// whose notch has an inner side that a command names, and of a `match`, whose notch has none.
#[test]
fn a_node_from_a_notch_goes_in_the_structure() {
    let main = |body: &str| format!("labcraft 1\n\nuse core\n\nfn main(n: i32, xs: [f64], k: f64) -> (y: f64) {{\n{body}}}\n");
    let of_a_loop = main("    y = for x in xs {\n        t = core.mul(x, k)\n        last t\n    }\n");
    let of_a_match =
        main("    y = match n {\n        0 => yield 1.0\n        _ => {\n            t = core.abs(k)\n            yield t\n        }\n    }\n");
    for text in [of_a_loop, of_a_match] {
        let drawn = drawing(&text, &ViewState::default());
        let notch = drawn.ports.iter().find(|port| crate::wiring::is_notch(&drawn, port) && port.caption == "k").unwrap();
        let (canvas, _) = right_click_on(&drawn, crate::wiring::centre(notch), &Shown::default());
        let Target::Port(clicked) = canvas.menu.as_ref().unwrap().target else { panic!("no terminal") };
        assert_eq!(line_of(&canvas.menu_shown(), Entry::AddNode).why, None);
        let quick = canvas.quick_from(&drawn, &|_| true, clicked).unwrap();
        assert!(matches!(&quick.source, Source::Terminal { name, replace: false, .. } if name == "k"), "{:?}", quick.source);
        assert_eq!(quick.within.inside.as_deref(), Some("y"), "{text}");
    }
}

/// A node that reads a value of a loop goes in the loop, though the point beside the terminal is past its right edge: outside,
/// nothing sees the value. The same from the menu and from Space.
#[test]
fn a_node_from_a_value_of_a_loop_stays_in_the_loop() {
    let text = "labcraft 1\n\nuse core\n\nfn main(xs: [f64]) -> () {\n    #all: _ = for x in xs {\n        t = core.abs(x)\n    }\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let at = port_of(&drawn, "t", false);
    let (_, _, width, _) = drawn.bodies[1].frame;
    let (left, ..) = drawn.bodies[1].frame;
    assert!(at.x + 48.0 > (left + width) as f32 / 100.0, "the point is past the edge of the loop: {at:?} {:?}", drawn.bodies[1].frame);
    let (mut canvas, _) = right_click_on(&drawn, at, &Shown::default());
    let port = canvas.port_focus.unwrap();
    let from_the_menu = canvas.quick_from(&drawn, &|_| true, port).unwrap();
    assert_eq!(from_the_menu.within.inside.as_deref(), Some("#all"));
    let from_space = canvas.quick_insert(&Shown::default(), true, None).unwrap();
    assert_eq!(from_space, from_the_menu);
}

/// The empty canvas, on `menu`: what was selected no longer is, as after a click, and only `Paste` of the common group acts.
#[test]
fn the_menu_of_the_empty_canvas_clears_the_selection() {
    let drawn = drawing(THREE, &ViewState::default());
    let shown = Shown { right_click_menu: true, ..showing(&selecting(&["a"], &[], &[])) };
    let at = Pos2::new(2.0, 500.0);
    let (canvas, intents) = right_click_on(&drawn, at, &shown);
    assert!(intents.contains(&selecting(&[], &[], &[])), "{intents:?}");
    assert_eq!(said(&canvas.menu_shown()), groups(&["AddNode, SelectAll, Arrange, Fit", NOTHING_SELECTED, "Help"]));
    // On `list`, the list of quick insertion, and the selection goes too.
    let shown = showing(&selecting(&["a"], &[], &[]));
    let (canvas, intents) = right_click_on(&drawn, at, &shown);
    assert!(canvas.menu.is_none() && intents.contains(&selecting(&[], &[], &[])), "{intents:?}");
    assert!(intents.iter().any(|intent| matches!(intent, Intent::QuickInsert(_))), "{intents:?}");
}

/// A function that is only read: what edits is greyed and says so; `Copy`, "Go to definition", "Find every use" and `Help` act.
#[test]
fn a_function_only_read_greys_what_edits() {
    let drawn = drawing_of(&[("main.lcf", BLOCK_MAIN), ("g.lcf", BLOCK_CALLEE)], &ViewState::default());
    let shown = Shown { read_only: Some(says!("read only")), right_click_menu: true, ..Shown::default() };
    let (canvas, _) = right_click_on(&drawn, centre_of(&drawn, "r"), &shown);
    let menu = canvas.menu_shown();
    let acts: Vec<Entry> = menu.iter().flatten().filter(|line| line.why.is_none()).map(|line| line.entry).collect();
    assert_eq!(acts, [Entry::Copy, Entry::Definition, Entry::Uses, Entry::Help]);
    assert_eq!(line_of(&menu, Entry::Rename).why.as_deref(), Some("read only"));
    // The submenu of the node of a terminal opens, for its `Copy`.
    let (canvas, _) = right_click_on(&drawn, port_of(&drawn, "r.x", true), &shown);
    let menu = canvas.menu_shown();
    assert_eq!((line_of(&menu, Entry::OfNode).why, line_of(&menu, Entry::Copy).why), (None, None));
    assert_eq!(line_of(&menu, Entry::StartWire).why.as_deref(), Some("read only"));
    let (canvas, _) = right_click_on(&drawn, Pos2::new(2.0, 500.0), &shown);
    let menu = canvas.menu_shown();
    let acts: Vec<Entry> = menu.iter().flatten().filter(|line| line.why.is_none()).map(|line| line.entry).collect();
    assert_eq!(acts, [Entry::SelectAll, Entry::Fit, Entry::Help]);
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

/// A new drawing keeps the menu open while what it is on is still there, its entries made from that drawing: a value half typed is
/// written by the right click itself. It closes when the terminal is gone.
#[test]
fn a_menu_stays_open_over_a_new_drawing() {
    let drawn = drawing(THREE, &ViewState::default());
    let at = port_of(&drawn, "b.b", true);
    for (text, stays) in [(THREE.replace("mul(a, 2.0)", "mul(a, x)"), true), (THREE.replace("core.mul(a, 2.0)", "core.abs(a)"), false)] {
        let shown = Shown::default();
        let (ctx, mut canvas) = canvas_of(&drawn);
        frame_shown(&ctx, &mut canvas, 0.05, Vec::new(), &shown);
        let button =
            |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed, modifiers: egui::Modifiers::NONE };
        frame_shown(&ctx, &mut canvas, 0.1, vec![egui::Event::PointerMoved(at), button(true)], &shown);
        frame_shown(&ctx, &mut canvas, 0.15, vec![button(false)], &shown);
        let before = said(&canvas.menu_shown());
        canvas.set_drawing(drawing(&text, &ViewState::default()), false);
        for time in [0.2, 0.25, 0.3] {
            frame_shown(&ctx, &mut canvas, time, Vec::new(), &shown);
        }
        assert_eq!(canvas.menu.is_some(), stays, "{text}");
        if stays {
            assert_ne!(said(&canvas.menu_shown()), before, "a wire there now, no constant");
        }
    }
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
        let of_the_canvas = (canvas.port_focus, canvas.open_focus, canvas.notch_focus, canvas.square_focus);
        format!("{:?} terminal, open wire, notch, square {of_the_canvas:?}", selected.unwrap_or_default())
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
/// node only F2 does. A notch right-clicked is selected, and W and Space act on it as on a terminal (#1098).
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
    assert_eq!((line_of(&menu, Entry::StartWire).key, line_of(&menu, Entry::AddNode).key), (Some(Entry::StartWire), Some(Entry::AddNode)));
}

/// Nodes of two frames are not copied together (commands.md 6.7): the entries say so. `Delete` takes them.
#[test]
fn nodes_of_two_frames_are_not_copied() {
    let text = "labcraft 1\n\nuse core\n\nfn main(xs: [f64], k: f64) -> (y: f64) {\n    a = core.abs(k)\n    y = for x in xs {\n        t = core.add(x, a)\n        last t\n    }\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let shown = showing(&selecting(&["a", "t"], &[], &[]));
    let (canvas, _) = right_click_on(&drawn, centre_of(&drawn, "a"), &shown);
    let menu = canvas.menu_shown();
    assert_eq!(said(&menu), groups(&["Arrange!, SurroundWith!, Extract!", "Cut!, Copy!, Paste, Duplicate!, Delete", "Help"]));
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
    assert_eq!(of(&canvas, &[]), Err(no_call()));
    let (canvas, _) = right_click_on(&drawn, port_of(&drawn, "r.x", true), &Shown::default());
    assert_eq!(of(&canvas, &[]), Ok("g".to_owned()));
    let (_, canvas) = canvas_of(&drawing(THREE, &ViewState::default()));
    assert_eq!(of(&canvas, &["a", "b"]), Err(no_call()));
    assert!(of(&canvas, &["a"]).is_err_and(|why| why.english().contains("a primitive of the language")));
}
