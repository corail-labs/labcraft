//! The figures of the viewer that CI reports, without a threshold (`docs/visual-notation.md`, 2.1 and 7;
//! `docs/architecture.md`, 11.6), for each function of `examples/`:
//!
//! - its size, and the zoom at which it fits whole in the canvas of the window of M0v, 1340 × 560 units;
//! - the figure of stability: on each data wire between two nodes, a neutral node `core.select(true, v, v)` is put, the
//!   drawing is compared with the one before, and two counts are kept: the nodes whose place changes, which glide on
//!   screen (a shift of the whole drawing, which the canvas follows, is not a change: #266), and the nodes whose
//!   column holds other nodes, or in another order, than before (a column that only moves across as a whole does not
//!   count).
//! - the figure of the drop (architecture 12.4, #363): each node that `layout` can name is dragged across and down, its
//!   entry written as `node.move` writes it, and the preview of the drag compared with the drawing after the drop, past a
//!   shift of the whole drawing. Over the drags that put the node where it was dropped, after which no other node and no
//!   terminal of a frame moved and no frame grew across, and whose preview routed a wire again: those whose wires the drop
//!   draws as the preview did, and the other wires, which the preview leaves where they are, whose route changed at the
//!   drop: since #707 the preview draws on its new route each wire of a body it routes again whose route changes.
//!
//! `cargo xtask figures` runs it and writes its table in Markdown, which the workflow `checks` adds to its summary.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};

use labcraft_check::{Checked, Content, Found, Libraries, LibrarySource, Origin, SourceFile, check};
use labcraft_diagram::{DiagramLimits, Drawing, Drawn, Placed, Shape, ViewState, data_wires, draw, moved, preview, shift_between};
use labcraft_graph::Decl;
use labcraft_harness::PROGRAMS;
use labcraft_types::{Interner, Limits};

/// Where `cargo xtask figures` wants the table.
const OUTPUT: &str = "LABCRAFT_FIGURES";
/// The canvas of the window of M0v (notation 7).
const CANVAS: (i64, i64) = (134_000, 56_000);
/// The name of the neutral node.
const PROBE: &str = "stability_probe";

struct Shipped;

impl Libraries for Shipped {
    fn find(&self, name: &str, _: Origin) -> Found {
        labcraft_libs::source(name).map_or(Found::NotFound, |source| Found::Library(Box::new(source)))
    }
}

/// The files of `examples/`, one of them replaced.
fn examples(replaced: Option<(&str, &str)>) -> LibrarySource {
    let mut root = LibrarySource::new(String::new(), String::new(), Origin::Project);
    let mut folders: BTreeMap<String, Vec<SourceFile>> = BTreeMap::new();
    for program in PROGRAMS.iter().filter(|program| program.path.starts_with("examples/")) {
        let relative = program.path.trim_start_matches("examples/");
        let content = match replaced {
            Some((path, text)) if path == relative => Content::Bytes(Cow::Owned(text.as_bytes().to_vec())),
            _ => Content::Bytes(Cow::Borrowed(program.bytes)),
        };
        let file = SourceFile { shown: relative.to_owned(), content };
        match relative.rsplit_once('/') {
            Some((folder, _)) => folders.entry(folder.to_owned()).or_default().push(file),
            None => root.files.push(file),
        }
    }
    for (name, files) in folders {
        root.sub_libraries.push(LibrarySource { files, ..LibrarySource::new(name.clone(), name, Origin::Project) });
    }
    root
}

fn drawn(checked: &Checked, file: usize, names: &Interner) -> Option<Drawing> {
    let Drawn::Drawing(drawing) = draw(checked, file, names, &ViewState::default(), &DiagramLimits::default()) else { return None };
    Some(drawing)
}

fn by_key(drawing: &Drawing) -> HashMap<&str, &Placed> {
    drawing.placed.iter().map(|placed| (placed.key.as_str(), placed)).collect()
}

/// The text with a neutral node on the wire that `line:column` to `end` reads, put on the line before its reader.
fn probed(text: &str, read: (u32, u32, u32), reader_line: u32) -> Option<String> {
    let (line, start, end) = read;
    let mut lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
    let reading = lines.get_mut(line as usize - 1)?;
    let chars: Vec<char> = reading.chars().collect();
    let value: String = chars.get(start as usize - 1..end as usize - 1)?.iter().collect();
    let before: String = chars.get(..start as usize - 1)?.iter().collect();
    let after: String = chars.get(end as usize - 1..)?.iter().collect();
    *reading = format!("{before}{PROBE}{after}");
    let reader = lines.get(reader_line as usize - 1)?;
    let indent: String = reader.chars().take_while(|c| *c == ' ').collect();
    lines.insert(reader_line as usize - 1, format!("{indent}{PROBE} = core.select(true, {value}, {value})"));
    if !lines.iter().any(|line| line == "use core") {
        let at = lines.iter().position(|line| line.starts_with("use ")).unwrap_or(2);
        lines.insert(at, "use core".to_owned());
    }
    Some(lines.join("\n"))
}

/// The nodes that moved, and those whose column changed, between two drawings of a function. A shift of the whole
/// drawing, which the canvas follows (`shift_between`), is not a move: the screen does not show it (#266).
fn changes(old: &Drawing, new: &Drawing) -> (usize, usize) {
    let (dx, dy) = shift_between(old, new);
    let (before, after) = (by_key(old), by_key(new));
    let kept = |placed: &Placed| !placed.key.rsplit('/').next().is_some_and(|last| last == PROBE);
    let columns = |drawing: &HashMap<&str, &Placed>| -> HashMap<(usize, u32), Vec<(u32, String)>> {
        let mut columns: HashMap<(usize, u32), Vec<(u32, String)>> = HashMap::new();
        for placed in drawing.values().filter(|placed| kept(placed)) {
            columns.entry((placed.body, placed.column)).or_default().push((placed.rank, placed.key.clone()));
        }
        for column in columns.values_mut() {
            column.sort();
        }
        columns
    };
    let (old_columns, new_columns) = (columns(&before), columns(&after));
    let mates = |columns: &HashMap<(usize, u32), Vec<(u32, String)>>, placed: &Placed| -> Vec<String> {
        columns.get(&(placed.body, placed.column)).map_or_else(Vec::new, |column| column.iter().map(|(_, key)| key.clone()).collect())
    };
    let (mut moved, mut reordered) = (0, 0);
    for (key, was) in &before {
        let Some(now) = after.get(key) else { continue };
        if (was.x + dx, was.y + dy) != (now.x, now.y) {
            moved += 1;
        }
        // The body of a node can shift when the probe is a line of its own body: compare by the keys.
        if mates(&old_columns, was) != mates(&new_columns, now) {
            reordered += 1;
        }
    }
    (moved, reordered)
}

/// The moves of the figure of the drop, in units: across, then down.
const DRAGS: [(i64, i64); 2] = [(16, 0), (0, 40)];

/// Where the drop puts a node at `at` in its frame, in hundredths, moved by `by` in units: on the grid of 8 (notation
/// 2.4), in units.
fn landed(at: (i64, i64), by: (i64, i64)) -> (i64, i64) {
    let near = |hundredths: i64, by: i64| ((hundredths + 50).div_euclid(100) + by + 4).div_euclid(8) * 8;
    (near(at.0, by.0), near(at.1, by.1))
}

/// The text after the drop of the node `name` at `to` in its frame, in units: its entry of `layout`, written or replaced,
/// with the section where the grammar puts it when the file has none (spec 14: before `terminals`, `outline` and `icon`).
fn dropped(text: &str, name: &str, to: (i64, i64)) -> String {
    let entry = format!("    node {name} at ({}, {})", to.0, to.1);
    let old = format!("    node {name} at ");
    let kept: Vec<&str> = text.lines().filter(|line| !line.starts_with(&old)).collect();
    let mut text = kept.join("\n") + "\n";
    if let Some(at) = text.find("\nlayout {\n") {
        text.insert_str(at + "\nlayout {\n".len(), &format!("{entry}\n"));
        return text;
    }
    let after = ["\nterminals {", "\noutline ", "\nicon "].iter().filter_map(|section| text.find(section)).min();
    let section = format!("\nlayout {{\n{entry}\n}}\n");
    match after {
        Some(at) => text.insert_str(at, &section),
        None => text.push_str(&section),
    }
    text
}

/// The wires of a group and its junctions, moved by `(dx, dy)`: what the preview draws of it.
fn routes(shapes: &[Shape], (dx, dy): (i64, i64)) -> Vec<Shape> {
    shapes
        .iter()
        .filter(|shape| matches!(shape, Shape::Wire { .. } | Shape::Circle { radius: 300, .. }))
        .map(|shape| moved(shape.clone(), dx, dy))
        .collect()
}

/// What one drag gives: whether the preview routed a wire again, whether the drop moved nothing else, whether it then drew
/// the wires of the drag as the preview did, and how many other wires changed route though their nodes stayed.
struct Dropped {
    routed: bool,
    alone: bool,
    as_previewed: bool,
    others: usize,
}

/// The drag of node `at` of `old` by `by`, in hundredths as the canvas holds it, against `new`, the drawing after its drop:
/// the nodes carried where the drop puts them, the others where they were, past the shift of the whole drawing.
fn compare(old: &Drawing, new: &Drawing, at: usize, by: (i64, i64)) -> Dropped {
    let shown = preview(old, &[at], by);
    let shift = shift_between(old, new);
    let now: HashMap<&str, &Placed> = by_key(new);
    let went = |key: &str, by: (i64, i64)| {
        old.placed
            .iter()
            .find(|was| was.key == key)
            .is_some_and(|was| now.get(key).is_some_and(|now| (now.x, now.y) == (was.x + by.0 + shift.0, was.y + by.1 + shift.1)))
    };
    let stayed = |key: &str| went(key, (0, 0));
    // The terminals of the frames too, which the placement puts at the height of what they read or feed (notation 2.1).
    let terminals = old.ports.len() == new.ports.len()
        && old.ports.iter().zip(&new.ports).filter(|(was, _)| was.frame).all(|(was, now)| {
            let by = if was.placed.is_some_and(|placed| shown.carried.contains(&placed)) { by } else { (0, 0) };
            was.name == now.name && (now.x, now.y) == (was.x + by.0 + shift.0, was.y + by.1 + shift.1)
        });
    let alone = terminals
        && old.placed.iter().enumerate().all(|(index, was)| if shown.carried.contains(&index) { went(&was.key, by) } else { stayed(&was.key) })
        && old.bodies.len() == new.bodies.len()
        && old.bodies.iter().zip(&new.bodies).all(|(was, now)| (was.frame.0 + shift.0, was.frame.2) == (now.frame.0, now.frame.2));
    // The group of the same wire after: the same value, from the same node, in the same frame.
    let same = |index: usize| {
        let wire = old.groups.get(index)?.wire.as_ref()?;
        new.groups.iter().find(|found| {
            found.wire.as_ref().is_some_and(|found| found.value == wire.value && found.from_node == wire.from_node && found.body == wire.body)
        })
    };
    let previewed = || shown.wires.iter().chain(&shown.others);
    let as_previewed = previewed().all(|(index, shapes)| same(*index).is_some_and(|after| routes(shapes, shift) == routes(&after.shapes, (0, 0))));
    // The other wires, those the preview leaves where they are (#707: it draws otherwise each wire whose route changes,
    // within its budget): after a drop that moved nothing else, their nodes and the terminals of the frames stayed.
    let others = old
        .groups
        .iter()
        .enumerate()
        .filter(|(index, group)| {
            group.wire.as_ref().is_some_and(|wire| !previewed().any(|(at, _)| at == index) && !shown.bodies.contains(&wire.body))
        })
        .filter(|(index, group)| same(*index).is_none_or(|after| routes(&group.shapes, shift) != routes(&after.shapes, (0, 0))))
        .count();
    Dropped { routed: previewed().next().is_some(), alone, as_previewed, others }
}

#[test]
#[ignore = "run by `cargo xtask figures`"]
fn the_figures_of_the_examples() {
    let limits = Limits::default();
    let mut names = Interner::new();
    let checked = check(examples(None), &Shipped, &mut names, &limits);
    let mut rows = Vec::new();
    for (index, file) in checked.files.iter().enumerate() {
        if !matches!(file.file.decl, Decl::Function(_)) {
            continue;
        }
        let Drawn::Drawing(drawing) = draw(&checked, index, &names, &ViewState::default(), &DiagramLimits::default()) else { continue };
        let zoom = (CANVAS.0 * 100 / drawing.width.max(1)).min(CANVAS.1 * 100 / drawing.height.max(1)).min(100);
        let text = PROGRAMS
            .iter()
            .find(|program| program.path == format!("examples/{}", file.shown.replace('\\', "/")))
            .map(|program| String::from_utf8_lossy(program.bytes).into_owned());
        let (mut probes, mut moved, mut reordered, mut most_moved, mut most_reordered, mut failed) = (0, 0, 0, 0, 0, 0);
        for wire in data_wires(&checked, index, &names, &DiagramLimits::default()) {
            let (Some(text), Some(read), Some(reader)) = (&text, file.source_map.span(wire.read), file.source_map.span(wire.statement)) else {
                continue;
            };
            if read.start.line != read.end.line {
                failed += 1;
                continue;
            }
            let Some(changed) = probed(text, (read.start.line, read.start.column, read.end.column), reader.start.line) else {
                failed += 1;
                continue;
            };
            let mut probe_names = Interner::new();
            let probed_checked = check(examples(Some((&file.shown.replace('\\', "/"), &changed))), &Shipped, &mut probe_names, &limits);
            let probed_file = probed_checked.files.iter().position(|other| other.shown == file.shown);
            let after = probed_file.filter(|&at| probed_checked.counts_of(at).errors == 0).and_then(|at| drawn(&probed_checked, at, &probe_names));
            let Some(after) = after else {
                failed += 1;
                continue;
            };
            let (m, r) = changes(&drawing, &after);
            probes += 1;
            moved += m;
            reordered += r;
            most_moved = most_moved.max(m);
            most_reordered = most_reordered.max(r);
        }
        let mean = |sum: usize| if probes == 0 { "–".to_owned() } else { format!("{:.1}", sum as f64 / probes as f64) };
        // The figure of the drop: each node that `layout` names, dragged.
        let (mut drags, mut alone, mut as_previewed, mut others, mut most_others, mut not_dragged) = (0, 0, 0, 0, 0, 0);
        for (at, placed) in drawing
            .placed
            .iter()
            .enumerate()
            .filter(|(_, placed)| !placed.name.is_empty() && placed.name.chars().all(|c| c.is_alphanumeric() || c == '_'))
        {
            for by in DRAGS {
                let (Some(text), Some(place)) = (&text, drawing.in_frame(at)) else {
                    not_dragged += 1;
                    continue;
                };
                let to = landed(place, by);
                let changed = dropped(text, &placed.name, to);
                let mut drop_names = Interner::new();
                let dropped_checked = check(examples(Some((&file.shown.replace('\\', "/"), &changed))), &Shipped, &mut drop_names, &limits);
                let dropped_file = dropped_checked.files.iter().position(|other| other.shown == file.shown);
                let after =
                    dropped_file.filter(|&at| dropped_checked.counts_of(at).errors == 0).and_then(|at| drawn(&dropped_checked, at, &drop_names));
                let Some(after) = after.filter(|after| after.placed.iter().any(|found| found.key == placed.key && found.at.is_some())) else {
                    not_dragged += 1;
                    continue;
                };
                let found = compare(&drawing, &after, at, (to.0 * 100 - place.0, to.1 * 100 - place.1));
                drags += 1;
                // A drag whose preview routed no wire has nothing to compare.
                if found.routed && found.alone {
                    alone += 1;
                    as_previewed += usize::from(found.as_previewed);
                    others += found.others;
                    most_others = most_others.max(found.others);
                }
            }
        }
        let others_mean = if alone == 0 { "–".to_owned() } else { format!("{:.1}", others as f64 / alone as f64) };
        rows.push(format!(
            "| `{}` | {} | {} × {} | {zoom} % | {probes}{} | {} / {most_moved} | {} / {most_reordered} | {drags}{} | {as_previewed} of {alone} | {others_mean} / {most_others} |",
            drawing.function,
            drawing.placed.len(),
            drawing.width / 100,
            drawing.height / 100,
            if failed > 0 { format!(" ({failed} not probed)") } else { String::new() },
            mean(moved),
            mean(reordered),
            if not_dragged > 0 { format!(" ({not_dragged} not dragged)") } else { String::new() },
        ));
    }
    let table = format!(
        "## Figures of the viewer\n\nFor each function of `examples/`: its size in units, the zoom at which it fits in 1340 × 560 \
         (notation 7), and the figure of stability (notation 2.1): over the data wires probed, the nodes that move (mean / most) \
         and the nodes whose column changes (mean / most). No threshold in M0 (notation 2.1). Then the figure of the drop \
         (architecture 12.4): each node that `layout` names dragged 16 across and 40 down; of the drags that put it where it was \
         dropped, after which no other node and no terminal of a frame moved and no frame grew across, those whose wires the \
         drop draws as the preview did, and the other wires whose route changed though nothing else moved (mean / most); a \
         drag that routes no wire again does not count.\n\n\
         | Function | Nodes | Size | Zoom to fit | Wires probed | Moved | Column changed | Drags | Drop as previewed | Other wires moved |\n\
         |---|---|---|---|---|---|---|---|---|---|\n{}\n",
        rows.join("\n")
    );
    match std::env::var_os(OUTPUT) {
        Some(path) => std::fs::write(path, table).unwrap(),
        None => print!("{table}"),
    }
}
