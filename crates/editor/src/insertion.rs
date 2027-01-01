//! The catalog of quick insertion and of the panel `Palette` (notation 2.6, ide.md 4): what the project can call, read
//! from the inputs and outputs that `functions.list` gives with each entry (commands.md 6.1), so that the list opened
//! from a wire holds only what takes it; no signature text is read here. The filter is the predicate of `wire.connect`
//! as the canvas judges a wire (`labcraft_diagram::wiring`): the same rule of fit (spec 3.3, 3.4), on what the engine
//! says the rule reads of each type; the command judges the insertion again (architecture 12.6). The order is
//! deterministic and works offline: what takes the type, those whose first required input takes it first, then the best
//! match of the search, then what the user inserted most recently, then the alphabet. No model ranks the list and
//! nothing asks the network.

use std::collections::{BTreeMap, HashMap, HashSet};

use labcraft_diagram::{Drawing, StructureKind};
use labcraft_types::listing::{Slot as ListedSlot, SlotFit, Typed, VariantSlots, has_shape};
use labcraft_types::panel::{Kind, Shows};
use labcraft_types::{Bound, Fit, FitKey, MAX_NESTING, NumberKind, Ty, Unit, parse_unit, with_named_units};

use crate::{ConstantKind, Source};

/// An entry of `functions.list`, as the host reads it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listed {
    pub name: String,
    pub library: String,
    /// `function` or `type`.
    pub kind: String,
    pub signature: String,
    /// Its file as reports show it; none for a primitive.
    pub file: Option<String>,
    /// Its inputs and outputs, or the fields, variants or alias of a type, as `functions.list` gives them.
    pub typed: Typed,
}

/// What a row of the list inserts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    /// A call of a function.
    Function,
    /// A construction of a struct type (spec 5.1).
    Struct,
    /// A variant that holds values.
    Variant,
    /// A variant without values, a constant (`Verdict.Pass`).
    Constant,
}

/// What an input or an output takes or gives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SlotTy {
    /// A type of no parts, judged by the rule of fit.
    Key(FitKey),
    /// Any other type, by its text with its aliases followed (`relays.Bank` is a `visa.Session`).
    Named(String),
    /// A type that holds type variables, by its text and theirs (`queue<T>`): any type of that form.
    Generic { shape: String, variables: Vec<String> },
    /// A type variable bound to numbers (`T: Number`), or what such numbers give (`A·B`, `√T`).
    Numbers,
    /// A type variable bound to the integers without a unit (`T: Integer`), or to them and `bool` (`T: Bits`, spec 3.5).
    Bounded(Bound),
    /// A type variable without a bound, or a type the catalog cannot read: anything.
    Any,
    /// An array of a type variable: any array.
    AnyArray,
    /// What takes only text written in the call: the template of `string.format`, a `kind` (spec 5.4, A.1). Never a wire.
    Literal,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slot {
    pub name: String,
    pub ty: SlotTy,
    pub required: bool,
    pub variadic: bool,
}

/// One row of the catalog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// As `node.add` takes it: `visa.open`, `settle`, `Step`, `Reading.Value`; for a constant, its text.
    pub call: String,
    /// `""` for the project itself.
    pub library: String,
    pub signature: String,
    pub kind: EntryKind,
    pub inputs: Vec<Slot>,
    pub outputs: Vec<Slot>,
}

/// The catalog, from the entries of `functions.list`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Catalog {
    pub entries: Vec<Entry>,
    /// Each alias to what it names (`psu.Session` to `visa.Session`).
    aliases: HashMap<String, String>,
    /// Each call to the index of its entry, built once.
    by_call: HashMap<String, usize>,
    /// Each enumeration, by its full name, to its variants in their order, with the types of the values they hold, and
    /// whether they are all there.
    variants: HashMap<String, (Vec<VariantSlots>, bool)>,
    /// The full name of each type that the list holds: it is cut past its bound (commands.md 6.7).
    types: HashSet<String>,
    /// The library that each folder holds: in a folder whose manifest gives a `name`, `raw` holds `meas.raw` (spec 4.2).
    folders: HashMap<String, String>,
}

/// An enumeration of the catalog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Enumeration<'a> {
    /// Its full name, its aliases followed.
    pub name: String,
    /// Its variants, in their order.
    pub variants: &'a [VariantSlots],
    /// False when `functions.list` cut them: it lists the first ones only.
    pub whole: bool,
}

/// The wire that the list is opened from: its type, and which way it goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wanted {
    /// True when the wire starts at an output: the node must take it at an input. False when it was drawn back from an
    /// input: the node must give it at an output.
    pub from_output: bool,
    pub key: Option<FitKey>,
    /// Its type as the language writes it; empty when the check does not know it.
    pub text: String,
    /// Its family, as the drawing writes it (`Number/0`), for a parameter of a primitive.
    pub family: String,
}

impl Wanted {
    /// The wire at a terminal of the drawing, by its index in [`Drawing::ports`]: none for a terminal that a wire cannot
    /// start from.
    pub fn of_port(drawing: &Drawing, port: usize) -> Option<Wanted> {
        let port = drawing.ports.get(port)?;
        if port.order || port.name.is_empty() || !port.never.is_empty() {
            return None;
        }
        let key = port.ty.and_then(|ty| drawing.type_keys.get(ty)).copied();
        let text = port.ty.and_then(|ty| drawing.types.get(ty)).cloned().unwrap_or_default();
        Some(Wanted { from_output: !port.input, key, text, family: port.family.clone() })
    }

    /// The value of a wire of the drawing, by its group: what a node inserted into it takes and gives back.
    pub fn of_wire(drawing: &Drawing, group: usize) -> Option<Wanted> {
        let wire = drawing.groups.get(group)?.wire.as_ref()?;
        let port = drawing.ports.iter().position(|port| !port.input && port.group == Some(group) && port.value == wire.value);
        // Read only by a second name (`m = a`), the wire bears that one, and its terminal the first.
        let source = || crate::wiring::source_of_group(drawing, group).or_else(|| crate::wiring::entering(drawing, group));
        Wanted::of_port(drawing, port.or_else(source)?)
    }
}

/// What a row inserts, in the order of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    /// "constant `240 V`": the text typed, which reads as a constant (`constant.add`).
    Typed(String),
    /// An entry of the catalog, by its index.
    Entry(usize),
    /// A structure, by its kind (notation 2.7).
    Structure(StructureKind),
}

impl Catalog {
    pub fn new(listed: &[Listed]) -> Catalog {
        Catalog::seen(listed, &|_| true)
    }

    /// The catalog without the entries that `named` refuses, which the function shown cannot name (spec 4.4). A value of such a
    /// type still goes along a wire: the type is known, an alias followed, an enumeration without its variants.
    pub fn seen(listed: &[Listed], named: &dyn Fn(&Listed) -> bool) -> Catalog {
        let mut aliases = HashMap::new();
        let mut entries = Vec::new();
        let mut enumerations = HashMap::new();
        let mut types = HashSet::new();
        let mut folders = HashMap::new();
        for item in listed {
            if let Some((folder, _)) = item.file.as_deref().and_then(|file| file.rsplit_once('/'))
                && !folders.contains_key(folder)
            {
                folders.insert(folder.to_owned(), item.library.clone());
            }
            let name = full_name(item);
            let typed = &item.typed;
            let hidden = !named(item);
            if hidden && item.kind != "type" {
                continue;
            }
            let entry = |call: String, kind: EntryKind, inputs: Vec<Slot>| Entry {
                call,
                library: item.library.clone(),
                signature: item.signature.clone(),
                kind,
                inputs,
                outputs: Vec::new(),
            };
            if item.kind != "type" {
                entries.push(Entry {
                    inputs: typed.inputs.iter().map(slot).collect(),
                    outputs: typed.outputs.iter().map(slot).collect(),
                    ..entry(name, EntryKind::Function, Vec::new())
                });
                continue;
            }
            types.insert(name.clone());
            if hidden && typed.is.is_none() {
                if !typed.variants.is_empty() {
                    enumerations.insert(name, (Vec::new(), false));
                }
                continue;
            }
            let itself = Slot { name: name.clone(), ty: SlotTy::Named(name.clone()), required: true, variadic: false };
            if !typed.fields.is_empty() {
                let fields = typed.fields.iter().map(|field| Slot { required: true, ..slot(field) }).collect();
                entries.push(Entry { outputs: vec![itself], ..entry(name, EntryKind::Struct, fields) });
            } else if !typed.variants.is_empty() {
                enumerations.insert(name.clone(), (typed.variants.clone(), !typed.truncated));
                for variant in &typed.variants {
                    let call = format!("{name}.{}", variant.name);
                    let (kind, values) = if variant.values.is_empty() {
                        (EntryKind::Constant, Vec::new())
                    } else {
                        (EntryKind::Variant, variant.values.iter().map(|value| Slot { required: true, ..slot(value) }).collect())
                    };
                    entries.push(Entry { outputs: vec![itself.clone()], ..entry(call, kind, values) });
                }
            } else if let Some(is) = &typed.is {
                let named = match &is.fit {
                    Some(SlotFit::Shape { shape, .. }) => shape.clone(),
                    _ => is.ty.clone(),
                };
                aliases.insert(name, named);
            }
        }
        entries.sort_by(|a, b| a.call.cmp(&b.call));
        let by_call = entries.iter().enumerate().map(|(index, entry)| (entry.call.clone(), index)).collect();
        let mut catalog = Catalog { entries, aliases, by_call, variants: enumerations, types, folders };
        let aliases = catalog.aliases.clone();
        for entry in &mut catalog.entries {
            for slot in entry.inputs.iter_mut().chain(entry.outputs.iter_mut()) {
                match &mut slot.ty {
                    SlotTy::Named(text) => *text = with_named_units(&follow(&aliases, text)),
                    SlotTy::Generic { shape, .. } => *shape = with_named_units(shape),
                    _ => {}
                }
            }
        }
        catalog
    }

    /// The input of the entry that takes the wire, or the output that gives it, by its index: the first one. For a wire
    /// drawn back from an input, the output whose value goes to it.
    pub fn fits(&self, entry: &Entry, wanted: &Wanted) -> Option<usize> {
        if wanted.from_output {
            entry.inputs.iter().position(|input| !input.variadic && self.takes(&input.ty, wanted))
        } else {
            entry.outputs.iter().position(|output| self.gives(&output.ty, wanted))
        }
    }

    /// Whether the entry goes into a wire of this value: an input takes it, a variadic one in its first place, and an
    /// output gives it back (`node.add` with `into`).
    pub fn goes_into(&self, entry: &Entry, wanted: &Wanted) -> bool {
        let taken = Wanted { from_output: true, ..wanted.clone() };
        let given = Wanted { from_output: false, ..wanted.clone() };
        entry.kind != EntryKind::Constant && entry.inputs.iter().any(|input| self.takes(&input.ty, &taken)) && self.fits(entry, &given).is_some()
    }

    /// The text by which two types are compared: an alias followed to what it names, and each unit under its own name, however the type of
    /// an input or an output spells it (spec 3.3).
    fn known(&self, text: &str) -> String {
        with_named_units(&follow(&self.aliases, text))
    }

    /// Whether an input of this type takes the value.
    fn takes(&self, ty: &SlotTy, wanted: &Wanted) -> bool {
        match ty {
            SlotTy::Literal => false,
            SlotTy::Any => true,
            SlotTy::Numbers => match wanted.key {
                Some(FitKey::Number(..)) => true,
                Some(_) => false,
                None => wanted.family.is_empty() || wanted.family.starts_with("Number/0"),
            },
            SlotTy::Bounded(bound) => bits_hold(*bound, wanted),
            SlotTy::AnyArray => wanted.text.is_empty() || wanted.text.starts_with('['),
            SlotTy::Key(expected) => match wanted.key {
                Some(
                    found @ (FitKey::Number(..)
                    | FitKey::Duration
                    | FitKey::Bool
                    | FitKey::String
                    | FitKey::Bytes
                    | FitKey::Timestamp
                    | FitKey::Error),
                ) => matches!(found.fit(expected), Fit::Same | Fit::Coerce),
                // A type that the check does not know takes anything, as the canvas judges it.
                _ => wanted.text.is_empty(),
            },
            SlotTy::Named(text) => wanted.text.is_empty() || self.known(&wanted.text) == *text,
            SlotTy::Generic { shape, variables } => wanted.text.is_empty() || has_shape(&self.known(&wanted.text), shape, variables),
        }
    }

    /// Whether an output of this type goes to the input the wire was drawn from.
    fn gives(&self, ty: &SlotTy, wanted: &Wanted) -> bool {
        match ty {
            SlotTy::Literal => false,
            SlotTy::Any => true,
            SlotTy::Numbers => match wanted.key {
                Some(key) => matches!(key, FitKey::Number(..)),
                None => wanted.family.is_empty() || wanted.family.starts_with("Number/") || wanted.family.starts_with("Unknown/0"),
            },
            SlotTy::Bounded(bound) => bits_give(*bound, wanted),
            SlotTy::AnyArray => wanted.text.is_empty() || wanted.text.starts_with('['),
            SlotTy::Key(found) => match wanted.key {
                Some(expected) => matches!(found.fit(&expected), Fit::Same | Fit::Coerce),
                None => wanted.family.is_empty() || family_of(found).is_none_or(|family| wanted.family.starts_with(family)),
            },
            SlotTy::Named(text) => wanted.text.is_empty() || self.known(&wanted.text) == *text,
            SlotTy::Generic { shape, variables } => wanted.text.is_empty() || has_shape(&self.known(&wanted.text), shape, variables),
        }
    }

    /// The enumeration that `ty` names, seen from a file of `library` (`Mode`, `stations.State`). None for any other type.
    pub fn enumeration(&self, ty: &str, library: &str) -> Option<Enumeration<'_>> {
        let of = |name: String| {
            let name = follow(&self.aliases, &name);
            self.variants.get(&name).map(|(variants, whole)| Enumeration { variants, whole: *whole, name })
        };
        seen_as(ty, library).into_iter().find_map(of)
    }

    /// Whether `path`, seen from a file of `library`, names a function of the list (`core.lt`, `settle`).
    pub fn names_a_function(&self, path: &str, library: &str) -> bool {
        seen_as(path, library).iter().any(|call| self.entry(call).is_some_and(|entry| entry.kind == EntryKind::Function))
    }

    /// The library of `file`, by what the list says of the files of its folder; none when it lists none of them.
    pub fn library_of(&self, file: &str) -> Option<&str> {
        let (folder, _) = file.rsplit_once('/')?;
        self.folders.get(folder).map(String::as_str)
    }

    /// Whether the list holds the type that `ty` names, seen from a file of `library`.
    pub fn lists_type(&self, ty: &str, library: &str) -> bool {
        seen_as(ty, library).iter().any(|name| self.types.contains(name))
    }

    /// Whether an element of this kind shows the type that `ty` writes in a file of `library` (spec 10), as
    /// [`Kind::shows_type`] judges it once the check knows the type: true for a name that the list does not hold.
    pub fn shown_by(&self, kind: &Kind, ty: &str, library: &str) -> bool {
        let ty = self.meant(ty, library);
        let is_name = ty.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '.'));
        if is_name && SlotFit::of_base(&ty).is_none() && !self.types.contains(&ty) {
            return true;
        }
        kind.shows.iter().any(|shows| self.is_of(*shows, &ty, library))
    }

    /// The full name of the type that `ty` names seen from a file of `library`, its aliases followed; `ty` itself when the list has none.
    fn meant(&self, ty: &str, library: &str) -> String {
        let full = seen_as(ty, library).into_iter().find(|name| self.types.contains(name));
        follow(&self.aliases, full.as_deref().unwrap_or(ty))
    }

    /// Whether `ty`, a type as [`Catalog::meant`] gives it, is of this pattern of the table of the kinds.
    fn is_of(&self, shows: Shows, ty: &str, library: &str) -> bool {
        let is_number = |ty: &str| ty == "duration" || NumberKind::from_name(ty.split_once('[').map_or(ty, |(kind, _)| kind)).is_some();
        match shows {
            Shows::Number => is_number(ty),
            Shows::String => ty == "string",
            Shows::Bool => ty == "bool",
            Shows::Error => ty == "error",
            Shows::Waveform => ty.starts_with("waveform<"),
            Shows::Enum { plain } => {
                self.variants.get(ty).is_some_and(|(variants, _)| !plain || variants.iter().all(|variant| variant.values.is_empty()))
            }
            Shows::Numbers { least, most } => {
                let Some(inside) = ty.strip_prefix('[').and_then(|ty| ty.strip_suffix(']')) else { return false };
                let (element, dimensions) = match inside.rsplit_once(';') {
                    Some((element, count)) => (element, count.trim().parse().unwrap_or(0)),
                    None => (inside, 1),
                };
                (least..=most).contains(&dimensions) && is_number(&self.meant(element.trim(), library))
            }
            Shows::Curves => {
                let curve = |field: &Slot| matches!(&field.ty, SlotTy::Named(ty) if self.is_of(Shows::Numbers { least: 1, most: 1 }, ty, library));
                self.entry(ty).is_some_and(|entry| entry.kind == EntryKind::Struct && entry.inputs.iter().all(curve))
            }
        }
    }

    /// The rows of the list for a search, in their order (notation 2.6). With a wire, only what takes it, the entries
    /// whose first required input takes it first; then the best match of the search; then what `recent` holds, the most
    /// recent first; then the alphabet. Text that reads as a constant puts it first, when the wire takes one.
    pub fn rows(&self, query: &str, wanted: Option<&Wanted>, recent: &[String]) -> Vec<Row> {
        self.rows_with(query, wanted, recent, &[])
    }

    /// The rows of the list opened from `source` (notation 2.6), as [`Catalog::rows`] orders them, with these structures
    /// among them: for a wire to go into, only what goes into it, and no structure.
    pub fn rows_for(&self, source: &Source, query: &str, recent: &[String], structures: &[StructureKind]) -> Vec<Row> {
        match source {
            Source::Nothing => self.rows_with(query, None, recent, structures),
            Source::Terminal { wanted, .. } | Source::Node { wanted, .. } => self.rows_with(query, Some(wanted), recent, structures),
            Source::Wire { wanted, .. } => self
                .rows(query, None, recent)
                .into_iter()
                .filter(|row| match row {
                    Row::Entry(index) => self.entries.get(*index).is_some_and(|entry| self.goes_into(entry, wanted)),
                    Row::Typed(_) | Row::Structure(_) => false,
                })
                .collect(),
        }
    }

    /// Whether the list opened from `source` holds a function before anything is typed; true while the catalog has not come.
    /// The structures do not count: a value that one of them takes, `core.eq` takes too.
    pub fn offers(&self, source: &Source) -> bool {
        self.entries.is_empty() || !self.rows_for(source, "", &[], &[]).is_empty()
    }

    /// [`Catalog::rows`], with these structures among them by their name once something is searched (notation 2.7).
    fn rows_with(&self, query: &str, wanted: Option<&Wanted>, recent: &[String], structures: &[StructureKind]) -> Vec<Row> {
        let query = query.trim();
        let mut rows = Vec::new();
        if let Some(ty) = constant_type(query)
            && wanted.is_none_or(|wanted| !wanted.from_output && self.gives(&ty, wanted))
        {
            rows.push(Row::Typed(query.to_owned()));
        }
        // Last, the alphabet: the entries are in its order, on the odd ranks, and a structure stands before the first entry
        // after it.
        let mut found: Vec<(u8, i64, usize, usize, Row)> = Vec::new();
        for &kind in structures.iter().filter(|_| !query.is_empty()) {
            let word = kind.keyword();
            if let Some(score) = Catalog::search_structure(query, kind) {
                let before = self.entries.partition_point(|entry| entry.call.as_str() < word);
                found.push((0, score, usize::MAX, 2 * before, Row::Structure(kind)));
            }
        }
        for (index, entry) in self.entries.iter().enumerate() {
            let tier = match wanted {
                None => 0,
                Some(wanted) => match self.fits(entry, wanted) {
                    None => continue,
                    Some(at) if wanted.from_output && entry.inputs.iter().position(|input| input.required && !input.variadic) == Some(at) => 0,
                    Some(_) if wanted.from_output => 1,
                    Some(_) => 0,
                },
            };
            // A constant has no input: a wire from an output never goes to one.
            if entry.kind == EntryKind::Constant && wanted.is_some_and(|wanted| wanted.from_output) {
                continue;
            }
            let score = if query.is_empty() {
                0
            } else {
                match Catalog::search(query, &entry.call, &entry.library) {
                    Some(score) => score,
                    None => continue,
                }
            };
            let recency = recent.iter().position(|call| *call == entry.call).unwrap_or(usize::MAX);
            found.push((tier, score, recency, 2 * index + 1, Row::Entry(index)));
        }
        found.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| b.1.cmp(&a.1)).then_with(|| a.2.cmp(&b.2)).then_with(|| a.3.cmp(&b.3)));
        rows.extend(found.into_iter().map(|(.., row)| row));
        rows
    }

    /// The entry of a call, as `node.add` names it.
    pub fn entry(&self, call: &str) -> Option<&Entry> {
        self.index_of(call).and_then(|index| self.entries.get(index))
    }

    /// The index of the entry of `call`.
    pub fn index_of(&self, call: &str) -> Option<usize> {
        self.by_call.get(call).copied()
    }

    /// The score of `call` and its library for a search, as the list ranks them (the panel `Palette` too): None when the
    /// query does not match. A function of [`BY_OPERATOR`] is also found by its operator or words, and one of [`BY_WORD`]
    /// by familiar words from other languages (notation 2.6).
    pub fn search(query: &str, call: &str, library: &str) -> Option<i64> {
        let query = query.trim();
        let exact = (!query.is_empty() && call.eq_ignore_ascii_case(query)).then(|| score(query, call).map(|s| s + EXACT_BONUS)).flatten();
        let direct = [exact, score(query, call), score(query, library)].into_iter().flatten().max();
        let alias = BY_WORD.iter().filter(|(named, ..)| *named == call).filter_map(|&(_, word, rank)| word_score(query, word, rank)).max();
        direct.into_iter().chain(alias).max().or_else(|| {
            let (_, operator, words) = BY_OPERATOR.iter().find(|(named, ..)| *named == call)?;
            let by_word = words.iter().filter_map(|word| score(query, &format!("core.{word}")));
            score(query, operator).into_iter().chain(by_word).max()
        })
    }

    /// The score of a structure for a search, in quick insertion and in the panel `Palette`: by its own keyword or by a
    /// familiar word from [`STRUCTURE_WORDS`] (notation 2.6).
    pub fn search_structure(query: &str, kind: StructureKind) -> Option<i64> {
        let query = query.trim();
        let keyword = kind.keyword();
        let exact = (!query.is_empty() && keyword.eq_ignore_ascii_case(query)).then(|| score(query, keyword).map(|s| s + EXACT_BONUS)).flatten();
        let direct = [exact, score(query, keyword)].into_iter().flatten().max();
        let alias = STRUCTURE_WORDS.iter().filter(|(other, _)| *other == kind).filter_map(|&(_, word)| word_score(query, word, 0)).max();
        direct.into_iter().chain(alias).max()
    }

    /// The score of a constant of the palette for `query`, by its name; `None` when it does not match.
    pub fn search_constant(query: &str, kind: ConstantKind) -> Option<i64> {
        score(query.trim(), kind.word())
    }
}

/// Extra score for an exact name/keyword match over whole-word alias matches, and for whole-word alias matches over fuzzy
/// subsequence matches.
const EXACT_BONUS: i64 = 64;
const WORD_BONUS: i64 = 32;

/// Score `query` against an alias `word`: typing the whole word puts its target ahead of fuzzy matches (ordered by `rank`,
/// `0` first) while staying behind a project function of that exact name.
fn word_score(query: &str, word: &str, rank: i64) -> Option<i64> {
    if query.is_empty() {
        return None;
    }
    if word.eq_ignore_ascii_case(query) {
        return score(query, word).map(|s| s + WORD_BONUS - rank * 8);
    }
    score(query, &format!("core.{word}")).map(|s| s - rank * 8)
}

/// Words from other languages that find a function in quick insertion and `Palette` (notation 2.6): `(call, word, rank)`,
/// lower `rank` shown first when one word names several functions.
const BY_WORD: [(&str, &str, i64); 4] =
    [("string.format", "printf", 0), ("string.format", "sprintf", 0), ("console.write_line", "print", 0), ("string.format", "print", 1)];

/// Words from other languages that find a structure in quick insertion and `Palette` (notation 2.6).
const STRUCTURE_WORDS: [(StructureKind, &str); 8] = [
    (StructureKind::Match, "if"),
    (StructureKind::Match, "switch"),
    (StructureKind::Match, "case"),
    (StructureKind::Loop, "while"),
    (StructureKind::Loop, "repeat"),
    (StructureKind::For, "foreach"),
    (StructureKind::Handle, "try"),
    (StructureKind::Handle, "catch"),
];

/// The functions of `core` that a search also finds by an operator, as other languages write it, and by words
/// (notation 2.6).
const BY_OPERATOR: [(&str, &str, &[&str]); 10] = [
    ("core.add", "+", &["add", "plus"]),
    ("core.sub", "-", &["subtract", "minus"]),
    ("core.mul", "*", &["multiply", "times"]),
    ("core.div", "/", &["divide"]),
    ("core.lt", "<", &["less than"]),
    ("core.le", "<=", &["less or equal"]),
    ("core.gt", ">", &["greater than"]),
    ("core.ge", ">=", &["greater or equal"]),
    ("core.eq", "==", &["equal"]),
    ("core.ne", "!=", &["not equal"]),
];

/// The operator that a search finds `call` by, shown beside its name.
pub fn operator_of(call: &str) -> Option<&'static str> {
    BY_OPERATOR.iter().find(|(named, ..)| *named == call).map(|&(_, operator, _)| operator)
}

/// The fuzzy score of quick insertion and of the panel `Palette`: the letters of the query in order, a start of a word
/// and letters in a row counting more.
fn score(query: &str, text: &str) -> Option<i64> {
    let query: Vec<char> = kit_i18n::searched(query).chars().filter(|c| !c.is_whitespace()).collect();
    if query.is_empty() {
        return Some(0);
    }
    let letters = kit_i18n::searched_letters(text);
    let text: Vec<char> = text.chars().collect();
    let mut total: i64 = 0;
    let mut at = 0;
    let mut previous: Option<usize> = None;
    for wanted in &query {
        let found = (at..letters.len()).find(|&index| letters.get(index).is_some_and(|(_, letter)| letter == wanted))?;
        // The letter of the text, and whether what is found is the first that it gives.
        let (place, first) = letters
            .get(found)
            .map_or((0, true), |(place, _)| (*place, found == 0 || letters.get(found - 1).is_none_or(|(before, _)| before != place)));
        let starts_word = first && (place == 0 || text.get(place - 1).is_some_and(|before| !before.is_alphanumeric()));
        total += if starts_word { 8 } else { 1 };
        if previous.is_some_and(|previous| previous + 1 == found) {
            total += 4;
        }
        total -= i64::try_from(found - at).unwrap_or(16).min(16);
        previous = Some(found);
        at = found + 1;
    }
    Some(total * 64 - i64::try_from(text.len()).unwrap_or(63).min(63))
}

/// The family that a type of no parts belongs to, as the drawing writes it.
fn family_of(key: &FitKey) -> Option<&'static str> {
    Some(match key {
        FitKey::Number(..) => "Number/",
        FitKey::Bool => "Bool/",
        FitKey::String => "Text/",
        FitKey::Error => "Error/",
        _ => return None,
    })
}

/// The full names that `ty` may have in a file of `library`: a type of that library goes before one of the root of the same
/// name, as a file sees them.
fn seen_as(ty: &str, library: &str) -> Vec<String> {
    let own = (!library.is_empty()).then(|| format!("{library}.{ty}"));
    own.into_iter().chain([ty.to_owned()]).collect()
}

/// The type of a text that reads as a constant (spec 5.1): a number with or without a unit, a string, `true` or
/// `false`, an array. None for anything else: the command reads it again, and refuses what is not one.
pub fn constant_type(text: &str) -> Option<SlotTy> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    if text == "true" || text == "false" {
        return Some(SlotTy::Key(FitKey::Bool));
    }
    if text.len() >= 2 && text.starts_with('"') && text.ends_with('"') {
        return Some(SlotTy::Key(FitKey::String));
    }
    if text.starts_with('[') && text.ends_with(']') {
        return Some(SlotTy::AnyArray);
    }
    let digits = text.strip_prefix('-').unwrap_or(text);
    // `0x00FF`, `0b1010_0001 V` (spec 3.4): an integer, with or without a unit.
    let (word, after) = digits.split_once(' ').unwrap_or((digits, ""));
    if !labcraft_types::integer::is_decimal(word) && labcraft_types::integer::is_integer(word) {
        let after = after.trim();
        if after.is_empty() {
            return Some(SlotTy::Key(FitKey::Number(NumberKind::I32, Unit::ONE)));
        }
        return Some(SlotTy::Key(FitKey::Number(NumberKind::F64, parse_unit(after, MAX_NESTING).ok()?)));
    }
    let number: String = digits.chars().take_while(|c| c.is_ascii_digit() || matches!(c, '.' | '_' | 'e' | 'E')).collect();
    if !number.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let rest = digits.get(number.len()..).unwrap_or_default().trim();
    let kind = if number.contains(['.', 'e', 'E']) { NumberKind::F64 } else { NumberKind::I32 };
    if rest.is_empty() {
        return Some(SlotTy::Key(FitKey::Number(kind, Unit::ONE)));
    }
    let unit = parse_unit(rest, MAX_NESTING).ok()?;
    Some(SlotTy::Key(FitKey::Number(NumberKind::F64, unit)))
}

/// `visa.open`, or `settle` for the project itself.
fn full_name(item: &Listed) -> String {
    if item.library.is_empty() || item.name.contains('.') { item.name.clone() } else { format!("{}.{}", item.library, item.name) }
}

/// Whether a variable bound by `Integer` or `Bits` holds the value (spec 3.5), as [`Bound::holds`] says of its type: an
/// integer without a unit, and a `bool` for `Bits`. A wire whose type is not known yet goes by its family.
fn bits_hold(bound: Bound, wanted: &Wanted) -> bool {
    let with_bool = bound.holds(&Ty::Bool);
    match wanted.key {
        Some(FitKey::Number(kind, unit)) => bound.holds(&Ty::Number { kind, unit }),
        Some(FitKey::Bool) => with_bool,
        Some(_) => false,
        None => wanted.family.is_empty() || wanted.family.starts_with("Number/0") || (with_bool && wanted.family.starts_with("Bool/0")),
    }
}

/// Whether an output of a variable bound by `Integer` or `Bits` goes to an input of this type: what the bound holds, or a
/// type that an integer widens to, an `f64` without a unit (spec 3.4).
fn bits_give(bound: Bound, wanted: &Wanted) -> bool {
    match wanted.key {
        Some(FitKey::Number(NumberKind::F64, unit)) => unit == Unit::ONE,
        _ => bits_hold(bound, wanted),
    }
}

/// An input, an output, a field or a value, from what `functions.list` gives of it.
fn slot(listed: &ListedSlot) -> Slot {
    Slot { name: listed.name.clone(), ty: slot_ty(listed), required: listed.required, variadic: listed.variadic }
}

/// What a slot takes or gives, from what the rule of fit reads of its type (commands.md 6.1).
fn slot_ty(listed: &ListedSlot) -> SlotTy {
    if listed.literal {
        return SlotTy::Literal;
    }
    match &listed.fit {
        None => SlotTy::Any,
        Some(fit @ SlotFit::Number { .. }) => fit.key().map_or(SlotTy::Numbers, SlotTy::Key),
        Some(fit @ SlotFit::Base { .. }) => fit.key().map_or(SlotTy::Any, SlotTy::Key),
        Some(SlotFit::Variable { bound, .. }) => match bound.as_deref().and_then(Bound::from_name) {
            Some(Bound::Number) => SlotTy::Numbers,
            Some(bound) => SlotTy::Bounded(bound),
            None => SlotTy::Any,
        },
        Some(SlotFit::Numbers { .. }) => SlotTy::Numbers,
        Some(SlotFit::Array { .. }) => SlotTy::AnyArray,
        Some(SlotFit::Shape { shape, variables }) if variables.is_empty() => SlotTy::Named(shape.clone()),
        Some(SlotFit::Shape { shape, variables }) => SlotTy::Generic { shape: shape.clone(), variables: variables.clone() },
    }
}

/// An alias followed to what it names, at most 16 times.
fn follow(aliases: &HashMap<String, String>, text: &str) -> String {
    let mut now = text.to_owned();
    for _ in 0..16 {
        match aliases.get(&now) {
            Some(next) => now.clone_from(next),
            None => break,
        }
    }
    now
}

/// The insertions of a user, the most recent first, kept on their machine (notation 2.6): at most this many.
pub const RECENT: usize = 32;

/// `call` inserted now: first, once.
pub fn remember(recent: &mut Vec<String>, call: &str) {
    recent.retain(|known| known != call);
    recent.insert(0, call.to_owned());
    recent.truncate(RECENT);
}

/// The entries by library, for the panel `Palette`: the project first (`""`), then the libraries in alphabetical order.
pub fn by_library(catalog: &Catalog) -> BTreeMap<&str, Vec<usize>> {
    let mut found: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (index, entry) in catalog.entries.iter().enumerate() {
        found.entry(entry.library.as_str()).or_default().push(index);
    }
    found
}

#[cfg(test)]
mod tests;
