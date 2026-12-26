//! One branch of a wire taken away from its context menu (notation 2.6, "Remove this branch", #758). What is expected is
//! written by hand from the issue and commands.md 9.2: `wire.disconnect` of the reader whose branch was right-clicked
//! leaves a hole `?` in its place (9.1), the other reader keeps the value, and one undo gives the file back byte for byte.

use super::*;

/// `raw` read by `a` and by `v`, the example of #758.
const BRANCHED: &str =
    "labcraft 1\n\nuse core\n\nfn main(raw: f64) -> (a: f64, v: f64[V]) {\n    a = core.mul(raw, 2.0)\n    v = core.with_unit(raw, [V])\n}\n";

/// The wire of `raw` in the drawing: its paths to its readers, by the form of their terminal, in units.
fn paths_of_raw(harness: &Harness<'_, State>) -> Vec<(String, Vec<egui::Pos2>)> {
    paths_of(harness, "raw")
}

/// The wire of `value` in the drawing: its paths to its readers, by the form of their terminal, in units.
fn paths_of(harness: &Harness<'_, State>, value: &str) -> Vec<(String, Vec<egui::Pos2>)> {
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let wire = drawing.groups.iter().filter_map(|group| group.wire.as_ref()).find(|wire| wire.value == value && !wire.readers.is_empty()).unwrap();
    let unit = |&(x, y): &(i64, i64)| egui::pos2(x as f32, y as f32) / 100.0;
    wire.readers.iter().map(|(form, points)| (form.clone().unwrap_or_default(), points.iter().map(unit).collect())).collect()
}

/// The middle of the segment of `points` that starts at `index`, from its end when `index` is negative.
fn middle(points: &[egui::Pos2], index: isize) -> egui::Pos2 {
    let start = if index < 0 { points.len() as isize + index - 1 } else { index } as usize;
    points[start].lerp(points[start + 1], 0.5)
}

/// The whole wire selected, by two clicks on a branch after one on the empty canvas (notation 2.5).
fn whole_wire(harness: &mut Harness<'_, State>, at: egui::Pos2) {
    for at in [egui::pos2(at.x, at.y + 100.0), at, at] {
        click_at(harness, at, egui::Modifiers::NONE);
        steps(harness, 2);
    }
}

fn has_button(harness: &Harness<'_, State>, label: &str) -> bool {
    use egui_kittest::kittest::NodeT as _;
    harness.query_all_by_label(label).any(|node| node.accesskit_node().role() == egui::accesskit::Role::Button)
}

/// A right-click on the last segment of the branch to `v`, its own, selects it alone, and `Delete` takes it away; with the
/// whole wire selected before, "Remove this branch", and nothing of a trunk; chosen, `v` loses its wire, `a` keeps it, in one
/// step. From the trunk out of `raw`: an entry for each reader, the one to `v` doing the same.
#[test]
fn a_branch_is_removed_from_its_own_segment_and_from_the_trunk() {
    let themes: &[&str] = if std::env::var_os("LABCRAFT_IDE_SHOT").is_some() { &["light", "dark"] } else { &["light"] };
    for theme in themes {
        branch_removed_in(theme);
    }
}

fn branch_removed_in(theme: &str) {
    let mut harness = harness_with(fake_with(&[("/p/main.lcf", BRANCHED)]), prefs_with("appearance.theme", json!(theme)));
    steps(&mut harness, 4);
    let paths = paths_of_raw(&harness);
    let to_v = &paths.iter().find(|(form, _)| form == "v.x").unwrap().1;
    let to_screen = screen_of(&harness, "v", "v, core.with_unit");
    let removed = BRANCHED.replace("core.with_unit(raw, [V])", "core.with_unit(?, [V])");
    // Its own segment, alone.
    let branch = to_screen(middle(to_v, -1));
    right_click(&mut harness, branch);
    assert!(!has_button(&harness, "Remove this branch"), "`Delete` does it");
    menu_entry(&harness, "Delete").click();
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, "/p/main.lcf"), removed);
    undo(&mut harness);
    steps(&mut harness, 4);
    // The whole wire selected, by two clicks there, then the same segment.
    whole_wire(&mut harness, branch);
    right_click(&mut harness, branch);
    assert_eq!(selection(&harness).wires.len(), 2, "the whole wire stays selected");
    assert!(has_button(&harness, "Remove this branch"), "the menu of the branch");
    assert!(!has_button(&harness, "Remove the branch to `a`"), "no entry of the trunk on a branch");
    shot(&mut harness, &format!("branch-menu-{theme}"));
    click_role(&mut harness, "Remove this branch", egui::accesskit::Role::Button);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, "/p/main.lcf"), removed);
    undo(&mut harness);
    assert_eq!(text_of(&harness, "/p/main.lcf"), BRANCHED, "one step");
    steps(&mut harness, 4);
    // The trunk, the first segment out of `raw`, past its name, where a click takes the terminal.
    right_click(&mut harness, to_screen(to_v[0].lerp(to_v[1], 0.9)));
    assert!(!has_button(&harness, "Remove this branch"), "the trunk is no branch of its own");
    assert!(has_button(&harness, "Remove the branch to `a`"));
    shot(&mut harness, &format!("trunk-menu-{theme}"));
    click_role(&mut harness, "Remove the branch to `v`", egui::accesskit::Role::Button);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, "/p/main.lcf"), removed);
    undo(&mut harness);
    assert_eq!(text_of(&harness, "/p/main.lcf"), BRANCHED, "one step");
}

/// A wire of one reader offers no branch: Delete takes it away (decision of the owner, 2026-12-18). Routed by hand, so
/// that the right-click is seen to reach it: its menu has "Arrange this wire" alone.
#[test]
fn a_wire_of_one_reader_offers_no_branch() {
    let one =
        "labcraft 1\n\nuse core\n\nfn main(raw: f64) -> (a: f64) {\n    a = core.mul(raw, 2.0)\n}\n\nlayout {\n    wire raw -> a via (96, 160)\n}\n";
    let mut harness = harness(fake_with(&[("/p/main.lcf", one)]));
    steps(&mut harness, 4);
    let paths = paths_of_raw(&harness);
    let to_screen = screen_of(&harness, "a", "a, core.mul");
    right_click(&mut harness, to_screen(middle(&paths[0].1, 0)));
    assert!(has_button(&harness, "Arrange this wire"), "the right-click reached the wire");
    assert!(!has_button(&harness, "Remove this branch"));
    assert!(!has_button(&harness, "Remove the branch to `a`"));
}

/// Six readers on the trunk: more than five, so their entries are in the submenu "Remove a branch" (decision of the owner,
/// 2026-12-18); `c` chosen there loses its wire, a hole before its second argument (commands.md 9.1).
#[test]
fn more_than_five_branches_go_in_a_submenu() {
    let six = "labcraft 1\n\nuse core\n\nfn main(raw: f64) -> (a: f64, b: f64, c: f64, d: f64, e: f64, f: f64) {\n    a = core.add(raw, 1.0)\n    b = core.add(raw, 2.0)\n    c = core.add(raw, 3.0)\n    d = core.add(raw, 4.0)\n    e = core.add(raw, 5.0)\n    f = core.add(raw, 6.0)\n}\n";
    let mut harness = harness(fake_with(&[("/p/main.lcf", six)]));
    steps(&mut harness, 4);
    let paths = paths_of_raw(&harness);
    assert_eq!(paths.len(), 6);
    let to_screen = screen_of(&harness, "a", "a, core.add");
    // The first segment of the branch to `b` ends where the others leave the trunk: all six run along it, past the name of
    // `raw`, where a click takes the terminal.
    right_click(&mut harness, to_screen(paths[1].1[0].lerp(paths[1].1[1], 0.9)));
    assert!(!has_button(&harness, "Remove the branch to `a`"), "no entry flat");
    click_role(&mut harness, "Remove a branch", egui::accesskit::Role::Button);
    steps(&mut harness, 2);
    shot(&mut harness, "branch-submenu");
    click_role(&mut harness, "`c`", egui::accesskit::Role::Button);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, "/p/main.lcf"), six.replace("c = core.add(raw, 3.0)", "c = core.add(?, 3.0)"));
}

/// A branch routed by hand (`wire … via`, spec 11): its menu has "Arrange this wire" and "Remove this branch", which takes
/// its entry of `layout` away with it (commands.md 9.2), and the section, left empty, goes (spec 5.2).
#[test]
fn a_branch_routed_by_hand_goes_with_its_entry() {
    let routed = format!("{BRANCHED}\nlayout {{\n    wire raw -> v via (96, 160)\n}}\n");
    let mut harness = harness(fake_with(&[("/p/main.lcf", routed.as_str())]));
    steps(&mut harness, 4);
    let paths = paths_of_raw(&harness);
    let to_v = &paths.iter().find(|(form, _)| form == "v.x").unwrap().1;
    let to_screen = screen_of(&harness, "v", "v, core.with_unit");
    let branch = to_screen(middle(to_v, -1));
    whole_wire(&mut harness, branch);
    right_click(&mut harness, branch);
    assert!(has_button(&harness, "Arrange this wire"));
    click_role(&mut harness, "Remove this branch", egui::accesskit::Role::Button);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, "/p/main.lcf"), BRANCHED.replace("core.with_unit(raw, [V])", "core.with_unit(?, [V])"));
    undo(&mut harness);
    assert_eq!(text_of(&harness, "/p/main.lcf"), routed, "one step");
}

/// `step` read through two fields of a struct: a right-click on the stub of `.low`, past its pill, is on the branch to
/// `over` alone (notation 2.7, "A field of a struct"): `Delete` takes its argument out, the last one, which
/// moves no other (commands.md 9.1, 9.2). The lines in canonical order, by name (spec 5.2).
#[test]
fn the_stub_of_a_field_is_its_branch() {
    let step = "labcraft 1\n\ntype Step = struct {\n    name: string,\n    voltage: f64[V],\n    low: f64[V],\n}\n";
    let main = "labcraft 1\n\nuse core\n\nfn main(step: Step, volts: f64[V]) -> (under: bool, over: bool) {\n    over = core.gt(volts, step.low)\n    under = core.lt(volts, step.voltage)\n}\n";
    let mut harness = harness(fake_with(&[("/p/main.lcf", main), ("/p/Step.lct", step)]));
    steps(&mut harness, 4);
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let to_screen = screen_of(&harness, "over", "over, core.gt");
    let over = drawing.ports.iter().find(|port| port.name == "over.b" && port.input).unwrap();
    let (x, y, width, height) = over.pill.expect("the pill of `.low`");
    // Past the pill, a quarter of the way to the terminal, at the height of the wire: nearer, the terminal has the menu.
    let stub = egui::pos2((3 * (x + width) + over.x) as f32 / 400.0, (y + height / 2) as f32 / 100.0);
    right_click(&mut harness, to_screen(stub));
    shot(&mut harness, "branch-menu-stub");
    menu_entry(&harness, "Delete").click();
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, "/p/main.lcf"), main.replace("core.gt(volts, step.low)", "core.gt(volts)"));
    undo(&mut harness);
    assert_eq!(text_of(&harness, "/p/main.lcf"), main, "one step");
}

/// `quit` read by `err` and by the notifier of an arm of `y`, which no command takes away (commands.md 9.2): the wire
/// offers no branch, as a wire of one reader, and Delete on it, selected by a click, takes away the branch to `err`
/// alone: its argument becomes a hole, before `true` (commands.md 9.1), and the arm keeps its source (decision of the
/// owner, 2026-12-18, rule 1 of the menu of a wire).
#[test]
fn delete_takes_the_branch_that_no_menu_offers_beside_the_notifier_of_an_arm() {
    let main = "labcraft 1\n\nuse notifier\n\nfn main(quit: notifier<bool>) -> (err: error, y: f64) {\n    err = notifier.send(quit, true)\n    y = events {\n        quit => yield 2.0\n        timeout 1 s => yield 0.0\n    }\n}\n";
    let mut harness = harness(fake_with(&[("/p/main.lcf", main)]));
    steps(&mut harness, 4);
    let paths = paths_of(&harness, "quit");
    assert_eq!(paths.len(), 2, "{paths:?}");
    let to_err = &paths.iter().find(|(form, _)| form.starts_with("err.")).unwrap_or_else(|| panic!("{paths:?}")).1;
    let to_screen = screen_of(&harness, "err", "err, notifier.send");
    right_click(&mut harness, to_screen(middle(to_err, -1)));
    assert!(!has_button(&harness, "Remove this branch"), "one branch that a command takes: no entry");
    harness.key_press(Key::Escape);
    steps(&mut harness, 2);
    click_at(&mut harness, to_screen(middle(to_err, -1)), egui::Modifiers::NONE);
    steps(&mut harness, 2);
    assert!(!selection(&harness).wires.is_empty(), "the click selects the wire");
    harness.key_press(Key::Delete);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, "/p/main.lcf"), main.replace("notifier.send(quit, true)", "notifier.send(?, true)"));
}

/// A click on the branch to `v`, then Delete: its input becomes a hole and `a` still reads `raw`; two clicks there, then
/// Delete: both inputs, in one step; a click on the trunk takes both at once (#962; notation 2.5, 2.6).
#[test]
fn a_click_takes_one_branch_and_delete_removes_it_alone() {
    let themes: &[&str] = if std::env::var_os("LABCRAFT_IDE_SHOT").is_some() { &["light", "dark"] } else { &["light"] };
    for theme in themes {
        branch_clicked_in(theme);
    }
}

fn branch_clicked_in(theme: &str) {
    let mut harness = harness_with(fake_with(&[("/p/main.lcf", BRANCHED)]), prefs_with("appearance.theme", json!(theme)));
    steps(&mut harness, 4);
    let paths = paths_of_raw(&harness);
    let to_v = &paths.iter().find(|(form, _)| form == "v.x").unwrap().1;
    let to_screen = screen_of(&harness, "v", "v, core.with_unit");
    let (branch, trunk) = (to_screen(middle(to_v, -1)), to_screen(to_v[0].lerp(to_v[1], 0.9)));
    let one = BRANCHED.replace("core.with_unit(raw, [V])", "core.with_unit(?, [V])");
    let both = one.replace("core.mul(raw, 2.0)", "core.mul(?, 2.0)");
    let named = |harness: &Harness<'_, State>| selection(harness).wires.iter().map(|name| name.wire.clone()).collect::<Vec<_>>();
    // The first segment goes to the junction, and its start is under the name `raw`.
    // The branch, once.
    click_at(&mut harness, branch, egui::Modifiers::NONE);
    steps(&mut harness, 2);
    assert_eq!(named(&harness), ["raw -> v.x"]);
    shot(&mut harness, &format!("branch-selected-{theme}"));
    harness.key_press(Key::Delete);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, "/p/main.lcf"), one);
    undo(&mut harness);
    assert_eq!(text_of(&harness, "/p/main.lcf"), BRANCHED, "one step");
    steps(&mut harness, 4);
    // Twice, then the trunk once: the whole value.
    for clicks in [vec![branch, branch], vec![trunk]] {
        click_at(&mut harness, egui::pos2(branch.x, branch.y + 100.0), egui::Modifiers::NONE);
        steps(&mut harness, 2);
        assert!(named(&harness).is_empty(), "a click on the empty canvas");
        for at in clicks {
            click_at(&mut harness, at, egui::Modifiers::NONE);
            steps(&mut harness, 2);
        }
        assert_eq!(named(&harness), ["raw -> a.a", "raw -> v.x"]);
        shot(&mut harness, &format!("wire-selected-{theme}"));
        harness.key_press(Key::Delete);
        steps(&mut harness, 4);
        assert_eq!(text_of(&harness, "/p/main.lcf"), both);
        undo(&mut harness);
        assert_eq!(text_of(&harness, "/p/main.lcf"), BRANCHED, "one step");
        steps(&mut harness, 4);
    }
}
