//! Types, interned: a value refers to its type by [`TyId`]. So `a1 = [a0]`, `a2 = [a1]`… cannot make
//! a deep structure to drop, compare or print, and depth has a limit (`LC1006`).

use std::collections::{HashMap, HashSet};
use std::fmt::Write;
use std::sync::Arc;

use crate::limits::MAX_NESTING;
use crate::name::{Interner, Name};
use crate::report::{MAX_TEXT, cut_text};
use crate::unit::Unit;

/// `LC1006`: an array of more than 32 dimensions *(bound proposed)*.
pub const MAX_ARRAY_DIMENSIONS: u32 = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TyId(u32);

impl TyId {
    /// [`Ty::Error`], in every table.
    pub const ERROR: TyId = TyId(0);
}

/// A library once `check` has found it. Two libraries can bear one name, and their types are
/// different: a folder `visa` in a project replaces `visa` for that project, not for `scpi`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LibraryId(u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum NumberKind {
    I8,
    I16,
    I32,
    I64,
    U8,
    U16,
    U32,
    U64,
    F32,
    F64,
    C64,
    C128,
}

impl NumberKind {
    pub const ALL: [NumberKind; 12] = [
        NumberKind::I8,
        NumberKind::I16,
        NumberKind::I32,
        NumberKind::I64,
        NumberKind::U8,
        NumberKind::U16,
        NumberKind::U32,
        NumberKind::U64,
        NumberKind::F32,
        NumberKind::F64,
        NumberKind::C64,
        NumberKind::C128,
    ];

    /// The kind that the language writes so (`f64`).
    pub fn from_name(text: &str) -> Option<NumberKind> {
        NumberKind::ALL.into_iter().find(|kind| kind.as_str() == text)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            NumberKind::I8 => "i8",
            NumberKind::I16 => "i16",
            NumberKind::I32 => "i32",
            NumberKind::I64 => "i64",
            NumberKind::U8 => "u8",
            NumberKind::U16 => "u16",
            NumberKind::U32 => "u32",
            NumberKind::U64 => "u64",
            NumberKind::F32 => "f32",
            NumberKind::F64 => "f64",
            NumberKind::C64 => "c64",
            NumberKind::C128 => "c128",
        }
    }

    pub fn is_integer(self) -> bool {
        !self.is_inexact()
    }

    /// A floating-point or complex number, which a change of scale can go to (spec 3.4).
    pub fn is_inexact(self) -> bool {
        matches!(self, NumberKind::F32 | NumberKind::F64 | NumberKind::C64 | NumberKind::C128)
    }

    pub fn is_complex(self) -> bool {
        matches!(self, NumberKind::C64 | NumberKind::C128)
    }

    /// Bits of an integer, with whether it has a sign.
    fn integer(self) -> Option<(u32, bool)> {
        match self {
            NumberKind::I8 => Some((8, true)),
            NumberKind::I16 => Some((16, true)),
            NumberKind::I32 => Some((32, true)),
            NumberKind::I64 => Some((64, true)),
            NumberKind::U8 => Some((8, false)),
            NumberKind::U16 => Some((16, false)),
            NumberKind::U32 => Some((32, false)),
            NumberKind::U64 => Some((64, false)),
            _ => None,
        }
    }

    /// The closed list of implicit widening (spec 3.4): nothing can be lost. A kind does not widen to itself.
    pub fn widens_to(self, other: NumberKind) -> bool {
        match (self.integer(), other.integer()) {
            (Some((bits, signed)), Some((other_bits, other_signed))) => match (signed, other_signed) {
                (true, true) | (false, false) => bits < other_bits,
                (false, true) => bits < other_bits,
                (true, false) => false,
            },
            (Some((bits, _)), None) => other == NumberKind::F64 && bits <= 32,
            (None, _) => matches!((self, other), (NumberKind::F32, NumberKind::F64) | (NumberKind::C64, NumberKind::C128)),
        }
    }

    /// The smallest kind that both widen to (spec 3.4): `i32` and `f64` give `f64`, and so do `i32` and `f32`.
    pub fn meeting(self, other: NumberKind) -> Option<NumberKind> {
        const BY_SIZE: [NumberKind; 12] = [
            NumberKind::I8,
            NumberKind::U8,
            NumberKind::I16,
            NumberKind::U16,
            NumberKind::I32,
            NumberKind::U32,
            NumberKind::I64,
            NumberKind::U64,
            NumberKind::F32,
            NumberKind::F64,
            NumberKind::C64,
            NumberKind::C128,
        ];
        let reaches = |from: NumberKind, to: NumberKind| from == to || from.widens_to(to);
        BY_SIZE.into_iter().find(|kind| reaches(self, *kind) && reaches(other, *kind))
    }

    /// Where two numbers of one dimension meet in one operation (spec 3.4): [`NumberKind::meeting`], through an `f64` when
    /// their units differ, since a change of scale goes through a floating-point number.
    pub fn meeting_scaled(self, other: NumberKind, same_unit: bool) -> Option<NumberKind> {
        let met = self.meeting(other)?;
        if same_unit || met.is_inexact() {
            return Some(met);
        }
        met.widens_to(NumberKind::F64).then_some(NumberKind::F64)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Variant {
    pub name: Name,
    pub values: Vec<TyId>,
}

/// The bound of a type variable (spec 3.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Bound {
    /// Integers, floats and complex numbers, with any unit; a `duration` counts as an `f64[s]`.
    Number,
    /// The integer types without a unit, `i8` to `u64` (0.5.0).
    Integer,
    /// `bool` or an `Integer` (0.5.0).
    Bits,
}

impl Bound {
    /// The bound that the language writes so (`Number`), as a listing of functions names it.
    pub fn from_name(text: &str) -> Option<Bound> {
        [Bound::Number, Bound::Integer, Bound::Bits].into_iter().find(|bound| bound.as_str() == text)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Bound::Number => "Number",
            Bound::Integer => "Integer",
            Bound::Bits => "Bits",
        }
    }

    /// What the bound takes, as a message of `check` says it: "`string` where `an integer without a unit` is expected".
    pub fn described(self) -> &'static str {
        match self {
            Bound::Number => "a number",
            Bound::Integer => "an integer without a unit",
            Bound::Bits => "a bool or an integer without a unit",
        }
    }

    /// The bound that a message describes so, as [`Bound::described`] writes it.
    pub fn from_described(text: &str) -> Option<Bound> {
        [Bound::Number, Bound::Integer, Bound::Bits].into_iter().find(|bound| bound.described() == text)
    }

    /// Whether the bound holds this type: `i32[mV]` is a `Number`, and neither an `Integer` nor a `Bits`.
    pub fn holds(self, ty: &Ty) -> bool {
        let integer = matches!(ty, Ty::Number { kind, unit } if kind.is_integer() && *unit == Unit::ONE);
        match self {
            Bound::Number => matches!(ty, Ty::Number { .. } | Ty::Duration),
            Bound::Integer => integer,
            Bound::Bits => integer || matches!(ty, Ty::Bool),
        }
    }

    /// Where two types of an `Integer` or a `Bits` meet: the smallest type that both widen to (3.4, 3.5), so that a `u8` and
    /// an `i32` give an `i32`, and two `bool` a `bool`; `None` when they do not meet (a `bool` and an integer, a `u64` and an
    /// `i8`) or when the bound does not hold one of them. Two numbers of `Number` meet in `check`, which converts their units.
    pub fn meeting(self, a: &Ty, b: &Ty) -> Option<Ty> {
        if self == Bound::Number || !self.holds(a) || !self.holds(b) {
            return None;
        }
        match (a, b) {
            (Ty::Bool, Ty::Bool) => Some(Ty::Bool),
            (Ty::Number { kind: a, .. }, Ty::Number { kind: b, .. }) => a.meeting(*b).map(|kind| Ty::Number { kind, unit: Unit::ONE }),
            _ => None,
        }
    }
}

/// An argument of a function type: `fn(f64[V], err: error)`. Its name says how `call` can wire it,
/// and is not part of the type (spec 4): see [`TypeTable::matches`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FnParam {
    pub name: Option<Name>,
    pub ty: TyId,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Ty {
    /// Unknown because of an error upstream. It matches everything, so that one error gives one
    /// diagnostic (`docs/cli.md`, section 3).
    Error,
    Bool,
    Number {
        kind: NumberKind,
        unit: Unit,
    },
    String,
    Bytes,
    Timestamp,
    Duration,
    /// The language's `error` type.
    ErrorValue,
    Array {
        element: TyId,
        dimensions: u8,
    },
    Struct(Vec<(Name, TyId)>),
    Enum(Vec<Variant>),
    Waveform(TyId),
    /// `queue<T>` (spec 8.3): a channel, not a resource.
    Queue(TyId),
    /// `notifier<T>` (spec 8.3): a channel, not a resource.
    Notifier(TyId),
    Ref(TyId),
    Function {
        params: Vec<FnParam>,
        outputs: Vec<TyId>,
    },
    /// A type declared in a `.lct` file: its library and its name are its identity.
    Named {
        library: LibraryId,
        name: Name,
    },
    /// The variable of a generic function: `T`.
    Variable(Name),
}

impl Ty {
    /// The unit a value of this type is written in after its number: that of a number, the second for a `duration`, which
    /// is written in seconds (spec 3.1, 5.4); none for another type.
    pub fn unit(&self) -> Option<Unit> {
        match self {
            Ty::Number { unit, .. } => Some(*unit),
            Ty::Duration => Some(Unit::SECOND),
            _ => None,
        }
    }

    /// The types that this one is made of, one level down; none for a type that is named, whatever it stands for.
    pub fn children(&self) -> Vec<TyId> {
        match self {
            Ty::Error | Ty::Bool | Ty::Number { .. } | Ty::String | Ty::Bytes | Ty::Timestamp | Ty::Duration | Ty::ErrorValue => Vec::new(),
            Ty::Named { .. } | Ty::Variable(_) => Vec::new(),
            Ty::Array { element: child, .. } | Ty::Waveform(child) | Ty::Queue(child) | Ty::Notifier(child) | Ty::Ref(child) => vec![*child],
            Ty::Struct(fields) => fields.iter().map(|(_, ty)| *ty).collect(),
            Ty::Enum(variants) => variants.iter().flat_map(|variant| variant.values.iter().copied()).collect(),
            Ty::Function { params, outputs } => params.iter().map(|param| param.ty).chain(outputs.iter().copied()).collect(),
        }
    }

    /// The same type with the names of function arguments removed, at any depth.
    fn without_argument_names(&self, shape: impl Fn(TyId) -> TyId) -> Ty {
        match self {
            Ty::Array { element, dimensions } => Ty::Array { element: shape(*element), dimensions: *dimensions },
            Ty::Struct(fields) => Ty::Struct(fields.iter().map(|(name, ty)| (*name, shape(*ty))).collect()),
            Ty::Enum(variants) => Ty::Enum(
                variants.iter().map(|variant| Variant { name: variant.name, values: variant.values.iter().map(|ty| shape(*ty)).collect() }).collect(),
            ),
            Ty::Waveform(element) => Ty::Waveform(shape(*element)),
            Ty::Queue(element) => Ty::Queue(shape(*element)),
            Ty::Notifier(element) => Ty::Notifier(shape(*element)),
            Ty::Ref(element) => Ty::Ref(shape(*element)),
            Ty::Function { params, outputs } => Ty::Function {
                params: params.iter().map(|param| FnParam { name: None, ty: shape(param.ty) }).collect(),
                outputs: outputs.iter().map(|ty| shape(*ty)).collect(),
            },
            other => other.clone(),
        }
    }
}

/// `LC1006`: a type nested too deep, or an array with too many dimensions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TypeOutOfBounds;

#[derive(Clone, Debug)]
struct Entry {
    ty: Arc<Ty>,
    /// Levels of nesting: `f64` is 0, `[f64]` is 1.
    depth: u32,
    /// [`Ty::Error`] is somewhere inside.
    has_error: bool,
    /// This type with the names of function arguments removed.
    shape: TyId,
    /// The first type inside, this one included, that a library keeps for itself, and the first that another library does: whatever the
    /// library that asks, one of the two tells whether it can write this type.
    private: [Option<(LibraryId, TyId)>; 2],
}

#[derive(Clone, Debug)]
pub struct TypeTable {
    max_depth: u32,
    indices: HashMap<Arc<Ty>, TyId>,
    types: Vec<Entry>,
    libraries: Vec<Name>,
    /// What each library keeps for itself (spec 4.4).
    private: HashSet<(LibraryId, Name)>,
}

impl TypeTable {
    /// `max_depth` comes from `Limits::max_nesting`, under the hard ceiling.
    pub fn new(max_depth: u32) -> Self {
        let error = Arc::new(Ty::Error);
        TypeTable {
            max_depth: max_depth.min(MAX_NESTING),
            indices: HashMap::from([(Arc::clone(&error), TyId::ERROR)]),
            types: vec![Entry { ty: error, depth: 0, has_error: true, shape: TyId::ERROR, private: [None; 2] }],
            libraries: Vec::new(),
            private: HashSet::new(),
        }
    }

    /// Each call makes a different library, even with the same name. `name` is what a program writes
    /// before the name of a type from elsewhere: `visa`, `a.b`.
    pub fn add_library(&mut self, name: Name) -> LibraryId {
        let id = LibraryId(u32::try_from(self.libraries.len()).unwrap_or(u32::MAX));
        self.libraries.push(name);
        id
    }

    /// The library keeps the type `name` for itself (spec 4.4). Said before any type is interned: each one learns then what it holds.
    pub fn keep_private(&mut self, library: LibraryId, name: Name) {
        self.private.insert((library, name));
    }

    /// The first type that writing `id` names and that a library other than `viewer` keeps for itself. An alias is interned as what it names.
    /// In constant time, whatever the size of the type.
    pub fn private_in(&self, id: TyId, viewer: LibraryId) -> Option<TyId> {
        let entry = self.types.get(id.0 as usize)?;
        entry.private.iter().flatten().find(|(library, _)| *library != viewer).map(|(_, private)| *private)
    }

    pub fn intern(&mut self, ty: Ty) -> Result<TyId, TypeOutOfBounds> {
        if let Some(id) = self.indices.get(&ty) {
            return Ok(*id);
        }
        if let Ty::Array { dimensions, .. } = ty
            && (dimensions == 0 || u32::from(dimensions) > MAX_ARRAY_DIMENSIONS)
        {
            return Err(TypeOutOfBounds);
        }
        let children = ty.children();
        let depth = if children.is_empty() { 0 } else { 1 + children.iter().map(|child| self.depth(*child)).max().unwrap_or(0) };
        if depth > self.max_depth {
            return Err(TypeOutOfBounds);
        }
        let has_error = children.iter().any(|child| self.has_error(*child));
        let shape_ty = ty.without_argument_names(|child| self.shape(child));
        // Interning the shape cannot recurse further: all its children are shapes already. It comes
        // first, since it takes an id.
        let shape = if shape_ty == ty { None } else { Some(self.intern(shape_ty)?) };
        let id = TyId(u32::try_from(self.types.len()).map_err(|_| TypeOutOfBounds)?);
        let mut private = [None; 2];
        if let Ty::Named { library, name } = &ty
            && self.private.contains(&(*library, *name))
        {
            private = [Some((*library, id)), None];
        } else if !self.private.is_empty() {
            for found in children.iter().filter_map(|child| self.types.get(child.0 as usize)).flat_map(|child| child.private).flatten() {
                match &mut private {
                    [first @ None, _] => *first = Some(found),
                    [Some((library, _)), second @ None] if *library != found.0 => *second = Some(found),
                    [_, None] => {}
                    [_, Some(_)] => break,
                }
            }
        }
        let ty = Arc::new(ty);
        self.types.push(Entry { ty: Arc::clone(&ty), depth, has_error, shape: shape.unwrap_or(id), private });
        self.indices.insert(ty, id);
        Ok(id)
    }

    /// [`Ty::Error`] for an id of another table.
    pub fn get(&self, id: TyId) -> &Ty {
        self.types.get(id.0 as usize).map_or(&Ty::Error, |entry| &entry.ty)
    }

    fn depth(&self, id: TyId) -> u32 {
        self.types.get(id.0 as usize).map_or(0, |entry| entry.depth)
    }

    /// [`Ty::Error`] is somewhere inside: an error has been reported, and what this type would have been stays unknown.
    pub fn has_error(&self, id: TyId) -> bool {
        self.types.get(id.0 as usize).is_none_or(|entry| entry.has_error)
    }

    fn shape(&self, id: TyId) -> TyId {
        self.types.get(id.0 as usize).map_or(TyId::ERROR, |entry| entry.shape)
    }

    /// Whether two types are the same, in constant time, whatever their size. The names of function
    /// arguments do not count: `fn(x: f64[V])` is `fn(f64[V])` (spec 4). A type with an error
    /// anywhere inside matches everything: that error has been reported, and a second diagnostic
    /// about the same mistake helps nobody.
    pub fn matches(&self, a: TyId, b: TyId) -> bool {
        self.shape(a) == self.shape(b) || self.has_error(a) || self.has_error(b)
    }

    /// How a value of type `found` comes to what expects `expected` (spec 3.3, 3.4): the rule of `check`, which the
    /// editor reads too, to refuse a wire of the wrong type at the drop (visual notation 2.5).
    pub fn fit(&self, found: TyId, expected: TyId) -> Fit {
        if self.matches(found, expected) {
            return Fit::Same;
        }
        self.fit_key(found).fit(&self.fit_key(expected))
    }

    /// What the rule of [`TypeTable::fit`] reads of a type, which holds without the table: what the editor judges a
    /// wire by (visual notation 2.5). Two types of one key match.
    pub fn fit_key(&self, id: TyId) -> FitKey {
        FitKey::of(self.get(id)).unwrap_or(FitKey::Shape(self.shape(id).0))
    }

    /// A type as written in the language, units included, cut at [`MAX_TEXT`] code points, as seen
    /// from `viewer`: its own types have no prefix (`Verdict`), and those of other libraries do
    /// (`visa.Session`). The cut is what bounds the work: a type shared many times is small here, and
    /// huge once written. A type unknown because of an error upstream is written `unknown`.
    pub fn display(&self, id: TyId, viewer: LibraryId, names: &Interner) -> String {
        let mut writer = TypeWriter { types: self, viewer, names, out: String::new() };
        writer.ty(id);
        cut_text(&writer.out).into_owned()
    }

    /// A variant of an enumeration as a value of the JSON of a command writes it (commands.md 5): after the name of its type
    /// when it has one, as seen from `viewer` (`Mode.Fast`, `psu.Mode.Fast`), alone for an `enum { … }` written in place.
    pub fn variant_text(&self, ty: TyId, variant: Name, viewer: LibraryId, names: &Interner) -> String {
        let name = names.resolve(variant);
        match self.get(ty) {
            Ty::Named { .. } => format!("{}.{name}", self.display(ty, viewer, names)),
            _ => name.to_owned(),
        }
    }
}

/// What the rule of fit reads of a type ([`TypeTable::fit_key`]): a number, its kind and unit; `duration`; a type of no
/// parts; or, for any other, the shape that the table gives it, which two types match by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum FitKey {
    Number(NumberKind, Unit),
    Duration,
    Bool,
    String,
    Bytes,
    Timestamp,
    Error,
    Shape(u32),
}

impl FitKey {
    /// The key of a type of no parts, which needs no table: a parameter of a primitive (`f64`, `duration`, appendix A).
    pub fn of(ty: &Ty) -> Option<FitKey> {
        Some(match ty {
            Ty::Number { kind, unit } => FitKey::Number(*kind, *unit),
            Ty::Duration => FitKey::Duration,
            Ty::Bool => FitKey::Bool,
            Ty::String => FitKey::String,
            Ty::Bytes => FitKey::Bytes,
            Ty::Timestamp => FitKey::Timestamp,
            Ty::ErrorValue => FitKey::Error,
            _ => return None,
        })
    }

    /// How a value of this type comes to what expects `expected` (spec 3.3, 3.4), the rule of [`TypeTable::fit`].
    pub fn fit(&self, expected: &FitKey) -> Fit {
        if self == expected {
            return Fit::Same;
        }
        let number_to_number = |from_kind: NumberKind, from_unit: &Unit, to_kind: NumberKind, to_unit: &Unit| {
            if !from_unit.same_dimension(to_unit) {
                return Fit::No;
            }
            let widens = from_kind == to_kind || from_kind.widens_to(to_kind);
            // A change of scale goes through a floating-point number (3.4).
            let keeps = from_unit == to_unit || to_kind.is_inexact();
            if widens && keeps { Fit::Coerce } else { Fit::Narrow }
        };
        match (self, expected) {
            (FitKey::Number(from_kind, from_unit), FitKey::Number(to_kind, to_unit)) => number_to_number(*from_kind, from_unit, *to_kind, to_unit),
            // `duration` converts to and from `f64[s]` (3.1).
            (FitKey::Duration, FitKey::Number(kind, unit)) => number_to_number(NumberKind::F64, &Unit::SECOND, *kind, unit),
            (FitKey::Number(kind, unit), FitKey::Duration) => number_to_number(*kind, unit, NumberKind::F64, &Unit::SECOND),
            _ => Fit::No,
        }
    }

    /// Whether a value of this type meets one of type `other` in one operation, two inputs of one type variable (spec
    /// 3.4, 3.5): two numbers of one dimension meet in the smallest kind that both widen to, through a floating-point
    /// number for a change of scale (`u16` and `i32` give an `i32`); another type must fit. As `check` meets them.
    /// The bound of the variable decides as in `check`: an `Integer` or a `Bits` holds only what it holds, and only a
    /// `Number` takes a `duration` as an `f64[s]` (3.1).
    pub fn meets(&self, other: &FitKey, bound: Option<Bound>) -> bool {
        if let Some(bound @ (Bound::Integer | Bound::Bits)) = bound {
            let ty = |key: &FitKey| match key {
                FitKey::Number(kind, unit) => Some(Ty::Number { kind: *kind, unit: *unit }),
                FitKey::Bool => Some(Ty::Bool),
                _ => None,
            };
            return matches!((ty(self), ty(other)), (Some(a), Some(b)) if bound.meeting(&a, &b).is_some());
        }
        let number = |key: &FitKey| match key {
            FitKey::Number(kind, unit) => Some((*kind, *unit)),
            FitKey::Duration if bound == Some(Bound::Number) => Some((NumberKind::F64, Unit::SECOND)),
            _ => None,
        };
        let (Some((kind, unit)), Some((other_kind, other_unit))) = (number(self), number(other)) else {
            return matches!(self.fit(other), Fit::Same | Fit::Coerce);
        };
        unit.same_dimension(&other_unit) && other_kind.meeting_scaled(kind, unit == other_unit).is_some()
    }
}

/// How a value comes to what expects a type ([`TypeTable::fit`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    Same,
    /// A conversion that the wire shows (spec 3.3, 3.4).
    Coerce,
    /// It would lose something, and needs a node (spec 3.4).
    Narrow,
    No,
}

struct TypeWriter<'a> {
    types: &'a TypeTable,
    viewer: LibraryId,
    names: &'a Interner,
    out: String,
}

impl TypeWriter<'_> {
    /// Enough is written: past this many bytes, the text is over [`MAX_TEXT`] code points.
    fn is_full(&self) -> bool {
        self.out.len() > MAX_TEXT * 4
    }

    fn text(&mut self, text: &str) {
        self.out.push_str(text);
    }

    /// Only what can be shown: a name of 8 MiB can be written in a million diagnostics.
    fn name(&mut self, name: Name) {
        let text = self.names.resolve(name);
        let shown = text.char_indices().nth(MAX_TEXT + 1).map_or(text, |(end, _)| text.get(..end).unwrap_or(text));
        self.out.push_str(shown);
    }

    fn list<T>(&mut self, items: &[T], mut write: impl FnMut(&mut Self, &T)) {
        for (index, item) in items.iter().enumerate() {
            if self.is_full() {
                return;
            }
            if index > 0 {
                self.text(", ");
            }
            write(self, item);
        }
    }

    fn ty(&mut self, id: TyId) {
        if self.is_full() {
            return;
        }
        let types = self.types;
        match types.get(id) {
            Ty::Error => self.text("unknown"),
            Ty::Bool => self.text("bool"),
            Ty::String => self.text("string"),
            Ty::Bytes => self.text("bytes"),
            Ty::Timestamp => self.text("timestamp"),
            Ty::Duration => self.text("duration"),
            Ty::ErrorValue => self.text("error"),
            Ty::Number { kind, unit } => {
                self.text(kind.as_str());
                if *unit != Unit::ONE {
                    let _ = write!(self.out, "[{unit}]");
                }
            }
            Ty::Array { element, dimensions } => {
                self.text("[");
                self.ty(*element);
                if *dimensions > 1 {
                    let _ = write!(self.out, "; {dimensions}");
                }
                self.text("]");
            }
            Ty::Struct(fields) => {
                self.text("struct { ");
                self.list(fields, |writer, (name, ty)| {
                    writer.name(*name);
                    writer.text(": ");
                    writer.ty(*ty);
                });
                self.text(" }");
            }
            Ty::Enum(variants) => {
                self.text("enum { ");
                self.list(variants, |writer, variant| {
                    writer.name(variant.name);
                    if !variant.values.is_empty() {
                        writer.text("(");
                        writer.list(&variant.values, |writer, ty| writer.ty(*ty));
                        writer.text(")");
                    }
                });
                self.text(" }");
            }
            Ty::Waveform(element) => self.generic("waveform", *element),
            Ty::Queue(element) => self.generic("queue", *element),
            Ty::Notifier(element) => self.generic("notifier", *element),
            Ty::Ref(element) => self.generic("ref", *element),
            Ty::Function { params, outputs } => {
                self.text("fn(");
                self.list(params, |writer, param| {
                    if let Some(name) = param.name {
                        writer.name(name);
                        writer.text(": ");
                    }
                    writer.ty(param.ty);
                });
                self.text(") -> (");
                self.list(outputs, |writer, ty| writer.ty(*ty));
                self.text(")");
            }
            Ty::Named { library, name } => {
                if *library != self.viewer
                    && let Some(library) = types.libraries.get(library.0 as usize)
                {
                    self.name(*library);
                    self.text(".");
                }
                self.name(*name);
            }
            Ty::Variable(name) => self.name(*name),
        }
    }

    fn generic(&mut self, name: &str, element: TyId) {
        self.text(name);
        self.text("<");
        self.ty(element);
        self.text(">");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(kind: NumberKind) -> Ty {
        Ty::Number { kind, unit: Unit::ONE }
    }

    /// Spec 3.5: what each bound holds, read off its sentence.
    #[test]
    fn the_bounds_hold_what_spec_3_5_says() {
        let millivolts = Ty::Number { kind: NumberKind::I32, unit: crate::unit::parse_unit("mV", 256).unwrap() };
        assert!(Bound::Number.holds(&millivolts));
        assert!(!Bound::Integer.holds(&millivolts), "`i32[mV]` is not an `Integer`");
        assert!(!Bound::Bits.holds(&millivolts));
        assert!(Bound::Bits.holds(&Ty::Bool) && !Bound::Integer.holds(&Ty::Bool), "`bool` is a `Bits`, not an `Integer`");
        assert!(!Bound::Number.holds(&Ty::Bool));
        assert!(Bound::Number.holds(&Ty::Duration) && !Bound::Integer.holds(&Ty::Duration), "a `duration` is an `f64[s]`");
        for kind in NumberKind::ALL {
            assert_eq!(Bound::Integer.holds(&plain(kind)), kind.is_integer(), "{}", kind.as_str());
            assert_eq!(Bound::Bits.holds(&plain(kind)), kind.is_integer(), "{}", kind.as_str());
            assert!(Bound::Number.holds(&plain(kind)), "{}", kind.as_str());
        }
    }

    /// Spec 3.5 and the list of widening of 3.4: `i8` and `u8` both widen to `i16`; nothing signed widens to `u64`, and a
    /// `u64` widens to nothing.
    #[test]
    fn two_types_of_a_bound_meet_at_the_smallest_that_both_widen_to() {
        use NumberKind::{F64, I8, I16, I32, I64, U8, U32, U64};
        for bound in [Bound::Integer, Bound::Bits] {
            assert_eq!(bound.meeting(&plain(U8), &plain(I32)), Some(plain(I32)), "spec 3.5");
            assert_eq!(bound.meeting(&plain(I32), &plain(U8)), Some(plain(I32)));
            assert_eq!(bound.meeting(&plain(I8), &plain(U8)), Some(plain(I16)));
            assert_eq!(bound.meeting(&plain(I32), &plain(U32)), Some(plain(I64)));
            assert_eq!(bound.meeting(&plain(U64), &plain(U64)), Some(plain(U64)));
            assert_eq!(bound.meeting(&plain(U64), &plain(I8)), None);
            assert_eq!(bound.meeting(&plain(I32), &plain(F64)), None, "an `f64` is no `Integer`");
            assert_eq!(bound.meeting(&Ty::Bool, &plain(I32)), None, "a `bool` and an integer do not meet");
        }
        assert_eq!(Bound::Bits.meeting(&Ty::Bool, &Ty::Bool), Some(Ty::Bool));
        assert_eq!(Bound::Integer.meeting(&Ty::Bool, &Ty::Bool), None);
    }

    struct Fixture {
        table: TypeTable,
        names: Interner,
        root: LibraryId,
    }

    fn fixture() -> Fixture {
        let mut names = Interner::new();
        let mut table = TypeTable::new(256);
        let root = table.add_library(names.intern("root"));
        Fixture { table, names, root }
    }

    impl Fixture {
        fn number(&mut self, kind: NumberKind, unit: &str) -> TyId {
            let unit = if unit.is_empty() { Unit::ONE } else { crate::unit::parse_unit(unit, 256).unwrap() };
            self.table.intern(Ty::Number { kind, unit }).unwrap()
        }

        fn volts(&mut self) -> TyId {
            self.number(NumberKind::F64, "V")
        }

        fn show(&mut self, ty: Ty, expected: &str) {
            let id = self.table.intern(ty).unwrap();
            assert_eq!(self.table.display(id, self.root, &self.names), expected);
        }

        /// `a1 = struct { x: a0, y: a0 }`, 200 times: small in the table, 2^200 once written.
        fn shared(&mut self, leaf: TyId) -> TyId {
            let (x, y) = (self.names.intern("x"), self.names.intern("y"));
            let mut ty = leaf;
            for _ in 0..200 {
                ty = self.table.intern(Ty::Struct(vec![(x, ty), (y, ty)])).unwrap();
            }
            ty
        }
    }

    #[test]
    fn widening_is_the_closed_list_of_the_spec() {
        use NumberKind::{C64, C128, F32, F64, I8, I16, I32, I64, U8, U16, U32, U64};
        let all = [I8, I16, I32, I64, U8, U16, U32, U64, F32, F64, C64, C128];
        let list = [
            (I8, I16),
            (I8, I32),
            (I8, I64),
            (I16, I32),
            (I16, I64),
            (I32, I64),
            (U8, U16),
            (U8, U32),
            (U8, U64),
            (U16, U32),
            (U16, U64),
            (U32, U64),
            (U8, I16),
            (U8, I32),
            (U8, I64),
            (U16, I32),
            (U16, I64),
            (U32, I64),
            (I8, F64),
            (I16, F64),
            (I32, F64),
            (U8, F64),
            (U16, F64),
            (U32, F64),
            (F32, F64),
            (C64, C128),
        ];
        for from in all {
            for to in all {
                assert_eq!(from.widens_to(to), list.contains(&(from, to)), "{from:?} to {to:?}");
            }
        }
    }

    #[test]
    fn two_kinds_meet_at_the_smallest_that_both_widen_to() {
        use NumberKind::{C64, C128, F32, F64, I8, I16, I32, I64, U8, U32, U64};
        let meetings = [
            (I32, I32, Some(I32)),
            (I32, F64, Some(F64)),
            (F64, I32, Some(F64)),
            (I32, F32, Some(F64)),
            (I16, I32, Some(I32)),
            (I8, U8, Some(I16)),
            (I32, U32, Some(I64)),
            (C64, C128, Some(C128)),
            (I64, F64, None),
            (U64, I8, None),
            (F64, C64, None),
        ];
        for (a, b, expected) in meetings {
            assert_eq!(a.meeting(b), expected, "{a:?} and {b:?}");
            assert_eq!(b.meeting(a), expected, "{b:?} and {a:?}");
        }
    }

    #[test]
    fn equal_types_are_one_id() {
        let mut f = fixture();
        let a = f.number(NumberKind::F64, "V/A");
        assert_eq!(a, f.number(NumberKind::F64, "\u{03A9}"));
        assert_ne!(a, f.number(NumberKind::F64, "m\u{03A9}"));
        assert_ne!(a, f.number(NumberKind::F32, "\u{03A9}"));
        assert_eq!(f.table.intern(Ty::Error), Ok(TyId::ERROR));
    }

    #[test]
    fn ids_stay_valid_when_a_shape_is_interned_on_the_way() {
        let mut f = fixture();
        let volts = f.volts();
        let x = f.names.intern("x");
        let named = f.table.intern(Ty::Function { params: vec![FnParam { name: Some(x), ty: volts }], outputs: vec![] }).unwrap();
        assert!(matches!(f.table.get(named), Ty::Function { params, .. } if params[0].name == Some(x)));
        assert_eq!(f.table.intern(Ty::Function { params: vec![FnParam { name: Some(x), ty: volts }], outputs: vec![] }), Ok(named));
        let bare = f.table.intern(Ty::Function { params: vec![FnParam { name: None, ty: volts }], outputs: vec![] }).unwrap();
        assert_ne!(bare, named);
        assert_eq!(f.table.shape(named), bare);
        assert_eq!(f.table.shape(bare), bare);
    }

    #[test]
    fn types_are_written_as_in_the_language() {
        let mut f = fixture();
        let (volts, plain) = (f.volts(), f.number(NumberKind::F64, ""));
        let boolean = f.table.intern(Ty::Bool).unwrap();
        let error = f.table.intern(Ty::ErrorValue).unwrap();
        let (voltage, ok, pass, value, err) =
            (f.names.intern("voltage"), f.names.intern("ok"), f.names.intern("Pass"), f.names.intern("Value"), f.names.intern("err"));
        f.show(Ty::Array { element: plain, dimensions: 1 }, "[f64]");
        f.show(Ty::Array { element: plain, dimensions: 2 }, "[f64; 2]");
        f.show(Ty::Struct(vec![(voltage, volts), (ok, boolean)]), "struct { voltage: f64[V], ok: bool }");
        f.show(Ty::Enum(vec![Variant { name: pass, values: vec![] }, Variant { name: value, values: vec![volts] }]), "enum { Pass, Value(f64[V]) }");
        f.show(Ty::Waveform(volts), "waveform<f64[V]>");
        f.show(Ty::Queue(plain), "queue<f64>");
        f.show(Ty::Notifier(plain), "notifier<f64>");
        f.show(Ty::Ref(plain), "ref<f64>");
        f.show(
            Ty::Function { params: vec![FnParam { name: None, ty: volts }, FnParam { name: Some(err), ty: error }], outputs: vec![volts, error] },
            "fn(f64[V], err: error) -> (f64[V], error)",
        );
        f.show(Ty::Function { params: vec![FnParam { name: None, ty: volts }], outputs: vec![volts] }, "fn(f64[V]) -> (f64[V])");
        f.show(Ty::Error, "unknown");
    }

    #[test]
    fn a_named_type_is_written_from_where_it_is_seen() {
        let mut f = fixture();
        let (visa, session, verdict) = (f.names.intern("visa"), f.names.intern("Session"), f.names.intern("Verdict"));
        let library = f.table.add_library(visa);
        let root = f.root;
        f.show(Ty::Named { library, name: session }, "visa.Session");
        f.show(Ty::Named { library: root, name: verdict }, "Verdict");
        let id = f.table.intern(Ty::Named { library, name: session }).unwrap();
        assert_eq!(f.table.display(id, library, &f.names), "Session");
    }

    #[test]
    fn two_libraries_with_one_name_have_different_types() {
        let mut f = fixture();
        let (visa, session) = (f.names.intern("visa"), f.names.intern("Session"));
        let (shipped, project) = (f.table.add_library(visa), f.table.add_library(visa));
        let a = f.table.intern(Ty::Named { library: shipped, name: session }).unwrap();
        let b = f.table.intern(Ty::Named { library: project, name: session }).unwrap();
        assert_ne!(a, b);
        assert!(!f.table.matches(a, b));
    }

    #[test]
    fn a_type_has_one_identity_wherever_it_is_named_from() {
        let mut f = fixture();
        let (a, reading) = (f.names.intern("a"), f.names.intern("Reading"));
        let library = f.table.add_library(a);
        let inside = f.table.intern(Ty::Named { library, name: reading }).unwrap();
        let from_the_root = f.table.intern(Ty::Named { library, name: reading }).unwrap();
        assert_eq!(inside, from_the_root);
    }

    #[test]
    fn depth_has_a_limit_of_that_many_levels() {
        let mut table = TypeTable::new(4);
        let mut ty = table.intern(Ty::Bool).unwrap();
        for _ in 0..4 {
            ty = table.intern(Ty::Array { element: ty, dimensions: 1 }).unwrap();
        }
        assert_eq!(table.intern(Ty::Array { element: ty, dimensions: 1 }), Err(TypeOutOfBounds));
        assert_eq!(table.intern(Ty::Struct(vec![(Interner::new().intern("x"), ty)])), Err(TypeOutOfBounds));
    }

    #[test]
    fn the_depth_limit_has_a_hard_ceiling() {
        let mut f = fixture();
        f.table = TypeTable::new(u32::MAX);
        let mut ty = TyId::ERROR;
        let mut levels = 0;
        while let Ok(next) = f.table.intern(Ty::Ref(ty)) {
            ty = next;
            levels += 1;
        }
        assert_eq!(levels, MAX_NESTING);
        assert_eq!(f.table.display(ty, f.root, &f.names).chars().count(), MAX_TEXT);
    }

    #[test]
    fn arrays_have_one_to_32_dimensions() {
        let mut f = fixture();
        let plain = f.number(NumberKind::F64, "");
        assert!(f.table.intern(Ty::Array { element: plain, dimensions: 32 }).is_ok());
        assert_eq!(f.table.intern(Ty::Array { element: plain, dimensions: 33 }), Err(TypeOutOfBounds));
        assert_eq!(f.table.intern(Ty::Array { element: plain, dimensions: 0 }), Err(TypeOutOfBounds));
    }

    #[test]
    fn a_long_name_is_written_cut() {
        let mut f = fixture();
        let long = "x".repeat(MAX_TEXT * 2);
        let name = f.names.intern(&long);
        let root = f.root;
        let ty = f.table.intern(Ty::Named { library: root, name }).unwrap();
        let shown = f.table.display(ty, root, &f.names);
        assert_eq!(shown.chars().count(), MAX_TEXT);
        assert!(shown.ends_with('\u{2026}'));
    }

    #[test]
    fn a_type_shared_many_times_writes_quickly() {
        let mut f = fixture();
        let leaf = f.number(NumberKind::F64, "");
        let ty = f.shared(leaf);
        let shown = f.table.display(ty, f.root, &f.names);
        assert_eq!(shown.chars().count(), MAX_TEXT);
        assert!(shown.ends_with('\u{2026}'));
    }

    #[test]
    fn a_type_shared_many_times_compares_quickly() {
        let mut f = fixture();
        let (one, other) = (f.number(NumberKind::F64, ""), f.number(NumberKind::I32, ""));
        let (a, b, c) = (f.shared(one), f.shared(TyId::ERROR), f.shared(other));
        assert!(f.table.matches(a, a));
        assert!(f.table.matches(a, b));
        assert!(!f.table.matches(a, c));
    }

    #[test]
    fn an_error_anywhere_inside_matches_everything() {
        let mut f = fixture();
        let (volts, amps) = (f.volts(), f.number(NumberKind::F64, "A"));
        assert!(f.table.matches(volts, volts));
        assert!(f.table.matches(volts, TyId::ERROR));
        assert!(f.table.matches(TyId::ERROR, volts));
        assert!(!f.table.matches(volts, amps));
        let of_volts = f.table.intern(Ty::Array { element: volts, dimensions: 1 }).unwrap();
        let of_amps = f.table.intern(Ty::Array { element: amps, dimensions: 1 }).unwrap();
        let of_error = f.table.intern(Ty::Array { element: TyId::ERROR, dimensions: 1 }).unwrap();
        assert!(f.table.matches(of_volts, of_error));
        assert!(f.table.matches(of_error, volts), "the error is reported already");
        assert!(!f.table.matches(of_volts, of_amps));
        assert!(!f.table.matches(of_volts, volts));
    }

    #[test]
    fn names_of_function_arguments_do_not_count() {
        let mut f = fixture();
        let volts = f.volts();
        let (x, v) = (f.names.intern("x"), f.names.intern("v"));
        let mut function = |name, outputs: Vec<TyId>| {
            let ty = Ty::Function { params: vec![FnParam { name, ty: volts }], outputs };
            f.table.intern(ty).unwrap()
        };
        let (bare, named, renamed, longer) =
            (function(None, vec![volts]), function(Some(x), vec![volts]), function(Some(v), vec![volts]), function(None, vec![volts, volts]));
        assert!(f.table.matches(bare, named));
        assert!(f.table.matches(named, renamed));
        assert!(!f.table.matches(bare, longer));
        assert_eq!(f.table.display(named, f.root, &f.names), "fn(x: f64[V]) -> (f64[V])");
    }

    #[test]
    fn names_of_function_arguments_do_not_count_inside_other_types() {
        let mut f = fixture();
        let volts = f.volts();
        let x = f.names.intern("x");
        let named = f.table.intern(Ty::Function { params: vec![FnParam { name: Some(x), ty: volts }], outputs: vec![] }).unwrap();
        let bare = f.table.intern(Ty::Function { params: vec![FnParam { name: None, ty: volts }], outputs: vec![] }).unwrap();
        let wrap = |table: &mut TypeTable, element| table.intern(Ty::Array { element, dimensions: 1 }).unwrap();
        let (a, b) = (wrap(&mut f.table, named), wrap(&mut f.table, bare));
        assert_ne!(a, b);
        assert!(f.table.matches(a, b));
        let (c, d) = (wrap(&mut f.table, a), wrap(&mut f.table, b));
        assert!(f.table.matches(c, d));
    }

    #[test]
    fn depth_is_not_changed_by_a_shape() {
        let mut table = TypeTable::new(2);
        let x = Interner::new().intern("x");
        let leaf = table.intern(Ty::Bool).unwrap();
        let function = table.intern(Ty::Function { params: vec![FnParam { name: Some(x), ty: leaf }], outputs: vec![] }).unwrap();
        assert!(table.intern(Ty::Ref(function)).is_ok());
    }

    #[test]
    fn an_id_of_another_table_does_not_fail() {
        let mut other = fixture();
        other.number(NumberKind::F64, "");
        let foreign = other.number(NumberKind::F32, "");
        let f = fixture();
        assert_eq!(f.table.get(foreign), &Ty::Error);
        assert_eq!(f.table.display(foreign, f.root, &f.names), "unknown");
        assert!(f.table.matches(foreign, TyId::ERROR));
    }

    /// Two libraries that keep a type for themselves: each writes its own and not the other's, however deep, and a third writes neither.
    #[test]
    fn a_type_knows_what_a_library_cannot_write_in_it() -> Result<(), TypeOutOfBounds> {
        let mut names = Interner::default();
        let (raw, open) = (names.intern("Raw"), names.intern("Open"));
        let mut table = TypeTable::new(256);
        let [a, b, c] = ["a", "b", "c"].map(|name| table.add_library(names.intern(name)));
        table.keep_private(a, raw);
        table.keep_private(b, raw);
        let in_a = table.intern(Ty::Named { library: a, name: raw })?;
        let in_b = table.intern(Ty::Named { library: b, name: raw })?;
        let public = table.intern(Ty::Named { library: a, name: open })?;
        let array = table.intern(Ty::Array { element: in_a, dimensions: 1 })?;
        let params = [public, array, in_a, in_b].map(|ty| FnParam { name: None, ty }).to_vec();
        let both = table.intern(Ty::Function { params, outputs: Vec::new() })?;
        assert_eq!([a, b, c].map(|viewer| table.private_in(array, viewer)), [None, Some(in_a), Some(in_a)]);
        assert_eq!([a, b, c].map(|viewer| table.private_in(both, viewer)), [Some(in_b), Some(in_a), Some(in_a)]);
        assert_eq!([a, b, c].map(|viewer| table.private_in(public, viewer)), [None; 3]);
        Ok(())
    }
}
