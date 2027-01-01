//! A drag moves only the wires near it (notation 2.2, "Where the file places a node"; #826). Every function of a set of
//! files is drawn, then written again with each node that the file does not place in `layout`, where the drawing put it:
//! the same nodes, routed where they stand. From there, each node that has a name is moved by 8 across, then by 8 down,
//! alone; where no other node moved, a wire that does not touch it and that stands, before and after, more than 40 above
//! it or more than 40 below it should not change. A drag that changes one is far.

use std::collections::{BTreeMap, HashMap};

use labcraft_check::check;
use labcraft_diagram::{DiagramLimits, Drawing, Drawn, ViewState, draw, shift_between};
use labcraft_graph::Decl;
use labcraft_types::{Interner, Limits};

use crate::tests::{Shipped, project_replacing};
use crate::{Embedded, PROGRAMS};

/// How far a wire stands from the node moved, above or below, for the drag to be far: 40 units, in hundredths.
const FAR: i64 = 4_000;

/// The files of the repository under a root, with its last `/`, checked together.
pub(crate) struct Set {
    root: &'static str,
    files: Vec<&'static Embedded>,
}

impl Set {
    pub(crate) fn under(root: &'static str) -> Set {
        Set { root, files: PROGRAMS.iter().filter(|file| file.path.starts_with(root)).collect() }
    }

    /// The drawing of each function of the set in `view`, by the path of its file under the root, with the texts of
    /// `replaced`; those of the file `only` alone when it is given.
    pub(crate) fn drawn(&self, replaced: &HashMap<String, String>, view: &ViewState, only: Option<&str>) -> BTreeMap<String, Drawing> {
        let mut names = Interner::new();
        let checked = check(project_replacing(self.root, self.files.iter().copied(), replaced), &Shipped, &mut names, &Limits::default());
        let mut found = BTreeMap::new();
        for (index, file) in checked.files.iter().enumerate() {
            let path = file.shown.replace(char::from(92), "/");
            let library = checked.libraries.get(file.library as usize).is_some_and(|library| library.checked);
            if !library || !matches!(file.file.decl, Decl::Function(_)) || only.is_some_and(|only| only != path) {
                continue;
            }
            if let Drawn::Drawing(drawing) = draw(&checked, index, &names, view, &DiagramLimits::default()) {
                found.insert(path, drawing);
            }
        }
        found
    }

    /// The text of the file at `path` under the root.
    fn text(&self, path: &str) -> Option<String> {
        let file = self.files.iter().find(|file| file.path.strip_prefix(self.root) == Some(path))?;
        Some(String::from_utf8_lossy(file.bytes).into_owned())
    }
}

/// Whether a name can be written in `layout`.
fn writable(name: &str) -> bool {
    let rest = name.strip_prefix('#').unwrap_or(name);
    !rest.is_empty() && rest.chars().all(|c| c.is_alphanumeric() || c == '_')
}

/// The nodes that the drawing places, and the file not, with a name that can be written: each with its place in its frame,
/// in units.
fn anchors(drawing: &Drawing) -> Vec<(String, (i64, i64))> {
    let units = |hundredths: i64| (hundredths + 50).div_euclid(100);
    (0..drawing.placed.len())
        .filter_map(|at| {
            let placed = drawing.placed.get(at).filter(|placed| placed.at.is_none() && writable(&placed.name))?;
            let (x, y) = drawing.in_frame(at)?;
            Some((placed.name.clone(), (units(x), units(y))))
        })
        .collect()
}

/// The text with these entries in `layout`, each in place of the entry of its node, which keeps what follows its place.
fn with_entries(text: &str, entries: &[(String, (i64, i64))]) -> String {
    let entry = |name: &str| format!("    node {name} at ");
    let mut written: Vec<String> = Vec::new();
    let mut kept: Vec<&str> = Vec::new();
    for line in text.lines() {
        match entries.iter().find(|(name, _)| line.starts_with(&entry(name))) {
            Some((name, (x, y))) => {
                let rest = line.find(')').and_then(|at| line.get(at + 1..)).unwrap_or("");
                written.push(format!("{}({x}, {y}){rest}", entry(name)));
            }
            None => kept.push(line),
        }
    }
    for (name, (x, y)) in entries {
        if !written.iter().any(|line| line.starts_with(&entry(name))) {
            written.push(format!("{}({x}, {y})", entry(name)));
        }
    }
    let mut text = kept.join("\n") + "\n";
    let block = written.join("\n");
    if let Some(at) = text.find("\nlayout {\n") {
        text.insert_str(at + "\nlayout {\n".len(), &format!("{block}\n"));
        return text;
    }
    let section = format!("\nlayout {{\n{block}\n}}\n");
    match ["\nterminals {", "\noutline ", "\nicon "].iter().filter_map(|after| text.find(after)).min() {
        Some(at) => text.insert_str(at, &section),
        None => text.push_str(&section),
    }
    text
}

/// The routes of wires, by their body, their value and their node.
type Routes = HashMap<(usize, String, Option<String>), Vec<Vec<(i64, i64)>>>;

/// The routes of each wire of the drawing.
fn routes(drawing: &Drawing) -> Routes {
    let mut found = Routes::new();
    for wire in drawing.groups.iter().filter_map(|group| group.wire.as_ref()) {
        found
            .entry((wire.body, wire.value.clone(), wire.from_node.clone()))
            .or_default()
            .extend(wire.readers.iter().map(|(_, points)| points.clone()));
    }
    found
}

/// Whether every node of `before`, but the one of key `moved`, and every frame stand in `after` as they did, past the
/// shift of the whole drawing.
fn others_stayed(before: &Drawing, after: &Drawing, moved: &str) -> bool {
    let (dx, dy) = shift_between(before, after);
    let now: HashMap<&str, (i64, i64, i64, i64)> =
        after.placed.iter().map(|placed| (placed.key.as_str(), (placed.x, placed.y, placed.width, placed.height))).collect();
    before.placed.len() == after.placed.len()
        && before.bodies.len() == after.bodies.len()
        && before
            .placed
            .iter()
            .filter(|placed| placed.key != moved)
            .all(|placed| now.get(placed.key.as_str()) == Some(&(placed.x + dx, placed.y + dy, placed.width, placed.height)))
        && before.bodies.iter().zip(&after.bodies).all(|(was, is)| (was.frame.2, was.frame.3) == (is.frame.2, is.frame.3))
}

/// The wires of `before` that do not touch the node of key `moved` and change in `after`, past the shift of the whole
/// drawing, where they stand above `top` or below `bottom` before and after: their values.
fn far_wires(before: &Drawing, after: &Drawing, moved: &str, (top, bottom): (i64, i64)) -> Vec<String> {
    let (dx, dy) = shift_between(before, after);
    let now = routes(after);
    let touches = |value: &str, from: &Option<String>| {
        from.as_deref() == Some(moved)
            || before
                .groups
                .iter()
                .filter_map(|group| group.wire.as_ref())
                .any(|wire| wire.value == value && wire.from_node == *from && wire.to_nodes.iter().any(|to| to == moved))
    };
    let mut far: Vec<String> = routes(before)
        .into_iter()
        .filter(|((_, value, from), _)| !touches(value, from))
        .filter_map(|((body, value, from), was)| {
            let was: Vec<Vec<(i64, i64)>> = was.iter().map(|points| points.iter().map(|&(x, y)| (x + dx, y + dy)).collect()).collect();
            let is = now.get(&(body, value.clone(), from)).cloned().unwrap_or_default();
            let ys = || was.iter().chain(&is).flatten().map(|&(_, y)| y);
            let (low, high) = (ys().min()?, ys().max()?);
            (was != is && (low > bottom || high < top)).then_some(value)
        })
        .collect();
    far.sort();
    far
}

/// The drags of every function of `set` in both views, those that moved no other node: how many, and the far ones,
/// described.
fn drags(set: &Set) -> (usize, Vec<String>) {
    let (mut count, mut far) = (0, Vec::new());
    for standard_everywhere in [false, true] {
        let view = ViewState { standard_everywhere, ..ViewState::default() };
        let automatic = set.drawn(&HashMap::new(), &view, None);
        let mut anchored_texts: HashMap<String, String> = automatic
            .iter()
            .filter_map(|(path, drawing)| {
                let entries = anchors(drawing);
                (!entries.is_empty()).then(|| Some((path.clone(), with_entries(&set.text(path)?, &entries))))?
            })
            .collect();
        let anchored = set.drawn(&anchored_texts, &view, None);
        for (path, before) in &anchored {
            let Some(text) = anchored_texts.get(path).cloned().or_else(|| set.text(path)) else { continue };
            for placed in before.placed.iter().filter(|placed| writable(&placed.name)) {
                let Some((x, y)) = placed.at.map(|(x, y)| ((x + 50).div_euclid(100), (y + 50).div_euclid(100))) else { continue };
                for (across, down) in [(8, 0), (0, 8)] {
                    // The text of the drag in place of the anchored one, for this drawing alone.
                    anchored_texts.insert(path.clone(), with_entries(&text, &[(placed.name.clone(), (x + across, y + down))]));
                    let after = set.drawn(&anchored_texts, &view, Some(path)).remove(path);
                    anchored_texts.insert(path.clone(), text.clone());
                    let Some(after) = after else { continue };
                    if !others_stayed(before, &after, &placed.key) {
                        continue;
                    }
                    count += 1;
                    let shift = shift_between(before, &after).1;
                    let band = (placed.y - FAR + shift.min(0), placed.y + placed.height + FAR + down * 100 + shift.max(0));
                    let wires = far_wires(before, &after, &placed.key, band);
                    if !wires.is_empty() {
                        far.push(format!(
                            "{path} {} (standard: {standard_everywhere}): {} by ({across}, {down}) changes {}",
                            before.function,
                            placed.name,
                            wires.join(", ")
                        ));
                    }
                }
            }
        }
    }
    (count, far)
}

/// The functions of `examples/`, in both views: at most 4 % of their drags are far. With the blocks of the libraries as high as
/// the ordinary one, 3.5 % (25 of 707), for 2.9 % (20 of 701) when they were 32 high; with #826, 2.6 % (18 of 695); before
/// it, 9.1 % (63 of 695).
#[test]
fn the_drags_of_the_examples_stay_near() {
    let (count, far) = drags(&Set::under("examples/"));
    assert!(count > 600, "{count} drags: the examples reached");
    assert!(far.len() * 100 <= count * 4, "{} far drags of {count}:\n{}", far.len(), far.join("\n"));
}
