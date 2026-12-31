//! The disc of an error (diagram-editing.md 2.5; #1360): where it stands, and which tabs have one. What is expected is read from the
//! issue: on the corner of the node, over no terminal, name nor pin; on the tab of an arm that holds an error at any depth, and on a
//! selector while an arm that it does not show holds one.

use super::*;
use crate::{Disc, DiscOn, TabKind};

/// Half of a disc with its ring, and half of the pin of a fixed node, on the top-left corner.
const REACH: i64 = 800;
const PIN: i64 = 800;

fn marked(text: &str, tabs: bool) -> crate::Drawing {
    let (checked, names) = checked(&[("main.lcf", text)]);
    let view = ViewState { tabs, ..ViewState::default() };
    let Drawn::Drawing(mut drawing) = draw(&checked, 0, &names, &view, &DiagramLimits::default()) else { panic!("not drawn: {text}") };
    crate::mark(&mut drawing, checked.report.diagnostics());
    drawing
}

fn on_nodes(drawing: &crate::Drawing) -> Vec<(&str, Disc)> {
    let discs = drawing.discs(None).into_iter();
    let on_node = |disc: Disc| match disc.on {
        DiscOn::Node { placed, .. } => Some((drawing.placed[placed].name.as_str(), disc)),
        DiscOn::Tab(_) => None,
    };
    discs.filter_map(on_node).collect()
}

#[test]
fn a_node_with_an_error_has_a_disc_that_covers_no_terminal_nor_name_nor_pin() {
    let long = "a_label_much_longer_than_the_block_under_it";
    let text = format!(
        "labcraft 1\n\nuse core\nuse time\n\nfn main(x: f64, n: i32) -> (y: f64) {{\n    y = core.add(x)\n    #close: a = core.mul()\n    #{long}: b = core.sub(x)\n    e = time.wait()\n    #{long}2: z = match ? {{\n        0 => yield x\n        _ => yield 1.0\n    }}\n    ok = core.neg(x)\n}}\n\nlayout {{\n    node a view standard\n}}\n"
    );
    let drawing = marked(&text, false);
    let found = on_nodes(&drawing);
    let mut names: Vec<&str> = found.iter().map(|(name, _)| *name).collect();
    names.sort_unstable();
    assert_eq!(names, ["a", "b", "e", "y", "z"], "once each, and none on `ok`");
    for (name, disc) in found {
        let DiscOn::Node { placed: at, .. } = disc.on else { panic!("{disc:?}") };
        let node = &drawing.placed[at];
        let clear = |(left, top, width, height): crate::Area| {
            left >= disc.x + REACH || left + width <= disc.x - REACH || top >= disc.y + REACH || top + height <= disc.y - REACH
        };
        let ports = drawing.ports.iter().filter(|port| port.placed == Some(at) && !port.latent);
        for port in ports {
            assert!(clear(port.square.unwrap_or((port.x - 300, port.y - 300, 600, 600))), "{name}: a terminal, {port:?} {disc:?}");
        }
        for area in [node.label_box, node.name_box].into_iter().flatten() {
            assert!(clear(area), "{name}: its name, {area:?} {disc:?}");
        }
        assert!(clear((node.x - PIN, node.y - PIN, 2 * PIN, 2 * PIN)), "{name}: its pin");
        // Over the corner, unless its name goes past it.
        let past = node.label_box.is_some_and(|(x, _, width, _)| x + width > node.x + node.width);
        assert!(disc.y < node.y && (past || (disc.x - node.x - node.width).abs() <= 300), "{name}: {disc:?} {node:?}");
    }
}

/// A `match` of `arms` arms, with an empty input in those of `faulty`, in a loop inside the arm.
fn arms(arms: usize, faulty: &[usize]) -> String {
    let arm = |rank: usize| {
        let pattern = if rank + 1 == arms { "_".to_owned() } else { rank.to_string() };
        let second = if faulty.contains(&rank) { "" } else { ", 1.0" };
        format!(
            "        {pattern} => {{\n            z = for i in 0..3 {{\n                a = core.add(x{second})\n                last a\n            }}\n            yield z\n        }}\n"
        )
    };
    let arms: String = (0..arms).map(arm).collect();
    format!("labcraft 1\n\nuse core\n\nfn main(x: f64, n: i32) -> (y: f64) {{\n    y = match n {{\n{arms}    }}\n}}\n")
}

/// The ranks of the arms whose tab, or whose title of a selector, has a disc.
fn on_tabs(drawing: &crate::Drawing, waiting: Option<usize>) -> (Vec<usize>, Option<TabKind>) {
    let mut kind = None;
    let ranks = drawing.discs(waiting).into_iter().filter_map(|disc| {
        let DiscOn::Tab(tab) = disc.on else { return None };
        kind = Some(drawing.tabs[tab].kind);
        Some(drawing.arms[drawing.tabs[tab].arm].arm)
    });
    let ranks = ranks.collect();
    (ranks, kind)
}

#[test]
fn a_tab_that_leads_to_an_error_has_a_disc_and_a_selector_while_it_hides_one() {
    let tabs = marked(&arms(3, &[1]), true);
    assert_eq!(on_tabs(&tabs, None), (vec![1], Some(TabKind::Tab)), "the arm shown is the first");
    assert_eq!(on_tabs(&marked(&arms(3, &[]), true), None), (vec![], None));
    // The titles of a selector, each shown with its own arm: that of the arm at fault hides no error.
    let others = |but: usize| (0..14).filter(|rank| *rank != but).collect::<Vec<usize>>();
    assert_eq!(on_tabs(&marked(&arms(14, &[2]), true), None), (others(2), Some(TabKind::Name)));
    assert_eq!(on_tabs(&marked(&arms(14, &[2, 5]), true), None), ((0..14).collect(), Some(TabKind::Name)));
    // A node just added gives none, to its tab either.
    let added = tabs.marks[0].nodes[0];
    assert_eq!(tabs.discs(Some(added)), []);
    assert_eq!(tabs.arms_at_fault(None), [false, true, false]);
    assert_eq!(tabs.arms_at_fault(Some(added)), [false; 3]);
}

/// cli.md 7.1: an exported drawing has every disc that its arms show: the node of an arm shown, the tab of one that is not.
#[test]
fn an_exported_drawing_has_its_discs() {
    let disc = "r=\"7\" style=\"fill: var(--mark-invalid)\"";
    let count = |drawing: &crate::Drawing| crate::svg(drawing, crate::Theme::Light).matches(disc).count();
    assert_eq!(count(&marked(&arms(3, &[1]), true)), 1, "the tab alone: the first arm is shown");
    assert_eq!(count(&marked(&arms(3, &[0]), true)), 2, "the tab and the node");
    assert_eq!(count(&marked(&arms(3, &[0, 2]), false)), 2, "unfolded, the nodes");
    assert_eq!(count(&marked(&arms(3, &[]), true)), 0);
}
