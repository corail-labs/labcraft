//! Step 1 (`docs/architecture.md`, 11.3): the graph of a function, from what `check` resolved. Nodes in the canonical
//! order of their body (spec 5.2), their terminals in signature order with their families (notation 4.1). `LC7002` is
//! decided here: the nodes are counted before anything is built, the terminals as the graph is built.

use crate::block::Block;
use crate::constant::{self, Constant, Content, Enlarged, Form};
use crate::written::Types;
use std::cell::{LazyCell, OnceCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use labcraft_check::primitives::{ParamKind, PrimitiveOutput, PrimitiveTy, primitive};
use labcraft_check::{
    Checked, CheckedFile, DeclaredLibrary, LineNames, Meaning, PrimitiveLibrary, Resolved, Terminal as Wiring, read_escapes, unit_of,
};
pub(crate) use labcraft_format::signed_coordinate as coordinate;
use labcraft_format::{BodyOrders, canonical_orders, write_operand};
use labcraft_graph::{
    Arg, Body, Call, Decl, File, Function, Icon, Id, LayoutKind, Numeral, Operand, OrderRef, Rhs, Signature, Statement, StatementKind, StructLit,
    Target, Terminal as Reference, UnitExpr, UnitTerm, View,
};
use labcraft_types::{Interner, LibraryId, Name, Spelling, Ty, TyId, TypeTable, UnitError, cut_text, with_named_units};

/// How many bytes of a constant are written before it is cut: far more than the 40 cells a pill shows.
pub(crate) const CONSTANT_BYTES: usize = 1024;
/// At most this many bytes of a constant as the file writes it, for a field in place *(proposed)*: a longer one is
/// edited in the view `Text`.
pub const LITERAL_BYTES: usize = 4096;

/// The label of the node of an array that holds wires (`[a, b]`), drawn as a construction (notation 3.2).
pub const ARRAY: &str = "[ ]";

/// What gives a node one place per value (notation 3.2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PerValue {
    /// A call, by the name of its variadic parameter (spec 5.4), which may take no value.
    Param(String),
    /// An array (`[a, b]`), which keeps one element: `[]` has no type of its own.
    Array,
}

mod flow;

use labcraft_check::places::library_named;
pub use labcraft_check::places::{Base, Family, Holds, family};

/// A terminal of a node, as the drawing needs it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Terminal {
    pub name: String,
    /// Two terminals of one opaque type or of `error` make a pass-through pair (notation 3.1).
    pub ty: TyId,
    pub family: Family,
    /// `V` for `f64[V]`.
    pub unit: Option<String>,
    /// The inline constant on an input (spec 5.1), as the text writes it, escapes read, and what its shape shows.
    pub constant: Option<Box<Constant>>,
    /// An output that the line binds to `_` has no wire (notation 3.1).
    pub ignored: bool,
    /// What an input reads: the paths of its operand that read a value, each the end of a wire, with the name that the
    /// wire bears (`step.low`).
    pub reads: Vec<(Id, String)>,
    /// Its exact type as the language writes it (`f64[V]`, `visa.Session`), for its tooltip (notation 4.1).
    pub ty_text: String,
    /// A value of a variadic parameter: its place in it, from 0, by which a command names it (`e3.errs.1`, spec 11).
    pub place: Option<usize>,
    /// What an input takes, which the wiring of the editor judges a wire by.
    pub expects: Expects,
    /// What few terminals have, read by [`Terminal::seldom`]: apart, since a function can have tens of thousands of
    /// terminals that have none of it (#744).
    pub(crate) seldom: Option<Box<Seldom>>,
}

/// What few terminals have.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seldom {
    /// The inline constant as the file writes it, escapes kept, for a field in place that edits it (notation 2.6); none above
    /// `LITERAL_BYTES`.
    pub literal: Option<String>,
    /// The texts of the pills of the wires that reach it (a field, a conversion), in the order of the text: they stand left of
    /// the input, as an inline constant does (notation 3.2). For the room they take: each wire draws its own.
    pub pills: Vec<String>,
    /// The name of the element of the caller that the argument of an element parameter names (spec 10.1): a tag a little
    /// before the input, wired to it (notation 3.1). No wire of a value reaches it.
    pub element: Option<String>,
    /// Whether that name is no element of the caller (`LC2010`), and its tag shows it so (notation 3.4).
    pub unknown_element: bool,
    /// The default of a parameter that no argument wires, as the text writes it, for its tooltip (notation 3.2).
    pub default: Option<String>,
    /// The type of the value of an output as a trace writes it, when it is not what the terminal shows. When `check` converts the value into
    /// what the line binds (spec 3.3), the node gives it before the conversion, as `ir` lowers it, and so does the trace (`docs/commands.md`,
    /// 8). And a trace writes the units for the name that the line binds, where the terminal of a call shows those of its signature.
    pub traced: Option<String>,
    /// For the input where a carry starts: whether the text writes the type of the carry (`carry n: f64 = 1`).
    pub typed: bool,
    /// For the input where a carry starts: whether its initial value gives it no type, a hole or `[]`
    /// ([`Operand::gives_no_type`]), so that the type the text writes is the only one it has.
    pub untyped_start: bool,
    /// For the input where a carry that writes its type starts from a constant: the type of that constant where nothing is
    /// expected (spec 3.4, [`labcraft_check::literal_type`]), the one the carry would have without its written type.
    pub literal_type: Option<String>,
    /// For the input where a carry starts: why the carry cannot give way to its initial value (commands.md 6.7,
    /// `structure.inline_carry`); none when it can.
    pub no_notch: Option<String>,
    /// For an input that takes a range or an array written there: the values that the bounds or the elements read, each once, in the order of the
    /// text, for [`crate::Port::in_parts`].
    pub in_parts: Vec<String>,
    /// For the input of a loop that an `in` clause walks: the array or the range, as the text writes it, the terminal having the name of the
    /// element.
    pub walks: Option<String>,
    /// For a notch that an entry of `layout` makes (`input total.k at 48`, spec 11): nothing inside its structure reads its value, so its
    /// terminal inside is hollow (notation 5). On the input of the structure, and on the terminal of the body of a loop.
    pub unread: bool,
    /// For such a notch, the body that binds the name by which the value enters: that of the line for a second name (`m = k`).
    pub bound_in: Option<usize>,
    /// For the input of a structure where an outer value enters, and for the terminal inside of such a notch: the name by which it enters, which names its notch in `layout` (spec 11),
    /// when that is not the one it shows: `m` for `m = k`, which shows `k`.
    pub enters_as: Option<String>,
    /// For an input of the function: whether it is variadic, which a call may give no value and which takes no default (spec 5.4).
    pub variadic: bool,
    /// The name that the text gives an input, when what the node calls or builds has none of that name (`LC2006`, `LC2009`): what
    /// stands before it says it (notation 3.4).
    pub not_an_input: Option<String>,
    /// What stands in a pill after the name (notation 3.4), as the text writes it: for a terminal of the frame of the function, or the
    /// result of `core.with_unit`, its unit in brackets when it is not in the table (`LC2008`); for a terminal of the frame, its type when
    /// that is not known, or holds a name that is not (`LC2003`).
    pub unknown_type: Option<String>,
}

impl labcraft_check::places::Slot for Terminal {
    fn name(&self) -> &str {
        &self.name
    }

    fn ty(&self) -> TyId {
        self.ty
    }

    fn family(&self) -> Family {
        self.family
    }

    /// A value of a variadic parameter anchors no coordinate of an outline (spec 11.4).
    fn anchor(&self) -> bool {
        self.place.is_none()
    }
}

/// What an input takes (notation 2.5): what judges a wire drawn to it before `wire.connect` does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Expects {
    /// The type of the terminal, which the signature declares: a value of a type that does not fit it is refused.
    Type,
    /// A parameter of a primitive of this type (`bool`, `f64`, `duration`, appendix A).
    Fixed(PrimitiveTy),
    /// A parameter of a primitive of one family, whose elements the call settles (`[string]`).
    Family(Family),
    /// A parameter of a primitive of a type variable: the type of another input of the node of the same variable, which
    /// settles it; with the bound of the variable (spec 3.5).
    Variable { variable: usize, bound: Option<labcraft_types::Bound> },
    /// A parameter whose type the call settles: any value.
    Any,
    /// An input that no wire reaches, and why: the template of `string.format`, which takes only text written in it
    /// (spec 5.4), or an argument that no parameter nor field names (what `core.call` passes, one too many).
    Never(&'static str),
}

/// The type variables of the function that a call calls and the type arguments that the call writes (spec 3.5): what
/// "Type…" of its block offers and what "Remove the types" takes away (notation 2.6, commands.md 9.10).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TypeArgs {
    /// Its type variables, in order (`T`); none for a function that is not generic.
    pub variables: &'static [&'static str],
    /// The type arguments written, as the text writes them (`f64[A]`); none when the call writes none.
    pub written: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind<'a> {
    /// A call: `qualified` as the text writes it (`visa.open`), the library of the callee for its band, and its glyph
    /// when it is a primitive drawn as a D (notation 3.2).
    /// `block`: where the `terminals` section of its function puts its terminals (spec 11.2), when it has one; `file`: the
    /// file of that function as `check` shows it, when the check holds it, which the commands of its block write.
    Call {
        qualified: String,
        short: String,
        library: Option<String>,
        glyph: Option<Glyph>,
        icon: Option<&'a Icon>,
        block: Option<Rc<Block>>,
        file: Option<String>,
        /// The function of the project, of a shipped library or of one of `dependencies`, that it calls, by the name the IDE lists; empty for another call.
        opens: String,
        /// The library of the primitive that it calls, whose icon its file gives (spec A.1, A.2); none for a function.
        primitive: Option<PrimitiveLibrary>,
        types: TypeArgs,
        /// The category of `errors.make` and `errors.raise_if` (`io.timeout`), text of the call and no terminal: a box
        /// of a list beside the block (notation 2.7), with the name of its parameter; a hole when the call gives none.
        /// None for another call.
        category: Option<(&'static str, Constant)>,
    },
    /// A struct construction: the name of its type without its library, which goes to the band.
    Construction { ty: String, library: Option<String> },
    /// A variant constructor with values.
    Variant { ty: String, variant: String, library: Option<String> },
    /// `ui.set` or `ui.get`: the operation, the element, whose name is under the block, and its kind on the panel, whose icon
    /// the block shows (notation 3.2); none for an element parameter, whose kind is that of each caller.
    Ui { operation: String, element: String, shown_by: Option<&'static str>, block: Option<Rc<Block>>, types: TypeArgs },
    /// A named constant, or a construction whose fields are all constants, folded (notation 3.1). `literal`: the value of
    /// a named constant as the file writes it, escapes kept, for the field of a double-click on its pill (notation 2.6);
    /// none for a construction, and above `LITERAL_BYTES`. `unnamed`: its name is not drawn beside it, since nobody chose
    /// it (2.7). `operand`: what the line writes, none for a construction. `enlarged`: the size that its entry of `layout`
    /// gives, for a text or an array, and what it shows. `times_named`: the count of the places of the text that name the
    /// constant, as `Placed::times_named` says. `reader`: when the count is 1 and that place is an input that holds the
    /// constant alone, that input, by its node, a structure too, and its place there. None for any other place, such as a
    /// `yield` or an array, and when an open wire leaves the constant. `open_wire`: as `Placed::open_wire` says.
    Constant {
        name: String,
        value: Constant,
        literal: Option<String>,
        unnamed: bool,
        operand: Option<&'a Operand>,
        enlarged: Option<Enlarged>,
        times_named: usize,
        reader: Option<(usize, usize)>,
        open_wire: bool,
    },
    /// A `loop`, a `for`, a `match` or a `handle`: a frame around its bodies (notation 5).
    Structure(Structure),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StructureKind {
    Loop,
    For,
    Match,
    Handle,
    /// An `events` (spec 6.5): drawn as a `match` without a selector, one arm per source; its notifiers and the duration of its
    /// `timeout` are its inputs.
    Events,
}

impl StructureKind {
    /// Those that a gesture makes, in the order of their menu and of their buttons (notation 2.6, 2.7).
    pub const ALL: [StructureKind; 5] = [StructureKind::Match, StructureKind::Handle, StructureKind::For, StructureKind::Loop, StructureKind::Events];

    /// Its keyword, which is the `kind` of `structure.surround` (commands.md 9.6).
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

/// A structure: its header, and which terminal of its bodies each of its own terminals is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Structure {
    pub kind: StructureKind,
    /// The keyword of the text: `loop`, `for x in readings`, `match state`, `handle e6` (notation 5).
    pub header: String,
    /// `continue_on_error`, a badge in the header (notation 5.1).
    pub badge: Option<&'static str>,
    /// `for parallel`: the mark `⇉` (notation 5.1).
    pub parallel: bool,
    /// For each input of the node, its terminals on the left of its bodies (a register, an `in`, a notch), as the
    /// index of the body among the node's bodies and the index of the terminal: only the bodies that have one, so that
    /// a `match` of many arms costs its notches, not its inputs times its arms. Its outputs are the first terminals on
    /// the right of each body, in order.
    pub inputs_at: Vec<Vec<(usize, usize)>>,
    /// The error pair of the structure, by its input and its output (notation 2.1).
    pub pair: Option<(usize, usize)>,
    /// Each input of a range whose two bounds are wires, with the read of its end: the end enters a place below the start
    /// (notation 5.1).
    pub range_ends: Vec<(usize, Id)>,
    /// How many of its inputs are its own: the selector, the first value of each carry, what each `in` walks. The
    /// outer values read inside come after them.
    pub own_inputs: usize,
    /// For an `events`, how many of its own inputs are the notifiers of its arms, first, before the duration of its
    /// `timeout`; none for another structure.
    pub sources: usize,
    /// What the terminals of its bodies are of: a loop, or arms, one of which can bind a value.
    pub within: Within,
    /// In a structure of arms, its inputs that an entry of `layout` alone makes and that nothing inside reads ([`Seldom::unread`]): their names
    /// stand among those of each arm (notation 5.2).
    pub unread: Vec<usize>,
}

impl Graph<'_> {
    /// The box inside the structure `node` of the range that its input `input` walks: the inputs of a loop follow its clauses, as the
    /// left of its frame does. None for another input.
    pub fn range_of(&self, node: &Node<'_>, input: usize) -> Option<&FrameTerminal> {
        self.bodies.get(*node.bodies.first()?)?.left.get(input).filter(|terminal| terminal.edge == Edge::Range)
    }
}

impl Terminal {
    /// Whether it enters a loop by a range whose end alone is a hole, `0..?`, and no bound a wire: what goes there fills that hole.
    pub fn ends_with_a_hole(&self) -> bool {
        let start = self.seldom().walks.as_deref().and_then(|walked| walked.strip_suffix("..?"));
        self.reads.is_empty() && start.is_some_and(|start| start != "?")
    }

    pub fn seldom(&self) -> &Seldom {
        static NONE: Seldom = Seldom {
            literal: None,
            pills: Vec::new(),
            element: None,
            unknown_element: false,
            default: None,
            traced: None,
            typed: false,
            untyped_start: false,
            literal_type: None,
            no_notch: None,
            in_parts: Vec::new(),
            walks: None,
            unread: false,
            bound_in: None,
            enters_as: None,
            variadic: false,
            not_an_input: None,
            unknown_type: None,
        };
        self.seldom.as_deref().unwrap_or(&NONE)
    }

    fn seldom_mut(&mut self) -> &mut Seldom {
        self.seldom.get_or_insert_default()
    }

    fn set_literal(&mut self, literal: Option<String>) {
        if literal.is_some() || self.seldom.is_some() {
            self.seldom_mut().literal = literal;
        }
    }

    fn set_variadic(&mut self) {
        self.seldom_mut().variadic = true;
    }

    fn set_in_parts(&mut self, values: Vec<String>) {
        if !values.is_empty() {
            self.seldom_mut().in_parts = values;
        }
    }

    /// Whether a hole fills it (spec 5.1). A constant text of that value has its quotes.
    pub fn is_hole(&self) -> bool {
        self.constant.as_deref().is_some_and(Constant::is_hole)
    }

    /// Whether a name that `check` does not know is written there.
    pub fn is_unknown(&self) -> bool {
        self.constant.as_deref().is_some_and(Constant::is_unknown)
    }

    /// Says that no input has the name `written` (notation 3.4): in front of its constant, or of what its wire reads
    /// ([`Builder::pills`]). Nothing without one.
    fn is_no_input(&mut self, written: Option<String>) {
        let Some(name) = written else { return };
        if let Some(constant) = &mut self.constant {
            constant.text = format!("{name}: {}", constant.text);
            if !constant.is_hole() {
                constant.form = Form::Unknown;
            }
        }
        if let Expects::Never(_) = self.expects {
            self.expects = Expects::Never(NO_INPUT);
        }
        self.name.clone_from(&name);
        self.seldom_mut().not_an_input = Some(name);
    }

    /// Makes it a required input that the call leaves out: drawn as a hole (notation 2.5), which the file does not write,
    /// so that it has no literal.
    fn leave_out(&mut self) {
        self.constant = Some(Box::new(Constant::hole()));
        self.set_literal(None);
    }

    /// Whether the call leaves it out although it is required (`LC2101`), rather than writing `?`.
    pub fn is_left_out(&self) -> bool {
        self.is_hole() && self.seldom().literal.is_none()
    }
}

impl StructureKind {
    /// Whether its frame is that of its one body: a `loop` or a `for`.
    pub fn loops(self) -> bool {
        matches!(self, StructureKind::Loop | StructureKind::For)
    }
}

impl Structure {
    /// How many of its inputs stand on its header, from its top line down, each the notch of its value too: the selector
    /// of a `match` or a `handle`, the notifiers and the duration of an `events` (notation 5.2, 5.3); none for a loop.
    pub fn header_inputs(&self) -> usize {
        match self.kind {
            StructureKind::Match | StructureKind::Handle | StructureKind::Events => self.own_inputs,
            StructureKind::Loop | StructureKind::For => 0,
        }
    }

    /// How a command names its input `terminal`, the structure named `name` (commands.md 9.2): the selector by the node
    /// alone, or by its place when the node bears the name of an output of the function, which a bare name names; a carry
    /// or an `in` by its name; the notifier of an arm of an `events` by `h.source.quit`, which names its wire but which no
    /// command wires ([`Structure::is_source`]); none for an outer value read inside, no place to wire.
    pub fn input_name(&self, name: &str, terminal: usize, terminal_name: &str, is_output: bool) -> Option<String> {
        if name.is_empty() || terminal >= self.own_inputs {
            return None;
        }
        if self.is_source(terminal) {
            return Some(format!("{name}.source.{terminal_name}"));
        }
        let selects = matches!(self.kind, StructureKind::Match | StructureKind::Handle);
        Some(match (selects && terminal == 0, is_output) {
            (true, false) => name.to_owned(),
            (true, true) => format!("{name}.0"),
            (false, _) => format!("{name}.{terminal_name}"),
        })
    }

    /// Whether its input `terminal` is the notifier of an arm of an `events`: the source that the arm writes, which
    /// `wire.connect` and `wire.disconnect` refuse, and which a `wire` entry of `layout` names by the notifier, `h.quit`
    /// (commands.md 9.2, spec 11).
    pub fn is_source(&self, terminal: usize) -> bool {
        terminal < self.sources
    }

    /// Whether `read`, into the input `input`, is the end of a range whose two bounds are wires: `range_ends` is in the
    /// order of the inputs, one entry each at most, so that a header of many clauses costs a search, not a scan.
    pub fn is_range_end(&self, input: usize, read: Id) -> bool {
        self.range_ends.binary_search_by_key(&input, |&(at, _)| at).ok().and_then(|at| self.range_ends.get(at)).is_some_and(|&(_, end)| end == read)
    }
}

/// What a terminal of the frame of a body is (notation 2, 5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    /// An input or an output of the function.
    Input,
    Output,
    /// A `carry`: its box on the left (the current value) and on the right (`next`).
    Register,
    /// `x in values`: the array outside, its element inside.
    In,
    /// `i in 0..n`: a box `0..` across the edge, which the end enters (notation 5.1).
    Range,
    /// An outer value read inside, where its wire crosses the edge.
    Notch,
    /// An element parameter of the function (spec 10.1): the mark of an element, and no wire, since its `ui.get` and
    /// `ui.set` nodes name it (notation 3.1).
    Element,
    /// A value that the pattern of an arm binds.
    Bound,
    /// `collect value`: the element inside, the array outside.
    Collect,
    /// `last value`: each value inside, the last one outside (notation 5.1).
    Last,
    Until,
    Yield,
}

/// The body that a terminal of a frame is of, by what its edge draws there (notation 5).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Within {
    /// The function: its inputs and its outputs have a square on its edge.
    #[default]
    Function,
    /// A loop: what crosses its edge has a square on it.
    Loop,
    /// An arm, which has no edge: the squares are on that of its structure. `binds`: whether an arm of the structure binds a
    /// value, whose terminal is where the arms start.
    Arm { binds: bool },
}

/// A terminal of the frame of a body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameTerminal {
    pub terminal: Terminal,
    pub edge: Edge,
    /// The text of the box of a range (notation 5.1): each bound that is a constant written in its place, `·` for one
    /// that a wire gives (`0..10`, `0..·`, `·..10`).
    pub start: Option<String>,
    /// How many bounds of a range are wires: with two, its square is a place taller, a terminal for each, the start above
    /// (notation 5.1).
    pub wired: usize,
    /// Whether a bound of a range writes a name that `check` does not know.
    pub unknown_bound: bool,
    /// What a value that an arm binds is, of the value of the selector (notation 6.1): the variant whose values it takes
    /// and its place among them, or none for a wildcard, which binds the whole value.
    pub bound: Option<(Option<String>, usize)>,
    /// For a notch, where the value whose name the notch shows starts: its body, and its terminal there. For a second name (`m = s`) the
    /// notch shows `s`, what the line reads, wherever that line is. None for another terminal.
    pub shows: Option<(usize, End)>,
    /// For a `collect` or a `last`, the line of the file where it starts, from 1; 0 for another terminal, or when the file does not say.
    pub line: u32,
    /// The body whose frame it is on.
    pub within: Within,
}

impl FrameTerminal {
    pub fn new(terminal: Terminal, edge: Edge) -> FrameTerminal {
        FrameTerminal { terminal, edge, start: None, wired: 0, unknown_bound: false, bound: None, shows: None, line: 0, within: Within::Function }
    }

    /// Whether a value crosses the edge of its frame there, by a square with a terminal inside (notation 2, 5). In an arm,
    /// none does: the square is on the edge of its structure.
    pub fn crosses(&self) -> bool {
        match self.edge {
            Edge::Input | Edge::Output | Edge::Register | Edge::In | Edge::Range | Edge::Collect | Edge::Last => true,
            Edge::Notch => !matches!(self.within, Within::Arm { .. }),
            Edge::Element | Edge::Bound | Edge::Until | Edge::Yield => false,
        }
    }

    /// Whether it is an input of the function that a call must give: it has no default, and is neither an element parameter nor
    /// variadic. A `?` in grey stands where its default would (notation 2).
    pub fn is_required(&self) -> bool {
        self.edge == Edge::Input && self.terminal.constant.is_none() && !self.terminal.seldom().variadic
    }

    /// Where it stands on the edge at `edge`, the right one when `right`: there, or inside of its square.
    pub fn stands(&self, edge: (i64, i64), right: bool) -> (i64, i64) {
        let inside = if self.crosses() { crate::crossing::terminal_at() } else { 0 };
        (if right { edge.0 - inside } else { edge.0 + inside }, edge.1)
    }

    /// Whether it draws nothing: in an arm, an outer value and a `yield`, whose square is on the edge of the structure.
    pub fn bare(&self) -> bool {
        matches!(self.within, Within::Arm { .. }) && matches!(self.edge, Edge::Notch | Edge::Yield)
    }
}

impl BodyOf {
    /// How far inside the edge of the frame the terminal `end` is, on either side: that inside of a square (notation 5), or 0
    /// on the edge, and for the end of a wire at a node.
    pub fn across(&self, end: &End) -> i64 {
        let terminal = match *end {
            End::Left(index) => self.left.get(index),
            End::Right(index) => self.right.get(index),
            End::Node { .. } | End::Order(_) => None,
        };
        if terminal.is_some_and(FrameTerminal::crosses) { crate::crossing::terminal_at() } else { 0 }
    }
}

/// A place on the edges of a frame, from the top: a register has a box on each side at one height (notation 5.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    pub left: Option<usize>,
    pub right: Option<usize>,
}

/// Where a wire starts or ends, in the body that holds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum End {
    /// A terminal of a node: an output where a wire starts, an input where it ends.
    Node {
        node: usize,
        terminal: usize,
    },
    /// The order terminal of a node (`after:`), or the node itself where an order wire starts.
    Order(usize),
    /// A terminal of the frame of the body, on its left or its right edge.
    Left(usize),
    Right(usize),
}

/// A wire within one body: a value from outside a structure has one wire per frame it crosses (spec 11).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wire {
    pub from: End,
    pub to: End,
    pub family: Family,
    /// The value it carries, as the diagram writes it on the wire: `dmm`, `step.low`.
    pub name: String,
    /// What defines the name that is read, a second name included; the label where an order wire starts, or one to `next`.
    pub value: Id,
    /// Where a line reads it, or the target that a line binds it to; none for an order and at the edge of a structure, which no line reads.
    pub read: Option<Id>,
    /// What stands on it, which its pill shows; none too for an `after:`, which shows no pill.
    pub way: Option<Box<Way>>,
    /// Whether what it reaches reads an output of the function that a line binds by a second name (`n = x`), by its name or by a
    /// further one (`j = n`). Such a wire names its group only when every wire of the group is one.
    pub by_output: bool,
}

/// What stands on a wire between the value where it starts and what reads it, which its pill shows (notation 3.3, 4.2): written where it
/// is read (`s.low`), in the lines that give it a second name (`m = s.low`, `n = x` into another unit), or in both.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Way {
    /// The fields read, in order, each after its dot (`.source.low`); empty without one.
    pub fields: String,
    /// The type before the first conversion and the one after the last; none when they are one type.
    pub conversion: Option<(TyId, TyId)>,
}

impl Way {
    /// For [`Wire::way`]: none when nothing stands on the wire.
    fn boxed(self) -> Option<Box<Way>> {
        (!self.fields.is_empty() || self.conversion.is_some()).then(|| Box::new(self))
    }

    /// This way, then the fields of the path `name` (`.low` of `m.low`), then `conversion`: a field comes before every conversion, since
    /// only a number converts.
    fn then(&self, name: &str, conversion: Option<(TyId, TyId)>) -> Way {
        let fields = name.find('.').and_then(|at| name.get(at..)).unwrap_or_default();
        let ends = self.conversion.or(conversion).zip(conversion.or(self.conversion));
        Way {
            fields: cut_text(&format!("{}{fields}", self.fields)).into_owned(),
            conversion: ends.map(|((from, _), (_, to))| (from, to)).filter(|(from, to)| from != to),
        }
    }
}

/// The values of the paths `reads` ([`Terminal::reads`]), each once: `s` for `s.low` and `s.high`.
fn values_of(reads: &[(Id, String)]) -> Vec<String> {
    let mut seen = HashSet::new();
    reads.iter().map(|(_, path)| crate::value_of(path)).filter(|value| seen.insert(*value)).map(str::to_owned).collect()
}

/// The glyph of a primitive drawn as a D (notation 3.2, closed list).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Glyph {
    Sign(&'static str),
    /// A text in the centre of the block: the unit and its arrow, `→V` for `with_unit` and `V→` for `unitless`; the type
    /// argument of `queue.new` and `notifier.new` (spec A.5).
    Unit(String),
}

/// A name that `check` does not know, on the face of a node (notation 3.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unknown {
    /// The function or the type of the node.
    Callee,
    /// The element of a node of `ui`, the unit of `with_unit` and `unitless`, or the type of `queue.new` and `notifier.new`.
    Part,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node<'a> {
    pub kind: Kind<'a>,
    /// As the terminals of `docs/cli.md`, 4.3 name it: the name of its line, `#label`, or `@12`.
    pub key: String,
    /// Whether `key` is a name that no other line has, so that a command finds the node by it (commands.md 9.2).
    pub alone: bool,
    /// What follows it across a change of the file (notation 2.1): the body that holds it, then the name that
    /// designates it in the `layout` section, or its rank among the nodes with no name of its body.
    pub stable: String,
    /// For a construction that the viewer folds by default, whether it is folded now, as [`crate::Placed::folded`] says.
    pub folded: Option<bool>,
    /// Whether it is a construction with a hole, as [`crate::Placed::has_a_hole`] says.
    pub has_a_hole: bool,
    /// The index of the body that holds it, in `Graph::bodies`.
    pub body: usize,
    /// Its line.
    pub statement: Id,
    /// The line of the file where it starts, from 1; 0 when the file does not say.
    pub line: u32,
    /// The bodies of a structure, in `Graph::bodies`: one, or one per arm.
    pub bodies: Vec<usize>,
    /// Where the `layout` section puts it, in hundredths, from the top-left corner of the frame that holds it.
    pub at: Option<(i64, i64)>,
    /// The entry of the `layout` section that puts it there, for `LC7005`.
    pub placed_by: Option<labcraft_types::Span>,
    /// The size of the frame of a structure that its `frame … size` entry sets (spec 11), in hundredths, from the corner
    /// of its frame; none for another node, or a structure of automatic size.
    pub size: Option<(i64, i64)>,
    /// `#close`, drawn above the node.
    pub label: Option<String>,
    pub always: bool,
    pub after: bool,
    /// What its face shows that `check` does not know (notation 3.4).
    pub unknown: Option<Unknown>,
    /// What its `after:` names that `check` does not know (`e9, #close`).
    pub unknown_after: Option<String>,
    /// The `layout` section gives it `view standard`.
    pub standard: bool,
    /// A call to a function with a variadic parameter, or an array: in compact view, one place per value it gives, no
    /// place left empty, one at least (notation 3.2).
    pub per_value: Option<PerValue>,
    /// The view that its entry of the `layout` section writes, if any (spec 11): what the inspector shows.
    pub view: Option<View>,
    pub inputs: Vec<Terminal>,
    pub outputs: Vec<Terminal>,
    /// The name of each output as a trace writes it in `out` (`docs/commands.md`, 8): `m`, `next.s`; none for one that
    /// the line binds to `_`.
    pub values: Vec<Option<String>>,
}

/// A body: the function's, or one that a structure holds, with its frame and its wires.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BodyOf {
    /// The title of its frame: the name of the function, or the patterns of an arm; none for a loop body, whose frame
    /// is the structure's. A variant shows alone in it (notation 3.3).
    pub caption: String,
    /// The patterns of an arm as the text writes them (`State.Init`), for its `data-arm` (`docs/cli.md`, 7.2); empty
    /// otherwise.
    pub pattern: String,
    /// The same as the `arm` event of a trace writes it (`docs/commands.md`, 8): `_` for a wildcard, never cut.
    pub traced: String,
    /// The number of its arm, from 0.
    pub arm: Option<usize>,
    /// The first and the last line of the file of the `yield` of its arm; 0 without one.
    pub yields: (u32, u32),
    /// An arm of an `events` that waits on a notifier (spec 6.5): its title in the colour of channels (notation 5.3).
    pub channel: bool,
    /// An arm whose patterns name a variant or a source that `check` does not know.
    pub unknown: bool,
    /// Indices in `Graph::nodes`, in canonical order.
    pub nodes: Vec<usize>,
    /// The structure that holds it.
    pub owner: Option<usize>,
    /// What its nodes are followed by (notation 2.1): empty for the function.
    pub key: String,
    pub left: Vec<FrameTerminal>,
    pub right: Vec<FrameTerminal>,
    /// The places of its terminals, from the top, in lists that are placed together: one list for both edges of a loop,
    /// whose registers have a box on each, one per edge otherwise.
    pub slots: Vec<Vec<Slot>>,
    /// Where the error chain enters and leaves the body: a terminal on the left and one on the right (notation 2.1).
    pub pair: (Option<usize>, Option<usize>),
    pub wires: Vec<Wire>,
}

impl BodyOf {
    /// How many outputs the body of a loop gives, the first terminals of its right edge: its `until` comes after them and is none.
    pub(crate) fn given(&self) -> usize {
        self.right.iter().filter(|terminal| matches!(terminal.edge, Edge::Register | Edge::Collect | Edge::Last)).count()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Graph<'a> {
    /// From the root, as `run` names it: `check_voltage`, `dmm_driver.measure`.
    pub function: String,
    pub bodies: Vec<BodyOf>,
    pub nodes: Vec<Node<'a>>,
    /// The pill that a wire carries just before its reader, by body and wire: the field it reads (`.low`, notation 3.3),
    /// the conversion it goes through (`mV→V`, notation 4.2), or both.
    pub pills: HashMap<(usize, usize), Pill>,
    /// The fields of each struct that a wire carries from where it starts, by its type, as `check` lists them (notation 2.7,
    /// "A field of a struct"); a type that is no struct has none.
    pub fields: HashMap<TyId, Vec<FieldType>>,
    /// The waypoints that a `wire` entry of the `layout` section gives (spec 11), by body and wire, in hundredths, from the
    /// top-left corner of the frame of the body.
    pub vias: HashMap<(usize, usize), Vec<(i64, i64)>>,
    /// The open wires of the `layout` section (spec 11), by the body that holds them.
    pub opens: HashMap<usize, Vec<OpenWire>>,
    /// The names that lines bind without drawing a node, by the body that holds them, and what the notch of each shows, as
    /// `BodyDrawn::undrawn_names` says.
    pub undrawn_names: HashMap<usize, BTreeMap<String, (String, Option<String>)>>,
    /// The waits for a label of a body around (R-17), which no wire of the graph shows: the node that waits, the one that bears the label, and
    /// the label.
    pub waits_outside: Vec<(usize, usize, String)>,
    /// The size of the frame of the function that `frame size` sets (spec 11), in hundredths, from its origin.
    pub frame_size: Option<(i64, i64)>,
    /// The heights of the terminals of the frame of the function that `input x at y` and `output x at y` set (spec 11).
    pub terminals_at: TerminalsAt,
    /// The heights of the notches that `input total.k at y` set (spec 11), in hundredths, from the origin of the frame of their structure:
    /// by node, then by input. An input of a loop is the terminal of the same index on the left of its body.
    pub notches_at: HashMap<usize, HashMap<usize, i64>>,
    /// The heights of the outputs of the structures that `output scaled.latest at y` set (spec 11), as `notches_at`: by node, then by output. An
    /// output of a loop is the terminal of the same index on the right of its body.
    pub outputs_at: HashMap<usize, HashMap<usize, i64>>,
    /// The text that the mask of a library gives its band (spec 11.3), by the name of the library as a band names it.
    pub band_texts: HashMap<String, String>,
}

/// The heights that the `layout` section sets for terminals of the frame of the function (spec 11), in hundredths, in
/// the coordinates of the frame, by the place of each terminal in the signature: inputs on the left, outputs on the right.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TerminalsAt {
    pub left: HashMap<usize, i64>,
    pub right: HashMap<usize, i64>,
}

/// The wires to each reader, by what defines the value they carry, whichever of its names each shows (spec 11).
type WiresByReader = HashMap<Reader, HashMap<Id, WiresToReader>>;

/// The wires of one value to one reader, by body and index: all of them, and those of each input, found once an entry names one.
#[derive(Default)]
struct WiresToReader {
    all: Vec<(usize, usize)>,
    by_input: OnceCell<HashMap<InputNamed, Vec<(usize, usize)>>>,
}

/// An input as the end of a `wire` entry names it after its `.` (spec 11).
#[derive(PartialEq, Eq, Hash)]
enum InputNamed {
    Name(String),
    Place(u32),
    Value(String, usize),
}

/// What a wire reaches, for the `wire` entries of the `layout` section: a node by what designates it there, whether that is a
/// label and its text, or an output of the function by name. Nodes of several bodies can share a name, not a label.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Reader {
    Node((bool, Name)),
    Output(String),
}

/// An open wire of the `layout` section (spec 11): its points in hundredths, from the top-left corner of the frame of its
/// body, as the waypoints of the others.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenWire {
    pub from: End,
    /// The value it carries.
    pub name: String,
    pub via: Vec<(i64, i64)>,
    /// Its free end.
    pub at: (i64, i64),
    /// The line of its entry.
    pub line: u32,
}

/// The fields of structs that a drawing lists at most, of all its types *(proposed)*: each holds its path and its type.
pub const MOST_DRAWN_FIELDS: usize = 10_000;

/// The longest path of a field that a drawing lists, in bytes *(proposed)*: a path is as long as the names of its fields.
pub const LONGEST_FIELD_PATH: usize = 200;

/// A field of a struct: its path after the value (`source.limit`), its type, as the language writes it, and its family.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldType {
    pub path: String,
    pub ty: TyId,
    pub text: String,
    pub family: Family,
}

/// A pill on a wire: its text, and the conversion it shows, whole, for the tooltip of its reader (`mV→V`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pill {
    pub text: String,
    pub conversion: Option<String>,
    /// The field that it shows, for the pill of a field (`.low`); none for a conversion alone.
    pub field: Option<PillField>,
    /// Whether it shows a name that `check` does not know: a field, or the input that the wire goes to.
    pub unknown: bool,
}

/// The field that a pill shows (notation 3.3): its path after the value where the wire starts (`low`, `source.limit`), the family of
/// its type, when it is known, of which the wire is a stub past the pill (notation 2.7, "A field of a struct"), and the input of a
/// node that takes it, by the node and its input: that of a reader, or of a structure where an outer value enters; none before the right
/// edge of a frame (`yield s.low`), where no gesture gives a field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PillField {
    pub path: String,
    pub family: Option<Family>,
    pub reader: Option<(usize, usize)>,
}

/// What `LC7002` counts (`docs/cli.md`, 7.6): nodes at every level, structures included, and their terminals. The
/// nodes are counted from the text before anything is built; the terminals, which depend on the signatures of what is
/// called (a missing input is still a terminal), as the graph is built, which stops at the first one too many.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub nodes: u64,
    pub terminals: u64,
}

/// What a call needs of its callee, the same for every call to it: worked out once per callee, so that drawing a call
/// costs what its arguments and its terminals cost, never the size of a signature again.
struct Callee<'a> {
    params: Vec<Param>,
    /// The positions of the parameters that are wires, with a default or not: each is a terminal, wired or not, so that a
    /// node has the size of its signature at every call (notation 3.2).
    wires: Vec<usize>,
    outputs: Vec<String>,
    /// The type of each output whose signature spells its units otherwise than their names, with that spelling; by its place.
    spellings: Vec<Option<(TyId, Arc<Spelling>)>>,
    band: Option<String>,
    always: bool,
    glyph: Option<&'static str>,
    icon: Option<&'a Icon>,
    block: Option<Rc<Block>>,
    file: Option<String>,
    primitive: Option<PrimitiveLibrary>,
    /// The name of a function of the folder given, of one of its sub-libraries, of a library shipped with LabCraft or of one of
    /// `dependencies`, as the IDE lists it; empty for another.
    opens: String,
    /// The position of the template of `string.format`, whose fields are its other inputs (spec 5.4); none for another.
    template: Option<usize>,
    /// Whether it takes arguments that its parameters do not name: `core.call` and `string.format`.
    open: bool,
    /// The position of the category of `errors.make` and `errors.raise_if` (spec A.2), which is no terminal; none for
    /// another; with its name.
    category: Option<(usize, &'static str)>,
    /// Its type variables, for a generic primitive (spec 3.5); none for a function, whose own are `LC4006`.
    variables: &'static [&'static str],
}

/// How a type spells its units (spec 3.3), with the type that it is of.
type Spelled<'s> = (TyId, &'s Spelling);

/// That spelling, when it is of the type `ty`.
fn of_type(spelled: Option<Spelled<'_>>, ty: TyId) -> Option<&Spelling> {
    spelled.filter(|(of, _)| *of == ty).map(|(_, spelling)| spelling)
}

/// An input or an output of the function drawn, whose type spells its units otherwise than their names.
struct OwnValue<'a> {
    name: Name,
    spelled: Spelled<'a>,
}

impl Callee<'_> {
    /// How the signature spells the units of an output.
    fn output_spelled(&self, output: usize) -> Option<Spelled<'_>> {
        self.spellings.get(output)?.as_ref().map(|(ty, spelling)| (*ty, &**spelling))
    }

    /// Its variadic parameter, by its name (spec 5.4); none when it has none.
    fn variadic(&self) -> Option<PerValue> {
        self.params.iter().find(|param| param.variadic).map(|param| PerValue::Param(param.name.clone()))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum CalleeKey {
    Function(u32, Name),
    Primitive(PrimitiveLibrary, Name),
    Variant(TyId, Name),
}

/// The graph could not be built within the budget of terminals: what was counted when it stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TooLarge(pub Counts);

/// Every body of the function, with the order of its lines: the written order when it has no canonical one.
/// A body: the statement of the structure that holds it, the number of its arm, the body, the order of its lines.
type Walked<'a> = (Option<&'a Statement>, Option<usize>, &'a Body, Vec<usize>);

fn bodies<'a>(function: &'a Function, orders: &BodyOrders) -> Vec<Walked<'a>> {
    let order_of = |body: &Body, order: Option<Result<&[usize], labcraft_format::Unorderable>>| match order {
        Some(Ok(order)) => order.to_vec(),
        _ => (0..body.statements.len()).collect(),
    };
    let mut found = Vec::new();
    let mut stack = vec![(None, None, &function.body, order_of(&function.body, orders.of_function()))];
    while let Some((owner, arm, body, order)) = stack.pop() {
        let mut inner = Vec::new();
        for &index in &order {
            let Some(statement) = body.statements.get(index) else { continue };
            if let StatementKind::Binding { value, .. } = &statement.kind {
                match value {
                    Rhs::Loop(structure) => inner.push((Some(statement), None, &structure.body, order_of(&structure.body, orders.of(statement.id)))),
                    Rhs::For(structure) => inner.push((Some(statement), None, &structure.body, order_of(&structure.body, orders.of(statement.id)))),
                    Rhs::Match(_) | Rhs::Handle(_) | Rhs::Events(_) => {
                        for (number, arm) in value.arms().iter().enumerate() {
                            inner.push((Some(statement), Some(number), &arm.body, order_of(&arm.body, orders.of(arm.id))));
                        }
                    }
                    _ => {}
                }
            }
        }
        found.push((owner, arm, body, order));
        // Depth first, in the order of the lines: the last pushed is walked first.
        stack.extend(inner.into_iter().rev());
    }
    found
}

/// Counts the nodes that `LC7002` counts, without building anything: every line that the graph draws as a node.
pub fn count_nodes(function: &Function, orders: &BodyOrders, resolved: &Resolved) -> u64 {
    let mut nodes: u64 = 0;
    for (_, _, body, _) in bodies(function, orders) {
        for statement in &body.statements {
            if draws_a_node(statement, resolved) {
                nodes = nodes.saturating_add(1);
            }
        }
    }
    nodes
}

/// The names that the lines of a function bind, in every body: its values and its labels (spec 5.1).
pub fn bound_names<'n>(function: &Function, orders: &BodyOrders, names: &'n Interner) -> Vec<&'n str> {
    let mut bound = Vec::new();
    for (_, _, body, _) in bodies(function, orders) {
        for statement in &body.statements {
            bound.extend(statement.label.map(|label| names.resolve(label.name)));
            if let StatementKind::Binding { targets, .. } = &statement.kind {
                bound.extend(targets.iter().filter_map(|target| match target {
                    Target::Name(_, name) => Some(names.resolve(*name)),
                    Target::Next(..) | Target::Skip(_) => None,
                }));
            }
        }
    }
    bound
}

/// Whether a line is a node of the drawing: not a new name for a wire (`err = e3`), not `collect` or `until`.
fn draws_a_node(statement: &Statement, resolved: &Resolved) -> bool {
    match &statement.kind {
        StatementKind::Binding { value: Rhs::Operand(operand), .. } => is_constant(operand, resolved),
        StatementKind::Binding { .. } | StatementKind::Call(_) => true,
        StatementKind::Gather(_, _) | StatementKind::Until(_) => false,
    }
}

/// The type of what a wire of `body` carries from where it starts; none for an order.
fn start_type(graph: &Graph<'_>, body: &BodyOf, from: &End) -> Option<TyId> {
    match *from {
        End::Node { node, terminal } => graph.nodes.get(node)?.outputs.get(terminal).map(|output| output.ty),
        End::Left(index) => body.left.get(index).map(|terminal| terminal.terminal.ty),
        End::Right(_) | End::Order(_) => None,
    }
}

/// A constant written by a writer that stops at `LITERAL_BYTES`: none when it does not hold in them, where the writer ends
/// what it wrote with `…`, which a whole constant never does (a `…` of a string is inside its quotes).
fn whole(written: String) -> Option<String> {
    (!written.ends_with('\u{2026}')).then_some(written)
}

/// An operand that gives a constant rather than reading a wire: a literal, a variant without values, a function, or a name that
/// `check` does not know, drawn where a constant would be (notation 3.4).
fn is_constant(operand: &Operand, resolved: &Resolved) -> bool {
    !matches!(operand, Operand::Path(_)) || matches!(resolved.of(operand.id()), Meaning::Variant { .. } | Meaning::Function { .. } | Meaning::None)
}

pub struct Builder<'a> {
    checked: &'a Checked,
    file: &'a CheckedFile,
    names: &'a Interner,
    /// The library of the file, by its name: a call into it has no band.
    own: &'a str,
    own_id: Option<LibraryId>,
    /// The view state that says which constructions of constants are drawn as their block, by their key ([`Node::stable`]):
    /// the others are folded (notation 3.1). None in an exported image, which folds none.
    folding: Option<&'a crate::ViewState>,
    /// What the settings of the reader change of the colours of the blocks: never in an exported image.
    appearance: crate::Appearance,
    callees: HashMap<CalleeKey, Rc<Callee<'a>>>,
    /// The types of each conversion that `check` puts on a wire (spec 3.3, 3.4), before and after it, by what reads the value or by
    /// the target that a line binds.
    conversions: HashMap<Id, (TyId, TyId)>,
    /// The inputs and the outputs of the function whose types spell their units otherwise than their names (spec 3.3), by where the signature
    /// writes them.
    own_values: HashMap<Id, OwnValue<'a>>,
    /// Which types hold a resource, found once for the drawing.
    holds: Holds,
    /// The names of the elements of the panel and of the element parameters, read when an argument names a field of one.
    elements: OnceCell<HashSet<Name>>,
    /// The kind of each element of the panel (spec 10), read when a `ui.get` or a `ui.set` names one.
    kinds: OnceCell<HashMap<Id, &'static str>>,
    /// How many terminals the node being built may have before the graph passes its budget (`LC7002`): what a node of
    /// many terminals of its own, the fields of a template, stops building at.
    room: u64,
}

impl<'a> Builder<'a> {
    pub fn new(checked: &'a Checked, file: &'a CheckedFile, names: &'a Interner) -> Self {
        let declared = checked.libraries.get(file.library as usize);
        let own = declared.map_or("", |library| library.name.as_str());
        let own_id = declared.map(|library| library.id);
        let conversions = file.resolved.coercions().iter().map(|coercion| (coercion.at, (coercion.from, coercion.to))).collect();
        let mut own_values = HashMap::new();
        if let Some((function, of)) = function_of(file).and_then(|function| Some((function, declared?.functions.get(&function.name)?))) {
            for (at, (param, ty)) in function.signature.params.iter().zip(&of.params).enumerate() {
                if let Some(spelling) = of.param_spelling(at) {
                    own_values.insert(param.id, OwnValue { name: param.name, spelled: (ty.ty, &**spelling) });
                }
            }
            for (at, (output, ty)) in function.signature.outputs.iter().zip(&of.outputs).enumerate() {
                if let Some(spelling) = of.output_spelling(at) {
                    own_values.insert(output.id, OwnValue { name: output.name, spelled: (ty.ty, &**spelling) });
                }
            }
        }
        Builder {
            checked,
            file,
            names,
            own,
            own_id,
            folding: None,
            appearance: crate::Appearance::default(),
            callees: HashMap::new(),
            conversions,
            own_values,
            holds: Holds::default(),
            elements: OnceCell::new(),
            kinds: OnceCell::new(),
            room: u64::MAX,
        }
    }

    /// Folds the constructions whose fields are all constants, as the viewer does by default (notation 3.1), but those that
    /// `view` unfolds or keeps open, by their key.
    pub fn folding(mut self, view: &'a crate::ViewState) -> Self {
        self.folding = Some(view);
        self
    }

    /// Paints the blocks as the settings of the reader ask (commands.md 9.7).
    pub fn appearing(mut self, appearance: &crate::Appearance) -> Self {
        self.appearance.clone_from(appearance);
        self
    }

    /// Draws as a file of another library would: a call of its own library has its band.
    pub fn seen_from_outside(mut self, outside: bool) -> Self {
        if outside {
            self.own = "";
        }
        self
    }

    fn resolved(&self) -> &'a Resolved {
        &self.file.resolved
    }

    fn types(&self) -> &'a TypeTable {
        &self.checked.types
    }

    fn text(&self, name: Name) -> String {
        cut_text(self.names.resolve(name)).into_owned()
    }

    /// The graph of a function with no body: an `extern` declaration, a frame with its terminals.
    pub fn empty(&self, name: Name, signature: &Signature) -> Graph<'a> {
        let function = self.qualified(name);
        let mut body = self.function_frame(function.clone(), signature);
        flow::finish_frame(&mut body, None);
        let frame_size = self.frame_entries(&self.file.file).0;
        // An entry of an `extern` names nothing (`LC5004`): its terminals keep their places.
        let terminals_at = TerminalsAt::default();
        Graph {
            bodies: vec![body],
            function,
            nodes: Vec::new(),
            pills: HashMap::new(),
            fields: HashMap::new(),
            vias: HashMap::new(),
            opens: HashMap::new(),
            undrawn_names: HashMap::new(),
            waits_outside: Vec::new(),
            frame_size,
            terminals_at,
            notches_at: HashMap::new(),
            outputs_at: HashMap::new(),
            band_texts: HashMap::new(),
        }
    }

    /// The graph of the block of the function `name` of the file, alone, as a call to it from another library draws it
    /// (the view `Block`, ide.md 3): its inputs unwired, a variadic parameter with one value, the band of its library.
    pub fn own_block(&mut self, name: Name, statement: Id) -> Graph<'a> {
        let library = self.file.library;
        let callee = self.callee(Meaning::Function { library, name });
        let outputs = self.output_types(library, name);
        // The band that a caller of another library sees: none for the root library, nor for a primitive one (11.2).
        let band = Some(cut_text(self.own).into_owned()).filter(|own| !own.is_empty() && PrimitiveLibrary::from_name(own).is_none());
        let short = self.text(name);
        let kind = Kind::Call {
            qualified: self.qualified(name),
            short: short.clone(),
            library: band,
            glyph: None,
            icon: callee.icon,
            block: callee.block.clone(),
            file: callee.file.clone(),
            opens: String::new(),
            primitive: callee.primitive,
            types: TypeArgs { variables: callee.variables, written: Vec::new() },
            category: None,
        };
        self.alone(&callee, kind, short, self.qualified(name), &outputs, statement)
    }

    /// The graph of one call of `callee`, a function or a primitive, alone, as a function of the file calls it when it
    /// is added (`node.add`): its inputs unwired, a variadic parameter with one value, the template of `string.format`
    /// empty as `node.add` writes it, the band of a library that is not the file's; for the ghost of a function dragged
    /// from the palette (notation 2.5). With it, the parameter of each input of the node, by its position in the
    /// signature, and how many parameters the signature has. None for anything else.
    pub fn call_alone(&mut self, callee: Meaning, statement: Id) -> Option<(Graph<'a>, Vec<usize>, usize)> {
        // The families of the outputs of a primitive whose type is fixed: known with nothing wired, as a call draws them.
        let mut fixed: Vec<Option<Family>> = Vec::new();
        let (signature, outputs, qualified, short) = match callee {
            Meaning::Function { library, name } => {
                let declared = self.checked.libraries.get(library as usize)?;
                declared.functions.get(&name)?;
                let short = self.text(name);
                let qualified = if declared.name.is_empty() { short.clone() } else { format!("{}.{short}", declared.name) };
                (self.callee(callee), self.output_types(library, name), cut_text(&qualified).into_owned(), short)
            }
            Meaning::Primitive { library, name } => {
                let short = self.text(name);
                let table = primitive(library, &short)?;
                fixed = table.results.iter().map(|result| fixed_family(*result)).collect();
                let qualified = format!("{}.{short}", library.as_str());
                (self.callee(callee), Vec::new(), qualified, short)
            }
            _ => return None,
        };
        let kind = if signature.primitive == Some(PrimitiveLibrary::Ui) {
            Kind::Ui {
                operation: short.clone(),
                element: String::new(),
                shown_by: None,
                block: signature.block.clone(),
                types: TypeArgs { variables: signature.variables, written: Vec::new() },
            }
        } else {
            // As a call draws it: a glyph that needs a unit written is not there yet, and the block is then the ordinary one.
            let glyph = signature.glyph.filter(|sign| *sign != "unit").map(Glyph::Sign);
            let block = if signature.glyph.is_some() && glyph.is_none() { None } else { signature.block.clone() };
            Kind::Call {
                qualified: qualified.clone(),
                short: short.clone(),
                library: signature.band.clone(),
                glyph,
                icon: signature.icon,
                block,
                file: signature.file.clone(),
                opens: signature.opens.clone(),
                primitive: signature.primitive,
                types: TypeArgs { variables: signature.variables, written: Vec::new() },
                category: signature.category.map(|(_, param)| (param, Constant::hole())),
            }
        };
        let mut graph = self.alone(&signature, kind, short, qualified, &outputs, statement);
        for (terminal, family) in graph.nodes.first_mut().into_iter().flat_map(|node| node.outputs.iter_mut()).zip(fixed) {
            if let Some(family) = family {
                terminal.family = family;
            }
        }
        let template = signature.template.and_then(|template| signature.wires.iter().position(|&position| position == template));
        if let Some(input) = template.and_then(|at| graph.nodes.first_mut()?.inputs.get_mut(at)) {
            input.constant = Some(Box::new(Constant::empty_text()));
            input.seldom_mut().literal = Some("\"\"".to_owned());
        }
        Some((graph, signature.wires.clone(), signature.params.len()))
    }

    /// The types of the outputs of the function `name` of `library`, as it declares them.
    fn output_types(&self, library: u32, name: Name) -> Vec<TyId> {
        let declared = self.checked.libraries.get(library as usize).and_then(|declared| declared.functions.get(&name));
        declared.map(|declared| declared.outputs.iter().map(|output| output.ty).collect()).unwrap_or_default()
    }

    /// One node of `kind`, calling `callee`, alone in a body: its inputs unwired, a variadic parameter with one value, its
    /// outputs of `output_types` (an error type past them).
    fn alone(&mut self, callee: &Callee<'a>, kind: Kind<'a>, short: String, function: String, output_types: &[TyId], statement: Id) -> Graph<'a> {
        let mut inputs = Vec::new();
        for &position in &callee.wires {
            match callee.params.get(position) {
                Some(param) if param.variadic => {
                    let mut terminal = self.of_param(param, param.ty);
                    terminal.place = Some(0);
                    inputs.push(terminal);
                }
                Some(param) => inputs.push(self.of_param(param, param.ty)),
                None => {}
            }
        }
        let outputs = callee
            .outputs
            .iter()
            .enumerate()
            .map(|(index, output)| {
                let mut terminal = self.terminal(output.clone(), output_types.get(index).copied().unwrap_or(TyId::ERROR), None, false);
                self.spell(&mut terminal, callee.output_spelled(index));
                terminal
            })
            .collect();
        let node = Node {
            kind,
            key: short.clone(),
            alone: true,
            unknown: None,
            unknown_after: None,
            stable: short,
            folded: None,
            has_a_hole: false,
            body: 0,
            statement,
            line: 0,
            bodies: Vec::new(),
            at: None,
            placed_by: None,
            size: None,
            label: None,
            always: callee.always,
            after: false,
            standard: false,
            per_value: callee.variadic(),
            view: None,
            inputs,
            outputs,
            values: Vec::new(),
        };
        let body = BodyOf {
            caption: String::new(),
            pattern: String::new(),
            traced: String::new(),
            channel: false,
            unknown: false,
            arm: None,
            yields: (0, 0),
            nodes: vec![0],
            owner: None,
            key: String::new(),
            left: Vec::new(),
            right: Vec::new(),
            slots: Vec::new(),
            pair: (None, None),
            wires: Vec::new(),
        };
        Graph {
            function,
            bodies: vec![body],
            nodes: vec![node],
            pills: HashMap::new(),
            fields: HashMap::new(),
            vias: HashMap::new(),
            opens: HashMap::new(),
            undrawn_names: HashMap::new(),
            waits_outside: Vec::new(),
            frame_size: None,
            terminals_at: TerminalsAt::default(),
            notches_at: HashMap::new(),
            outputs_at: HashMap::new(),
            band_texts: self
                .checked
                .libraries
                .iter()
                .filter_map(|library| Some((cut_text(&library.name).into_owned(), library.mask.band.clone()?)))
                .collect(),
        }
    }

    /// From the root, as `run` names it.
    fn qualified(&self, name: Name) -> String {
        let qualified = match self.own {
            "" => self.text(name),
            own => format!("{own}.{}", self.names.resolve(name)),
        };
        cut_text(&qualified).into_owned()
    }

    /// The graph, unless its terminals pass `max_terminals`: then what was counted when building stopped.
    pub fn graph(&mut self, function: &'a Function, orders: &BodyOrders, max_terminals: u64) -> Result<Graph<'a>, TooLarge> {
        let mut graph = Graph {
            function: self.qualified(function.name),
            bodies: Vec::new(),
            nodes: Vec::new(),
            pills: HashMap::new(),
            fields: HashMap::new(),
            vias: HashMap::new(),
            opens: HashMap::new(),
            undrawn_names: HashMap::new(),
            waits_outside: Vec::new(),
            frame_size: None,
            terminals_at: self.terminal_entries(&self.file.file, &function.signature),
            notches_at: HashMap::new(),
            outputs_at: HashMap::new(),
            band_texts: self
                .checked
                .libraries
                .iter()
                .filter_map(|library| Some((cut_text(&library.name).into_owned(), library.mask.band.clone()?)))
                .collect(),
        };
        let entries = self.layout_entries(&self.file.file);
        let (frame_size, sizes) = self.frame_entries(&self.file.file);
        graph.frame_size = frame_size;
        let mut counts = Counts::default();
        let mut flow = flow::Flow::default();
        let walked = bodies(function, orders);
        let line_names = LineNames::of(&function.body);
        for (owner, arm, body, order) in &walked {
            let index = graph.bodies.len();
            let mut frame = match owner {
                None => self.function_frame(graph.function.clone(), &function.signature),
                Some(statement) => {
                    let Some(&node) = flow.statement_node.get(&statement.id) else { continue };
                    // An arm is part of what follows a node: two arms can each have a line of one name.
                    let key = graph.nodes.get(node).map(|node| node.stable.clone()).unwrap_or_default();
                    let key = match arm {
                        Some(number) => format!("{key}:{}", number + 1),
                        None => key,
                    };
                    let mut frame = self.structure_frame(statement, *arm, body, key);
                    frame.owner = Some(node);
                    if let Some(node) = graph.nodes.get_mut(node) {
                        node.bodies.push(index);
                    }
                    frame
                }
            };
            let mut unnamed = 0usize;
            for &line in order {
                let Some(statement) = body.statements.get(line) else { continue };
                let designated = designation_of(statement);
                let designation = match designated {
                    Some((true, label)) => format!("#{}", self.text(label)),
                    Some((false, name)) => self.text(name),
                    None => format!("~{}", unnamed + 1),
                };
                let stable = if frame.key.is_empty() { designation } else { format!("{}/{designation}", frame.key) };
                self.room = max_terminals.saturating_sub(counts.terminals);
                let built = self.node(statement, stable);
                self.room = u64::MAX;
                let Some(mut node) = built else {
                    if let Some(name) = first_name(statement) {
                        graph.undrawn_names.entry(index).or_default().entry(self.names.resolve(name).to_owned()).or_default();
                    }
                    continue;
                };
                node.body = index;
                node.alone = line_names.alone(statement).is_some();
                unnamed += usize::from(designated.is_none());
                counts.nodes = counts.nodes.saturating_add(1);
                counts.terminals = counts.terminals.saturating_add((node.inputs.len() + node.outputs.len()) as u64);
                if counts.terminals > max_terminals {
                    return Err(TooLarge(counts));
                }
                let at = graph.nodes.len();
                flow.statement_node.insert(statement.id, at);
                if let Some(label) = statement.label {
                    flow.label_node.insert(label.id, at);
                    flow.ids.entry((true, label.name)).or_default().push(label.id);
                }
                if let Some(designation) = designated {
                    flow.designations.entry(designation).or_default().push(at);
                }
                frame.nodes.push(at);
                graph.nodes.push(node);
            }
            graph.bodies.push(frame);
        }
        // A `node` entry designates a node only when it names one (spec 11): one that names several gives `LC5006`.
        for ((is_label, name), (at, size, view, span)) in entries {
            let Some(&[node]) = flow.designations.get(&(is_label, name)).map(Vec::as_slice) else { continue };
            if let Some(node) = graph.nodes.get_mut(node) {
                node.at = at;
                node.placed_by = at.and(span);
                node.standard = view == Some(View::Standard);
                node.view = view;
                let ty = node.outputs.first().map(|output| output.ty);
                if let (Some(size), Kind::Constant { operand: Some(operand), enlarged, .. }) = (size, &mut node.kind) {
                    *enlarged = self.enlarged(operand, size, ty);
                }
            }
        }
        // A `frame … size` entry sizes a structure only (`LC5004` otherwise).
        for ((is_label, name), size) in sizes {
            let Some(&[node]) = flow.designations.get(&(is_label, name)).map(Vec::as_slice) else { continue };
            if let Some(node) = graph.nodes.get_mut(node).filter(|node| matches!(node.kind, Kind::Structure(_))) {
                node.size = Some(size);
            }
        }
        self.wires(&mut graph, &walked, &mut flow, &mut counts, max_terminals)?;
        graph.outputs_at = self.output_entries(&flow);
        // A line that binds more names than its loop gives (`LC2103`): the others have no terminal inside, and no height.
        for body in graph.bodies.iter().filter(|body| body.arm.is_none()) {
            if let Some(fixed) = body.owner.and_then(|owner| graph.outputs_at.get_mut(&owner)) {
                fixed.retain(|output, _| *output < body.given());
            }
        }
        self.carries_hidden(&mut graph, &walked, &flow);
        self.hide_given_names(&mut graph, &flow);
        self.count_names_of_constants(&mut graph, &flow);
        for body in &mut graph.bodies {
            let owner = body.owner.and_then(|owner| graph.nodes.get(owner)).and_then(|node| match &node.kind {
                Kind::Structure(structure) => Some(structure.kind),
                _ => None,
            });
            flow::finish_frame(body, owner);
        }
        flow::structure_pairs(&mut graph, &flow);
        graph.pills = self.pills(&graph);
        graph.vias = self.vias(&graph, &flow);
        graph.opens = self.opens(&flow);
        // In the order of the wires, which is that of the text: two of them can end on one input (`for i in s.n..s.last`).
        for (body, frame) in graph.bodies.iter().enumerate() {
            for (index, wire) in frame.wires.iter().enumerate() {
                if let (End::Node { node, terminal }, Some(pill)) = (wire.to, graph.pills.get(&(body, index)))
                    && let Some(input) = graph.nodes.get_mut(node).and_then(|node| node.inputs.get_mut(terminal))
                {
                    input.seldom_mut().pills.push(pill.text.clone());
                }
            }
        }
        Ok(graph)
    }

    /// The named constants whose name nobody chose, which is not drawn beside them (notation 2.7): that of an input that
    /// they feed, or `constant`, numbered or not, as the editor gives it. A copy that feeds nothing yet has the name of such a
    /// constant, numbered: `duration2` beside a `duration` that feeds an input `duration`. The rule reads the text alone.
    fn hide_given_names(&self, graph: &mut Graph<'_>, flow: &flow::Flow) {
        let mut hidden: HashSet<usize> = HashSet::new();
        let mut bases: HashSet<&str> = HashSet::new();
        for input in graph.nodes.iter().flat_map(|node| &node.inputs) {
            // A field of a value is no constant: a constant is read whole.
            for (read, _) in input.reads.iter().filter(|(_, text)| !text.contains('.')) {
                if let Meaning::Value(def) = self.resolved().of(*read)
                    && let Some(End::Node { node, .. }) = flow.defined_at(def)
                    && let Some(Kind::Constant { name, .. }) = graph.nodes.get(node).map(|node| &node.kind)
                    && let base = input.name.rsplit('.').next().unwrap_or_default()
                    && constant::given(name, base)
                {
                    hidden.insert(node);
                    bases.insert(base);
                }
            }
        }
        let fed: HashSet<usize> = (graph.bodies.iter().flat_map(|body| &body.wires))
            .filter_map(|wire| match wire.from {
                End::Node { node, .. } => Some(node),
                _ => None,
            })
            .collect();
        for (index, node) in graph.nodes.iter().enumerate().filter(|(index, _)| !fed.contains(index)) {
            let Kind::Constant { name, .. } = &node.kind else { continue };
            // Its base is the name itself or what stands before its number (`duration2`, `e2_3`): a few lookups, never a
            // walk of every base.
            let stem = name.trim_end_matches(|c: char| c.is_ascii_digit());
            let candidates = [name.as_str(), stem, stem.trim_end_matches('_')];
            if candidates.into_iter().filter_map(|base| bases.get(base)).any(|base| constant::given(name, base)) {
                hidden.insert(index);
            }
        }
        for (index, node) in graph.nodes.iter_mut().enumerate() {
            if let Kind::Constant { name, unnamed, .. } = &mut node.kind {
                *unnamed = hidden.contains(&index) || constant::given(name, labcraft_format::NAMELESS);
            }
        }
    }

    /// Counts the places of the text that name each constant (`times_named`), and finds its `reader`. What `check` resolved has
    /// every name of the text once, also where the graph has no wire: a second name (`d = k`), a label in an `after:`. A read of a
    /// second name counts for the constant too. The line that gives that name counts once: when it binds an output of the function
    /// (`n = k`), its target resolves to the constant as `k` does, and is taken off.
    fn count_names_of_constants(&self, graph: &mut Graph<'_>, flow: &flow::Flow) {
        let node_of = |def: Id| match flow.defined_at(def) {
            Some(End::Node { node, .. }) => Some(node),
            _ => None,
        };
        let mut counts = vec![0_usize; graph.nodes.len()];
        for meaning in self.resolved().meanings() {
            let node = match *meaning {
                Meaning::Value(def) | Meaning::ArrayOfValue(def) => node_of(def),
                Meaning::Label(label) => flow.label_node.get(&label).copied(),
                _ => None,
            };
            if let Some(count) = node.and_then(|node| counts.get_mut(node)) {
                *count += 1;
            }
        }
        for &output in &flow.outputs_by_second_name {
            if let Some(count) = node_of(output).and_then(|node| counts.get_mut(node)) {
                *count = count.saturating_sub(1);
            }
        }
        let mut readers: HashMap<usize, (usize, usize)> = HashMap::new();
        for (index, node) in graph.nodes.iter().enumerate() {
            for (terminal, input) in node.inputs.iter().enumerate() {
                // An input that has a constant beside its read holds an array, and a text with a `.` reads a field.
                if let ([(read, text)], None) = (input.reads.as_slice(), &input.constant)
                    && !text.contains('.')
                    && let Meaning::Value(def) = self.resolved().of(*read)
                    && let Some(constant) = node_of(def)
                {
                    readers.insert(constant, (index, terminal));
                }
            }
        }
        // By the name alone: when several bodies bind it (`LC5006`), an open wire would go over to the value that keeps the name.
        let open: HashSet<&str> = (self.file.file.layout.iter().flat_map(|layout| &layout.items))
            .filter_map(|item| match &item.kind {
                LayoutKind::OpenWire { from, .. } => Some(self.names.resolve(*from)),
                _ => None,
            })
            .collect();
        for ((index, node), count) in graph.nodes.iter_mut().enumerate().zip(counts) {
            if let Kind::Constant { times_named, reader, open_wire, .. } = &mut node.kind {
                *times_named = count;
                *open_wire = node.values.iter().flatten().any(|value| open.contains(value.as_str()));
                *reader = readers.get(&index).copied().filter(|_| count == 1 && !*open_wire);
            }
        }
    }

    /// The open wires, `wire value -> ? via … at (x, y)` (spec 11). One of a name that no body binds or that several do is an
    /// error or a warning of `check` (`LC5004`, `LC5006`) and nothing here; of two with one end (`LC5007`), the first counts.
    fn opens(&self, flow: &flow::Flow) -> HashMap<usize, Vec<OpenWire>> {
        let mut opens: HashMap<usize, Vec<OpenWire>> = HashMap::new();
        let mut seen = HashSet::new();
        let point = |point: &labcraft_graph::Point| {
            let coordinate = |numeral: Numeral| coordinate(numeral, self.names).map(|value| value * 100);
            Some((coordinate(point.x)?, coordinate(point.y)?))
        };
        for item in self.file.file.layout.iter().flat_map(|layout| &layout.items) {
            let LayoutKind::OpenWire { from: name, via, at, .. } = &item.kind else { continue };
            let (Some((body, from)), Some(at), Some(via)) = (flow.open_start(*name), point(at), via.iter().map(point).collect()) else { continue };
            if seen.insert((*name, at)) {
                let line = self.file.source_map.span(item.id).map_or(0, |span| span.start.line);
                opens.entry(body).or_default().push(OpenWire { from, name: self.text(*name), via, at, line });
            }
        }
        opens
    }

    /// The waypoints of the `wire` entries that name one wire (spec 11): by the value it carries and the name of the node
    /// it goes to, which other nodes can bear, or of an output of the function, and the input when one is named. An entry
    /// that names none or several gives a warning of `check` (`LC5004`, `LC5006`) and nothing here. From inside a
    /// structure, a wire to its `next`, `until`, `collect` or `yield` ends at the structure, `next x` at its input `x`
    /// (spec 11).
    fn vias(&self, graph: &Graph<'_>, flow: &flow::Flow) -> HashMap<(usize, usize), Vec<(i64, i64)>> {
        let mut vias = HashMap::new();
        let Some(layout) = &self.file.file.layout else { return vias };
        let coordinate = |numeral: &Numeral| coordinate(*numeral, self.names).map(|value| value * 100);
        let mut index: Option<WiresByReader> = None;
        // The wires that enter a structure from outside, by its node and its input.
        let entering = OnceCell::new();
        // The points that the entries without a place give to several wires each: bounded, since `[x, x, …]` can have a
        // million elements and a route thousands of points. Past the bound, those wires take their automatic route.
        // The points of the entries whose name designates several nodes are counted apart, and so take none from the others.
        let (mut spread, mut shared_spread) = (0_usize, 0_usize);
        // The wires of each entry, by what it writes: a second entry that writes the same looks for them no more.
        let mut matched: HashMap<_, Vec<(usize, usize)>> = HashMap::new();
        // The values that the start of an entry names, found once for each name.
        let mut named: HashMap<(bool, Name), HashSet<Id>> = HashMap::new();
        for item in &layout.items {
            let LayoutKind::Wire { from, to, via } = &item.kind else { continue };
            if via.is_empty() {
                continue;
            }
            let Some(points) = via.iter().map(|point| Some((coordinate(&point.x)?, coordinate(&point.y)?))).collect::<Option<Vec<_>>>() else {
                continue;
            };
            let entry = to.terminal;
            let name = (to.node.is_label, to.node.name);
            let several = flow.designations.get(&name).is_some_and(|nodes| nodes.len() > 1);
            // `check` also counts the wires of a label from an outer body, which the graph does not have. It takes no start that names a
            // terminal, nor an input that only the graph names.
            if self.resolved().wire_refused(item.id) {
                continue;
            }
            // Each name of a value enters by a wire of its own, and `check` says which one the entry designates.
            if let Some((structure, value)) = self.resolved().crossing(item.id) {
                let wire = flow.crossing(structure, value).and_then(|end| entering.get_or_init(|| wires_entering(graph)).get(&end));
                vias.extend(wire.map(|&wire| (wire, points)));
                continue;
            }
            let found = matched.entry((from.node.is_label, from.node.name, name, entry)).or_insert_with(|| {
                let start = (from.node.is_label, from.node.name);
                let values = named.entry(start).or_insert_with(|| flow.values_named(start));
                // The wires of that value to the nodes of that name, or to that output: an index made once, so that each entry
                // costs the wires it may name, not all of them, nor a search for each node.
                let index = index.get_or_insert_with(|| {
                    let designated: HashMap<usize, (bool, Name)> =
                        flow.designations.iter().flat_map(|(&name, nodes)| nodes.iter().map(move |&node| (node, name))).collect();
                    let reader_of = |node: usize| designated.get(&node).copied().map(Reader::Node);
                    let mut index: WiresByReader = HashMap::new();
                    for (body, frame) in graph.bodies.iter().enumerate() {
                        for (at, wire) in frame.wires.iter().enumerate() {
                            let reader = match wire.to {
                                End::Node { node, .. } | End::Order(node) => reader_of(node),
                                End::Right(right) if body == 0 => {
                                    Some(Reader::Output(frame.right.get(right).map(|terminal| terminal.terminal.name.clone()).unwrap_or_default()))
                                }
                                // From inside, a wire to `next`, `until`, `collect` or `yield` ends at the structure (spec 11).
                                End::Right(_) => frame.owner.and_then(reader_of),
                                _ => None,
                            };
                            // No entry names a node that nothing designates.
                            let Some(reader) = reader else { continue };
                            index.entry(reader).or_default().entry(flow.root(wire.value)).or_default().all.push((body, at));
                        }
                    }
                    index
                });
                // A name that is both a node and an output designates the one that the value goes to (spec 11, #885): the wires to
                // both are read, and an output, which has no input to name, is the one of an entry without a terminal, as `check` has it.
                let output = (entry.is_none() && !to.node.is_label).then(|| self.names.resolve(to.node.name).to_owned());
                let readers = [Some(Reader::Node(name)), output.map(Reader::Output)];
                // Through the shorter of the two lists: a name can be that of a value in each of many bodies, and a node read many values.
                let lists = readers.into_iter().flatten().filter_map(|reader| index.get(&reader)).flat_map(|read| match values.len() < read.len() {
                    true => values.iter().filter_map(|value| read.get(value)).collect::<Vec<_>>(),
                    false => read.iter().filter(|(value, _)| values.contains(*value)).map(|(_, wires)| wires).collect(),
                });
                let mut found: Vec<(usize, usize)> = match entry {
                    None => lists.flat_map(|wires| &wires.all).copied().collect(),
                    Some(entry) => {
                        let input = match entry {
                            Reference::Name(name) => InputNamed::Name(self.names.resolve(name).to_owned()),
                            Reference::Place(place) => InputNamed::Place(place),
                            Reference::Value { param, place } => InputNamed::Value(self.names.resolve(param).to_owned(), place as usize),
                        };
                        lists.filter_map(|wires| wires.by_input.get_or_init(|| by_input(graph, &wires.all)).get(&input)).flatten().copied().collect()
                    }
                };
                // One value that reaches a node twice through inputs without a name (`[x, x]`, a variadic parameter) is one wire
                // for an entry that does not number its place: the route is the route of each (spec 11).
                let numbers = entry.is_some_and(|entry| entry.place().is_some());
                let counted = |&(body, at): &(usize, usize)| -> Option<(usize, usize, Option<&str>)> {
                    let End::Node { node, terminal } = graph.bodies.get(body)?.wires.get(at)?.to else { return None };
                    let reader = graph.nodes.get(node)?;
                    let input = reader.inputs.get(terminal)?;
                    if input.place.is_some() {
                        return Some((body, node, Some(input.name.as_str())));
                    }
                    numbered(reader, terminal).then_some((body, node, None))
                };
                let one_wire = |found: &[(usize, usize)]| match found {
                    [] => false,
                    [_] => true,
                    [first, others @ ..] => !numbers && counted(first).is_some_and(|first| others.iter().all(|other| counted(other) == Some(first))),
                };
                // With several wires, an entry without a terminal designates the one that reaches an input without a name.
                if entry.is_none() && !one_wire(&found) {
                    found.retain(|&(body, at)| {
                        let Some(frame) = graph.bodies.get(body) else { return false };
                        match frame.wires.get(at).map(|wire| wire.to) {
                            Some(End::Node { node, terminal }) => graph
                                .nodes
                                .get(node)
                                .is_some_and(|node| node.inputs.get(terminal).is_some_and(|input| input.name.is_empty()) || numbered(node, terminal)),
                            // An output of the function has no input to name.
                            Some(End::Right(right)) => body == 0 || frame.right.get(right).is_some_and(|terminal| terminal.edge != Edge::Register),
                            _ => false,
                        }
                    });
                }
                // One value given twice to one `yield`, once by a second name, is one wire for `check`: the one that shows the name written.
                if !one_wire(&found) {
                    let written = self.names.resolve(from.node.name);
                    found.retain(|&(body, at)| {
                        graph.bodies.get(body).and_then(|frame| frame.wires.get(at)).is_some_and(|wire| wire.name.split('.').next() == Some(written))
                    });
                }
                if !one_wire(&found) {
                    found.clear();
                }
                found
            });
            if found.len() > 1 {
                let spread = if several { &mut shared_spread } else { &mut spread };
                *spread = spread.saturating_add(found.len().saturating_mul(points.len()));
                if *spread > SPREAD_POINTS {
                    continue;
                }
            }
            for one in found.iter().copied() {
                vias.insert(one, points.clone());
            }
        }
        vias
    }

    /// The fields of each struct that a wire of the graph carries from where it starts, an output of a node or a value that
    /// a frame gives its body, as `check` lists them, three levels down: what the window offers (notation 2.7). At most
    /// [`MOST_DRAWN_FIELDS`] in all, a path longer than [`LONGEST_FIELD_PATH`] bytes left out, since no gesture could
    /// write it, and each type cut as a text is.
    pub(crate) fn fields(&self, graph: &Graph<'_>) -> HashMap<TyId, Vec<FieldType>> {
        let of_nodes = graph.nodes.iter().flat_map(|node| &node.outputs).map(|terminal| terminal.ty);
        let of_frames = graph.bodies.iter().flat_map(|body| &body.left).map(|terminal| terminal.terminal.ty);
        let mut found: HashMap<TyId, Vec<FieldType>> = HashMap::new();
        let mut room = MOST_DRAWN_FIELDS;
        for ty in of_nodes.chain(of_frames) {
            if room == 0 {
                break;
            }
            if found.contains_key(&ty) || self.types().has_error(ty) {
                continue;
            }
            let mut fields = Vec::new();
            for field in self.checked.fields_of(ty).list {
                if fields.len() >= room {
                    break;
                }
                let length = field.path.iter().map(|name| self.names.resolve(*name).len() + 1).sum::<usize>();
                if length > LONGEST_FIELD_PATH {
                    continue;
                }
                let text = self.own_id.map_or_else(String::new, |own| cut_text(&self.types().display(field.ty, own, self.names)).into_owned());
                fields.push(FieldType {
                    path: field.path.iter().map(|name| self.names.resolve(*name)).collect::<Vec<_>>().join("."),
                    ty: field.ty,
                    text,
                    family: family(self.types(), &self.checked.libraries, field.ty, &self.holds),
                });
            }
            room -= fields.len();
            found.insert(ty, fields);
        }
        found.retain(|_, fields| !fields.is_empty());
        found
    }

    /// The type of each value of the graph, from where its wire starts, by the text that a trace compares: what the tooltip of a
    /// value reads it against (notation 6.1).
    pub(crate) fn value_types(&self, graph: &Graph<'_>) -> Types {
        let Some(own) = self.own_id else { return Types::default() };
        let of_nodes = graph.nodes.iter().flat_map(|node| &node.outputs);
        let of_frames = graph.bodies.iter().flat_map(|body| &body.left).map(|terminal| &terminal.terminal);
        let wires = of_nodes.clone().chain(of_frames).map(|terminal| (terminal.ty_text.as_str(), terminal.ty));
        // The same type, its units spelled otherwise by the trace; not that of a value before its conversion.
        let traced = of_nodes.filter_map(|terminal| {
            let traced = terminal.seldom().traced.as_deref()?;
            (with_named_units(traced) == with_named_units(&terminal.ty_text)).then_some((traced, terminal.ty))
        });
        Types::of(self.types(), &self.checked.libraries, (own, self.names), wires.chain(traced))
    }

    /// The pills on the wires, of what stands on each ([`Wire::way`]).
    fn pills(&self, graph: &Graph<'_>) -> HashMap<(usize, usize), Pill> {
        let mut pills = HashMap::new();
        // The paths that each type has, for the fields that none of them is.
        let mut known: HashMap<TyId, HashSet<String>> = HashMap::new();
        let nothing = Way::default();
        for (body, frame) in graph.bodies.iter().enumerate() {
            for (index, wire) in frame.wires.iter().enumerate() {
                let way = wire.way.as_deref().unwrap_or(&nothing);
                let conversion = way.conversion.map(|(from, to)| self.conversion(from, to));
                let reader = match wire.to {
                    End::Node { node, terminal } => Some((node, terminal)),
                    _ => None,
                };
                // The input that it goes to, by its name when what the node calls has no such input: an array written there says it itself.
                let no_input = reader
                    .and_then(|(node, terminal)| graph.nodes.get(node)?.inputs.get(terminal))
                    .filter(|input| input.constant.is_none())
                    .and_then(|input| input.seldom().not_an_input.as_ref())
                    .map(|name| format!("{name}:"));
                let parts = [no_input.as_deref().unwrap_or_default(), &way.fields, conversion.as_ref().map_or("", |(shown, _)| shown)];
                let text = parts.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ");
                if text.is_empty() {
                    continue;
                }
                let field = (!way.fields.is_empty()).then(|| {
                    // At the edge of a structure, no line reads the value: it is that of the terminal.
                    let input = reader.and_then(|(node, terminal)| graph.nodes.get(node)?.inputs.get(terminal));
                    let ty = wire.read.map(|read| self.resolved().ty(read)).or(input.map(|input| input.ty)).unwrap_or(TyId::ERROR);
                    PillField {
                        path: way.fields.trim_start_matches('.').to_owned(),
                        family: (ty != TyId::ERROR).then(|| family(self.types(), &self.checked.libraries, ty, &self.holds)),
                        reader,
                    }
                });
                let unknown = no_input.is_some()
                    || field.as_ref().is_some_and(|field| field.family.is_none())
                        && start_type(graph, frame, &wire.from).filter(|&ty| !self.types().has_error(ty)).is_some_and(|ty| {
                            let fields = known.entry(ty).or_insert_with(|| {
                                let path =
                                    |field: &labcraft_check::Field| field.path.iter().map(|name| self.names.resolve(*name)).collect::<Vec<_>>();
                                self.checked.fields_of(ty).list.iter().map(|field| path(field).join(".")).collect()
                            });
                            !fields.contains(way.fields.trim_start_matches('.'))
                        });
                pills.insert((body, index), Pill { text, conversion: conversion.map(|(_, whole)| whole), field, unknown });
            }
        }
        pills
    }

    /// A conversion as its pill shows it, and whole (notation 4.2): a widening that keeps the value (`i16→i32`, `f32→f64`,
    /// the unit unchanged) shows the arrow alone; a change of scale shows the unit it arrives in (`→V` for `mV→V`), any
    /// other change the type it arrives in (`→f64[s]` for `duration→f64[s]`). The whole conversion goes to the tooltip.
    fn conversion(&self, from: TyId, to: TyId) -> (String, String) {
        let (a, b) = (unit(self.types(), from), unit(self.types(), to));
        let shape = |ty: TyId| match self.types().get(ty) {
            labcraft_types::Ty::Number { kind, .. } => Some(*kind),
            _ => None,
        };
        let written = |ty: TyId| self.own_id.map_or_else(String::new, |own| self.types().display(ty, own, self.names));
        let whole = format!("{}\u{2192}{}", written(from), written(to));
        let shown = match (shape(from), shape(to), &b) {
            (Some(_), Some(_), _) if a == b => "\u{2192}".to_owned(),
            (Some(x), Some(y), Some(unit)) if x == y => format!("\u{2192}{unit}"),
            _ => format!("\u{2192}{}", written(to)),
        };
        (shown, whole)
    }

    /// The entries of the `layout` section that place a node, enlarge it or set its view, by how they designate it (spec
    /// 11): a position in hundredths, from the top-left corner of the frame that holds the node, and a size.
    fn layout_entries(&self, file: &File) -> Vec<(Designation, Entry)> {
        let Some(layout) = &file.layout else { return Vec::new() };
        let coordinate = |numeral: &Numeral| coordinate(*numeral, self.names).map(|value| value * 100);
        let mut seen = HashSet::new();
        layout
            .items
            .iter()
            .filter_map(|item| match &item.kind {
                // A second entry for one node is `LC5007`: the first one counts.
                LayoutKind::Node { node, at, size, view } if seen.insert((node.is_label, node.name)) => {
                    let pair = |point: &labcraft_graph::Point| Some((coordinate(&point.x)?, coordinate(&point.y)?));
                    let (at, size) = (at.as_ref().and_then(pair), size.as_ref().and_then(pair));
                    Some(((node.is_label, node.name), (at, size, *view, self.file.source_map.span(item.id))))
                }
                _ => None,
            })
            .collect()
    }

    /// The `frame size` entry of the function and the `frame … size` entries of its structures (spec 11), in hundredths;
    /// a second entry for one frame is `LC5007`, and the first one counts.
    fn frame_entries(&self, file: &File) -> FrameEntries {
        let Some(layout) = &file.layout else { return (None, Vec::new()) };
        let coordinate = |numeral: &Numeral| coordinate(*numeral, self.names).map(|value| value * 100);
        let (mut function, mut seen, mut structures) = (None, HashSet::new(), Vec::new());
        for item in &layout.items {
            let LayoutKind::Frame { node, size } = &item.kind else { continue };
            let Some(size) = coordinate(&size.x).zip(coordinate(&size.y)) else { continue };
            match node {
                None => function = function.or(Some(size)),
                Some(node) if seen.insert((node.is_label, node.name)) => structures.push(((node.is_label, node.name), size)),
                Some(_) => {}
            }
        }
        (function, structures)
    }

    /// The `input x at y` and `output x at y` entries (spec 11), in hundredths; a second entry for one terminal is
    /// `LC5007`, and the first one counts. Of an input and an output of one name (R-2), each entry names its kind.
    fn terminal_entries(&self, file: &File, signature: &Signature) -> TerminalsAt {
        let mut found = TerminalsAt::default();
        let Some(layout) = &file.layout else { return found };
        // The place of each name in the signature, once: the first of a name, as the signature binds it.
        let (mut inputs, mut outputs): (HashMap<Name, usize>, HashMap<Name, usize>) = (HashMap::new(), HashMap::new());
        for (place, param) in signature.params.iter().enumerate() {
            inputs.entry(param.name).or_insert(place);
        }
        for (place, output) in signature.outputs.iter().enumerate() {
            outputs.entry(output.name).or_insert(place);
        }
        for item in &layout.items {
            let LayoutKind::Terminal { output, name, y } = &item.kind else { continue };
            let Some(height) = coordinate(*y, self.names).map(|value| value * 100) else { continue };
            let (place, list) = match output {
                false => (inputs.get(name).copied(), &mut found.left),
                true => (outputs.get(name).copied(), &mut found.right),
            };
            if let Some(place) = place {
                list.entry(place).or_insert(height);
            }
        }
        found
    }

    /// `docs/cli.md`, 4.3: the name of its line, its label, or `@12`.
    fn key(&self, statement: &Statement) -> String {
        match (first_name(statement), statement.label) {
            (Some(name), _) => self.text(name),
            (None, Some(label)) => format!("#{}", self.text(label.name)),
            (None, None) => format!("@{}", self.file.source_map.span(statement.id).map_or(0, |span| span.start.line)),
        }
    }

    /// The node of a line, `stable` its key ([`Node::stable`]); none for a line that draws none.
    fn node(&mut self, statement: &'a Statement, stable: String) -> Option<Node<'a>> {
        let (mut folded, mut has_a_hole) = (None, false);
        let (kind, inputs, outputs, always, after) = match &statement.kind {
            StatementKind::Binding { targets, value } => match value {
                Rhs::Call(call) => {
                    let call = self.call(call, statement, targets);
                    (call.0, call.1, call.2, call.3, call.4)
                }
                Rhs::Struct(lit) => {
                    folded = self.folded(lit, &stable);
                    has_a_hole = lit.fields.iter().any(|field| field.value.has_a_hole());
                    let (kind, inputs) = self.construction(lit, targets, folded == Some(true));
                    let outputs = vec![self.output_of(targets, 0, "value", None)];
                    (kind, inputs, outputs, false, false)
                }
                // An array of wires is a node with an input per element, as `ir` lowers it (decision of the owner, M0v
                // step 4); an array of constants stays a constant.
                Rhs::Operand(operand @ Operand::Array(_, values)) if !self.reads(operand).is_empty() => {
                    let inputs = values.iter().enumerate().map(|(index, value)| self.input(index.to_string(), value, None)).collect();
                    let kind = Kind::Construction { ty: ARRAY.to_owned(), library: None };
                    (kind, inputs, vec![self.output_of(targets, 0, "value", None)], false, false)
                }
                Rhs::Operand(operand) if is_constant(operand, self.resolved()) => {
                    let name = targets.first().map_or_else(String::new, |target| self.target_text(target));
                    let kind = Kind::Constant {
                        name,
                        value: self.constant(operand),
                        literal: self.literal(operand),
                        unnamed: false,
                        operand: Some(operand),
                        enlarged: None,
                        times_named: 0,
                        reader: None,
                        open_wire: false,
                    };
                    let own = targets.first().and_then(|target| self.own_output(target));
                    (kind, Vec::new(), vec![self.output_of(targets, 0, "value", own)], false, false)
                }
                Rhs::Operand(_) => return None,
                Rhs::Loop(_) | Rhs::For(_) | Rhs::Match(_) | Rhs::Handle(_) | Rhs::Events(_) => {
                    let (kind, inputs, outputs) = self.structure(value, targets);
                    (kind, inputs, outputs, false, false)
                }
            },
            StatementKind::Call(call) => {
                let call = self.call(call, statement, &[]);
                (call.0, call.1, call.2, call.3, call.4)
            }
            StatementKind::Gather(_, _) | StatementKind::Until(_) => return None,
        };
        let per_value = match (&kind, &statement.kind) {
            (Kind::Construction { ty, .. }, _) if ty == ARRAY => Some(PerValue::Array),
            (_, StatementKind::Binding { value: Rhs::Call(call), .. } | StatementKind::Call(call)) => self.variadic_of(call),
            _ => None,
        };
        Some(Node {
            kind,
            key: self.key(statement),
            alone: false,
            stable,
            folded,
            has_a_hole,
            body: 0,
            statement: statement.id,
            line: self.file.source_map.span(statement.id).map_or(0, |span| span.start.line),
            bodies: Vec::new(),
            at: None,
            placed_by: None,
            size: None,
            label: statement.label.map(|label| format!("#{}", self.text(label.name))),
            always,
            after,
            unknown: self.unknown_on_the_face(statement),
            unknown_after: self.unknown_after(statement),
            standard: false,
            per_value,
            view: None,
            inputs,
            outputs,
            values: match &statement.kind {
                StatementKind::Binding { targets, .. } => targets
                    .iter()
                    .map(|target| match target {
                        Target::Name(_, name) => Some(self.names.resolve(*name).to_owned()),
                        Target::Next(_, name) => Some(format!("next.{}", self.names.resolve(*name))),
                        Target::Skip(_) => None,
                    })
                    .collect(),
                _ => Vec::new(),
            },
        })
    }

    /// Whether an operand writes a name that `check` does not know: a value, a variant, a function, a unit.
    fn is_unknown(&self, operand: &Operand) -> bool {
        match operand {
            Operand::Path(path) => self.resolved().of(path.id) == Meaning::None,
            Operand::Number(_, _, unit) => unit.as_ref().is_some_and(|unit| self.is_unknown_unit(unit)),
            // `[V/s]` can only be a unit, written where a value goes.
            Operand::Bracket(id, unit) => {
                let named = matches!(unit.first, UnitTerm::Named { exponent: None, .. }) && unit.rest.is_empty();
                named && self.resolved().of(*id) == Meaning::None
            }
            Operand::Array(_, values) => values.iter().any(|value| self.is_unknown(value)),
            Operand::Text(..) | Operand::Bool(..) | Operand::None(_) | Operand::Hole(_) => false,
        }
    }

    fn is_unknown_unit(&self, unit: &UnitExpr) -> bool {
        matches!(unit_of(unit, self.names), Err(UnitError::Unknown(_)))
    }

    fn unit_in_brackets(&self, unit: &UnitExpr) -> String {
        format!("[{}]", cut_text(&labcraft_format::write_unit(unit, self.names, CONSTANT_BYTES)))
    }

    /// What the face of the node of a line shows that `check` does not know ([`Node::unknown`]).
    fn unknown_on_the_face(&self, statement: &Statement) -> Option<Unknown> {
        let call = match &statement.kind {
            StatementKind::Binding { value: Rhs::Struct(lit), .. } => {
                return (self.resolved().of(lit.id) == Meaning::None).then_some(Unknown::Callee);
            }
            StatementKind::Call(call) | StatementKind::Binding { value: Rhs::Call(call), .. } => call,
            _ => return None,
        };
        let resolved = self.resolved().call(call.id);
        let part = match resolved.map_or(Meaning::None, |resolved| resolved.callee) {
            Meaning::None => return Some(Unknown::Callee),
            Meaning::Primitive { library: PrimitiveLibrary::Ui, .. } => match call.args.first() {
                Some(Arg::Value { value: Operand::Path(path), .. }) => self.resolved().of(path.id) == Meaning::None,
                _ => false,
            },
            Meaning::Primitive { library: PrimitiveLibrary::Queue | PrimitiveLibrary::Notifier, .. } => {
                resolved.is_some_and(|resolved| resolved.type_args.iter().any(|&ty| self.types().has_error(ty)))
            }
            Meaning::Primitive { library: PrimitiveLibrary::Core, .. } => call.args.iter().any(|arg| match arg {
                Arg::Value { value: Operand::Bracket(id, unit), .. } => self.resolved().of(*id) == Meaning::Unit && self.is_unknown_unit(unit),
                _ => false,
            }),
            _ => false,
        };
        part.then_some(Unknown::Part)
    }

    /// What the `after:` of a line names that `check` does not know ([`Node::unknown_after`]).
    fn unknown_after(&self, statement: &Statement) -> Option<String> {
        let (StatementKind::Call(call) | StatementKind::Binding { value: Rhs::Call(call), .. }) = &statement.kind else { return None };
        let refs = call.args.iter().flat_map(|arg| match arg {
            Arg::After { refs, .. } => refs.as_slice(),
            Arg::Value { .. } => &[],
        });
        let names: Vec<String> = refs
            .filter_map(|reference| match reference {
                OrderRef::Value(Operand::Path(path)) if self.resolved().of(path.id) == Meaning::None => Some(path_text(path, self.names)),
                OrderRef::Label(label) if self.resolved().of(label.id) == Meaning::None => Some(format!("#{}", self.text(label.name))),
                _ => None,
            })
            .collect();
        (!names.is_empty()).then(|| cut_text(&names.join(", ")).into_owned())
    }

    fn target_text(&self, target: &Target) -> String {
        match target {
            Target::Name(_, name) => self.text(*name),
            Target::Next(_, name) => format!("next {}", self.text(*name)),
            Target::Skip(_) => "_".to_owned(),
        }
    }

    /// How the signature spells the units of the output of the function that a target binds; none for another target.
    fn own_output(&self, target: &Target) -> Option<Spelled<'a>> {
        let Target::Name(id, _) = target else { return None };
        let Meaning::Value(output) = self.resolved().of(*id) else { return None };
        self.own_values.get(&output).map(|own| own.spelled)
    }

    /// Shows the units of a terminal as `spelled` has them, when it is of that type: the text follows the name that is shown (spec 3.3).
    fn spell(&self, terminal: &mut Terminal, spelled: Option<Spelled<'_>>) {
        let (Some(spelling), Some(own)) = (of_type(spelled, terminal.ty), self.own_id) else { return };
        if let Some(unit) = spelling.unit() {
            terminal.unit = Some(cut_text(unit).into_owned());
        }
        terminal.ty_text = self.types().display_as(terminal.ty, Some(spelling), own, self.names);
    }

    /// The output of a line that makes one value. `spelled`: how what the terminal names spells its units.
    fn output_of(&self, targets: &[Target], index: usize, name: &str, spelled: Option<Spelled<'_>>) -> Terminal {
        let (ty, ignored, id) = match targets.get(index) {
            Some(Target::Name(id, _) | Target::Next(id, _)) => (self.resolved().ty(*id), false, Some(*id)),
            Some(Target::Skip(id)) => (self.resolved().ty(*id), true, Some(*id)),
            None => (TyId::ERROR, false, None),
        };
        let mut terminal = self.terminal(name.to_owned(), ty, None, ignored);
        self.spell(&mut terminal, spelled);
        let (Some(id), Some(own)) = (id, self.own_id) else { return terminal };
        // A name of a body is no output of the function, though one can have its name.
        let bound = targets.get(index).and_then(|target| self.own_output(target));
        if let Some(&(from, _)) = self.conversions.get(&id) {
            terminal.seldom_mut().traced = Some(self.types().display(from, own, self.names));
        } else if of_type(bound, ty) != of_type(spelled, ty) {
            terminal.seldom_mut().traced = Some(self.types().display_as(ty, of_type(bound, ty), own, self.names));
        }
        terminal
    }

    fn terminal(&self, name: String, ty: TyId, constant: Option<Constant>, ignored: bool) -> Terminal {
        Terminal {
            name,
            ty,
            family: family(self.types(), &self.checked.libraries, ty, &self.holds),
            unit: unit(self.types(), ty),
            constant: constant.map(Box::new),
            ignored,
            reads: Vec::new(),
            ty_text: self.own_id.map_or_else(String::new, |own| self.types().display(ty, own, self.names)),
            place: None,
            expects: Expects::Type,
            seldom: None,
        }
    }

    /// The variadic parameter of the function that the call calls, by its name (spec 5.4); none when it has none.
    fn variadic_of(&mut self, call: &Call) -> Option<PerValue> {
        let callee = self.resolved().call(call.id).map_or(Meaning::None, |resolved| resolved.callee);
        if !matches!(callee, Meaning::Function { .. } | Meaning::Primitive { .. }) {
            return None;
        }
        self.callee(callee).variadic()
    }

    /// A call: its kind, its inputs and outputs in signature order, `always`, `after:`.
    #[allow(clippy::type_complexity)]
    fn call(&mut self, call: &'a Call, statement: &Statement, targets: &[Target]) -> (Kind<'a>, Vec<Terminal>, Vec<Terminal>, bool, bool) {
        let resolved = self.resolved().call(call.id);
        let callee = resolved.map_or(Meaning::None, |resolved| resolved.callee);
        let wiring = |index: usize| resolved.and_then(|resolved| resolved.terminals.get(index)).copied();
        let after = call.args.iter().any(|arg| matches!(arg, Arg::After { .. }));
        let qualified = cut_text(&path_text(&call.callee, self.names)).into_owned();
        let short = cut_text(self.names.resolve(call.callee.rest.last().copied().unwrap_or(call.callee.first))).into_owned();
        let signature = self.callee(callee);
        if let Meaning::Variant { ty, variant } = callee {
            let (type_name, band) = self.type_name(ty);
            let kind = Kind::Variant { ty: type_name, variant: self.text(variant), library: band };
            let inputs = self.inputs(call, &signature, &wiring);
            return (kind, inputs, vec![self.output_of(targets, 0, "value", None)], false, after);
        }
        let inputs = self.inputs(call, &signature, &wiring);
        // Outputs: one per name of the signature, typed by what the line binds, or by what a call written alone gives.
        let alone = self.resolved().outputs_of(statement.id);
        // A call written alone has the outputs that `check` gives it: those of its callee, `core.call` those of the function it calls.
        let count = signature.outputs.len().max(targets.len()).max(if targets.is_empty() { alone.len() } else { 0 });
        let mut outputs: Vec<Terminal> = (0..count)
            .map(|index| {
                let name = signature.outputs.get(index).cloned().unwrap_or_else(|| index.to_string());
                if targets.is_empty() {
                    let ty = alone.get(index).copied().unwrap_or(TyId::ERROR);
                    let mut terminal = self.terminal(name, ty, None, true);
                    self.spell(&mut terminal, signature.output_spelled(index));
                    terminal
                } else {
                    self.output_of(targets, index, &name, signature.output_spelled(index))
                }
            })
            .collect();
        // The unit that `with_unit` gives its result, when it is not in the table: the type of the result cannot say it.
        if let (Some("unit"), "with_unit", Some(unit), [result]) = (signature.glyph, short.as_str(), self.unit_operand(call), outputs.as_mut_slice())
            && self.is_unknown_unit(unit)
        {
            result.seldom_mut().unknown_type = Some(self.unit_in_brackets(unit));
        }
        let written: Vec<String> =
            call.type_args.iter().map(|ty| cut_text(&labcraft_format::write_type(ty, self.names, CONSTANT_BYTES)).into_owned()).collect();
        let kind = match callee {
            Meaning::Primitive { library: PrimitiveLibrary::Ui, .. } => {
                let (element, shown_by) = call
                    .args
                    .iter()
                    .find_map(|arg| match arg {
                        // An element that is not on the panel by its name too.
                        Arg::Value { value: Operand::Path(path), .. } => {
                            let kind = match self.resolved().of(path.id) {
                                Meaning::Element(element) => self.kind_of_element(element),
                                Meaning::None => None,
                                _ => return None,
                            };
                            Some((cut_text(&path_text(path, self.names)).into_owned(), kind))
                        }
                        _ => None,
                    })
                    .unwrap_or_default();
                let types = TypeArgs { variables: signature.variables, written };
                Kind::Ui { operation: short.clone(), element, shown_by, block: signature.block.clone(), types }
            }
            _ => {
                let channel = matches!(callee, Meaning::Primitive { library: PrimitiveLibrary::Queue | PrimitiveLibrary::Notifier, .. });
                let glyph = match (signature.glyph, short.as_str()) {
                    // The value goes into the unit, or comes out of it as a bare number (notation 3.2).
                    (Some("unit"), "unitless") => self.unit_arg(call).map(|unit| Glyph::Unit(format!("{unit}\u{2192}"))),
                    (Some("unit"), _) => self.unit_arg(call).map(|unit| Glyph::Unit(format!("\u{2192}{unit}"))),
                    (Some(sign), _) => Some(Glyph::Sign(sign)),
                    // The type argument of `queue.new` and `notifier.new`, written under its icon (spec A.5, notation 3.2).
                    (None, "new") if channel => call
                        .type_args
                        .first()
                        .map(|ty| Glyph::Unit(cut_text(&labcraft_format::write_type(ty, self.names, CONSTANT_BYTES)).into_owned())),
                    (None, _) => None,
                };
                // A primitive whose glyph does not read (a unit that is not written) has the ordinary block.
                let block = if signature.glyph.is_some() && glyph.is_none() { None } else { signature.block.clone() };
                // The library that the text names, when nothing says what the call is.
                let library = || match callee {
                    Meaning::None => qualified.rsplit_once('.').map(|(library, _)| library.to_owned()),
                    _ => None,
                };
                Kind::Call {
                    library: signature.band.clone().or_else(library),
                    qualified,
                    short,
                    glyph,
                    icon: signature.icon,
                    block,
                    file: signature.file.clone(),
                    opens: signature.opens.clone(),
                    primitive: signature.primitive,
                    types: TypeArgs { variables: signature.variables, written },
                    category: signature.category.map(|(position, param)| {
                        let given = call.args.iter().enumerate().find_map(|(index, arg)| match (arg, wiring(index)) {
                            (Arg::Value { value, .. }, Some(Wiring::Param(at))) if at as usize == position => Some(value),
                            _ => None,
                        });
                        (param, given.map_or_else(Constant::hole, |operand| self.constant(operand)))
                    }),
                }
            }
        };
        (kind, inputs, outputs, signature.always, after)
    }

    /// What a call needs of its callee, worked out on the first call to it.
    fn callee(&mut self, callee: Meaning) -> Rc<Callee<'a>> {
        let key = match callee {
            Meaning::Function { library, name } => Some(CalleeKey::Function(library, name)),
            Meaning::Primitive { library, name } => Some(CalleeKey::Primitive(library, name)),
            Meaning::Variant { ty, variant } => Some(CalleeKey::Variant(ty, variant)),
            _ => None,
        };
        if let Some(found) = key.and_then(|key| self.callees.get(&key)) {
            return Rc::clone(found);
        }
        let made = Rc::new(self.make_callee(callee));
        if let Some(key) = key {
            self.callees.insert(key, Rc::clone(&made));
        }
        made
    }

    fn make_callee(&self, callee: Meaning) -> Callee<'a> {
        let mut found = Callee {
            params: Vec::new(),
            wires: Vec::new(),
            outputs: Vec::new(),
            spellings: Vec::new(),
            band: None,
            always: false,
            glyph: None,
            icon: None,
            block: None,
            file: None,
            primitive: None,
            opens: String::new(),
            template: None,
            open: false,
            category: None,
            variables: &[],
        };
        // The parameters: name, whether it is a wire at all (not a unit, a category, an element), its type or its family.
        match callee {
            Meaning::Function { library, name } => {
                let declared = self.checked.libraries.get(library as usize);
                let function = declared.and_then(|declared| declared.functions.get(&name));
                if let Some(function) = function {
                    found.params = function
                        .params
                        .iter()
                        .enumerate()
                        .map(|(position, param)| Param {
                            name: self.text(param.name),
                            is_wire: true,
                            element: param.element,
                            ty: Some(param.ty),
                            spelling: function.param_spelling(position).cloned(),
                            family: None,
                            variadic: param.variadic,
                            ty_text: None,
                            fixed: false,
                            takes: None,
                            default: function.defaults.get(position).cloned().flatten(),
                        })
                        .collect();
                    found.outputs = function.outputs.iter().map(|output| self.text(output.name)).collect();
                    let outputs = function.outputs.iter().enumerate();
                    found.spellings = outputs.map(|(at, output)| Some((output.ty, Arc::clone(function.output_spelling(at)?)))).collect();
                }
                found.band = declared
                    .map(|declared| declared.name.as_str())
                    .filter(|name| !name.is_empty() && *name != self.own)
                    .map(|name| cut_text(name).into_owned());
                found.always = declared.is_some_and(|declared| declared.always.contains(&name));
                // From its file when it is kept, otherwise from the declaration, which holds the icon of a file that is not.
                // An icon that `check` refuses, or one past the bounds of 11.1, gives way to the label, from whatever library.
                found.icon = function
                    .and_then(|function| {
                        function
                            .icon
                            .as_ref()
                            .or_else(|| function.file.and_then(|file| self.checked.files.get(file as usize)).and_then(|file| file.file.icon.as_ref()))
                    })
                    .filter(|icon| labcraft_check::icon_refused(icon, self.names).is_none());
                found.file =
                    function.and_then(|function| function.file).and_then(|file| self.checked.files.get(file as usize)).map(|file| file.shown.clone());
                found.opens = declared
                    .filter(|declared| {
                        let read_only = declared.shipped || declared.linked.is_some();
                        (declared.checked && found.file.is_some()) || (read_only && function.is_some())
                    })
                    .map(|declared| {
                        let function = self.text(name);
                        if declared.name.is_empty() { function } else { format!("{}.{function}", declared.name) }
                    })
                    .unwrap_or_default();
                // The section of its file, as for its icon (spec 11.2).
                let section = function.and_then(|function| {
                    function.terminals.as_ref().or_else(|| {
                        function.file.and_then(|file| self.checked.files.get(file as usize)).and_then(|file| file.file.terminals.as_ref())
                    })
                });
                // Its outline, likewise (spec 11.4): a block with one is placed by the rules of 11.2, its section or none.
                let outline = function.and_then(|function| {
                    function
                        .outline
                        .as_ref()
                        .or_else(|| function.file.and_then(|file| self.checked.files.get(file as usize)).and_then(|file| file.file.outline.as_ref()))
                });
                // And the mask of its library (11.3), whose fields the sections take when they do not write their own.
                let mask = declared.map(|declared| &declared.mask).filter(|mask| !mask.says_nothing_of_blocks());
                // And the colour that the reader gives its library, in place of that of its mask (commands.md 9.7).
                let reader = declared
                    .filter(|_| !self.appearance.neutral_blocks)
                    .and_then(|declared| self.appearance.library_colors.get(&declared.name))
                    .copied();
                if let Some(function) = function
                    && (section.is_some() || outline.is_some() || mask.is_some() || reader.is_some())
                {
                    let inputs: Vec<Name> = function.params.iter().map(|param| param.name).collect();
                    let outputs: Vec<Name> = function.outputs.iter().map(|output| output.name).collect();
                    let optional = function
                        .params
                        .iter()
                        .zip(&function.defaults)
                        .filter(|(_, default)| default.is_some())
                        .map(|(param, _)| self.text(param.name))
                        .collect();
                    let mut block = Block::read(section, outline, mask, (&inputs, &outputs), self.names, optional);
                    if self.appearance.neutral_blocks {
                        block.colours = labcraft_format::block::Colours::default();
                    } else if let Some(colour) = reader {
                        // A function's own `color` stays: the section alone says whether it writes one.
                        let own = Block::read(section, None, None, (&inputs, &outputs), self.names, HashSet::new()).colours.color;
                        if own.is_none() {
                            block.colours.color = Some(colour);
                        }
                    }
                    // `template block` alone is the ordinary block.
                    if section.is_some() || block.outline.is_some() || mask.is_some() || reader.is_some() {
                        found.block = Some(Rc::new(block));
                    }
                }
            }
            Meaning::Primitive { library, name } => {
                if let Some(primitive) = primitive(library, self.names.resolve(name)) {
                    found.variables = primitive.variables.names;
                    found.category =
                        primitive.params.iter().enumerate().find(|(_, param)| param.kind == ParamKind::Category).map(|(at, param)| (at, param.name));
                    found.params = primitive
                        .params
                        .iter()
                        .map(|param| Param {
                            name: param.name.to_owned(),
                            is_wire: param.kind == ParamKind::Value,
                            element: false,
                            ty: None,
                            spelling: None,
                            family: Some(primitive_family(param.ty)),
                            variadic: param.variadic,
                            ty_text: Some(param.ty.text(primitive.variables.names)),
                            fixed: !matches!(
                                param.ty,
                                PrimitiveTy::Var(_)
                                    | PrimitiveTy::ArrayOf(_)
                                    | PrimitiveTy::Rows(_)
                                    | PrimitiveTy::Rectangle(_)
                                    | PrimitiveTy::QueueOf(_)
                                    | PrimitiveTy::NotifierOf(_)
                                    | PrimitiveTy::Function
                            ),
                            takes: Some(match param.ty {
                                _ if primitive.open && param.name == "template" => Expects::Never(TEMPLATE),
                                PrimitiveTy::Var(variable) => Expects::Variable { variable, bound: primitive.variables.bound },
                                PrimitiveTy::Texts | PrimitiveTy::U8s => Expects::Family(primitive_family(param.ty)),
                                PrimitiveTy::Bool
                                | PrimitiveTy::I32
                                | PrimitiveTy::F32
                                | PrimitiveTy::F64
                                | PrimitiveTy::U8
                                | PrimitiveTy::U16
                                | PrimitiveTy::I16
                                | PrimitiveTy::U32
                                | PrimitiveTy::I64
                                | PrimitiveTy::Text
                                | PrimitiveTy::Bytes
                                | PrimitiveTy::Timestamp
                                | PrimitiveTy::Duration
                                | PrimitiveTy::Error => Expects::Fixed(param.ty),
                                // An array of a type variable takes an array of as many dimensions; a function, a
                                // function.
                                PrimitiveTy::ArrayOf(_)
                                | PrimitiveTy::Rows(_)
                                | PrimitiveTy::Rectangle(_)
                                | PrimitiveTy::QueueOf(_)
                                | PrimitiveTy::NotifierOf(_)
                                | PrimitiveTy::Function => Expects::Family(primitive_family(param.ty)),
                                PrimitiveTy::None => Expects::Any,
                            }),
                            default: param.default.map(|default| default.text().to_owned()),
                        })
                        .collect();
                    found.open = primitive.open;
                    found.template = primitive.open.then(|| primitive.params.iter().position(|param| param.name == "template")).flatten();
                    found.outputs = primitive.outputs.map_or_else(Vec::new, |outputs| outputs.iter().map(|&output| output.to_owned()).collect());
                    found.always = primitive.always();
                }
                found.glyph = (library == PrimitiveLibrary::Core).then(|| sign_of(self.names.resolve(name))).flatten();
                found.primitive = Some(library);
                // Its block, from its file (spec A.1, A.2, A.5): the D of `core`, or the ordinary block of the other
                // libraries, drawn by the rules of every block.
                // Neutral for a reader who asks it (commands.md 9.7), as the block of a function; the colour of the D of
                // `core`, which has an outline, stays.
                found.block = labcraft_check::primitive_blocks::block(library, self.names.resolve(name)).map(|block| {
                    let mut block = block.clone();
                    if self.appearance.neutral_blocks && block.outline.is_none() {
                        block.colours = labcraft_format::block::Colours::default();
                    }
                    Rc::new(block)
                });
            }
            Meaning::Variant { ty, variant } => {
                found.params = self
                    .variant_values(ty, variant)
                    .iter()
                    .enumerate()
                    .map(|(index, &ty)| Param {
                        name: index.to_string(),
                        is_wire: true,
                        element: false,
                        ty: Some(ty),
                        spelling: None,
                        family: None,
                        variadic: false,
                        ty_text: None,
                        fixed: false,
                        takes: None,
                        default: None,
                    })
                    .collect();
            }
            _ => {}
        }
        found.wires = found.params.iter().enumerate().filter(|(_, param)| param.is_wire).map(|(position, _)| position).collect();
        found
    }

    /// The inputs of a call in the order of its parameters: an argument wired, or given as a constant; a variadic parameter
    /// gives one per argument; then the fields of the template of `string.format`, in its order, wired or not; an argument
    /// of no parameter nor field (what `core.call` passes) comes last. A parameter that no argument wires is still a
    /// terminal, a default or not (notation 3.2); a unit, a category or an element is no terminal. In time, the arguments,
    /// the parameters, which `LC4008` bounds, and the fields of the template.
    fn inputs(&self, call: &Call, callee: &Callee<'_>, wiring: &dyn Fn(usize) -> Option<Wiring>) -> Vec<Terminal> {
        // The arguments that a parameter takes, by its position then their own; the free ones, in their order.
        let mut wired: Vec<(usize, usize, &Operand)> = Vec::new();
        let mut free: Vec<(usize, Option<Name>, &Operand)> = Vec::new();
        for (index, arg) in call.args.iter().enumerate() {
            let Arg::Value { name, value, .. } = arg else { continue };
            match wiring(index) {
                Some(Wiring::Param(position)) => wired.push((position as usize, index, value)),
                Some(Wiring::Free) | None => free.push((index, *name, value)),
                Some(_) => {}
            }
        }
        wired.sort_by_key(|&(position, index, _)| (position, index));
        // The types that the call writes, one per type variable: the type of a parameter that is a variable, which nothing
        // else says where no wire enters.
        let written = self.resolved().call(call.id).map_or(&[][..], |resolved| &resolved.type_args);
        let written = if written.len() == callee.variables.len() { written } else { &[] };
        let written = |param: &Param| match param.takes {
            Some(Expects::Variable { variable, .. }) => written.get(variable).copied().filter(|&ty| !self.types().has_error(ty)),
            _ => None,
        };
        let mut inputs = Vec::new();
        let mut unwired = callee.wires.iter().copied().peekable();
        // The place of each value in its variadic parameter.
        let mut places: HashMap<usize, usize> = HashMap::new();
        // The place of each argument among those without a name, by which a command names it.
        let mut place = 0;
        let ranks: Vec<usize> = call
            .args
            .iter()
            .map(|arg| {
                let rank = place;
                place += usize::from(matches!(arg, Arg::Value { name: None, .. }));
                rank
            })
            .collect();
        let calls = self.resolved().call(call.id).map_or(Meaning::None, |resolved| resolved.callee);
        let names: LazyCell<HashSet<&str>, _> = LazyCell::new(|| callee.params.iter().map(|param| param.name.as_str()).collect());
        let unknown_name = |index: usize| {
            let Some(Arg::Value { name: Some(name), .. }) = call.args.get(index) else { return None };
            let name = self.text(*name);
            let known = match calls {
                Meaning::Function { .. } | Meaning::Primitive { .. } => callee.open || names.contains(name.as_str()),
                // The values of a variant have no name; nothing says what those of an unknown function are.
                other => !matches!(other, Meaning::Variant { .. }),
            };
            (!known).then_some(name)
        };
        for &(position, index, operand) in &wired {
            // The parameters that come before, and that no argument wires: a terminal each, so that the drawing shows
            // where (a missing one, which `check` says, or one with a default).
            while let Some(free) = unwired.next_if(|&free| free < position) {
                self.unwired(callee, free, &written, &mut inputs);
            }
            let _ = unwired.next_if_eq(&position);
            let Some(param) = callee.params.get(position) else {
                // A value of no parameter (one too many for a variant, which `check` says): still drawn, by its
                // position, so that the drawing shows where, as an argument too many for a function.
                let mut input = self.input(position.to_string(), operand, None);
                input.is_no_input(unknown_name(index));
                inputs.push(input);
                continue;
            };
            if param.is_wire {
                let ty = param.ty.or_else(|| written(param).filter(|_| self.reads(operand).is_empty()));
                let mut input = self.input(param.name.clone(), operand, ty);
                self.spell(&mut input, param.spelled());
                if param.element {
                    self.element_argument(&mut input, operand);
                }
                if let (true, Some(text)) = (param.fixed, &param.ty_text) {
                    input.ty_text.clone_from(text);
                }
                if let (None, Some(takes)) = (ty, param.takes) {
                    input.expects = takes;
                }
                if param.variadic {
                    let place = places.entry(position).or_insert(0);
                    input.place = Some(*place);
                    *place += 1;
                }
                input.is_no_input(unknown_name(index));
                inputs.push(input);
            }
        }
        for free in unwired {
            self.unwired(callee, free, &written, &mut inputs);
        }
        let Some(position) = callee.template else {
            // What `core.call` passes, an argument too many, of an unknown name or of an unknown callee, in its order.
            for (index, name, operand) in free {
                let name = name.map_or_else(|| ranks.get(index).copied().unwrap_or(index).to_string(), |name| self.text(name));
                let mut input = self.not_named(name, operand);
                if calls == Meaning::None {
                    // Nothing says what it takes: a wire goes where the text has one already.
                    input.expects = Expects::Any;
                }
                input.is_no_input(unknown_name(index));
                inputs.push(input);
            }
            return inputs;
        };
        // The template, found as `wire.connect` finds it: the argument at its place when given by position, or the first
        // named `template`; not a positional argument after a named one (`LC2104`), which `check` still binds.
        let template = call.args.iter().enumerate().find_map(|(index, arg)| match arg {
            Arg::Value { name: None, value, .. } if index == position => Some(value),
            Arg::Value { name: Some(name), value, .. } if self.names.resolve(*name) == "template" => Some(value),
            _ => None,
        });
        // Its fields, read as `wire.connect` reads them (R-12): a template that does not read has none, so that the
        // canvas offers no field that the command refuses.
        let mut fields = match template {
            Some(Operand::Text(_, text)) => labcraft_check::template_read(&read_escapes(text)).unwrap_or_default(),
            _ => Vec::new(),
        };
        // No more terminals than pass the budget of the drawing (`LC7002`): one more than its room, and the graph stops at
        // this node, whatever the number of fields.
        let room = usize::try_from(self.room).unwrap_or(usize::MAX).saturating_add(1).saturating_sub(inputs.len());
        fields.truncate(room);
        // Each field with the argument that gives it, the first of its name, found by its whole name: a template may have
        // many fields.
        let mut by_name: HashMap<&str, usize> = HashMap::with_capacity(free.len());
        for (at, &(_, name, _)) in free.iter().enumerate() {
            if let Some(name) = name {
                by_name.entry(self.names.resolve(name)).or_insert(at);
            }
        }
        // The names of the ports of the node, each once, as commands name them (commands.md 9.2).
        let mut ports: HashSet<String> = HashSet::new();
        let mut used = vec![false; free.len()];
        // Each field once, in the order of the template: a terminal each, wired or not, named after the field (spec 5.4,
        // N-6), which a wire or a constant gives by its name (commands.md 9.4).
        for field in fields {
            let given = by_name.get(field.as_str()).and_then(|&at| free.get(at).map(|&(_, _, operand)| (at, operand)));
            let (shown, cut) = shown_name(field);
            // Two fields that differ only after the cut are one terminal.
            if !ports.insert(shown.clone()) {
                continue;
            }
            let mut terminal = match given {
                Some((at, operand)) => {
                    if let Some(used) = used.get_mut(at) {
                        *used = true;
                    }
                    self.input(shown, operand, None)
                }
                None => self.field(shown),
            };
            if cut {
                terminal.expects = Expects::Never(TOO_LONG);
            }
            inputs.push(terminal);
        }
        // What no field names, in its order, which `check` refuses: one by its name still takes a wire, as `wire.connect`
        // gives it (commands.md 9.4), unless a port of the node already bears that name; one by its position takes none.
        for ((index, name, operand), used) in free.into_iter().zip(used) {
            if used {
                continue;
            }
            let Some(name) = name else {
                inputs.push(self.not_named(index.to_string(), operand));
                continue;
            };
            let (shown, cut) = shown_name(self.names.resolve(name).to_owned());
            let terminal = if cut {
                let mut terminal = self.input(shown, operand, None);
                terminal.expects = Expects::Never(TOO_LONG);
                terminal
            } else if ports.insert(shown.clone()) {
                self.input(shown, operand, None)
            } else {
                self.not_named(shown, operand)
            };
            inputs.push(terminal);
        }
        inputs
    }

    /// The argument of an element parameter (spec 10.1): the tag of the element that it names. A value or a constant there
    /// has its diagnostic, and is drawn as it is written.
    fn element_argument(&self, input: &mut Terminal, operand: &Operand) {
        if let Operand::Path(path) = operand
            && let meaning @ (Meaning::Element(_) | Meaning::None) = self.resolved().of(path.id)
        {
            input.constant = None;
            input.set_literal(None);
            // `limits.armed`, where `limits` is an element: a field (`LC5023`), not a name that nothing has.
            if meaning != Meaning::None || path.rest.is_empty() || !self.names_an_element(path.first) {
                let seldom = input.seldom_mut();
                seldom.element = Some(cut_text(&path_text(path, self.names)).into_owned());
                seldom.unknown_element = meaning == Meaning::None;
            }
        }
        input.expects = Expects::Never(ELEMENT);
    }

    /// The kind of an element of the panel (`numeric`); none for an element parameter, or a kind that spec 10 does not have.
    fn kind_of_element(&self, element: Id) -> Option<&'static str> {
        let kinds = || {
            let items = self.file.file.panel.iter().flat_map(|panel| &panel.items);
            items.filter_map(|item| Some((item.id, labcraft_types::panel::kind(self.names.resolve(item.kind))?.name))).collect()
        };
        self.kinds.get_or_init(kinds).get(&element).copied()
    }

    /// Whether the panel of the function has an element `name`, or the function an element parameter of that name.
    fn names_an_element(&self, name: Name) -> bool {
        let elements = || {
            let of_the_panel = self.file.file.panel.iter().flat_map(|panel| &panel.items).map(|item| item.name);
            let params = function_of(self.file).into_iter().flat_map(|function| &function.signature.params);
            of_the_panel.chain(params.filter(|param| param.element).map(|param| param.name)).collect()
        };
        self.elements.get_or_init(elements).contains(&name)
    }

    /// An argument that no parameter of the callee names, nor a field of its template: what `core.call` passes, one too
    /// many, one of an unknown name or of an unknown callee, a second one of a name. Drawn where the call gives it, it takes
    /// no wire.
    fn not_named(&self, name: String, operand: &Operand) -> Terminal {
        let mut input = self.input(name, operand, None);
        // It may be a unit: nothing says what goes there.
        if let Operand::Bracket(..) = operand {
            input.constant = Some(Box::new(Constant { text: self.constant_text(operand), form: Form::Folded }));
        }
        input.expects = Expects::Never("no parameter of the callee, nor a field of its template, names this argument: it takes no wire");
        input
    }

    /// The terminal of a field of a template that no argument gives yet: of no type until a value reaches it, and it takes
    /// any (spec 5.4). A hole, as a required input that the call leaves out.
    fn field(&self, name: String) -> Terminal {
        let mut terminal = self.terminal(name, TyId::ERROR, None, false);
        terminal.expects = Expects::Any;
        terminal.leave_out();
        terminal
    }

    /// A parameter that no argument wires: a terminal of its type, or of the one that the call writes (`written`), or of the
    /// family of its table for a primitive; a variadic parameter given no value has none, since it has the inputs that the
    /// call gives (notation 3.2). A required one is drawn as a hole (notation 2.5).
    fn unwired(&self, callee: &Callee<'_>, position: usize, written: &dyn Fn(&Param) -> Option<TyId>, inputs: &mut Vec<Terminal>) {
        let Some(param) = callee.params.get(position).filter(|param| !param.variadic) else { return };
        let mut terminal = self.of_param(param, param.ty.or_else(|| written(param)));
        if terminal.seldom().default.is_none() {
            terminal.leave_out();
        }
        inputs.push(terminal);
    }

    /// The terminal of a parameter that no argument wires: of the type `ty`, or of the family of its table for a primitive.
    fn of_param(&self, param: &Param, ty: Option<TyId>) -> Terminal {
        let mut terminal = self.terminal(param.name.clone(), ty.unwrap_or(TyId::ERROR), None, false);
        self.spell(&mut terminal, param.spelled());
        if let (None, Some(family)) = (ty, param.family) {
            terminal.family = family;
        }
        if let (None, Some(text)) = (ty, &param.ty_text) {
            terminal.ty_text.clone_from(text);
        }
        terminal.expects = match ty {
            Some(ty) if !self.types().has_error(ty) => Expects::Type,
            None => param.takes.unwrap_or(Expects::Any),
            Some(_) => Expects::Any,
        };
        if param.default.is_some() {
            terminal.seldom_mut().default.clone_from(&param.default);
        }
        if param.element {
            terminal.expects = Expects::Never(ELEMENT);
        }
        terminal
    }

    /// An input: its type is that of the parameter, when the signature gives one, so that the terminal shows its unit
    /// (notation 4.2), and otherwise that of what the call settles.
    fn input(&self, name: String, operand: &Operand, declared: Option<TyId>) -> Terminal {
        let ty = declared.filter(|ty| !self.types().has_error(*ty)).unwrap_or_else(|| self.resolved().ty(operand.id()));
        let constant = match operand {
            Operand::Path(path) => match self.resolved().of(path.id) {
                Meaning::Value(_) | Meaning::Element(_) => None,
                _ => Some(self.constant(operand)),
            },
            _ => Some(self.constant(operand)),
        };
        let literal = constant.as_ref().and_then(|_| self.literal(operand));
        let mut terminal = self.terminal(name, ty, constant, false);
        terminal.set_literal(literal);
        terminal.reads = self.reads(operand);
        terminal.set_in_parts(self.values_in(operand));
        // What the call settles is what it receives, not what it takes.
        if !declared.is_some_and(|ty| !self.types().has_error(ty)) {
            terminal.expects = Expects::Any;
        }
        terminal
    }

    /// The paths of an operand that read a value: a wire each.
    fn reads(&self, operand: &Operand) -> Vec<(Id, String)> {
        let mut found = Vec::new();
        let mut stack = vec![operand];
        while let Some(operand) = stack.pop() {
            match operand {
                Operand::Path(path) if matches!(self.resolved().of(path.id), Meaning::Value(_)) => {
                    found.push((path.id, cut_text(&path_text(path, self.names)).into_owned()));
                }
                Operand::Bracket(id, _) if matches!(self.resolved().of(*id), Meaning::ArrayOfValue(_)) => {
                    let text = write_operand(operand, self.names, CONSTANT_BYTES);
                    found.push((*id, cut_text(text.trim_start_matches('[').trim_end_matches(']')).into_owned()));
                }
                Operand::Array(_, values) => stack.extend(values.iter().rev()),
                _ => {}
            }
        }
        found
    }

    /// The values that the elements of the array `operand` read, for [`Seldom::in_parts`]. None for a path, which reads one value.
    fn values_in(&self, operand: &Operand) -> Vec<String> {
        if matches!(operand, Operand::Path(_)) { Vec::new() } else { values_of(&self.reads(operand)) }
    }

    /// A constant as the file writes it, escapes kept, for a field in place (notation 2.6), as [`whole`] says.
    fn literal(&self, operand: &Operand) -> Option<String> {
        whole(labcraft_format::write_operand(operand, self.names, LITERAL_BYTES))
    }

    /// Whether what stands before the last name of a path is a type of the library of the file, or of the library that it names.
    fn names_a_type(&self, path: &labcraft_graph::Path) -> bool {
        let (library, ty) = match path.rest.as_ref() {
            [_] => (self.own.to_owned(), path.first),
            [between @ .., ty, _] => {
                let names = std::iter::once(&path.first).chain(between).map(|name| self.names.resolve(*name));
                (names.collect::<Vec<_>>().join("."), *ty)
            }
            [] => return false,
        };
        self.checked.libraries.iter().any(|declared| declared.name == library && declared.types.contains_key(&ty))
    }

    /// An inline constant as the text writes it: a string in quotes with its escapes read, which the drawing shows by
    /// their signs (notation 2.3); the others in their canonical form.
    fn constant_text(&self, operand: &Operand) -> String {
        match operand {
            Operand::Text(_, text) => {
                let raw = text.char_indices().nth(CONSTANT_BYTES / 4).map_or(&**text, |(end, _)| text.get(..end).unwrap_or(text));
                let more = if raw.len() < text.len() { "\u{2026}" } else { "\"" };
                format!("\"{}{more}", read_escapes(raw))
            }
            // A value of an enumeration shows its variant alone: the terminal gives the type (notation 3.3), in an
            // array too. So does one that its type does not have, while a type that is not known is written.
            Operand::Path(path) if matches!(self.resolved().of(path.id), Meaning::Variant { .. }) || self.names_a_type(path) => {
                path.segments().last().map(|name| cut_text(self.names.resolve(name)).into_owned()).unwrap_or_default()
            }
            Operand::Array(_, values)
                if values
                    .iter()
                    .any(|value| matches!(value, Operand::Path(path) if matches!(self.resolved().of(path.id), Meaning::Variant { .. }))) =>
            {
                let mut text = String::from("[");
                for (index, value) in values.iter().enumerate() {
                    if index > 0 {
                        text.push_str(", ");
                    }
                    text.push_str(&self.constant_text(value));
                    if text.len() > CONSTANT_BYTES {
                        text.push('\u{2026}');
                        return text;
                    }
                }
                text.push(']');
                text
            }
            _ => write_operand(operand, self.names, CONSTANT_BYTES),
        }
    }

    /// A constant, as its text and as what its shape shows of its type (notation 2.7); what holds a name that `check` does not know
    /// as that alone (3.4).
    fn constant(&self, operand: &Operand) -> Constant {
        let text = self.constant_text(operand);
        if self.is_unknown(operand) {
            return Constant::unknown(text);
        }
        let form = match operand {
            Operand::Bool(_, on) => Form::Toggle(*on),
            Operand::Number(_, _, unit) => {
                let unit = unit.as_ref().map(|unit| labcraft_format::write_unit(unit, self.names, CONSTANT_BYTES));
                let value = unit.as_ref().and_then(|unit| text.strip_suffix(unit.as_str())).unwrap_or(&text).trim_end().to_owned();
                Form::Number { value, unit }
            }
            Operand::Text(..) => Form::Text(text.strip_prefix('"').map(|inner| inner.strip_suffix('"').unwrap_or(inner)).unwrap_or(&text).to_owned()),
            Operand::Path(_) | Operand::None(_) => Form::List,
            Operand::Array(_, values) => Form::Array {
                first: values.iter().take(constant::SHOWN_ELEMENTS).map(|value| self.constant_text(value)).collect(),
                count: values.len(),
            },
            Operand::Hole(_) => Form::Hole,
            Operand::Bracket(..) => Form::Folded,
        };
        Constant { text, form }
    }

    /// What a constant enlarged by hand shows (notation 2.7): its text whole, or the elements of as many lines as a box
    /// may have, which scroll in the window;
    /// none for another constant, whose size names nothing (`LC5004`).
    /// `ty`: the type of the constant, whose element type an array says, for the list of an element (notation 2.7).
    fn enlarged(&self, operand: &Operand, size: (i64, i64), ty: Option<TyId>) -> Option<Enlarged> {
        let content = match operand {
            Operand::Text(_, text) => Content::Text(read_escapes(text).into_owned()),
            Operand::Array(_, values) => {
                let (first, literals) =
                    values.iter().take(constant::MOST_LINES).map(|value| (self.constant(value), self.literal(value).unwrap_or_default())).unzip();
                let element = ty.and_then(|ty| match self.types().get(ty) {
                    Ty::Array { element, .. } => Some(*element),
                    _ => None,
                });
                let element_ty = element.zip(self.own_id).map(|(element, own)| self.types().display(element, own, self.names)).unwrap_or_default();
                Content::Array { first, count: values.len(), literals, element_ty }
            }
            _ => return None,
        };
        Some(Enlarged { size, content })
    }

    /// The unit that `with_unit` or `unitless` takes, as written, without its brackets.
    fn unit_arg(&self, call: &Call) -> Option<String> {
        self.unit_operand(call).map(|unit| labcraft_format::write_unit(unit, self.names, CONSTANT_BYTES))
    }

    fn unit_operand<'c>(&self, call: &'c Call) -> Option<&'c UnitExpr> {
        call.args.iter().find_map(|arg| match arg {
            Arg::Value { value: Operand::Bracket(_, unit), .. } => Some(&**unit),
            _ => None,
        })
    }

    /// Whether the construction of key `stable` is folded, as [`Node::folded`] says: the viewer folds it by default when every
    /// field is a constant (notation 3.1). `is_constant` says yes to a hole and to every array, also to one that has a hole or
    /// reads a value.
    fn folded(&self, lit: &StructLit, stable: &str) -> Option<bool> {
        let view = self.folding?;
        let constant = |operand: &Operand| {
            is_constant(operand, self.resolved()) && !operand.has_a_hole() && !self.is_unknown(operand) && self.reads(operand).is_empty()
        };
        lit.fields.iter().all(|field| constant(&field.value)).then(|| !view.unfolded.contains(stable) && !view.kept_open.contains(stable))
    }

    /// A construction: `folded`, a small node with no input (notation 3.1), otherwise one input per field, in the order the
    /// type declares them.
    fn construction(&self, lit: &StructLit, targets: &[Target], folded: bool) -> (Kind<'a>, Vec<Terminal>) {
        let ty = match self.resolved().of(lit.id) {
            Meaning::Type(ty) => ty,
            _ => self.resolved().ty(lit.id),
        };
        let (type_name, band) = match self.resolved().of(lit.id) {
            Meaning::Type(ty) => self.type_name(ty),
            _ => (cut_text(&path_text(&lit.path, self.names)).into_owned(), None),
        };
        if folded {
            let name = targets.first().map_or_else(String::new, |target| self.target_text(target));
            let form = if self.resolved().of(lit.id) == Meaning::None { Form::Unknown } else { Form::Folded };
            let value = Constant { text: format!("{type_name} {{\u{2026}}}"), form };
            let kind = Kind::Constant {
                name,
                value,
                literal: None,
                unnamed: false,
                operand: None,
                enlarged: None,
                times_named: 0,
                reader: None,
                open_wire: false,
            };
            return (kind, Vec::new());
        }
        let declared: Vec<Name> = match self.types().get(definition(self.types(), &self.checked.libraries, ty)) {
            Ty::Struct(fields) => fields.iter().map(|(name, _)| *name).collect(),
            _ => Vec::new(),
        };
        let mut fields: Vec<&labcraft_graph::FieldInit> = lit.fields.iter().collect();
        let place: HashMap<Name, usize> = declared.iter().enumerate().rev().map(|(position, name)| (*name, position)).collect();
        if !place.is_empty() {
            fields.sort_by_key(|field| place.get(&field.name).copied().unwrap_or(usize::MAX));
        }
        let inputs = fields
            .iter()
            .map(|field| {
                let mut input = self.input(self.text(field.name), &field.value, None);
                input.is_no_input((!place.is_empty() && !place.contains_key(&field.name)).then(|| self.text(field.name)));
                input
            })
            .collect();
        (Kind::Construction { ty: type_name, library: band }, inputs)
    }

    /// The name of a declared type without its library, and that library for the band when it is another one.
    fn type_name(&self, ty: TyId) -> (String, Option<String>) {
        match self.types().get(ty) {
            Ty::Named { library, name } => {
                let band = library_named(&self.checked.libraries, *library)
                    .map(|declared| declared.name.as_str())
                    .filter(|name| !name.is_empty() && *name != self.own)
                    .map(|name| cut_text(name).into_owned());
                (self.text(*name), band)
            }
            _ => (self.own_id.map_or_else(String::new, |own| self.types().display(ty, own, self.names)), None),
        }
    }

    fn variant_values(&self, ty: TyId, variant: Name) -> Vec<TyId> {
        match self.types().get(definition(self.types(), &self.checked.libraries, ty)) {
            Ty::Enum(variants) => variants.iter().find(|candidate| candidate.name == variant).map_or_else(Vec::new, |found| found.values.clone()),
            _ => Vec::new(),
        }
    }
}

/// A parameter of what a call calls: whether it is a wire at all (not a unit, a category or an element), its type when
/// the signature gives one that does not depend on the call, and for a primitive, which has no type before the call, the
/// family of its table; whether it is variadic.
struct Param {
    name: String,
    is_wire: bool,
    /// An element parameter (spec 10.1): its terminal takes the tag of an element, never a wire.
    element: bool,
    ty: Option<TyId>,
    /// How the signature spells the units of that type, where that says more than their names (spec 3.3).
    spelling: Option<Arc<Spelling>>,
    family: Option<Family>,
    variadic: bool,
    /// The type of a parameter of a primitive, as appendix A writes it (`duration`, `[T]`).
    ty_text: Option<String>,
    /// Whether that type has no type variable: the tooltip says it even when an argument wires the parameter, rather
    /// than the type that the call settles (`duration` rather than `f64[s]`).
    fixed: bool,
    /// What a parameter of a primitive takes; none for a declared parameter.
    takes: Option<Expects>,
    default: Option<String>,
}

impl Param {
    fn spelled(&self) -> Option<Spelled<'_>> {
        Some((self.ty?, self.spelling.as_deref()?))
    }
}

/// What the template of a `string.format` says to a wire (spec 5.4): [`crate::Port::is_template`] knows it by this.
pub(crate) const TEMPLATE: &str = "the template of `string.format` takes only text written in it, never a wire (spec 5.4)";

/// What the terminal of an element parameter says to a wire (spec 10.1).
pub(crate) const ELEMENT: &str = "an element parameter takes an element of the panel, written by its name, not a wire (10.1)";

/// What an argument of a name that the callee does not have says (notation 3.4): [`crate::Port::is_no_input`] knows it by this.
pub(crate) const NO_INPUT: &str = "the callee has no input of this name: it takes no wire and no other constant";

/// What the source of an arm of an `events` says to a wire (commands.md 9.2).
pub(crate) const SOURCE: &str = "the source of an arm is written in the arm: a double-click on its tab, or the context menu, changes it";

/// What a port whose name the drawing cut says: no command can name it (commands.md 9.2).
const TOO_LONG: &str = "its name is longer than the drawing shows, so no command names it: it takes no wire";

/// A name as the drawing shows it, cut as every text is, and whether it was cut.
fn shown_name(name: String) -> (String, bool) {
    match cut_text(&name) {
        std::borrow::Cow::Borrowed(_) => (name, false),
        std::borrow::Cow::Owned(cut) => (cut, true),
    }
}

/// The family of a parameter of a primitive, as its table gives it (spec appendix A): what a terminal that no argument
/// wires shows, so that an `err` left to its default is the `err` of its line (notation 3.1).
fn primitive_family(ty: PrimitiveTy) -> Family {
    let (base, dimensions) = match ty {
        PrimitiveTy::Bool => (Base::Bool, 0),
        PrimitiveTy::I32
        | PrimitiveTy::F32
        | PrimitiveTy::F64
        | PrimitiveTy::U8
        | PrimitiveTy::U16
        | PrimitiveTy::I16
        | PrimitiveTy::U32
        | PrimitiveTy::I64
        | PrimitiveTy::Timestamp
        | PrimitiveTy::Duration => (Base::Number, 0),
        // `bytes` is drawn as text is (`family`).
        PrimitiveTy::Text | PrimitiveTy::Bytes => (Base::Text, 0),
        PrimitiveTy::Texts => (Base::Text, 1),
        PrimitiveTy::U8s => (Base::Number, 1),
        PrimitiveTy::Error => return Family::ERROR,
        PrimitiveTy::Function => (Base::Function, 0),
        PrimitiveTy::ArrayOf(_) => (Base::Unknown, 1),
        PrimitiveTy::Rows(_) | PrimitiveTy::Rectangle(_) => (Base::Unknown, 2),
        PrimitiveTy::QueueOf(_) => (Base::Queue, 0),
        PrimitiveTy::NotifierOf(_) => (Base::Notifier, 0),
        PrimitiveTy::Var(_) | PrimitiveTy::None => (Base::Unknown, 0),
    };
    Family { base, dimensions }
}

/// The family of an output of a primitive whose type does not depend on what reaches it, as [`primitive_family`] gives it;
/// None for one that does (a type variable, a unit, an array of one): with nothing wired, it stays unknown.
fn fixed_family(output: PrimitiveOutput) -> Option<Family> {
    match output {
        PrimitiveOutput::Is(
            PrimitiveTy::Var(_)
            | PrimitiveTy::ArrayOf(_)
            | PrimitiveTy::Rows(_)
            | PrimitiveTy::Rectangle(_)
            | PrimitiveTy::QueueOf(_)
            | PrimitiveTy::NotifierOf(_)
            | PrimitiveTy::Function
            | PrimitiveTy::None,
        ) => None,
        PrimitiveOutput::Is(ty) => Some(primitive_family(ty)),
        _ => None,
    }
}

/// How the `layout` section designates a node: by its label (`true`), or by the name of its line.
type Designation = (bool, Name);
/// What a `node` entry gives: a position, the size of a constant enlarged, and whether the node is in standard view.
type Entry = (Option<(i64, i64)>, Option<Size>, Option<View>, Option<labcraft_types::Span>);
/// A width and a height, in hundredths.
type Size = (i64, i64);
/// The size of the frame of the function, and those of the structures by their designation.
type FrameEntries = (Option<Size>, Vec<(Designation, Size)>);

/// How the `layout` section designates the node of a line (spec 11): by its label, or by the name of its line.
fn designation_of(statement: &Statement) -> Option<(bool, Name)> {
    match statement.label {
        Some(label) => Some((true, label.name)),
        None => first_name(statement).map(|name| (false, name)),
    }
}

/// The first name that a line binds: the name of its line (spec 5.2).
fn first_name(statement: &Statement) -> Option<Name> {
    match &statement.kind {
        StatementKind::Binding { targets, .. } => targets.iter().find_map(|target| match target {
            Target::Name(_, name) => Some(*name),
            _ => None,
        }),
        _ => None,
    }
}

fn path_text(path: &labcraft_graph::Path, names: &Interner) -> String {
    let mut text = names.resolve(path.first).to_owned();
    for segment in &path.rest {
        text.push('.');
        text.push_str(names.resolve(*segment));
    }
    text
}

/// The glyph of a primitive of `core` drawn as a D (notation 3.2); `unit` for those that show a unit.
pub(crate) fn sign_of(name: &str) -> Option<&'static str> {
    Some(match name {
        "add" => "+",
        "sub" | "neg" => "\u{2212}",
        "mul" => "\u{D7}",
        "div" => "\u{F7}",
        "sqrt" => "\u{221A}",
        "abs" => "|x|",
        "ge" => "\u{2265}",
        "le" => "\u{2264}",
        "gt" => ">",
        "lt" => "<",
        "eq" => "=",
        "ne" => "\u{2260}",
        "and" => "\u{2227}",
        "or" => "\u{2228}",
        "not" => "\u{AC}",
        "select" => "?",
        "pow" => "^",
        "min" => "min",
        "max" => "max",
        "xor" => "\u{2295}",
        "shl" => "\u{AB}",
        "shr" => "\u{BB}",
        "quotient" => "//",
        "remainder" => "%",
        "to_i32" => "i32",
        "round_to_i32" => "~i32",
        "to_f32" => "f32",
        "with_unit" | "unitless" => "unit",
        _ => return None,
    })
}

/// What a declared type stands for, followed a few times at most: an alias names a type, never itself.
pub(crate) fn definition(types: &TypeTable, libraries: &[DeclaredLibrary], ty: TyId) -> TyId {
    let mut current = ty;
    for _ in 0..8 {
        let Ty::Named { library, name } = types.get(current) else { return current };
        let Some(declared) = library_named(libraries, *library).and_then(|library| library.types.get(name)) else { return current };
        if declared.opaque || declared.definition == current {
            return current;
        }
        current = declared.definition;
    }
    current
}

/// The unit of a number, for its badge (notation 4.2): none for a number without one.
pub fn unit(types: &TypeTable, ty: TyId) -> Option<String> {
    match types.get(ty) {
        Ty::Number { unit, .. } => Some(unit.to_string()).filter(|text| !text.is_empty()).map(|text| cut_text(&text).into_owned()),
        _ => None,
    }
}

/// The function of a checked file, if it declares one.
pub fn function_of(file: &CheckedFile) -> Option<&Function> {
    match &file.file.decl {
        Decl::Function(function) => Some(function),
        _ => None,
    }
}

/// The orders of every body of the function, as `fmt` gives them.
pub fn orders_of(file: &CheckedFile, function: &Function, names: &Interner) -> BodyOrders {
    match &file.orders {
        Some(orders) => orders.clone(),
        None => canonical_orders(&function.body, &function.signature, names),
    }
}

/// The most points that the entries without a place copy to the wires they each route (spec 11): a hundred thousand, the
/// points of 400 routes of the 256 points that `wire.route` writes at most.
const SPREAD_POINTS: usize = 100_000;

/// Whether the input `terminal` of `node` is an input without a name that a `layout` entry numbers (spec 11): an element of
/// an array, a value of a variant, by its place among them; the selector of a `match` or a `handle`, at place 0
/// (commands.md 9.2). What `core.call` passes, or a field of `string.format`, is not numbered.
fn numbered(node: &Node<'_>, terminal: usize) -> bool {
    match &node.kind {
        Kind::Variant { .. } => node.inputs.get(terminal).is_some_and(|input| input.place.is_none()),
        Kind::Construction { ty, .. } => ty == ARRAY,
        Kind::Structure(structure) => terminal == 0 && matches!(structure.kind, StructureKind::Match | StructureKind::Handle),
        _ => false,
    }
}

/// The wires that bring a value of the frame around into a structure, by the node and its input. An input on the header, such as a selector,
/// serves as the notch of its value (notation 5): its wire is one of them when it is the only wire of that value there.
fn wires_entering(graph: &Graph<'_>) -> HashMap<(usize, usize), (usize, usize)> {
    let mut found = HashMap::new();
    for (body, frame) in graph.bodies.iter().enumerate() {
        let mut on_the_header = Vec::new();
        // How many wires each value has to each structure.
        let mut reaching: HashMap<(End, usize), usize> = HashMap::new();
        for (at, wire) in frame.wires.iter().enumerate() {
            let End::Node { node, terminal } = wire.to else { continue };
            let Some(Kind::Structure(structure)) = graph.nodes.get(node).map(|node| &node.kind) else { continue };
            *reaching.entry((wire.from, node)).or_default() += 1;
            if terminal >= structure.own_inputs {
                found.insert((node, terminal), (body, at));
            } else if terminal < structure.header_inputs() {
                on_the_header.push((wire.from, (node, terminal), at));
            }
        }
        let alone = on_the_header.into_iter().filter(|(from, (node, _), _)| reaching.get(&(*from, *node)) == Some(&1));
        found.extend(alone.map(|(_, end, at)| (end, (body, at))));
    }
    found
}

/// `wires`, by each way in which the end of a `wire` entry can name the input that they reach (spec 11), in the order given.
fn by_input(graph: &Graph<'_>, wires: &[(usize, usize)]) -> HashMap<InputNamed, Vec<(usize, usize)>> {
    let mut found: HashMap<InputNamed, Vec<(usize, usize)>> = HashMap::new();
    for &(body, at) in wires {
        let Some(frame) = graph.bodies.get(body) else { continue };
        let ways = match frame.wires.get(at).map(|wire| wire.to) {
            Some(End::Node { node, terminal }) => {
                let Some(node) = graph.nodes.get(node) else { continue };
                let Some(input) = node.inputs.get(terminal) else { continue };
                let place = match &node.kind {
                    _ if !numbered(node, terminal) => None,
                    Kind::Structure(_) => Some(0),
                    _ => Reference::place_of(&input.name),
                };
                // The name of a variadic parameter is that of every value of it, which counts as one wire when they are one value.
                let value = input.place.map(|place| InputNamed::Value(input.name.clone(), place));
                [Some(InputNamed::Name(crate::entering(input).to_owned())), place.map(InputNamed::Place), value]
            }
            Some(End::Order(_)) => [Some(InputNamed::Name("after".to_owned())), None, None],
            // `next x` at its input `x`; an output, `until`, `collect` and `yield` have no name.
            Some(End::Right(at)) if body != 0 => {
                let next = frame.right.get(at).filter(|terminal| terminal.edge == Edge::Register);
                let name = next.and_then(|terminal| terminal.terminal.name.strip_prefix("next "));
                [name.map(|name| InputNamed::Name(name.to_owned())), None, None]
            }
            _ => continue,
        };
        for way in ways.into_iter().flatten() {
            found.entry(way).or_default().push((body, at));
        }
    }
    found
}
