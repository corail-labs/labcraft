//! L4: the editing operations of `docs/commands.md`, section 6.7, as pure functions over the text of the files
//! (`docs/architecture.md`, 12.3). Each reads the texts it needs, applies one operation, and returns the new texts with
//! what it named and renamed (commands.md 9.3), or an error of section 3 of commands.md. The rules of the gestures that
//! change the text are here, once, for the IDE and the agent: the name that an insertion gives (N-14), a value bound to an
//! output that takes the name of the output and gives it back when unwired, the hole written where the text cannot leave a
//! place out, what a delete removes with a node (commands.md 9.1, visual notation 2.4).
//!
//! No history, no file, no thread. What an operation must know of the checked program (the signature of a call, the type
//! errors that a wire would make) comes through [`Judge`], which `engine` implements from the kept check of the session,
//! so that this crate reads no library itself. Every text it gives is in canonical form (spec 5.2) and reads again: a text
//! that does not is `internal`, a bug of this crate, which the fuzzing looks for (12.10).
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable,
    clippy::indexing_slicing,
    clippy::string_slice
)]
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet, HashSet};

use labcraft_check::MemberPlaces;
use labcraft_types::{Diagnostic, Limits, WireName};

mod add;
mod bindings;
mod block;
mod constant;
mod cycle;
mod default;
mod delete;
mod extract;
mod fill;
mod follow;
mod form;
mod fragment;
mod frame;
mod imports;
mod into;
mod keep;
mod layout;
mod library;
mod members;
mod model;
mod names;
mod notches;
mod open;
mod outputs;
mod panel;
mod parts;
mod places;
mod readers;
mod reframe;
mod refs;
mod rename;
mod route;
mod scope;
mod select;
mod settle;
mod signature;
mod surround;
mod type_args;
mod whole;
mod wire;

pub use block::BlockAt;
pub use default::{DefaultReading, default_reading};
pub use extract::extract;
pub use follow::{Followed, follow_renames};
pub use form::{Form, FormKind, Member, keep_unit, type_form, with_unit};
pub use fragment::MAX_FRAGMENT;
pub use frame::Within;
pub use library::{Imports, LibraryRename, Prefixes, library_name, rename_library, write_prefixes};
pub use members::{members_of, unknown_member, uses_unknown};
pub use names::{of_function_output, of_type, writes_name};
pub use route::MAX_VIA;
pub use select::{Kept, Named, selectable, still_selectable};
pub use signature::doc_of;
pub use signature::{Terminal, new_function};
pub use surround::{element_of, match_arms};
pub use whole::{import_definition, new_type, rename_function, rename_type};

#[cfg(test)]
mod tests;

/// At most this many characters of a text that a caller gave go into a message, then `…` (as `wire.occupied` shows what
/// an input holds).
const SHOWN: usize = 60;

/// A text that a caller gave, cut for a message.
pub fn cut(text: &str) -> String {
    if text.chars().count() <= SHOWN {
        return text.to_owned();
    }
    let mut shown: String = text.chars().take(SHOWN - 1).collect();
    shown.push('…');
    shown
}

/// The texts an operation may read, by path in the project (commands.md 2).
#[derive(Clone, Debug, Default)]
pub struct Files<'a> {
    texts: BTreeMap<&'a str, &'a str>,
}

impl<'a> Files<'a> {
    pub fn new() -> Self {
        Files::default()
    }

    pub fn insert(&mut self, path: &'a str, text: &'a str) {
        self.texts.insert(path, text);
    }

    pub fn get(&self, path: &str) -> Option<&'a str> {
        self.texts.get(path).copied()
    }

    /// Each text, by its path, in the order of the paths.
    pub fn iter(&self) -> impl Iterator<Item = (&'a str, &'a str)> + '_ {
        self.texts.iter().map(|(path, text)| (*path, *text))
    }
}

/// A position of `layout`, in canvas units (spec 11, commands.md 9.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Point {
    pub x: i64,
    pub y: i64,
}

impl Point {
    pub(crate) const ZERO: Point = Point { x: 0, y: 0 };

    pub(crate) fn plus(self, by: Point) -> Point {
        Point { x: self.x.saturating_add(by.x), y: self.y.saturating_add(by.y) }
    }
}

/// The bound of a coordinate (spec 11, *proposed*).
pub const MAX_COORDINATE: i64 = 1_000_000;

/// One operation of the catalog, read from the parameters of its command by `engine`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Op {
    /// `node.add`: `call` is a function as a call names it, a struct type, or a variant that holds values.
    NodeAdd {
        file: String,
        call: String,
        at: Option<Point>,
        name: Option<String>,
        /// A wire to insert the node into.
        into: Option<String>,
        within: Within,
    },
    /// `constant.add`: `value` is a constant written as in a file (`240 V`).
    ConstantAdd {
        file: String,
        value: String,
        at: Option<Point>,
        name: Option<String>,
        within: Within,
    },
    /// `constant.set`: `value` is a constant written as in a file, for the named constant `constant`.
    ConstantSet {
        file: String,
        constant: String,
        value: String,
    },
    /// `node.delete`.
    NodeDelete {
        file: String,
        nodes: Vec<String>,
    },
    /// `wire.connect`.
    WireConnect {
        file: String,
        from: String,
        to: String,
        /// The arm of a `yield` that `to` names.
        arm: Option<String>,
        replace: bool,
        accept_mismatch: bool,
        /// How each loop that the wire leaves takes the value out (commands.md 6.7).
        through: Option<Through>,
    },
    /// `wire.disconnect`.
    WireDisconnect {
        file: String,
        wire: String,
        /// The arm of a `yield` that the wire reaches.
        arm: Option<String>,
        /// The end of an open wire, `value -> ?`, when the value has several (commands.md 9.11).
        at: Option<Point>,
    },
    /// `wire.leave`: an open wire from `from` through `via` to `at`, in the frame of the value (commands.md 9.11).
    WireLeave {
        file: String,
        from: String,
        /// The body that binds the value `from`, when a name of several bodies is meant.
        within: Within,
        at: Point,
        via: Vec<Point>,
    },
    /// `wire.enter`: the notch by which `from` enters `structure`, at the height `y` of its edge, and the route outside, `via` (spec 11).
    WireEnter {
        file: String,
        from: String,
        structure: String,
        y: i64,
        via: Vec<Point>,
    },
    /// `node.resize`: the size of a named constant that is a text or an array; with no size, it goes (commands.md 9.11).
    NodeResize {
        file: String,
        node: String,
        size: Option<Point>,
    },
    /// `node.move`: the nodes of one frame by `by`, each fixed.
    NodeMove {
        file: String,
        nodes: Vec<String>,
        by: Point,
    },
    /// `frame.resize`: `frame size (w, h)`, or `frame ys size (w, h)` for the structure `inside`; with no size, its
    /// entry goes.
    FrameResize {
        file: String,
        inside: Option<String>,
        size: Option<Point>,
    },
    /// `terminal.move`: `input x at y`, `output x at y`, `input total.k at y` for a notch, or `output scaled.latest at y` for an output of a
    /// structure.
    TerminalMove {
        file: String,
        terminal: Terminal,
        y: i64,
    },
    /// `node.place`: one node at `at` in its frame, fixed.
    NodePlace {
        file: String,
        node: String,
        at: Point,
    },
    /// `node.reframe`: the nodes of one frame into the frame of `within`, the first at `at`, each fixed; `through` says how
    /// each value that leaves a loop goes out of it, by its name.
    NodeReframe {
        file: String,
        nodes: Vec<String>,
        within: Within,
        at: Option<Point>,
        through: BTreeMap<String, Through>,
    },
    /// `node.set_view`: `None` is `default`, which removes the view.
    NodeSetView {
        file: String,
        nodes: Vec<String>,
        view: Option<labcraft_graph::View>,
    },
    /// `layout.arrange`: `nodes` is `None` when the command names no node.
    LayoutArrange {
        file: String,
        nodes: Option<Vec<String>>,
        /// As `view.select` names them, with the arm of a `yield` that the name alone does not tell apart.
        wires: Vec<WireName>,
        terminals: Vec<String>,
        /// A branch to arrange.
        within: Within,
    },
    WireRoute {
        file: String,
        wire: String,
        arm: Option<String>,
        via: Vec<Point>,
        at: Option<Point>,
    },
    /// `input.set_constant`: `value` is a constant written as in a file.
    InputSetConstant {
        file: String,
        to: String,
        /// The arm of a `yield` that `to` names.
        arm: Option<String>,
        value: String,
        replace: bool,
        accept_mismatch: bool,
        /// The named constant whose comments are copied above the line that holds the input.
        comments_of: Option<String>,
    },
    /// `input.clear_constant`.
    InputClearConstant {
        file: String,
        to: String,
        /// The arm of a `yield` that `to` names.
        arm: Option<String>,
    },
    /// `input.set_element`: the name of an element; `None` leaves a hole.
    InputSetElement {
        file: String,
        to: String,
        element: Option<String>,
    },
    /// `input.add_value`: holes after the last value of a variadic parameter or the last element of an array.
    InputAddValue {
        file: String,
        to: String,
        count: usize,
    },
    /// `input.remove_value`: a value of a variadic parameter or an element of an array.
    InputRemoveValue {
        file: String,
        to: String,
    },
    /// `value.rename`: a value, or a label (`#close`).
    ValueRename {
        file: String,
        value: String,
        name: String,
    },
    /// `node.set_label`: the node that starts on `line`, from 1.
    NodeSetLabel {
        file: String,
        line: u32,
        label: String,
    },
    /// `node.set_template`: `template` is a string literal as the text writes it.
    NodeSetTemplate {
        file: String,
        node: String,
        template: String,
    },
    /// `node.set_unit`: the unit of a `core.with_unit` or a `core.unitless`, as the text writes it without its brackets
    /// (`V`); none takes it away.
    NodeSetUnit {
        file: String,
        node: String,
        unit: Option<String>,
    },
    /// `node.set_types`: the type arguments of a call, each as the text writes it (`f64[A]`); none removes them.
    NodeSetTypes {
        file: String,
        node: String,
        types: Vec<String>,
    },
    /// `fragment.paste`: `text` holds a function, whose body goes into the frame, its top-left corner at `at`.
    FragmentPaste {
        file: String,
        text: String,
        at: Point,
        within: Within,
    },
    /// `structure.surround`: the nodes of one frame in a new structure, or an empty one in the frame of `within` when
    /// `nodes` is empty (commands.md 9.6).
    StructureSurround {
        file: String,
        kind: StructureKind,
        nodes: Vec<String>,
        selector: Option<String>,
        over: Option<String>,
        /// The arm that takes the nodes.
        arm: Option<String>,
        within: Within,
        /// The corner of the structure in the frame of its nodes, or in that of `within`; moved to hold its nodes.
        at: Option<Point>,
        /// Its `frame … size`, grown to hold its nodes.
        size: Option<Point>,
    },
    /// `structure.add_arm`.
    StructureAddArm {
        file: String,
        structure: String,
        patterns: String,
    },
    /// `structure.set_patterns`.
    StructureSetPatterns {
        file: String,
        structure: String,
        arm: String,
        patterns: String,
    },
    /// `structure.add_carry`.
    StructureAddCarry {
        file: String,
        structure: String,
        name: String,
        initial: Option<String>,
        ty: Option<String>,
    },
    /// `structure.add_clause`.
    StructureAddClause {
        file: String,
        structure: String,
        over: String,
        name: Option<String>,
    },
    /// `structure.add_collect`; `y`, the height of its output, from the origin of the frame of the loop.
    StructureAddCollect {
        file: String,
        structure: String,
        value: String,
        name: Option<String>,
        y: Option<i64>,
    },
    /// `structure.add_last`, in the same way.
    StructureAddLast {
        file: String,
        structure: String,
        value: String,
        name: Option<String>,
        y: Option<i64>,
    },
    /// `structure.add_until`: `until value`, or a hole, in a `for` (commands.md 9.10).
    StructureAddUntil {
        file: String,
        structure: String,
        value: Option<String>,
    },
    /// `structure.add_yield`: the arm `arm`, by its patterns, yields `value` as a new output, at the height `y`.
    StructureAddYield {
        file: String,
        structure: String,
        arm: String,
        value: String,
        name: Option<String>,
        y: Option<i64>,
    },
    /// `structure.remove_part`: an arm by its patterns, `carry x`, `in x`, `collect y`, `last y` or `until` of a `for`.
    StructureRemovePart {
        file: String,
        structure: String,
        part: String,
    },
    /// `structure.set_passage`: a part `carry x`, `collect y` or `last y` of a loop becomes another of the three.
    StructureSetPassage {
        file: String,
        structure: String,
        part: String,
        to: Passage,
    },
    /// `structure.inline_carry` (#808): a carry of a loop gives way to its initial value, which its readers read.
    StructureInlineCarry {
        file: String,
        structure: String,
        carry: String,
    },
    /// `structure.set_carry_type` (#829): the type on the line of a carry of a loop is written, changed, or removed (`ty`
    /// none).
    StructureSetCarryType {
        file: String,
        structure: String,
        carry: String,
        ty: Option<String>,
    },
    /// `structure.set_option`.
    StructureSetOption {
        file: String,
        structure: String,
        option: StructureOption,
        on: bool,
    },
    /// `function.set_doc`: an empty text removes the documentation.
    FunctionSetDoc {
        file: String,
        doc: String,
    },
    /// `type.add_member`: a field of type `ty`, or a variant that holds `values`, at `position`, or the last.
    TypeAddMember {
        file: String,
        name: String,
        ty: Option<String>,
        values: Option<Vec<String>>,
        position: Option<u64>,
    },
    /// `type.rename_member`: the field or the variant `member`, and every use of it in the project.
    TypeRenameMember {
        file: String,
        member: String,
        name: String,
    },
    /// `type.set_member`: the type of a field, or the types of the values of a variant.
    TypeSetMember {
        file: String,
        member: String,
        ty: Option<String>,
        values: Option<Vec<String>>,
    },
    /// `type.move_member`: `position` is its place after the command, from 0.
    TypeMoveMember {
        file: String,
        member: String,
        position: u64,
    },
    TypeRemoveMember {
        file: String,
        member: String,
    },
    /// `type.set_alias`: the type that an alias names.
    TypeSetAlias {
        file: String,
        ty: String,
    },
    /// `type.set_doc`: an empty text removes the documentation.
    TypeSetDoc {
        file: String,
        doc: String,
    },
    /// `signature.add`: `ty` and `default` as a file writes them; `position` among the terminals of its side.
    SignatureAdd {
        file: String,
        terminal: Terminal,
        ty: String,
        default: Option<String>,
        position: Option<u64>,
    },
    /// `signature.remove`.
    SignatureRemove {
        file: String,
        terminal: Terminal,
    },
    /// `signature.rename`: in the file of the function, and in the calls of the files of the project that name the input.
    SignatureRename {
        file: String,
        terminal: Terminal,
        name: String,
    },
    /// `signature.set_type`.
    SignatureSetType {
        file: String,
        terminal: Terminal,
        ty: String,
    },
    /// `signature.update_readers`: what reads an input follows its kind, a value or an element.
    SignatureUpdateReaders {
        file: String,
        terminal: Terminal,
    },
    /// `signature.set_default`: `None` makes the input required.
    SignatureSetDefault {
        file: String,
        terminal: Terminal,
        default: Option<String>,
    },
    /// `signature.set_doc`: an empty text removes the description.
    SignatureSetDoc {
        file: String,
        terminal: Terminal,
        doc: String,
    },
    /// `block.set_terminal`: the line of `terminal` in the `terminals` section; `None` removes it.
    BlockSetTerminal {
        file: String,
        terminal: Terminal,
        at: Option<BlockAt>,
    },
    /// `block.set_size`: `top N` and `left N`, each when given; `Some(None)` removes one.
    BlockSetSize {
        file: String,
        top: Option<Option<u32>>,
        left: Option<Option<u32>>,
    },
    /// `block.set_band`: `None` removes the line.
    BlockSetBand {
        file: String,
        band: Option<labcraft_graph::BandPlace>,
    },
    /// `block.set_color`, `block.set_fill` and `block.set_stroke`: `#RRGGBB` as given; `None` removes the line.
    BlockSetColour {
        file: String,
        role: labcraft_graph::ColourRole,
        colour: Option<String>,
    },
    /// `block.set_outline`: the items of the section, one per line; `None` removes it.
    BlockSetOutline {
        file: String,
        outline: Option<String>,
    },
    /// `block.reset`: the `terminals` and `outline` sections go.
    BlockReset {
        file: String,
    },
    /// `panel.add`: `direction name: kind`, a `control` when `control`; fixed at `at` when it is given.
    PanelAdd {
        file: String,
        kind: String,
        control: bool,
        name: Option<String>,
        at: Option<Point>,
    },
    /// `panel.delete`.
    PanelDelete {
        file: String,
        elements: Vec<String>,
    },
    /// `panel.move`: the elements by `by`, each fixed.
    PanelMove {
        file: String,
        elements: Vec<String>,
        by: Point,
    },
    /// `panel.free`: their `element` entries go.
    PanelFree {
        file: String,
        elements: Vec<String>,
    },
    /// `panel.resize`: `None` removes the size of its entry.
    PanelResize {
        file: String,
        element: String,
        size: Option<Point>,
    },
    /// `panel.rename`: an element that shows an input or an output is renamed with it, its callers included.
    PanelRename {
        file: String,
        element: String,
        name: String,
    },
    /// `panel.set_kind`: `control` is `None` to keep the direction.
    PanelSetKind {
        file: String,
        element: String,
        kind: String,
        control: Option<bool>,
    },
    /// `panel.set_argument`: `value` as an argument holds it; `None` removes the argument.
    PanelSetArgument {
        file: String,
        element: String,
        argument: String,
        value: Option<String>,
    },
}

/// An option of a loop (spec 6.2, 6.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StructureOption {
    ContinueOnError,
    Parallel,
}

/// How a loop takes a value out (commands.md 6.7, `wire.connect`): a carry that holds its last value, a `collect`, or a
/// `last`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Passage {
    Carry,
    Collect,
    Last,
}

/// `through`: one passage for every loop that a wire leaves, or one per loop, from the inside out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Through {
    All(Passage),
    Each(Vec<Passage>),
}

/// The structures of spec 6: `events` from 0.7.0 (6.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StructureKind {
    Match,
    Handle,
    For,
    Loop,
    Events,
}

impl StructureKind {
    pub fn parse(text: &str) -> Option<StructureKind> {
        match text {
            "match" => Some(StructureKind::Match),
            "handle" => Some(StructureKind::Handle),
            "for" => Some(StructureKind::For),
            "loop" => Some(StructureKind::Loop),
            "events" => Some(StructureKind::Events),
            _ => None,
        }
    }

    pub fn keyword(self) -> &'static str {
        match self {
            StructureKind::Match => "match",
            StructureKind::Handle => "handle",
            StructureKind::For => "for",
            StructureKind::Loop => "loop",
            StructureKind::Events => "events",
        }
    }
}

impl Op {
    /// The file it edits.
    pub fn file(&self) -> &str {
        match self {
            Op::NodeAdd { file, .. }
            | Op::ConstantAdd { file, .. }
            | Op::ConstantSet { file, .. }
            | Op::NodeDelete { file, .. }
            | Op::WireConnect { file, .. }
            | Op::WireDisconnect { file, .. }
            | Op::WireLeave { file, .. }
            | Op::WireEnter { file, .. }
            | Op::NodeResize { file, .. }
            | Op::NodeMove { file, .. }
            | Op::FrameResize { file, .. }
            | Op::TerminalMove { file, .. }
            | Op::NodePlace { file, .. }
            | Op::NodeReframe { file, .. }
            | Op::NodeSetView { file, .. }
            | Op::LayoutArrange { file, .. }
            | Op::WireRoute { file, .. }
            | Op::InputSetConstant { file, .. }
            | Op::InputClearConstant { file, .. }
            | Op::InputSetElement { file, .. }
            | Op::InputAddValue { file, .. }
            | Op::InputRemoveValue { file, .. }
            | Op::ValueRename { file, .. }
            | Op::NodeSetLabel { file, .. }
            | Op::NodeSetTemplate { file, .. }
            | Op::NodeSetUnit { file, .. }
            | Op::NodeSetTypes { file, .. }
            | Op::FragmentPaste { file, .. }
            | Op::StructureSurround { file, .. }
            | Op::StructureAddArm { file, .. }
            | Op::StructureSetPatterns { file, .. }
            | Op::StructureAddCarry { file, .. }
            | Op::StructureAddClause { file, .. }
            | Op::StructureAddCollect { file, .. }
            | Op::StructureAddLast { file, .. }
            | Op::StructureAddUntil { file, .. }
            | Op::StructureAddYield { file, .. }
            | Op::StructureRemovePart { file, .. }
            | Op::StructureSetPassage { file, .. }
            | Op::StructureInlineCarry { file, .. }
            | Op::StructureSetCarryType { file, .. }
            | Op::StructureSetOption { file, .. }
            | Op::FunctionSetDoc { file, .. }
            | Op::TypeAddMember { file, .. }
            | Op::TypeRenameMember { file, .. }
            | Op::TypeSetMember { file, .. }
            | Op::TypeMoveMember { file, .. }
            | Op::TypeRemoveMember { file, .. }
            | Op::TypeSetAlias { file, .. }
            | Op::TypeSetDoc { file, .. }
            | Op::SignatureAdd { file, .. }
            | Op::SignatureRemove { file, .. }
            | Op::SignatureRename { file, .. }
            | Op::SignatureSetType { file, .. }
            | Op::SignatureUpdateReaders { file, .. }
            | Op::SignatureSetDefault { file, .. }
            | Op::SignatureSetDoc { file, .. }
            | Op::BlockSetTerminal { file, .. }
            | Op::BlockSetSize { file, .. }
            | Op::BlockSetBand { file, .. }
            | Op::BlockSetColour { file, .. }
            | Op::BlockSetOutline { file, .. }
            | Op::BlockReset { file }
            | Op::PanelAdd { file, .. }
            | Op::PanelDelete { file, .. }
            | Op::PanelMove { file, .. }
            | Op::PanelFree { file, .. }
            | Op::PanelResize { file, .. }
            | Op::PanelRename { file, .. }
            | Op::PanelSetKind { file, .. }
            | Op::PanelSetArgument { file, .. } => file,
        }
    }
}

/// What an operation gives: the texts it changed, by path, and what it named and renamed (commands.md 9.3). A text that
/// comes out as it went in is not in `texts`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Edited {
    pub texts: BTreeMap<String, String>,
    pub names: BTreeMap<&'static str, String>,
    /// What it named, when that is several names: `nodes` of `node.move`, as a command names them after it.
    pub lists: BTreeMap<&'static str, Vec<String>>,
    /// The places and the sizes that it wrote where they can differ from those given: `at` and `size` of
    /// `structure.surround`.
    pub points: BTreeMap<&'static str, Point>,
    pub renamed: Vec<Renamed>,
}

/// A value that the rules of the gestures renamed as well (visual notation 2.4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Renamed {
    pub file: String,
    pub from: String,
    pub to: String,
}

/// An error of section 3 of commands.md.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditError {
    pub code: &'static str,
    pub message: String,
    /// The parameter it is about, when it is about one.
    pub parameter: Option<&'static str>,
    /// For `edit.unknown`, the nearest names; for `edit.ambiguous`, what the name names.
    pub expected: Vec<String>,
}

impl EditError {
    pub(crate) fn new(code: &'static str, message: impl Into<String>) -> EditError {
        EditError { code, message: message.into(), parameter: None, expected: Vec::new() }
    }

    pub(crate) fn of(mut self, parameter: &'static str) -> EditError {
        self.parameter = Some(parameter);
        self
    }

    pub(crate) fn expecting(mut self, expected: Vec<String>) -> EditError {
        self.expected = expected;
        self
    }

    pub(crate) fn invalid(parameter: &'static str, message: impl Into<String>) -> EditError {
        EditError::new("params.invalid", message).of(parameter)
    }

    pub(crate) fn internal(message: impl Into<String>) -> EditError {
        EditError::new("internal", message)
    }
}

/// What a name of a call names, as the check of the session sees it from a file (commands.md 6.7, `node.add`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Callable {
    pub kind: Kind,
    /// The library that the file must `use` for it, when the call names one (`visa` for `visa.open`).
    pub library: Option<String>,
    /// Its inputs, in order: the parameters of a function, the fields of a struct, the values of a variant (no name).
    pub inputs: Vec<Input>,
    /// The names of its outputs, in order; a struct or a variant has one, the name of its type.
    pub outputs: Vec<String>,
    /// How many type arguments a call can write (spec 3.5): the type variables of a generic primitive, `T` of `queue.new<T>`;
    /// none for a function of the user, a struct or a variant.
    pub generics: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Function,
    Struct,
    Variant,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Input {
    /// Empty for a value of a variant, which has no name.
    pub name: String,
    pub required: bool,
    /// `parts: string...` (spec 5.4).
    pub variadic: bool,
    /// After a variadic parameter, a parameter is wired by name only (R-11).
    pub named_only: bool,
    /// An element parameter (spec 10.1): it takes the name of an element, which neither a wire nor a constant gives.
    pub element: bool,
    /// A parameter of kind *unit* or *category* (spec, appendix A): it takes text written in the call, which no wire gives.
    pub literal: Option<Literal>,
}

impl Input {
    /// Whether what a call gives it reads no value, whatever values have that name: a unit, a category or an element (R-1, R-5).
    pub(crate) fn takes_no_value(&self) -> bool {
        self.literal.is_some() || self.element
    }
}

/// The text that a parameter takes in place of a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Literal {
    /// `[V]` (R-5).
    Unit,
    /// `io.timeout` (R-1).
    Category,
}

/// What `Judge::callable` finds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Lookup {
    Found(Callable),
    /// Nothing of that name: the nearest names, for `edit.unknown`.
    Unknown(Vec<String>),
}

/// A library as a copy out of one of its files names it: its name, as `use` writes it, and those of its functions and types.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OwnLibrary {
    pub name: String,
    pub declares: BTreeSet<String>,
}

/// What an operation must know of the checked program, which `engine` gives from the kept check of the session.
pub trait Judge {
    /// What `call` names, seen from `file`: `visa.open`, `settle` (a function of the same library), `Point`, `Reading.Value`.
    fn callable(&self, file: &str, call: &str) -> Lookup;

    /// What `call` names as the check resolves it in `file` as it is; none when the check resolves nothing. Unlike the answer of
    /// [`Judge::callable`], this one looks for no library that `file` does not use, and for no nearest names, so that a command can ask
    /// about each call of a function.
    fn resolved(&self, file: &str, call: &str) -> Option<Callable> {
        match self.callable(file, call) {
            Lookup::Found(callable) => Some(callable),
            Lookup::Unknown(_) => None,
        }
    }

    /// The errors of `file` when its text is `text`, the rest of the project as it is: what a wire changes in them tells
    /// a wire of the wrong type.
    fn errors(&self, file: &str, text: &str) -> Vec<Diagnostic>;

    /// The entries of `layout`, by their ids in `text`, whose value depends on the structure that it would enter, in `file` when its text is
    /// `text`, the rest of the project as it is ([`labcraft_check::Resolved::notches_in_a_cycle`]).
    fn notches_in_a_cycle(&self, file: &str, text: &str) -> HashSet<labcraft_graph::Id> {
        let _ = (file, text);
        HashSet::new()
    }

    /// The entries of `layout`, by their ids in `text`, that name the error that a structure keeps on the bottom line of its frame, in `file`
    /// when its text is `text`, the rest of the project as it is ([`labcraft_check::Resolved::bottom_errors`]).
    fn bottom_errors(&self, file: &str, text: &str) -> HashSet<labcraft_graph::Id> {
        let _ = (file, text);
        HashSet::new()
    }

    /// Where the drawing of `file`, when its text is `text`, places each node, in its frame: what a move by `[dx, dy]`
    /// of a node placed automatically starts from (architecture 12.3). None when the function is not drawn.
    fn places(&self, file: &str, text: &str) -> Vec<Place> {
        let _ = (file, text);
        Vec::new()
    }

    /// The wires of the function of `file` as the drawing of `text` routes them, one per reader that a `wire` entry can
    /// name: what `wire.route` names, and the trunk that a junction follows (notation 2.5). Empty when it is not drawn.
    fn wires(&self, file: &str, text: &str) -> Vec<WireDrawn> {
        let _ = (file, text);
        Vec::new()
    }

    /// The open wires of the function of `file` as the drawing of `text` draws them, each with the body that binds its
    /// value (notation 2.7). Empty when it is not drawn.
    fn open_wires(&self, file: &str, text: &str) -> Vec<OpenDrawn> {
        let _ = (file, text);
        Vec::new()
    }

    /// The least size of each frame of the function of `file` as the drawing of `text` draws it, from its origin: what
    /// its content needs, whatever its `frame … size` entry (spec 11). Empty when it is not drawn.
    fn frames(&self, file: &str, text: &str) -> Vec<FrameDrawn> {
        let _ = (file, text);
        Vec::new()
    }

    /// The type of a value of `file` when its text is `text`, as the check sees it: the value `name` bound on `line`, from
    /// 1, by a line, a pattern, a clause or a carry, or the input of the function of that name when `line` is 0. What a
    /// structure needs to know of its selector and of what crosses it (commands.md 9.6).
    fn value_type(&self, file: &str, text: &str, line: u32, name: &str) -> ValueType {
        let _ = (file, text, line, name);
        ValueType::default()
    }

    /// The fields that a path can read from the value that [`Judge::value_type`] finds, in the order of their declaration,
    /// a struct in a struct listed in full (`source.limit`), three levels down at most (notation 2.7, "A field of a
    /// struct"). None when the check does not know its type; empty for a type that is no struct.
    fn fields_of(&self, file: &str, text: &str, line: u32, name: &str) -> Option<FieldList> {
        let _ = (file, text, line, name);
        None
    }

    /// The fields of a `string.format` template, `literal` as the text writes it between its quotes, each once in the
    /// order they first appear (spec 5.4); or the message of `check` for a template whose fields do not read (R-12).
    fn template(&self, literal: &str) -> Result<Vec<String>, String> {
        let _ = literal;
        Err("this judge reads no template".to_owned())
    }

    /// The file of the project that declares the function that `call` names, seen from `file`, as the project shows its
    /// path: what tells the calls that `signature.rename` updates. None for a primitive, a function of a library outside
    /// the project, or a name that it does not know.
    fn function_file(&self, file: &str, call: &str) -> Option<String> {
        let _ = (file, call);
        None
    }

    /// Whether `bracket`, the id of a `[f]` in `text`, the text of `file`, is an array of a function, and not a unit or an
    /// array of a value (R-5): what tells the `[f]` that `function.rename` updates.
    fn array_of_function(&self, file: &str, text: &str, bracket: labcraft_graph::Id) -> bool {
        let _ = (file, text, bracket);
        false
    }

    /// The file of the project that declares the type that `path` names, seen from `file` (`Step`, `stations.Step`), as
    /// the project shows its path: what tells the uses that `type.rename` updates. None for a type of the language, of a
    /// library outside the project, or a name that it does not know.
    fn type_file(&self, file: &str, path: &str) -> Option<String> {
        let _ = (file, path);
        None
    }

    /// Where each file that the check read names the member `member` of the type that `file` declares, by the path of the
    /// file as the project shows it: what `type.rename_member` rewrites. A file that names it nowhere has none. An error
    /// when the check cannot tell, since the type or one that it holds has an error: the file of that error, when known.
    fn places_of_member(&self, file: &str, member: &str) -> Result<BTreeMap<String, MemberPlaces>, Option<String>> {
        let _ = (file, member);
        Err(None)
    }

    /// Whether a file of the library of `file` imports a library `name`, by the first name of its `use` (`a` for `use
    /// a.b`), the names compared normalized (R-20): a function or a type of that library cannot bear it (R-1). `file`, as
    /// the project shows its path, need not exist yet: its folder is its library, as the file system names it.
    fn imports_library(&self, file: &str, name: &str) -> bool {
        let _ = (file, name);
        false
    }

    /// The types of the library of `file` whose name R-1 refuses to a value (`LC2014`), as the check judges it: neither an
    /// opaque type nor an alias of one (spec 3.2). What the name that a command gives to a value leaves (N-14).
    fn refused_types(&self, file: &str) -> BTreeSet<String> {
        let _ = file;
        BTreeSet::new()
    }

    /// The library of `file` when it is one shipped with LabCraft, out of the project: the nodes copied from it are pasted
    /// where nothing of that library is around them. None for a file of the project.
    fn shipped_library(&self, file: &str) -> Option<OwnLibrary> {
        let _ = file;
        None
    }

    /// The library that a path of a constant names, seen from `file` (commands.md 9.2): the longest of its prefixes, the
    /// whole path left out, that names a library the project knows, its own, one delivered with LabCraft or one of its
    /// lib paths, whether `file` imports it or not: `serial` for `serial.StopBits.Two`, `a.b` for `a.b.T.V`. None when
    /// its first name names no library (`Verdict.Pass`, `p.volts`). When `of_a_value`, the first name is also a value of
    /// the function: the path names the library only if the rest of it names something of that library (a function, a
    /// type, a variant of an enumeration); otherwise it reads a field of the value (`file.volts`), and it is None.
    fn library_of_path(&self, file: &str, path: &str, of_a_value: bool) -> Option<String> {
        let _ = (file, path, of_a_value);
        None
    }

    /// The short name of what `path` names in the library of `file` itself, where it is in scope
    /// without `use` (spec 4): `to_volts` for `meas.to_volts` seen from a file of `meas`. None for a
    /// name already short, one of another library, and one that the library does not hold.
    fn own_name(&self, file: &str, path: &str) -> Option<String> {
        let _ = (file, path);
        None
    }
}

/// `name.taken` of `parameter`: a function cannot bear the name of a library that a file of its library imports (R-1).
pub fn imported_name(name: &str, parameter: &'static str) -> EditError {
    EditError::new("name.taken", format!("`{}` is the name of a library that a file of the library imports: choose another name", cut(name)))
        .of(parameter)
}

/// The type of a value, as far as a structure needs it (commands.md 9.6), and as the check writes it (`f64[V]`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ValueType {
    pub kind: TypeKind,
    pub shown: String,
    /// A type that `shown` names and that the file cannot write, since another library keeps it for itself (spec 4.4).
    pub private: Option<String>,
}

impl ValueType {
    /// Refuses to write the type of the value `name` where the file would name a private type of another library.
    pub(crate) fn refuse_private(&self, parameter: &'static str, name: &str) -> Result<(), EditError> {
        let Some(private) = &self.private else { return Ok(()) };
        Err(EditError::invalid(
            parameter,
            format!(
                "the type of `{}` is `{}`, and `{}` is private to its library: this file cannot write that name (spec 4.4)",
                cut(name),
                cut(&self.shown),
                cut(private)
            ),
        ))
    }
}

/// A field of a value, as a path reads it after the value (`source`, `limit` for `.source.limit`), its type as the check
/// writes it, and the bounds that hold it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldShape {
    pub path: Vec<String>,
    pub ty: String,
    /// The bounds of a type variable that hold its type (spec 3.5), as the check judges them: what tells a field that may
    /// fit an input of a type variable from one that cannot.
    pub bounds: Vec<labcraft_types::Bound>,
}

/// The fields of a value, as [`Judge::fields_of`] gives them, and whether the list holds them all: it is cut three levels
/// down and past a bound (notation 2.7), so a path that it does not hold may still read a field.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FieldList {
    pub fields: Vec<FieldShape>,
    pub complete: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum TypeKind {
    /// No type yet: an error upstream, or a value that the check could not find.
    #[default]
    Unknown,
    Bool,
    /// An integer without a unit.
    Integer,
    Text,
    /// `error`.
    Error,
    Array,
    /// An enumeration: the library that the file must `use` for its variants, when it is another one, and its variants.
    Enum {
        library: Option<String>,
        variants: Vec<VariantShape>,
    },
    /// Any other type: a float, a number with a unit, a struct.
    Other,
}

/// A variant of an enumeration, as a pattern writes it from the file (`Verdict.Pass`, `stations.State.Init`), and the
/// base of the name of each value it holds (N-14): `step` for a `Step`, `value` for a type of spec 3.1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VariantShape {
    pub path: String,
    pub values: Vec<String>,
}

/// A wire drawn, to one reader: its name as `wire.route` takes it (`reading -> verdict.a`), its value, the body that holds
/// it, and its path from its source to its reader, in hundredths, in the frame of its body (spec 11), the trunk that it
/// shares with the other wires of its value included.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WireDrawn {
    pub name: String,
    pub value: String,
    pub body: usize,
    pub path: Vec<(i64, i64)>,
}

/// An open wire drawn (notation 2.7): its value, the body that binds the value (its points are in that body's frame),
/// its free end and its waypoints, in hundredths in that frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenDrawn {
    pub value: String,
    pub body: usize,
    pub at: (i64, i64),
    pub via: Vec<(i64, i64)>,
}

/// A frame of a drawing and its size (spec 11).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameDrawn {
    /// The structure, as the drawing names it (the name of its line, else its label, else `@N`); none for the frame of
    /// the function.
    pub structure: Option<String>,
    /// The line where the structure starts, from 1; 0 for the frame of the function.
    pub line: u32,
    /// The width and the height that its content needs from its origin, in units, rounded up: the least `frame.resize`
    /// writes.
    pub least: Point,
    /// How far the structure must go up and to the left for its frame to hold its nodes where they stand, in units,
    /// rounded up: how far a node reaches past the room that the frame keeps on the left and under its band.
    pub short: Point,
}

/// A node of a drawing, where it is in its frame, in units (spec 11).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    /// The line where it starts in the text drawn, from 1.
    pub line: u32,
    /// As a command names it, `#close` or `dmm`; empty for a node that has no such name.
    pub name: String,
    pub at: Point,
    /// Where it is on the canvas, from the origin of the frame of the function: what tells where a frame starts inside
    /// another (`structure.surround`).
    pub absolute: Point,
}

/// Gives a label to each node of `path` that `lines` names by its line and that the `layout` section cannot name, in one
/// pass (commands.md 6.7, `commands.batch`): the text, if it changed, and each line that names one node with how a
/// command names that node now (`@41`, `#s`), in `renamed`; `lists["labelled"]` holds the lines whose node got its
/// label now.
pub fn label_lines(files: &Files, path: &str, lines: &[u32], judge: &dyn Judge, limits: &Limits) -> Result<Edited, EditError> {
    let Some(text) = files.get(path) else {
        return Err(EditError::new("path.not_found", format!("`{path}` is not a file of the project")).of("file"));
    };
    let mut edit = model::Edit::read(path, text, limits)?;
    let found = layout::label_lines(&mut edit, judge, lines)?;
    let labelled: Vec<String> = found.iter().filter(|(_, _, new)| *new).map(|(from, _, _)| from.clone()).collect();
    let renamed = found.into_iter().map(|(from, to, _)| Renamed { file: path.to_owned(), from, to }).collect();
    let mut edited = Edited { renamed, ..Edited::default() };
    edited.lists.insert("labelled", labelled);
    let new_text = edit.finish()?;
    if new_text != text {
        edited.texts.insert(path.to_owned(), new_text);
    }
    Ok(edited)
}

/// `fragment.copy` (commands.md 6.7): the nodes of `path` that `nodes` names, in one frame, as the text of a function
/// `clipboard` in canonical form, with the `use` lines they need and their `layout` entries counted from the top-left
/// corner of the selection (notation 2.6). It writes nothing.
pub fn copy(files: &Files, path: &str, nodes: &[String], judge: &dyn Judge, limits: &Limits) -> Result<String, EditError> {
    let Some(text) = files.get(path) else {
        return Err(EditError::new("path.not_found", format!("`{path}` is not a file of the project")).of("file"));
    };
    let edit = model::Edit::read(path, text, limits)?;
    fragment::copy(&edit, judge, nodes)
}

/// Applies one operation to the texts, under the limits of the session (`--max-file-size`, `--max-nesting`). It never
/// writes a text that does not parse (commands.md 9.1), nor one with the lines of a body in a cycle when every body of the
/// text before had a canonical order (spec 5.2).
pub fn apply(files: &Files, op: &Op, judge: &dyn Judge, limits: &Limits) -> Result<Edited, EditError> {
    cycle::refuse(files, applied(files, op, judge, limits)?, judge, limits)
}

/// What the operation gives, whichever way it goes, before [`apply`] looks for a cycle in it.
fn applied(files: &Files, op: &Op, judge: &dyn Judge, limits: &Limits) -> Result<Edited, EditError> {
    let path = op.file();
    let Some(text) = files.get(path) else {
        return Err(EditError::new("path.not_found", format!("`{path}` is not a file of the project")).of("file"));
    };
    if let Some(edited) = members::apply(files, path, text, op, judge, limits) {
        return edited;
    }
    let mut edited = Edited::default();
    if let Op::NodeAdd { call, at, name, into: Some(into), within, .. } = op {
        if within.inside.is_some() || within.arm.is_some() {
            return Err(EditError::invalid(
                "inside",
                "a node added `into` a wire goes in the frame of that wire: `inside` and `arm` do not go with it",
            ));
        }
        let inserted = into::node(path, text, judge, limits, call, *at, name.as_deref(), into, &mut edited)?;
        let new_text = route::follow(path, text, inserted, None, judge, limits)?;
        if new_text != text {
            edited.texts.insert(path.to_owned(), new_text);
        }
        return Ok(edited);
    }
    if let Op::WireEnter { file, from, structure, y, via } = op
        && !via.is_empty()
    {
        route::check_via(via)?;
        let notch = Op::WireEnter { file: file.clone(), from: from.clone(), structure: structure.clone(), y: *y, via: Vec::new() };
        let mut entered = applied(files, &notch, judge, limits)?;
        // The route is that of the wire drawn to the notch.
        let wire = entered.names.get("wire").cloned().unwrap_or_default();
        let route = Op::WireRoute { file: file.clone(), wire, arm: None, at: None, via: via.clone() };
        let mut between = files.clone();
        between.insert(path, entered.texts.get(path).map_or(text, String::as_str));
        let routed = applied(&between, &route, judge, limits)?;
        entered.names.extend(routed.names);
        entered.renamed.extend(routed.renamed);
        entered.texts.extend(routed.texts);
        return Ok(entered);
    }
    if let Op::SignatureRename { terminal, name, .. } = op {
        return signature::rename_everywhere(files, path, text, terminal, name, judge, limits);
    }
    // An element that shows an input or an output is renamed with it, as `signature.rename` renames it (spec 10, rule 1).
    if let Op::PanelRename { element, name, .. } = op
        && let Some(terminal) = panel::terminal_of(&model::Edit::read(path, text, limits)?, element)?
    {
        let mut edited = signature::rename_everywhere(files, path, text, &terminal, name, judge, limits)?;
        edited.names.remove("terminal");
        edited.names.insert("element", name.clone());
        return Ok(edited);
    }
    let mut edit = model::Edit::read(path, text, limits)?;
    let imported = imports::imported(&edit);
    match op {
        Op::NodeAdd { call, at, name, within, .. } => {
            let body = frame::target(&edit, within, "inside", "arm")?;
            add::node(&mut edit, judge, call, *at, name.as_deref(), &body, &mut edited)?;
        }
        Op::ConstantAdd { value, at, name, within, .. } => {
            let body = frame::target(&edit, within, "inside", "arm")?;
            add::constant(&mut edit, judge, value, *at, name.as_deref(), &body, &mut edited)?;
        }
        Op::ConstantSet { constant, value, .. } => add::set_constant(&mut edit, judge, constant, value, &mut edited)?,
        Op::NodeDelete { nodes, .. } => delete::nodes(&mut edit, judge, nodes)?,
        Op::WireConnect { from, to, arm, replace, accept_mismatch, through, .. } => {
            let how = wire::How { replace: *replace, accept_mismatch: *accept_mismatch, through: through.as_ref() };
            wire::connect_command(&mut edit, judge, from, to, arm.as_deref(), &how, &mut edited)?;
        }
        Op::WireDisconnect { wire, arm, at, .. } if open::is_open(wire) => {
            open::refuse_arm(arm.as_deref())?;
            open::disconnect(&mut edit, wire, *at)?;
        }
        Op::WireDisconnect { wire, arm, at, .. } => {
            open::refuse_at(*at)?;
            wire::disconnect(&mut edit, judge, wire, arm.as_deref(), &mut edited)?;
        }
        Op::WireLeave { from, within, at, via, .. } => open::leave(&mut edit, judge, (from, within), *at, via, &mut edited)?,
        Op::WireEnter { from, structure, y, .. } => notches::enter(&mut edit, judge, (from, structure), *y, &mut edited)?,
        Op::NodeResize { node, size, .. } => layout::resize_node(&mut edit, judge, node, *size, &mut edited)?,
        Op::NodeMove { nodes, by, .. } => layout::move_nodes(&mut edit, judge, nodes, *by, &mut edited)?,
        Op::NodePlace { node, at, .. } => layout::place_node(&mut edit, judge, node, *at, &mut edited)?,
        Op::NodeReframe { nodes, within, at, through, .. } => reframe::reframe(&mut edit, judge, nodes, within, *at, through, &mut edited)?,
        Op::TerminalMove { terminal, y, .. } => match (terminal.notch(), terminal.output_of()) {
            (Some(notch), _) => notches::place(&mut edit, judge, notch, *y, &mut edited)?,
            (None, Some(output)) => outputs::place(&mut edit, judge, output, *y, &mut edited)?,
            (None, None) => layout::move_terminal(&mut edit, terminal, *y, &mut edited)?,
        },
        Op::FrameResize { inside, size, .. } => layout::resize(&mut edit, judge, inside.as_deref(), size.as_ref().copied(), &mut edited)?,
        Op::NodeSetView { nodes, view, .. } => layout::set_view(&mut edit, judge, nodes, *view, &mut edited)?,
        Op::LayoutArrange { nodes, wires, terminals, within, .. } => {
            let branch = if *within == Within::default() { None } else { Some(frame::target(&edit, within, "inside", "arm")?) };
            layout::arrange(&mut edit, judge, nodes.as_deref(), wires, terminals, branch.as_deref())?;
        }
        Op::WireRoute { wire, arm, via, at, .. } if open::is_open(wire) => {
            open::refuse_arm(arm.as_deref())?;
            open::route(&mut edit, wire, *at, via, &mut edited)?;
        }
        Op::WireRoute { wire, arm, via, at, .. } => {
            open::refuse_at(*at)?;
            route::route(&mut edit, judge, wire, arm.as_deref(), via, &mut edited)?;
        }
        Op::InputSetConstant { to, arm, value, replace, accept_mismatch, comments_of, .. } => {
            let comments = comments_of.as_deref().map(|constant| constant::comments_of(&edit, judge, constant)).transpose()?;
            constant::set(&mut edit, judge, to, arm.as_deref(), value, *replace, *accept_mismatch, comments.unwrap_or_default(), &mut edited)?;
        }
        Op::InputClearConstant { to, arm, .. } => constant::clear(&mut edit, judge, to, arm.as_deref())?,
        Op::InputSetElement { to, element, .. } => constant::set_element(&mut edit, judge, to, element.as_deref())?,
        Op::InputAddValue { to, count, .. } => constant::add_value(&mut edit, judge, to, *count)?,
        Op::InputRemoveValue { to, .. } => constant::remove_value(&mut edit, judge, to)?,
        Op::ValueRename { value, name, .. } => rename::value(&mut edit, judge, value, name, &mut edited)?,
        Op::NodeSetLabel { line, label, .. } => rename::set_label(&mut edit, judge, *line, label, &mut edited)?,
        Op::NodeSetTemplate { node, template, .. } => rename::set_template(&mut edit, judge, node, template)?,
        Op::NodeSetUnit { node, unit, .. } => rename::set_unit(&mut edit, judge, node, unit.as_deref())?,
        Op::NodeSetTypes { node, types, .. } => type_args::set(&mut edit, judge, node, types, &mut edited)?,
        Op::FragmentPaste { text, at, within, .. } => {
            let body = frame::target(&edit, within, "inside", "arm")?;
            fragment::paste(&mut edit, judge, text, *at, &body, &mut edited)?;
        }
        Op::StructureSurround { kind, nodes, selector, over, arm, within, at, size, .. } => {
            let given =
                surround::Given { kind: *kind, selector: selector.as_deref(), over: over.as_deref(), arm: arm.as_deref(), at: *at, size: *size };
            surround::surround(&mut edit, judge, nodes, within, &given, &mut edited)?;
        }
        Op::StructureAddArm { structure, patterns, .. } => parts::add_arm(&mut edit, judge, structure, patterns, &mut edited)?,
        Op::StructureSetPatterns { structure, arm, patterns, .. } => parts::set_patterns(&mut edit, judge, structure, arm, patterns, &mut edited)?,
        Op::StructureAddCarry { structure, name, initial, ty, .. } => {
            parts::add_carry(&mut edit, judge, structure, name, initial.as_deref(), ty.as_deref(), &mut edited)?;
        }
        Op::StructureAddClause { structure, over, name, .. } => parts::add_clause(&mut edit, judge, structure, over, name.as_deref(), &mut edited)?,
        Op::StructureAddCollect { structure, value, name, y, .. } => {
            parts::add_gather(&mut edit, judge, labcraft_graph::Gather::Collect, structure, value, (name.as_deref(), *y), &mut edited)?;
        }
        Op::StructureAddLast { structure, value, name, y, .. } => {
            parts::add_gather(&mut edit, judge, labcraft_graph::Gather::Last, structure, value, (name.as_deref(), *y), &mut edited)?;
        }
        Op::StructureAddUntil { structure, value, .. } => parts::add_until(&mut edit, judge, structure, value.as_deref(), &mut edited)?,
        Op::StructureAddYield { structure, arm, value, name, y, .. } => {
            parts::add_yield(&mut edit, judge, (structure, arm), value, (name.as_deref(), *y), &mut edited)?;
        }
        Op::StructureRemovePart { structure, part, .. } => parts::remove_part(&mut edit, judge, structure, part)?,
        Op::StructureSetPassage { structure, part, to, .. } => parts::set_passage(&mut edit, judge, structure, part, *to, &mut edited)?,
        Op::StructureInlineCarry { structure, carry, .. } => parts::inline_carry(&mut edit, judge, structure, carry, &mut edited)?,
        Op::StructureSetCarryType { structure, carry, ty, .. } => {
            parts::set_carry_type(&mut edit, judge, structure, carry, ty.as_deref(), &mut edited)?
        }
        Op::StructureSetOption { structure, option, on, .. } => parts::set_option(&mut edit, structure, *option, *on)?,
        Op::FunctionSetDoc { doc, .. } => signature::set_doc(&mut edit, doc)?,
        // Handled above, since they edit a type and not a function.
        Op::TypeAddMember { .. }
        | Op::TypeRenameMember { .. }
        | Op::TypeSetMember { .. }
        | Op::TypeMoveMember { .. }
        | Op::TypeRemoveMember { .. }
        | Op::TypeSetAlias { .. }
        | Op::TypeSetDoc { .. } => {
            return Err(EditError::internal("an operation on a type goes through its own path"));
        }
        Op::SignatureAdd { terminal, ty, default, position, .. } => {
            signature::add(&mut edit, judge, terminal, ty, default.as_deref(), *position, &mut edited)?;
        }
        Op::SignatureRemove { terminal, .. } => signature::remove(&mut edit, judge, terminal, &mut edited)?,
        // Handled above, since it changes the callers too.
        Op::SignatureRename { .. } => return Err(EditError::internal("`signature.rename` goes through its own path")),
        Op::SignatureSetType { terminal, ty, .. } => signature::set_type(&mut edit, judge, terminal, ty)?,
        Op::SignatureUpdateReaders { terminal, .. } => readers::update(&mut edit, judge, terminal, &mut edited)?,
        Op::SignatureSetDefault { terminal, default, .. } => signature::set_default(&mut edit, judge, terminal, default.as_deref(), &mut edited)?,
        Op::SignatureSetDoc { terminal, doc, .. } => signature::set_terminal_doc(&mut edit, terminal, doc)?,
        Op::BlockSetTerminal { terminal, at, .. } => block::set_terminal(&mut edit, terminal, *at, &mut edited)?,
        Op::BlockSetSize { top, left, .. } => block::set_size(&mut edit, *top, *left)?,
        Op::BlockSetBand { band, .. } => block::set_band(&mut edit, *band)?,
        Op::BlockSetColour { role, colour, .. } => block::set_colour(&mut edit, *role, colour.as_deref())?,
        Op::BlockSetOutline { outline, .. } => block::set_outline(&mut edit, outline.as_deref())?,
        Op::BlockReset { .. } => block::reset(&mut edit)?,
        Op::PanelAdd { kind, control, name, at, .. } => panel::add(&mut edit, judge, kind, *control, name.as_deref(), *at, &mut edited)?,
        Op::PanelDelete { elements, .. } => panel::delete(&mut edit, elements)?,
        Op::PanelMove { elements, by, .. } => panel::move_elements(&mut edit, elements, *by)?,
        Op::PanelFree { elements, .. } => panel::free_elements(&mut edit, elements)?,
        Op::PanelResize { element, size, .. } => panel::resize(&mut edit, element, *size)?,
        Op::PanelRename { element, name, .. } => panel::rename(&mut edit, judge, element, name, &mut edited)?,
        Op::PanelSetKind { element, kind, control, .. } => panel::set_kind(&mut edit, judge, element, kind, *control)?,
        Op::PanelSetArgument { element, argument, value, .. } => {
            panel::set_argument(&mut edit, judge, element, argument, value.as_deref(), &mut edited)?
        }
    }
    // The name that the caller gave to what the command makes: a library that the command imports does not rename it.
    let given = match op {
        Op::StructureAddCarry { name, .. } => Some(name.as_str()),
        Op::NodeAdd { name, .. }
        | Op::ConstantAdd { name, .. }
        | Op::StructureAddClause { name, .. }
        | Op::StructureAddCollect { name, .. }
        | Op::StructureAddLast { name, .. }
        | Op::StructureAddYield { name, .. } => name.as_deref(),
        _ => None,
    };
    imports::follow(&mut edit, judge, &imported, given, &mut edited)?;
    layout::drop_sizes(&mut edit)?;
    let new_text = keep::finish(edit, text, judge, limits, &edited.renamed)?;
    if new_text != text {
        edited.texts.insert(path.to_owned(), new_text);
    }
    Ok(edited)
}
