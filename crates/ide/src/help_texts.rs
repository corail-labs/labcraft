//! What the help says of all that is no function (ide.md 4): a structure, a wire, a constant, a panel, a line of `Project`, a
//! code. The one place of these texts. What a code means is the table of `docs/cli.md` 5, built into the app, never a copy.
//!
//! A text names a command, an entry of a menu or a key by its id, which [`fill`] writes as the window shows it: `{name:ide.arrange}`,
//! `{entry:AddArm}`, `{key:ide.delete}`.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use craft_keymap::{CommandRef, Keymap};
use kit_i18n::en;
use labcraft_diagram::StructureKind;
use labcraft_editor::Entry;
use labcraft_engine::view::ViewKind;
use labcraft_types::Code;

use crate::pane::Pane;
use crate::{keys, table};

/// What the help says of a thing, and the page on the same subject, from the root of the repository.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Text {
    /// In English, as `also`: what shows it translates it, before [`fill`].
    pub says: &'static str,
    /// What holds for all of its family, after it.
    pub also: &'static str,
    pub page: &'static str,
}

const fn text(says: &'static str, page: &'static str) -> Text {
    Text { says, also: "", page }
}

/// A section of `docs/ide.md`, whose name stands whole: so the CI runs the test of the pages when that document changes.
macro_rules! ide {
    ($section:literal) => {
        concat!("docs/ide.md", $section)
    };
}

const PANELS: &str = ide!("#4-the-panels");
const VIEWS: &str = ide!("#3-the-tabs-of-a-function");
const DRAWING: &str = "docs/diagram-editing.md#27-drawing-with-the-mouse";
const FUNCTIONS: &str = "docs/language-spec-v0.md#4-functions";
const PANEL_SECTION: &str = "docs/language-spec-v0.md#10-panel-panel-section";
/// The document of the codes: each family has its own section.
const CODES: &str = "docs/cli.md";

/// `text` with the names and the keys that it stands for, as the window shows them now.
pub(crate) fn fill(text: &str, keymap: &Keymap) -> String {
    let mut filled = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('{') {
        filled.push_str(before);
        let Some((asked, next)) = after.split_once('}') else {
            rest = after;
            continue;
        };
        match named(asked, keymap) {
            Some(name) => filled.push_str(&name),
            None => filled.push_str(asked),
        }
        rest = next;
    }
    filled + rest
}

/// The entries of the menus of the canvas, by the name of their variant.
static ENTRIES: LazyLock<BTreeMap<String, Entry>> = LazyLock::new(|| Entry::ALL.iter().map(|entry| (format!("{entry:?}"), *entry)).collect());

fn named(asked: &str, keymap: &Keymap) -> Option<String> {
    let (kind, id) = asked.split_once(':')?;
    let name = match kind {
        "name" => table::name(id).to_owned(),
        // A command with no key now has its name.
        "key" => keys::key_of(keymap, &CommandRef::new(id)).unwrap_or_else(|| table::name(id).to_owned()),
        "entry" => table::entry(*ENTRIES.get(id)?).to_owned(),
        _ => return None,
    };
    (!name.is_empty()).then_some(name)
}

pub(crate) fn structure(kind: StructureKind) -> Text {
    let (says, page) = match kind {
        StructureKind::Match => (
            en!("Runs one of its arms, chosen by the value that enters at its top left: a boolean, an integer, a text or an enumeration. Click a \
             tab to see its arm. The first wire makes the arms; `{entry:AddArm}`, in its right-click menu, adds one."),
            "docs/language-spec-v0.md#61-branching-match",
        ),
        StructureKind::Handle => (
            en!("Runs one of its arms, chosen by an error: `ok` when there is none, `other` for all that has no arm of its own. An error that \
             the arm does not give back is cleared."),
            "docs/language-spec-v0.md#73-handling-by-category-handle",
        ),
        StructureKind::For => (
            en!("Runs its body once for each element of an array, or for each number of a range such as `0..10`. Drop a wire on its right edge, \
             from inside, to take a value out: every one in an array, or the last. `{entry:AddCarry}`, in its right-click menu, keeps a \
             value from one turn to the next."),
            "docs/language-spec-v0.md#62-for-loop-for",
        ),
        StructureKind::Loop => (
            en!("Runs its body at least once, and again until the value wired to `until` is true. An error in a carry stops it too, unless \
             `{entry:ContinueOnError}` is checked in its right-click menu."),
            "docs/language-spec-v0.md#63-while-loop-loop--until",
        ),
        StructureKind::Events => (
            en!("Waits for something to happen, then runs the arm of what came: a control that the operator changes, a notifier that another \
             loop sends, or a time that runs out. The `+` after its tabs adds an arm."),
            "docs/language-spec-v0.md#65-waiting-for-events-events",
        ),
    };
    Text { says, also: en!("Drag its header to move it, its right or its bottom edge to resize it."), page }
}

/// What crosses the edge of a loop, by the part that it is, as `structure.remove_part` names it (`carry x`): none for its `until`.
pub(crate) fn part(part: &str) -> Option<Text> {
    let (kind, _) = part.split_once(' ')?;
    let (says, also) = match kind {
        "carry" => (
            en!(
                "A value kept from one turn to the next. Its first value enters at the left edge, and there the body reads the value of this turn. At \
             the right edge, the body gives the value for the next turn; the last one goes out."
            ),
            en!(
                "{key:ide.delete} removes it, from both edges. While the body does not read it, `{entry:MakeCollect}` and `{entry:MakeLast}` are in \
             its right-click menu at the right edge."
            ),
        ),
        "collect" => (
            en!("One value per turn, in an array. The body gives it a value at each turn, and the array goes out once the loop has ended."),
            en!("`{entry:MakeLast}`, in its right-click menu, keeps only the value of the last turn. {key:ide.delete} removes it."),
        ),
        "last" => (
            en!("The value of the last turn. The body gives it a value at each turn, and only the one of the turn that ends the loop goes out."),
            en!("`{entry:MakeCollect}`, in its right-click menu, keeps the value of every turn. {key:ide.delete} removes it."),
        ),
        "in" => (
            en!(
                "What the `for` goes through: an array, or a range such as `0..10`, enters here. The body reads the element of this turn, or its number."
            ),
            en!(
                "With several of these, they go on together, and the shortest ends the `for`. {key:ide.delete} removes one of them, never the only one."
            ),
        ),
        _ => return None,
    };
    Some(Text { says, also, page: "docs/language-spec-v0.md#62-for-loop-for" })
}

/// What a wire carries, as its help tells it apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Carries {
    /// A number, with a unit or not: [`fill`] never sees `{unit}`, which the help writes first.
    Number {
        unit: bool,
    },
    Duration,
    Timestamp,
    Bool,
    Text,
    Bytes,
    Enum,
    Struct,
    Array,
    Waveform,
    Session,
    Queue,
    Notifier,
    Error,
    Order,
    Function,
    /// A type that is not known.
    Unknown,
}

pub(crate) fn wire(carries: Carries) -> Text {
    let says = match carries {
        Carries::Number { unit: true } => {
            en!("A number in `{unit}`. An input in another unit of the same kind gets it converted, as `mV` to `V`; any other kind is refused.")
        }
        Carries::Number { unit: false } => en!("A number without a unit. `core.with_unit` gives it one."),
        Carries::Duration => en!("A length of time."),
        Carries::Timestamp => en!("A date and a time."),
        Carries::Bool => en!("True or false. It can choose the arm of a `match`, or stop a `loop`."),
        Carries::Text => en!("A text."),
        Carries::Bytes => en!("Raw bytes, such as the answer of an instrument."),
        Carries::Enum => en!("One value of a list. A `match` chooses an arm by it."),
        Carries::Struct => en!("Several values together, each with its name. `{entry:TakeField}`, in its right-click menu, reads one."),
        Carries::Array => en!("A list of values of one type. A `for` takes them one by one."),
        Carries::Waveform => en!("Samples at a regular interval, with the time of the first and the interval."),
        Carries::Session => en!("A connection to an instrument or a device. Wire it through each node that uses it: they then run in that order."),
        Carries::Queue => en!("A queue between loops: one puts values in, another takes them out, the oldest first."),
        Carries::Notifier => en!("A signal between loops: it holds the last value sent, and wakes the loops that wait for it."),
        Carries::Error => {
            en!("An error, or `none`. After an error, the nodes along this wire do no work, but those that close or switch off something, and the \
             error goes on. A `handle` decides what to do with it.")
        }
        Carries::Order => en!("It carries no value: the node at its end waits for the one at its start."),
        Carries::Function => en!("A function given as a value. `core.call` runs it."),
        Carries::Unknown => en!("A value that goes from one node to others. Its type is not known yet."),
    };
    let also = if carries == Carries::Order {
        ""
    } else {
        en!("In its right-click menu, `{entry:InsertNode}` puts a node in it, and `{entry:BranchToNode}` takes its value to one more.")
    };
    Text { says, also, page: "docs/visual-notation.md#41-wire-families" }
}

pub(crate) const OPEN_WIRE: Text = text(
    en!("It goes nowhere yet, so the function does not run. Click its end, then click it again to go on; {key:ide.delete} removes it."),
    DRAWING,
);

pub(crate) fn constant(enlarges: bool) -> Text {
    let also = if enlarges { en!("Drag its corner to make it larger.") } else { "" };
    Text { says: en!("A value written on the canvas. Double-click it to change it. One wire can take it to several inputs."), also, page: DRAWING }
}

pub(crate) fn terminal(input: bool) -> Text {
    if input {
        text(en!("What the function receives from whoever calls it. With a default, a call can leave it out."), FUNCTIONS)
    } else {
        text(en!("What the function gives back to whoever calls it."), FUNCTIONS)
    }
}

pub(crate) const SEVERAL: Text = text(
    en!("What you do now acts on all that is selected. The right-click menu can arrange these nodes, put them in a structure, or make a \
     function of them."),
    "docs/diagram-editing.md#26-gestures-and-keys",
);

pub(crate) const ELEMENT: Text =
    text(en!("A control gives a value to the program, an indicator shows one. Its kind and its settings are above."), PANEL_SECTION);

pub(crate) const TYPE: Text =
    text(en!("What a type of the project is made of: the fields of a struct, or the values of an enumeration. Click one to change it."), VIEWS);

pub(crate) const PAGE: Text =
    text(en!("What your library is: its name, its version, its functions. Tick `Private` to keep a function for the library alone."), VIEWS);

/// A view of a tab: none for the diagram, whose help is that of a canvas with nothing selected.
pub(crate) fn view(kind: ViewKind) -> Option<Text> {
    Some(match kind {
        ViewKind::Diagram => return None,
        ViewKind::Text => text(
            en!("The file of the function, as it is on the disk. What you type here changes the diagram, and the diagram changes it."),
            ide!("#7-the-text-of-a-function"),
        ),
        ViewKind::Panel => text(en!("What the person who runs the program sees. Drag an element from `Palette` to add it."), PANEL_SECTION),
        ViewKind::Block => text(
            en!("The block that a call of this function draws. Drag a terminal to move it."),
            "docs/language-spec-v0.md#112-terminals-of-the-block-terminals-section",
        ),
        ViewKind::Type => TYPE,
        ViewKind::Page => PAGE,
    })
}

pub(crate) const LINKED_LOST: Text =
    text(en!("A library of another folder that this project cannot use now. Its page says why, and what to do."), FUNCTIONS);

/// A function or a type that `functions.list` left out, or has not given yet.
pub(crate) const NOT_LISTED: Text = text(en!("The list of the functions does not have it, or not yet. Open it to see what it is."), FUNCTIONS);

pub(crate) const FOLDER: Text = text(en!("A library of your project. Its name comes before that of its functions: `psu.set_voltage`."), FUNCTIONS);

pub(crate) const LIBRARY: Text =
    text(en!("A library that comes with LabCraft. Every project can call its functions; they can be read, not changed."), PANELS);

pub(crate) const LINKED: Text = text(
    en!(
        "A library of another folder, which this project uses where it is. Its functions can be called here, and changed in the project where it lives."
    ),
    FUNCTIONS,
);

/// A panel (ide.md 4). Those to come say what they will do in their own words ([`crate::planned`]): none here.
pub(crate) fn panel(pane: &Pane) -> Option<Text> {
    let says = match pane {
        Pane::Project => {
            en!("The functions and the types of your project, each in its own file. Click one to open it, right-click it to run, rename or delete \
             it; `+` makes a new one.")
        }
        Pane::Palette => {
            en!("What you can place on the canvas: the structures, then the functions, by library. Drag one there. {key:ide.quick_insert}, on the \
             canvas, searches the same list.")
        }
        Pane::Search => {
            en!("Where the project says a text: in a name, a constant or the documentation. Or every use of a function, a type or an element of a \
             front panel: {key:ide.find_uses} lists those of the call selected, or of what the tab shows. Click a line to go to its node. \
             {key:ide.find} finds a text in the function shown alone.")
        }
        Pane::Inspector => {
            en!("What is selected, and the fields that change it. With nothing selected, it is the function itself: add its inputs and its \
             outputs there.")
        }
        Pane::Problems => {
            en!("The errors, which keep a function from running, and the warnings, which do not. Click a line to go to its node; \
             {key:ide.next_problem} goes to the next one of the function shown. {key:ide.help} on a line says what it means.")
        }
        Pane::Run => {
            en!("How the last run of the function ended, and what it gave. Choose here what it runs on: a simulated bench or the real \
             instruments.")
        }
        Pane::Console => {
            en!("The lines that the last run of the function wrote with `console.write_line`, as they come, each with its time. `Copy` in the \
             menu of a right click copies a line.")
        }
        _ => return None,
    };
    Some(text(says, PANELS))
}

pub(crate) const PLANNED: &str = ide!("#6-what-is-planned");

/// A text typed in the view `Text` that does not read, and a problem of LabCraft itself: lines of `Problems` that have no code.
pub(crate) const UNWRITTEN: Text = text(
    en!("What you typed is not written yet: the file keeps its last text that reads. Correct it in the view `Text`."),
    ide!("#7-the-text-of-a-function"),
);
pub(crate) const OF_LABCRAFT: Text =
    text(en!("This is about LabCraft, not your program. The button of the line, when it has one, opens what to correct."), ide!("#2-the-window"));

/// What to do about each family of codes (cli.md 5), by the first two digits, when the diagnostic brings no fix: the sentence, and the
/// heading of its table.
const FAMILIES: &[(&str, &str, &str)] = &[
    ("LC00", en!("Look at the file itself, outside LabCraft: its name, its size, whether it can be read."), "#reading-a-file-lc00-lc01"),
    ("LC01", en!("Correct the file at the place that the message gives."), "#reading-a-file-lc00-lc01"),
    (
        "LC10",
        en!("Correct the text in the view `Text`, at the place that the message gives, or undo your last change ({key:history.undo})."),
        "#syntax-lc10",
    ),
    ("LC20", en!("Check the name: its spelling, the library before it, and whether something else has it already."), "#names-lc20"),
    ("LC21", en!("Look at the inputs of this node: each one without a default takes one wire or one constant."), "#calls-lc21"),
    ("LC30", en!("The value and what receives it do not agree. Convert the value before it, or wire another one."), "#types-and-units-lc30"),
    (
        "LC40",
        en!("Click the line to see the node on the canvas, then follow its wires: where they come from, and what its structure must give."),
        "#dataflow-and-structures-lc40-lc41",
    ),
    ("LC41", en!("The program runs, but may not do what you expect. If it is what you want, leave it so."), "#dataflow-and-structures-lc40-lc41"),
    (
        "LC50",
        en!("This is about the front panel, the layout or the block. Correct it in the view `Panel`, `Block` or `Diagram`, or in `Text`."),
        "#panel-layout-icon-lc50",
    ),
    ("LC60", en!("`{name:ide.format_file}`, in the view `Text`, writes the file in its usual form."), "#fmt-lc60"),
    ("LC70", en!("Only the drawing is concerned, not what the program does."), "#diagram-lc70"),
    ("LC71", en!("Run the function again: its new values will fit the diagram."), "#diagram-lc70"),
];

/// The codes that the sentence of their family does not fit.
const OWN: &[(Code, &str)] = &[
    (Code::Lc0099, en!("This is a defect of LabCraft, not of your program: please report it on GitHub.")),
    (Code::Lc2016, en!("If the function calls itself on purpose, make sure that it stops. Else, call another function.")),
    (Code::Lc2017, en!("The type cannot hold itself: take out one of the types that lead back to it.")),
    (Code::Lc2021, en!("Take out one of the calls that lead from one library back to the first, or move the function into it.")),
    (Code::Lc2103, en!("Give this line one name for each output of its node, `_` for an output that you do not use.")),
    (Code::Lc5025, OPEN_WIRE.says),
];

/// What to do about a code, and its page.
pub(crate) fn what_to_do(code: Code) -> (&'static str, String) {
    let family = FAMILIES.iter().find(|(family, ..)| code.as_str().starts_with(family));
    let (says, anchor) = family.map_or(("", ""), |(_, says, anchor)| (*says, *anchor));
    let own = OWN.iter().find(|(own, _)| *own == code).map(|(_, says)| *says);
    (own.unwrap_or(says), format!("{CODES}{anchor}"))
}

/// The document whose tables say what each code means, the one that `cargo xtask codes` checks against the list of the codes.
const DOCUMENT: &str = include_str!("../../../docs/cli.md");

/// What a code means: the first sentence of its column "Problem".
pub(crate) fn meaning(code: Code) -> &'static str {
    static MEANINGS: LazyLock<BTreeMap<&str, &str>> = LazyLock::new(|| {
        let section = DOCUMENT.split_once("\n## 5. Diagnostic codes").map_or("", |(_, section)| section);
        let section = section.split_once("\n## ").map_or(section, |(section, _)| section);
        let row = |line: &'static str| {
            let mut cells = line.strip_prefix("| `")?.split(" | ");
            let code = cells.next()?.strip_suffix('`')?;
            let problem = cells.nth(1)?.trim();
            // `(#14) `: the issue, first, says nothing here.
            let problem = problem.strip_prefix("(#").and_then(|rest| rest.split_once(") ")).map_or(problem, |(_, problem)| problem);
            Some((code, first_sentence(problem)))
        };
        section.lines().filter_map(row).collect()
    });
    MEANINGS.get(code.as_str()).copied().unwrap_or_default()
}

/// `text` up to the end of its first sentence, a point before a space and a capital or a name of code, without that point.
fn first_sentence(text: &str) -> &str {
    let ends = |at: usize| text.get(at + 2..).is_some_and(|next| next.starts_with(|first: char| first.is_uppercase() || first == '`'));
    let end = text.match_indices(". ").map(|(at, _)| at).find(|at| ends(*at));
    end.and_then(|end| text.get(..end)).unwrap_or(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const KINDS: [Carries; 18] = [
        Carries::Number { unit: true },
        Carries::Number { unit: false },
        Carries::Duration,
        Carries::Timestamp,
        Carries::Bool,
        Carries::Text,
        Carries::Bytes,
        Carries::Enum,
        Carries::Struct,
        Carries::Array,
        Carries::Waveform,
        Carries::Session,
        Carries::Queue,
        Carries::Notifier,
        Carries::Error,
        Carries::Order,
        Carries::Function,
        Carries::Unknown,
    ];

    /// Every text, by what it is on.
    fn every_text() -> Vec<(String, Text)> {
        let mut texts: Vec<(String, Text)> = StructureKind::ALL.map(|kind| (kind.keyword().to_owned(), structure(kind))).into();
        texts.extend(["carry x", "collect x", "last x", "in x"].map(|on| (on.to_owned(), part(on).unwrap())));
        texts.extend(KINDS.map(|carries| (format!("{carries:?}"), wire(carries))));
        texts.extend(
            [ViewKind::Text, ViewKind::Panel, ViewKind::Block, ViewKind::Type, ViewKind::Page].map(|kind| (format!("{kind:?}"), view(kind).unwrap())),
        );
        texts.extend(crate::pane::PANELS.iter().filter_map(|(pane, name, _)| Some(((*name).to_owned(), panel(pane)?))));
        texts.extend([true, false].map(|input| (format!("terminal {input}"), terminal(input))));
        texts.extend([true, false].map(|enlarges| (format!("constant {enlarges}"), constant(enlarges))));
        let others = [NOT_LISTED, OPEN_WIRE, SEVERAL, ELEMENT, FOLDER, LIBRARY, UNWRITTEN, OF_LABCRAFT];
        texts.extend(others.into_iter().enumerate().map(|(at, text)| (format!("other {at}"), text)));
        for code in Code::ALL {
            let (says, page) = what_to_do(*code);
            texts.push((code.as_str().to_owned(), Text { says, also: "", page: page.leak() }));
        }
        texts
    }

    /// Whole sentences, each name and each key one that the window has, each page a heading of the repository.
    #[test]
    fn each_text_is_whole_and_its_page_exists() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let keymap = keys::keymap(craft_keymap::Platform::Windows);
        let mut documents: BTreeMap<&str, String> = BTreeMap::new();
        for (on, text) in every_text() {
            assert!(text.says.ends_with('.') && (text.also.is_empty() || text.also.ends_with('.')), "{on}: {text:?}");
            for asked in [text.says, text.also].iter().flat_map(|text| text.split('{').skip(1)).filter_map(|rest| rest.split('}').next()) {
                assert!(asked == "unit" || named(asked, &keymap).is_some(), "{on}: `{asked}` names nothing");
            }
            let (file, wanted) = text.page.split_once('#').unwrap_or_else(|| panic!("{on}: {}", text.page));
            let document = documents.entry(file).or_insert_with(|| std::fs::read_to_string(root.join(file)).unwrap());
            assert!(document.lines().any(|line| line.starts_with('#') && crate::help::anchor(line) == wanted), "{on}: {}", text.page);
        }
    }

    /// A panel without its text says nothing of itself: each has one, here or, still to come, in `planned.rs`.
    #[test]
    fn each_panel_has_its_text() {
        for (pane, name, _) in crate::pane::PANELS {
            assert!(panel(pane).is_some() != !crate::planned::will(pane).is_empty(), "{name}");
        }
    }

    #[test]
    fn each_code_says_what_it_means() {
        for code in Code::ALL {
            let meaning = meaning(*code);
            assert!(!meaning.is_empty() && !meaning.contains(" | "), "{}: {meaning}", code.as_str());
        }
        assert_eq!(meaning(Code::Lc2001).split(',').next(), Some("Unknown value"));
        assert!(meaning(Code::Lc4107).starts_with("The carry trap: "));
        assert_eq!(meaning(Code::Lc2016), "Function that calls itself, directly or across files: a run stops at the limit of call depth (8.2)");
    }

    #[test]
    fn a_first_sentence_ends_at_a_point_before_a_capital() {
        assert_eq!(first_sentence("One. Two."), "One");
        assert_eq!(first_sentence("`a.b` is 1.5. `c` too"), "`a.b` is 1.5");
        assert_eq!(first_sentence("e.g. this one"), "e.g. this one");
        assert_eq!(first_sentence("Alone"), "Alone");
    }

    #[test]
    fn a_text_has_the_names_and_the_keys_of_the_window() {
        let keymap = keys::keymap(craft_keymap::Platform::Windows);
        assert_eq!(fill("{key:history.undo}, `{entry:AddArm}`, {name:ide.arrange}.", &keymap), "Ctrl+Z, `Add arm…`, Arrange.");
        assert_eq!(fill("no {such}, no { end", &keymap), "no such, no  end");
    }
}
