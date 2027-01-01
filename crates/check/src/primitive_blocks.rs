//! The blocks of the primitives (spec, appendix A.1, A.2 and A.5): the files of `libs/core`, `libs/string`,
//! `libs/errors`, `libs/array`, `libs/time`, `libs/ui`, `libs/bytes`, `libs/queue` and `libs/notifier`, which give their
//! terminals, their outline and their icon in the grammar that every library uses, embedded here so that every drawing has them, in WASM too. They
//! are no library: `use core`, `use string` and the others name the primitives, whose signatures stay in
//! [`crate::primitives`] (spec A.1, A.2, A.5). `cargo xtask libs` allows this one embedding of `libs/` by a crate of
//! `crates/`.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use labcraft_graph::{CommentKind, Decl, File, Icon, Signature};
use labcraft_types::{Interner, Limits, Name};

use crate::places::Block;
use crate::primitives::PrimitiveLibrary;

/// Each file of these folders of `libs/`: the library of its primitive, the name of the primitive, its text.
pub const FILES: &[(PrimitiveLibrary, &str, &str)] = &[
    (PrimitiveLibrary::Core, "abs", include_str!("../../../libs/core/abs.lcf")),
    (PrimitiveLibrary::Core, "add", include_str!("../../../libs/core/add.lcf")),
    (PrimitiveLibrary::Core, "and", include_str!("../../../libs/core/and.lcf")),
    (PrimitiveLibrary::Core, "call", include_str!("../../../libs/core/call.lcf")),
    (PrimitiveLibrary::Core, "div", include_str!("../../../libs/core/div.lcf")),
    (PrimitiveLibrary::Core, "eq", include_str!("../../../libs/core/eq.lcf")),
    (PrimitiveLibrary::Core, "ge", include_str!("../../../libs/core/ge.lcf")),
    (PrimitiveLibrary::Core, "gt", include_str!("../../../libs/core/gt.lcf")),
    (PrimitiveLibrary::Core, "le", include_str!("../../../libs/core/le.lcf")),
    (PrimitiveLibrary::Core, "lt", include_str!("../../../libs/core/lt.lcf")),
    (PrimitiveLibrary::Core, "max", include_str!("../../../libs/core/max.lcf")),
    (PrimitiveLibrary::Core, "min", include_str!("../../../libs/core/min.lcf")),
    (PrimitiveLibrary::Core, "mul", include_str!("../../../libs/core/mul.lcf")),
    (PrimitiveLibrary::Core, "ne", include_str!("../../../libs/core/ne.lcf")),
    (PrimitiveLibrary::Core, "neg", include_str!("../../../libs/core/neg.lcf")),
    (PrimitiveLibrary::Core, "not", include_str!("../../../libs/core/not.lcf")),
    (PrimitiveLibrary::Core, "or", include_str!("../../../libs/core/or.lcf")),
    (PrimitiveLibrary::Core, "pow", include_str!("../../../libs/core/pow.lcf")),
    (PrimitiveLibrary::Core, "quotient", include_str!("../../../libs/core/quotient.lcf")),
    (PrimitiveLibrary::Core, "remainder", include_str!("../../../libs/core/remainder.lcf")),
    (PrimitiveLibrary::Core, "round_to_i32", include_str!("../../../libs/core/round_to_i32.lcf")),
    (PrimitiveLibrary::Core, "select", include_str!("../../../libs/core/select.lcf")),
    (PrimitiveLibrary::Core, "shl", include_str!("../../../libs/core/shl.lcf")),
    (PrimitiveLibrary::Core, "shr", include_str!("../../../libs/core/shr.lcf")),
    (PrimitiveLibrary::Core, "sqrt", include_str!("../../../libs/core/sqrt.lcf")),
    (PrimitiveLibrary::Core, "sub", include_str!("../../../libs/core/sub.lcf")),
    (PrimitiveLibrary::Core, "to_f32", include_str!("../../../libs/core/to_f32.lcf")),
    (PrimitiveLibrary::Core, "to_i32", include_str!("../../../libs/core/to_i32.lcf")),
    (PrimitiveLibrary::Core, "unitless", include_str!("../../../libs/core/unitless.lcf")),
    (PrimitiveLibrary::Core, "with_unit", include_str!("../../../libs/core/with_unit.lcf")),
    (PrimitiveLibrary::Core, "xor", include_str!("../../../libs/core/xor.lcf")),
    (PrimitiveLibrary::String, "concat", include_str!("../../../libs/string/concat.lcf")),
    (PrimitiveLibrary::String, "format", include_str!("../../../libs/string/format.lcf")),
    (PrimitiveLibrary::String, "join", include_str!("../../../libs/string/join.lcf")),
    (PrimitiveLibrary::String, "split", include_str!("../../../libs/string/split.lcf")),
    (PrimitiveLibrary::String, "to_f64", include_str!("../../../libs/string/to_f64.lcf")),
    (PrimitiveLibrary::String, "to_i32", include_str!("../../../libs/string/to_i32.lcf")),
    (PrimitiveLibrary::Errors, "clear", include_str!("../../../libs/errors/clear.lcf")),
    (PrimitiveLibrary::Errors, "make", include_str!("../../../libs/errors/make.lcf")),
    (PrimitiveLibrary::Errors, "merge", include_str!("../../../libs/errors/merge.lcf")),
    (PrimitiveLibrary::Errors, "raise_if", include_str!("../../../libs/errors/raise_if.lcf")),
    (PrimitiveLibrary::Array, "concat", include_str!("../../../libs/array/concat.lcf")),
    (PrimitiveLibrary::Array, "from_rows", include_str!("../../../libs/array/from_rows.lcf")),
    (PrimitiveLibrary::Array, "get", include_str!("../../../libs/array/get.lcf")),
    (PrimitiveLibrary::Array, "len", include_str!("../../../libs/array/len.lcf")),
    (PrimitiveLibrary::Array, "push", include_str!("../../../libs/array/push.lcf")),
    (PrimitiveLibrary::Array, "ramp", include_str!("../../../libs/array/ramp.lcf")),
    (PrimitiveLibrary::Array, "repeat", include_str!("../../../libs/array/repeat.lcf")),
    (PrimitiveLibrary::Array, "reverse", include_str!("../../../libs/array/reverse.lcf")),
    (PrimitiveLibrary::Array, "set", include_str!("../../../libs/array/set.lcf")),
    (PrimitiveLibrary::Array, "slice", include_str!("../../../libs/array/slice.lcf")),
    (PrimitiveLibrary::Array, "sort", include_str!("../../../libs/array/sort.lcf")),
    (PrimitiveLibrary::Array, "sum", include_str!("../../../libs/array/sum.lcf")),
    (PrimitiveLibrary::Array, "to_rows", include_str!("../../../libs/array/to_rows.lcf")),
    (PrimitiveLibrary::Time, "elapsed", include_str!("../../../libs/time/elapsed.lcf")),
    (PrimitiveLibrary::Time, "now", include_str!("../../../libs/time/now.lcf")),
    (PrimitiveLibrary::Time, "wait", include_str!("../../../libs/time/wait.lcf")),
    (PrimitiveLibrary::Ui, "get", include_str!("../../../libs/ui/get.lcf")),
    (PrimitiveLibrary::Ui, "set", include_str!("../../../libs/ui/set.lcf")),
    (PrimitiveLibrary::Bytes, "concat", include_str!("../../../libs/bytes/concat.lcf")),
    (PrimitiveLibrary::Bytes, "from_array", include_str!("../../../libs/bytes/from_array.lcf")),
    (PrimitiveLibrary::Bytes, "from_f32", include_str!("../../../libs/bytes/from_f32.lcf")),
    (PrimitiveLibrary::Bytes, "from_i16", include_str!("../../../libs/bytes/from_i16.lcf")),
    (PrimitiveLibrary::Bytes, "from_i32", include_str!("../../../libs/bytes/from_i32.lcf")),
    (PrimitiveLibrary::Bytes, "from_string", include_str!("../../../libs/bytes/from_string.lcf")),
    (PrimitiveLibrary::Bytes, "from_u16", include_str!("../../../libs/bytes/from_u16.lcf")),
    (PrimitiveLibrary::Bytes, "from_u32", include_str!("../../../libs/bytes/from_u32.lcf")),
    (PrimitiveLibrary::Bytes, "from_u8", include_str!("../../../libs/bytes/from_u8.lcf")),
    (PrimitiveLibrary::Bytes, "len", include_str!("../../../libs/bytes/len.lcf")),
    (PrimitiveLibrary::Bytes, "read_f32", include_str!("../../../libs/bytes/read_f32.lcf")),
    (PrimitiveLibrary::Bytes, "read_i16", include_str!("../../../libs/bytes/read_i16.lcf")),
    (PrimitiveLibrary::Bytes, "read_i32", include_str!("../../../libs/bytes/read_i32.lcf")),
    (PrimitiveLibrary::Bytes, "read_u16", include_str!("../../../libs/bytes/read_u16.lcf")),
    (PrimitiveLibrary::Bytes, "read_u32", include_str!("../../../libs/bytes/read_u32.lcf")),
    (PrimitiveLibrary::Bytes, "read_u8", include_str!("../../../libs/bytes/read_u8.lcf")),
    (PrimitiveLibrary::Bytes, "slice", include_str!("../../../libs/bytes/slice.lcf")),
    (PrimitiveLibrary::Bytes, "to_array", include_str!("../../../libs/bytes/to_array.lcf")),
    (PrimitiveLibrary::Bytes, "to_string", include_str!("../../../libs/bytes/to_string.lcf")),
    (PrimitiveLibrary::Queue, "close", include_str!("../../../libs/queue/close.lcf")),
    (PrimitiveLibrary::Queue, "dequeue", include_str!("../../../libs/queue/dequeue.lcf")),
    (PrimitiveLibrary::Queue, "enqueue", include_str!("../../../libs/queue/enqueue.lcf")),
    (PrimitiveLibrary::Queue, "new", include_str!("../../../libs/queue/new.lcf")),
    (PrimitiveLibrary::Notifier, "latest", include_str!("../../../libs/notifier/latest.lcf")),
    (PrimitiveLibrary::Notifier, "new", include_str!("../../../libs/notifier/new.lcf")),
    (PrimitiveLibrary::Notifier, "send", include_str!("../../../libs/notifier/send.lcf")),
    (PrimitiveLibrary::Notifier, "wait", include_str!("../../../libs/notifier/wait.lcf")),
];

/// The other files of `libs/ui`: the icon of a primitive of `ui` on an element of a kind (spec 10, notation 3.2), by the name
/// of the primitive and that of the kind. Its terminals are those of the file of the primitive, in [`FILES`].
pub const UI_ICONS: &[(&str, &str, &str)] = &[
    ("get", "button", include_str!("../../../libs/ui/get_button.lcf")),
    ("get", "chart", include_str!("../../../libs/ui/get_chart.lcf")),
    ("get", "dropdown", include_str!("../../../libs/ui/get_dropdown.lcf")),
    ("get", "error", include_str!("../../../libs/ui/get_error.lcf")),
    ("get", "graph", include_str!("../../../libs/ui/get_graph.lcf")),
    ("get", "led", include_str!("../../../libs/ui/get_led.lcf")),
    ("get", "numeric", include_str!("../../../libs/ui/get_numeric.lcf")),
    ("get", "switch", include_str!("../../../libs/ui/get_switch.lcf")),
    ("get", "text_box", include_str!("../../../libs/ui/get_text_box.lcf")),
    ("set", "button", include_str!("../../../libs/ui/set_button.lcf")),
    ("set", "chart", include_str!("../../../libs/ui/set_chart.lcf")),
    ("set", "dropdown", include_str!("../../../libs/ui/set_dropdown.lcf")),
    ("set", "error", include_str!("../../../libs/ui/set_error.lcf")),
    ("set", "graph", include_str!("../../../libs/ui/set_graph.lcf")),
    ("set", "led", include_str!("../../../libs/ui/set_led.lcf")),
    ("set", "numeric", include_str!("../../../libs/ui/set_numeric.lcf")),
    ("set", "switch", include_str!("../../../libs/ui/set_switch.lcf")),
    ("set", "text_box", include_str!("../../../libs/ui/set_text_box.lcf")),
];

/// Whether a file is one of these, by its name and its canonical form, which is the embedded file byte for byte: `check`
/// reads it as the block of a primitive, not as a program (spec A.1, A.2), so that it says nothing of them, whatever
/// folder is given. A change that `fmt` undoes (a byte order mark, CR LF, the layout) changes nothing; a file changed in
/// any other way, or under another name, is a program again, and is judged as one. Two files of one name (`to_i32` of
/// `core` and of `string`) are each known by its own text.
pub fn is_block_file(shown: &str, bytes: &[u8], limits: &Limits) -> bool {
    let Some(stem) = crate::file_name::file_name(shown).strip_suffix(".lcf") else { return false };
    let named = |primitive: &str, kind: &str| stem.strip_prefix(primitive).and_then(|rest| rest.strip_prefix('_')) == Some(kind);
    let texts = || {
        let of_ui = UI_ICONS.iter().filter(|&&(primitive, kind, _)| named(primitive, kind)).map(|&(_, _, text)| text);
        FILES.iter().filter(|&&(_, listed, _)| listed == stem).map(|&(_, _, text)| text).chain(of_ui)
    };
    if texts().next().is_none() {
        return false;
    }
    if texts().any(|text| text.as_bytes() == bytes) {
        return true;
    }
    let canonical = labcraft_format::format(bytes, &mut Interner::new(), limits).text;
    canonical.is_some_and(|canonical| texts().any(|text| text == canonical))
}

/// What a file gives: its block, its icon with the names of its file, and its documentation.
struct Read {
    block: Block,
    icon: Option<Icon>,
    doc: Vec<String>,
    names: Interner,
}

impl Read {
    /// Its icon, with the names that its numbers are written in.
    fn icon(&self) -> Option<(&Icon, &Interner)> {
        self.icon.as_ref().map(|icon| (icon, &self.names))
    }
}

/// The files read, by library then by name.
fn read_all() -> &'static HashMap<PrimitiveLibrary, HashMap<&'static str, Read>> {
    static BLOCKS: OnceLock<HashMap<PrimitiveLibrary, HashMap<&'static str, Read>>> = OnceLock::new();
    BLOCKS.get_or_init(|| {
        let mut all: HashMap<PrimitiveLibrary, HashMap<&'static str, Read>> = HashMap::new();
        for &(library, name, text) in FILES {
            if let Some(read) = read(text) {
                all.entry(library).or_default().insert(name, read);
            }
        }
        all
    })
}

fn read_of(library: PrimitiveLibrary, name: &str) -> Option<&'static Read> {
    read_all().get(&library).and_then(|by_name| by_name.get(name))
}

/// The block of the primitive `name` of `library`, when its file gives it one: read once, for every drawing.
pub fn block(library: PrimitiveLibrary, name: &str) -> Option<&'static Block> {
    read_of(library, name).map(|read| &read.block)
}

/// The icon of the primitive `name` of `library` (spec A.1, A.2), with the names of its file, which its numbers are
/// written in; none for `with_unit` and `unitless`, whose unit is a text, or for an icon that `check` would refuse.
pub fn icon(library: PrimitiveLibrary, name: &str) -> Option<(&'static Icon, &'static Interner)> {
    read_of(library, name).and_then(Read::icon)
}

/// The icon of the primitive `name` of `ui` on an element of the kind `kind` (spec 10, notation 3.2), with the names of its
/// file: that of the primitive itself, which shows a front panel, when the kind is not known.
pub fn ui_icon(name: &str, kind: Option<&str>) -> Option<(&'static Icon, &'static Interner)> {
    static ICONS: OnceLock<Vec<(&'static str, &'static str, Read)>> = OnceLock::new();
    let icons = || UI_ICONS.iter().filter_map(|&(primitive, kind, text)| Some((primitive, kind, read(text)?))).collect();
    let of_kind = kind.and_then(|kind| ICONS.get_or_init(icons).iter().find(|(of, on, _)| *of == name && *on == kind));
    match of_kind {
        Some((_, _, read)) => read.icon(),
        None => icon(PrimitiveLibrary::Ui, name),
    }
}

/// The documentation of the primitive `name` of `library`: the `///` lines of its file up to the line that starts with
/// `The block of a primitive`. None for a primitive without a file in [`FILES`].
pub fn doc(library: PrimitiveLibrary, name: &str) -> Option<&'static [String]> {
    read_of(library, name).map(|read| read.doc.as_slice()).filter(|lines| !lines.is_empty())
}

/// The block of a file, read with names of its own: its outline names no terminal, a template (the tests
/// of this module hold it), so nothing of it is read against the names of a check.
fn read(text: &str) -> Option<Read> {
    let (mut file, names) = parse(text)?;
    let (_, signature) = declared(&file)?;
    let (inputs, outputs) = terminals(signature);
    let block = Block::read(file.terminals.as_ref(), file.outline.as_ref(), None, (&inputs, &outputs), &names, HashSet::new());
    let doc = doc_of(&file);
    let icon = file.icon.take().filter(|icon| crate::icon_refused(icon, &names).is_none());
    Some(Read { block, icon, doc, names })
}

/// The `///` lines of the declaration, up to the note on the block file itself.
fn doc_of(file: &File) -> Vec<String> {
    let Decl::Extern(declared) = &file.decl else { return Vec::new() };
    declared
        .comments
        .before
        .iter()
        .filter(|comment| comment.kind == CommentKind::Doc)
        .map(|comment| comment.text.strip_prefix(' ').unwrap_or(&comment.text).trim_end().to_owned())
        .take_while(|line| !line.starts_with("The block of a primitive"))
        .collect()
}

fn parse(text: &str) -> Option<(File, Interner)> {
    let mut names = Interner::new();
    let file = labcraft_format::read(text.as_bytes(), &mut names, &Limits::default()).file?;
    Some((file, names))
}

/// The name and the signature of its `extern` declaration.
fn declared(file: &File) -> Option<(Name, &Signature)> {
    match &file.decl {
        Decl::Extern(declared) => Some((declared.name, &declared.signature)),
        Decl::Function(_) | Decl::Type(_) => None,
    }
}

/// The names of its terminals: inputs, outputs.
fn terminals(signature: &Signature) -> (Vec<Name>, Vec<Name>) {
    (signature.params.iter().map(|param| param.name).collect(), signature.outputs.iter().map(|output| output.name).collect())
}

#[cfg(test)]
mod tests {
    use labcraft_graph::{Generic, Path, TypeExpr};

    use super::*;
    use crate::outline::Read;
    use crate::primitives::{ParamKind, PrimitiveOutput, PrimitiveTy, primitive};

    /// Each file reads, names its primitive, and gives the terminals of the table in their order: the names of its
    /// inputs (its unit, `kind unit`, is no terminal) and of its outputs (spec A.1).
    #[test]
    fn each_file_gives_the_terminals_of_its_primitive() {
        for &(library, name, text) in FILES {
            let (file, names) = parse(text).unwrap_or_else(|| panic!("{name}: the file does not read"));
            let (declared_name, signature) = declared(&file).unwrap_or_else(|| panic!("{name}: no `extern` declaration"));
            assert_eq!(names.resolve(declared_name), name);
            let table = primitive(library, name).unwrap_or_else(|| panic!("{name}: no primitive of this name"));
            let (inputs, outputs) = terminals(signature);
            let text = |list: &[Name]| list.iter().map(|name| names.resolve(*name)).collect::<Vec<_>>();
            let wanted: Vec<&str> = table.params.iter().filter(|param| param.kind == ParamKind::Value).map(|param| param.name).collect();
            assert_eq!(text(&inputs), wanted, "{name}");
            assert_eq!(text(&outputs), table.outputs.unwrap_or_default().to_vec(), "{name}");
            assert!(block(library, name).is_some(), "{name}");
        }
    }

    /// The type variables of each file, their bounds and the types of its terminals are those of the table. The grammar
    /// cannot write the type of some outputs (3.3), and there the file writes something else: `mul`, `div` and `sqrt`
    /// declare one more variable, `pow` gives the type of `x`, and `with_unit` leaves the unit out.
    #[test]
    fn each_file_writes_the_types_of_its_primitive() {
        for &(library, name, text) in FILES {
            let Some((file, names)) = parse(text) else { panic!("{name}") };
            let Some((_, signature)) = declared(&file) else { panic!("{name}") };
            let table = primitive(library, name).unwrap_or_else(|| panic!("{name}: no primitive of this name"));
            let variables = table.variables;
            let bound = |variable: &str| variables.bound.map_or_else(|| variable.to_owned(), |bound| format!("{variable}: {}", bound.as_str()));
            let mut generics: Vec<String> = variables.names.iter().map(|variable| bound(variable)).collect();
            let mut outputs = Vec::new();
            for output in table.results {
                outputs.push(match output {
                    PrimitiveOutput::Is(ty) => ty.text(variables.names),
                    PrimitiveOutput::Slice | PrimitiveOutput::Floats => "[T]".to_owned(),
                    PrimitiveOutput::Product | PrimitiveOutput::Quotient | PrimitiveOutput::Root => {
                        generics.push("R: Number".to_owned());
                        "R".to_owned()
                    }
                    PrimitiveOutput::Power => "T".to_owned(),
                    PrimitiveOutput::WithUnit => "f64".to_owned(),
                });
            }
            let params = table.params.iter().filter(|param| param.kind == ParamKind::Value);
            // The function of `core.call` is any one, which the grammar cannot write: its file writes one of no terminal.
            let text = |ty: PrimitiveTy| if ty == PrimitiveTy::Function { "fn() -> ()".to_owned() } else { ty.text(variables.names) };
            let inputs: Vec<(String, bool)> = params.map(|param| (text(param.ty), param.variadic)).collect();

            let written = |ty: &TypeExpr| labcraft_format::write_type(ty, &names, usize::MAX);
            let segments = |path: &Path| path.segments().map(|segment| names.resolve(segment)).collect::<Vec<_>>().join(".");
            let generic = |generic: &Generic| {
                let variable = names.resolve(generic.name);
                generic.bound.as_ref().map_or_else(|| variable.to_owned(), |bound| format!("{variable}: {}", segments(bound)))
            };
            assert_eq!(signature.generics.iter().map(generic).collect::<Vec<_>>(), generics, "{library:?} {name}: its type variables");
            let types: Vec<(String, bool)> = signature.params.iter().map(|param| (written(&param.ty), param.variadic)).collect();
            assert_eq!(types, inputs, "{library:?} {name}: its inputs");
            let types: Vec<String> = signature.outputs.iter().map(|output| written(&output.ty)).collect();
            assert_eq!(types, outputs, "{library:?} {name}: its outputs");
        }
    }

    /// Its sections read with no problem; the outline of a primitive of `core` is `template primitive`, which names no
    /// terminal, and `core.call` and those of the other libraries have none: the ordinary block (A.1, A.2, A.5).
    #[test]
    fn each_file_has_sections_that_read_and_the_d() {
        for &(library, name, text) in FILES {
            let Some((file, names)) = parse(text) else { panic!("{name}") };
            let Some((_, signature)) = declared(&file) else { panic!("{name}") };
            let (inputs, outputs) = terminals(signature);
            let section = file.terminals.as_ref().unwrap_or_else(|| panic!("{name}: no `terminals` section"));
            let (_, problems) = labcraft_format::block::read(section, &inputs, &outputs, &names);
            assert!(problems.is_empty(), "{name}: {problems:?}");
            let outline = block(library, name).map(|block| &block.outline);
            if library == PrimitiveLibrary::Core && name != "call" {
                assert!(matches!(outline, Some(Some(Read::D { trimmed: true, .. }))), "{name}");
            } else {
                assert!(matches!(outline, Some(None)), "{name}");
            }
        }
    }

    /// Every file of the folders of `libs/` that hold blocks of primitives is in `FILES`, and only those, in the order of
    /// their names.
    #[test]
    fn files_lists_the_folders() {
        for library in [
            PrimitiveLibrary::Core,
            PrimitiveLibrary::String,
            PrimitiveLibrary::Errors,
            PrimitiveLibrary::Array,
            PrimitiveLibrary::Time,
            PrimitiveLibrary::Ui,
            PrimitiveLibrary::Bytes,
            PrimitiveLibrary::Queue,
            PrimitiveLibrary::Notifier,
        ] {
            let name = library.as_str();
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../libs").join(name);
            let mut found: Vec<String> = std::fs::read_dir(path)
                .unwrap()
                .filter_map(|entry| entry.unwrap().path().file_stem().map(|stem| stem.to_string_lossy().into_owned()))
                .collect();
            found.sort();
            let mut listed: Vec<String> = FILES.iter().filter(|&&(of, _, _)| of == library).map(|&(_, name, _)| name.to_owned()).collect();
            if library == PrimitiveLibrary::Ui {
                listed.extend(UI_ICONS.iter().map(|(primitive, kind, _)| format!("{primitive}_{kind}")));
                listed.sort();
            }
            assert_eq!(found, listed, "{name}");
        }
    }

    /// `to_i32` of `core` and of `string` share a name: each file is known by its own text; a text of neither under that
    /// name, or one of them under another name, is not.
    #[test]
    fn two_files_of_one_name_are_each_known() {
        let limits = Limits::default();
        for &(library, _, text) in FILES.iter().filter(|&&(_, name, _)| name == "to_i32") {
            assert!(is_block_file("to_i32.lcf", text.as_bytes(), &limits), "{library:?}");
            assert!(is_block_file("to_i32.lcf", text.replace('\n', "\r\n").as_bytes(), &limits), "{library:?}");
        }
        assert_eq!(FILES.iter().filter(|&&(_, name, _)| name == "to_i32").count(), 2);
        // The text of `to_i32` under another name of a file, or another text under its name, is a program.
        let Some(&(_, _, core_to_i32)) = FILES.iter().find(|&&(library, name, _)| library == PrimitiveLibrary::Core && name == "to_i32") else {
            panic!()
        };
        assert!(!is_block_file("to_f64.lcf", core_to_i32.as_bytes(), &limits));
        assert!(!is_block_file("to_i32.lcf", core_to_i32.replace("i32", "i64").as_bytes(), &limits));
    }

    /// A file of `libs/core` is known by its name and its text, not by one of them.
    #[test]
    fn a_block_file_is_known_whole() {
        let Some(&(_, _, add)) = FILES.iter().find(|&&(_, name, _)| name == "add") else { panic!() };
        assert!(is_block_file("libs/core/add.lcf", add.as_bytes(), &Limits::default()));
        assert!(is_block_file("add.lcf", add.as_bytes(), &Limits::default()));
        assert!(is_block_file("core\\add.lcf", add.as_bytes(), &Limits::default()));
        assert!(!is_block_file("libs/core/sub.lcf", add.as_bytes(), &Limits::default()));
        assert!(!is_block_file("libs/core/add.lct", add.as_bytes(), &Limits::default()));
    }

    /// What `fmt` undoes leaves a file of `libs/core` a block file, so that `check` says the same before and after `fmt`:
    /// a byte order mark, CR LF, another layout. Any other change makes it a program.
    #[test]
    fn a_block_file_is_known_by_its_canonical_form() {
        let Some(&(_, _, pow)) = FILES.iter().find(|&&(_, name, _)| name == "pow") else { panic!() };
        let known = |text: &str| is_block_file("libs/core/pow.lcf", text.as_bytes(), &Limits::default());
        assert!(known(&format!("\u{FEFF}{pow}")), "a byte order mark");
        assert!(known(&pow.replace('\n', "\r\n")), "CR LF");
        assert!(known(&pow.replacen("x: T, exponent", "x: T,  exponent", 1)), "a space more");
        assert!(known(&format!("{pow}\n")), "a line feed more at the end");
        assert!(!known(&pow.replacen("exponent: i32", "exponent: f64", 1)), "another type");
        assert!(!known(&pow.replacen("a constant.", "a constant!", 1)), "another comment");
        assert!(!known(&pow.replacen("labcraft 1", "labcraft 2", 1)), "a file that does not read");
        assert!(!is_block_file("libs/core/sub.lcf", format!("\u{FEFF}{pow}").as_bytes(), &Limits::default()), "under another name");
    }

    /// The canonical form is that of the limits of the command, which `fmt` takes too: under a limit of the size of a
    /// file that the file goes over, it has none, and the file is a program, as `fmt` leaves it.
    #[test]
    fn the_canonical_form_takes_the_limits_of_the_command() {
        let Some(&(_, _, pow)) = FILES.iter().find(|&&(_, name, _)| name == "pow") else { panic!() };
        let spaced = format!("{pow}\n\n\n");
        let large = Limits::default();
        let mut small = Limits::default();
        small.max_file_size = pow.len() as u64;
        assert!(is_block_file("pow.lcf", spaced.as_bytes(), &large));
        assert!(!is_block_file("pow.lcf", spaced.as_bytes(), &small));
    }

    /// Every primitive has its file (A.1, A.2, A.5), and every one but `with_unit` and `unitless`, whose unit is a text, its
    /// icon; a name of another library has none.
    #[test]
    fn every_primitive_has_its_file() {
        for primitive in crate::primitives::PRIMITIVES {
            let (library, name) = (primitive.library, primitive.name);
            assert!(block(library, name).is_some(), "{library:?} {name}");
            assert_eq!(icon(library, name).is_some(), !matches!(name, "with_unit" | "unitless"), "{library:?} {name}");
        }
        assert!(block(PrimitiveLibrary::String, "min").is_none());
    }

    /// Each primitive of `ui` has an icon of its own for each kind of element of spec 10, whose file has the terminals and the
    /// colours of its own file and is known as a block file; an unknown kind, or none, has the icon of its own file.
    #[test]
    fn ui_has_an_icon_for_each_kind_of_element() {
        for name in ["get", "set"] {
            let kinds: Vec<&str> = UI_ICONS.iter().filter(|(primitive, _, _)| *primitive == name).map(|&(_, kind, _)| kind).collect();
            let mut wanted: Vec<&str> = labcraft_types::panel::KINDS.iter().map(|kind| kind.name).collect();
            wanted.sort_unstable();
            assert_eq!(kinds, wanted, "{name}");
            let (panel, _) = icon(PrimitiveLibrary::Ui, name).unwrap_or_else(|| panic!("{name}"));
            for other in [None, Some("dial")] {
                assert!(std::ptr::eq(ui_icon(name, other).unwrap_or_else(|| panic!("{name}")).0, panel), "{name} {other:?}");
            }
            for &(_, kind, text) in UI_ICONS.iter().filter(|(primitive, _, _)| *primitive == name) {
                let (found, _) = ui_icon(name, Some(kind)).unwrap_or_else(|| panic!("{name} {kind}"));
                assert!(!std::ptr::eq(found, panel), "{name} {kind}");
                assert_eq!(read(text).as_ref().map(|read| &read.block), block(PrimitiveLibrary::Ui, name), "{name} {kind}");
                assert!(is_block_file(&format!("libs/ui/{name}_{kind}.lcf"), text.as_bytes(), &Limits::default()), "{name} {kind}");
                assert!(!is_block_file(&format!("libs/ui/{name}{kind}.lcf"), text.as_bytes(), &Limits::default()), "{name} {kind}");
            }
        }
    }

    /// Each file in `FILES` gives its documentation up to `The block of a primitive`, and a name without a file there has
    /// none.
    #[test]
    fn each_file_gives_the_documentation_of_its_primitive() {
        for &(library, name, _) in FILES {
            let lines = doc(library, name).unwrap_or_else(|| panic!("{library:?} {name}: no documentation"));
            assert!(lines.iter().all(|line| !line.contains("The block of a primitive")), "{library:?} {name}: {lines:?}");
        }
        assert_eq!(doc(PrimitiveLibrary::Core, "ge"), Some(&["Whether `a` is above or equal to `b`.".to_owned()][..]));
        assert_eq!(
            doc(PrimitiveLibrary::String, "format"),
            Some(
                &[
                    "The template with each field `{name}` replaced by the value of its input (spec 5.4); an input per field,".to_owned(),
                    "which no signature writes.".to_owned(),
                ][..]
            )
        );
        assert_eq!(doc(PrimitiveLibrary::Bytes, "len"), Some(&["How many bytes there are.".to_owned()][..]));
        assert!(doc(PrimitiveLibrary::Core, "none").is_none());
    }
}
