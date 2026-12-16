//! A structure chosen in the list of quick insertion or in `Palette` (notation 2.7): which ones take a wire, what it reads
//! in place of its hole, the command that its two corners send, and the arms that come with the first wire of a `match`
//! (commands.md 9.11, "What a gesture calls").

use std::collections::BTreeSet;

use labcraft_diagram::{FIRST_EVENT, Head, StructureKind};
use labcraft_edit::{TypeKind, VariantShape, element_of, match_arms, of_type};
use labcraft_editor::insertion::{Catalog, Wanted};
use labcraft_editor::{InFrame, NewStructure};
use labcraft_types::{FitKey, Unit};
use serde_json::{Value, json};

/// The library of a file of the project, by its folder (`stations.psu` for `stations/psu/read.lcf`); empty at the root.
pub fn library_of(file: &str) -> String {
    file.rsplit_once('/').map(|(folder, _)| folder.replace('/', ".")).unwrap_or_default()
}

/// Whether a structure takes a wire (notation 2.7): a `handle` an error; a `match` a boolean, an integer, a text or an
/// enumeration; a `for` an array; an `events` a notifier; a `loop` none, nor any of them a wire drawn back from an input. A
/// type not known yet is offered, and the command judges it.
pub fn takes(kind: StructureKind, wanted: &Wanted, catalog: &Catalog, library: &str) -> bool {
    let found = || type_kind(wanted, catalog, library);
    wanted.from_output
        && match kind {
            StructureKind::Match => match_arms(&found(), &mut BTreeSet::new()).is_some(),
            StructureKind::Handle => matches!(found(), TypeKind::Error | TypeKind::Unknown),
            StructureKind::For => matches!(found(), TypeKind::Array | TypeKind::Unknown),
            StructureKind::Events => wanted.text.is_empty() || wanted.text.starts_with("notifier<"),
            StructureKind::Loop => false,
        }
}

/// The type of a value as a structure looks at it, from what the drawing and the catalog say of it, for a file of
/// `library`: what `edit` is told by the check when it writes the structure. An enumeration comes without its variants, which
/// [`arms`] gives: the list asks this at each of its frames.
fn type_kind(wanted: &Wanted, catalog: &Catalog, library: &str) -> TypeKind {
    match wanted.key {
        _ if wanted.text.is_empty() => TypeKind::Unknown,
        Some(FitKey::Bool) => TypeKind::Bool,
        Some(FitKey::String) => TypeKind::Text,
        Some(FitKey::Error) => TypeKind::Error,
        Some(FitKey::Number(kind, unit)) if kind.is_integer() && unit == Unit::ONE => TypeKind::Integer,
        _ if wanted.text.starts_with('[') => TypeKind::Array,
        _ if catalog.enumeration(&wanted.text, library).is_some() => TypeKind::Enum { library: None, variants: Vec::new() },
        // A type that the list leaves out is not known to be no enumeration.
        _ if is_named(&wanted.text) && !catalog.lists_type(&wanted.text, library) => TypeKind::Unknown,
        _ => TypeKind::Other,
    }
}

/// What a structure takes, as the list says it where one is greyed.
pub fn looks_at(kind: StructureKind) -> &'static str {
    match kind {
        StructureKind::Handle => "A `handle` looks at an error",
        StructureKind::For => "A `for` goes over an array",
        StructureKind::Events => "An `events` waits on a notifier",
        StructureKind::Loop => "A `loop` takes no value: draw it on the empty canvas",
        StructureKind::Match => "A `match` looks at a boolean, an integer without a unit, a text or an enumeration",
    }
}

/// The patterns of the arms that make a `match` on the value `wanted` complete, as a file of `library` writes them, the
/// values they bind under names that `taken` does not hold (N-14). Empty for a type whose only arm is `_`, and for an
/// enumeration whose variants the catalog does not hold all.
pub fn arms(wanted: &Wanted, catalog: &Catalog, library: &str, taken: &BTreeSet<String>) -> Vec<String> {
    let kind = match type_kind(wanted, catalog, library) {
        TypeKind::Enum { .. } => {
            let Some(found) = catalog.enumeration(&wanted.text, library).filter(|found| found.whole) else { return Vec::new() };
            // A type of the library of the file is written without it.
            let (of, name) = found.name.rsplit_once('.').unwrap_or(("", &found.name));
            let path = if of == library { name } else { &found.name };
            let variants = found.variants.iter().map(|variant| VariantShape {
                path: format!("{path}.{}", variant.name),
                values: variant.values.iter().map(|value| base_of(&value.ty)).collect(),
            });
            TypeKind::Enum { library: None, variants: variants.collect() }
        }
        TypeKind::Bool => TypeKind::Bool,
        _ => return Vec::new(),
    };
    match_arms(&kind, &mut taken.clone()).unwrap_or_default()
}

/// The base of the name of a value of the type `ty`, as the language writes it (N-14): `step` for a `Step`, `value` for a
/// type of spec 3.1.
fn base_of(ty: &str) -> String {
    if is_named(ty) { of_type(ty.rsplit('.').next().unwrap_or(ty)) } else { "value".to_owned() }
}

/// Whether `ty` is the name of a type declared in a file (`Mode`, `stations.State`), not a type of spec 3.1.
fn is_named(ty: &str) -> bool {
    let last = ty.rsplit('.').next().unwrap_or(ty);
    last.starts_with(char::is_uppercase) && last.chars().all(|c| c.is_alphanumeric() || c == '_')
}

/// The structure of `kind` chosen from a wire of the value `from`, as a command names it, of the type of `wanted`: its
/// title, its tabs and what it reads, for the tool of two points.
pub fn on_a_wire(kind: StructureKind, from: &str, wanted: &Wanted, catalog: &Catalog, library: &str, taken: &BTreeSet<String>) -> NewStructure {
    // `n.err` gets the name of its output.
    let name = from.rsplit('.').next().unwrap_or(from);
    let on = |reads: &str, arms: &[String], from: String| NewStructure { head: Head::on(kind, reads, arms), reads: Some(from) };
    match kind {
        StructureKind::Match => on(name, &arms(wanted, catalog, library, taken), from.to_owned()),
        StructureKind::Handle => on(name, &[], from.to_owned()),
        StructureKind::For => on(&format!("{} in {name}", element_of(name)), &[], from.to_owned()),
        StructureKind::Events => {
            let x = labcraft_editor::fresh("x", taken);
            on(name, &[format!("{name}({x})")], format!("{from}({x})"))
        }
        StructureKind::Loop => NewStructure::of_a_hole(kind),
    }
}

/// The parameters of `structure.surround` for a structure drawn by its two corners (commands.md 9.6): around `nodes`, in
/// their frame, or empty in the frame `within`; what it reads, or a hole, and `timeout 1 s` for an `events`.
pub fn surround(file: &str, new: &NewStructure, nodes: &[String], within: &InFrame, at: (i64, i64), size: (i64, i64)) -> Value {
    let mut params = json!({ "file": file, "kind": new.head.kind.keyword(), "at": [at.0, at.1], "size": [size.0, size.1] });
    let Some(object) = params.as_object_mut() else { return params };
    let head = match new.head.kind {
        StructureKind::Match | StructureKind::Handle => Some(("selector", "?")),
        StructureKind::For => Some(("over", "?")),
        StructureKind::Events => Some(("arm", FIRST_EVENT)),
        StructureKind::Loop => None,
    };
    if let Some((key, hole)) = head {
        object.insert(key.to_owned(), json!(new.reads.as_deref().unwrap_or(hole)));
    }
    if !nodes.is_empty() {
        object.insert("nodes".to_owned(), json!(nodes));
    } else if let Some(inside) = &within.inside {
        object.insert("inside".to_owned(), json!(inside));
        if let Some(arm) = &within.arm {
            object.insert("inside_arm".to_owned(), json!(arm));
        }
    }
    params
}

/// The arms that come with a first wire are at most this many *(proposed)*: each is a command of its batch, which takes
/// 1,000 (commands.md 6.7), and each reads the file again. Past it the wire goes alone, and `_` stays.
const MOST_ARMS: usize = 256;

/// The commands that write the arms `arms` of the `match` `structure`, whose only arm is still `_` (notation 2.7): `_`
/// becomes the first, which keeps its nodes, and each other one is added. None past [`MOST_ARMS`].
pub fn write_arms(file: &str, structure: &str, arms: &[String]) -> Vec<Value> {
    let Some((first, others)) = arms.split_first().filter(|_| arms.len() <= MOST_ARMS) else { return Vec::new() };
    let first = json!({ "id": "structure.set_patterns", "params": { "file": file, "structure": structure, "arm": "_", "patterns": first } });
    let others = others.iter().map(|arm| json!({ "id": "structure.add_arm", "params": { "file": file, "structure": structure, "patterns": arm } }));
    std::iter::once(first).chain(others).collect()
}

#[cfg(test)]
mod tests {
    use labcraft_editor::insertion::Listed;
    use labcraft_types::{NumberKind, parse_unit};

    use super::*;

    /// `Mode` at the root, an alias of it, and `Reading` of the library `stations`, as `functions.list` gives them.
    fn catalog() -> Catalog {
        let listed = |library: &str, name: &str, typed: Value| Listed {
            name: name.to_owned(),
            library: library.to_owned(),
            kind: "type".to_owned(),
            signature: String::new(),
            typed: serde_json::from_value(typed).unwrap(),
        };
        Catalog::new(&[
            listed("", "Mode", json!({ "variants": [{ "name": "Fast" }, { "name": "Slow" }] })),
            listed("", "Alias", json!({ "is": { "name": "", "type": "Mode", "fit": { "shape": "Mode" } } })),
            listed(
                "stations",
                "stations.Reading",
                json!({ "variants": [
                    { "name": "Value", "values": [{ "name": "", "type": "f64[V]" }, { "name": "", "type": "f64" }] },
                    { "name": "Step", "values": [{ "name": "", "type": "stations.RunStep" }] },
                    { "name": "Missing" },
                ] }),
            ),
            listed("", "Point", json!({ "fields": [{ "name": "x", "type": "f64" }] })),
        ])
    }

    fn wire(key: Option<FitKey>, text: &str) -> Wanted {
        Wanted { from_output: true, key, text: text.to_owned(), family: String::new() }
    }

    /// By hand from notation 2.7, "From a wire", and the types of spec 6.1, 6.2, 6.5 and 7.3.
    #[test]
    fn a_wire_keeps_the_structures_that_take_its_value() {
        let catalog = catalog();
        let kept = |wanted: &Wanted| -> Vec<&str> {
            StructureKind::ALL.into_iter().filter(|&kind| takes(kind, wanted, &catalog, "")).map(StructureKind::keyword).collect()
        };
        let volts = parse_unit("V", 8).unwrap();
        let none: [&str; 0] = [];
        assert_eq!(kept(&wire(Some(FitKey::Error), "error")), ["handle"]);
        assert_eq!(kept(&wire(Some(FitKey::Bool), "bool")), ["match"]);
        assert_eq!(kept(&wire(Some(FitKey::String), "string")), ["match"]);
        assert_eq!(kept(&wire(Some(FitKey::Number(NumberKind::I32, Unit::ONE)), "i32")), ["match"]);
        assert_eq!(kept(&wire(Some(FitKey::Number(NumberKind::I32, volts)), "i32[V]")), none);
        assert_eq!(kept(&wire(Some(FitKey::Number(NumberKind::F64, Unit::ONE)), "f64")), none);
        assert_eq!(kept(&wire(None, "Mode")), ["match"]);
        assert_eq!(kept(&wire(None, "Alias")), ["match"]);
        assert_eq!(kept(&wire(None, "Point")), none);
        assert_eq!(kept(&wire(None, "[f64]")), ["for"]);
        assert_eq!(kept(&wire(None, "notifier<f64>")), ["events"]);
        // Not known yet: the command judges it; a `loop` takes no value.
        assert_eq!(kept(&wire(None, "")), ["match", "handle", "for", "events"]);
        assert_eq!(kept(&Wanted { from_output: false, ..wire(Some(FitKey::Bool), "bool") }), none);
    }

    /// By hand from commands.md 9.6: each variant, its values bound under `value` or the name of their type, numbered when
    /// taken, as a file of the root and one of `stations` write them.
    #[test]
    fn the_arms_of_a_type_make_its_match_complete() {
        let catalog = catalog();
        let none = BTreeSet::new();
        let arms = |key: Option<FitKey>, ty: &str, library: &str, taken: &BTreeSet<String>| arms(&wire(key, ty), &catalog, library, taken);
        assert_eq!(arms(Some(FitKey::Bool), "bool", "", &none), ["true", "false"]);
        // A type of the project that is a boolean (`type Flag = bool`).
        assert_eq!(arms(Some(FitKey::Bool), "Flag", "", &none), ["true", "false"]);
        assert_eq!(arms(None, "Alias", "", &none), ["Mode.Fast", "Mode.Slow"]);
        assert_eq!(arms(Some(FitKey::String), "string", "", &none), Vec::<String>::new());
        let taken = BTreeSet::from(["value".to_owned()]);
        assert_eq!(
            arms(None, "stations.Reading", "", &taken),
            ["stations.Reading.Value(value2, value3)", "stations.Reading.Step(run_step)", "stations.Reading.Missing"]
        );
        assert_eq!(arms(None, "Reading", "stations", &none), ["Reading.Value(value, value2)", "Reading.Step(run_step)", "Reading.Missing"]);
        // An enumeration that `functions.list` cut gives none: a part of its arms would leave the `match` incomplete.
        let cut = Listed {
            name: "Big".to_owned(),
            library: String::new(),
            kind: "type".to_owned(),
            signature: String::new(),
            typed: serde_json::from_value(json!({ "variants": [{ "name": "First" }], "truncated": true })).unwrap(),
        };
        let cut = Catalog::new(&[cut]);
        assert_eq!(super::arms(&wire(None, "Big"), &cut, "", &none), Vec::<String>::new());
        assert!(takes(StructureKind::Match, &wire(None, "Big"), &cut, ""));
        // Nor does a type that the list leaves out, which the command judges.
        assert!(takes(StructureKind::Match, &wire(None, "Absent"), &cut, "") && !takes(StructureKind::Match, &wire(None, "f64"), &cut, ""));
        let many = |count: usize| write_arms("f.lcf", "m", &(0..count).map(|at| format!("Big.V{at}")).collect::<Vec<_>>()).len();
        assert_eq!((many(256), many(257)), (256, 0));
        assert_eq!((library_of("main.lcf").as_str(), library_of("stations/psu/read.lcf").as_str()), ("", "stations.psu"));
    }

    /// By hand from commands.md 9.6 and notation 2.7: what each structure reads in place of its hole, and its head.
    #[test]
    fn a_structure_chosen_from_a_wire_reads_it() {
        let catalog = catalog();
        let none = BTreeSet::new();
        let of = |kind, from, key, ty| on_a_wire(kind, from, &wire(key, ty), &catalog, "", &none);
        let on = of(StructureKind::Match, "on", Some(FitKey::Bool), "bool");
        assert_eq!((on.head.title.as_str(), on.head.tabs.join(" "), on.reads.as_deref()), ("match on", "true false".to_owned(), Some("on")));
        let state = of(StructureKind::Match, "state", None, "Mode");
        assert_eq!(state.head.tabs, ["Fast", "Slow"]);
        let handle = of(StructureKind::Handle, "n.err", Some(FitKey::Error), "error");
        assert_eq!((handle.head.title.as_str(), handle.reads.as_deref()), ("handle err", Some("n.err")));
        assert_eq!(of(StructureKind::For, "readings", None, "[f64]").head.title, "for reading in readings");
        let unnamed = of(StructureKind::Events, "n.level", None, "notifier<f64>");
        assert_eq!((unnamed.head.tabs.as_slice(), unnamed.reads.as_deref()), (&["level(x)".to_owned()][..], Some("n.level(x)")));
        let events = of(StructureKind::Events, "level", None, "notifier<f64>");
        assert_eq!(
            (events.head.tabs.as_slice(), events.reads.as_deref(), events.head.channel),
            (&["level(x)".to_owned()][..], Some("level(x)"), true)
        );
    }

    #[test]
    fn the_two_corners_send_the_place_the_size_and_the_frame() {
        let hole = NewStructure::of_a_hole;
        let within = InFrame { inside: Some("m".to_owned()), arm: Some("_".to_owned()) };
        assert_eq!(
            surround("f.lcf", &hole(StructureKind::Loop), &[], &within, (40, 80), (160, 96)),
            json!({ "file": "f.lcf", "kind": "loop", "at": [40, 80], "size": [160, 96], "inside": "m", "inside_arm": "_" })
        );
        // The frame is that of the nodes (commands.md 9.6).
        assert_eq!(
            surround("f.lcf", &hole(StructureKind::For), &["a".to_owned(), "#close".to_owned()], &within, (40, 80), (160, 96)),
            json!({ "file": "f.lcf", "kind": "for", "at": [40, 80], "size": [160, 96], "over": "?", "nodes": ["a", "#close"] })
        );
        assert_eq!(
            surround("f.lcf", &hole(StructureKind::Events), &[], &InFrame::default(), (0, 0), (8, 8)),
            json!({ "file": "f.lcf", "kind": "events", "at": [0, 0], "size": [8, 8], "arm": "timeout 1 s" })
        );
    }
}
