//! The hint of the status bar (notation 2.6, ide.md 2): what the pointer is over, and the gestures that would act on
//! it, as the table of gestures says them, with the modifier that the settings give.
//!
//! [`ROWS`] is the one place of the texts. Each row names its line of the table of gestures of
//! `docs/diagram-editing.md` (2.6) by its two first cells, and a row shows only where its target in that line holds:
//! a wired terminal, a terminal of a block. The test `the_hints_and_the_table_of_gestures_name_each_other` ties both
//! ways: each row of the hints is a line of the table, and each line of the table is a row of the hints or is listed in
//! [`NOT_HINTED`], so that a gesture added to the table fails it until it has its hint or is set aside.

use egui::{CursorIcon, Modifiers};

use kit_i18n::{en, text, tf};

use crate::Shown;

/// How a key reads in a hint: `Ctrl` and `Alt`, `Cmd` and `Option` on macOS (notation 2.6).
pub const CTRL: &str = if cfg!(target_os = "macos") { "Cmd" } else { "Ctrl" };
pub const ALT: &str = if cfg!(target_os = "macos") { "Option" } else { "Alt" };

/// What the pointer is over, as a press would take it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    Node,
    Wire,
    /// A terminal that takes a wire.
    Input,
    /// A terminal where a wire starts.
    Output,
    /// The box of an inline constant.
    Pill,
    /// The pill of a field that a wire reads (notation 3.3).
    FieldPill,
    /// The dot right of the box of an inline constant, where a wire to a second input starts.
    Dot,
    /// The corner of a text or an array.
    Corner,
    /// The left edge of a text or an array (notation 2.7, "Size").
    LeftEdge,
    /// The name of a terminal of the frame of the function.
    Name,
    /// The box of the default of an input of the function, where no wire starts.
    Default,
    /// The header or the left edge of a structure.
    Header,
    /// The right edge, the bottom edge or the corner of a frame or of a structure.
    Resize,
    /// The bottom edge of a variadic call or of an array.
    Values,
    /// The free end of an open wire (notation 2.7).
    OpenEnd,
    /// The line of an open wire.
    OpenWire,
    /// A square on the edge of a structure or of the function (notation 5).
    Square,
}

/// What the target is, beyond its kind, for the rows that hold only for some.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Over {
    pub target: Target,
    /// A terminal that holds a wire: the one that `Ctrl+drag` takes.
    pub wired: bool,
    /// A terminal of a block that `Alt+drag` moves.
    pub block: bool,
    /// A terminal of the frame of the function, which `Alt+drag` slides along its edge, as a drag of its square does.
    pub frame: bool,
    /// A square that a drag slides along its edge: of the function, of an outer value or of an output.
    pub slides: bool,
    /// A node that has a name: a drag moves only that (a press on one without a name selects it, and moves nothing).
    pub named: bool,
    /// A wire where one branch of several runs, which a click selects alone (notation 2.5).
    pub branch: bool,
    /// A terminal, a notch or an open wire selected: the next click starts a wire (notation 2.6). A branch selected alone: the
    /// next click selects its whole value.
    pub selected: bool,
}

impl Over {
    pub(crate) fn of(target: Target) -> Over {
        Over { target, wired: false, block: false, frame: false, slides: false, named: false, branch: false, selected: false }
    }
}

/// The keys of a row, before the settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Keys {
    None,
    Shift,
    Ctrl,
    /// The modifier of the drag on a wire and on a terminal: Alt, or Shift+Alt by the setting.
    Alt,
}

/// What a row asks of its target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Needs {
    Nothing,
    Wired,
    Block,
    Frame,
    Slides,
    Named,
    /// The next click starts a wire, by the setting "click on a terminal" and what is selected (notation 2.6).
    ClickWires,
    /// The next click only selects.
    ClickSelects,
    /// Off a branch of its own: the click selects the whole value.
    NoBranch,
    /// On a branch of its own, which the click selects.
    Branch,
    /// On a branch selected alone: the click selects the whole value.
    BranchSelected,
}

/// A row of the table of gestures that the status bar names.
struct Row {
    targets: &'static [Target],
    keys: Keys,
    needs: Needs,
    /// A drag, or a click.
    drag: bool,
    /// What it does, in the words of the status bar, in English.
    does: &'static str,
    /// The cursor that a drag of the row would take when its keys are held.
    cursor: Option<CursorIcon>,
    /// Whether the setting "drag on a wire" on `branch` swaps its keys with the plain drag.
    swapped_by_drag_on_wire: bool,
    /// Its line of the table of gestures: its cell of the gesture, and the start of its cell of the target.
    #[cfg_attr(not(test), allow(dead_code))]
    notation: (&'static str, &'static str),
}

const fn row(targets: &'static [Target], keys: Keys, drag: bool, does: &'static str, notation: (&'static str, &'static str)) -> Row {
    Row { targets, keys, needs: Needs::Nothing, drag, does, cursor: None, swapped_by_drag_on_wire: false, notation }
}

const SELECTS: (&str, &str) = ("Click", "a node, a wire, a constant");
const BRANCH: (&str, &str) = ("Click", "a branch of a wire");
const CLICK_TERMINAL: (&str, &str) = ("Click", "a terminal");
const ADDS: (&str, &str) = ("Shift+click, Ctrl+click", "a node, a wire");
const SLIDES: (&str, &str) = ("Drag", "a square that slides");

/// The table of the hints, in the order they are said.
const ROWS: &[Row] = &[
    Row { needs: Needs::Named, ..row(&[Target::Node], Keys::None, true, en!("move"), ("Drag", "a node, or the selection")) },
    Row { swapped_by_drag_on_wire: true, ..row(&[Target::Wire], Keys::None, true, en!("move a segment"), ("Drag", "a segment of a wire")) },
    Row {
        cursor: Some(CursorIcon::Crosshair),
        swapped_by_drag_on_wire: true,
        ..row(&[Target::Wire], Keys::Alt, true, en!("branch"), ("Alt+drag", "a wire"))
    },
    row(&[Target::Output], Keys::None, true, en!("wire"), ("Drag", "an output")),
    row(&[Target::Input], Keys::None, true, en!("wire"), ("Drag", "an input")),
    row(&[Target::Pill], Keys::None, true, en!("move off its terminal"), ("Drag", "the box of an inline constant")),
    row(&[Target::Dot], Keys::None, true, en!("wire to a second input"), ("Drag", "the dot right of the box of an inline constant")),
    row(&[Target::Corner], Keys::None, true, en!("enlarge"), ("Drag", "the corner of a text or an array")),
    row(&[Target::LeftEdge], Keys::None, true, en!("change its width"), ("Drag", "the left edge of a text or an array")),
    row(&[Target::Name, Target::Default], Keys::None, true, en!("slide along its edge"), SLIDES),
    row(&[Target::Header], Keys::None, true, en!("move"), ("Drag", "the header or the left edge of a structure")),
    row(&[Target::Resize], Keys::None, true, en!("resize"), ("Drag", "the right edge, the bottom edge")),
    row(&[Target::Values], Keys::None, true, en!("add or remove values"), ("Drag", "the bottom edge of a variadic")),
    Row {
        needs: Needs::Wired,
        cursor: Some(CursorIcon::Grab),
        ..row(&[Target::Input, Target::Output], Keys::Ctrl, true, en!("move the end of its wire"), ("Ctrl+drag", "a wired terminal"))
    },
    Row {
        needs: Needs::Block,
        cursor: Some(CursorIcon::Move),
        ..row(&[Target::Input, Target::Output], Keys::Alt, true, en!("move it"), ("Alt+drag", "a terminal of a block"))
    },
    Row {
        needs: Needs::Frame,
        cursor: Some(CursorIcon::Move),
        ..row(&[Target::Input, Target::Output], Keys::Alt, true, en!("slide along its edge"), ("Alt+drag", "a terminal of the function"))
    },
    Row { needs: Needs::ClickWires, ..row(&[Target::Input, Target::Output, Target::Name], Keys::None, false, en!("start a wire"), CLICK_TERMINAL) },
    Row { needs: Needs::ClickSelects, ..row(&[Target::Input, Target::Output, Target::Name], Keys::None, false, en!("select"), CLICK_TERMINAL) },
    row(&[Target::OpenEnd], Keys::None, true, en!("move it, or wire it"), ("Drag", "the end of an open wire")),
    Row { needs: Needs::ClickWires, ..row(&[Target::OpenEnd], Keys::None, false, en!("take it up"), ("Click", "the end of an open wire")) },
    Row { needs: Needs::ClickSelects, ..row(&[Target::OpenEnd], Keys::None, false, en!("select"), ("Click", "the end of an open wire")) },
    row(&[Target::OpenWire], Keys::None, false, en!("select"), ("Click", "an open wire")),
    row(&[Target::OpenWire], Keys::None, true, en!("move a segment"), ("Drag", "a segment of a wire")),
    Row { needs: Needs::NoBranch, ..row(&[Target::Node, Target::Wire], Keys::None, false, en!("select"), SELECTS) },
    Row { needs: Needs::Branch, ..row(&[Target::Wire], Keys::None, false, en!("select this branch"), BRANCH) },
    Row { needs: Needs::BranchSelected, ..row(&[Target::Wire], Keys::None, false, en!("select the whole wire"), BRANCH) },
    Row { needs: Needs::Slides, ..row(&[Target::Square], Keys::None, true, en!("slide along its edge"), SLIDES) },
    row(&[Target::Square], Keys::None, false, en!("select"), ("Click", "a square on the edge of a structure")),
    row(&[Target::Pill], Keys::None, false, en!("focus its terminal"), SELECTS),
    row(&[Target::FieldPill], Keys::None, false, en!("change the field"), ("Click", "the pill of a field")),
    row(&[Target::Node, Target::Wire], Keys::Shift, false, en!("add"), ADDS),
    row(&[Target::Node, Target::Wire], Keys::Ctrl, false, en!("add"), ADDS),
];

/// The lines of the table of gestures that the status bar does not name: those that act on no node, wire or terminal
/// of the diagram under the pointer, and those that are not drags and clicks of the canvas (the menus, the fields, the
/// view `Block`). Each is the cell of the gesture and the start of the cell of the target.
#[cfg(test)]
const NOT_HINTED: &[(&str, &str)] = &[
    ("Drag", "the empty canvas"),
    ("Middle drag, wheel, two fingers", "anywhere"),
    ("Drag", "the thumb of a scroll bar"),
    ("Click", "the track of a scroll bar"),
    ("Click", "the empty canvas, a wire started"),
    ("Double-click", "the empty canvas, a wire started"),
    ("Alt+click", "a wire"),
    ("Drop", "a wire from a terminal of a node that holds nothing"),
    ("Drag", "a terminal, the right edge, the bottom edge or their corner, of the block"),
    ("Double-click, or F2", "the name of a node"),
    ("Double-click", "the box of a constant"),
    ("Double-click", "the box of a named constant"),
    ("Double-click", "an element of an enlarged array"),
    ("Click", "the `+` under an enlarged array"),
    ("Double-click, or F2", "the name of a terminal of the frame"),
    ("Double-click, or F2 with nothing selected", "the title of the frame"),
    ("Click", "the default of an input of the function"),
    ("Double-click", "the default of an input of the function"),
    ("Double-click", "the tag of an element"),
    ("Double-click", "the body of a call"),
    ("Double-click", "the glyph of a"),
    ("Right-click", "a node, a wire, a terminal"),
    ("Right-click", "the edge of the frame"),
    ("Right-click", "the empty canvas"),
    ("Click", "the `+` after the tabs"),
    ("Click, twice, or drag", "the canvas, with a structure chosen"),
    ("Drop", "from the panel"),
    ("Drop", "an element of the view"),
];

/// The hint of the status bar and the cursor of the pointer.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Hint {
    pub text: String,
    /// What a drag would do, when the keys held are exactly those of one drag: the shape of the cursor.
    pub cursor: Option<CursorIcon>,
}

/// The keys of a row once the settings are read: Shift, Ctrl, Alt.
fn needs(keys: Keys, shown: &Shown) -> (bool, bool, bool) {
    match keys {
        Keys::None => (false, false, false),
        Keys::Shift => (true, false, false),
        Keys::Ctrl => (false, true, false),
        Keys::Alt => (shown.route_with_shift_alt, false, true),
    }
}

/// How a row says its keys, by the settings: `Alt+`, `Shift+Alt+`, `Ctrl+`.
fn said(keys: (bool, bool, bool)) -> String {
    let mut said = String::new();
    if keys.0 {
        said.push_str("Shift+");
    }
    if keys.1 {
        said.push_str(CTRL);
        said.push('+');
    }
    if keys.2 {
        said.push_str(ALT);
        said.push('+');
    }
    said
}

/// The hint over `over` with the modifiers `held`: every row that holds there, or, with a modifier held, those that
/// the held keys start (part of Shift+Alt, say) or do (Shift+Alt when Alt alone is the modifier, as the canvas takes
/// it). The cursor is that of the one drag whose keys are exactly those held. None when no row is left.
pub(crate) fn hint(over: Over, held: Modifiers, shown: &Shown) -> Option<Hint> {
    // A square slides with Alt as without: it keeps its rows.
    let held = if over.slides && held.alt { Modifiers::NONE } else { held };
    let held = (held.shift, held.command, held.alt);
    let any = held != (false, false, false);
    let mut parts = Vec::new();
    let mut exact = Vec::new();
    let click_wires = shown.click_terminal.wires(over.selected);
    for row in ROWS.iter().filter(|row| row.targets.contains(&over.target)) {
        let holds = match row.needs {
            Needs::Nothing => true,
            Needs::Wired => over.wired,
            Needs::Block => over.block,
            Needs::Frame => over.frame,
            Needs::Slides => over.slides,
            Needs::Named => over.named,
            Needs::ClickWires => click_wires,
            Needs::ClickSelects => !click_wires,
            Needs::NoBranch => !over.branch,
            Needs::Branch => over.branch && !over.selected,
            Needs::BranchSelected => over.branch && over.selected,
        };
        if !holds {
            continue;
        }
        let mut keys = row.keys;
        if row.swapped_by_drag_on_wire && shown.branch_on_drag {
            keys = if keys == Keys::None { Keys::Alt } else { Keys::None };
        }
        let wanted = needs(keys, shown);
        // Shift with Alt does what Alt does, unless the setting asks for both (lib.rs, the drag on a wire).
        let alt_does = keys == Keys::Alt && !shown.route_with_shift_alt && held == (true, false, true);
        let started = held.0 <= wanted.0 && held.1 <= wanted.1 && held.2 <= wanted.2;
        if any && !(started || alt_does) {
            continue;
        }
        let does = text(row.does);
        parts.push(said(wanted) + &if row.drag { tf!("drag: {does}", does) } else { tf!("click: {does}", does) });
        if row.drag && any {
            exact.push((held == wanted || alt_does).then_some(row.cursor).flatten());
        } else if any {
            exact.push(None);
        }
    }
    if parts.is_empty() {
        return None;
    }
    // The cursor takes the shape of the drag when it is the only row whose keys are exactly those held.
    let cursor = match exact.iter().flatten().collect::<Vec<_>>().as_slice() {
        [cursor] => Some(**cursor),
        _ => None,
    };
    Some(Hint { text: parts.join(" · "), cursor })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ClickTerminal;

    fn text(over: Over, held: Modifiers, shown: &Shown) -> Option<String> {
        hint(over, held, shown).map(|hint| hint.text)
    }

    fn alt() -> Modifiers {
        Modifiers { alt: true, ..Modifiers::NONE }
    }

    /// Notation 2.6: Alt+drag on a wire starts a branch, a drag moves its segment; the setting "drag on a wire" swaps
    /// the two rows, and the modifier is Shift+Alt when the setting says so.
    #[test]
    fn a_wire_says_its_drags_by_the_settings() {
        let wire = Over::of(Target::Wire);
        let plain = Shown::default();
        let said = format!("drag: move a segment · {ALT}+drag: branch · click: select · Shift+click: add · {CTRL}+click: add");
        assert_eq!(text(wire, Modifiers::NONE, &plain), Some(said));
        let branch = Shown { branch_on_drag: true, ..Shown::default() };
        let swapped = format!("{ALT}+drag: move a segment · drag: branch · click: select · Shift+click: add · {CTRL}+click: add");
        assert_eq!(text(wire, Modifiers::NONE, &branch), Some(swapped));
        let shifted = Shown { route_with_shift_alt: true, ..Shown::default() };
        let said = format!("drag: move a segment · Shift+{ALT}+drag: branch · click: select · Shift+click: add · {CTRL}+click: add");
        assert_eq!(text(wire, Modifiers::NONE, &shifted), Some(said));
    }

    /// With a modifier held, the rows that its keys start or do; the cursor changes only on the keys of one drag.
    #[test]
    fn a_modifier_held_keeps_its_rows_and_gives_the_cursor() {
        let wire = Over::of(Target::Wire);
        let plain = Shown::default();
        let held = hint(wire, alt(), &plain);
        assert_eq!(held, Some(Hint { text: format!("{ALT}+drag: branch"), cursor: Some(CursorIcon::Crosshair) }));
        // The canvas branches with Shift+Alt as it does with Alt, unless the setting asks for both: the hint says so.
        let both = Modifiers { shift: true, alt: true, ..Modifiers::NONE };
        assert_eq!(hint(wire, both, &plain), Some(Hint { text: format!("{ALT}+drag: branch"), cursor: Some(CursorIcon::Crosshair) }));
        assert_eq!(text(wire, Modifiers::COMMAND, &plain), Some(format!("{CTRL}+click: add")));
        assert_eq!(text(Over::of(Target::Node), alt(), &plain), None);
        // Shift alone, with Shift+Alt for the modifier: its rows and the row it starts, the cursor unchanged.
        let shifted = Shown { route_with_shift_alt: true, ..Shown::default() };
        let shift = Modifiers { shift: true, ..Modifiers::NONE };
        assert_eq!(hint(wire, shift, &shifted), Some(Hint { text: format!("Shift+{ALT}+drag: branch · Shift+click: add"), cursor: None }));
        assert_eq!(hint(wire, both, &shifted), Some(Hint { text: format!("Shift+{ALT}+drag: branch"), cursor: Some(CursorIcon::Crosshair) }));
    }

    /// A row shows only where its target in the table holds (notation 2.6): a wired terminal, a terminal of a block, a
    /// terminal of the frame; the cursor of Ctrl on a wired terminal is a hand.
    #[test]
    fn a_terminal_says_the_rows_that_hold_for_it() {
        let plain = Shown::default();
        let free = Over::of(Target::Output);
        // The click that comes, by the setting "click on a terminal" (notation 2.6).
        let selected = Over { selected: true, ..free };
        for (click_terminal, first, next) in [
            (ClickTerminal::SelectThenWire, "select", "start a wire"),
            (ClickTerminal::Wire, "start a wire", "start a wire"),
            (ClickTerminal::Select, "select", "select"),
        ] {
            let shown = Shown { click_terminal, ..Shown::default() };
            assert_eq!(text(free, Modifiers::NONE, &shown), Some(format!("drag: wire · click: {first}")));
            assert_eq!(text(selected, Modifiers::NONE, &shown), Some(format!("drag: wire · click: {next}")));
        }
        assert_eq!(text(free, Modifiers::COMMAND, &plain), None);
        let wired = Over { wired: true, ..free };
        assert_eq!(text(wired, Modifiers::NONE, &plain), Some(format!("drag: wire · {CTRL}+drag: move the end of its wire · click: select")));
        assert_eq!(hint(wired, Modifiers::COMMAND, &plain).map(|hint| hint.cursor), Some(Some(CursorIcon::Grab)));
        let block = Over { block: true, ..free };
        assert_eq!(text(block, alt(), &plain), Some(format!("{ALT}+drag: move it")));
        let frame = Over { frame: true, ..Over::of(Target::Input) };
        assert_eq!(text(frame, alt(), &plain), Some(format!("{ALT}+drag: slide along its edge")));
        assert_eq!(text(Over::of(Target::Resize), Modifiers::NONE, &plain).as_deref(), Some("drag: resize"));
        assert_eq!(text(Over::of(Target::Values), Modifiers::NONE, &plain).as_deref(), Some("drag: add or remove values"));
        assert_eq!(text(Over::of(Target::Pill), Modifiers::NONE, &plain).as_deref(), Some("drag: move off its terminal · click: focus its terminal"));
        assert_eq!(text(Over::of(Target::Dot), Modifiers::NONE, &plain).as_deref(), Some("drag: wire to a second input"));
        assert_eq!(text(Over::of(Target::Corner), Modifiers::NONE, &plain).as_deref(), Some("drag: enlarge"));
        assert_eq!(text(Over::of(Target::LeftEdge), Modifiers::NONE, &plain).as_deref(), Some("drag: change its width"));
    }

    /// A press on a node without a name selects it and moves nothing (the drag of a node needs a name): no `drag: move`.
    #[test]
    fn a_node_without_a_name_is_not_said_to_move() {
        let plain = Shown::default();
        let named = Over { named: true, ..Over::of(Target::Node) };
        assert_eq!(
            text(named, Modifiers::NONE, &plain).as_deref(),
            Some(&*format!("drag: move · click: select · Shift+click: add · {CTRL}+click: add"))
        );
        assert_eq!(text(Over::of(Target::Node), Modifiers::NONE, &plain), Some(format!("click: select · Shift+click: add · {CTRL}+click: add")));
    }

    /// The lines of the pointer table of notation 2.6: the cell of the gesture and the cell of the target.
    fn table() -> Vec<(String, String)> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/diagram-editing.md");
        let notation = std::fs::read_to_string(path).unwrap_or_default();
        let start = notation.find("**With the pointer.**").unwrap_or(0);
        let end = notation.find("**Scroll bars.**").unwrap_or(0);
        notation
            .get(start..end)
            .unwrap_or_default()
            .lines()
            .filter(|line| line.starts_with("| ") && !line.starts_with("| Gesture |"))
            .filter_map(|line| {
                let cells: Vec<&str> = line.split('|').map(str::trim).collect();
                Some((cells.get(1)?.to_string(), cells.get(2)?.to_string()))
            })
            .collect()
    }

    /// Both ways: each row of the hints is a line of the table of gestures (notation 2.6), and each line of the table
    /// is a row of the hints or is listed as not hinted. A line added to the table fails here until it is one or the other.
    #[test]
    fn the_hints_and_the_table_of_gestures_name_each_other() {
        let table = table();
        assert!(table.len() > 20, "the table was not found: {} lines", table.len());
        let is = |line: &(String, String), (gesture, target): (&str, &str)| line.0 == gesture && line.1.starts_with(target);
        for row in ROWS {
            assert!(table.iter().any(|line| is(line, row.notation)), "no line of the table is {:?}", row.notation);
        }
        for named in NOT_HINTED {
            assert!(table.iter().any(|line| is(line, *named)), "no line of the table is {named:?}");
        }
        for line in &table {
            let hinted = ROWS.iter().any(|row| is(line, row.notation)) || NOT_HINTED.iter().any(|named| is(line, *named));
            assert!(hinted, "the line {line:?} of the table has no hint and is not set aside in NOT_HINTED");
        }
    }
}
