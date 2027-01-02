//! The editing commands of `docs/commands.md`, section 6.7 (architecture 12.5): each judges its parameters and paths,
//! judges `expected_revision`, reads the files through the `Workspace`, calls `edit::apply`, writes each text that
//! changed (atomic writes), records a step, checks the root again and returns the result of 9.3. And `commands.batch`,
//! `commands.execute` and `history.*`.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use labcraft_check::primitives::{PRIMITIVES, ParamKind, PrimitiveLibrary, primitive};
use labcraft_check::{Checked, DeclaredFunction, DeclaredLibrary, Meaning, MemberPlaces};
use labcraft_diagram::{DiagramLimits, Drawn, style};
use labcraft_edit::{
    Callable, EditError, Files, Input, Judge, Kind, Literal, Lookup, Op, Passage, Point, StructureKind, StructureOption, Terminal, Through, Within,
};
use labcraft_types::{Diagnostic, Interner, Report, Severity, Ty, WireName};
use serde_json::{Map, Value, json};

mod compared;
pub(crate) mod dependencies;
mod described;
mod folders;
mod library;
mod linking;
mod looking;
mod manifest;
mod mask;
mod members;
mod moving;
pub(crate) mod private;
mod search;
mod uses;
pub(crate) use described::describe_library;
pub use library::new_library_refused;
pub(crate) use library::{create_library, rename_library};
pub(crate) use linking::{add_library, copy_libraries, set_folder, unlink};
pub(crate) use looking::look_at_library;
pub(crate) use manifest::{set_manifest, set_private};
pub(crate) use mask::set_mask;
pub(crate) use members::MAX_USES;
pub(crate) use members::uses;
pub(crate) use moving::move_files;
pub use search::places;
pub(crate) use search::{KINDS, project_search};
pub(crate) use uses::{MOST_USES, project_uses};

use crate::drawings::Loaded;
use crate::error::CommandError;
use crate::files::{bytes_of, text_of};
use crate::folders::FoldersChecked;
use crate::history::{Author, Change};
use crate::params::Params;
use crate::paths::{self, Place, Wanted};
use crate::registry::{self, Command};
use crate::session::{Session, check_of};
use crate::workspace::{Entry, Kind as EntryKind, Metadata, Read, Workspace};

/// The most holes one `input.add_value` adds (`count`), far more than a drag of the bottom edge asks.
pub(crate) const MAX_ADDED: usize = 256;

/// At most this many diagnostics in a result *(proposed)*, then `truncated` (commands.md 9.3).
pub const MAX_DIAGNOSTICS: usize = 200;
/// At most this many commands in one `commands.batch` *(proposed)*.
pub const MAX_BATCH: usize = 1_000;

/// The editing commands built, which `Session::dispatch` sends here (commands.md 6.7).
pub const EDITING: &[&str] = &[
    "node.add",
    "constant.add",
    "constant.set",
    "node.delete",
    "wire.connect",
    "wire.disconnect",
    "wire.leave",
    "wire.enter",
    "node.move",
    "frame.resize",
    "node.resize",
    "terminal.move",
    "node.place",
    "node.reframe",
    "node.set_view",
    "layout.arrange",
    "wire.route",
    "input.set_constant",
    "input.clear_constant",
    "input.set_element",
    "input.add_value",
    "input.remove_value",
    "value.rename",
    "node.set_label",
    "node.set_template",
    "node.set_unit",
    "node.set_types",
    "fragment.paste",
    "structure.surround",
    "structure.add_arm",
    "structure.set_patterns",
    "structure.add_carry",
    "structure.add_clause",
    "structure.add_collect",
    "structure.add_last",
    "structure.add_until",
    "structure.add_yield",
    "structure.remove_part",
    "structure.set_passage",
    "structure.inline_carry",
    "structure.set_carry_type",
    "structure.set_option",
    "function.set_doc",
    "type.add_member",
    "type.rename_member",
    "type.set_member",
    "type.move_member",
    "type.remove_member",
    "type.set_alias",
    "type.set_doc",
    "signature.add",
    "signature.remove",
    "signature.rename",
    "signature.set_type",
    "signature.update_readers",
    "signature.set_default",
    "signature.set_doc",
    "block.set_terminal",
    "block.set_size",
    "block.set_band",
    "block.set_color",
    "block.set_fill",
    "block.set_stroke",
    "block.set_outline",
    "block.reset",
    "panel.add",
    "panel.delete",
    "panel.move",
    "panel.free",
    "panel.resize",
    "panel.rename",
    "panel.set_kind",
    "panel.set_argument",
];

/// `direction`: `control` or `indicator` (commands.md 6.7, `panel.add`); whether it is a control. `None` when it is not
/// given and not `required`.
fn direction(params: &Params, required: bool) -> Result<Option<bool>, CommandError> {
    let invalid = || CommandError::of("params.invalid", "direction", "`direction` is `control` or `indicator`");
    match params.get("direction").filter(|value| !value.is_null()) {
        None if required => Err(invalid()),
        None => Ok(None),
        Some(Value::String(word)) if word == "control" => Ok(Some(true)),
        Some(Value::String(word)) if word == "indicator" => Ok(Some(false)),
        Some(_) => Err(invalid()),
    }
}

/// `value` of `panel.set_argument`: a text as the file writes it, or a JSON integer or boolean, written as it is (a JSON
/// number with a fraction or an exponent would come out spelled otherwise, `1e+300`: it goes as a text); `null` removes
/// the argument.
fn argument_value(params: &Params) -> Result<Option<String>, CommandError> {
    match params.get("value") {
        None if params.is_null("value") => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.clone())),
        Some(Value::Number(number)) if number.is_i64() || number.is_u64() => Ok(Some(number.to_string())),
        Some(Value::Bool(on)) => Ok(Some(on.to_string())),
        _ => Err(CommandError::of(
            "params.invalid",
            "value",
            "`value` is the value as the file writes it (`\"Start\"`, `0.5 V`, `held`), a JSON integer or boolean, or `null`",
        )),
    }
}

/// `element` of `input.set_element`: a name, or `null` for the hole.
fn element_name(params: &Params) -> Result<Option<String>, CommandError> {
    match params.get("element") {
        None if params.is_null("element") => Ok(None),
        Some(Value::String(name)) => Ok(Some(name.clone())),
        _ => Err(CommandError::of("params.invalid", "element", "`element` is the name of an element (`stop_button`), or `null`")),
    }
}

/// `unit` of `node.set_unit`: a unit as the text writes it without its brackets, or `null` to take it away.
fn unit_text(params: &Params) -> Result<Option<String>, CommandError> {
    match params.get("unit") {
        None if params.is_null("unit") => Ok(None),
        Some(Value::String(unit)) => Ok(Some(unit.clone())),
        _ => Err(CommandError::of("params.invalid", "unit", "`unit` is a unit as the text writes it without its brackets (`V`), or `null`")),
    }
}

/// The revision of a file: the SHA-256 of its bytes, `sha256:` and 64 lowercase hexadecimal digits (architecture 12.5).
pub fn revision(bytes: &[u8]) -> String {
    format!("sha256:{}", labcraft_trace::sha256_hex(bytes))
}

/// A file that a command edits, judged.
struct Target {
    path: PathBuf,
    shown: String,
}

/// The `.lct` of the project that `file` names, for the commands that edit a type (commands.md 6.7, `type.*`).
fn type_target(session: &Session, text: &str) -> Result<Target, CommandError> {
    let (path, shown) = paths::existing_in_project(&*session.ws, &session.root, text, "file", Wanted::File)?;
    refuse_no_type(&path, &shown)?;
    Ok(Target { path, shown })
}

fn refuse_no_type(path: &Path, shown: &str) -> Result<(), CommandError> {
    if path.extension().is_some_and(|extension| extension == "lct") {
        return Ok(());
    }
    Err(CommandError::of("path.invalid", "file", format!("`{shown}` is not a type file: a type is written in a `.lct` named after it")))
}

/// The `.lcf` of the project that `file` names (commands.md 9.2).
fn target(session: &Session, text: &str) -> Result<Target, CommandError> {
    let (path, shown) = paths::existing_in_project(&*session.ws, &session.root, text, "file", Wanted::File)?;
    if !path.extension().is_some_and(|extension| extension == "lcf") {
        return Err(no_function_file(&shown));
    }
    Ok(Target { path, shown })
}

fn no_function_file(shown: &str) -> CommandError {
    CommandError::of("path.invalid", "file", format!("`{shown}` is not a function file: an editing command takes a `.lcf`"))
}

fn read_text(session: &Session, target: &Target) -> Result<String, CommandError> {
    let place = Place::Project { path: target.path.clone(), shown: target.shown.clone(), exists: true };
    let (bytes, shown) = bytes_of(session, &place, "file")?;
    text_of(bytes, "file", &shown)
}

/// The bytes of a file now, `None` when it is missing.
pub(crate) fn bytes_now(session: &Session, path: &Path) -> Result<Option<Vec<u8>>, CommandError> {
    match session.ws.read(path, session.config.limits.max_file_size) {
        Ok(Read::Bytes(bytes)) => Ok(Some(bytes)),
        Ok(Read::TooLarge(_)) => Err(CommandError::new("file.too_large", "a file of the step is over the limit of `--max-file-size`")),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(CommandError::new("file.unreadable", format!("a file of the step cannot be read: {}", crate::walk::io_text(&error)))),
    }
}

/// What a file of a step holds now. A file that the step expects missing, and that the system reaches only under another
/// spelling of its name (its case, on Windows and macOS), is missing: `file.rename` of `Gain.lcf` to `gain.lcf`.
fn held_now(session: &Session, path: &Path, missing: bool) -> Result<Option<Vec<u8>>, CommandError> {
    let now = bytes_now(session, path)?;
    Ok(now.filter(|_| !missing || crate::external::same_name(session, path)))
}

/// `expected_revision`: each file it names must have that revision, or the command changes nothing (`file.stale`).
fn judge_revisions(session: &Session, params: &Params) -> Result<(), CommandError> {
    judge_revisions_of(session, params, false)
}

/// As [`judge_revisions`]; `manifests`: a manifest `labcraft.toml` may be named, for the commands that write one.
fn judge_revisions_of(session: &Session, params: &Params, manifests: bool) -> Result<(), CommandError> {
    let Some(expected) = params.get("expected_revision") else { return Ok(()) };
    if expected.is_null() {
        return Ok(());
    }
    let Some(expected) = expected.as_object() else {
        return Err(CommandError::of("params.invalid", "expected_revision", "`expected_revision` maps a path to a revision"));
    };
    for (file, wanted) in expected {
        let Some(wanted) = wanted.as_str() else {
            return Err(CommandError::of("params.invalid", "expected_revision", format!("the revision of `{file}` is a text")));
        };
        let manifest =
            manifests && Path::new(file).file_name().is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case(crate::walk::MANIFEST));
        let kind = if manifest { Wanted::Manifest } else { Wanted::File };
        let (path, shown) = paths::existing_in_project(&*session.ws, &session.root, file, "expected_revision", kind)?;
        let now = bytes_now(session, &path)?.map(|bytes| revision(&bytes)).unwrap_or_default();
        if now != wanted {
            return Err(CommandError::of("file.stale", "expected_revision", format!("`{shown}` changed since that revision: it is now `{now}`")));
        }
    }
    Ok(())
}

fn point(params: &Params, name: &str) -> Result<Option<Point>, CommandError> {
    let Some(value) = params.get(name).filter(|value| !value.is_null()) else { return Ok(None) };
    let pair = value.as_array().filter(|pair| pair.len() == 2).and_then(|pair| Some((pair.first()?.as_i64()?, pair.get(1)?.as_i64()?)));
    match pair {
        Some((x, y)) => Ok(Some(Point { x, y })),
        None => Err(CommandError::of("params.invalid", name, format!("`{name}` is `[x, y]`, two integers"))),
    }
}

/// A position that the command needs.
fn required_point(params: &Params, name: &str) -> Result<Point, CommandError> {
    point(params, name)?.ok_or_else(|| CommandError::of("params.invalid", name, format!("`{name}` is `[x, y]`, two integers")))
}

/// A list of positions, `[[x, y], …]`; empty when the parameter is not given.
fn points(params: &Params, name: &str) -> Result<Vec<Point>, CommandError> {
    let Some(given) = params.get(name).filter(|value| !value.is_null()) else { return Ok(Vec::new()) };
    let invalid = || CommandError::of("params.invalid", name, format!("`{name}` is a list of points, `[x, y]` each, two integers"));
    let Some(given) = given.as_array() else { return Err(invalid()) };
    if given.len() > labcraft_edit::MAX_VIA {
        return Err(CommandError::of("params.invalid", name, format!("a route has at most {} points", labcraft_edit::MAX_VIA)));
    }
    given
        .iter()
        .map(|value| {
            let pair = value.as_array().filter(|pair| pair.len() == 2).and_then(|pair| Some((pair.first()?.as_i64()?, pair.get(1)?.as_i64()?)));
            pair.map(|(x, y)| Point { x, y }).ok_or_else(invalid)
        })
        .collect()
}

/// A list of names, each a text; none when the parameter is not given.
fn texts(params: &Params, name: &str) -> Result<Option<Vec<String>>, CommandError> {
    let Some(given) = params.get(name).filter(|value| !value.is_null()) else { return Ok(None) };
    let Some(given) = given.as_array() else {
        return Err(CommandError::of("params.invalid", name, format!("`{name}` is a list of names")));
    };
    let mut found = Vec::with_capacity(given.len());
    for value in given {
        let Some(text) = value.as_str() else {
            return Err(CommandError::of("params.invalid", name, format!("each of `{name}` is named by a text: `reading`, `#close`")));
        };
        found.push(text.to_owned());
    }
    Ok(Some(found))
}

/// A list of wires, each its name, or `{ "wire", "arm" }` with the arm of a `yield` that the name alone does not tell
/// apart (commands.md 9.2); none when the parameter is not given.
pub(crate) fn wire_names(params: &Params, name: &str) -> Result<Option<Vec<WireName>>, CommandError> {
    let Some(given) = params.get(name).filter(|value| !value.is_null()) else { return Ok(None) };
    let Some(given) = given.as_array() else {
        return Err(CommandError::of("params.invalid", name, format!("`{name}` is a list of wires")));
    };
    let mut found = Vec::with_capacity(given.len());
    for value in given {
        let Ok(wire) = serde_json::from_value::<WireName>(value.clone()) else {
            return Err(CommandError::of(
                "params.invalid",
                name,
                format!("each of `{name}` is a wire, `x -> s.b`, or a wire and its arm, `{{ \"wire\": \"got -> kept\", \"arm\": \"stop\" }}`"),
            ));
        };
        found.push(wire);
    }
    Ok(Some(found))
}

/// `types` of `node.set_types`: a list of types, each a text; `[]` removes them, and `null` is no list.
fn types(params: &Params) -> Result<Vec<String>, CommandError> {
    let invalid = || CommandError::of("params.invalid", "types", "`types` is a list of types, each as the text writes it: `[\"f64[A]\"]`, or `[]`");
    let given = params.get("types").and_then(|value| value.as_array()).ok_or_else(invalid)?;
    given.iter().map(|value| value.as_str().map(str::to_owned).ok_or_else(invalid)).collect()
}

/// Where a command puts what it adds: `inside` a structure, in its `arm` (commands.md 6.7).
fn within(params: &Params, inside: &str, arm: &str) -> Within {
    Within { inside: params.str(inside).map(str::to_owned), arm: params.str(arm).map(str::to_owned) }
}

/// `through` of `wire.connect`: `last`, `collect` or `carry` for every loop, or a list of them, one per loop (commands.md
/// 6.7).
fn through(params: &Params) -> Result<Option<Through>, CommandError> {
    let Some(given) = params.get("through").filter(|value| !value.is_null()) else { return Ok(None) };
    let invalid = || CommandError::of("params.invalid", "through", "`through` is `last`, `collect` or `carry`, or a list of them, one per loop");
    through_value(given, &invalid).map(Some)
}

/// One `through`: a passage for every loop, or a non-empty list of them, one per loop; `invalid` otherwise.
fn through_value(given: &Value, invalid: &dyn Fn() -> CommandError) -> Result<Through, CommandError> {
    let passage = |value: &Value| value.as_str().and_then(passage_of).ok_or_else(invalid);
    match given.as_array() {
        Some(list) if !list.is_empty() => Ok(Through::Each(list.iter().map(passage).collect::<Result<_, _>>()?)),
        Some(_) => Err(invalid()),
        None => Ok(Through::All(passage(given)?)),
    }
}

/// `through` of `node.reframe`: for each value, by its name, what `through` of `wire.connect` takes (commands.md 6.7).
fn through_each(params: &Params) -> Result<BTreeMap<String, Through>, CommandError> {
    let Some(given) = params.get("through").filter(|value| !value.is_null()) else { return Ok(BTreeMap::new()) };
    let invalid = || {
        CommandError::of("params.invalid", "through", "`through` maps a value to `last`, `collect` or `carry`, or to a list of them, one per loop")
    };
    let Some(map) = given.as_object() else { return Err(invalid()) };
    map.iter().map(|(name, value)| Ok((name.clone(), through_value(value, &invalid)?))).collect()
}

/// A passage out of a loop as `through` and `structure.set_passage` write it.
fn passage_of(text: &str) -> Option<Passage> {
    match text {
        "carry" => Some(Passage::Carry),
        "collect" => Some(Passage::Collect),
        "last" => Some(Passage::Last),
        _ => None,
    }
}

/// `terminal`: `input x` or `output x` (commands.md 6.7).
fn terminal(params: &Params) -> Result<Terminal, CommandError> {
    let text = params.text("terminal")?;
    Terminal::parse(text).ok_or_else(|| {
        CommandError::of("params.invalid", "terminal", format!("`{}` is no terminal: `input x` or `output x`", labcraft_edit::cut(text)))
    })
}

/// `y`: a height on the edge of a frame (commands.md 6.7).
fn height(params: &Params) -> Result<i64, CommandError> {
    params.get("y").and_then(Value::as_i64).ok_or_else(|| CommandError::of("params.invalid", "y", "`y` is an integer"))
}

/// The same, of a command that does without one.
fn height_given(params: &Params) -> Result<Option<i64>, CommandError> {
    params.get("y").map(|_| height(params)).transpose()
}

/// The operation of an editing command, from its parameters.
fn op_of(session: &Session, id: &str, params: &Params) -> Result<(Op, Target), CommandError> {
    let target = if id.starts_with("type.") { type_target(session, params.text("file")?)? } else { target(session, params.text("file")?)? };
    let file = target.shown.clone();
    let name = params.str("name").map(str::to_owned);
    let op = match id {
        "node.add" => {
            let into = params.str("into").map(str::to_owned);
            Op::NodeAdd { file, call: params.text("call")?.to_owned(), at: point(params, "at")?, name, into, within: within(params, "inside", "arm") }
        }
        "constant.add" => {
            Op::ConstantAdd { file, value: params.text("value")?.to_owned(), at: point(params, "at")?, name, within: within(params, "inside", "arm") }
        }
        "constant.set" => Op::ConstantSet { file, constant: params.text("constant")?.to_owned(), value: params.text("value")?.to_owned() },
        "node.delete" => Op::NodeDelete { file, nodes: texts(params, "nodes")?.unwrap_or_default() },
        "node.move" => Op::NodeMove { file, nodes: texts(params, "nodes")?.unwrap_or_default(), by: required_point(params, "by")? },
        // `size` is required (the schema), and `null` removes the entry (notation 2.4).
        "frame.resize" => Op::FrameResize { file, inside: params.str("inside").map(str::to_owned), size: point(params, "size")? },
        "node.resize" => Op::NodeResize { file, node: params.text("node")?.to_owned(), size: point(params, "size")? },
        "node.place" => Op::NodePlace { file, node: params.text("node")?.to_owned(), at: required_point(params, "at")? },
        "node.reframe" => Op::NodeReframe {
            file,
            nodes: texts(params, "nodes")?.unwrap_or_default(),
            within: within(params, "inside", "arm"),
            at: point(params, "at")?,
            through: through_each(params)?,
        },
        "terminal.move" => Op::TerminalMove { file, terminal: terminal(params)?, y: height(params)? },
        "node.set_view" => {
            let view = match params.text("view")? {
                "standard" => Some(labcraft_graph::View::Standard),
                "compact" => Some(labcraft_graph::View::Compact),
                "default" => None,
                other => {
                    return Err(CommandError::of("params.invalid", "view", format!("`{other}` is no view: `standard`, `compact` or `default`")));
                }
            };
            Op::NodeSetView { file, nodes: texts(params, "nodes")?.unwrap_or_default(), view }
        }
        "layout.arrange" => Op::LayoutArrange {
            file,
            nodes: texts(params, "nodes")?,
            wires: wire_names(params, "wires")?.unwrap_or_default(),
            terminals: texts(params, "terminals")?.unwrap_or_default(),
            within: within(params, "inside", "arm"),
        },
        "wire.connect" => Op::WireConnect {
            file,
            from: params.text("from")?.to_owned(),
            to: params.text("to")?.to_owned(),
            replace: params.bool("replace"),
            accept_mismatch: params.bool("accept_mismatch"),
            arm: params.str("arm").map(str::to_owned),
            through: through(params)?,
        },
        "wire.disconnect" => {
            let arm = params.str("arm").map(str::to_owned);
            Op::WireDisconnect { file, wire: params.text("wire")?.to_owned(), arm, at: point(params, "at")? }
        }
        "wire.route" => {
            let arm = params.str("arm").map(str::to_owned);
            Op::WireRoute { file, wire: params.text("wire")?.to_owned(), arm, at: point(params, "at")?, via: points(params, "via")? }
        }
        "wire.leave" => Op::WireLeave {
            file,
            from: params.text("from")?.to_owned(),
            within: within(params, "inside", "arm"),
            at: required_point(params, "at")?,
            via: points(params, "via")?,
        },
        "wire.enter" => Op::WireEnter {
            file,
            from: params.text("from")?.to_owned(),
            structure: params.text("structure")?.to_owned(),
            y: height(params)?,
            via: points(params, "via")?,
        },
        "input.set_constant" => Op::InputSetConstant {
            file,
            to: params.text("to")?.to_owned(),
            value: params.text("value")?.to_owned(),
            replace: params.bool("replace"),
            accept_mismatch: params.bool("accept_mismatch"),
            arm: params.str("arm").map(str::to_owned),
            comments_of: params.str("comments_of").map(str::to_owned),
        },
        "input.clear_constant" => Op::InputClearConstant { file, to: params.text("to")?.to_owned(), arm: params.str("arm").map(str::to_owned) },
        "input.set_element" => Op::InputSetElement { file, to: params.text("to")?.to_owned(), element: element_name(params)? },
        "input.add_value" => {
            let count = match params.get("count") {
                None => 1,
                Some(_) => params
                    .u64("count")
                    .and_then(|count| usize::try_from(count).ok())
                    .filter(|count| (1..=MAX_ADDED).contains(count))
                    .ok_or_else(|| CommandError::of("params.invalid", "count", format!("`count` is a whole number from 1 to {MAX_ADDED}")))?,
            };
            Op::InputAddValue { file, to: params.text("to")?.to_owned(), count }
        }
        "input.remove_value" => Op::InputRemoveValue { file, to: params.text("to")?.to_owned() },
        "value.rename" => Op::ValueRename { file, value: params.text("value")?.to_owned(), name: params.text("name")?.to_owned() },
        "node.set_label" => {
            let line = params.u64("line").and_then(|line| u32::try_from(line).ok()).filter(|line| *line > 0);
            let Some(line) = line else {
                return Err(CommandError::of("params.invalid", "line", "`line` is a line of the file, from 1"));
            };
            Op::NodeSetLabel { file, line, label: params.text("label")?.to_owned() }
        }
        "node.set_template" => Op::NodeSetTemplate { file, node: params.text("node")?.to_owned(), template: params.text("template")?.to_owned() },
        "node.set_unit" => Op::NodeSetUnit { file, node: params.text("node")?.to_owned(), unit: unit_text(params)? },
        "node.set_types" => Op::NodeSetTypes { file, node: params.text("node")?.to_owned(), types: types(params)? },
        "fragment.paste" => Op::FragmentPaste {
            file,
            text: params.text("text")?.to_owned(),
            at: required_point(params, "at")?,
            within: within(params, "inside", "arm"),
        },
        "structure.surround" => {
            let kind = params.text("kind")?;
            let Some(kind) = StructureKind::parse(kind) else {
                return Err(CommandError::of(
                    "params.invalid",
                    "kind",
                    format!("`{kind}` is no structure: `match`, `handle`, `for`, `loop` or `events`"),
                ));
            };
            Op::StructureSurround {
                file,
                kind,
                nodes: texts(params, "nodes")?.unwrap_or_default(),
                selector: params.str("selector").map(str::to_owned),
                over: params.str("over").map(str::to_owned),
                arm: params.str("arm").map(str::to_owned),
                within: within(params, "inside", "inside_arm"),
                at: point(params, "at")?,
                size: point(params, "size")?,
            }
        }
        "structure.add_arm" => {
            Op::StructureAddArm { file, structure: params.text("structure")?.to_owned(), patterns: params.text("patterns")?.to_owned() }
        }
        "structure.set_patterns" => Op::StructureSetPatterns {
            file,
            structure: params.text("structure")?.to_owned(),
            arm: params.text("arm")?.to_owned(),
            patterns: params.text("patterns")?.to_owned(),
        },
        "structure.add_carry" => Op::StructureAddCarry {
            file,
            structure: params.text("structure")?.to_owned(),
            name: params.text("name")?.to_owned(),
            initial: params.str("initial").map(str::to_owned),
            ty: params.str("type").map(str::to_owned),
        },
        "structure.add_clause" => {
            Op::StructureAddClause { file, structure: params.text("structure")?.to_owned(), over: params.text("over")?.to_owned(), name }
        }
        "structure.add_collect" => {
            let (structure, value) = (params.text("structure")?.to_owned(), params.text("value")?.to_owned());
            Op::StructureAddCollect { file, structure, value, name, y: height_given(params)? }
        }
        "structure.add_last" => {
            let (structure, value) = (params.text("structure")?.to_owned(), params.text("value")?.to_owned());
            Op::StructureAddLast { file, structure, value, name, y: height_given(params)? }
        }
        "structure.add_until" => {
            Op::StructureAddUntil { file, structure: params.text("structure")?.to_owned(), value: params.str("value").map(str::to_owned) }
        }
        "structure.add_yield" => Op::StructureAddYield {
            file,
            structure: params.text("structure")?.to_owned(),
            arm: params.text("arm")?.to_owned(),
            value: params.text("value")?.to_owned(),
            name,
            y: height_given(params)?,
        },
        "structure.remove_part" => {
            Op::StructureRemovePart { file, structure: params.text("structure")?.to_owned(), part: params.text("part")?.to_owned() }
        }
        "structure.set_passage" => {
            let text = params.text("to")?;
            let Some(to) = passage_of(text) else {
                return Err(CommandError::of("params.invalid", "to", format!("`{text}` is no passage: `carry`, `collect` or `last`")));
            };
            Op::StructureSetPassage { file, structure: params.text("structure")?.to_owned(), part: params.text("part")?.to_owned(), to }
        }
        "structure.inline_carry" => {
            Op::StructureInlineCarry { file, structure: params.text("structure")?.to_owned(), carry: params.text("carry")?.to_owned() }
        }
        "structure.set_carry_type" => Op::StructureSetCarryType {
            file,
            structure: params.text("structure")?.to_owned(),
            carry: params.text("carry")?.to_owned(),
            ty: params.str("type").map(str::to_owned),
        },
        "structure.set_option" => {
            let option = match params.text("option")? {
                "continue_on_error" => StructureOption::ContinueOnError,
                "parallel" => StructureOption::Parallel,
                other => {
                    return Err(CommandError::of("params.invalid", "option", format!("`{other}` is no option: `continue_on_error` or `parallel`")));
                }
            };
            let Some(on) = params.get("on").and_then(serde_json::Value::as_bool) else {
                return Err(CommandError::of("params.invalid", "on", "`on` is `true` or `false`"));
            };
            Op::StructureSetOption { file, structure: params.text("structure")?.to_owned(), option, on }
        }
        "function.set_doc" => Op::FunctionSetDoc { file, doc: params.str("doc").unwrap_or_default().to_owned() },
        "type.add_member" => Op::TypeAddMember {
            file,
            name: params.text("name")?.to_owned(),
            ty: params.str("type").map(str::to_owned),
            values: texts(params, "values")?,
            position: params.u64("position"),
        },
        "type.rename_member" => Op::TypeRenameMember { file, member: params.text("member")?.to_owned(), name: params.text("name")?.to_owned() },
        "type.set_member" => Op::TypeSetMember {
            file,
            member: params.text("member")?.to_owned(),
            ty: params.str("type").map(str::to_owned),
            values: texts(params, "values")?,
        },
        "type.move_member" => {
            let position =
                params.u64("position").ok_or_else(|| CommandError::of("params.invalid", "position", "`position` is a whole number, from 0"))?;
            Op::TypeMoveMember { file, member: params.text("member")?.to_owned(), position }
        }
        "type.remove_member" => Op::TypeRemoveMember { file, member: params.text("member")?.to_owned() },
        "type.set_alias" => Op::TypeSetAlias { file, ty: params.text("type")?.to_owned() },
        "type.set_doc" => Op::TypeSetDoc { file, doc: params.str("doc").unwrap_or_default().to_owned() },
        "signature.add" => Op::SignatureAdd {
            file,
            terminal: terminal(params)?,
            ty: params.text("type")?.to_owned(),
            default: params.str("default").map(str::to_owned),
            position: params.u64("position"),
        },
        "signature.remove" => Op::SignatureRemove { file, terminal: terminal(params)? },
        "signature.rename" => Op::SignatureRename { file, terminal: terminal(params)?, name: params.text("name")?.to_owned() },
        "signature.set_type" => Op::SignatureSetType { file, terminal: terminal(params)?, ty: params.text("type")?.to_owned() },
        "signature.update_readers" => Op::SignatureUpdateReaders { file, terminal: terminal(params)? },
        // `default` is required (the schema), and `null` makes the input required.
        "signature.set_default" => Op::SignatureSetDefault { file, terminal: terminal(params)?, default: params.str("default").map(str::to_owned) },
        "signature.set_doc" => Op::SignatureSetDoc { file, terminal: terminal(params)?, doc: params.str("doc").unwrap_or_default().to_owned() },
        "block.set_terminal" => {
            let at = match params.get("place") {
                None => None,
                Some(place) => {
                    let place = match place {
                        Value::Number(number) => number.to_string(),
                        Value::String(text) => text.clone(),
                        _ => String::new(),
                    };
                    Some(labcraft_edit::BlockAt::parse(params.text("side")?, &place).map_err(command_error)?)
                }
            };
            Op::BlockSetTerminal { file, terminal: terminal(params)?, at }
        }
        "block.set_size" => {
            let size = |key: &str| -> Result<Option<Option<u32>>, CommandError> {
                if params.is_null(key) {
                    return Ok(Some(None));
                }
                match params.get(key) {
                    None => Ok(None),
                    Some(value) => match value.as_u64().and_then(|places| u32::try_from(places).ok()) {
                        Some(places) => Ok(Some(Some(places))),
                        None => Err(CommandError::of("params.invalid", key, format!("`{key}` is a number of places"))),
                    },
                }
            };
            Op::BlockSetSize { file, top: size("top")?, left: size("left")? }
        }
        "block.set_band" => {
            let band = match params.str("band") {
                None => None,
                Some(text) => Some(labcraft_graph::BandPlace::from_word(text).ok_or_else(|| {
                    CommandError::of("params.invalid", "band", format!("`{}` is no band: `hidden`, `inside` or `above`", labcraft_edit::cut(text)))
                })?),
            };
            Op::BlockSetBand { file, band }
        }
        "block.set_color" | "block.set_fill" | "block.set_stroke" => {
            // The word after `block.set_` is that of the line.
            let Some(role) = id.strip_prefix("block.set_").and_then(labcraft_graph::ColourRole::from_word) else {
                return Err(CommandError::internal(format!("`{id}` is no colour of a block")));
            };
            let key = role.word();
            let colour = match params.get(key) {
                None if params.is_null(key) => None,
                Some(Value::String(colour)) => Some(colour.clone()),
                _ => return Err(CommandError::of("params.invalid", key, format!("`{key}` is a colour `#RRGGBB`, or `null`"))),
            };
            Op::BlockSetColour { file, role, colour }
        }
        "block.set_outline" => match params.get("outline") {
            None if params.is_null("outline") => Op::BlockSetOutline { file, outline: None },
            None => return Err(CommandError::of("params.invalid", "outline", "`outline` is required: the items, or `null`".to_owned())),
            Some(Value::String(items)) => Op::BlockSetOutline { file, outline: Some(items.clone()) },
            Some(_) => return Err(CommandError::of("params.invalid", "outline", "`outline` is the items, one per line, or `null`".to_owned())),
        },
        "block.reset" => Op::BlockReset { file },
        "panel.add" => Op::PanelAdd {
            file,
            kind: params.text("kind")?.to_owned(),
            control: direction(params, true)?.unwrap_or(true),
            name,
            at: point(params, "at")?,
        },
        "panel.delete" => Op::PanelDelete { file, elements: texts(params, "elements")?.unwrap_or_default() },
        "panel.move" => Op::PanelMove { file, elements: texts(params, "elements")?.unwrap_or_default(), by: required_point(params, "by")? },
        "panel.free" => Op::PanelFree { file, elements: texts(params, "elements")?.unwrap_or_default() },
        // `size` is required (the schema), and `null` removes it.
        "panel.resize" => Op::PanelResize { file, element: params.text("element")?.to_owned(), size: point(params, "size")? },
        "panel.rename" => Op::PanelRename { file, element: params.text("element")?.to_owned(), name: params.text("name")?.to_owned() },
        "panel.set_kind" => Op::PanelSetKind {
            file,
            element: params.text("element")?.to_owned(),
            kind: params.text("kind")?.to_owned(),
            control: direction(params, false)?,
        },
        "panel.set_argument" => Op::PanelSetArgument {
            file,
            element: params.text("element")?.to_owned(),
            argument: params.text("argument")?.to_owned(),
            value: argument_value(params)?,
        },
        other => return Err(CommandError::internal(format!("`{other}` is no editing command"))),
    };
    Ok((op, target))
}

fn command_error(error: EditError) -> CommandError {
    let mut found = match error.parameter {
        Some(parameter) => CommandError::of(error.code, parameter, error.message),
        None => CommandError::new(error.code, error.message),
    };
    found = found.expecting(&error.expected);
    found
}

/// A workspace that reads some files from memory: the texts of a batch not written yet, or a text that a wire would
/// write, for the check that judges it. It writes nothing.
struct Overlay<'a> {
    inner: &'a dyn Workspace,
    files: &'a BTreeMap<PathBuf, Vec<u8>>,
    /// Those that the disk has and that are not there.
    gone: HashSet<&'a Path>,
    /// What the disk does not have yet, by its folder: the files, and the folders that they need.
    made: HashMap<&'a Path, Vec<(&'a std::ffi::OsStr, EntryKind)>>,
    /// The folders of `made`.
    folders: HashSet<&'a Path>,
}

impl<'a> Overlay<'a> {
    fn new(inner: &'a dyn Workspace, files: &'a BTreeMap<PathBuf, Vec<u8>>, gone: HashSet<&'a Path>) -> Self {
        let mut made: HashMap<&Path, Vec<(&std::ffi::OsStr, EntryKind)>> = HashMap::new();
        let mut folders: HashSet<&Path> = HashSet::new();
        for file in files.keys().filter(|file| inner.link_metadata(file).is_err()) {
            let (mut path, mut kind) = (file.as_path(), EntryKind::File);
            while let (Some(folder), Some(name)) = (path.parent(), path.file_name()) {
                made.entry(folder).or_default().push((name, kind));
                // One that an earlier file needed is there already, with those above it.
                if folders.contains(folder) || inner.link_metadata(folder).is_ok() {
                    break;
                }
                folders.insert(folder);
                (path, kind) = (folder, EntryKind::Folder);
            }
        }
        Overlay { inner, files, gone, made, folders }
    }

    fn there<'p>(&self, path: &'p Path) -> io::Result<&'p Path> {
        if self.gone.contains(path) { Err(io::Error::from(io::ErrorKind::NotFound)) } else { Ok(path) }
    }

    /// What the overlay holds that the disk does not have yet: the new file of `function.extract`, the folder of a library copied.
    fn only_here(&self, path: &Path) -> Option<Metadata> {
        if self.folders.contains(path) {
            return Some(Metadata { kind: EntryKind::Folder, len: 0, modified: None, read_only: false });
        }
        let bytes = self.files.get(path)?;
        self.inner.link_metadata(path).is_err().then_some(Metadata {
            kind: EntryKind::File,
            len: bytes.len() as u64,
            modified: None,
            read_only: false,
        })
    }
}

impl Workspace for Overlay<'_> {
    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        self.only_here(path).map_or_else(|| self.inner.canonicalize(self.there(path)?), |_| Ok(path.to_path_buf()))
    }
    fn absolute(&self, path: &Path) -> io::Result<PathBuf> {
        self.inner.absolute(path)
    }
    fn current(&self) -> Option<PathBuf> {
        self.inner.current()
    }
    fn metadata(&self, path: &Path) -> io::Result<Metadata> {
        self.only_here(path).map_or_else(|| self.inner.metadata(self.there(path)?), Ok)
    }
    fn link_metadata(&self, path: &Path) -> io::Result<Metadata> {
        self.only_here(path).map_or_else(|| self.inner.link_metadata(self.there(path)?), Ok)
    }
    fn read_dir(&self, path: &Path, each: &mut dyn FnMut(io::Result<Entry>)) -> io::Result<()> {
        if !self.folders.contains(path) {
            self.inner.read_dir(path, &mut |entry| {
                if self.gone.is_empty() || !entry.as_ref().is_ok_and(|entry| self.gone.contains(path.join(&entry.name).as_path())) {
                    each(entry);
                }
            })?;
        }
        for (name, kind) in self.made.get(path).into_iter().flatten() {
            each(Ok(Entry { name: (*name).to_owned(), kind: Ok(*kind) }));
        }
        Ok(())
    }
    fn read(&self, path: &Path, max: u64) -> io::Result<Read> {
        match self.files.get(path) {
            Some(bytes) if bytes.len() as u64 > max => Ok(Read::TooLarge(bytes.len() as u64)),
            Some(bytes) => Ok(Read::Bytes(bytes.clone())),
            None => self.inner.read(self.there(path)?, max),
        }
    }
    fn write(&self, _: &Path, _: &[u8]) -> io::Result<()> {
        Err(io::Error::from(io::ErrorKind::PermissionDenied))
    }
    fn create_folders(&self, _: &Path) -> io::Result<()> {
        Err(io::Error::from(io::ErrorKind::PermissionDenied))
    }
    fn rename(&self, _: &Path, _: &Path) -> io::Result<()> {
        Err(io::Error::from(io::ErrorKind::PermissionDenied))
    }
    fn remove_file(&self, _: &Path) -> io::Result<()> {
        Err(io::Error::from(io::ErrorKind::PermissionDenied))
    }
}

#[cfg(test)]
thread_local! {
    /// How many drawings the judges of this thread made.
    static DRAWN: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// A drawing that a command asked for, none when it does not draw, with every text that it read besides those on the disk.
struct Pictured {
    file: String,
    text: String,
    /// The texts in memory of the other files: a call or a type of them changes what the file draws.
    others: BTreeMap<PathBuf, Vec<u8>>,
    drawing: Option<Arc<labcraft_diagram::Drawing>>,
}

/// The drawings kept *(proposed)*: the text before a command, the one after it, and what it asks of a text in between.
const KEPT_DRAWINGS: usize = 4;

/// The last drawings of a command, or of the commands of a batch, which share them: the text after one is the text before
/// the next. The disk and the view stay as they are meanwhile.
#[derive(Clone, Default)]
struct Drawings(Rc<RefCell<VecDeque<Pictured>>>);

/// The last text typed by [`SessionJudge::value_type`]: its file, its text, and its check, none when every text in memory
/// is the one on the disk.
type Typed = (String, String, Option<Arc<FoldersChecked>>);

/// A check that a judge reads: that of the root, or that of a library that the project only reads, which its window keeps.
#[derive(Clone, Copy)]
struct Kept<'a> {
    checked: Option<(&'a Checked, &'a Interner)>,
    report: &'a Report,
}

impl<'a> From<&'a FoldersChecked> for Kept<'a> {
    fn from(kept: &'a FoldersChecked) -> Kept<'a> {
        Kept { checked: kept.checked.first().map(|(checked, names)| (checked, names)), report: &kept.report }
    }
}

impl<'a> From<&'a Loaded> for Kept<'a> {
    fn from(loaded: &'a Loaded) -> Kept<'a> {
        Kept { checked: loaded.checked.as_ref().map(|checked| (checked, &loaded.names)), report: &loaded.report }
    }
}

/// What `edit` asks of the program, from the check of the session (architecture 12.3).
struct SessionJudge<'a> {
    session: &'a Session,
    /// The check of the root before the command, with the texts of a batch when it changed another file (`Texts::judged`);
    /// for a file of a shipped library or of a linked one, the check of that library.
    kept: Kept<'a>,
    /// The texts of a batch not written yet.
    memory: &'a BTreeMap<PathBuf, Vec<u8>>,
    /// The last check that `value_type` made of a text that is not the one on the disk, with that file and text: a
    /// structure asks the type of several values of one text (commands.md 9.6).
    typed: std::cell::RefCell<Option<Typed>>,
    /// The last drawings that the commands asked for (`drawing`).
    drawn: Drawings,
    /// By the first name of a path: the check with `use` of that name, none when no library may bear it
    /// (`library_of_path`).
    with_use_known: std::cell::RefCell<BTreeMap<String, Option<FoldersChecked>>>,
}

/// The library of the check that `name` names in `file`, `a.b` for a sub-library (spec 4), and its place; the root is named by its
/// manifest alone.
fn library_named<'c>(checked: &'c Checked, file: &str, name: &str) -> Option<(usize, &'c DeclaredLibrary)> {
    let from = checked.files.iter().find(|found| found.shown == file).and_then(|found| checked.libraries.get(found.library as usize));
    let imported = from.and_then(|from| from.imports.get(name)).map(|index| *index as usize);
    let imported = imported.and_then(|index| Some((index, checked.libraries.get(index)?)));
    let called = || checked.libraries.iter().enumerate().find(|(_, library)| library.seen && !library.called.is_empty() && library.called == name);
    imported.or_else(called)
}

/// Whether `path` names something that the library `library` of the check holds, after its name: a function or a type
/// (`visa.read`), or a variant of an enumeration (`serial.StopBits.Two`).
fn holds(checked: &Checked, names: &Interner, file: &str, library: &str, path: &str) -> bool {
    let Some((_, declared)) = library_named(checked, file, library) else { return false };
    let Some(rest) = path.strip_prefix(library).and_then(|rest| rest.strip_prefix('.')) else { return false };
    match rest.split_once('.') {
        None => names.find(rest).is_some_and(|name| declared.functions.contains_key(&name) || declared.types.contains_key(&name)),
        Some((type_name, variant)) => names
            .find(type_name)
            .and_then(|name| declared.types.get(&name))
            .is_some_and(|found| matches!(checked.types.get(found.definition), Ty::Enum(variants) if variants.iter().any(|candidate| names.resolve(candidate.name) == variant))),
    }
}

impl SessionJudge<'_> {
    fn checked(&self) -> Option<(&Checked, &Interner)> {
        self.kept.checked
    }

    /// Whether `kept` is the check of these texts, those of `file` among them: each is the one on the disk. A file that
    /// the project only reads is never written.
    fn keeps(&self, file: &str, files: &BTreeMap<PathBuf, Vec<u8>>) -> bool {
        crate::linked::is_read_only_file(file)
            || files.iter().all(|(path, bytes)| bytes_now(self.session, path).ok().flatten().as_deref() == Some(bytes.as_slice()))
    }

    /// Whether `library` (`serial`, `a.b`) is a library that the project knows, seen from `file`: none when it is not;
    /// when it is, whether it holds the rest of `path`, or true when `of_a_value` is not asked (`library_of_path`). A
    /// library delivered with LabCraft or of a lib path that no file uses yet is found by a check of `file` with its
    /// `use`, as for `node.add`: only a name that one of them bears is worth that check, made once per command, its answer
    /// kept whatever it is.
    fn library_holds(&self, file: &str, library: &str, path: &str, of_a_value: bool) -> Option<bool> {
        let answer = |(checked, names): (&Checked, &Interner)| {
            library_named(checked, file, library).map(|_| !of_a_value || holds(checked, names, file, library, path))
        };
        if let Some(found) = self.checked().and_then(answer) {
            return Some(found);
        }
        if let Some(primitive_library) = PrimitiveLibrary::from_name(library) {
            let rest = path.strip_prefix(library).and_then(|rest| rest.strip_prefix('.')).unwrap_or_default();
            return Some(!of_a_value || primitive(primitive_library, rest).is_some());
        }
        let mut known = self.with_use_known.borrow_mut();
        let kept = known.entry(library.to_owned()).or_insert_with(|| {
            let config = &self.session.config;
            let ws = &self.session.ws;
            let folder = library.replace('.', "/");
            // An entry of `dependencies`, or the name of the project itself (spec 4.2, 4.3).
            let first = library.split('.').next().unwrap_or_default();
            let of_a_manifest = |(checked, _): (&Checked, &Interner)| {
                checked
                    .libraries
                    .iter()
                    .any(|found| found.own_name.as_deref() == Some(first) || found.linked.is_some() && found.called.split('.').next() == Some(first))
            };
            let may_be = config.shipped.find(library).is_some()
                || self.checked().is_some_and(of_a_manifest)
                || config
                    .lib_paths
                    .iter()
                    .any(|root| ws.metadata(&root.join(&folder)).is_ok_and(|found| found.kind == crate::workspace::Kind::Folder));
            if may_be { self.with_use(file, library) } else { None }
        });
        Kept::from(kept.as_ref()?).checked.and_then(answer)
    }
}

fn inputs_of(function: &DeclaredFunction, names: &Interner) -> Vec<Input> {
    let variadic_at = function.params.iter().position(|param| param.variadic);
    function
        .params
        .iter()
        .enumerate()
        .map(|(index, param)| Input {
            name: names.resolve(param.name).to_owned(),
            required: !param.has_default && !param.variadic,
            variadic: param.variadic,
            named_only: variadic_at.is_some_and(|at| index > at),
            element: param.element,
            literal: None,
        })
        .collect()
}

fn function_of(function: &DeclaredFunction, names: &Interner, library: Option<&str>) -> Callable {
    Callable {
        kind: Kind::Function,
        library: library.map(str::to_owned),
        inputs: inputs_of(function, names),
        outputs: function.outputs.iter().map(|output| names.resolve(output.name).to_owned()).collect(),
        // A generic function of the user comes with a later milestone (`LC4006`).
        generics: 0,
    }
}

/// A struct type of a library, or a variant of an enumeration that holds values.
fn type_callable(
    checked: &Checked,
    names: &Interner,
    library: &DeclaredLibrary,
    type_name: &str,
    variant: Option<&str>,
    used: Option<&str>,
) -> Option<Callable> {
    let declared = library.types.get(&names.find(type_name)?)?;
    match (checked.types.get(declared.definition), variant) {
        (Ty::Struct(fields), None) => Some(Callable {
            kind: Kind::Struct,
            library: used.map(str::to_owned),
            inputs: fields
                .iter()
                .map(|(name, _)| Input {
                    name: names.resolve(*name).to_owned(),
                    required: true,
                    variadic: false,
                    named_only: false,
                    element: false,
                    literal: None,
                })
                .collect(),
            outputs: vec![type_name.to_owned()],
            generics: 0,
        }),
        (Ty::Enum(variants), Some(variant)) => {
            let found = variants.iter().find(|candidate| names.resolve(candidate.name) == variant)?;
            if found.values.is_empty() {
                return None;
            }
            Some(Callable {
                kind: Kind::Variant,
                library: used.map(str::to_owned),
                inputs: found
                    .values
                    .iter()
                    .map(|_| Input { name: String::new(), required: true, variadic: false, named_only: false, element: false, literal: None })
                    .collect(),
                outputs: vec![type_name.to_owned()],
                generics: 0,
            })
        }
        _ => None,
    }
}

impl SessionJudge<'_> {
    /// Whether a library of this name replaces the primitive library that gives way to it (docs/cli.md, section 3, rule 1),
    /// as the check of `file` resolves its `use`: a folder of the project is in every check of the root; a library of a
    /// `--lib-path` only once a file uses it, so a file that does not yet is checked with the `use` that `node.add` writes.
    fn replaced(&self, file: &str, library: PrimitiveLibrary) -> bool {
        let Some((checked, names)) = self.checked() else { return false };
        if checked.replaces(library) {
            return true;
        }
        // Without a `--lib-path`, only a folder of the project could replace it, and the check of the root has them all.
        if self.session.config.lib_paths.is_empty() {
            return false;
        }
        let uses_it =
            checked.files.iter().find(|found| found.shown == file).is_some_and(|found| {
                found.file.uses.iter().any(|used| used.path.rest.is_empty() && names.resolve(used.path.first) == library.as_str())
            });
        if uses_it {
            return false;
        }
        self.with_use(file, library.as_str()).and_then(|kept| kept.checked.first().map(|(checked, _)| checked.replaces(library))).unwrap_or(false)
    }

    /// A primitive of `library`, as appendix A declares it.
    fn primitive_callable(library_of: PrimitiveLibrary, library: &str, name: &str) -> Option<Callable> {
        let found = primitive(library_of, name)?;
        let variadic_at = found.params.iter().position(|param| param.variadic);
        Some(Callable {
            kind: Kind::Function,
            library: Some(library.to_owned()),
            inputs: found
                .params
                .iter()
                .enumerate()
                .map(|(index, param)| Input {
                    name: param.name.to_owned(),
                    required: param.default.is_none() && !param.variadic,
                    variadic: param.variadic,
                    named_only: variadic_at.is_some_and(|at| index > at),
                    element: param.kind == ParamKind::Element,
                    literal: match param.kind {
                        ParamKind::Unit => Some(Literal::Unit),
                        ParamKind::Category => Some(Literal::Category),
                        ParamKind::Value | ParamKind::Element => None,
                    },
                })
                .collect(),
            outputs: found.outputs.unwrap_or(&[]).iter().map(|output| (*output).to_owned()).collect(),
            generics: found.variables.names.len(),
        })
    }
}

/// The primitive library that a call names, with its name and that of the primitive: `core` and `add` for `core.add`.
fn primitive_of<'s>(segments: &[&'s str]) -> Option<(PrimitiveLibrary, &'s str, &'s str)> {
    match segments {
        [library, name] => PrimitiveLibrary::from_name(library).map(|library_of| (library_of, *library, *name)),
        _ => None,
    }
}

impl Judge for SessionJudge<'_> {
    fn callable(&self, file: &str, call: &str) -> Lookup {
        let segments: Vec<&str> = call.split('.').collect();
        // `bytes`, added after M0, gives way to a library of its name (docs/cli.md, section 3, rule 1).
        if let Some((library_of, library, name)) = primitive_of(&segments)
            && (!library_of.gives_way() || !self.replaced(file, library_of))
        {
            return Self::primitive_callable(library_of, library, name).map_or_else(|| Lookup::Unknown(self.nearest(file, call)), Lookup::Found);
        }
        if let Some(found) = self.checked().and_then(|(checked, names)| find_in(checked, names, file, &segments)) {
            return Lookup::Found(found);
        }
        // A library that no file uses yet: the check finds it once the file uses it, as `node.add` will write.
        // `a.b.f`: a function of the library `a.b`, or a variant of a type of `a`.
        for used in (1..segments.len()).rev().take(2) {
            let library = segments.get(..used).unwrap_or_default().join(".");
            let kept = self.with_use(file, &library);
            if let Some(found) = kept.and_then(|kept| kept.checked.first().and_then(|(checked, names)| find_in(checked, names, file, &segments))) {
                return Lookup::Found(found);
            }
        }
        Lookup::Unknown(self.nearest(file, call))
    }

    fn resolved(&self, file: &str, call: &str) -> Option<Callable> {
        let segments: Vec<&str> = call.split('.').collect();
        let (checked, names) = self.checked()?;
        match primitive_of(&segments) {
            Some((library_of, library, name)) if !checked.replaces(library_of) => Self::primitive_callable(library_of, library, name),
            _ => find_in(checked, names, file, &segments),
        }
    }

    fn function_file(&self, file: &str, call: &str) -> Option<String> {
        let (checked, names) = self.checked()?;
        let segments: Vec<&str> = call.split('.').collect();
        let library = match segments.as_slice() {
            [_] => checked.files.iter().find(|candidate| candidate.shown == file).and_then(|found| checked.libraries.get(found.library as usize))?,
            // `lib.f`, `a.b.f` of a sub-library (spec 4).
            [prefix @ .., _] => {
                let named = prefix.join(".");
                library_named(checked, file, &named)?.1
            }
            [] => return None,
        };
        if !library.checked {
            return None;
        }
        let function = library.functions.get(&names.find(segments.last()?)?)?;
        let index = usize::try_from(function.file?).ok()?;
        checked.files.get(index).map(|found| found.shown.clone())
    }

    fn type_file(&self, file: &str, path: &str) -> Option<String> {
        let (checked, names) = self.checked()?;
        let segments: Vec<&str> = path.split('.').collect();
        // `Step`, `lib.Step`, `a.b.Step` of a sub-library (spec 4).
        let library = match segments.as_slice() {
            [_] => checked.files.iter().find(|candidate| candidate.shown == file).map(|found| found.library)?,
            [prefix @ .., _] => {
                let named = prefix.join(".");
                u32::try_from(library_named(checked, file, &named)?.0).ok()?
            }
            [] => return None,
        };
        if !checked.libraries.get(library as usize)?.checked {
            return None;
        }
        let name = names.find(segments.last()?)?;
        checked
            .files
            .iter()
            .find(|found| found.library == library && matches!(&found.file.decl, labcraft_graph::Decl::Type(declared) if declared.name == name))
            .map(|found| found.shown.clone())
    }

    fn places_of_member(&self, file: &str, member: &str) -> Result<BTreeMap<String, MemberPlaces>, Option<String>> {
        // The ids of the places are those of the texts that the check read: those of a batch are not all in the kept one.
        let as_on_disk = self.memory.iter().all(|(path, bytes)| bytes_now(self.session, path).ok().flatten().as_deref() == Some(bytes.as_slice()));
        let fresh = (!as_on_disk).then(|| self.check_with(self.memory));
        let (checked, names) = fresh.as_ref().map_or(self.kept, Kept::from).checked.ok_or(None)?;
        members::places(checked, names, file, member)
    }

    fn imports_library(&self, file: &str, name: &str) -> bool {
        // A library is a folder, as the system names it: where names are compared without their case, `TOOLS/f.lcf`,
        // which does not exist yet, is of the library `tools`. A folder that does not exist holds no file.
        let root = &self.session.root;
        let Some(Ok(real)) = root.join(file).parent().map(|folder| self.session.ws.canonicalize(folder)) else { return false };
        let Ok(within) = real.strip_prefix(root) else { return false };
        let library = within.components().map(|part| part.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/");
        let Some((checked, names)) = self.checked() else { return false };
        let name = labcraft_types::normalize(name);
        checked
            .files
            .iter()
            .filter(|found| found.shown.rsplit_once('/').map_or("", |(folder, _)| folder) == library)
            .flat_map(|found| &found.file.uses)
            .any(|used| names.resolve(used.path.first) == name)
    }

    fn refused_types(&self, file: &str) -> BTreeSet<String> {
        let Some((checked, names)) = self.checked() else { return BTreeSet::new() };
        let library = checked.files.iter().find(|found| found.shown == file).and_then(|found| checked.libraries.get(found.library as usize));
        library.map(|library| library.refused_types(names)).unwrap_or_default()
    }

    fn shipped_library(&self, file: &str) -> Option<labcraft_edit::OwnLibrary> {
        let (checked, names) = self.checked().filter(|_| crate::linked::is_read_only_file(file))?;
        let found = checked.files.iter().find(|found| found.shown == file)?;
        let library = checked.libraries.get(found.library as usize)?;
        let declares = library.functions.keys().chain(library.types.keys()).map(|name| names.resolve(*name).to_owned()).collect();
        Some(labcraft_edit::OwnLibrary { name: library.name.clone(), declares })
    }

    fn library_of_path(&self, file: &str, path: &str, of_a_value: bool) -> Option<String> {
        // The prefixes of the path, the longest first, the whole path left out: `a.b`, then `a`, for `a.b.T.V`. The first
        // that names a library is the library; for the first name of a value, only when the rest of the path is found
        // there.
        let mut prefix = path;
        while let Some((shorter, _)) = prefix.rsplit_once('.') {
            if let Some(holding) = self.library_holds(file, shorter, path, of_a_value) {
                return holding.then(|| shorter.to_owned());
            }
            prefix = shorter;
        }
        None
    }

    fn own_name(&self, file: &str, path: &str) -> Option<String> {
        let (checked, names) = self.checked()?;
        let own = checked.files.iter().find(|found| found.shown == file)?.library as usize;
        // The prefixes, the longest first, as `library_of_path` takes them.
        let mut prefix = path;
        while let Some((shorter, _)) = prefix.rsplit_once('.') {
            if library_named(checked, file, shorter).is_some_and(|(index, _)| index == own) && holds(checked, names, file, shorter, path) {
                return path.get(shorter.len() + 1..).map(str::to_owned);
            }
            prefix = shorter;
        }
        None
    }

    fn errors(&self, file: &str, text: &str) -> Vec<Diagnostic> {
        let mut files = self.memory.clone();
        files.insert(self.session.root.join(file), text.as_bytes().to_vec());
        // The kept check says it when every text in memory is the one on the disk: the text before a command.
        let report =
            if self.keeps(file, &files) { self.kept.report.diagnostics().to_vec() } else { self.check_with(&files).report.diagnostics().to_vec() };
        report.into_iter().filter(|diagnostic| diagnostic.severity() == Severity::Error && diagnostic.file == file).collect()
    }

    fn array_of_function(&self, file: &str, text: &str, bracket: labcraft_graph::Id) -> bool {
        let found = |checked: &Checked, _: &Interner, index: usize| checked.files.get(index).map(|found| found.resolved.of(bracket));
        matches!(self.with_typed(file, text, found).flatten(), Some(Meaning::ArrayOfFunction { .. }))
    }

    fn notches_in_a_cycle(&self, file: &str, text: &str) -> HashSet<labcraft_graph::Id> {
        let found = |checked: &Checked, _: &Interner, index: usize| checked.files.get(index).map(|found| found.resolved.notches_in_a_cycle().clone());
        self.with_typed(file, text, found).flatten().unwrap_or_default()
    }

    fn bottom_errors(&self, file: &str, text: &str) -> HashSet<labcraft_graph::Id> {
        let found = |checked: &Checked, _: &Interner, index: usize| checked.files.get(index).map(|found| found.resolved.bottom_errors().clone());
        self.with_typed(file, text, found).flatten().unwrap_or_default()
    }

    fn template(&self, literal: &str) -> Result<Vec<String>, String> {
        labcraft_check::template_read(&labcraft_check::read_escapes(literal))
    }

    fn places(&self, file: &str, text: &str) -> Vec<labcraft_edit::Place> {
        let Some(drawing) = self.drawing(file, text) else { return Vec::new() };
        drawing
            .placed
            .iter()
            .enumerate()
            .filter_map(|(at, placed)| {
                let (x, y) = drawing.in_frame(at)?;
                // In units, as `layout` writes them: hundredths rounded to the nearest unit.
                let unit = |hundredths: i64| (hundredths + 50).div_euclid(100);
                let corner = placed.corner();
                let absolute = Point { x: unit(corner.0), y: unit(corner.1) };
                Some(labcraft_edit::Place { line: placed.line, name: placed.name.clone(), at: Point { x: unit(x), y: unit(y) }, absolute })
            })
            .collect()
    }

    fn frames(&self, file: &str, text: &str) -> Vec<labcraft_edit::FrameDrawn> {
        let Some(drawing) = self.drawing(file, text) else { return Vec::new() };
        // In units, rounded up: a size of fewer would be under what the frame holds.
        let unit = |hundredths: i64| (hundredths + 99).div_euclid(100);
        let size = |(width, height): (i64, i64)| Point { x: unit(width), y: unit(height) };
        let mut found = Vec::new();
        if let Some(least) = drawing.bodies.first().and_then(|body| body.least) {
            found.push(labcraft_edit::FrameDrawn { structure: None, line: 0, least: size(least), short: Point { x: 0, y: 0 } });
        }
        for (at, placed) in drawing.placed.iter().enumerate().filter(|(_, placed)| !placed.holds.is_empty() && !placed.name.is_empty()) {
            found.push(labcraft_edit::FrameDrawn {
                structure: Some(placed.name.clone()),
                line: placed.line,
                least: size(placed.least),
                short: size(labcraft_diagram::short_of(&drawing, at)),
            });
        }
        found
    }

    fn value_type(&self, file: &str, text: &str, line: u32, name: &str) -> labcraft_edit::ValueType {
        self.with_typed(file, text, |checked, names, index| value_type::of(checked, names, index, line, name)).unwrap_or_default()
    }

    fn fields_of(&self, file: &str, text: &str, line: u32, name: &str) -> Option<labcraft_edit::FieldList> {
        self.with_typed(file, text, |checked, names, index| value_type::fields(checked, names, index, line, name)).flatten()
    }

    fn wires(&self, file: &str, text: &str) -> Vec<labcraft_edit::WireDrawn> {
        let Some(drawing) = self.drawing(file, text) else { return Vec::new() };
        let mut found = Vec::new();
        for wire in drawing.groups.iter().filter_map(|group| group.wire.as_ref()) {
            let Some(body) = drawing.bodies.get(wire.body) else { continue };
            let (ox, oy) = body.origin;
            for ((_, path), entry) in wire.readers.iter().zip(&wire.entries) {
                let Some(name) = entry else { continue };
                let path = path.iter().map(|&(x, y)| (x - ox, y - oy)).collect();
                found.push(labcraft_edit::WireDrawn { name: name.clone(), value: wire.value.clone(), body: wire.body, path });
            }
        }
        found
    }

    fn open_wires(&self, file: &str, text: &str) -> Vec<labcraft_edit::OpenDrawn> {
        let Some(drawing) = self.drawing(file, text) else { return Vec::new() };
        drawing
            .groups
            .iter()
            .filter_map(|group| group.wire.as_ref())
            .filter_map(|wire| {
                let open = wire.open.as_ref()?;
                Some(labcraft_edit::OpenDrawn { value: wire.value.clone(), body: wire.body, at: open.at, via: open.via.clone() })
            })
            .collect()
    }
}

/// What `call` names in the check, seen from `file`.
fn find_in(checked: &Checked, names: &Interner, file: &str, segments: &[&str]) -> Option<Callable> {
    let local = checked.files.iter().find(|candidate| candidate.shown == file).and_then(|found| checked.libraries.get(found.library as usize));
    let library_named = |name: &str| library_named(checked, file, name).map(|(_, library)| library);
    fn function_in<'l>(library: &'l DeclaredLibrary, names: &Interner, name: &str) -> Option<&'l DeclaredFunction> {
        names.find(name).and_then(|name| library.functions.get(&name))
    }
    match segments {
        [name] => local.and_then(|library| {
            function_in(library, names, name)
                .map(|function| function_of(function, names, None))
                .or_else(|| type_callable(checked, names, library, name, None, None))
        }),
        [first, second] => match library_named(first) {
            Some(library) => function_in(library, names, second)
                .map(|function| function_of(function, names, Some(first)))
                .or_else(|| type_callable(checked, names, library, second, None, Some(first))),
            None => local.and_then(|library| type_callable(checked, names, library, first, Some(second), None)),
        },
        // `a.b.f`: a function or a struct of the library `a.b`, or a variant of a type of `a`.
        [libraries @ .., type_name, name] => {
            let (holder, whole) = (libraries.join("."), format!("{}.{type_name}", libraries.join(".")));
            let of_the_whole = library_named(&whole).and_then(|library| {
                function_in(library, names, name)
                    .map(|function| function_of(function, names, Some(&whole)))
                    .or_else(|| type_callable(checked, names, library, name, None, Some(&whole)))
            });
            of_the_whole
                .or_else(|| library_named(&holder).and_then(|library| type_callable(checked, names, library, type_name, Some(name), Some(&holder))))
        }
        [] => None,
    }
}

impl SessionJudge<'_> {
    /// What `ask` says of the check of the project with `text` in place of `file`, the index of `file` in it given: once
    /// per text, whether every text in memory is the one on the disk (the kept check says it), else a check of them; the
    /// files are read again only for a new text. None when the check holds no such file.
    fn with_typed<R>(&self, file: &str, text: &str, ask: impl FnOnce(&Checked, &Interner, usize) -> R) -> Option<R> {
        let mut typed = self.typed.borrow_mut();
        let known =
            typed.as_ref().filter(|(known_file, known_text, _)| known_file == file && known_text == text).map(|(_, _, checked)| checked.clone());
        let checked = match known {
            Some(checked) => checked,
            None => {
                let mut files = self.memory.clone();
                files.insert(self.session.root.join(file), text.as_bytes().to_vec());
                let checked = (!self.keeps(file, &files)).then(|| Arc::new(self.check_with(&files)));
                *typed = Some((file.to_owned(), text.to_owned(), checked.clone()));
                checked
            }
        };
        drop(typed);
        let (checked, names) = checked.as_deref().map_or(self.kept, Kept::from).checked?;
        let index = checked.files.iter().position(|found| found.shown == file)?;
        Some(ask(checked, names, index))
    }

    /// The drawing of the function of `file` with `text` in place of the file, in the view of the session: what the
    /// window would show (architecture 12.3). None when it does not draw.
    /// The last ones are kept: a command asks several questions of one text, and so does the next one of a batch.
    fn drawing(&self, file: &str, text: &str) -> Option<Arc<labcraft_diagram::Drawing>> {
        let path = self.session.root.join(file);
        let same = |known: &&Pictured| {
            let others = self.memory.iter().filter(|(other, _)| **other != path);
            known.file == file && known.text == text && others.eq(&known.others)
        };
        let known = self.drawn.0.borrow().iter().find(same).map(|known| known.drawing.clone());
        if let Some(drawing) = known {
            return drawing;
        }
        let drawing = self.draw(file, text).map(Arc::new);
        let others = self.memory.iter().filter(|(other, _)| **other != path);
        let others = others.map(|(other, bytes)| (other.clone(), bytes.clone())).collect();
        let mut drawn = self.drawn.0.borrow_mut();
        if drawn.len() >= KEPT_DRAWINGS {
            drawn.pop_front();
        }
        drawn.push_back(Pictured { file: file.to_owned(), text: text.to_owned(), others, drawing: drawing.clone() });
        drawing
    }

    fn draw(&self, file: &str, text: &str) -> Option<labcraft_diagram::Drawing> {
        #[cfg(test)]
        DRAWN.set(DRAWN.get() + 1);
        let session = self.session;
        let mut files = self.memory.clone();
        files.insert(session.root.join(file), text.as_bytes().to_vec());
        let fresh = (!self.keeps(file, &files)).then(|| self.check_with(&files));
        let (checked, names) = fresh.as_ref().map_or(self.kept, Kept::from).checked?;
        let index = checked.files.iter().position(|found| found.shown == file)?;
        let (state, style) = session.view.state_of(file);
        let work = || style::scope(&style, || labcraft_diagram::draw(checked, index, names, &state, &DiagramLimits::default()));
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)) {
            Ok(Drawn::Drawing(drawing)) => Some(drawing),
            _ => None,
        }
    }

    /// A check of the root with these texts in place of those on the disk.
    fn check_with(&self, files: &BTreeMap<PathBuf, Vec<u8>>) -> FoldersChecked {
        check_root_with(self.session, files)
    }

    /// A check of the root where `file` also uses `library`, when the file reads and the library is not used yet.
    fn with_use(&self, file: &str, library: &str) -> Option<FoldersChecked> {
        if !library.split('.').all(labcraft_format::is_name)
            || self.checked().is_some_and(|(checked, _)| checked.libraries.iter().any(|found| found.seen && found.called == library))
        {
            return None;
        }
        let session = self.session;
        let path = session.root.join(file);
        let text = match self.memory.get(&path) {
            Some(bytes) => String::from_utf8(bytes.clone()).ok()?,
            None => String::from_utf8(bytes_now(session, &path).ok()??).ok()?,
        };
        // After the header line: a `use` line reads there, whatever follows.
        let (header, rest) = text.split_once('\n')?;
        let mut files = self.memory.clone();
        files.insert(path, format!("{header}\n\nuse {library}\n{rest}").into_bytes());
        Some(self.check_with(&files))
    }

    /// The name nearest to `call` of what `file` can call: not what another library keeps for itself (spec 4.4).
    fn nearest(&self, file: &str, call: &str) -> Vec<String> {
        let checked = self.checked().map(|(checked, _)| checked);
        let mut known: Vec<String> = PRIMITIVES
            .iter()
            .filter(|found| !checked.is_some_and(|checked| checked.replaces(found.library)))
            .map(|found| format!("{}.{}", found.library.as_str(), found.name))
            .collect();
        if let Some((checked, names)) = self.checked() {
            let own = checked.files.iter().find(|candidate| candidate.shown == file).and_then(|found| checked.libraries.get(found.library as usize));
            let own = own.map(|library| library.id);
            for library in checked.libraries.iter().filter(|library| library.seen) {
                for name in library.functions.keys().chain(library.types.keys()).filter(|name| !library.hides(**name, own)) {
                    let name = names.resolve(*name);
                    known.push(if library.called.is_empty() { name.to_owned() } else { format!("{}.{name}", library.called) });
                }
            }
        }
        let known: Vec<&str> = known.iter().map(String::as_str).collect();
        labcraft_runtime::simulation::nearest(call, &known).into_iter().map(str::to_owned).collect()
    }
}

/// A check of the root with these texts in place of those on the disk.
fn check_root_with(session: &Session, files: &BTreeMap<PathBuf, Vec<u8>>) -> FoldersChecked {
    check_root_over(session, &Overlay::new(&*session.ws, files, HashSet::new()), &session.config.limits)
}

fn check_root_over(session: &Session, ws: &dyn Workspace, limits: &labcraft_types::Limits) -> FoldersChecked {
    let config = &session.config;
    check_of(ws, &config.shipped, &session.root, &session.root, &config.lib_paths, limits)
}

/// A check of the root as it would be once these changes are made, over a workspace that may show a folder under another name.
fn check_root_after(session: &Session, inner: &dyn Workspace, changes: &[Change], limits: &labcraft_types::Limits) -> FoldersChecked {
    let gone = changes.iter().filter(|change| change.after.is_none()).map(|change| change.path.as_path()).collect();
    let files = changes.iter().filter_map(|change| Some((change.path.clone(), change.after.as_ref()?.to_vec()))).collect();
    check_root_over(session, &Overlay::new(inner, &files, gone), limits)
}

/// What the check of the root says of a file to the commands of another (its `use`, its declaration, its panel), as
/// canonical text: the file without the body of its function, its `layout`, its `terminals` and its outline, which no
/// command asks of the check for another file. A text that does not read is its own interface.
fn interface(bytes: &[u8], limits: &labcraft_types::Limits) -> Vec<u8> {
    let mut names = Interner::new();
    let Some(mut file) = labcraft_format::read(bytes, &mut names, limits).file else { return bytes.to_vec() };
    if let labcraft_graph::Decl::Function(function) = &mut file.decl {
        function.body = labcraft_graph::Body::default();
    }
    file.layout = None;
    file.terminals = None;
    file.outline = None;
    labcraft_format::write(&file, &names, limits).map_or_else(|_| bytes.to_vec(), String::into_bytes)
}

/// The interfaces of a file of a batch (`interface`): of its bytes before, and of the text now, with that text.
type Interfaces = (Vec<u8>, String, Vec<u8>);

/// The interfaces that the batch changed in the files besides the file of a command, and the check of the root made
/// with the texts of those files, every other file as on the disk.
type Judged = (BTreeMap<PathBuf, Vec<u8>>, Arc<FoldersChecked>);

/// The texts of a command or a batch, as they go: the bytes before it, and the text now.
#[derive(Default)]
struct Texts {
    /// By path: its name as shown, the bytes before, the text now.
    files: BTreeMap<PathBuf, (String, Vec<u8>, String)>,
    /// By path, of a file that the batch changed: its interfaces, the one now worked out again only when its text changes.
    interfaces: BTreeMap<PathBuf, Interfaces>,
    /// The last check of the root with the texts of the batch: a later command of the batch takes it while the other
    /// files keep those interfaces (issue #562).
    judged: Option<Judged>,
    /// The last drawings that the commands asked for.
    drawn: Drawings,
    /// The elements of panels renamed, in their order.
    renamed: Vec<crate::history::ElementRenamed>,
}

impl Texts {
    fn memory(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        self.files.iter().map(|(path, (_, _, text))| (path.clone(), text.as_bytes().to_vec())).collect()
    }

    /// The interfaces that the commands of a batch before this one changed in the files other than `target`, by path.
    /// The bytes before are those of the disk, which a batch writes only at its end.
    fn changed_besides(&mut self, target: &Path, limits: &labcraft_types::Limits) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut changed = BTreeMap::new();
        for (path, (_, before, now)) in &self.files {
            if path == target || before.as_slice() == now.as_bytes() {
                continue;
            }
            let (was, seen, is) = self.interfaces.entry(path.clone()).or_insert_with(|| (interface(before, limits), String::new(), Vec::new()));
            if seen != now {
                *is = interface(now.as_bytes(), limits);
                seen.clone_from(now);
            }
            if was != is {
                changed.insert(path.clone(), is.clone());
            }
        }
        changed
    }

    /// The check of the root that a command on `target` asks the program of: the kept one, of the disk, while the batch
    /// changed no interface of another file, so that a command on a file whose callees did not change is not slower
    /// (a `node.move` in another file changes none); else one with the texts of the batch of the files whose interface
    /// changed, made once while those interfaces stay (commands.md 9.1, "applied in order"). Every other file is in it as
    /// on the disk, `target` too, as in the kept check: what an earlier command wrote in it (a `use`) the commands find
    /// through `memory` (`with_use`, `errors`).
    fn judged(&mut self, session: &Session, target: &Path) -> Option<Arc<FoldersChecked>> {
        let changed = self.changed_besides(target, &session.config.limits);
        if changed.is_empty() {
            return None;
        }
        if let Some((known, checked)) = &self.judged
            && *known == changed
        {
            return Some(checked.clone());
        }
        let texts = self
            .files
            .iter()
            .filter(|(path, _)| changed.contains_key(*path))
            .map(|(path, (_, _, now))| (path.clone(), now.as_bytes().to_vec()))
            .collect();
        let checked = Arc::new(check_root_with(session, &texts));
        self.judged = Some((changed, checked.clone()));
        Some(checked)
    }
}

/// `view.select`: each name of the selection names what the function of the window has, in its `file`, as an editing
/// command names it (commands.md 9.2; decision of the owner, 2026-11-16). Gives back the wires as the drawing names them.
pub(crate) fn selectable(
    session: &mut Session,
    file: Option<&str>,
    nodes: &[String],
    wires: &[WireName],
    terminals: &[String],
    elements: &[String],
) -> Result<Vec<WireName>, CommandError> {
    let named = labcraft_edit::Named { nodes, wires, terminals, elements };
    if nodes.is_empty() && wires.is_empty() && terminals.is_empty() && elements.is_empty() {
        return Ok(Vec::new());
    }
    let Some(file) = file else {
        return Err(CommandError::of("params.invalid", "function", "the function shown has no file, so nothing of it can be selected"));
    };
    reading(session, file, |files, shown, judge, limits| labcraft_edit::selectable(files, shown, &named, judge, limits))
}

/// The names of a selection that the function of `file` still has, for a selection given back (`view.back`): the others leave
/// it. A file that does not read keeps its last drawing, and the selection whole.
pub(crate) fn still_selectable(session: &mut Session, file: &str, selection: &mut crate::view::Selection) {
    if selection.is_empty() {
        return;
    }
    let crate::view::Selection { nodes, wires, terminals, elements, .. } = &*selection;
    let named = labcraft_edit::Named { nodes, wires, terminals, elements };
    let kept = reading(session, file, |files, shown, judge, limits| labcraft_edit::still_selectable(files, shown, &named, judge, limits));
    if let Ok(labcraft_edit::Kept { nodes, wires, terminals, elements }) = kept {
        *selection = crate::view::Selection { function: std::mem::take(&mut selection.function), nodes, wires, terminals, elements };
    }
}

/// What reads the file `file` with the judge of the check that has it, writing nothing: `view.select`, `fragment.copy` and the
/// labels that a batch gives first. A file of the project, or of a library that the window shows read only. `read`
/// takes the file as `edit` reads it, its name as shown, the judge and the limits.
fn reading<T>(
    session: &mut Session,
    file: &str,
    read: impl FnOnce(&Files, &str, &SessionJudge, &labcraft_types::Limits) -> Result<T, EditError>,
) -> Result<T, CommandError> {
    let loaded;
    let (shown, text, kept) = if crate::linked::is_read_only_file(file) {
        let place = crate::linked::reading::judge(session, file, "file", Wanted::File)?;
        let (bytes, shown) = bytes_of(session, &place, "file")?;
        let holds_it = |loaded: &std::sync::Arc<Loaded>| loaded.functions.iter().any(|function| function.shown == file);
        loaded = crate::view::read_only_of(session, file).filter(holds_it).ok_or_else(|| no_function_file(&shown))?;
        (shown.clone(), text_of(bytes, "file", &shown)?, Kept::from(&*loaded))
    } else {
        let target = target(session, file)?;
        let text = read_text(session, &target)?;
        let root = session.root.clone();
        session.checked(&root)?;
        let kept = session.kept_root().ok_or_else(|| CommandError::internal("the check of the root is not kept"))?;
        (target.shown, text, Kept::from(&kept.checked))
    };
    let session = &*session;
    let memory = BTreeMap::new();
    let judge =
        SessionJudge { session, kept, memory: &memory, typed: Default::default(), drawn: Default::default(), with_use_known: Default::default() };
    let mut files = Files::new();
    files.insert(&shown, &text);
    read(&files, &shown, &judge, &session.config.limits).map_err(command_error)
}

/// `fragment.copy`: the nodes as the text of a function `clipboard` (commands.md 6.7). It writes nothing, and is not a
/// step of history.
pub(crate) fn copy(session: &mut Session, params: &Params) -> Result<Value, CommandError> {
    let nodes = texts(params, "nodes")?.unwrap_or_default();
    let copied = reading(session, params.text("file")?, |files, shown, judge, limits| labcraft_edit::copy(files, shown, &nodes, judge, limits))?;
    Ok(json!({ "text": copied }))
}

/// One editing command on the texts in memory: what it named and renamed.
fn apply_one(session: &mut Session, id: &str, params: &Params, texts: &mut Texts) -> Result<labcraft_edit::Edited, CommandError> {
    let (op, target) = op_of(session, id, params)?;
    if !texts.files.contains_key(&target.path) {
        let text = read_text(session, &target)?;
        texts.files.insert(target.path.clone(), (target.shown.clone(), text.as_bytes().to_vec(), text));
    }
    // A rename of an input also updates the calls of the other files of the project (commands.md 6.7), and that of a member
    // of a type, its uses.
    let others = match &op {
        Op::SignatureRename { terminal: Terminal::Input(_), .. } => programs_besides(session, texts, &["lcf"], &|_, text| text.contains('('))?,
        // A type that does not read holds no use of a member.
        Op::TypeRenameMember { member, .. } => {
            let uses = |shown: &str, text: &str| shown.ends_with(".lcf") && labcraft_edit::writes_name(text, member);
            programs_besides(session, texts, &["lcf", "lct"], &uses)?
        }
        _ => Vec::new(),
    };
    let root = session.root.clone();
    let memory = texts.memory();
    // The check of the root, kept; then read through the session, which the judge borrows as a whole.
    session.checked(&root)?;
    let judged = texts.judged(session, &target.path);
    let edited = {
        let root = session.kept_root().ok_or_else(|| CommandError::internal("the check of the root is not kept"))?;
        let checked = judged.as_deref().unwrap_or(&root.checked);
        let judge = SessionJudge {
            session,
            kept: checked.into(),
            memory: &memory,
            typed: Default::default(),
            drawn: texts.drawn.clone(),
            with_use_known: Default::default(),
        };
        let mut files = Files::new();
        for (shown, _, text) in texts.files.values() {
            files.insert(shown, text);
        }
        for other in &others {
            files.insert(&other.shown, &other.text);
        }
        labcraft_edit::apply(&files, &op, &judge, &session.config.limits).map_err(command_error)?
    };
    for (shown, text) in &edited.texts {
        if let Some((_, (_, _, now))) = texts.files.iter_mut().find(|(_, (name, _, _))| name == shown) {
            *now = text.clone();
        } else if let Some(other) = others.iter().find(|other| other.shown == *shown) {
            texts.files.insert(other.path.clone(), (other.shown.clone(), other.bytes.clone(), text.clone()));
        }
    }
    // An input or an output and the element that shows it have one name (spec 10, rule 1).
    if let Op::PanelRename { element: from, name, .. } | Op::SignatureRename { terminal: Terminal::Input(from) | Terminal::Output(from), name, .. } =
        &op
    {
        texts.renamed.push(crate::history::ElementRenamed { file: target.shown.clone(), from: from.clone(), to: name.clone() });
    }
    Ok(edited)
}

/// The `.lcf` files of the project that the command has not read yet: their path, their name as shown, their bytes and
/// their text. One that is not UTF-8 does not parse, and stops a command that changes other files (`file.unparsed`) when it
/// `may_use` what the command renames, from its name as shown and what reads of its text.
fn programs_besides(session: &Session, texts: &Texts, extensions: &[&str], may_use: &dyn Fn(&str, &str) -> bool) -> Result<Vec<Other>, CommandError> {
    let root = session.root.clone();
    let walked = crate::walk::walk(&*session.ws, std::slice::from_ref(&root), Some(&root), &session.config.limits);
    let mut found = Vec::new();
    for file in walked.files {
        let kept = file.path.extension().and_then(|extension| extension.to_str()).is_some_and(|extension| extensions.contains(&extension));
        if texts.files.contains_key(&file.path) || !kept {
            continue;
        }
        // Not `bytes_now(..)?` alone: its message names no file, and here the user did not name this one.
        let read = bytes_now(session, &file.path).map_err(|error| match error.code {
            "file.too_large" => CommandError::new(
                "file.too_large",
                format!("`{}` is over the limit of `--max-file-size`, so the uses of the name in it cannot be updated", file.shown),
            ),
            _ => error,
        })?;
        let Some(bytes) = read else { continue };
        let Ok(text) = String::from_utf8(bytes.clone()) else {
            if may_use(&file.shown, &String::from_utf8_lossy(&bytes)) {
                return Err(CommandError::of("file.unparsed", "file", format!("`{}` does not parse: it is not UTF-8", file.shown)));
            }
            continue;
        };
        found.push(Other { path: file.path, shown: file.shown, bytes, text });
    }
    Ok(found)
}

/// A file of the project that a command may change besides the one it names: a caller that a rename updates.
struct Other {
    path: PathBuf,
    shown: String,
    bytes: Vec<u8>,
    text: String,
}

/// Why a new file is refused when `shown` is there: `path.exists`.
fn exists_already(shown: &str) -> String {
    format!("`{shown}` exists already: open it, or choose another name")
}

/// `function.create` (commands.md 6.7): a new `.lcf` holding `fn name() -> () {}`, named after its file (R-22), one
/// step of history. An existing file is `path.exists`; a name of a library that a file of its library imports is
/// `name.taken` (R-1).
pub(crate) fn create_function(session: &mut Session, author: &Author, command: &Command, params: &Params) -> Result<Value, CommandError> {
    judge_revisions(session, params)?;
    let (path, shown, exists) = paths::in_project(&*session.ws, &session.root, params.text("path")?, "path", Wanted::File)?;
    if !path.extension().is_some_and(|extension| extension == "lcf") {
        return Err(CommandError::of("path.invalid", "path", format!("`{shown}` is not a `.lcf`: a function is written in a `.lcf` named after it")));
    }
    if exists {
        return Err(CommandError::of("path.exists", "path", exists_already(&shown)));
    }
    crate::files::refuse_case_twin(session, &path, &shown, "path", None)?;
    let name = path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
    let text = labcraft_edit::new_function(&name, params.str("doc"), &session.config.limits).map_err(command_error)?;
    let root = session.root.clone();
    session.checked(&root)?;
    let imported = {
        let kept = session.kept_root().ok_or_else(|| CommandError::internal("the check of the root is not kept"))?;
        let memory = BTreeMap::new();
        SessionJudge {
            session,
            kept: (&kept.checked).into(),
            memory: &memory,
            typed: Default::default(),
            drawn: Default::default(),
            with_use_known: Default::default(),
        }
        .imports_library(&shown, &name)
    };
    if imported {
        return Err(command_error(labcraft_edit::imported_name(&name, "path")));
    }
    if text.len() as u64 > session.config.limits.max_file_size {
        return Err(CommandError::of("file.too_large", "doc", "the new function would be over the limit of `--max-file-size`"));
    }
    let before = session.root_check_document()?;
    let changes = vec![Change { path, shown, before: None, after: Some(Arc::from(text.into_bytes())) }];
    write_changes(session, &changes, false)?;
    let step = record(session, author, command.label.to_owned(), changes.clone());
    let mut extra = Map::new();
    extra.insert("names".to_owned(), json!({ "function": name }));
    extra.insert("renamed".to_owned(), json!([]));
    result(session, step, &changes, false, &before, extra)
}

/// Why `type.create` would refuse the new type of `path` for its name alone, `files` the types of the project: for a window that
/// asks for the name before the definition. The command judges it again, on the files as they are then.
pub fn new_type_refused<'a>(path: &str, files: impl IntoIterator<Item = &'a str>) -> Option<String> {
    let split = |path: &'a str| path.rsplit_once('/').unwrap_or(("", path));
    let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
    let key = labcraft_check::case_key(name);
    let mut twin = None;
    for file in files {
        if file == path {
            return Some(exists_already(path));
        }
        let (its_folder, its_name) = split(file);
        if its_folder == folder && labcraft_check::case_key(its_name) == key {
            twin = Some(crate::files::case_twin(path, its_name));
        }
    }
    let stem = name.strip_suffix(".lct").unwrap_or(name);
    twin.or_else(|| labcraft_edit::new_type(stem, "bool", None, &labcraft_types::Limits::default()).err().map(|error| error.message))
}

/// `type.create` (commands.md 6.7): a new `.lct` holding `type Name = definition`, named after its file (R-22), one step
/// of history. An existing file is `path.exists`.
pub(crate) fn create_type(session: &mut Session, author: &Author, command: &Command, params: &Params) -> Result<Value, CommandError> {
    judge_revisions(session, params)?;
    let (path, shown, exists) = paths::in_project(&*session.ws, &session.root, params.text("path")?, "path", Wanted::File)?;
    if !path.extension().is_some_and(|extension| extension == "lct") {
        return Err(CommandError::of("path.invalid", "path", format!("`{shown}` is not a `.lct`: a type is written in a `.lct` named after it")));
    }
    if exists {
        return Err(CommandError::of("path.exists", "path", exists_already(&shown)));
    }
    crate::files::refuse_case_twin(session, &path, &shown, "path", None)?;
    let name = path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
    let text = labcraft_edit::new_type(&name, params.text("definition")?, params.str("doc"), &session.config.limits).map_err(command_error)?;
    let root = session.root.clone();
    session.checked(&root)?;
    let text = {
        let kept = session.kept_root().ok_or_else(|| CommandError::internal("the check of the root is not kept"))?;
        // The judge reads the new file, which the disk does not have yet.
        let memory = BTreeMap::from([(path.clone(), text.clone().into_bytes())]);
        let judge = SessionJudge {
            session,
            kept: (&kept.checked).into(),
            memory: &memory,
            typed: Default::default(),
            drawn: Default::default(),
            with_use_known: Default::default(),
        };
        labcraft_edit::import_definition(&shown, &text, &judge, &session.config.limits).map_err(command_error)?
    };
    if text.len() as u64 > session.config.limits.max_file_size {
        return Err(CommandError::of("file.too_large", "definition", "the new type would be over the limit of `--max-file-size`"));
    }
    let before = session.root_check_document()?;
    let changes = vec![Change { path, shown, before: None, after: Some(Arc::from(text.into_bytes())) }];
    write_changes(session, &changes, false)?;
    let step = record(session, author, command.label.to_owned(), changes.clone());
    let mut extra = Map::new();
    extra.insert("names".to_owned(), json!({ "type": name }));
    extra.insert("renamed".to_owned(), json!([]));
    result(session, step, &changes, false, &before, extra)
}

/// `function.extract` (commands.md 9.8): the nodes of `file` moved into a new function `name`, in a new `.lcf` of its
/// folder, and a call in their place, one step over both files; undo removes the new file.
pub(crate) fn extract_function(session: &mut Session, author: &Author, command: &Command, params: &Params) -> Result<Value, CommandError> {
    judge_revisions(session, params)?;
    let target = target(session, params.text("file")?)?;
    let name = params.text("name")?.to_owned();
    let nodes = texts(params, "nodes")?.unwrap_or_default();
    let wanted = match target.shown.rsplit_once('/') {
        Some((folder, _)) => format!("{folder}/{name}.lcf"),
        None => format!("{name}.lcf"),
    };
    let text = read_text(session, &target)?;
    let mut texts = Texts::default();
    texts.files.insert(target.path.clone(), (target.shown.clone(), text.as_bytes().to_vec(), text.clone()));
    let root = session.root.clone();
    let memory = texts.memory();
    session.checked(&root)?;
    let edited = {
        let kept = session.kept_root().ok_or_else(|| CommandError::internal("the check of the root is not kept"))?;
        let judge = SessionJudge {
            session,
            kept: (&kept.checked).into(),
            memory: &memory,
            typed: Default::default(),
            drawn: Default::default(),
            with_use_known: Default::default(),
        };
        let mut files = Files::new();
        files.insert(&target.shown, &text);
        labcraft_edit::extract(&files, &target.shown, &nodes, &name, &wanted, &judge, &session.config.limits).map_err(command_error)?
    };
    let (new_path, new_shown, exists) = paths::in_project(&*session.ws, &session.root, &wanted, "name", Wanted::File)?;
    if exists {
        return Err(CommandError::of("path.exists", "name", format!("`{new_shown}` exists already: choose another name")));
    }
    crate::files::refuse_case_twin(session, &new_path, &new_shown, "name", None)?;
    let (names, renamed) = names_json(&edited);
    let mut extra = Map::new();
    extra.insert("names".to_owned(), names);
    extra.insert("renamed".to_owned(), renamed);
    let before = session.root_check_document()?;
    let mut changes = Vec::new();
    if let Some(made) = edited.texts.get(&wanted) {
        changes.push(Change { path: new_path, shown: new_shown, before: None, after: Some(Arc::from(made.as_bytes())) });
    }
    if let Some(now) = edited.texts.get(&target.shown) {
        let old = shared_bytes(session, &target.path, text.as_bytes().to_vec());
        changes.push(Change { path: target.path.clone(), shown: target.shown.clone(), before: Some(old), after: Some(Arc::from(now.as_bytes())) });
    }
    write_changes(session, &changes, false)?;
    let step = record(session, author, command.label.to_owned(), changes.clone());
    result(session, step, &changes, false, &before, extra)
}

/// `function.rename` and `type.rename` (commands.md 6.7): the declaration and its file, and every use of it in the files
/// of the project, in one step of history (decision of the owner, 2026-11-15). The file is removed under its old name
/// and made under the new one, in the same folder, as `file.rename` does; `names.file` gives its path after the step.
pub(crate) fn rename_declaration(session: &mut Session, author: &Author, command: &Command, params: &Params) -> Result<Value, CommandError> {
    judge_revisions(session, params)?;
    let is_type = command.id == "type.rename";
    let (extension, word) = if is_type { ("lct", "type") } else { ("lcf", "function") };
    let (path, shown) = paths::existing_in_project(&*session.ws, &session.root, params.text("file")?, "file", Wanted::File)?;
    if !path.extension().is_some_and(|found| found == extension) {
        return Err(CommandError::of("path.invalid", "file", format!("`{shown}` is not a `.{extension}`: a {word} is written in a `.{extension}`")));
    }
    let name = params.text("name")?.to_owned();
    let new_path = path.with_file_name(format!("{name}.{extension}"));
    let new_shown = match shown.rsplit_once('/') {
        Some((folder, _)) => format!("{folder}/{name}.{extension}"),
        None => format!("{name}.{extension}"),
    };
    let text = read_text(session, &Target { path: path.clone(), shown: shown.clone() })?;
    let mut texts = Texts::default();
    texts.files.insert(path.clone(), (shown.clone(), text.as_bytes().to_vec(), text.clone()));
    let others = programs_besides(session, &texts, if is_type { &["lcf", "lct"] } else { &["lcf"] }, &|_, text| text.contains('('))?;
    let root = session.root.clone();
    let memory = texts.memory();
    session.checked(&root)?;
    let edited = {
        let kept = session.kept_root().ok_or_else(|| CommandError::internal("the check of the root is not kept"))?;
        let judge = SessionJudge {
            session,
            kept: (&kept.checked).into(),
            memory: &memory,
            typed: Default::default(),
            drawn: Default::default(),
            with_use_known: Default::default(),
        };
        let mut files = Files::new();
        files.insert(&shown, &text);
        for other in &others {
            files.insert(&other.shown, &other.text);
        }
        let renamed = if is_type { labcraft_edit::rename_type } else { labcraft_edit::rename_function };
        renamed(&files, &shown, &name, &judge, &session.config.limits).map_err(command_error)?
    };
    let (mut names, renamed) = names_json(&edited);
    if let Some(object) = names.as_object_mut() {
        object.insert("file".to_owned(), json!(if edited.texts.is_empty() { shown.clone() } else { new_shown.clone() }));
    }
    let mut extra = Map::new();
    extra.insert("names".to_owned(), names);
    extra.insert("renamed".to_owned(), renamed);
    let before = session.root_check_document()?;
    if edited.texts.is_empty() {
        return result(session, None, &[], false, &before, extra);
    }
    // The new file is free, but for the file itself when only its case changes (`Gain.lcf` to `gain.lcf`).
    let same_file = session.ws.canonicalize(&new_path).ok().is_some_and(|found| session.ws.canonicalize(&path).ok() == Some(found));
    if bytes_now(session, &new_path)?.is_some() && !same_file {
        return Err(CommandError::of("path.exists", "name", format!("`{new_shown}` exists already: choose another name")));
    }
    crate::files::refuse_case_twin(session, &new_path, &new_shown, "name", Some(&path))?;
    let mut changes = Vec::new();
    for (shown_now, now) in &edited.texts {
        if *shown_now == shown {
            let before = shared_bytes(session, &path, text.as_bytes().to_vec());
            changes.push(Change { path: path.clone(), shown: shown.clone(), before: Some(before), after: None });
            changes.push(Change { path: new_path.clone(), shown: new_shown.clone(), before: None, after: Some(Arc::from(now.as_bytes())) });
        } else if let Some(other) = others.iter().find(|other| other.shown == *shown_now) {
            let before = shared_bytes(session, &other.path, other.bytes.clone());
            changes.push(Change {
                path: other.path.clone(),
                shown: other.shown.clone(),
                before: Some(before),
                after: Some(Arc::from(now.as_bytes())),
            });
        }
    }
    let old_name = path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
    // The list `private` of its library follows it (commands.md 9.12).
    changes.extend(private::renamed(session, &shown, &name)?);
    write_changes(session, &changes, false)?;
    session.view.declaration_renamed(&shown, &name, &new_shown);
    let step = record(session, author, command.label.to_owned(), changes.clone());
    if let Some(number) = step {
        let renamed = crate::history::Renamed { from_file: shown.clone(), from_name: old_name, to_file: new_shown.clone(), to_name: name.clone() };
        session.history.mark_renamed(number, vec![renamed]);
    }
    result(session, step, &changes, false, &before, extra)
}

fn names_json(edited: &labcraft_edit::Edited) -> (Value, Value) {
    let mut names: Map<String, Value> = edited.names.iter().map(|(key, value)| ((*key).to_owned(), json!(value))).collect();
    names.extend(edited.lists.iter().map(|(key, value)| ((*key).to_owned(), json!(value))));
    names.extend(edited.points.iter().map(|(key, point)| ((*key).to_owned(), json!([point.x, point.y]))));
    let renamed: Vec<Value> = edited.renamed.iter().map(|renamed| json!({ "file": renamed.file, "from": renamed.from, "to": renamed.to })).collect();
    (Value::Object(names), Value::Array(renamed))
}

/// The diagnostics of each file, by its name as shown.
fn by_file(document: &Value) -> BTreeMap<String, Vec<Value>> {
    let mut found: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for diagnostic in document.get("diagnostics").and_then(Value::as_array).into_iter().flatten() {
        let file = diagnostic.get("file").and_then(Value::as_str).unwrap_or_default().to_owned();
        found.entry(file).or_default().push(diagnostic.clone());
    }
    found
}

/// Writes what changed, records the step, checks the root, and gives the result of 9.3.
fn finish(
    session: &mut Session,
    author: &Author,
    label: String,
    texts: Texts,
    before: &Value,
    extra: Map<String, Value>,
) -> Result<Value, CommandError> {
    let mut changes = Vec::new();
    for (path, (shown, old, now)) in texts.files {
        if old == now.as_bytes() {
            continue;
        }
        let before = shared_bytes(session, &path, old);
        changes.push(Change { path, shown, before: Some(before), after: Some(Arc::from(now.into_bytes())) });
    }
    write_changes(session, &changes, false)?;
    let step = record(session, author, label, changes.clone());
    for renamed in &texts.renamed {
        session.view.element_renamed(&renamed.file, &renamed.from, &renamed.to);
    }
    if let Some(number) = step {
        session.history.mark_elements(number, texts.renamed);
    }
    result(session, step, &changes, false, before, extra)
}

/// The bytes of a file before a step: those of the last write of the session when they are the same, shared with the
/// history rather than copied (architecture 12.5).
pub(crate) fn shared_bytes(session: &Session, path: &Path, bytes: Vec<u8>) -> Arc<[u8]> {
    session.known.shared(path, &bytes).unwrap_or_else(|| Arc::from(bytes))
}

/// A step of history for what a command wrote, unless it wrote nothing or the session keeps no history. Its number.
pub(crate) fn record(session: &mut Session, author: &Author, label: String, changes: Vec<Change>) -> Option<u64> {
    if changes.is_empty() {
        return None;
    }
    record_step(session, author, label, changes)
}

/// [`record`] for a step that may change a folder alone.
fn record_step(session: &mut Session, author: &Author, label: String, changes: Vec<Change>) -> Option<u64> {
    if !session.keeps_history {
        return None;
    }
    let time = session.config.clock.utc_ns();
    Some(session.history.record(author.clone(), label, time, changes))
}

/// The session wrote a change, or undid it: the bytes of its last write to the file, which tell an external write
/// (`external`), and the revision that its line of the journal gives.
pub(crate) fn note(session: &mut Session, change: &Change, backwards: bool) {
    let bytes = if backwards { &change.before } else { &change.after };
    session.known.wrote(&change.path, &change.shown, bytes.clone());
    session.wrote_now.push((change.shown.clone(), bytes.as_ref().map(|bytes| revision(bytes))));
}

/// Writes the bytes after each change, or before for undo; `None` removes the file. All of them or none: when the system refuses one,
/// those before it are given back.
pub(crate) fn write_changes(session: &mut Session, changes: &[Change], backwards: bool) -> Result<(), CommandError> {
    if changes.is_empty() {
        return Ok(());
    }
    session.forget();
    let ordered = in_order(changes, backwards);
    for (at, change) in ordered.iter().enumerate() {
        if let Err(error) = write_change(session, change, backwards) {
            return Err(give_back(session, ordered.iter().take(at).copied(), backwards, error));
        }
    }
    Ok(())
}

/// Takes back changes that were written, once the system refused one after them, which holds what it held. The error, with the files
/// that the system does not let go back.
fn give_back<'a>(session: &mut Session, written: impl IntoIterator<Item = &'a Change>, backwards: bool, error: CommandError) -> CommandError {
    let mut lost = Vec::new();
    for change in in_order(written, !backwards) {
        if write_change(session, change, !backwards).is_err() {
            lost.push(format!("`{}`", change.shown));
        }
    }
    if lost.is_empty() {
        return error;
    }
    CommandError { message: format!("{}; what these files held could not be given back: {}", error.message, lost.join(", ")), ..error }
}

/// The order in which changes are written.
fn in_order<'a>(changes: impl IntoIterator<Item = &'a Change>, backwards: bool) -> Vec<&'a Change> {
    // Removals last, so that a file that moves is always somewhere on the disk, whenever the process stops. But undoing `file.rename` of
    // `Gain.lcf` to `gain.lcf` removes `gain.lcf`, then writes `Gain.lcf`, which is one file where names are compared without their case.
    let bytes_of = |change: &Change| if backwards { change.before.is_some() } else { change.after.is_some() };
    let key = |change: &Change| labcraft_check::case_key(&change.path.to_string_lossy());
    let (written, removed): (Vec<&Change>, Vec<&Change>) = changes.into_iter().partition(|change| bytes_of(change));
    let kept: HashSet<String> = if removed.is_empty() { HashSet::new() } else { written.iter().map(|change| key(change)).collect() };
    let (first, last): (Vec<&Change>, Vec<&Change>) = removed.into_iter().partition(|change| kept.contains(&key(change)));
    first.into_iter().chain(written).chain(last).collect()
}

fn write_change(session: &mut Session, change: &Change, backwards: bool) -> Result<(), CommandError> {
    let unwritable = |error: io::Error| crate::files::unwritable("file", &change.shown, &error);
    match if backwards { &change.before } else { &change.after } {
        Some(bytes) => {
            if let Some(folder) = change.path.parent() {
                session.ws.create_folders(folder).map_err(unwritable)?;
            }
            session.ws.write(&change.path, bytes).map_err(unwritable)?;
        }
        None => session.ws.remove_file(&change.path).map_err(unwritable)?,
    }
    note(session, change, backwards);
    Ok(())
}

/// The result of 9.3 for the files of a step.
fn result(
    session: &mut Session,
    step: Option<u64>,
    changes: &[Change],
    backwards: bool,
    before: &Value,
    extra: Map<String, Value>,
) -> Result<Value, CommandError> {
    let document = session.root_check_document()?;
    let files: Vec<Value> = changes
        .iter()
        .map(|change| {
            let bytes = if backwards { &change.before } else { &change.after };
            json!({ "file": change.shown, "revision": bytes.as_ref().map(|bytes| revision(bytes)) })
        })
        .collect();
    let written: BTreeSet<&str> = changes.iter().map(|change| change.shown.as_str()).collect();
    let (old, new) = (by_file(before), by_file(&document));
    let mut diagnostics = Vec::new();
    for (file, list) in &new {
        if written.contains(file.as_str()) || old.get(file) != Some(list) {
            diagnostics.extend(list.iter().cloned());
        }
    }
    let truncated = diagnostics.len() > MAX_DIAGNOSTICS;
    diagnostics.truncate(MAX_DIAGNOSTICS);
    let summary = document.get("summary").cloned().unwrap_or(Value::Null);
    let mut out = Map::new();
    out.insert("step".to_owned(), json!(step));
    out.insert("files".to_owned(), Value::Array(files));
    out.extend(extra);
    out.insert("diagnostics".to_owned(), Value::Array(diagnostics));
    out.insert("summary".to_owned(), summary);
    out.insert("truncated".to_owned(), json!(truncated));
    Ok(Value::Object(out))
}

/// An editing command of 6.7.
pub(crate) fn edit(session: &mut Session, author: &Author, command: &Command, params: &Params) -> Result<Value, CommandError> {
    judge_revisions(session, params)?;
    let before = session.root_check_document()?;
    let mut texts = Texts::default();
    let edited = apply_one(session, command.id, params, &mut texts)?;
    let (names, renamed) = names_json(&edited);
    let mut extra = Map::new();
    extra.insert("names".to_owned(), names);
    extra.insert("renamed".to_owned(), renamed);
    let mut result = finish(session, author, command.label.to_owned(), texts, &before, extra)?;
    if command.id == "type.rename_member" {
        members::add_unresolved(session, params, &mut result);
    }
    Ok(result)
}

/// `commands.batch`: its commands on the texts in memory, written once at the end, one step (commands.md 6.7).
pub(crate) fn batch(session: &mut Session, author: &Author, params: &Params) -> Result<Value, CommandError> {
    let mut list = params.get("commands").and_then(Value::as_array).cloned().unwrap_or_default();
    if list.len() > MAX_BATCH {
        return Err(CommandError::of("params.invalid", "commands", format!("a batch holds at most {MAX_BATCH} commands")));
    }
    judge_revisions(session, params)?;
    let before = session.root_check_document()?;
    let mut texts = Texts::default();
    let mut early = label_first(session, &mut list, &mut texts);
    let mut results = Vec::with_capacity(list.len());
    let mut labels = Vec::new();
    // The members renamed, whose unresolved places are those of the texts once written.
    let mut members_renamed = Vec::new();
    // The node that each command named (`names.node`), for the `$i` of a later one.
    let mut named: Vec<Option<String>> = Vec::with_capacity(list.len());
    // The values that the last `wire.connect` folded into an output of the function, for the `wire.route` right after it.
    let mut folded: Option<Folded> = None;
    for (index, item) in list.iter().enumerate() {
        let at = |error: CommandError| CommandError { index: u32::try_from(index).ok(), ..error };
        let id = item
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(|| at(CommandError::of("params.invalid", "commands", "each command is `{ \"id\", \"params\" }`")))?;
        let command =
            registry::command(id).ok_or_else(|| at(CommandError::of("command.unknown", "commands", format!("no command has the id `{id}`"))))?;
        // The commands that edit, built or planned; a planned one is not enabled yet. The commands of files make steps too,
        // but write the disk at once: they are not commands of 6.7.
        let alone = ["commands.batch", "function.create", "function.extract", "function.rename", "type.create", "type.rename"];
        if !command.undoable || alone.contains(&id) || id.starts_with("file.") || id.starts_with("library.") {
            return Err(at(CommandError::of(
                "params.invalid",
                "commands",
                format!("`{id}` does not go in a batch: it takes the commands that edit (6.7)"),
            )));
        }
        if let Some(reason) = session.not_enabled(command) {
            return Err(at(CommandError::new("command.not_enabled", format!("`{id}` is not enabled: {reason}"))));
        }
        let mut given = item.get("params").cloned().unwrap_or(Value::Null);
        earlier_names(&mut given, &named, index).map_err(at)?;
        if id == "wire.route" {
            route_folded(&mut given, folded.as_ref());
        } else {
            folded = None;
        }
        if given.get("expected_revision").is_some() {
            return Err(at(CommandError::of(
                "params.unknown",
                "expected_revision",
                "the commands of a batch take no `expected_revision`: the batch does",
            )));
        }
        let judged = crate::params::judge(command, &given).map_err(at)?;
        let edited = apply_one(session, id, &judged, &mut texts).map_err(at)?;
        let (names, mut renamed) = names_json(&edited);
        // A node named earlier and renamed now (folded into an output, given a label) keeps its `$i`: the name it had
        // may be taken by another node later in the batch. What a paste renames is of its fragment, not a node already
        // there.
        for earlier in named.iter_mut().flatten().filter(|_| id != "fragment.paste") {
            // In their order: a node given a label then folded is renamed twice by one command.
            for change in &edited.renamed {
                if change.from == *earlier {
                    earlier.clone_from(&change.to);
                }
            }
        }
        named.push(edited.names.get("node").cloned());
        if id == "wire.connect" {
            folded = folded_of(&given, &edited);
        }
        if let (Some(given), Value::Array(list)) = (early.remove(&index), &mut renamed) {
            list.splice(0..0, given);
        }
        results.push(json!({ "names": names, "renamed": renamed }));
        if id == "type.rename_member" {
            members_renamed.push((index, judged));
        }
        labels.push(command.label);
    }
    let label = params.str("label").map(str::to_owned).unwrap_or_else(|| labels.join(", "));
    let mut extra = Map::new();
    extra.insert("commands".to_owned(), Value::Array(results));
    let mut result = finish(session, author, label, texts, &before, extra)?;
    for (index, params) in members_renamed {
        if let Some(of_command) = result.get_mut("commands").and_then(|commands| commands.get_mut(index)) {
            members::add_unresolved(session, &params, of_command);
        }
    }
    Ok(result)
}

/// The parameters of the editing commands that name nodes, wires or inputs (commands.md 9.2): the only ones where a batch
/// reads `@N`, so that a constant, a call, a label or a path that holds `@` is never touched.
const NAMING: &[&str] = &["node", "nodes", "wire", "wires", "from", "to", "into", "inside", "structure"];

/// Each `$i` of the naming parameters of `params` replaced by the node that command `i` of the batch named, an earlier one
/// (commands.md 6.7; decision of the owner, 2026-11-17): `{ "to": "$0.a" }` after a `node.add`. A `$i` of a command that
/// is not earlier, or that named no node, is `params.invalid`.
fn earlier_names(params: &mut Value, named: &[Option<String>], index: usize) -> Result<(), CommandError> {
    let Some(map) = params.as_object_mut() else { return Ok(()) };
    let mut budget = EARLIER_BUDGET;
    for key in NAMING {
        if let Some(value) = map.get_mut(*key) {
            replace_earlier(value, key, named, index, &mut budget)?;
        }
    }
    Ok(())
}

/// The bytes that the `$i` of one command may bring in all *(proposed)*: a batch never grows past its request by much.
const EARLIER_BUDGET: usize = 1 << 20;

/// A `$i` is a whole name, at the start of a value (`$0`, `$0.a`) or of the end of a wire after its arrow (`x -> $0.a`):
/// once in each end, so that a value never grows by more than two names.
fn replace_earlier(value: &mut Value, key: &str, named: &[Option<String>], index: usize, budget: &mut usize) -> Result<(), CommandError> {
    match value {
        Value::String(text) => {
            let found = tokens(text, '$');
            let starts = name_starts(text);
            // A whole name: a `$i` ends where the name does (`$0`, `$0.a`, not `$0abc`), and its number has no leading zero.
            let whole = |&(start, end, _): &(usize, usize, u32)| {
                starts.contains(&start)
                    && text.get(end..).and_then(|rest| rest.chars().next()).is_none_or(|next| next == '.' || next.is_whitespace())
                    && !text.get(start + 1..end).is_some_and(|digits| digits.len() > 1 && digits.starts_with('0'))
            };
            if found.len() > 2 || !found.iter().all(whole) {
                return Err(CommandError::of(
                    "params.invalid",
                    key,
                    "a `$i` is the whole name of a node, at the start of a value or of the end of a wire (`$0`, `$0.a`, `x -> $0.a`)",
                ));
            }
            let mut out = String::with_capacity(text.len());
            let mut last = 0;
            for (start, end, earlier) in found {
                let name = usize::try_from(earlier).ok().filter(|&earlier| earlier < index).and_then(|earlier| named.get(earlier).cloned().flatten());
                let Some(name) = name else {
                    return Err(CommandError::of(
                        "params.invalid",
                        key,
                        format!("`${earlier}` names the node that an earlier command of the batch named, and command {earlier} is not one that did"),
                    ));
                };
                out.push_str(text.get(last..start).unwrap_or_default());
                *budget = budget.checked_sub(name.len()).ok_or_else(|| {
                    CommandError::of("params.invalid", key, format!("the `$i` of a command name at most {EARLIER_BUDGET} bytes in all"))
                })?;
                out.push_str(&name);
                last = end;
            }
            out.push_str(text.get(last..).unwrap_or_default());
            *text = out;
        }
        Value::Array(list) => {
            for value in list {
                replace_earlier(value, key, named, index, budget)?;
            }
        }
        _ => {}
    }
    Ok(())
}

/// Where a name starts in a parameter that names: at its start, and at the end of a wire, after its arrow and its spaces.
fn name_starts(text: &str) -> Vec<usize> {
    std::iter::once(0)
        .chain(text.find("->").map(|arrow| arrow + 2 + text.get(arrow + 2..).map_or(0, |rest| rest.len() - rest.trim_start().len())))
        .collect()
}

/// The values that a `wire.connect` folded into an output of the function (notation 2.4), each with the name it has now,
/// and the file as the command named it.
struct Folded {
    file: String,
    renamed: BTreeMap<String, String>,
}

/// What a `wire.connect` to `output y` folded into `y`: the renames it reports whose new name is that output.
fn folded_of(given: &Value, edited: &labcraft_edit::Edited) -> Option<Folded> {
    let output = given.get("to").and_then(Value::as_str)?.strip_prefix("output ")?.trim();
    let renamed: BTreeMap<String, String> = edited
        .renamed
        .iter()
        .filter(|change| change.to == output && change.from != change.to)
        .map(|change| (change.from.clone(), change.to.clone()))
        .collect();
    let file = given.get("file").and_then(Value::as_str)?.to_owned();
    (!renamed.is_empty()).then_some(Folded { file, renamed })
}

/// A `wire.route` right after a `wire.connect` that folded its value into an output names the wire by the value it had,
/// as the window drew it: read under the name of the output (commands.md 6.7 and 9.11, #884). Only its value, the first
/// name of `wire`, in the same file.
fn route_folded(given: &mut Value, folded: Option<&Folded>) {
    let Some(folded) = folded else { return };
    if given.get("file").and_then(Value::as_str) != Some(folded.file.as_str()) {
        return;
    }
    let Some(Value::String(wire)) = given.get_mut("wire") else { return };
    let end = wire.find(|letter: char| !(letter.is_alphanumeric() || letter == '_')).unwrap_or(wire.len());
    splice(wire, vec![(0, end)], &folded.renamed);
}

/// The lines that the naming parameters of `params` name as nodes do (`@41`, `x -> @41.b`), each once.
fn lines_in(params: &Value, found: &mut BTreeSet<u32>) {
    for key in NAMING {
        if let Some(value) = params.get(*key) {
            lines_named(value, found);
        }
    }
}

/// The lines that a value names as nodes do, each once.
fn lines_named(value: &Value, found: &mut BTreeSet<u32>) {
    match value {
        Value::String(text) => found.extend(line_tokens(text).into_iter().map(|(_, _, line)| line)),
        Value::Array(list) => list.iter().for_each(|value| lines_named(value, found)),
        Value::Object(map) => map.values().for_each(|value| lines_named(value, found)),
        _ => {}
    }
}

/// Each `@N` of a text, where it starts and ends, and `N`: an `@` that no letter, digit or `_` comes before, then digits.
fn line_tokens(text: &str) -> Vec<(usize, usize, u32)> {
    tokens(text, '@')
}

/// Each `sigil` and the number after it (`@41`, `$0`), where it starts and ends, and the number: a `sigil` that no letter,
/// digit or `_` comes before, then digits.
fn tokens(text: &str, sigil: char) -> Vec<(usize, usize, u32)> {
    let mut found = Vec::new();
    let mut previous: Option<char> = None;
    for (at, letter) in text.char_indices() {
        let free = previous.is_none_or(|before| !(before.is_alphanumeric() || before == '_'));
        if letter == sigil && free {
            let rest = text.get(at + 1..).unwrap_or_default();
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            if let Ok(line) = digits.parse::<u32>() {
                found.push((at, at + 1 + digits.len(), line));
            }
        }
        previous = Some(letter);
    }
    found
}

/// Each `@N` of the strings of `value` replaced by how `renamed` names that node now.
fn substitute(value: &mut Value, renamed: &BTreeMap<String, String>) {
    match value {
        Value::String(text) => {
            let found: Vec<(usize, usize)> = line_tokens(text).into_iter().map(|(start, end, _)| (start, end)).collect();
            splice(text, found, renamed);
        }
        Value::Array(list) => list.iter_mut().for_each(|value| substitute(value, renamed)),
        Value::Object(map) => map.values_mut().for_each(|value| substitute(value, renamed)),
        _ => {}
    }
}

/// Each span of `text`, in order, that `renamed` names, replaced by what it gives; the text is written again only when one
/// is.
fn splice(text: &mut String, found: Vec<(usize, usize)>, renamed: &BTreeMap<String, String>) {
    let mut out: Option<String> = None;
    let mut last = 0;
    for (start, end) in found {
        let Some(now) = text.get(start..end).and_then(|token| renamed.get(token)) else { continue };
        let out = out.get_or_insert_with(|| String::with_capacity(text.len()));
        out.push_str(text.get(last..start).unwrap_or_default());
        out.push_str(now);
        last = end;
    }
    if let Some(mut out) = out {
        out.push_str(text.get(last..).unwrap_or_default());
        *text = out;
    }
}

/// Before the commands of a batch, the nodes that they name by their line (`@N`) and that the `layout` section cannot
/// name get their labels, in one pass over each file as it was, and each `@N` is replaced by how the node is named
/// then: a label that a command gives would otherwise move lines (spec 5.2), and a later `@N` name another node
/// (commands.md 6.7; decision of the owner, 2026-11-17). What each command gave a label to is in its `renamed`, by the
/// index of the first command that names it. A file that cannot be labelled so is left to the commands, which say why.
fn label_first(session: &mut Session, list: &mut [Value], texts: &mut Texts) -> BTreeMap<usize, Vec<Value>> {
    let mut by_file: BTreeMap<String, BTreeSet<u32>> = BTreeMap::new();
    for item in list.iter() {
        let Some(params) = item.get("params") else { continue };
        let Some(file) = params.get("file").and_then(Value::as_str) else { continue };
        let mut lines = BTreeSet::new();
        lines_in(params, &mut lines);
        if !lines.is_empty() {
            by_file.entry(file.to_owned()).or_default().extend(lines);
        }
    }
    let mut early: BTreeMap<usize, Vec<Value>> = BTreeMap::new();
    for (file, lines) in by_file {
        let Ok(target) = target(session, &file) else { continue };
        if !texts.files.contains_key(&target.path) {
            let Ok(text) = read_text(session, &target) else { continue };
            texts.files.insert(target.path.clone(), (target.shown.clone(), text.as_bytes().to_vec(), text));
        }
        let Some((shown, _, now)) = texts.files.get(&target.path) else { continue };
        let mut files = Files::new();
        files.insert(shown, now);
        let lines: Vec<u32> = lines.into_iter().collect();
        // `files`, not the text of the disk: a file that the batch names in two ways has its first labels already.
        let labelled = reading(session, &file, |_, shown, judge, limits| labcraft_edit::label_lines(&files, shown, &lines, judge, limits));
        let Ok(labelled) = labelled else { continue };
        let renamed: BTreeMap<String, String> = labelled.renamed.iter().map(|renamed| (renamed.from.clone(), renamed.to.clone())).collect();
        let given = labelled.texts.into_values().next();
        let mut said = BTreeSet::new();
        for (index, item) in list.iter_mut().enumerate() {
            if item.get("params").and_then(|params| params.get("file")).and_then(Value::as_str) != Some(file.as_str()) {
                continue;
            }
            let mut named = BTreeSet::new();
            if let Some(params) = item.get("params") {
                lines_in(params, &mut named);
            }
            // Only the nodes that got their label now: a node that had one is named by it already.
            let new = labelled.lists.get("labelled").cloned().unwrap_or_default();
            for renamed in labelled.renamed.iter().filter(|renamed| new.contains(&renamed.from)) {
                let line = renamed.from.trim_start_matches('@').parse::<u32>().unwrap_or_default();
                // A line that no command names is that of a loop, labelled for its `collect` or its `last`.
                if (named.contains(&line) || (!named.is_empty() && !lines.contains(&line))) && said.insert(line) {
                    early.entry(index).or_default().push(json!({ "file": renamed.file, "from": renamed.from, "to": renamed.to }));
                }
            }
            if let Some(params) = item.get_mut("params") {
                for key in NAMING {
                    if let Some(value) = params.get_mut(*key) {
                        substitute(value, &renamed);
                    }
                }
            }
        }
        if let (Some(given), Some((_, _, now))) = (given, texts.files.get_mut(&target.path)) {
            *now = given;
        }
    }
    early
}

/// `commands.execute`: the command `id`, as its own tool would run it (commands.md 6.7).
pub(crate) fn execute(session: &mut Session, author: &Author, params: &Params) -> Result<Value, CommandError> {
    let id = params.text("id")?;
    if matches!(id, "commands.execute" | "commands.batch") {
        return Err(CommandError::of("params.invalid", "id", format!("`{id}` is not run through `commands.execute`")));
    }
    let given = params.get("params").cloned().unwrap_or(Value::Null);
    session.execute_as(author, id, &given)
}

fn step_text(step: &crate::history::Step) -> String {
    format!("the step {} ({}, by {})", step.number, step.label, step.author.name())
}

/// `history.undo`: the last step, whoever made it, for the user; only its own, for an agent (9.5).
pub(crate) fn undo(session: &mut Session, author: &Author, params: &Params) -> Result<Value, CommandError> {
    let Some(step) = session.history.to_undo().cloned() else {
        return Err(CommandError::new("history.empty", "there is nothing to undo"));
    };
    // The step meant, as the notice of an agent names it (ide.md 8): another one came since.
    if let Some(meant) = params.u64("step")
        && meant != step.number
    {
        return Err(CommandError::new("file.stale", format!("the last step is now {}, not step {meant}", step_text(&step))));
    }
    if author.is_agent() && step.author != *author {
        return Err(CommandError::new("history.not_yours", format!("the last step is not yours: {}", step_text(&step))));
    }
    if !folders::is_in_place(session, &step, true) || !folders::are_in_place(session, &step.changes) {
        return Err(CommandError::new("file.stale", format!("a folder was moved or replaced since {}", step_text(&step))));
    }
    for change in &step.changes {
        let now = held_now(session, &change.path, change.after.is_none())?;
        if now.as_deref() != change.after.as_deref() {
            return Err(CommandError::new("file.stale", format!("`{}` changed since {}", change.shown, step_text(&step))));
        }
    }
    let before = folders::document_before(session, folders::moves(&step, true))?;
    let kept_folders = folders::undo(session, &step)?;
    // A function or a type renamed or moved takes its name back, and its tab and its window with it.
    for renamed in &step.renamed {
        session.view.declaration_renamed(&renamed.to_file, &renamed.from_name, &renamed.from_file);
    }
    for renamed in step.elements.iter().rev() {
        session.view.element_renamed(&renamed.file, &renamed.to, &renamed.from);
    }
    session.history.undo(author.clone());
    let mut extra = Map::new();
    extra.insert("author".to_owned(), json!(step.author.name()));
    extra.insert("label".to_owned(), json!(step.label));
    if !kept_folders.is_empty() {
        extra.insert("kept_folders".to_owned(), json!(kept_folders));
    }
    result(session, Some(step.number), &folders::before_the_step(&step), true, &before, extra)
}

/// `history.redo`: the last step undone; for an agent, only one it undid itself (9.5).
pub(crate) fn redo(session: &mut Session, author: &Author) -> Result<Value, CommandError> {
    let Some((step, by)) = session.history.to_redo().cloned() else {
        return Err(CommandError::new("history.empty", "there is nothing to redo"));
    };
    if author.is_agent() && by != *author {
        return Err(CommandError::new("history.not_yours", format!("{} was undone by {}, not by you", step_text(&step), by.name())));
    }
    let places = folders::before_the_step(&step);
    if !folders::is_in_place(session, &step, false) || !folders::are_in_place(session, &places) {
        return Err(CommandError::new("file.stale", format!("a folder was moved or replaced since {} was undone", step_text(&step))));
    }
    for change in &places {
        let now = held_now(session, &change.path, change.before.is_none())?;
        if now.as_deref() != change.before.as_deref() {
            return Err(CommandError::new("file.stale", format!("`{}` changed since {} was undone", change.shown, step_text(&step))));
        }
    }
    let before = folders::document_before(session, folders::moves(&step, false))?;
    folders::redo(session, &step)?;
    for renamed in &step.renamed {
        session.view.declaration_renamed(&renamed.from_file, &renamed.to_name, &renamed.to_file);
    }
    for renamed in &step.elements {
        session.view.element_renamed(&renamed.file, &renamed.from, &renamed.to);
    }
    session.history.redo();
    let mut extra = Map::new();
    extra.insert("author".to_owned(), json!(step.author.name()));
    extra.insert("label".to_owned(), json!(step.label));
    result(session, Some(step.number), &step.changes, false, &before, extra)
}

/// `history.list`.
pub(crate) fn list(session: &Session, params: &Params) -> Value {
    let limit = usize::try_from(params.u64("limit").unwrap_or(50)).unwrap_or(usize::MAX);
    let steps: Vec<Value> = session
        .history
        .steps()
        .take(limit)
        .map(|step| {
            json!({
                "step": step.number,
                "author": step.author.name(),
                "label": step.label,
                "files": step.changes.iter().map(|change| change.shown.as_str()).collect::<Vec<_>>(),
                "time": labcraft_trace::number::timestamp_text(step.time_ns),
            })
        })
        .collect();
    json!({
        "steps": steps,
        "undo": session.history.to_undo().map(|step| step.number),
        "redo": session.history.to_redo().map(|(step, _)| step.number),
        "truncated": session.history.len() > limit,
    })
}

#[cfg(test)]
mod tests;
mod value_type;
