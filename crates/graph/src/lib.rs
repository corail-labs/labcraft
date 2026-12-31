//! L1: the semantic model of one file, as the file says it (`docs/architecture.md`, section 3). It is
//! syntactic: resolving what a name or a number means is the job of `check`.
//!
//! What must survive from the source is kept here: the text of numbers, the written form of types and
//! units, and every comment, in a place of its own (spec 5.2). The types that a hostile file can repeat by
//! the million (`Operand`, `Statement`, `Arg`) stay small, since what is kept per item decides the memory
//! of a large file.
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

use labcraft_types::{Name, Span};

mod paths;
mod renumber;

pub use paths::PathAt;

/// What a diagnostic can point at. [`SourceMap`] gives its place in the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Id(u32);

impl Id {
    pub fn index(self) -> usize {
        self.0 as usize
    }

    /// The id after this one; more than 2^32 places cannot fit under `Limits`, and the last one stands for them.
    pub fn next(self) -> Id {
        Id(self.0.saturating_add(1))
    }
}

/// From ids to spans, returned beside a [`File`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SourceMap {
    spans: Vec<Span>,
}

impl SourceMap {
    pub fn add(&mut self, span: Span) -> Id {
        // More than 2^32 places cannot fit under `Limits`; the last one stands for them.
        let id = Id(u32::try_from(self.spans.len()).unwrap_or(u32::MAX));
        self.spans.push(span);
        id
    }

    /// The place of each id, by its index.
    pub fn spans(&self) -> &[Span] {
        &self.spans
    }

    /// `None` past the end of the map. An id means something only in the map that made it, which this
    /// cannot check.
    pub fn span(&self, id: Id) -> Option<Span> {
        self.spans.get(id.index()).copied()
    }

    pub fn len(&self) -> usize {
        self.spans.len()
    }

    pub fn is_empty(&self) -> bool {
        self.spans.is_empty()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommentKind {
    /// `//`
    Line,
    /// `///`, which the grammar allows only before the declaration, a parameter or an output.
    Doc,
}

/// A comment, with the text that follows its `//` or `///`, up to the line ending, in its one spelling (5.2):
/// empty or starting with a space, and with no space at its end. That makes a comment a name of sorts: `read`
/// gives this form, so that the model does not change when `fmt` writes the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Comment {
    pub kind: CommentKind,
    pub text: Box<str>,
}

/// The comments of an item that moves as one (spec 5.2): those before it, and the one that ends on its line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Attached {
    pub before: Box<[Comment]>,
    pub line: Option<Box<Comment>>,
}

/// `a.b.c`. Most paths have one segment, so `rest` usually holds nothing and allocates nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Path {
    pub id: Id,
    pub first: Name,
    pub rest: Box<[Name]>,
}

impl Path {
    pub fn segments(&self) -> impl Iterator<Item = Name> + '_ {
        std::iter::once(self.first).chain(self.rest.iter().copied())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    /// Always 1 for now: the header refuses anything else (`LC0102`).
    pub version: u32,
    /// The comment that ends on the header line.
    pub header_comment: Option<Comment>,
    /// The comments of the `use` section, which go before it: there is none between two `use` lines (5.2).
    pub use_comments: Vec<Comment>,
    pub uses: Vec<Use>,
    pub decl: Decl,
    pub panel: Option<Panel>,
    pub layout: Option<Layout>,
    /// The places of the terminals of its compact block (spec 11.2, M1).
    pub terminals: Option<Terminals>,
    /// The outline of its compact block (spec 11.4, M1).
    pub outline: Option<Outline>,
    pub icon: Option<Icon>,
    /// Comments after the last section.
    pub end: Vec<Comment>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Use {
    pub id: Id,
    pub path: Path,
    /// The comment that ends on its line.
    pub line: Option<Comment>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decl {
    Function(Function),
    Extern(Extern),
    Type(TypeDecl),
}

impl Decl {
    pub fn id(&self) -> Id {
        match self {
            Decl::Function(function) => function.id,
            Decl::Extern(function) => function.id,
            Decl::Type(declared) => declared.id,
        }
    }

    pub fn name(&self) -> Name {
        match self {
            Decl::Function(function) => function.name,
            Decl::Extern(function) => function.name,
            Decl::Type(declared) => declared.name,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Function {
    pub id: Id,
    /// `before` holds the documentation, in written order among the plain comments.
    pub comments: Attached,
    pub name: Name,
    pub signature: Signature,
    /// The comment that ends the line of the `{`.
    pub open: Option<Comment>,
    pub body: Body,
}

/// `extern rust(crate: "…", function: "…")` and its `fn` line, which has no body (4.1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Extern {
    pub id: Id,
    pub comments: Attached,
    pub language: Name,
    pub args: Box<[Arg]>,
    pub name: Name,
    pub signature: Signature,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypeDecl {
    pub id: Id,
    pub comments: Attached,
    pub name: Name,
    pub generics: Vec<Generic>,
    pub ty: TypeExpr,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Signature {
    pub generics: Vec<Generic>,
    pub params: Vec<Param>,
    /// Comments after the last parameter, and those of a list without parameters.
    pub params_end: Vec<Comment>,
    pub outputs: Vec<Output>,
    pub outputs_end: Vec<Comment>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Generic {
    pub id: Id,
    pub name: Name,
    pub bound: Option<Path>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Param {
    pub id: Id,
    pub comments: Attached,
    pub name: Name,
    pub ty: TypeExpr,
    pub default: Option<Constant>,
    pub variadic: bool,
    /// `name: element T` (spec 10.1): an element of the caller, of type `ty`. It has no default and is not variadic.
    pub element: bool,
}

/// What follows the `=` of a parameter (spec, R-21). The grammar reads a path or a call, and `check` says whether it is a
/// constant: `Mode.Fast` or `core.lt` is one, and `y` or `g(1)` is not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Constant {
    Operand(Operand),
    /// A variant with its values: `Reading.Value(0 V)`.
    Call(Box<Call>),
    Struct(Box<StructLit>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Output {
    pub id: Id,
    pub comments: Attached,
    pub name: Name,
    pub ty: TypeExpr,
}

/// The written form of a type: `check` turns it into a `TyId`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TypeExpr {
    Named(NamedType),
    Array(ArrayType),
    Struct(StructType),
    Enum(EnumType),
    Fn(FnType),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedType {
    pub id: Id,
    pub path: Path,
    pub args: Vec<TypeExpr>,
    pub unit: Option<UnitExpr>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArrayType {
    pub id: Id,
    pub element: Box<TypeExpr>,
    /// The text of the number of dimensions: `check` evaluates it (`LC1006`).
    pub dimensions: Option<Name>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StructType {
    pub id: Id,
    pub fields: Vec<Field>,
    pub end: Vec<Comment>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    pub id: Id,
    pub comments: Attached,
    pub name: Name,
    pub ty: TypeExpr,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnumType {
    pub id: Id,
    pub variants: Vec<VariantDecl>,
    pub end: Vec<Comment>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VariantDecl {
    pub id: Id,
    pub comments: Attached,
    pub name: Name,
    pub payload: Vec<TypeExpr>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FnType {
    pub id: Id,
    pub params: Vec<FnArg>,
    pub outputs: Vec<TypeExpr>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FnArg {
    pub id: Id,
    pub name: Option<Name>,
    pub ty: TypeExpr,
}

/// The written form of a unit (`kg/(m*s)`, `·`, `V/A`), which `Unit` would lose. Equal precedence, left to right.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnitExpr {
    pub id: Id,
    pub first: UnitTerm,
    pub rest: Vec<(UnitOp, UnitTerm)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnitOp {
    /// `*`
    Star,
    /// `·`
    MiddleDot,
    /// `/`
    Slash,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UnitTerm {
    Named {
        name: Name,
        exponent: Option<Exponent>,
    },
    /// The `1` of `1/s`.
    One {
        exponent: Option<Exponent>,
    },
    Group(Box<UnitExpr>),
}

/// `^-2`, with the text of its digits: `check` evaluates it (`LC1006`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Exponent {
    pub negative: bool,
    pub digits: Name,
}

/// A function body, an arm or a loop body.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Body {
    pub statements: Vec<Statement>,
    /// Comments with no statement after them, at the level of the body.
    pub end: Vec<Comment>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Statement {
    pub id: Id,
    pub comments: Attached,
    pub label: Option<Label>,
    pub kind: StatementKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Label {
    pub id: Id,
    pub name: Name,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StatementKind {
    Binding {
        targets: Box<[Target]>,
        value: Rhs,
    },
    Call(Box<Call>),
    /// `collect value` or `last value`: an output of the loop around, after its carries (spec 6.2).
    Gather(Gather, Operand),
    Until(Operand),
}

/// What a line of a loop body gives out of the loop (spec 6.2): its outputs follow the carries, in the order of these
/// lines, whatever their kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Gather {
    /// `collect value`: an array of the values of each iteration.
    Collect,
    /// `last value`: the value at the last iteration that ran, or the default value of its type with none.
    Last,
}

impl Gather {
    /// The word that starts the line.
    pub const fn word(self) -> &'static str {
        match self {
            Self::Collect => "collect",
            Self::Last => "last",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Name(Id, Name),
    /// `_`
    Skip(Id),
    /// `next x`
    Next(Id, Name),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Rhs {
    Call(Box<Call>),
    Match(Box<Branching>),
    Handle(Box<Branching>),
    For(Box<For>),
    Loop(Box<Loop>),
    /// `events { … }` (spec 6.5, 0.7.0): each of its arms has a `Pattern::Source` or a `Pattern::Timeout`.
    Events(Box<Events>),
    Struct(Box<StructLit>),
    Operand(Operand),
}

impl Rhs {
    /// The arms of a `match`, a `handle` or an `events`; empty for anything else.
    pub fn arms(&self) -> &[Arm] {
        match self {
            Rhs::Match(branching) | Rhs::Handle(branching) => &branching.arms,
            Rhs::Events(events) => &events.arms,
            Rhs::Call(_) | Rhs::For(_) | Rhs::Loop(_) | Rhs::Struct(_) | Rhs::Operand(_) => &[],
        }
    }

    /// Whether a structure gives nothing, and its target is `_`: no arm of a `match`, a `handle` or an `events` has a `yield`
    /// (spec 6.1); a loop has no carry, no `collect` and no `last` (6.2). Anything else is not said to give nothing.
    pub fn gives_nothing(&self) -> bool {
        let loops = |clauses: &[Clause], body: &Body| {
            clauses.iter().all(|clause| !matches!(clause.kind, ClauseKind::Carry(_)))
                && body.statements.iter().all(|line| !matches!(line.kind, StatementKind::Gather(_, _)))
        };
        match self {
            Rhs::Match(_) | Rhs::Handle(_) | Rhs::Events(_) => self.arms().iter().all(|arm| arm.yields.values.is_empty()),
            Rhs::For(each) => loops(&each.clauses, &each.body),
            Rhs::Loop(repeat) => loops(&repeat.clauses, &repeat.body),
            Rhs::Call(_) | Rhs::Struct(_) | Rhs::Operand(_) => false,
        }
    }

    /// As [`Rhs::arms`].
    pub fn arms_mut(&mut self) -> &mut [Arm] {
        match self {
            Rhs::Match(branching) | Rhs::Handle(branching) => &mut branching.arms,
            Rhs::Events(events) => &mut events.arms,
            Rhs::Call(_) | Rhs::For(_) | Rhs::Loop(_) | Rhs::Struct(_) | Rhs::Operand(_) => &mut [],
        }
    }
}

/// A variant construction is a call too: `Reading.Value(v)`. `check` tells them apart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    pub id: Id,
    pub callee: Path,
    pub type_args: Box<[TypeExpr]>,
    pub args: Box<[Arg]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Arg {
    /// A positional argument has the id of its value, whose place it shares.
    Value { id: Id, name: Option<Name>, value: Operand },
    /// `after: x`, `after: #label` or `after: (x, #label)` (R-15).
    After { id: Id, refs: Vec<OrderRef> },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OrderRef {
    Value(Operand),
    Label(Label),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StructLit {
    pub id: Id,
    pub path: Path,
    pub fields: Vec<FieldInit>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldInit {
    pub id: Id,
    pub name: Name,
    pub value: Operand,
}

/// A hole ([`Operand::Hole`]) as the text writes it, and as the commands take it.
pub const HOLE: &str = "?";

/// A value, written directly. `[x]` as an argument stays a `Bracket` until `check` knows the kind of the
/// parameter (R-5); `[1]` too, since `1` is also a unit term.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Operand {
    Path(Path),
    Number(Id, Numeral, Option<Box<UnitExpr>>),
    /// What lies between the quotes, escapes unread.
    Text(Id, Box<str>),
    Bool(Id, bool),
    None(Id),
    Array(Id, Vec<Operand>),
    Bracket(Id, Box<UnitExpr>),
    /// `?`: a value that is missing, a place that nothing feeds yet (spec 5.1). It is `LC2101`.
    Hole(Id),
}

impl Operand {
    pub fn id(&self) -> Id {
        match self {
            Operand::Path(path) => path.id,
            Operand::Number(id, ..)
            | Operand::Text(id, _)
            | Operand::Bool(id, _)
            | Operand::None(id)
            | Operand::Array(id, _)
            | Operand::Bracket(id, _)
            | Operand::Hole(id) => *id,
        }
    }

    /// Whether a value is missing in it (spec 5.1): a hole, or an array that has one at any depth, `[?, 2.0]`.
    pub fn has_a_hole(&self) -> bool {
        self.holds(|value| matches!(value, Operand::Hole(_)))
    }

    /// Whether the operand gives no type to what it starts, a carry: a hole never gives one (spec 5.1), and neither does
    /// an array of nothing else, `[]` or `[?, [?]]` (spec 6.2: "`[]` needs a written type").
    pub fn gives_no_type(&self) -> bool {
        !self.holds(|value| !matches!(value, Operand::Hole(_)))
    }

    /// Whether `found` is true of the operand, or, for an array, of a value in it at any depth.
    fn holds(&self, found: impl Fn(&Operand) -> bool) -> bool {
        // Walked with a list, not by recursion: an array nests as deep as the grammar lets it.
        let mut work = vec![self];
        while let Some(operand) = work.pop() {
            match operand {
                Operand::Array(_, items) => work.extend(items),
                value if found(value) => return true,
                _ => {}
            }
        }
        false
    }
}

/// A number with its text and no value: `1e999` reads, `check` reports it (`LC1006`), and `fmt` never
/// fails on it. Texts are interned, as names are, so that a file of millions of numbers stays small; they
/// are ASCII, which normalizing leaves alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Numeral {
    pub negative: bool,
    pub kind: NumeralKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NumeralKind {
    /// `INT`, or `BASED` with its prefix (`0x00FF`, `0b1010_0001`, spec 14.1), as written: `labcraft_types::integer` reads both.
    Int(Name),
    Float(Name),
    Inf,
    Nan,
}

/// A `match` or a `handle`, which `Rhs` tells apart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Branching {
    pub id: Id,
    pub selector: Operand,
    pub open: Option<Comment>,
    pub arms: Vec<Arm>,
    pub end: Vec<Comment>,
}

impl Branching {
    /// Whether it gives nothing: none of its arms has a `yield`, and its target is `_` (spec 6.1).
    pub fn gives_nothing(&self) -> bool {
        self.arms.iter().all(|arm| arm.yields.values.is_empty())
    }
}

/// An `events` structure (spec 6.5, 0.7.0): arms as those of a `match`, with no selector; each names its source, an element
/// or a notifier (`Pattern::Source`), or is the `timeout` arm (`Pattern::Timeout`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Events {
    pub id: Id,
    pub open: Option<Comment>,
    pub arms: Vec<Arm>,
    pub end: Vec<Comment>,
}

impl Events {
    /// Whether it gives nothing: none of its arms has a `yield`, and its target is `_` (spec 6.1).
    pub fn gives_nothing(&self) -> bool {
        self.arms.iter().all(|arm| arm.yields.values.is_empty())
    }
}

/// An arm whose body is only a `yield` keeps its comments in `comments` (5.2): it goes on one line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Arm {
    pub id: Id,
    pub comments: Attached,
    pub pattern: Pattern,
    /// The rest of a list in a `match`: `1, 3..=5, _`. None of them binds a name, and neither does `pattern` when
    /// there are some (14.5).
    pub others: Vec<Pattern>,
    pub open: Option<Comment>,
    pub body: Body,
    pub yields: Yield,
}

impl Arm {
    /// Every pattern of the arm, in written order.
    pub fn patterns(&self) -> impl Iterator<Item = &Pattern> {
        std::iter::once(&self.pattern).chain(&self.others)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Yield {
    pub id: Id,
    pub comments: Attached,
    pub values: Vec<Operand>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pattern {
    /// A literal: `Operand` is never a `Path` or a `Bracket` here.
    Literal(Operand),
    Range {
        id: Id,
        low: IntBound,
        high: IntBound,
        inclusive: bool,
    },
    /// `State.Init`, `Reading.Value(v)`.
    Variant {
        id: Id,
        path: Path,
        bindings: Vec<Binding>,
    },
    /// `_`, and in a `handle`, `_(err)`.
    Wildcard {
        id: Id,
        binding: Option<Binding>,
    },
    /// `ok`
    Ok {
        id: Id,
    },
    /// `io.timeout(err)`, `visa.*`.
    Category {
        id: Id,
        path: Path,
        wildcard: bool,
        binding: Option<Binding>,
    },
    /// `code -1073807339 (err)`
    Code {
        id: Id,
        code: IntBound,
        binding: Option<Binding>,
    },
    /// The source of an arm of `events` (0.7.0): an element or a notifier, by one name, and the name of the value of its
    /// event, `voltage(x)`.
    Source {
        id: Id,
        source: Path,
        binding: Option<Binding>,
    },
    /// `timeout D`, an arm of `events` (0.7.0): `D` a `duration`, or a hole.
    Timeout {
        id: Id,
        duration: Operand,
    },
}

impl Pattern {
    /// The names that it binds: `v` in `Reading.Value(v)`, `err` in `_(err)` or `io.timeout(err)`.
    pub fn bindings(&self) -> &[Binding] {
        match self {
            Pattern::Variant { bindings, .. } => bindings,
            Pattern::Wildcard { binding, .. }
            | Pattern::Category { binding, .. }
            | Pattern::Code { binding, .. }
            | Pattern::Source { binding, .. } => binding.as_slice(),
            Pattern::Literal(_) | Pattern::Range { .. } | Pattern::Ok { .. } | Pattern::Timeout { .. } => &[],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IntBound {
    pub negative: bool,
    pub digits: Name,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding {
    pub id: Id,
    pub name: Name,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct For {
    pub id: Id,
    pub parallel: bool,
    pub clauses: Vec<Clause>,
    /// Comments after the last clause, at the level of the clauses.
    pub clauses_end: Vec<Comment>,
    pub open: Option<Comment>,
    pub body: Body,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loop {
    pub id: Id,
    pub continue_on_error: bool,
    /// Only `ClauseKind::Carry` here.
    pub clauses: Vec<Clause>,
    pub clauses_end: Vec<Comment>,
    pub open: Option<Comment>,
    pub body: Body,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clause {
    pub comments: Attached,
    pub kind: ClauseKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClauseKind {
    In(ForIn),
    Carry(Carry),
}

/// `x in values`, or `i in 0..n` with `end`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForIn {
    pub id: Id,
    pub name: Name,
    pub source: Operand,
    pub end: Option<Operand>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Carry {
    pub id: Id,
    pub name: Name,
    pub ty: Option<TypeExpr>,
    pub value: Operand,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Panel {
    pub id: Id,
    pub comments: Attached,
    pub items: Vec<PanelItem>,
    pub end: Vec<Comment>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelDirection {
    Control,
    Indicator,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PanelItem {
    pub id: Id,
    pub comments: Attached,
    pub direction: PanelDirection,
    pub name: Name,
    pub kind: Name,
    /// `numeric` has `None`, `numeric()` an empty list.
    pub args: Option<Box<[Arg]>>,
}

/// Separate data (D-07): it refers to nodes by name or label, as the file does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub id: Id,
    pub comments: Attached,
    pub items: Vec<LayoutItem>,
    pub end: Vec<Comment>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayoutItem {
    pub id: Id,
    pub comments: Attached,
    pub kind: LayoutKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LayoutKind {
    /// `frame size (w, h)`, the size of the frame of the function, or `frame ys size (w, h)`, of a structure (spec 11).
    Frame {
        node: Option<NodeRef>,
        size: Point,
    },
    /// `input x at y` or `output x at y`: the height of a terminal of the frame of the function, on its edge (spec 11).
    /// `check` judges the coordinate (`LC5005`) on the entry.
    Terminal {
        output: bool,
        name: Name,
        y: Numeral,
    },
    /// `input total.k at y`: the height of the notch by which the outer value `k` enters the structure `total`, on its left edge,
    /// from the origin of its frame (spec 11). When nothing in the structure reads the value, the entry makes the notch, and `check`
    /// says so (`LC5026`). `check` judges the coordinate (`LC5005`) on the entry.
    Notch {
        id: Id,
        node: NodeRef,
        value: Name,
        y: Numeral,
    },
    /// `output scaled.latest at y`: the height of the output `latest` of the structure `scaled`, on its right edge, from the origin of its
    /// frame (spec 11). `check` judges the coordinate (`LC5005`) on the entry.
    Output {
        id: Id,
        node: NodeRef,
        output: Name,
        y: Numeral,
    },
    /// `node k at (x, y) size (w, h) view standard`, or `node k view standard`. A size comes with a place: it is that of a
    /// named constant that is a text or an array, enlarged by hand (spec 11). `check` judges both (`LC5004`, `LC5005`).
    Node {
        node: NodeRef,
        at: Option<Point>,
        size: Option<Point>,
        view: Option<View>,
    },
    Wire {
        from: TerminalRef,
        to: TerminalRef,
        via: Vec<Point>,
    },
    /// `wire value -> ? via (x, y) at (x, y)`: a wire that the user left open (spec 11), from a value by its name, its
    /// points and its end in the frame of the body that binds it. It joins nothing, and `check` says so (`LC5025`).
    OpenWire {
        id: Id,
        from: Name,
        via: Vec<Point>,
        at: Point,
    },
    /// `element x at (x, y)` or `element x at (x, y) size (w, h)`: where an element of the panel is, from the top-left
    /// corner of the panel, and its size (spec 11.5). `check` judges the coordinates and the size (`LC5005`).
    Element {
        name: Name,
        at: Point,
        size: Option<Point>,
    },
    /// An item that starts with `stack`, `grid`, `tabs` or `group`, kept for the containers of the panel (spec 11.5): its
    /// text as written, from that word to the end of its line or to the `}` that closes a `{` it opens. `check` refuses it
    /// (`LC4006`).
    Container {
        text: Box<str>,
    },
}

/// The words that start an item of `layout` kept for the containers of the panel (spec 11.5).
pub const CONTAINER_WORDS: [&str; 4] = ["stack", "grid", "tabs", "group"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Standard,
    Compact,
}

/// `dmm` or `#close`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NodeRef {
    pub id: Id,
    pub is_label: bool,
    pub name: Name,
}

/// `count` or `mean.b`. A wire starts at a value, with no terminal (spec 11): `check` says so of `raw.session`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TerminalRef {
    pub id: Id,
    pub node: NodeRef,
    pub terminal: Option<Terminal>,
}

/// After the `.` of a reference (spec 11): an input by its name (`sq.b`), an input without a name by its place among them
/// (`k.1`), or a value of a variadic parameter by its place in it (`e3.errs.1`). A place is a number, written in plain
/// decimal (spec 5.2): `k.02` is `k.2`. One too large for a `u32` is held as `u32::MAX`, past the inputs of any node.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Terminal {
    Name(Name),
    Place(u32),
    Value { param: Name, place: u32 },
}

impl Terminal {
    /// The number of a place, from its digits: `02` and `0_2` are `2` (spec 5.2). One too large for a `u32` is `u32::MAX`, past
    /// the inputs of any node (`LC5004`). `None` for a text that is not an `INT` (spec 14.1).
    pub fn place_of(digits: &str) -> Option<u32> {
        if !digits.starts_with(|first: char| first.is_ascii_digit()) || !digits.bytes().all(|byte| byte.is_ascii_digit() || byte == b'_') {
            return None;
        }
        Some(digits.bytes().filter(u8::is_ascii_digit).fold(0_u32, |place, digit| place.saturating_mul(10).saturating_add(u32::from(digit - b'0'))))
    }

    /// What follows the `.` of a reference, as the file and the commands write it: `b`, `1`, `errs.1`, a place in plain decimal.
    pub fn text(self, names: &labcraft_types::Interner) -> String {
        match self {
            Terminal::Name(name) => names.resolve(name).to_owned(),
            Terminal::Place(place) => place.to_string(),
            Terminal::Value { param, place } => format!("{}.{place}", names.resolve(param)),
        }
    }

    /// The input named, for an entry that names it and numbers no place: `b` for `sq.b`.
    pub fn name(self) -> Option<Name> {
        match self {
            Terminal::Name(name) => Some(name),
            Terminal::Place(_) | Terminal::Value { .. } => None,
        }
    }

    /// The name of the input, for an entry that names one: `b` for `sq.b`, `errs` for `e3.errs.1`.
    pub fn param(self) -> Option<Name> {
        match self {
            Terminal::Name(name) | Terminal::Value { param: name, .. } => Some(name),
            Terminal::Place(_) => None,
        }
    }

    /// The place, for an entry that numbers one: `1` for `k.1` or `e3.errs.1`.
    pub fn place(self) -> Option<u32> {
        match self {
            Terminal::Place(place) | Terminal::Value { place, .. } => Some(place),
            Terminal::Name(_) => None,
        }
    }
}

/// Coordinates keep their text: `check` refuses `5.0` or `1e3` (`LC5005`), and `fmt` keeps them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Point {
    pub id: Id,
    pub x: Numeral,
    pub y: Numeral,
}

/// The `terminals` section (spec 11.2): where the terminals of the compact block of the function go. Like `layout`, it says
/// nothing about running; `check` judges its lines (`LC5014`, `LC5015`), the drawing applies those that can apply.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Terminals {
    pub id: Id,
    pub comments: Attached,
    pub items: Vec<TerminalsItem>,
    pub end: Vec<Comment>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerminalsItem {
    pub id: Id,
    pub comments: Attached,
    pub kind: TerminalsKind,
}

/// The `outline` section (spec 11.4): the shape of the compact block of the function. Like `terminals`, it says nothing
/// about running; `check` judges its items (`LC5016`) and its geometry at every size the block takes (`LC5017`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outline {
    pub id: Id,
    pub comments: Attached,
    pub items: Vec<OutlineItem>,
    pub end: Vec<Comment>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutlineItem {
    pub id: Id,
    pub comments: Attached,
    pub kind: OutlineKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OutlineKind {
    /// `path (16, 0) (w - 8, 0) round 4 (w - 8, h) …`: the body, its corners joined in order and closed.
    Path(Vec<Corner>),
    /// `right terminal { path (0, -2) (8, -2) (8, 2) (0, 2) }`: a piece repeated at each terminal of a side.
    Piece { side: BlockSide, points: Vec<Offset> },
    /// `template d` or `template block`: an outline that LabCraft gives, by its name as written.
    Template(Name),
}

/// A corner of the body: two coordinates, and the radius of its rounding as written (`round 4`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Corner {
    pub x: Coordinate,
    pub y: Coordinate,
    pub round: Option<Name>,
}

/// An integer, `w`, `h` or the name of a terminal, with an optional `+ N` or `- N` (spec 11.4); digits as written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Coordinate {
    pub base: Anchor,
    /// `Some((true, digits))` for `- N`, `Some((false, digits))` for `+ N`.
    pub shift: Option<(bool, Name)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    /// Its digits as written.
    Number(Name),
    /// `w`, `h`, or a terminal.
    Name(Name),
}

/// A point of a piece, counted from where the place of a terminal meets the edge (spec 11.4): outward, then along.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offset {
    pub out: Signed,
    pub along: Signed,
}

/// An integer of a piece, which may be negative; its digits as written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Signed {
    pub negative: bool,
    pub digits: Name,
}

/// A side of a compact block that holds terminals (spec 11.2). The bottom side has the places of the top one, and no
/// size of its own (#254).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BlockSide {
    Top,
    Left,
    Right,
    Bottom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TerminalsKind {
    /// `top N` or `left N`: the number of places of a side, its digits as written (`check` judges 1 to 64 on the top, 0 to 64 on the left).
    Size { side: BlockSide, places: Name },
    /// `left middle x`, `right 2 output err`: a terminal on a place. `output` is `Some(true)` for `output x`, `Some(false)`
    /// for `input x`, `None` for the name alone.
    Place { side: BlockSide, place: BlockPlace, output: Option<bool>, name: Name },
    /// `band hidden`, `band inside` or `band above`.
    Band(BandPlace),
    /// `color "#2F6F9F"`, `fill "#…"`, `stroke "#…"`: the string as read, which `check` judges (`LC5018`).
    Colour { role: ColourRole, text: Name },
}

/// What a colour line of a `terminals` section colours (spec 11.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ColourRole {
    /// The band, and the tint of the body without `fill`.
    Color,
    /// The body, as written.
    Fill,
    /// The outline, as written.
    Stroke,
}

impl ColourRole {
    pub const ALL: [ColourRole; 3] = [ColourRole::Color, ColourRole::Fill, ColourRole::Stroke];

    /// As the section writes it.
    pub fn word(self) -> &'static str {
        match self {
            ColourRole::Color => "color",
            ColourRole::Fill => "fill",
            ColourRole::Stroke => "stroke",
        }
    }

    pub fn from_word(word: &str) -> Option<ColourRole> {
        ColourRole::ALL.into_iter().find(|role| role.word() == word)
    }
}

/// A colour that a file writes, `"#RRGGBB"` in either case (spec 11.2): one value for both themes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rgb(pub [u8; 3]);

impl Rgb {
    /// `#RRGGBB`, in either case, and nothing else.
    pub fn parse(text: &str) -> Option<Rgb> {
        let digits = text.strip_prefix('#')?;
        if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        let channel = |at: usize| digits.get(at..at + 2).and_then(|pair| u8::from_str_radix(pair, 16).ok());
        Some(Rgb([channel(0)?, channel(2)?, channel(4)?]))
    }

    /// `0xRRGGBB`.
    pub fn value(self) -> u32 {
        let [r, g, b] = self.0;
        (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)
    }
}

/// A place on a side, counted from 1 (spec 11.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockPlace {
    /// Its digits as written.
    Number(Name),
    Last,
    Middle,
}

/// Where the band of a block goes (spec 11.2, 11.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BandPlace {
    Hidden,
    Inside,
    Above,
}

impl BlockSide {
    /// As the section writes it.
    pub fn word(self) -> &'static str {
        match self {
            BlockSide::Top => "top",
            BlockSide::Left => "left",
            BlockSide::Right => "right",
            BlockSide::Bottom => "bottom",
        }
    }

    pub const ALL: [BlockSide; 4] = [BlockSide::Top, BlockSide::Left, BlockSide::Right, BlockSide::Bottom];

    pub fn from_word(word: &str) -> Option<BlockSide> {
        BlockSide::ALL.into_iter().find(|side| side.word() == word)
    }

    /// The side across the block, where the other terminal of a pair goes (11.2); the top and the bottom side have
    /// none: a pair named alone there moves alone (#254).
    pub fn facing(self) -> Option<BlockSide> {
        match self {
            BlockSide::Left => Some(BlockSide::Right),
            BlockSide::Right => Some(BlockSide::Left),
            BlockSide::Top | BlockSide::Bottom => None,
        }
    }

    /// The top and the bottom side: their places run from the left and share the number of `top` (11.2).
    pub fn horizontal(self) -> bool {
        matches!(self, BlockSide::Top | BlockSide::Bottom)
    }

    /// Which terminal of a pass-through pair the name alone means on this side: the output on the right and the
    /// bottom, the input on the left and the top (11.2).
    pub fn means_output(self) -> bool {
        matches!(self, BlockSide::Right | BlockSide::Bottom)
    }
}

impl BandPlace {
    /// As the section writes it, after `band`.
    pub fn word(self) -> &'static str {
        match self {
            BandPlace::Hidden => "hidden",
            BandPlace::Inside => "inside",
            BandPlace::Above => "above",
        }
    }

    pub fn from_word(word: &str) -> Option<BandPlace> {
        [BandPlace::Hidden, BandPlace::Inside, BandPlace::Above].into_iter().find(|band| band.word() == word)
    }
}

/// The least and the most places of a side (spec 11.2, *proposed*): the top side keeps the place of `after:`, so 1 at
/// the least; the left and right sides may have none, for a block whose terminals are all on its top side (16 × 8 at
/// the least).
pub const MAX_PLACES: u32 = 64;

/// The places that a size of a side, `top` or `left`, may give (11.2).
pub fn places_range(side: BlockSide) -> std::ops::RangeInclusive<u32> {
    if side == BlockSide::Top { 1..=MAX_PLACES } else { 0..=MAX_PLACES }
}

/// The places of the top side of a block of 40 without `top` (visual notation 3.2: its width over 8, rounded down, less
/// one).
pub const DEFAULT_TOP: u32 = 4;

/// A place as a line gives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    Number(u32),
    Last,
    Middle,
}

/// The places of a side of `places`, odd when it holds a `middle` (11.2: `left 4` then gives 5).
pub fn odd_when_middle(places: u32, middle: bool) -> u32 {
    if middle && places.is_multiple_of(2) { places.saturating_add(1) } else { places }
}

/// The number of a place on a side of `count` places.
pub fn place_number(place: Place, count: u32) -> u32 {
    match place {
        Place::Number(number) => number,
        Place::Last => count,
        Place::Middle => count / 2 + 1,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Icon {
    pub id: Id,
    pub comments: Attached,
    /// The text of the width of the grid, and of its height too when `height` is `None` (`icon 32`): `check`
    /// evaluates them (`LC5008`, spec 11.1).
    pub grid: Name,
    /// The text of the height of a grid written with two numbers (`icon 48 32`).
    pub height: Option<Name>,
    pub items: Vec<IconItem>,
    pub end: Vec<Comment>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IconItem {
    pub id: Id,
    pub comments: Attached,
    pub shape: IconShape,
    /// `width 3`: the stroke of the shape, in units of the grid (spec 11.1); `check` judges it (`LC5019`).
    pub width: Option<Numeral>,
    pub fill: bool,
    pub accent: Option<Path>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IconShape {
    Rect { from: Point, to: Point, radius: Option<Numeral> },
    Circle { center: Point, radius: Numeral },
    Line { from: Point, to: Point },
    Path { data: Box<str> },
    Text { text: Box<str>, at: Point, size: Option<Numeral> },
}

#[cfg(test)]
mod tests {
    use labcraft_types::{Interner, Position};

    use super::*;

    fn span(line: u32) -> Span {
        Span { start: Position { line, column: 1 }, end: Position { line, column: 2 } }
    }

    #[test]
    fn a_source_map_gives_back_what_it_was_given() {
        let mut map = SourceMap::default();
        assert!(map.is_empty());
        let (a, b) = (map.add(span(1)), map.add(span(2)));
        assert_ne!(a, b);
        assert_eq!((map.span(a), map.span(b), map.len()), (Some(span(1)), Some(span(2)), 2));
    }

    #[test]
    fn an_id_past_the_end_gives_no_span() {
        let mut other = SourceMap::default();
        other.add(span(1));
        let foreign = other.add(span(2));
        assert_eq!(SourceMap::default().span(foreign), None);
    }

    #[test]
    fn a_path_lists_its_segments_in_order() {
        let mut names = Interner::new();
        let (a, b, c) = (names.intern("a"), names.intern("b"), names.intern("c"));
        let id = SourceMap::default().add(span(1));
        let path = Path { id, first: a, rest: Box::new([b, c]) };
        assert_eq!(path.segments().collect::<Vec<_>>(), [a, b, c]);
    }

    /// A file of 16 MiB can hold 8 million operands (`[a,a,a…`): each byte counts here.
    #[test]
    fn what_a_file_can_repeat_stays_small() {
        assert!(size_of::<Operand>() <= 32, "{}", size_of::<Operand>());
        assert!(size_of::<Statement>() <= 88, "{}", size_of::<Statement>());
    }
}
