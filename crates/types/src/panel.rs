//! The kinds of the elements of a panel, as data (spec 10, 11.5; `docs/architecture.md`, 13.2): one table that `check`, the runtime,
//! the panel and the window read, so that they never disagree. A kind that the table does not hold has the warning `LC5003`, takes
//! any type and any argument, and is drawn as a plain box with its name and its value.

use crate::{Bound, Ty, TyId, TypeTable};

/// A pattern of the types that a kind shows (spec 10).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shows {
    /// A number, with or without a unit, a complex number, a `duration`.
    Number,
    String,
    Bool,
    /// An enumeration, by the name of its variant; `plain`: one whose variants hold no values.
    Enum {
        plain: bool,
    },
    /// An array of numbers, of `least` to `most` dimensions: `[f64]`, `[f64; 2]`, never `[[f64]]`.
    Numbers {
        least: u8,
        most: u8,
    },
    Waveform,
    /// A struct whose fields are arrays of numbers: the first the x of the points, each other a curve.
    Curves,
    /// The `error` type.
    Error,
}

impl Shows {
    /// Whether a type, as its definition, is of this pattern of the table of the kinds (spec 10).
    pub fn matches(self, table: &TypeTable, ty: TyId, definition: &mut dyn FnMut(TyId) -> TyId) -> bool {
        match (self, table.get(ty)) {
            (Shows::Number, number) => Bound::Number.holds(number),
            (Shows::String, Ty::String) | (Shows::Bool, Ty::Bool) | (Shows::Error, Ty::ErrorValue) | (Shows::Waveform, Ty::Waveform(_)) => true,
            (Shows::Enum { plain }, Ty::Enum(variants)) => !plain || variants.iter().all(|variant| variant.values.is_empty()),
            (Shows::Numbers { least, most }, Ty::Array { element, dimensions }) => {
                (least..=most).contains(dimensions) && Bound::Number.holds(table.get(definition(*element)))
            }
            // The x, then the curves: each field an array of numbers of one dimension.
            (Shows::Curves, Ty::Struct(fields)) => {
                !fields.is_empty()
                    && fields.iter().all(|(_, field)| Shows::Numbers { least: 1, most: 1 }.matches(table, definition(*field), definition))
            }
            _ => false,
        }
    }
}

/// What an argument of a kind takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Takes {
    /// A constant of the type of the element: `default:`.
    Value,
    /// A text: `label:`.
    Text,
    /// The format of a field of `string.format` (5.4): `format:`.
    Format,
    /// An integer from `least` to `most`.
    Integer { least: i64, most: i64 },
    /// One of these words: `mode:`.
    Word(&'static [&'static str]),
}

/// An argument of a kind, besides those of every kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Argument {
    pub name: &'static str,
    pub takes: Takes,
    /// As it is written, when it is a constant; `default:` has the default of the type (7.2), `label:` the name of the element.
    pub default: Option<&'static str>,
    /// It changes what the program reads, so `check` judges it and a mistake is an error; the others only say how the element
    /// looks, and a mistake there is a warning (`LC5021`) (spec 10).
    pub judged: bool,
}

/// What a kind does with its value at run time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Run {
    /// It holds its last value.
    Value,
    /// A `button`: a press, read as its `mode:` says (`Press`).
    Press,
    /// A `chart`: each value set adds to a history of `history:` points.
    History,
}

/// How a `button` reads a press (spec 10, Q-30).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Press {
    /// True from a press to its first read: the default, and the behaviour of M0.
    #[default]
    Latched,
    /// True while it is held down.
    Held,
    /// A press counts when it is released, then stays true until its first read.
    Released,
}

impl Press {
    /// The modes, in the order of `WORDS`.
    pub const ALL: [Press; 3] = [Press::Latched, Press::Held, Press::Released];
    /// The words of `mode:`, in the order of `ALL`, as the argument of the table takes them.
    pub const WORDS: &'static [&'static str] = &["latched", "held", "released"];

    /// The word of `mode:` that says this mode.
    pub fn word(self) -> &'static str {
        match self {
            Press::Latched => "latched",
            Press::Held => "held",
            Press::Released => "released",
        }
    }

    pub fn of_word(word: &str) -> Option<Press> {
        Press::ALL.into_iter().find(|press| press.word() == word)
    }

    /// The mode whose word is nearest to this one ([`nearest_word`]): what the fix of `LC5022` writes.
    pub fn nearest(word: &str) -> Press {
        nearest_word(word, Press::WORDS).and_then(Press::of_word).unwrap_or_default()
    }

    /// Whether a press is seen by one read only, which `true` keeps until that read.
    pub fn is_taken_by_a_read(self) -> bool {
        matches!(self, Press::Latched | Press::Released)
    }

    /// Whether a release can be written: a `latched` button has nothing to release, so `false` is refused there (cli.md 6.4).
    pub fn takes_a_release(self) -> bool {
        self != Press::Latched
    }

    /// A press (`true`) or a release (`false`) written to a button, whoever writes it (spec 10): whether a `released` button is
    /// then held down and not released yet, given whether it was, and what the next read sees, `None` when that does not change.
    pub fn on_write(self, was_down: bool, pressed: bool) -> (bool, Option<bool>) {
        match (self, pressed) {
            (Press::Latched | Press::Held, _) => (false, Some(pressed)),
            // A press that no read has taken yet stays.
            (Press::Released, true) => (true, None),
            (Press::Released, false) => (false, was_down.then_some(true)),
        }
    }
}

/// Of these words, the one nearest to this text by the edit distance of their characters, the first on a tie; `None` when there is
/// none. Only the first 64 characters count, so a long text costs no more than a short one.
pub fn nearest_word(text: &str, words: &[&'static str]) -> Option<&'static str> {
    let typed: Vec<char> = text.chars().take(64).collect();
    let mut best: Option<(&'static str, usize)> = None;
    for word in words {
        let distance = edit_distance(&typed, word);
        if best.is_none_or(|(_, least)| distance < least) {
            best = Some((word, distance));
        }
    }
    best.map(|(word, _)| word)
}

/// The first kind of the table on which an argument of this name is judged, as `mode:` on a `button`: written on another kind, it
/// is an error (`LC5022`), not a warning, since it was meant to change what the program reads.
pub fn judged_on(name: &str) -> Option<&'static Kind> {
    KINDS.iter().find(|kind| kind.argument(name).is_some_and(|argument| argument.judged && argument.takes != Takes::Value))
}

/// The edit distance between two texts, in characters.
fn edit_distance(a: &[char], b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut current = Vec::with_capacity(b.len() + 1);
        current.push(i + 1);
        for (j, cb) in b.iter().enumerate() {
            let substitute = previous.get(j).copied().unwrap_or(usize::MAX).saturating_add(usize::from(ca != cb));
            let insert = current.get(j).copied().unwrap_or(usize::MAX).saturating_add(1);
            let delete = previous.get(j + 1).copied().unwrap_or(usize::MAX).saturating_add(1);
            current.push(substitute.min(insert).min(delete));
        }
        previous = current;
    }
    previous.last().copied().unwrap_or(0)
}

/// The role of a widget, as AccessKit names it, which the crate `panel` gives its node: set with the widgets of `numeric`,
/// `text_box`, `button`, `switch` and `led` (step 4a of 0.6.0), `chart` and `graph` (4b), *(proposed for the others: step
/// 4c)*.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    SpinButton,
    TextInput,
    Button,
    Switch,
    ComboBox,
    Label,
    Status,
    Figure,
}

/// The widget that draws a kind, which the crate `panel` turns into its drawing function (architecture 13.2): data here, so
/// that a kind names its widget in the table, and a kind of a library one day names one of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Widget {
    Numeric,
    TextBox,
    Button,
    Switch,
    Dropdown,
    Led,
    Chart,
    Graph,
    Error,
}

/// A size on the panel, in the units of the canvas (spec 11).
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Size {
    pub width: i64,
    pub height: i64,
}

/// One kind of spec 10.
#[derive(Debug, PartialEq, Eq)]
pub struct Kind {
    pub name: &'static str,
    pub shows: &'static [Shows],
    /// What a message says that it shows.
    pub shows_text: &'static str,
    /// The role of the widget as a control; `None`: the kind is no control (`LC5020`).
    pub control: Option<Role>,
    /// The role of the widget as an indicator; `None`: the kind is no indicator (`LC5020`).
    pub indicator: Option<Role>,
    /// Its arguments, `default:` and `label:` first.
    pub arguments: &'static [Argument],
    pub run: Run,
    /// The widget that draws it.
    pub widget: Widget,
    /// Label included, on the grid of 8 (spec 11.5): set with the snapshots of the widgets.
    pub size: Size,
    /// A smaller size is drawn at this one.
    pub least: Size,
    /// A `default:` that a fix can give as an example, for a kind that holds several types; `None` for a kind whose type no
    /// `default:` can give (an `error`: `none` is no constant of a `default:`; a `graph`).
    pub example_default: Option<&'static str>,
}

impl Kind {
    pub fn argument(&self, name: &str) -> Option<&'static Argument> {
        self.arguments.iter().find(|argument| argument.name == name)
    }

    /// The type of every element of this kind, when it holds only one (spec 10, rule 2): a `bool`, a `string` or an `error`.
    pub fn one_type(&self) -> Option<Ty> {
        match self.shows {
            [Shows::Bool] => Some(Ty::Bool),
            [Shows::String] => Some(Ty::String),
            [Shows::Error] => Some(Ty::ErrorValue),
            _ => None,
        }
    }

    /// Whether an element of type `found` and of this kind (none for an element parameter) can be passed to a parameter
    /// `element expected` (spec 10.1, `LC5024`): exactly that type, units included, and a kind that shows it. A type that is
    /// not known, on either side, says nothing: an element that says no type takes `expected` (spec 10, rule 4), and a
    /// broken type has its own diagnostic. The two tests that `check` judges an element argument by, each with its message.
    pub fn element_fits(kind: Option<&Kind>, table: &TypeTable, found: TyId, expected: TyId, definition: &mut dyn FnMut(TyId) -> TyId) -> bool {
        if table.has_error(found) || table.has_error(expected) {
            return true;
        }
        table.matches(found, expected) && kind.is_none_or(|kind| kind.shows_type(table, expected, definition))
    }

    pub fn takes_direction(&self, control: bool) -> bool {
        if control { self.control.is_some() } else { self.indicator.is_some() }
    }

    /// Whether a widget of this kind can show this type (spec 10): the one rule that `check` judges an element by and that
    /// the inspector lists the kinds of an element by. A type that is not known shows in any kind: its diagnostic says what
    /// is wrong. `definition` follows a declared type to what it stands for, through the libraries that the caller knows.
    pub fn shows_type(&self, table: &TypeTable, ty: TyId, definition: &mut dyn FnMut(TyId) -> TyId) -> bool {
        if table.has_error(ty) {
            return true;
        }
        let ty = definition(ty);
        self.shows.iter().any(|shows| shows.matches(table, ty, definition))
    }

    /// A written size, or the default one, never below the least (spec 11.5).
    pub fn drawn_size(&self, written: Option<Size>) -> Size {
        drawn_size(written, self.size, self.least)
    }
}

/// `default:`, which every kind takes.
pub const DEFAULT: Argument = Argument { name: "default", takes: Takes::Value, default: None, judged: true };
const LABEL: Argument = Argument { name: "label", takes: Takes::Text, default: None, judged: false };
const FORMAT: Argument = Argument { name: "format", takes: Takes::Format, default: None, judged: false };
/// `mode:` of a `button`, which changes what the program reads: on another kind it is an error, not a warning (`LC5022`).
pub const MODE: Argument = Argument { name: "mode", takes: Takes::Word(Press::WORDS), default: Some("latched"), judged: true };
const HISTORY: Argument = Argument { name: "history", takes: Takes::Integer { least: 1, most: 100_000 }, default: Some("500"), judged: false };

const PLAIN: &[Argument] = &[DEFAULT, LABEL];

const fn size(width: i64, height: i64) -> Size {
    Size { width, height }
}

/// The kinds of spec 10, in its order.
pub static KINDS: &[Kind] = &[
    Kind {
        name: "numeric",
        shows: &[Shows::Number],
        shows_text: "a number",
        control: Some(Role::SpinButton),
        indicator: Some(Role::Label),
        arguments: &[DEFAULT, LABEL, FORMAT],
        run: Run::Value,
        widget: Widget::Numeric,
        size: size(144, 48),
        least: size(64, 40),
        example_default: Some("default: 0 V"),
    },
    Kind {
        name: "text_box",
        shows: &[Shows::String],
        shows_text: "a `string`",
        control: Some(Role::TextInput),
        indicator: Some(Role::Label),
        arguments: PLAIN,
        run: Run::Value,
        widget: Widget::TextBox,
        size: size(160, 48),
        least: size(64, 40),
        example_default: Some("default: \"\""),
    },
    Kind {
        name: "button",
        shows: &[Shows::Bool],
        shows_text: "a `bool`",
        control: Some(Role::Button),
        indicator: None,
        arguments: &[DEFAULT, LABEL, MODE],
        run: Run::Press,
        widget: Widget::Button,
        size: size(96, 40),
        least: size(48, 24),
        example_default: Some("default: false"),
    },
    Kind {
        name: "switch",
        shows: &[Shows::Bool],
        shows_text: "a `bool`",
        control: Some(Role::Switch),
        indicator: Some(Role::Switch),
        arguments: PLAIN,
        run: Run::Value,
        widget: Widget::Switch,
        size: size(64, 48),
        least: size(48, 40),
        example_default: Some("default: false"),
    },
    Kind {
        name: "dropdown",
        shows: &[Shows::Enum { plain: true }],
        shows_text: "an enumeration whose variants hold no values",
        control: Some(Role::ComboBox),
        indicator: Some(Role::Label),
        arguments: PLAIN,
        run: Run::Value,
        widget: Widget::Dropdown,
        size: size(144, 48),
        least: size(64, 40),
        example_default: Some("default: Mode.Off"),
    },
    Kind {
        name: "led",
        shows: &[Shows::Bool, Shows::Enum { plain: false }],
        shows_text: "a `bool` or an enumeration",
        control: None,
        indicator: Some(Role::Status),
        arguments: PLAIN,
        run: Run::Value,
        widget: Widget::Led,
        size: size(64, 48),
        least: size(24, 40),
        example_default: Some("default: false"),
    },
    Kind {
        name: "chart",
        shows: &[Shows::Number, Shows::Numbers { least: 1, most: 2 }, Shows::Waveform],
        shows_text: "a number, an array of numbers or a `waveform`",
        control: None,
        indicator: Some(Role::Figure),
        arguments: &[DEFAULT, LABEL, HISTORY],
        run: Run::History,
        widget: Widget::Chart,
        size: size(320, 200),
        least: size(120, 96),
        example_default: Some("default: 0 V"),
    },
    Kind {
        name: "graph",
        shows: &[Shows::Curves, Shows::Numbers { least: 2, most: 2 }],
        shows_text: "a struct of arrays of numbers or a `[f64; 2]`",
        control: None,
        indicator: Some(Role::Figure),
        arguments: PLAIN,
        run: Run::Value,
        widget: Widget::Graph,
        size: size(320, 200),
        least: size(120, 96),
        // A constant becomes a `[f64; 2]` only where one is expected (spec 3.2), and a `default:` alone expects nothing.
        example_default: None,
    },
    Kind {
        name: "error",
        shows: &[Shows::Error],
        shows_text: "an `error`",
        control: None,
        indicator: Some(Role::Status),
        arguments: PLAIN,
        run: Run::Value,
        widget: Widget::Error,
        size: size(240, 80),
        least: size(120, 48),
        example_default: None,
    },
];

/// The size of a kind that the table does not hold, and its least size (spec 11.5).
pub const OTHER_SIZE: Size = size(144, 48);
pub const OTHER_LEAST: Size = size(64, 40);

/// The arguments that an element of a kind that the table does not hold has, besides any other: those of every kind.
pub const EVERY_KIND: &[Argument] = PLAIN;

/// The kind of this name, when the table holds it.
pub fn kind(name: &str) -> Option<&'static Kind> {
    KINDS.iter().find(|kind| kind.name == name)
}

/// The kinds of the table, in its order (spec 10).
pub fn kinds() -> impl Iterator<Item = &'static Kind> {
    KINDS.iter()
}

/// The kinds tried, in order, for a control and for an indicator whose kind nobody chose ([`usual_kind`]): a `bool` is a `switch`,
/// which keeps its value, rather than a `button`, and is shown by a `led`, as any enumeration is; an array is a `chart`.
const USUAL_CONTROLS: &[&str] = &["numeric", "text_box", "switch", "dropdown"];
const USUAL_INDICATORS: &[&str] = &["numeric", "text_box", "led", "error", "chart", "graph"];

/// The kind that an element of the type `ty` gets when nobody chose one ("Add to the front panel", `docs/diagram-editing.md`,
/// 2.6): none for a type that no kind shows in this direction, and for a type that is not known. `definition` as in
/// [`Kind::shows_type`].
pub fn usual_kind(table: &TypeTable, ty: TyId, control: bool, definition: &mut dyn FnMut(TyId) -> TyId) -> Option<&'static Kind> {
    if table.has_error(ty) {
        return None;
    }
    let tried = if control { USUAL_CONTROLS } else { USUAL_INDICATORS };
    tried.iter().filter_map(|name| kind(name)).find(|kind| kind.shows_type(table, ty, definition))
}

/// The names of the kinds, in the order of the table, as a message lists them.
pub fn names() -> impl Iterator<Item = &'static str> {
    KINDS.iter().map(|kind| kind.name)
}

/// How a `button` with this `mode:` reads a press; `None` for a kind that holds no press. A word that is not a mode, which `check`
/// refuses (`LC5022`), reads as the default.
pub fn press(kind_name: &str, mode: Option<&str>) -> Option<Press> {
    kind(kind_name).filter(|kind| kind.run == Run::Press)?;
    Some(mode.and_then(Press::of_word).unwrap_or_default())
}

/// The integer that an argument which takes [`Takes::Integer`] gives, written as an integer of the language with its sign
/// (`500`, `100_000`, `0x400`): `None` for another text, or one beyond its bounds, which `check` warns of (`LC5021`, spec 10).
pub fn integer_within(negative: bool, digits: &str, least: i64, most: i64) -> Option<i64> {
    crate::integer::value(negative, digits)
        .filter(|value| (i128::from(least)..=i128::from(most)).contains(value))
        .and_then(|value| i64::try_from(value).ok())
}

/// How many points the history of an element of this kind keeps (spec 10): its `history:` when it is written as an integer within
/// the bounds of the table, given as its sign and its digits, or the default of the table, an argument that is not judged being
/// drawn as if it were not written; `None` for a kind that keeps no history.
pub fn history(kind_name: &str, written: Option<(bool, &str)>) -> Option<usize> {
    let argument = kind(kind_name).filter(|kind| kind.run == Run::History)?.argument(HISTORY.name)?;
    let Takes::Integer { least, most } = argument.takes else { return None };
    let read = |(negative, digits): (bool, &str)| integer_within(negative, digits, least, most);
    let points = written.and_then(read).or_else(|| argument.default.and_then(|default| read((false, default))))?;
    usize::try_from(points).ok()
}

fn drawn_size(written: Option<Size>, default: Size, least: Size) -> Size {
    let size = written.unwrap_or(default);
    Size { width: size.width.max(least.width), height: size.height.max(least.height) }
}

/// The room between two elements of the automatic place (spec 11.5).
pub const GAP: i64 = 8;

/// An element as the `layout` section places it: its kind, and its entry when it has one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry<'a> {
    pub kind: &'a str,
    /// The top-left corner of an element with an entry, which is fixed; `None` for a free element.
    pub at: Option<(i64, i64)>,
    /// The size its entry writes: a free element has none, and is at its default size.
    pub size: Option<Size>,
}

/// Where an element is drawn on the panel, and at what size.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Rect {
    pub x: i64,
    pub y: i64,
    pub size: Size,
}

/// Where each element is, in the order of the `panel` section (spec 11.5): a fixed element where its entry says, at its size drawn;
/// the free ones in one column at x = 0, at their default size, the first at y = 0, or 8 under the lowest bottom edge of the fixed
/// ones, and each next one 8 under the one before. From the file alone, so that every reader places them alike.
pub fn places(entries: &[Entry<'_>]) -> Vec<Rect> {
    let size_of = |entry: &Entry<'_>| match kind(entry.kind) {
        Some(kind) => kind.drawn_size(entry.size),
        None => drawn_size(entry.size, OTHER_SIZE, OTHER_LEAST),
    };
    let lowest = entries
        .iter()
        .filter_map(|entry| entry.at.map(|(_, y)| y.saturating_add(size_of(entry).height)))
        .max()
        .map(|bottom| bottom.saturating_add(GAP));
    let mut next = lowest.unwrap_or(0);
    entries
        .iter()
        .map(|entry| {
            let size = size_of(entry);
            match entry.at {
                Some((x, y)) => Rect { x, y, size },
                None => {
                    let size = Entry { size: None, ..*entry };
                    let size = size_of(&size);
                    let y = next;
                    next = next.saturating_add(size.height).saturating_add(GAP);
                    Rect { x: 0, y, size }
                }
            }
        })
        .collect()
}

#[cfg(test)]
mod tests;
