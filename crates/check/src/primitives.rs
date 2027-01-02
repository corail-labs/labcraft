//! The signatures of the primitives, as data, in the form of appendix A of the spec (`docs/architecture.md`, section 5).
//! Their bodies stay in `runtime` (M0b), which tests that each signature has one. Pass 3 reads what a call binds to: names,
//! kinds, defaults, how many outputs. Pass 4 reads their types and the rules of units. A test compares this table with
//! appendix A, defaults included.

use labcraft_types::Bound;

/// A library of the language, which a `use` always finds and nothing replaces (`docs/cli.md`, section 3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PrimitiveLibrary {
    Core,
    String,
    Array,
    Errors,
    Time,
    Ui,
    /// Added after M0 (0.5.0): it ranks after the folders of the project (`docs/cli.md`, section 3, rule 1).
    Bytes,
    /// Added in 0.7.0 (spec A.5), as `bytes` was.
    Queue,
    /// Added in 0.7.0 (spec A.5), as `bytes` was.
    Notifier,
}

impl PrimitiveLibrary {
    pub const ALL: &'static [PrimitiveLibrary] = &[
        PrimitiveLibrary::Core,
        PrimitiveLibrary::String,
        PrimitiveLibrary::Array,
        PrimitiveLibrary::Errors,
        PrimitiveLibrary::Time,
        PrimitiveLibrary::Ui,
        PrimitiveLibrary::Bytes,
        PrimitiveLibrary::Queue,
        PrimitiveLibrary::Notifier,
    ];

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "core" => Some(PrimitiveLibrary::Core),
            "string" => Some(PrimitiveLibrary::String),
            "array" => Some(PrimitiveLibrary::Array),
            "errors" => Some(PrimitiveLibrary::Errors),
            "time" => Some(PrimitiveLibrary::Time),
            "ui" => Some(PrimitiveLibrary::Ui),
            "bytes" => Some(PrimitiveLibrary::Bytes),
            "queue" => Some(PrimitiveLibrary::Queue),
            "notifier" => Some(PrimitiveLibrary::Notifier),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            PrimitiveLibrary::Core => "core",
            PrimitiveLibrary::String => "string",
            PrimitiveLibrary::Array => "array",
            PrimitiveLibrary::Errors => "errors",
            PrimitiveLibrary::Time => "time",
            PrimitiveLibrary::Ui => "ui",
            PrimitiveLibrary::Bytes => "bytes",
            PrimitiveLibrary::Queue => "queue",
            PrimitiveLibrary::Notifier => "notifier",
        }
    }

    /// A primitive library added after `core`, `string`, `array`, `errors`, `time` and `ui`: a folder of the project of its
    /// name, or one of a `--lib-path`, replaces it, as for a library shipped with LabCraft (spec 14.1, new words;
    /// `docs/cli.md`, section 3, rule 1).
    pub fn gives_way(self) -> bool {
        matches!(self, PrimitiveLibrary::Bytes | PrimitiveLibrary::Queue | PrimitiveLibrary::Notifier)
    }
}

/// What a parameter takes (R-1, R-5): a kind other than `Value` shows in place of a type in appendix A.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParamKind {
    Value,
    /// `[V]`
    Unit,
    /// `io.timeout`
    Category,
    /// A panel element, even if an input or an output has its name.
    Element,
}

/// The type of a parameter or an output, in the form of appendix A.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrimitiveTy {
    Bool,
    I32,
    F32,
    F64,
    U8,
    U16,
    I16,
    U32,
    I64,
    Text,
    Texts,
    Bytes,
    /// `[u8]`
    U8s,
    Timestamp,
    Duration,
    Error,
    /// The type variable at this position.
    Var(usize),
    /// An array of it.
    ArrayOf(usize),
    /// An array of arrays of it, whose rows are free: `[[T]]`.
    Rows(usize),
    /// An array of two dimensions of it, which is rectangular: `[T; 2]`.
    Rectangle(usize),
    /// `queue<T>` of the type variable at this position (spec A.5).
    QueueOf(usize),
    /// `notifier<T>` of the type variable at this position (spec A.5).
    NotifierOf(usize),
    /// `fn(…) -> (…)`
    Function,
    /// A parameter of a kind other than `Value`, which shows that kind in place of a type.
    None,
}

impl PrimitiveTy {
    /// The number type it is, without a unit; None for any other.
    pub fn number_kind(self) -> Option<labcraft_types::NumberKind> {
        use labcraft_types::NumberKind;
        Some(match self {
            PrimitiveTy::I32 => NumberKind::I32,
            PrimitiveTy::F32 => NumberKind::F32,
            PrimitiveTy::F64 => NumberKind::F64,
            PrimitiveTy::U8 => NumberKind::U8,
            PrimitiveTy::U16 => NumberKind::U16,
            PrimitiveTy::I16 => NumberKind::I16,
            PrimitiveTy::U32 => NumberKind::U32,
            PrimitiveTy::I64 => NumberKind::I64,
            PrimitiveTy::Bool
            | PrimitiveTy::Text
            | PrimitiveTy::Texts
            | PrimitiveTy::Bytes
            | PrimitiveTy::U8s
            | PrimitiveTy::Timestamp
            | PrimitiveTy::Duration
            | PrimitiveTy::Error
            | PrimitiveTy::Var(_)
            | PrimitiveTy::ArrayOf(_)
            | PrimitiveTy::Rows(_)
            | PrimitiveTy::Rectangle(_)
            | PrimitiveTy::QueueOf(_)
            | PrimitiveTy::NotifierOf(_)
            | PrimitiveTy::Function
            | PrimitiveTy::None => return None,
        })
    }

    /// As appendix A writes it, its type variables named by `variables` (`T` past them); empty for [`PrimitiveTy::None`].
    pub fn text(self, variables: &[&str]) -> String {
        let variable = |index: usize| variables.get(index).copied().unwrap_or("T").to_owned();
        match self {
            PrimitiveTy::Bool => "bool".to_owned(),
            PrimitiveTy::I32 => "i32".to_owned(),
            PrimitiveTy::F32 => "f32".to_owned(),
            PrimitiveTy::F64 => "f64".to_owned(),
            PrimitiveTy::U8 => "u8".to_owned(),
            PrimitiveTy::U16 => "u16".to_owned(),
            PrimitiveTy::I16 => "i16".to_owned(),
            PrimitiveTy::U32 => "u32".to_owned(),
            PrimitiveTy::I64 => "i64".to_owned(),
            PrimitiveTy::Text => "string".to_owned(),
            PrimitiveTy::Texts => "[string]".to_owned(),
            PrimitiveTy::Bytes => "bytes".to_owned(),
            PrimitiveTy::U8s => "[u8]".to_owned(),
            PrimitiveTy::Timestamp => "timestamp".to_owned(),
            PrimitiveTy::Duration => "duration".to_owned(),
            PrimitiveTy::Error => "error".to_owned(),
            PrimitiveTy::Var(index) => variable(index),
            PrimitiveTy::ArrayOf(index) => format!("[{}]", variable(index)),
            PrimitiveTy::Rows(index) => format!("[[{}]]", variable(index)),
            PrimitiveTy::Rectangle(index) => format!("[{}; 2]", variable(index)),
            PrimitiveTy::QueueOf(index) => format!("queue<{}>", variable(index)),
            PrimitiveTy::NotifierOf(index) => format!("notifier<{}>", variable(index)),
            PrimitiveTy::Function => "fn(\u{2026}) -> (\u{2026})".to_owned(),
            PrimitiveTy::None => String::new(),
        }
    }
}

/// What an output is. A rule of 3.3 cannot be said by a type alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrimitiveOutput {
    Is(PrimitiveTy),
    /// `A·B`: the exponents add.
    Product,
    /// `A/B`: the exponents subtract, and integers give an `f64` (3.4).
    Quotient,
    /// `√T`: the exponents are halved, and integers give an `f64`.
    Root,
    /// `T^exponent`, and integers give an `f64`.
    Power,
    /// `f64[unit]`
    WithUnit,
    /// `[T]`, and what is rectangular stays so, since it loses whole rows.
    Slice,
    /// `[T]`, and integers give an `[f64]` (3.4).
    Floats,
}

/// What a parameter takes when no wire reaches it, as appendix A writes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrimitiveDefault {
    /// `none`, for an `err` input.
    NoError,
    /// `0`
    Zero,
    /// `""`
    EmptyText,
    /// `false`
    False,
    /// `…`: the `length` of `array.slice`, which reaches the end of the array. It is no constant.
    ToTheEnd,
    /// `…`: a `timeout:` of `queue` or `notifier` left unwired, which waits without bound (spec A.5, 8.3). It is no
    /// constant.
    NoBound,
}

impl PrimitiveDefault {
    /// As appendix A writes it: `none`, `0`, `""`, `…`.
    pub fn text(self) -> &'static str {
        match self {
            PrimitiveDefault::NoError => "none",
            PrimitiveDefault::Zero => "0",
            PrimitiveDefault::EmptyText => "\"\"",
            PrimitiveDefault::False => "false",
            PrimitiveDefault::ToTheEnd | PrimitiveDefault::NoBound => "\u{2026}",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PrimitiveParam {
    pub name: &'static str,
    pub kind: ParamKind,
    pub ty: PrimitiveTy,
    pub default: Option<PrimitiveDefault>,
    pub variadic: bool,
}

const fn param(name: &'static str, kind: ParamKind, ty: PrimitiveTy, default: Option<PrimitiveDefault>, variadic: bool) -> PrimitiveParam {
    PrimitiveParam { name, kind, ty, default, variadic }
}

const fn value(name: &'static str, ty: PrimitiveTy) -> PrimitiveParam {
    param(name, ParamKind::Value, ty, None, false)
}

const fn default(name: &'static str, ty: PrimitiveTy, value: PrimitiveDefault) -> PrimitiveParam {
    param(name, ParamKind::Value, ty, Some(value), false)
}

const fn variadic(name: &'static str, ty: PrimitiveTy) -> PrimitiveParam {
    param(name, ParamKind::Value, ty, None, true)
}

const fn unit(name: &'static str) -> PrimitiveParam {
    param(name, ParamKind::Unit, PrimitiveTy::None, None, false)
}

const fn category(name: &'static str) -> PrimitiveParam {
    param(name, ParamKind::Category, PrimitiveTy::None, None, false)
}

const fn element(name: &'static str) -> PrimitiveParam {
    param(name, ParamKind::Element, PrimitiveTy::None, None, false)
}

/// The type variables of a primitive, which a call can write: `array.len<f64>(values)`.
#[derive(Clone, Copy, Debug)]
pub struct Variables {
    pub names: &'static [&'static str],
    /// What bounds them all (3.5): `None` for a variable that stands for any type.
    pub bound: Option<Bound>,
}

impl Variables {
    /// They are bound by `Number` (3.5).
    pub fn numbers(self) -> bool {
        self.bound == Some(Bound::Number)
    }
}

const NO_VARIABLE: Variables = Variables { names: &[], bound: None };
const T_NUMBER: Variables = Variables { names: &["T"], bound: Some(Bound::Number) };
const AB_NUMBERS: Variables = Variables { names: &["A", "B"], bound: Some(Bound::Number) };
const T: Variables = Variables { names: &["T"], bound: None };
const T_BITS: Variables = Variables { names: &["T"], bound: Some(Bound::Bits) };
const T_INTEGER: Variables = Variables { names: &["T"], bound: Some(Bound::Integer) };

#[derive(Clone, Copy, Debug)]
pub struct Primitive {
    pub library: PrimitiveLibrary,
    pub name: &'static str,
    pub variables: Variables,
    pub params: &'static [PrimitiveParam],
    /// `None` for `core.call`, whose outputs are those of the function it runs.
    pub outputs: Option<&'static [&'static str]>,
    /// One per output.
    pub results: &'static [PrimitiveOutput],
    /// It takes more than its parameters: an input per field of a template (5.4), or those of the function it runs.
    pub open: bool,
}

impl Primitive {
    /// It behaves as a function marked `always` (spec 7.2): it runs after an error on `err` and passes that error on.
    /// `queue.close` (spec A.5), and `time.now` and `time.elapsed`, which still read the clock (spec A.2).
    pub fn always(&self) -> bool {
        matches!((self.library, self.name), (PrimitiveLibrary::Queue, "close")) || self.only_passes_err()
    }

    /// Its `err` output gives the error it received and never one of its own, so that none is lost there when its `err` input
    /// is not given (spec 7.5, `LC4101`): `time.now` and `time.elapsed`.
    pub fn only_passes_err(&self) -> bool {
        matches!((self.library, self.name), (PrimitiveLibrary::Time, "now" | "elapsed"))
    }

    /// It waits for another loop (spec 8.1, `LC4010`): `queue.enqueue`, `queue.dequeue` and `notifier.wait`. `queue.new`,
    /// `queue.close`, `notifier.new`, `notifier.send` and `notifier.latest` do not.
    pub fn waits(&self) -> bool {
        matches!((self.library, self.name), (PrimitiveLibrary::Queue, "enqueue" | "dequeue") | (PrimitiveLibrary::Notifier, "wait"))
    }
}

/// The functions of the libraries shipped with LabCraft of which the same is true as of [`Primitive::only_passes_err`], by library
/// and name. A list here, since there is one: at the second library that needs it, it becomes a key of the manifest, as
/// `always` is. A library of the user that bears the name is not meant, since nothing says that its function cannot fail.
pub const SHIPPED_THAT_ONLY_PASS_ERR: &[(&str, &str)] = &[("console", "write_line")];

/// The primitive of this library and this name, as [`crate::Meaning::Primitive`] names it once resolved.
pub fn primitive(library: PrimitiveLibrary, name: &str) -> Option<&'static Primitive> {
    PRIMITIVES.iter().find(|primitive| primitive.library == library && primitive.name == name)
}

const fn f(
    library: PrimitiveLibrary,
    name: &'static str,
    variables: Variables,
    params: &'static [PrimitiveParam],
    outputs: &'static [&'static str],
    results: &'static [PrimitiveOutput],
) -> Primitive {
    Primitive { library, name, variables, params, outputs: Some(outputs), results, open: false }
}

use PrimitiveDefault::{EmptyText, False, NoBound, NoError, ToTheEnd, Zero};
use PrimitiveLibrary::{Array, Bytes as Octets, Core, Errors, Notifier, Queue, String as Strings, Time, Ui};
use PrimitiveOutput::{Floats, Is, Power, Product, Quotient, Root, Slice, WithUnit};
use PrimitiveTy::{
    ArrayOf, Bool, Bytes, Duration, Error, F32, F64, Function, I16, I32, I64, NotifierOf, QueueOf, Rectangle, Rows, Text, Texts, Timestamp, U8, U8s,
    U16, U32, Var,
};

const V0: PrimitiveTy = Var(0);

const SAME_TWICE: &[PrimitiveParam] = &[value("a", V0), value("b", V0)];
const SHIFT: &[PrimitiveParam] = &[value("x", V0), value("count", I32)];
const ONE_VALUE: &[PrimitiveParam] = &[value("x", V0)];
const ONE_F64: &[PrimitiveParam] = &[value("x", F64)];
const RESULT: &[&str] = &["result"];
const ARRAY: &[&str] = &["array"];
const ARRAY_ERR: &[&str] = &["array", "err"];
const ERR: &[&str] = &["err"];
const VALUE_ERR: &[&str] = &["value", "err"];
const TEXT_ERR: &[PrimitiveParam] = &[value("text", Text), default("err", Error, NoError)];
const GIVES_V0: &[PrimitiveOutput] = &[Is(V0)];
const GIVES_BOOL: &[PrimitiveOutput] = &[Is(Bool)];
const GIVES_F64: &[PrimitiveOutput] = &[Is(F64)];
const GIVES_I32: &[PrimitiveOutput] = &[Is(I32)];
const GIVES_ERROR: &[PrimitiveOutput] = &[Is(Error)];
const GIVES_TEXT: &[PrimitiveOutput] = &[Is(Text)];
const DATA: &[&str] = &["data"];
const DATA_ERR: &[&str] = &["data", "err"];
const GIVES_BYTES: &[PrimitiveOutput] = &[Is(Bytes)];
const GIVES_BYTES_ERROR: &[PrimitiveOutput] = &[Is(Bytes), Is(Error)];
/// `bytes.read_u8`: no `little_endian`, a single byte has no order.
const READ_ONE: &[PrimitiveParam] = &[value("data", Bytes), value("position", I32), default("err", Error, NoError)];
const READ: &[PrimitiveParam] =
    &[value("data", Bytes), value("position", I32), default("little_endian", Bool, False), default("err", Error, NoError)];
const FROM_ONE: &[PrimitiveParam] = &[value("value", I64), default("err", Error, NoError)];
const FROM: &[PrimitiveParam] = &[value("value", I64), default("little_endian", Bool, False), default("err", Error, NoError)];

/// Every primitive of the language, in the order of appendix A.
pub const PRIMITIVES: &[Primitive] = &[
    f(Core, "add", T_NUMBER, SAME_TWICE, RESULT, GIVES_V0),
    f(Core, "sub", T_NUMBER, SAME_TWICE, RESULT, GIVES_V0),
    f(Core, "mul", AB_NUMBERS, &[value("a", V0), value("b", Var(1))], RESULT, &[Product]),
    f(Core, "div", AB_NUMBERS, &[value("a", V0), value("b", Var(1))], RESULT, &[Quotient]),
    f(Core, "abs", T_NUMBER, ONE_VALUE, RESULT, GIVES_V0),
    f(Core, "neg", T_NUMBER, ONE_VALUE, RESULT, GIVES_V0),
    f(Core, "sqrt", T_NUMBER, ONE_VALUE, RESULT, &[Root]),
    f(Core, "pow", T_NUMBER, &[value("x", V0), value("exponent", I32)], RESULT, &[Power]),
    f(Core, "min", T_NUMBER, SAME_TWICE, RESULT, GIVES_V0),
    f(Core, "max", T_NUMBER, SAME_TWICE, RESULT, GIVES_V0),
    f(Core, "lt", T_NUMBER, SAME_TWICE, RESULT, GIVES_BOOL),
    f(Core, "le", T_NUMBER, SAME_TWICE, RESULT, GIVES_BOOL),
    f(Core, "gt", T_NUMBER, SAME_TWICE, RESULT, GIVES_BOOL),
    f(Core, "ge", T_NUMBER, SAME_TWICE, RESULT, GIVES_BOOL),
    f(Core, "eq", T, SAME_TWICE, RESULT, GIVES_BOOL),
    f(Core, "ne", T, SAME_TWICE, RESULT, GIVES_BOOL),
    f(Core, "and", T_BITS, SAME_TWICE, RESULT, GIVES_V0),
    f(Core, "or", T_BITS, SAME_TWICE, RESULT, GIVES_V0),
    f(Core, "xor", T_BITS, SAME_TWICE, RESULT, GIVES_V0),
    f(Core, "not", T_BITS, &[value("a", V0)], RESULT, GIVES_V0),
    f(Core, "shl", T_INTEGER, SHIFT, RESULT, GIVES_V0),
    f(Core, "shr", T_INTEGER, SHIFT, RESULT, GIVES_V0),
    f(Core, "quotient", T_INTEGER, SAME_TWICE, RESULT, GIVES_V0),
    f(Core, "remainder", T_INTEGER, SAME_TWICE, RESULT, GIVES_V0),
    f(Core, "select", T, &[value("condition", Bool), value("if_true", V0), value("if_false", V0)], RESULT, GIVES_V0),
    f(Core, "with_unit", NO_VARIABLE, &[value("x", F64), unit("unit")], RESULT, &[WithUnit]),
    f(Core, "unitless", T_NUMBER, &[value("x", V0), unit("unit")], RESULT, GIVES_F64),
    f(Core, "to_i32", NO_VARIABLE, ONE_F64, RESULT, GIVES_I32),
    f(Core, "round_to_i32", NO_VARIABLE, ONE_F64, RESULT, GIVES_I32),
    f(Core, "to_f32", NO_VARIABLE, ONE_F64, RESULT, &[Is(F32)]),
    Primitive {
        library: Core,
        name: "call",
        variables: NO_VARIABLE,
        params: &[value("function", Function)],
        outputs: None,
        results: &[],
        open: true,
    },
    f(Array, "len", T, &[value("array", ArrayOf(0))], &["length"], GIVES_I32),
    f(Array, "get", T, &[value("array", ArrayOf(0)), value("index", I32), default("err", Error, NoError)], &["item", "err"], &[Is(V0), Is(Error)]),
    f(
        Array,
        "set",
        T,
        &[value("array", ArrayOf(0)), value("index", I32), value("item", V0), default("err", Error, NoError)],
        ARRAY_ERR,
        &[Is(ArrayOf(0)), Is(Error)],
    ),
    f(Array, "push", T, &[value("array", ArrayOf(0)), value("item", V0)], ARRAY, &[Is(ArrayOf(0))]),
    f(Array, "concat", T, &[variadic("parts", ArrayOf(0))], ARRAY, &[Is(ArrayOf(0))]),
    f(Array, "repeat", T, &[value("item", V0), value("count", I32), default("err", Error, NoError)], ARRAY_ERR, &[Is(ArrayOf(0)), Is(Error)]),
    f(
        Array,
        "slice",
        T,
        &[value("array", ArrayOf(0)), default("start", I32, Zero), default("length", I32, ToTheEnd), default("err", Error, NoError)],
        ARRAY_ERR,
        &[Slice, Is(Error)],
    ),
    f(Array, "from_rows", T, &[value("rows", Rows(0)), default("err", Error, NoError)], ARRAY_ERR, &[Is(Rectangle(0)), Is(Error)]),
    f(Array, "to_rows", T, &[value("array", Rectangle(0))], &["rows"], &[Is(Rows(0))]),
    f(Array, "sum", T_NUMBER, &[value("values", ArrayOf(0))], &["sum"], GIVES_V0),
    f(
        Array,
        "ramp",
        T_NUMBER,
        &[value("start", V0), value("stop", V0), value("count", I32), default("err", Error, NoError)],
        ARRAY_ERR,
        &[Floats, Is(Error)],
    ),
    f(Array, "sort", T_NUMBER, &[value("values", ArrayOf(0)), default("descending", Bool, False)], ARRAY, &[Is(ArrayOf(0))]),
    f(Array, "reverse", T, &[value("array", ArrayOf(0))], ARRAY, &[Slice]),
    f(Strings, "concat", NO_VARIABLE, &[variadic("parts", Text)], &["text"], GIVES_TEXT),
    f(Strings, "join", NO_VARIABLE, &[value("parts", Texts)], &["text"], GIVES_TEXT),
    Primitive {
        library: Strings,
        name: "format",
        variables: NO_VARIABLE,
        params: &[value("template", Text)],
        outputs: Some(&["text"]),
        results: GIVES_TEXT,
        open: true,
    },
    f(Strings, "split", NO_VARIABLE, &[value("text", Text), value("separator", Text)], &["parts"], &[Is(Texts)]),
    f(Strings, "to_f64", NO_VARIABLE, TEXT_ERR, VALUE_ERR, &[Is(F64), Is(Error)]),
    f(Strings, "to_i32", NO_VARIABLE, TEXT_ERR, VALUE_ERR, &[Is(I32), Is(Error)]),
    f(Time, "now", NO_VARIABLE, &[default("err", Error, NoError)], &["timestamp", "err"], &[Is(Timestamp), Is(Error)]),
    f(Time, "elapsed", NO_VARIABLE, &[value("since", Timestamp), default("err", Error, NoError)], &["duration", "err"], &[Is(Duration), Is(Error)]),
    f(Time, "wait", NO_VARIABLE, &[value("duration", Duration), default("err", Error, NoError)], ERR, GIVES_ERROR),
    f(Errors, "make", NO_VARIABLE, &[category("category"), default("code", I32, Zero), default("message", Text, EmptyText)], ERR, GIVES_ERROR),
    f(
        Errors,
        "raise_if",
        NO_VARIABLE,
        &[value("condition", Bool), category("category"), default("message", Text, EmptyText), default("err", Error, NoError)],
        ERR,
        GIVES_ERROR,
    ),
    f(Errors, "merge", NO_VARIABLE, &[variadic("errs", Error)], ERR, GIVES_ERROR),
    f(Errors, "clear", NO_VARIABLE, &[value("e", Error)], ERR, GIVES_ERROR),
    f(Ui, "get", T, &[element("element")], &["value"], GIVES_V0),
    f(Ui, "set", T, &[element("element"), value("value", V0)], &["value"], GIVES_V0),
    f(Octets, "len", NO_VARIABLE, &[value("data", Bytes)], &["length"], GIVES_I32),
    f(Octets, "concat", NO_VARIABLE, &[variadic("parts", Bytes)], DATA, GIVES_BYTES),
    f(
        Octets,
        "slice",
        NO_VARIABLE,
        &[value("data", Bytes), default("start", I32, Zero), default("length", I32, ToTheEnd), default("err", Error, NoError)],
        DATA_ERR,
        GIVES_BYTES_ERROR,
    ),
    f(Octets, "from_array", NO_VARIABLE, &[value("values", U8s)], DATA, GIVES_BYTES),
    f(Octets, "to_array", NO_VARIABLE, &[value("data", Bytes)], &["values"], &[Is(U8s)]),
    f(Octets, "from_string", NO_VARIABLE, &[value("text", Text)], DATA, GIVES_BYTES),
    f(Octets, "to_string", NO_VARIABLE, &[value("data", Bytes), default("err", Error, NoError)], &["text", "err"], &[Is(Text), Is(Error)]),
    f(Octets, "read_u8", NO_VARIABLE, READ_ONE, VALUE_ERR, &[Is(U8), Is(Error)]),
    f(Octets, "read_u16", NO_VARIABLE, READ, VALUE_ERR, &[Is(U16), Is(Error)]),
    f(Octets, "read_i16", NO_VARIABLE, READ, VALUE_ERR, &[Is(I16), Is(Error)]),
    f(Octets, "read_u32", NO_VARIABLE, READ, VALUE_ERR, &[Is(U32), Is(Error)]),
    f(Octets, "read_i32", NO_VARIABLE, READ, VALUE_ERR, &[Is(I32), Is(Error)]),
    f(Octets, "read_f32", NO_VARIABLE, READ, VALUE_ERR, &[Is(F32), Is(Error)]),
    f(Octets, "from_u8", NO_VARIABLE, FROM_ONE, DATA_ERR, GIVES_BYTES_ERROR),
    f(Octets, "from_u16", NO_VARIABLE, FROM, DATA_ERR, GIVES_BYTES_ERROR),
    f(Octets, "from_i16", NO_VARIABLE, FROM, DATA_ERR, GIVES_BYTES_ERROR),
    f(Octets, "from_u32", NO_VARIABLE, FROM, DATA_ERR, GIVES_BYTES_ERROR),
    f(Octets, "from_i32", NO_VARIABLE, FROM, DATA_ERR, GIVES_BYTES_ERROR),
    f(Octets, "from_f32", NO_VARIABLE, &[value("value", F64), default("little_endian", Bool, False)], DATA, GIVES_BYTES),
    f(Queue, "new", T, &[value("capacity", I32), default("err", Error, NoError)], &["queue", "err"], &[Is(QueueOf(0)), Is(Error)]),
    f(
        Queue,
        "enqueue",
        T,
        &[value("queue", QueueOf(0)), value("value", V0), default("timeout", Duration, NoBound), default("err", Error, NoError)],
        ERR,
        GIVES_ERROR,
    ),
    f(
        Queue,
        "dequeue",
        T,
        &[value("queue", QueueOf(0)), default("timeout", Duration, NoBound), default("err", Error, NoError)],
        VALUE_ERR,
        &[Is(V0), Is(Error)],
    ),
    f(Queue, "close", T, &[value("queue", QueueOf(0)), default("err", Error, NoError)], ERR, GIVES_ERROR),
    f(Notifier, "new", T, &[value("initial", V0)], &["notifier"], &[Is(NotifierOf(0))]),
    f(Notifier, "send", T, &[value("notifier", NotifierOf(0)), value("value", V0), default("err", Error, NoError)], ERR, GIVES_ERROR),
    f(Notifier, "latest", T, &[value("notifier", NotifierOf(0))], &["value"], GIVES_V0),
    f(
        Notifier,
        "wait",
        T,
        &[value("notifier", NotifierOf(0)), default("timeout", Duration, NoBound), default("err", Error, NoError)],
        VALUE_ERR,
        &[Is(V0), Is(Error)],
    ),
];

#[cfg(test)]
#[allow(clippy::string_slice)]
mod tests {
    use super::*;

    /// What appendix A says "same for": they have no line of their own, and the same signature as the line that says it.
    const WRITTEN_AS_ANOTHER: [(&str, &str); 6] = [("le", "lt"), ("gt", "lt"), ("ge", "lt"), ("ne", "eq"), ("or", "and"), ("xor", "and")];

    const SPEC: &str = include_str!("../../../docs/language-spec-v0.md");

    /// The commas that are not inside brackets of any kind: `fn(…) -> (…)` and `a: [T]` are one parameter each.
    fn split_commas(text: &str) -> Vec<&str> {
        let (mut parts, mut depth, mut start, mut before) = (Vec::new(), 0, 0, ' ');
        for (index, c) in text.char_indices() {
            match c {
                '(' | '[' | '<' => depth += 1,
                // The `>` of `->` closes nothing.
                '>' if before == '-' => {}
                ')' | ']' | '>' => depth -= 1,
                ',' if depth == 0 => {
                    parts.push(text[start..index].trim());
                    start = index + 1;
                }
                _ => {}
            }
            before = c;
        }
        parts.push(text[start..].trim());
        parts.retain(|part| !part.is_empty());
        parts
    }

    /// The text after the `(` that starts `text`, up to its `)`, and what follows.
    fn inside_parentheses(text: &str) -> (&str, &str) {
        let mut depth = 0;
        for (index, c) in text.char_indices() {
            match c {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        return (&text[1..index], &text[index + 1..]);
                    }
                }
                _ => {}
            }
        }
        panic!("no closing parenthesis in {text}");
    }

    struct Written {
        name: String,
        generics: Vec<String>,
        params: Vec<String>,
        outputs: Vec<String>,
    }

    /// The declarations of A.1, A.2 and A.5, which can run over several lines.
    fn appendix() -> Vec<Written> {
        let (_, after) = SPEC.split_once("## Appendix A. Library signatures").unwrap();
        let (first, rest) = after.split_once("### A.3").unwrap();
        let (_, channels) = rest.split_once("### A.5").unwrap();
        let channels = channels.split_once("\n## ").map_or(channels, |(inside, _)| inside);
        let section = format!("{first}{channels}");
        let mut found = Vec::new();
        for block in section.split("```text").skip(1) {
            let (block, _) = block.split_once("```").unwrap();
            let lines: Vec<&str> = block.lines().map(|line| line.split("//").next().unwrap().trim()).collect();
            let joined = lines.join(" ");
            for declaration in joined.split("fn ").filter(|text| text.contains(".") && !text.trim().is_empty()) {
                let declaration = declaration.trim();
                let Some(open) = declaration.find(['<', '(']) else { continue };
                let name = declaration[..open].to_owned();
                let mut rest = &declaration[open..];
                let mut generics = Vec::new();
                if rest.starts_with('<') {
                    let close = rest.find('>').unwrap();
                    generics = split_commas(&rest[1..close]).into_iter().map(str::to_owned).collect();
                    rest = &rest[close + 1..];
                }
                let (params, after_params) = inside_parentheses(rest);
                let (_, outputs) = after_params.split_once("->").unwrap();
                let (outputs, _) = inside_parentheses(outputs.trim());
                found.push(Written {
                    name,
                    generics,
                    params: split_commas(params).into_iter().map(str::to_owned).collect(),
                    outputs: split_commas(outputs).into_iter().map(str::to_owned).collect(),
                });
            }
        }
        found
    }

    fn describe(param: &PrimitiveParam) -> String {
        let kind = match param.kind {
            ParamKind::Value => "",
            ParamKind::Unit => " kind unit",
            ParamKind::Category => " kind category",
            ParamKind::Element => " kind element",
        };
        let default = match param.default {
            None => "",
            Some(NoError) => " = none",
            Some(Zero) => " = 0",
            Some(EmptyText) => " = \"\"",
            Some(False) => " = false",
            Some(ToTheEnd | NoBound) => " = …",
        };
        format!("{}{kind}{default}{}", param.name, if param.variadic { " ..." } else { "" })
    }

    fn type_text(ty: PrimitiveTy, variables: &[&str]) -> String {
        let variable = |index: usize| variables.get(index).copied().unwrap_or("?").to_owned();
        match ty {
            Bool => "bool".to_owned(),
            I32 => "i32".to_owned(),
            F32 => "f32".to_owned(),
            F64 => "f64".to_owned(),
            U8 => "u8".to_owned(),
            U16 => "u16".to_owned(),
            I16 => "i16".to_owned(),
            U32 => "u32".to_owned(),
            I64 => "i64".to_owned(),
            Text => "string".to_owned(),
            Texts => "[string]".to_owned(),
            Bytes => "bytes".to_owned(),
            U8s => "[u8]".to_owned(),
            Timestamp => "timestamp".to_owned(),
            Duration => "duration".to_owned(),
            Error => "error".to_owned(),
            Var(index) => variable(index),
            ArrayOf(index) => format!("[{}]", variable(index)),
            Rows(index) => format!("[[{}]]", variable(index)),
            Rectangle(index) => format!("[{}; 2]", variable(index)),
            QueueOf(index) => format!("queue<{}>", variable(index)),
            NotifierOf(index) => format!("notifier<{}>", variable(index)),
            Function => "fn(…) -> (…)".to_owned(),
            PrimitiveTy::None => String::new(),
        }
    }

    fn output_text(output: PrimitiveOutput, variables: &[&str]) -> String {
        match output {
            Is(ty) => type_text(ty, variables),
            Product => "A·B".to_owned(),
            Quotient => "A/B".to_owned(),
            Root => "√T".to_owned(),
            Power => "T^exponent".to_owned(),
            WithUnit => "f64[unit]".to_owned(),
            Slice | Floats => "[T]".to_owned(),
        }
    }

    /// `a: T`, `err: error = none`, `parts: string...`: the type alone.
    fn written_type(param: &str) -> String {
        let (_, ty) = param.split_once(':').unwrap_or((param, ""));
        let ty = ty.trim();
        if ty.starts_with("kind ") {
            return String::new();
        }
        let ty = ty.split(" =").next().unwrap().trim();
        ty.strip_suffix("...").unwrap_or(ty).to_owned()
    }

    fn describe_written(param: &str) -> String {
        let (name, ty) = param.split_once(':').unwrap_or((param, ""));
        let ty = ty.trim();
        let kind = ty.strip_prefix("kind ").map_or(String::new(), |rest| format!(" kind {}", rest.split_whitespace().next().unwrap()));
        let default = ty.split_once('=').map_or(String::new(), |(_, value)| format!(" = {}", value.trim()));
        format!("{}{kind}{default}{}", name.trim(), if ty.ends_with("...") { " ..." } else { "" })
    }

    #[test]
    fn the_table_says_what_appendix_a_says() {
        let written = appendix();
        assert!(written.len() >= 30, "{}", written.len());
        for declaration in &written {
            let primitive = PRIMITIVES
                .iter()
                .find(|primitive| format!("{}.{}", primitive.library.as_str(), primitive.name) == declaration.name)
                .unwrap_or_else(|| panic!("{} is not in the table", declaration.name));
            let name = &declaration.name;
            let variables = primitive.variables;
            let generics: Vec<String> = variables
                .names
                .iter()
                .map(|variable| variables.bound.map_or_else(|| (*variable).to_owned(), |bound| format!("{variable}: {}", bound.as_str())))
                .collect();
            assert_eq!(generics, declaration.generics, "{name}");
            let params: Vec<&String> = declaration.params.iter().filter(|param| param.as_str() != "…").collect();
            let expected: Vec<String> = params.iter().map(|param| describe_written(param)).collect();
            let table: Vec<String> = primitive.params.iter().map(describe).collect();
            assert_eq!(table, expected, "{name}");
            let written: Vec<String> = params.iter().map(|param| written_type(param)).collect();
            let types: Vec<String> = primitive.params.iter().map(|param| type_text(param.ty, variables.names)).collect();
            assert_eq!(types, written, "{name}");
            assert_eq!(primitive.open, declaration.params.iter().any(|param| param == "…"), "{name}");
            let outputs: Vec<&str> =
                declaration.outputs.iter().filter(|output| output.as_str() != "…").map(|output| output.split(':').next().unwrap().trim()).collect();
            if declaration.outputs.iter().any(|output| output == "…") {
                assert_eq!(primitive.outputs, None, "{name}");
            } else {
                assert_eq!(primitive.outputs, Some(outputs.as_slice()), "{name}");
                let written: Vec<String> =
                    declaration.outputs.iter().map(|output| output.split_once(':').map_or(String::new(), |(_, ty)| ty.trim().to_owned())).collect();
                let types: Vec<String> = primitive.results.iter().map(|output| output_text(*output, variables.names)).collect();
                assert_eq!(types, written, "{name}");
            }
        }
        for primitive in PRIMITIVES {
            let name = format!("{}.{}", primitive.library.as_str(), primitive.name);
            let same_as = WRITTEN_AS_ANOTHER.iter().find(|(row, _)| primitive.library == Core && *row == primitive.name);
            if let Some((_, line)) = same_as {
                let other = PRIMITIVES.iter().find(|other| other.library == Core && other.name == *line).unwrap();
                let shape = |one: &Primitive| format!("{:?} {:?} {:?} {:?} {}", one.variables, one.params, one.outputs, one.results, one.open);
                assert_eq!(shape(primitive), shape(other), "{name}");
            } else {
                assert!(written.iter().any(|declaration| declaration.name == name), "{name} is not in appendix A");
            }
        }
    }
}
