//! What passes 3 and 4 found out about a file, by `Id`, so that the layers above never resolve again
//! (`docs/architecture.md`, section 5).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use labcraft_graph::Id;
use labcraft_types::{Name, TyId};

pub use crate::primitives::PrimitiveLibrary;

/// What an item of a function means. It stays small: a file can hold millions of operands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Meaning {
    /// Nothing to say: an error has its diagnostic, or the id is not of a kind that means something.
    #[default]
    None,
    /// A value, by the id of what defines it: an input, an output, a carry, an `in` clause, a pattern, a line. A target
    /// that binds a function output has the id of that output. The other segments of a path are fields, for pass 4.
    Value(Id),
    /// A function of the library at this index of `Checked::libraries`.
    Function {
        library: u32,
        name: Name,
    },
    Primitive {
        library: PrimitiveLibrary,
        name: Name,
    },
    Variant {
        ty: TyId,
        variant: Name,
    },
    /// An error category, which is open: no list says which exist (7.3).
    Category,
    /// A panel element, by the id of its item.
    Element(Id),
    /// `[V]`, for a parameter of kind unit (R-5).
    Unit,
    /// `[x]`, an array of one value (R-5), by the id of what defines `x`.
    ArrayOfValue(Id),
    /// `[f]`, an array of one function of this library, as `ArrayOfValue` when no value has that name.
    ArrayOfFunction {
        library: u32,
        name: Name,
    },
    /// `[1]`, an array of one number (R-5).
    ArrayOfNumber,
    /// What a struct construction builds, or the type written on a carry.
    Type(TyId),
    /// `waveform { … }`: its type comes from its `samples` or from what it goes to (3.2).
    Waveform,
    /// A construction on a type of the language that is not a struct, such as `f64 { … }`, for pass 4 to say (`LC3015`).
    NotAStruct,
    /// `after: #close`, by the id of the label of that node.
    Label(Id),
    /// See [`Resolved::call`].
    Call(u32),
}

/// A call or a variant construction, bound to what it calls.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedCall {
    /// `None` after an error that has its diagnostic.
    pub callee: Meaning,
    /// One per argument, in written order.
    pub terminals: Box<[Terminal]>,
    /// One per type argument, in written order.
    pub type_args: Box<[TyId]>,
}

/// Which terminal an argument wires. `string.format` and `core.call` have terminals that only their arguments say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Terminal {
    /// By its position in the signature, or among the values of a variant. A variadic parameter takes several arguments.
    Param(u32),
    /// Not one of the parameters of the signature.
    Free,
    /// `after:`
    Order,
}

/// A conversion on a wire, which the IDE shows (spec 3.3, 3.4): `mV` to `V`, `i32` to `f64`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Coercion {
    /// The operand, or the target when a value is bound to what expects another type.
    pub at: Id,
    pub from: TyId,
    pub to: TyId,
}

/// The notch that an entry `input total.k at y` of `layout` places (spec 11).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlacedNotch {
    /// The statement of the structure.
    pub structure: Id,
    /// What defines the value that enters.
    pub value: Id,
    /// Whether something inside reads it, the notch of a structure inside included; the entry alone makes one that nothing reads (`LC5026`).
    pub read: bool,
}

/// The output of a structure that an entry `output scaled.latest at y` of `layout` places (spec 11).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlacedOutput {
    /// The statement of the structure.
    pub structure: Id,
    /// The target that the output binds.
    pub value: Id,
    /// Its place among the targets of the line.
    pub place: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Resolved {
    meanings: Vec<Meaning>,
    calls: Vec<ResolvedCall>,
    types: Vec<TyId>,
    coercions: Vec<Coercion>,
    /// The types of the outputs of a call written alone (`time.wait(50 ms)`), by the id of its statement: it has no target to
    /// hold them.
    /// Shared by the calls of one function, or of one function type, written alone: a million of them cost one list.
    outputs: HashMap<Id, Arc<[TyId]>>,
    leans_elsewhere: bool,
    leans_on: Option<String>,
    /// Its function reads its panel while it runs: see [`Resolved::reads_panel_live`].
    reads_panel_live: bool,
    /// See [`Resolved::misread_input`].
    misread_input: Option<(Name, bool)>,
    /// The panel elements whose `format:` cannot show their type (`LC5021`), by the id of the item.
    refused_formats: HashSet<Id>,
    /// The entries `wire a -> b` of the `layout` section of a function with a diagram that `check` warns name no wire, or several
    /// (`LC5004`, `LC5006`), by the id of the item; in a function with an error, those that name several. None of an `extern`, and no
    /// open wire.
    refused_wires: HashSet<Id>,
    /// What each entry `input total.k at y` of the `layout` section names (spec 11), by the id of the item: the statement of the structure
    /// and what defines the value. None for an entry that names no notch (`LC5004`, `LC5006`).
    notches: HashMap<Id, PlacedNotch>,
    /// What each entry `wire k -> total.k` whose wire enters a structure from outside designates, by the id of the item: the statement of the
    /// structure and what defines the value.
    crossings: HashMap<Id, (Id, Id)>,
    /// Those of these entries whose value depends on what the structure gives (`LC5006`), in a function with an error too.
    notches_in_a_cycle: HashSet<Id>,
    /// What each entry `output scaled.latest at y` of the `layout` section names (spec 11), by the id of the item. None for an entry that
    /// names no output with a height of its own (`LC5004`, `LC5006`).
    outputs_at: HashMap<Id, PlacedOutput>,
    /// Those of these entries that name an error on the bottom line of its frame (`LC5006`), in a function with an error too.
    bottom_errors: HashSet<Id>,
    /// The names written that another library keeps for itself (`LC2027`), by the id of the path: what they name stays bound.
    private_names: HashSet<Id>,
}

impl Resolved {
    /// `places` is the length of the source map of the file.
    pub(crate) fn new(places: usize) -> Self {
        Resolved {
            meanings: vec![Meaning::None; places],
            calls: Vec::new(),
            types: vec![TyId::ERROR; places],
            coercions: Vec::new(),
            outputs: HashMap::new(),
            leans_elsewhere: false,
            leans_on: None,
            reads_panel_live: false,
            misread_input: None,
            refused_formats: HashSet::new(),
            refused_wires: HashSet::new(),
            notches_in_a_cycle: HashSet::new(),
            outputs_at: HashMap::new(),
            bottom_errors: HashSet::new(),
            notches: HashMap::new(),
            crossings: HashMap::new(),
            private_names: HashSet::new(),
        }
    }

    pub(crate) fn keep_private(&mut self, path: Id) {
        self.private_names.insert(path);
    }

    pub(crate) fn is_kept_private(&self, path: Id) -> bool {
        self.private_names.contains(&path)
    }

    pub(crate) fn set(&mut self, id: Id, meaning: Meaning) {
        if let Some(slot) = self.meanings.get_mut(id.index()) {
            *slot = meaning;
        }
    }

    pub(crate) fn add_call(&mut self, id: Id, call: ResolvedCall) {
        let index = u32::try_from(self.calls.len()).unwrap_or(u32::MAX);
        self.calls.push(call);
        self.set(id, Meaning::Call(index));
    }

    /// What this id means, in the file it belongs to. `Meaning::None` for an id of another file past its end.
    pub fn of(&self, id: Id) -> Meaning {
        self.meanings.get(id.index()).copied().unwrap_or_default()
    }

    pub(crate) fn lean_elsewhere(&mut self, on: Option<String>) {
        self.leans_elsewhere = true;
        self.leans_on = on;
    }

    /// The first path of the file that names what a mistake of another file leaves unknown (`g`, `driver.measure`, `Mode.Fast`).
    pub fn leans_on(&self) -> Option<&str> {
        self.leans_on.as_deref()
    }

    /// Something of this file stays unknown, without a word of its own, because of a mistake that has its diagnostic in another
    /// file: a name that a file that did not read may declare, a type with an error. A run cannot lower it (`docs/cli.md`, 6.1).
    pub fn leans_elsewhere(&self) -> bool {
        self.leans_elsewhere
    }

    pub(crate) fn read_panel_live(&mut self) {
        self.reads_panel_live = true;
    }

    /// Its function reads an element of its panel while it runs: a `ui.get` of an element that is no input, an arm of `events`
    /// that hears one (spec 6.5), or an element passed to an element parameter (spec 10.1). The window runs such a function in real time, so that its panel can be operated
    /// (ide.md 3). False for a function that `check` did not type.
    pub fn reads_panel_live(&self) -> bool {
        self.reads_panel_live
    }

    pub(crate) fn misread(&mut self, input: Name, element: bool) {
        self.misread_input.get_or_insert((input, element));
    }

    /// The first input that the body reads as what it is not (spec 10.1), and what it is: `true` for an element parameter read as a
    /// value, `false` for a value read by `ui.get`. `signature.update_readers` puts it right.
    pub fn misread_input(&self) -> Option<(Name, bool)> {
        self.misread_input
    }

    pub(crate) fn refuse_format(&mut self, item: Id) {
        self.refused_formats.insert(item);
    }

    /// The `format:` of the panel element of this id cannot show its type (`LC5021`): it is drawn as if it were not written.
    pub fn format_refused(&self, item: Id) -> bool {
        self.refused_formats.contains(&item)
    }

    pub(crate) fn refuse_wire(&mut self, item: Id) {
        self.refused_wires.insert(item);
    }

    /// The entry `wire a -> b` of this id, in a function with a diagram, names no wire, or several (`LC5004`, `LC5006`, spec 11),
    /// whatever the reports list: in a function with an error, `check` does not warn, and this says only that it names several. False
    /// for an open wire and in an `extern`, and past a budget.
    pub fn wire_refused(&self, item: Id) -> bool {
        self.refused_wires.contains(&item)
    }

    pub(crate) fn set_crossing(&mut self, item: Id, structure: Id, value: Id) {
        self.crossings.insert(item, (structure, value));
    }

    /// The structure that the wire of the entry `wire k -> total.k` of this id enters, by its statement, and what defines the value that enters:
    /// each name of a value enters by a wire of its own (spec 11). None for an entry of another wire, or of none.
    pub fn crossing(&self, item: Id) -> Option<(Id, Id)> {
        self.crossings.get(&item).copied()
    }

    pub(crate) fn set_notch(&mut self, item: Id, notch: PlacedNotch) {
        self.notches.insert(item, notch);
    }

    pub(crate) fn set_notch_in_a_cycle(&mut self, item: Id) {
        self.notches_in_a_cycle.insert(item);
    }

    /// The entries `input total.k at y`, by the id of the item, that name no notch because `k` depends on what `total` gives (`LC5006`, spec
    /// 5.2), in a function with an error too, whose entries `check` does not judge.
    pub fn notches_in_a_cycle(&self) -> &HashSet<Id> {
        &self.notches_in_a_cycle
    }

    /// The structure and the value of each notch that `layout` places, whether or not something inside reads it.
    pub(crate) fn notches(&self) -> impl Iterator<Item = PlacedNotch> + '_ {
        self.notches.values().copied()
    }

    /// The notch that the entry `input total.k at y` of this id places (spec 11), in a function with an error too, whose entries `check`
    /// does not judge.
    pub fn notch(&self, item: Id) -> Option<PlacedNotch> {
        self.notches.get(&item).copied()
    }

    pub(crate) fn set_output(&mut self, item: Id, output: PlacedOutput) {
        self.outputs_at.insert(item, output);
    }

    /// The output that the entry `output scaled.latest at y` of this id places (spec 11), in a function with an error too, whose entries
    /// `check` does not judge.
    pub fn output_at(&self, item: Id) -> Option<PlacedOutput> {
        self.outputs_at.get(&item).copied()
    }

    pub(crate) fn set_bottom_error(&mut self, item: Id) {
        self.bottom_errors.insert(item);
    }

    /// The entries `output y.err at …`, by the id of the item, that name the error that a structure of arms keeps on the bottom line of its
    /// frame (`LC5006`, visual notation 2.1).
    pub fn bottom_errors(&self) -> &HashSet<Id> {
        &self.bottom_errors
    }

    /// What each id of the file means, by the index of the id.
    pub fn meanings(&self) -> &[Meaning] {
        &self.meanings
    }

    /// The calls of the file, which [`Meaning::Call`] numbers.
    pub fn calls(&self) -> &[ResolvedCall] {
        &self.calls
    }

    /// The type of each id of the file, by the index of the id: see [`Resolved::ty`].
    pub fn types(&self) -> &[TyId] {
        &self.types
    }

    pub(crate) fn set_type(&mut self, id: Id, ty: TyId) {
        if let Some(slot) = self.types.get_mut(id.index()) {
            *slot = ty;
        }
    }

    pub(crate) fn add_coercion(&mut self, at: Id, from: TyId, to: TyId) {
        self.coercions.push(Coercion { at, from, to });
    }

    /// The type of what this id defines or reads: a value, a target, an operand. [`TyId::ERROR`] for what has none, or
    /// what an error left unknown.
    pub fn ty(&self, id: Id) -> TyId {
        self.types.get(id.index()).copied().unwrap_or(TyId::ERROR)
    }

    pub(crate) fn set_outputs(&mut self, statement: Id, types: Arc<[TyId]>) {
        self.outputs.insert(statement, types);
    }

    /// The types of the outputs of the call that this statement writes alone, with no target: empty when an error left them
    /// unknown. A target holds the type of what it binds, `_` included ([`Resolved::ty`]).
    pub fn outputs_of(&self, statement: Id) -> &[TyId] {
        self.outputs.get(&statement).map_or(&[], |types| types)
    }

    pub fn coercions(&self) -> &[Coercion] {
        &self.coercions
    }

    /// The call at this id.
    pub fn call(&self, id: Id) -> Option<&ResolvedCall> {
        match self.of(id) {
            Meaning::Call(index) => self.calls.get(index as usize),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_meaning_stays_small() {
        assert!(size_of::<Meaning>() <= 12, "{}", size_of::<Meaning>());
    }
}
