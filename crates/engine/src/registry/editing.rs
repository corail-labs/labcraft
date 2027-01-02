//! The commands of editing (`docs/commands.md`, 6.7), in its order: those built, and those registered as `planned`.

use serde_json::{Value, json};

use super::{Command, Effect, boolean, integer, object, one_of, string};

/// A description that ends with what a constant naming a library does (commands.md 9.2, #474): the same sentence in
/// each command that writes one, `what` naming the constant (`constant`, or `default` for the default of an input).
macro_rules! imports_its_library {
    ($description:literal, $what:literal) => {
        concat!(
            $description,
            " A ",
            $what,
            " of a library that the file does not import (`serial.StopBits.Two`) adds its `use`, and renames a value named after that library (`renamed`)."
        )
    };
}

const FILE: &str = "The `.lcf` of the function, from the root of the project, written with `/`.";
/// The `file` of the commands of a type.
const TYPE_FILE: &str = "The `.lct` of the type, from the root of the project, written with `/`.";
const REVISION: &str = "For each file the command may write, the revision it expects (`sha256:…`, from the `files` of an earlier result): a file that changed since is `file.stale`, and nothing is written.";

/// The `from` of the commands of a library of another folder.
const FROM: &str = "The folder of the library, absolute or from the root of the project: `../bench_a/meas`.";
/// The `name` of those of an entry of `dependencies`.
const ENTRY: &str = "The library, by its name in `dependencies`: `meas`.";

const OPEN_END: &str = "Of an open wire `value -> ?`, the place of its end, `[x, y]`, when the value has several.";

/// What every editing command can return (commands.md 6.7).
pub(super) const EDIT_ERRORS: &[&str] = &[
    "params.unknown",
    "params.missing",
    "params.invalid",
    "path.outside_project",
    "path.not_found",
    "path.invalid",
    "file.unreadable",
    "file.unwritable",
    "file.too_large",
    "file.unparsed",
    "file.stale",
    "edit.unknown",
    "edit.ambiguous",
    "wire.cycle",
    "internal",
];

/// The highest position of a member of a type, past the members that a file holds (`--max-file-size`): the command judges it
/// against the type.
const MAX_POSITION: u64 = u32::MAX as u64;

const NAMING_ERRORS: &[&str] = &[
    "params.unknown",
    "params.missing",
    "params.invalid",
    "path.outside_project",
    "path.not_found",
    "path.invalid",
    "file.unreadable",
    "file.unwritable",
    "file.too_large",
    "file.unparsed",
    "file.stale",
    "edit.unknown",
    "edit.ambiguous",
    "name.taken",
    "name.invalid",
    "wire.cycle",
    "internal",
];

const WIRE_ERRORS: &[&str] = &[
    "params.unknown",
    "params.missing",
    "params.invalid",
    "path.outside_project",
    "path.not_found",
    "path.invalid",
    "file.unreadable",
    "file.unwritable",
    "file.too_large",
    "file.unparsed",
    "file.stale",
    "edit.unknown",
    "edit.ambiguous",
    "wire.occupied",
    "wire.type_mismatch",
    "wire.cycle",
    "wire.out_of_scope",
    "internal",
];

/// `node.reframe`: the refusals of a wire, and a name of the new frame that a node moved bears already.
const REFRAME_ERRORS: &[&str] = &[
    "params.unknown",
    "params.missing",
    "params.invalid",
    "path.outside_project",
    "path.not_found",
    "path.invalid",
    "file.unreadable",
    "file.unwritable",
    "file.too_large",
    "file.unparsed",
    "file.stale",
    "edit.unknown",
    "edit.ambiguous",
    "name.taken",
    "wire.cycle",
    "wire.out_of_scope",
    "internal",
];

/// `structure.add_carry`, `add_clause`, `add_collect`, `add_last`: a new name, a value of the wrong type for a `for`, a value that the
/// structure makes (a cycle).
const PART_ERRORS: &[&str] = &[
    "params.unknown",
    "params.missing",
    "params.invalid",
    "path.outside_project",
    "path.not_found",
    "path.invalid",
    "file.unreadable",
    "file.unwritable",
    "file.too_large",
    "file.unparsed",
    "file.stale",
    "edit.unknown",
    "edit.ambiguous",
    "name.taken",
    "name.invalid",
    "wire.type_mismatch",
    "wire.cycle",
    "internal",
];

/// `node.set_types`: an input or an output named after a library that a type imports (commands.md 9.2).
const TYPES_ERRORS: &[&str] = &[
    "params.unknown",
    "params.missing",
    "params.invalid",
    "path.outside_project",
    "path.not_found",
    "path.invalid",
    "file.unreadable",
    "file.unwritable",
    "file.too_large",
    "file.unparsed",
    "file.stale",
    "edit.unknown",
    "edit.ambiguous",
    "name.taken",
    "wire.cycle",
    "internal",
];

/// `structure.add_until`: a value that the `for` makes (a cycle).
const UNTIL_ERRORS: &[&str] = &[
    "params.unknown",
    "params.missing",
    "params.invalid",
    "path.outside_project",
    "path.not_found",
    "path.invalid",
    "file.unreadable",
    "file.unwritable",
    "file.too_large",
    "file.unparsed",
    "file.stale",
    "edit.unknown",
    "edit.ambiguous",
    "wire.cycle",
    "internal",
];

/// `y` of a command that adds an output to a structure.
fn height_of_the_output() -> Value {
    json!({ "type": "integer", "description": "The height of the output on the right edge, in canvas units from the origin of the frame of the structure; without it, the placement chooses." })
}

/// `structure.add_yield`: a new name, and a value that the structure makes (a cycle) or that the arm cannot see.
const YIELD_ERRORS: &[&str] = &[
    "params.unknown",
    "params.missing",
    "params.invalid",
    "path.outside_project",
    "path.not_found",
    "path.invalid",
    "file.unreadable",
    "file.unwritable",
    "file.too_large",
    "file.unparsed",
    "file.stale",
    "edit.unknown",
    "edit.ambiguous",
    "name.taken",
    "name.invalid",
    "wire.cycle",
    "wire.out_of_scope",
    "internal",
];

const CONSTANT_ERRORS: &[&str] = &[
    "params.unknown",
    "params.missing",
    "params.invalid",
    "path.outside_project",
    "path.not_found",
    "path.invalid",
    "file.unreadable",
    "file.unwritable",
    "file.too_large",
    "file.unparsed",
    "file.stale",
    "edit.unknown",
    "edit.ambiguous",
    "wire.occupied",
    "wire.type_mismatch",
    "wire.cycle",
    "internal",
];

/// A command that makes or renames a file, so that a name and a path can be refused.
const MAKING_ERRORS: &[&str] = &[
    "params.unknown",
    "params.missing",
    "params.invalid",
    "path.outside_project",
    "path.not_found",
    "path.invalid",
    "path.exists",
    "file.unreadable",
    "file.unwritable",
    "file.too_large",
    "file.unparsed",
    "file.stale",
    "edit.unknown",
    "edit.ambiguous",
    "name.taken",
    "name.invalid",
    "internal",
];

/// `library.move`: files that go to another library, and what they leave.
const MOVING_ERRORS: &[&str] = &[
    "params.unknown",
    "params.missing",
    "params.invalid",
    "path.outside_project",
    "path.not_found",
    "path.invalid",
    "path.exists",
    "file.unreadable",
    "file.unwritable",
    "file.too_large",
    "file.unparsed",
    "file.stale",
    "name.taken",
    "name.invalid",
    "library.left_behind",
    "library.missing",
    "internal",
];

/// What reads a library of another folder and writes nothing.
const LOOKING_ERRORS: &[&str] = &[
    "agent.not_allowed",
    "params.unknown",
    "params.missing",
    "params.invalid",
    "path.not_found",
    "path.invalid",
    "file.unreadable",
    "file.unparsed",
    "name.invalid",
    "internal",
];

/// The commands of a library of another folder: what stops it is said before anything is written.
const LINKING_ERRORS: &[&str] = &[
    "agent.not_allowed",
    "params.unknown",
    "params.missing",
    "params.invalid",
    "path.outside_project",
    "path.not_found",
    "path.invalid",
    "file.unreadable",
    "file.unwritable",
    "file.too_large",
    "file.unparsed",
    "file.stale",
    "name.taken",
    "name.invalid",
    "library.missing",
    "internal",
];

/// `function.extract`: a command that makes a file, and a call that could read its own output.
const EXTRACT_ERRORS: &[&str] = &[
    "params.unknown",
    "params.missing",
    "params.invalid",
    "path.outside_project",
    "path.not_found",
    "path.invalid",
    "path.exists",
    "file.unreadable",
    "file.unwritable",
    "file.too_large",
    "file.unparsed",
    "file.stale",
    "edit.unknown",
    "edit.ambiguous",
    "name.taken",
    "name.invalid",
    "wire.cycle",
    "internal",
];

pub(super) const SETTINGS_ERRORS: &[&str] =
    &["command.not_enabled", "params.unknown", "params.missing", "params.invalid", "file.unparsed", "file.unwritable", "internal"];

/// `view.back` and `view.forward`.
const JUMP_ERRORS: &[&str] = &["command.not_enabled", "agent.not_allowed", "params.unknown", "params.invalid", "history.empty", "internal"];

/// The tab that `view.back` and `view.forward` leave.
fn tab_left() -> super::Params {
    object(
        &[
            ("function", string("The function left, shown in a window; by default, the tab that the window of the project shows.")),
            ("file", string("The `.lcf`, the `.lct` or the `labcraft.toml` of the tab left, in place of `function`.")),
        ],
        &[],
    )
}

const WINDOW_ERRORS: &[&str] =
    &["command.not_enabled", "agent.not_allowed", "params.unknown", "params.missing", "params.invalid", "edit.unknown", "internal"];

/// `project.download`: the zip has the limits of its format, and a path of the project must name an entry of it.
const DOWNLOAD_ERRORS: &[&str] = &["command.not_enabled", "agent.not_allowed", "params.unknown", "file.too_large", "path.invalid", "internal"];

/// `view.select` names what it selects as an editing command does (commands.md 9.2).
const SELECT_ERRORS: &[&str] = &[
    "command.not_enabled",
    "agent.not_allowed",
    "params.unknown",
    "params.missing",
    "params.invalid",
    "edit.unknown",
    "edit.ambiguous",
    "path.not_found",
    "file.unparsed",
    "internal",
];

const PROJECT_ERRORS: &[&str] = &[
    "command.not_enabled",
    "agent.not_allowed",
    "params.unknown",
    "params.missing",
    "params.invalid",
    "path.invalid",
    "path.not_found",
    "path.exists",
    "file.unwritable",
    "internal",
];

const HISTORY_ERRORS: &[&str] =
    &["command.not_enabled", "params.unknown", "params.invalid", "history.empty", "history.not_yours", "file.stale", "file.unwritable", "internal"];

/// The largest number of a step that `history.undo` takes, the largest integer that JSON keeps exact.
const MAX_STEP: u64 = (1 << 53) - 1;

/// The largest place of a tab that `view.move_tab` takes in its schema: the session refuses one past its last tab.
const MAX_TABS: u64 = MAX_STEP;

const RESULT: &str = "the result of an edit: `step`, `files` and their revisions, `names`, `renamed`, `diagnostics`, `summary`";

pub(super) fn revision() -> Value {
    json!({ "type": "object", "description": REVISION, "additionalProperties": { "type": "string" } })
}

pub(super) fn position(description: &str) -> Value {
    json!({ "type": "array", "description": description, "items": { "type": "integer" }, "minItems": 2, "maxItems": 2 })
}

/// The size of a side of a block (`block.set_size`), in the range that `check` reads (spec 11.2).
fn places(side: labcraft_graph::BlockSide) -> Value {
    let (least, most) = labcraft_graph::places_range(side).into_inner();
    let description = format!("The places on the {} side, {least} to {most}; `null` removes the line.", side.word());
    json!({ "type": ["integer", "null"], "description": description, "minimum": least, "maximum": most })
}

/// A wire of a list, as `view.select` names it (commands.md 9.2): its name, or its name and the arm of its `yield`.
pub(super) fn wire_item() -> Value {
    json!({
        "anyOf": [
            { "type": "string" },
            {
                "type": "object",
                "properties": { "wire": { "type": "string" }, "arm": { "type": ["string", "null"] } },
                "required": ["wire"],
                "additionalProperties": false
            }
        ]
    })
}

pub(super) fn names(description: &str) -> Value {
    json!({ "type": "array", "description": description, "items": { "type": "string" }, "minItems": 1 })
}

/// `values` of a variant: a list of types, which can be empty.
fn value_types(description: &str) -> Value {
    json!({ "type": "array", "description": description, "items": { "type": "string" } })
}

/// An editing command that makes a step.
fn editing(
    id: &'static str,
    label: &'static str,
    summary: &'static str,
    description: &'static str,
    params: super::Params,
    errors: &'static [&'static str],
    direct: bool,
) -> Command {
    Command {
        id,
        label,
        summary,
        description,
        params,
        result: RESULT,
        errors,
        effects: &[Effect::Files],
        long: false,
        planned: None,
        undoable: true,
        at_once: false,
        direct,
        window: false,
    }
}

/// The panels of the window that a command names.
const PANELS: [&str; 10] = ["project", "palette", "search", "build", "inspector", "agent", "problems", "run", "console", "debug"];

#[allow(clippy::too_many_lines)]
pub(super) fn catalog() -> Vec<Command> {
    vec![
        editing(
            "node.add",
            "Add node",
            "Add a node: a call of a function, a struct or a variant with values, named at once",
            "Adds a node to the body of the function. `call` is a function as a call names it (`visa.open`, `settle`), a struct type, or a variant that holds values. The command adds the `use` the file then needs. The node is named from its output (`timestamp`, `timestamp2`); an output that says nothing (`result` of `core`) names it from its function (`sum`, `product`). A node with no output gets a label (`#beep`). The required inputs stay unwired (`LC2101`); a value of a variant or a field of a struct gets a hole `?`, a variadic parameter gets two. `at` fixes the node there (a `node … at` entry of `layout`); without it, the node is placed near its neighbours. `names.node` gives its name. `into` names a wire to insert the node into: the value enters the first input that takes its type, and the first output that the reader takes goes where the wire went; a parameter that takes only a literal (the template of `string.format`) never takes it, and a node that no input or no output fits is `params.invalid`. `inside` names a structure and `arm` an arm of it, by its patterns, for a node inside it.",
            object(
                &[
                    ("file", string(FILE)),
                    ("call", string("What the node calls: `visa.open`, `settle`, `Point`, `Reading.Value`.")),
                    ("inside", string("A structure, for a node inside it.")),
                    ("arm", string("The arm of that structure, by its patterns; by default, the first.")),
                    ("at", position("Where to fix the node, `[x, y]` in canvas units; without it, it is placed automatically.")),
                    ("name", string("Its name, instead of the one it would get.")),
                    ("into", string("A wire to insert the node into, named as `wire.disconnect` names it: `reading -> verdict.a`.")),
                    ("expected_revision", revision()),
                ],
                &["file", "call"],
            ),
            NAMING_ERRORS,
            true,
        ),
        editing(
            "constant.add",
            "Add constant",
            "Add a named constant: `limit = 240 V`",
            imports_its_library!(
                "Adds a named constant to the body of the function (spec 5.1). `value` is a constant written as in a file: a literal, an array of them, a variant without values, or a function reference (spec 4): `one` for a function of the same library, `core.add` for one of another. Any other bare name is a value, not a constant. `?` writes a hole with a name, `b = ?`, which `wire.connect` to `b` fills. It is named `constant`, numbered when taken, or `name`. `at` fixes it there. `inside` names a structure and `arm` an arm of it, by its patterns, for a node inside it.",
                "constant"
            ),
            object(
                &[
                    ("file", string(FILE)),
                    ("value", string("The constant, as a file writes it: `240 V`, `\"MEAS?\"`, `Verdict.Pass`, `core.add`.")),
                    ("inside", string("A structure, for a constant inside it.")),
                    ("arm", string("The arm of that structure, by its patterns; by default, the first.")),
                    ("at", position("Where to fix the constant, `[x, y]` in canvas units.")),
                    ("name", string("Its name, instead of `constant`.")),
                    ("expected_revision", revision()),
                ],
                &["file", "value"],
            ),
            NAMING_ERRORS,
            true,
        ),
        editing(
            "node.delete",
            "Delete nodes",
            "Delete nodes, their wires and their entries of layout",
            "Deletes the nodes, their wires and their entries in `layout`; a structure goes with all it holds. No other node is deleted: an input that a deleted node fed is left out, or gets a hole `?` where the text cannot leave it out (a value of a variant, of an array or of a variadic parameter, a positional input before another), and an output of the function that it gave loses its value. A node is named by its label (`#close`) or by the name of its line.",
            object(
                &[("file", string(FILE)), ("nodes", names("The nodes: `reading`, `#close`.")), ("expected_revision", revision())],
                &["file", "nodes"],
            ),
            EDIT_ERRORS,
            true,
        ),
        editing(
            "wire.connect",
            "Connect wire",
            "Wire a value to an input, or to an output of the function",
            "Wires `from` (a value, `node.output`, or a label for an order wire) to `to` (`node`, `node.input`, `r.0`, `msg.parts.2`, `y.i.1` for the end of the range that `i` of `y` walks, `node.after`, or `output x`). An input that is wired or holds a constant is `wire.occupied` unless `replace`; a value of a type the input does not take is `wire.type_mismatch` unless `accept_mismatch`, which writes it and gives `LC3001`. A wire that closes a cycle is `wire.cycle`; a value the input cannot see is `wire.out_of_scope`. A value wired to an output of the function takes the name of the output, and `renamed` says so. A wire of a type with a unit (`f64[V]`) to `x` of a `core.unitless` that gives no unit writes that unit too (`[V]`); a unit already written stays. `to` names a `yield` by the output of its structure, with `arm`, the patterns of its arm; a `collect` by the output of its loop, an `until` by the loop, and `next x` by `n.next.x`. `to` naming a hole on a line of its own (`b = ?`) gives the value to all that reads `b`, and the line goes. A wire from inside an arm to outside adds an output to the structure: that arm yields it, the other arms a hole, and `names.output` gives it. A wire from inside a loop to outside needs `through`: each loop it leaves takes the value out as a `last`, a `collect` or a carry of its last value.",
            object(
                &[
                    ("file", string(FILE)),
                    ("from", string("Where the wire starts: `reading`, `dmm.err`, `#beep`.")),
                    ("to", string("Where it ends: `verdict`, `sq.b`, `r.0`, `msg.parts.2`, `y.i.1`, `t.after`, `output voltage`.")),
                    ("arm", string("The arm of a `yield`, by its patterns: `true`, `_`, `1, 3..=5`.")),
                    ("replace", boolean("Replace what the input holds.", false)),
                    ("accept_mismatch", boolean("Write a wire of the wrong type anyway.", false)),
                    (
                        "through",
                        json!({
                            "description": "How each loop that the wire leaves takes the value out: `last` (its value at the last iteration), `collect` (an array of its values) or `carry` (a carry that holds its last value, from a hole, or from `none` for an `error`), for every loop, or a list, one per loop from the inside out.",
                            "oneOf": [
                                { "type": "string", "enum": ["last", "collect", "carry"] },
                                { "type": "array", "items": { "type": "string", "enum": ["last", "collect", "carry"] }, "minItems": 1 }
                            ]
                        }),
                    ),
                    ("expected_revision", revision()),
                ],
                &["file", "from", "to"],
            ),
            WIRE_ERRORS,
            true,
        ),
        editing(
            "wire.disconnect",
            "Disconnect wire",
            "Remove a wire, and its entry of layout",
            "Removes the wire `value -> node` or `value -> node.input` and its entry in `layout`. Its input goes back to its default, is unwired, or gets a hole `?` where the text cannot leave it out. A value unwired from an output of the function takes the name of another output it still gives, or else takes back the name of its node, and `renamed` says so. `value -> total.value` is also the wire to a notch that nothing inside `total` reads (`wire.enter`): its entry goes. `value -> ?` is an open wire of that value (`wire.leave`): with several, `at` says which, and without it they are `edit.ambiguous`.",
            object(
                &[
                    ("file", string(FILE)),
                    ("wire", string("The wire: `reading -> verdict`, `x -> sq.b`, or the open wire `x -> ?`.")),
                    ("arm", string("The arm of a `yield` that the wire reaches, by its patterns.")),
                    ("at", position(OPEN_END)),
                    ("expected_revision", revision()),
                ],
                &["file", "wire"],
            ),
            EDIT_ERRORS,
            true,
        ),
        editing(
            "wire.leave",
            "Leave wire open",
            "Write an open wire, which ends nowhere yet: `wire value -> ? at (x, y)`",
            "Writes an open wire in `layout` (spec 11): `wire from -> ? via … at (x, y)`, from the value `from` to a free end at `at`, in the frame of that value. `from` is named as for `wire.connect`, and an output without a name gets one; a label, a constant and a path are `params.invalid`. An entry of that value with the same `at` is replaced. A name that several bodies bind means the value of the body of the function when it binds it, and with `inside` (and `arm`) the one that the body of that structure binds, such as a carry named as the output of its loop. `layout` cannot name such a name: the value of `from`, when a structure holds it, then takes a name of its own; when it is in the body of the function, or is an input, the values of that name in the structures take one each, and `renamed` lists them. `check` gives `LC5025` until the wire is wired or removed, so the function does not run: to wire it, `wire.disconnect` of `value -> ?` and `wire.connect`. `names.wire` gives the wire.",
            object(
                &[
                    ("file", string(FILE)),
                    ("from", string("The value, as `wire.connect` names it: `reading`, `@12.value`.")),
                    ("at", position("The end of the wire, `[x, y]` in canvas units, in the frame of the value.")),
                    (
                        "via",
                        json!({ "type": "array", "description": "The points of its bends, `[x, y]` each, in the same frame; without them, its route is straight.", "items": { "type": "array", "items": { "type": "integer" }, "minItems": 2, "maxItems": 2 }, "maxItems": 256 }),
                    ),
                    ("inside", string("The structure whose body binds `from`; the body of the function without it.")),
                    ("arm", string("The arm of that structure, by its patterns; the first one without it.")),
                    ("expected_revision", revision()),
                ],
                &["file", "from", "at"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "wire.enter",
            "Bring wire into structure",
            "Bring a value into a structure, read there or not: `input total.value at y`",
            "Writes `input total.value at y` in `layout` (spec 11): the notch by which the value `from` enters `structure`, at the height `y` of its left edge, whether or not something inside reads it yet. While nothing does, `check` gives the warning `LC5026`, and the function runs; a node inside then reads the value by its name, wired with `wire.connect` as any other. `from` is named as for `wire.connect`, and an output without a name gets one; a label, a constant and a path are `params.invalid`. The entry of a notch that is there is replaced. A value that the frame around the structure does not see, or whose name every body of the structure binds for itself, is `wire.out_of_scope`; one that depends on what the structure gives, `wire.cycle`. A structure that `layout` cannot name gets a label first. `via` is the route outside, as `wire.route` writes it. `names.wire` gives the wire, which `wire.disconnect` removes while nothing inside reads it.",
            object(
                &[
                    ("file", string(FILE)),
                    ("from", string("The value, as `wire.connect` names it: `gain`, `@12.value`.")),
                    ("structure", string("The structure, as a node: `total`, `#for_node`, `@12`.")),
                    (
                        "y",
                        json!({ "type": "integer", "description": "The height of the notch, in canvas units from the origin of the frame of the structure." }),
                    ),
                    (
                        "via",
                        json!({ "type": "array", "description": "The points of the wire outside, `[x, y]` each, in the frame around the structure; without them, its route is automatic.", "items": { "type": "array", "items": { "type": "integer" }, "minItems": 2, "maxItems": 2 }, "maxItems": 256 }),
                    ),
                    ("expected_revision", revision()),
                ],
                &["file", "from", "structure", "y"],
            ),
            WIRE_ERRORS,
            false,
        ),
        Command {
            id: "history.undo",
            label: "Undo",
            summary: "Undo the last step of the project",
            description: "Undoes the last step of the project, whoever made it, and returns what an editing command returns for the files it restored, with the `author` and the `label` of the step. Called by an agent, it undoes only a step of its own: otherwise `history.not_yours`, which names the author. A file that changed since the step is `file.stale`, and so is a `step` given that is not the last one. Nothing to undo is `history.empty`.",
            params: object(
                &[(
                    "step",
                    integer(
                        "The number of the step meant (`history.list`): another step last is `file.stale`, and nothing changes.",
                        1,
                        MAX_STEP,
                        None,
                    ),
                )],
                &[],
            ),
            result: RESULT,
            errors: HISTORY_ERRORS,
            effects: &[Effect::Files],
            long: false,
            planned: None,
            undoable: false,
            at_once: false,
            direct: true,
            window: false,
        },
        Command {
            id: "history.redo",
            label: "Redo",
            summary: "Redo the last step undone",
            description: "Redoes the last step undone, under the rules of `history.undo`. Called by an agent, it redoes only a step that this agent undid.",
            params: object(&[], &[]),
            result: RESULT,
            errors: HISTORY_ERRORS,
            effects: &[Effect::Files],
            long: false,
            planned: None,
            undoable: false,
            at_once: false,
            direct: false,
            window: false,
        },
        Command {
            id: "history.list",
            label: "List history",
            summary: "List the steps of the history, newest first",
            description: "The steps, newest first, and where undo and redo stand: `{ \"steps\": [{ \"step\", \"author\", \"label\", \"files\", \"time\" }], \"undo\": 42, \"redo\": null, \"truncated\": false }`.",
            params: object(&[("limit", integer("At most this many steps.", 1, 1_000, Some(50)))], &[]),
            result: "a small object: `steps`, `undo`, `redo`",
            errors: &["command.not_enabled", "params.unknown", "params.invalid", "internal"],
            effects: &[],
            long: false,
            planned: None,
            undoable: false,
            at_once: false,
            direct: false,
            window: false,
        },
        Command {
            id: "commands.execute",
            label: "Execute command",
            summary: "Run any command by its id, as its own tool would",
            description: "Runs the command `id` with `params`, as its own tool would: the MCP server reaches through it every command that is not a tool of its own (`commands.list` lists them). It returns what that command returns, and its errors; the author, the journal and the label of the step are that command's. `commands.execute` and `commands.batch` are `params.invalid` here.",
            params: object(
                &[
                    ("id", string("The id of the command: `node.move`.")),
                    ("params", json!({ "type": "object", "description": "Its parameters.", "default": {} })),
                ],
                &["id"],
            ),
            result: "what the command returns",
            errors: &["params.unknown", "params.missing", "params.invalid", "command.unknown", "command.not_enabled", "internal"],
            effects: &[Effect::Files],
            long: false,
            planned: None,
            undoable: false,
            at_once: false,
            direct: true,
            window: false,
        },
        Command {
            id: "commands.batch",
            label: "Run batch",
            summary: "Run editing commands in order, as one step of undo",
            description: "Runs a list of `{ \"id\", \"params\" }` in order, on the texts in memory, written once at the end, as one step of undo. If one fails, nothing is written, and the error gives its `index`. Otherwise it returns, for each command, its `names` and `renamed` (`commands`), and, for all, one `step`, one `files`, and the `diagnostics` and `summary` of one check of the root. It takes the commands that edit but `function.create`, which makes a file, at most 1,000; `expected_revision` is the batch's, judged once before its first command, and its commands take none. In a parameter that names a node or a wire, `$i` names the node that the earlier command `i` named (`names.node`): `{ \"to\": \"$0.a\" }` after a `node.add`. A `wire.route` right after a `wire.connect` that folded its value into an output names the wire by the value it had.",
            params: object(
                &[
                    (
                        "commands",
                        json!({ "type": "array", "description": "The commands, in order: `{ \"id\": \"node.add\", \"params\": { … } }`.", "items": { "type": "object" } }),
                    ),
                    ("label", string("The label of the step; by default, the labels of its commands.")),
                    ("expected_revision", revision()),
                ],
                &["commands"],
            ),
            result: "the result of an edit, with `commands`: the `names` and `renamed` of each",
            errors: &[
                "params.unknown",
                "params.missing",
                "params.invalid",
                "command.unknown",
                "command.not_enabled",
                "path.outside_project",
                "path.not_found",
                "path.invalid",
                "file.unreadable",
                "file.unwritable",
                "file.too_large",
                "file.unparsed",
                "file.stale",
                "edit.unknown",
                "edit.ambiguous",
                "name.taken",
                "name.invalid",
                "wire.occupied",
                "wire.type_mismatch",
                "wire.cycle",
                "wire.out_of_scope",
                "internal",
            ],
            effects: &[Effect::Files],
            long: false,
            planned: None,
            undoable: true,
            at_once: false,
            direct: true,
            window: false,
        },
        editing(
            "node.set_template",
            "Set template",
            "Write the template of a `string.format`",
            "Writes the template of a `string.format` (spec 5.4), a string literal as the text writes it. Each new field gets its named input, unwired; the named argument of each field that is gone goes, with its wire; the others keep their wires, by name. A node that is not a `string.format`, or a template that is not a literal or whose fields do not read, is `params.invalid`.",
            object(
                &[
                    ("file", string(FILE)),
                    ("node", string("The `string.format` node.")),
                    ("template", string("The template, a string literal as the text writes it: `\"{a} and {b}\"`.")),
                    ("expected_revision", revision()),
                ],
                &["file", "node", "template"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "node.set_unit",
            "Set unit",
            "Write the unit of a `core.with_unit` or a `core.unitless`",
            "Writes the unit of a `core.with_unit` or a `core.unitless` (spec 3.3), as the text writes it without its brackets: `V`, `kg/(m*s)`. `null` takes it away, and `check` gives `LC2101`. A text that is no unit is `params.invalid`, with the message of `check`, and so is another node; a unit of another dimension is written, and `check` says so (`LC3005`).",
            object(
                &[
                    ("file", string(FILE)),
                    ("node", string("The `core.with_unit` or `core.unitless` node.")),
                    (
                        "unit",
                        json!({ "type": ["string", "null"], "description": "The unit without its brackets: `V`, `kg/(m*s)`; `null` takes it away." }),
                    ),
                    ("expected_revision", revision()),
                ],
                &["file", "node", "unit"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "node.set_types",
            "Set types",
            "Write the type arguments of a call",
            "Writes the type arguments of a call (spec 3.5): `queue.new<f64[A]>`, `notifier.new<bool>`, `ui.get<T>`, `array.concat<f64>`. A type of a library adds its `use`, and renames a value named after that library. A node that is no call of a generic function, or more types than it has variables, is `params.invalid`; a type that does not read, `params.invalid` with the message of the parser. What the new type does to the wires, `check` says (`LC3001`, `LC3019`).",
            object(
                &[
                    ("file", string(FILE)),
                    ("node", string("The call.")),
                    (
                        "types",
                        json!({ "type": "array", "description": "The types, each as the text writes it: `[\"f64[A]\"]`; `[]` removes them.", "items": { "type": "string" } }),
                    ),
                    ("expected_revision", revision()),
                ],
                &["file", "node", "types"],
            ),
            TYPES_ERRORS,
            false,
        ),
        editing(
            "node.move",
            "Move nodes",
            "Move nodes of one frame by an offset, and fix them",
            "Moves nodes of one frame by `[dx, dy]` and fixes each one. Nodes of several frames are `params.invalid`. A node that the `layout` section cannot name (no name, or a name of several bodies) gets a label first, from the name of its line or of what it calls; `names.nodes` gives the nodes as named after it, and `renamed` each `@N` that became a label.",
            object(
                &[
                    ("file", string(FILE)),
                    ("nodes", names("The nodes to move.")),
                    ("by", position("The offset `[dx, dy]`, in canvas units.")),
                    ("expected_revision", revision()),
                ],
                &["file", "nodes", "by"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "node.place",
            "Place node",
            "Place one node at a position of its frame, and fix it",
            "Places one node at `at` in its frame, and fixes it. A node that the `layout` section cannot name gets a label first, as for `node.move`; `names.node` gives its name.",
            object(
                &[
                    ("file", string(FILE)),
                    ("node", string("The node to place.")),
                    ("at", position("Where to fix the node, `[x, y]` in canvas units.")),
                    ("expected_revision", revision()),
                ],
                &["file", "node", "at"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "node.reframe",
            "Move nodes into another frame",
            "Move nodes of one frame into another frame: out of a structure, into an arm, into a loop",
            "Moves nodes of one frame into the frame that `inside` and `arm` name (the body of the function by default), as `docs/commands.md` 6.7 says, one step. `at` places the first node there, on the grid of 8, and the others as far, each fixed; without it they are free. What crosses an edge is judged as for `wire.connect`: a value the new frame sees is passed in; a value that leaves an arm adds an output to each structure it leaves, that arm yielding it and the other arms a hole; a value that leaves a loop goes out as `through` says for it, by its name (`last`, `collect` or `carry`, or a list, one per loop), and is `wire.out_of_scope` without it. A value that leaves keeps its name outside and takes a suffix inside (`renamed`). A move that would make a structure read its own output is `wire.cycle`; a name of the new frame that hides what a node reads (R-3), and an order wire that would cross an edge, `wire.out_of_scope`; a value of the same name in the new frame, `name.taken`. A structure among the nodes is `params.invalid`. `names.nodes` gives the nodes and `names.outputs` the outputs it adds.",
            object(
                &[
                    ("file", string(FILE)),
                    ("nodes", names("The nodes to move, of one frame.")),
                    ("inside", string("The structure that takes them; by default, the body of the function.")),
                    ("arm", string("The arm of `inside` that takes them, by its patterns; by default, the first.")),
                    ("at", position("Where to fix the first node in its new frame, `[x, y]` in canvas units; without it, the nodes are free.")),
                    (
                        "through",
                        json!({
                            "description": "For each value that would leave a loop, by its name: `last`, `collect` or `carry` for every loop it leaves, or a list, one per loop from the inside out.",
                            "type": "object",
                            "additionalProperties": {
                                "oneOf": [
                                    { "type": "string", "enum": ["last", "collect", "carry"] },
                                    { "type": "array", "items": { "type": "string", "enum": ["last", "collect", "carry"] }, "minItems": 1 }
                                ]
                            }
                        }),
                    ),
                    ("expected_revision", revision()),
                ],
                &["file", "nodes"],
            ),
            REFRAME_ERRORS,
            false,
        ),
        editing(
            "node.set_view",
            "Set node view",
            "Write `view standard` or `view compact` on nodes",
            "Writes `view standard` or `view compact` on each node. With `default`, it removes the line.",
            object(
                &[
                    ("file", string(FILE)),
                    ("nodes", names("The nodes to change.")),
                    (
                        "view",
                        json!({ "type": "string", "description": "The view to write, or `default` to remove it.", "enum": ["standard", "compact", "default"] }),
                    ),
                    ("expected_revision", revision()),
                ],
                &["file", "nodes", "view"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "value.rename",
            "Rename value",
            "Rename a value or a label everywhere in the function",
            "Renames a value or a label (`#close` to `#shut`) everywhere in the function: its readers, its `node` line and its `wire` lines. A name that the function already binds is `name.taken`, and so is the name of an output of the function. A name that is not an identifier, or is a keyword, is `name.invalid`. An input or an output of the function is renamed by `signature.rename`.",
            object(
                &[
                    ("file", string(FILE)),
                    ("value", string("The value or the label to rename.")),
                    ("name", string("Its new name.")),
                    ("expected_revision", revision()),
                ],
                &["file", "value", "name"],
            ),
            NAMING_ERRORS,
            true,
        ),
        editing(
            "constant.set",
            "Set constant value",
            "Write the value of a named constant: `limit = 250 V`",
            imports_its_library!(
                "Writes the value of the named constant `constant`, named as a node (`limit`), in place of the old one. `value` is a constant as `constant.add` reads it; `?` and what does not read as a constant are `params.invalid`. Its type is not judged, since a named constant takes its type at each terminal it reaches (spec 3.4): `check` reports a mismatch. Its name, its wires and its place in `layout` stay; a size that the new value cannot have goes. A node that is not a named constant (a line whose value is a call, a wire or a value read) is `params.invalid`.",
                "constant"
            ),
            object(
                &[
                    ("file", string(FILE)),
                    ("constant", string("The named constant, as a node is named: `limit`, `#lbl`, `@12`.")),
                    ("value", string("The new constant, as a file writes it: `250 V`, `\"MEAS?\"`, `Verdict.Fail`.")),
                    ("expected_revision", revision()),
                ],
                &["file", "constant", "value"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "node.set_label",
            "Set label",
            "Give a label to the node that starts on a line, or replace it",
            "Gives a label (`#close`) to the node that starts on line `line` of the file (from 1, as diagnostics count), or replaces its label. It is the one command that names a node by its line. A line where no node starts is `edit.unknown`.",
            object(
                &[
                    ("file", string(FILE)),
                    ("line", integer("The line where the node starts, from 1.", 1, 4_294_967_295, None)),
                    ("label", string("The label: `#close`.")),
                    ("expected_revision", revision()),
                ],
                &["file", "line", "label"],
            ),
            NAMING_ERRORS,
            false,
        ),
        editing(
            "input.set_constant",
            "Set constant",
            "Write a constant on an input",
            imports_its_library!(
                "Writes a constant on the input (spec 5.1), or a function reference (spec 4): `one` for a function of the same library, when no value of the function bears that name. For an input that is already wired or that holds a constant, and for a constant of a type that the input does not take, `replace` and `accept_mismatch` act as in `wire.connect`. `comments_of` copies the comments of a named constant above the line that holds the input, and leaves that constant: `node.delete` after it takes it away.",
                "constant"
            ),
            object(
                &[
                    ("file", string(FILE)),
                    ("to", string("The input: `sq.b`, `msg.parts.2`, `y.i.1`.")),
                    ("arm", string("The arm of a `yield`, by its patterns: `true`, `_`, `1, 3..=5`.")),
                    ("value", string("The constant, as a file writes it: `240 V`.")),
                    ("replace", boolean("Replace what the input holds.", false)),
                    ("accept_mismatch", boolean("Write a constant of the wrong type anyway.", false)),
                    (
                        "comments_of",
                        string(
                            "A named constant, by its name or its label, whose comments are copied above the line of the input: `limit`, `#settling`.",
                        ),
                    ),
                    ("expected_revision", revision()),
                ],
                &["file", "to", "value"],
            ),
            CONSTANT_ERRORS,
            true,
        ),
        editing(
            "input.clear_constant",
            "Clear constant",
            "Remove the constant of an input",
            "Removes the constant of an input: the input goes back to its default, is unwired, or gets a hole `?`. A constant is never the text `?`: clearing is what writes a hole (`params.invalid`).",
            object(
                &[
                    ("file", string(FILE)),
                    ("to", string("The input: `sq.b`.")),
                    ("arm", string("The arm of a `yield`, by its patterns: `true`, `_`, `1, 3..=5`.")),
                    ("expected_revision", revision()),
                ],
                &["file", "to"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "input.set_element",
            "Set element argument",
            "Name the element passed to an element parameter",
            "Writes the name of an element as the argument of an element parameter (spec 10.1), of a function or of `ui.get` and `ui.set`, in place of what it held: an element of the panel of the function, or an element parameter of the function, which passes it further down. `null` clears it: the argument becomes the hole `?` (`LC2101`). What `check` would then find wrong is `params.invalid`, whose message gives the code: for a function, a name that is neither an element nor a value (`LC2010`), a value or anything else that is no element (`LC5023`), an element of another type (`LC5024`); for `ui.get` and `ui.set`, a name that is no element (`LC2010`), a value included. So is an input that is no element parameter.",
            object(
                &[
                    ("file", string(FILE)),
                    ("to", string("The input: `c.stop`, `g.element`.")),
                    (
                        "element",
                        json!({ "type": ["string", "null"], "description": "The name of the element: `stop_button`; `null` leaves a hole." }),
                    ),
                    ("expected_revision", revision()),
                ],
                &["file", "to", "element"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "input.add_value",
            "Add value",
            "Add holes after the last value of a variadic parameter or the last element of an array",
            "Adds `count` holes `?` after the last value of a variadic parameter (`e3.errs`) or the last element of an array (`k`), the pair of `input.remove_value`: a drag of the bottom edge of the block calls it (notation 2.6). Each hole is `LC2101` until a wire or a constant fills it. Another input is `params.invalid`; an unknown node, `edit.unknown`.",
            object(
                &[
                    ("file", string(FILE)),
                    ("to", string("The variadic parameter, `e3.errs`, or the array, `k`.")),
                    (
                        "count",
                        json!({ "type": "integer", "description": "How many holes.", "minimum": 1, "maximum": crate::edits::MAX_ADDED, "default": 1 }),
                    ),
                    ("expected_revision", revision()),
                ],
                &["file", "to"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "input.remove_value",
            "Remove value",
            "Remove a value of a variadic parameter or an element of an array",
            "Removes a value of a variadic parameter or an element of an array (`msg.parts.2`, `k.1`), with its wire or its constant. The values after it move up one place: this command alone moves them, on purpose.",
            object(&[("file", string(FILE)), ("to", string("The value: `msg.parts.2`, `k.1`.")), ("expected_revision", revision())], &["file", "to"]),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "wire.route",
            "Route wire",
            "Write the points of a wire (`wire … via`)",
            "Writes `wire … via` with the points of `via`, in the frame of the wire (spec 11), in place of the entry it had. A wire is named as `wire.disconnect` names it, `reading -> verdict.a`, a bound of a range by the range alone (`b -> y.i`), the input left out when one wire joins them; also a wire into a structure (`k -> total.k`) or, from inside, to its `next`, `until`, `collect` or `yield` (`stop -> n`), and the notifier of an arm of an `events` (`quit -> h.source.quit`), written `wire quit -> h.quit`. A `yield` that several arms give to one output is named with `arm`, and keeps its automatic route: `params.invalid`. A branch starts at its first point when that point lies on a wire of the same value: its junction, which then follows its trunk after every editing command (notation 2.5). `layout.arrange` with `wires` gives a wire its automatic route back. `value -> ?` is an open wire of that value, whose end stays: with several, `at` says which. `names.wire` gives the wire.",
            object(
                &[
                    ("file", string(FILE)),
                    ("wire", string("The wire: `reading -> verdict.a`, or the open wire `reading -> ?`.")),
                    ("arm", string("The arm of a `yield` that the wire reaches, by its patterns.")),
                    ("at", position(OPEN_END)),
                    (
                        "via",
                        json!({ "type": "array", "description": "The points, `[x, y]` each, in canvas units, in the frame of the wire.", "items": { "type": "array", "items": { "type": "integer" }, "minItems": 2, "maxItems": 2 }, "minItems": 1, "maxItems": 256 }),
                    ),
                    ("expected_revision", revision()),
                ],
                &["file", "wire", "via"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "layout.arrange",
            "Arrange",
            "Remove fixed positions so that the automatic placement arranges them",
            "Removes the entries of what it arranges, and the automatic placement places that again around the rest, which stays fixed. It arranges the `nodes` and the routes of the wires between them, the routes of the `wires`, and the `terminals`. With `inside` (and `arm`), it arranges that branch. With none of these, it arranges the whole function, and `frame size` goes too. The size of a constant goes with its position; an open wire (`value -> ?`) loses its bends and keeps its end.",
            object(
                &[
                    ("file", string(FILE)),
                    ("nodes", names("The nodes to arrange.")),
                    (
                        "wires",
                        json!({ "type": "array", "description": "The wires whose routes to arrange, each as `view.select` names it.", "items": wire_item(), "minItems": 1 }),
                    ),
                    (
                        "terminals",
                        json!({ "type": "array", "description": "The terminals to arrange: `input x`, `output x`, `input total.k` or `output scaled.latest`.", "items": { "type": "string" }, "minItems": 1 }),
                    ),
                    ("inside", string("A structure whose branch to arrange.")),
                    ("arm", string("The arm of that structure, by its patterns.")),
                    ("expected_revision", revision()),
                ],
                &["file"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "frame.resize",
            "Resize frame",
            "Write `frame size (w, h)`, of the function or of a structure",
            "Writes `frame size (w, h)` from `[w, h]`, or with `inside` `frame ys size (w, h)` for that structure (spec 11), measured from the origin of the frame. A size too small for the content is `params.invalid`, and the message gives the smallest size. `size` `null` removes the entry: the size is automatic again (\"Remove the fixed size\"). A structure that the `layout` section cannot name gets a label first, as for `node.move`; `names.nodes` gives its name.",
            object(
                &[
                    ("file", string(FILE)),
                    (
                        "size",
                        json!({ "type": ["array", "null"], "items": { "type": "integer" }, "minItems": 2, "maxItems": 2, "description": "The size `[w, h]`, in canvas units; `null` removes the entry." }),
                    ),
                    ("inside", string("The structure whose frame it sizes; the frame of the function without it.")),
                    ("expected_revision", revision()),
                ],
                &["file", "size"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "node.resize",
            "Resize constant",
            "Write `size (w, h)` on the entry of a named constant that is a text or an array",
            "Writes `node k at (x, y) size (w, h)` (spec 11) from `[w, h]`, for a named constant that is a text or an array, placed where it stands when it has no entry. Another node is `params.invalid`, and so is a size below one line: the message gives the smallest size. `size` `null` removes the size, and the position stays. The size of a structure is `frame.resize`.",
            object(
                &[
                    ("file", string(FILE)),
                    ("node", string("The named constant: `names`, `#lbl`, `@12`.")),
                    (
                        "size",
                        json!({ "type": ["array", "null"], "items": { "type": "integer" }, "minItems": 2, "maxItems": 2, "description": "The size `[w, h]`, in canvas units; `null` removes it." }),
                    ),
                    ("expected_revision", revision()),
                ],
                &["file", "node", "size"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "terminal.move",
            "Move terminal",
            "Write `input x at y`, `output x at y`, `input total.k at y` or `output scaled.latest at y`",
            "Writes `input x at y` or `output x at y` (spec 11), with `y` as given, in place of the entry that the terminal has: the grid of 8 and the 24 units between two terminals are rules of the gesture, and a file that places them closer draws them as written. `input total.k` is the notch by which the outer value `k` enters the structure `total`, `y` from the origin of its frame: a value that does not enter is `edit.unknown`, and `wire.enter` brings one in. `output scaled.latest` is the output `latest` of the structure `scaled`, which a `collect`, a `last` or a `yield` gives, `y` from the origin of its frame too: an output that the structure does not give is `edit.unknown`; a carry, and the error on the bottom line of a `match`, a `handle` or an `events`, have no height of their own and are `params.invalid`. `layout.arrange` with the terminal removes the entry (\"Remove the fixed position\"); `names.terminal` gives the terminal.",
            object(
                &[
                    ("file", string(FILE)),
                    (
                        "terminal",
                        string(
                            "The terminal: `input x` or `output x`, a notch, `input total.k`, or an output of a structure, `output scaled.latest`.",
                        ),
                    ),
                    ("y", json!({ "type": "integer", "description": "Its position, in canvas units." })),
                    ("expected_revision", revision()),
                ],
                &["file", "terminal", "y"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "block.set_terminal",
            "Set block terminal",
            "Write the place of a terminal on the block of a function",
            "Writes the line `side place name` of the `terminals` section (spec 11.2). `terminal` is `input x` or `output x`; `side` is `top`, `left`, `right` or `bottom`; `place` is a number, `last` or `middle`. A terminal has one line: a new place replaces the old one. `null` removes the line, and the section when nothing is left in it. A place outside its side, one that another line holds, the place of `after:` (`top 1`), or a change that would leave another line unable to apply, is `params.invalid`; a place that a terminal holds by default is free, and that terminal takes the first free place.",
            object(
                &[
                    ("file", string(FILE)),
                    ("terminal", string("The terminal: `input x` or `output x`.")),
                    ("side", json!({ "type": "string", "description": "The side of the block.", "enum": ["top", "left", "right", "bottom"] })),
                    (
                        "place",
                        json!({ "type": ["integer", "string", "null"], "description": "A number, `last` or `middle`; `null` removes the line." }),
                    ),
                    ("expected_revision", revision()),
                ],
                &["file", "terminal", "side", "place"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "block.set_size",
            "Set block size",
            "Write the number of places of the block, `top N` and `left N`",
            "Writes `top N` and `left N`; `null` removes one. A size whose places cannot hold the terminals that the section names is `params.invalid`, and the message gives the smallest.",
            object(
                &[
                    ("file", string(FILE)),
                    ("top", places(labcraft_graph::BlockSide::Top)),
                    ("left", places(labcraft_graph::BlockSide::Left)),
                    ("expected_revision", revision()),
                ],
                &["file"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "block.set_band",
            "Set block band",
            "Write the band of the block: hidden, inside or above",
            "Writes `band hidden`, `band inside` or `band above`; `null` removes it, and the function follows the mask of its library.",
            object(
                &[
                    ("file", string(FILE)),
                    (
                        "band",
                        json!({ "type": ["string", "null"], "description": "The band; `null` removes it.", "enum": ["hidden", "inside", "above", null] }),
                    ),
                    ("expected_revision", revision()),
                ],
                &["file", "band"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "block.set_color",
            "Set block color",
            "Write the colour of the band of the block, which tints its body",
            "Writes the line `color \"#RRGGBB\"` of the `terminals` section (spec 11.2): the colour of the band and, without `fill`, the tint of the body; `null` removes it, and the function follows the mask of its library. A colour that is not `#RRGGBB` is `params.invalid`.",
            object(
                &[
                    ("file", string(FILE)),
                    ("color", json!({ "type": ["string", "null"], "description": "The colour, `#RRGGBB`; `null` removes it." })),
                    ("expected_revision", revision()),
                ],
                &["file", "color"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "block.set_fill",
            "Set block fill",
            "Write the fill of the body of the block",
            "Writes the line `fill \"#RRGGBB\"` of the `terminals` section (spec 11.2): the fill of the body, as written, in both themes; `null` removes it. A colour that is not `#RRGGBB` is `params.invalid`.",
            object(
                &[
                    ("file", string(FILE)),
                    ("fill", json!({ "type": ["string", "null"], "description": "The fill, `#RRGGBB`; `null` removes it." })),
                    ("expected_revision", revision()),
                ],
                &["file", "fill"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "block.set_stroke",
            "Set block stroke",
            "Write the colour of the outline of the block",
            "Writes the line `stroke \"#RRGGBB\"` of the `terminals` section (spec 11.2): the colour of the outline, as written, in both themes; `null` removes it. A colour that is not `#RRGGBB` is `params.invalid`.",
            object(
                &[
                    ("file", string(FILE)),
                    ("stroke", json!({ "type": ["string", "null"], "description": "The colour of the outline, `#RRGGBB`; `null` removes it." })),
                    ("expected_revision", revision()),
                ],
                &["file", "stroke"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "block.set_outline",
            "Set block outline",
            "Write the `outline` section of the block",
            "Writes the `outline` section (spec 11.4) from `outline`, its items one per line (`template d`, `template primitive`, or a `path` and its pieces), in canonical form; `null` removes the section, and the block takes the outline of its mask or the ordinary one. Items that do not read, or that break the limits of 11.4, are `params.invalid`; an outline that reads but breaks a guard is written, and `check` gives its warning.",
            object(
                &[
                    ("file", string(FILE)),
                    ("outline", json!({ "type": ["string", "null"], "description": "The items, one per line; `null` removes the section." })),
                    ("expected_revision", revision()),
                ],
                &["file", "outline"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "block.reset",
            "Reset block",
            "Remove the `terminals` and `outline` sections of the block",
            "Removes the `terminals` and `outline` sections: the block goes back to the defaults, with the outline of the mask of its library when it has one.",
            object(&[("file", string(FILE)), ("expected_revision", revision())], &["file"]),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "library.create",
            "New library",
            "Make a library: its folder and its manifest",
            "Makes a library: its folder, with those above it that are missing, and its manifest `labcraft.toml`, with `name` and `version = \"0.1.0\"`. A folder that exists is `path.exists`; the name of a library of LabCraft, or of one of `dependencies`, is `name.taken`. `names.library` gives its name, and `names.folder` its folder. Undo removes the folders it made that hold nothing else. It does not go in a `commands.batch`.",
            object(
                &[
                    ("path", string("The new folder, from the root of the project, written with `/`; its last name is that of the library.")),
                    ("description", string("One sentence that says what the library is for.")),
                    ("expected_revision", revision()),
                ],
                &["path"],
            ),
            MAKING_ERRORS,
            false,
        ),
        Command {
            result: "`{ \"name\", \"folder\", \"file\", \"manifest\", \"text\", \"unread\", \"version\", \"description\", \"license\", \"band\", \"color\", \"copied_from\": { \"path\", \"version\" }, \"functions\": [{ \"name\", \"file\", \"doc\", \"private\", \"reads\", \"outside\": [{ \"function\" or \"type\", \"file\", \"errors\" }] }], \"types\": […], \"uses\": [{ \"library\", \"from\", \"folder\" }], \"used_by\": [{ \"function\" or \"type\", \"file\", \"names\", \"private\" }], \"truncated\" }`",
            ..plain(
                "library.describe",
                "Describe library",
                "Say what a library of the project holds, what it uses and what uses it",
                "Returns what the page of the library in `folder` shows. What its manifest says, `null` for what it does not: `manifest` says whether there is one, `text` is its text, 1 MiB of it at most, `unread` why it does not read, and `copied_from` where a copy comes from, its `path` from the root of the project. Its functions and its types, each with its file, whether it reads, and the first line of its documentation; `outside`, of a private one, lists the files that are not directly in its folder and name it, each with its number of errors (`LC2027`). `uses` gives the libraries that it uses, but for those of the primitives: `from` is `project`, `linked` (a library of `dependencies`), `labcraft`, `lib_path` or `missing`. `used_by` gives the files outside that name something of it, its private names apart. At most 5000 functions and 5000 types, and 200 of each other list, then `truncated`. A folder that is no library is `params.invalid`. It changes nothing.",
                object(
                    &[(
                        "folder",
                        string(
                            "The folder of the library, from the root of the project; `.` for the root, `<linked>/meas` for one of `dependencies`.",
                        ),
                    )],
                    &["folder"],
                ),
                EDIT_ERRORS,
                &[],
            )
        },
        editing(
            "library.set_manifest",
            "Set library manifest",
            "Write the version, the description or the licence of a library",
            "Writes these keys of the manifest of the library in `folder`, and keeps the rest as written, its comments and its order included; `null` removes one, and the manifest goes when nothing is left in it. Makes the manifest when the library has none, with its `name`, but at the root of a project, where a `name` would make a library of it. It does not go in a `commands.batch`.",
            object(
                &[
                    ("folder", string("The folder of the library, from the root of the project.")),
                    ("version", json!({ "type": ["string", "null"], "description": "Three numbers, `1.2.0`; `null` removes it." })),
                    (
                        "description",
                        json!({ "type": ["string", "null"], "description": "One sentence that says what the library is for; `null` removes it." }),
                    ),
                    ("license", json!({ "type": ["string", "null"], "description": "Its licence, `MIT`; `null` removes it." })),
                    ("expected_revision", revision()),
                ],
                &["folder"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "library.set_private",
            "Set private",
            "Keep a function or a type for its library alone, or make it public",
            "Puts a function or a type of the library in the list `private` of its manifest, or takes it out; the key goes with its last name, and the manifest when nothing else is in it. What calls it from outside is not changed: `diagnostics` says so. A name that the library does not have is `params.invalid`, except to take it out. It does not go in a `commands.batch`.",
            object(
                &[
                    ("folder", string("The folder of the library, from the root of the project.")),
                    ("name", string("The function or the type, by its own name: `to_volts`.")),
                    ("private", json!({ "type": "boolean", "description": "Whether only the files of the library can name it." })),
                    ("expected_revision", revision()),
                ],
                &["folder", "name", "private"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "library.rename",
            "Rename library",
            "Rename a library, its folder, and every name written with it",
            "Renames a library of the project: its folder with all it holds, the `name` of its manifest, and every `use` and every name written with it in the project, in one step. A name that `library.create` would refuse is refused as there; one that a file it changes already gives to something else, or that would make a `use` find another library, is `name.taken`, and nothing is written. For the root, a library opened alone whose manifest gives a `name`, the folder keeps its name; a root without one is `params.invalid`. `names.folder` gives its new folder. It does not go in a `commands.batch`.",
            object(
                &[
                    ("folder", string("The folder of the library, from the root of the project; `.` for the root.")),
                    ("name", string("Its new name.")),
                    ("expected_revision", revision()),
                ],
                &["folder", "name"],
            ),
            MAKING_ERRORS,
            false,
        ),
        editing(
            "library.move",
            "Move to library",
            "Move functions and types to another library, every call following",
            "Moves functions and types of one library of the project, at most 256, to another one, in one step: every call, reference and type written in the project gets its new name, with the `use` it needs, and a `use` that nothing needs any more goes. What the files moved leave behind is named from their new place. When a file could no longer name what it uses, since nothing can use a root without a `name`, or since it is private there, or when two libraries would use each other, it is `library.left_behind`, and nothing is written: `needs` gives the files to move too, or none when that would not do. A private function arrives public, and `made_public` says so. With `create`, the folder is a new library, made in the same step as `library.create` makes one. `names.files` gives the new paths. It does not go in a `commands.batch`.",
            object(
                &[
                    (
                        "files",
                        json!({ "type": "array", "items": { "type": "string" }, "description": "The `.lcf` and `.lct` files, all of one library: `[\"read_volts.lcf\", \"to_volts.lcf\"]`." }),
                    ),
                    ("folder", string("The folder of the library where they go, from the root of the project; `.` for the root.")),
                    (
                        "create",
                        json!({ "type": "boolean", "description": "Make the library of `folder`, which must not be there yet.", "default": false }),
                    ),
                    ("expected_revision", revision()),
                ],
                &["files", "folder"],
            ),
            MOVING_ERRORS,
            false,
        ),
        editing(
            "library.add",
            "Add library",
            "Use a library of another folder, by a link or a copy",
            "Uses a library of another folder. With `mode` `link`, its entry joins `dependencies` in the manifest of the project, which is made when there is none, and the library is read where it is; with `copy`, it becomes a folder of the project, with the libraries of other folders that it uses. Nothing is ever written in its folder. A folder that holds no library, or one of the project, is `params.invalid`; a name that the project or LabCraft has, `name.taken`; a library that it uses and that the project does not give it, `library.missing`. From another drive, only a copy. `names.library` gives its name, `names.path` the path written, `names.folder` the folder of the copy and `names.libraries` all that were copied; `left_out` gives the `.toml` files that do not read as simulation files, which a copy leaves. Only the user calls it: an agent gets `agent.not_allowed`. It does not go in a `commands.batch`.",
            object(
                &[
                    ("from", string(FROM)),
                    ("mode", one_of("A link to the library where it is, or a copy in the project.", &["link", "copy"], "link")),
                    ("expected_revision", revision()),
                ],
                &["from"],
            ),
            LINKING_ERRORS,
            false,
        ),
        Command {
            id: "library.look",
            label: "Look at library",
            summary: "Say what a library of another folder holds, and what stops it from being added",
            description: "What the library of a folder outside the project holds, and what `library.add` would do with it, before anything is written. `link` and `copy` each give what the command would: `path` for a link, `folder`, `libraries` and `left_out` for a copy; or its `error`, with its `code` and its `message`. A folder that `library.add` cannot read as a library gives its error here too: `params.invalid` when it holds none, `file.unparsed` when its manifest does not read. `functions` and `types` are those directly in its folder, 5,000 of each at most, then `truncated`; `uses` the libraries that it uses, each with where it comes from: `linked`, `project`, `labcraft`, `lib_path` or `missing`. Only the user calls it: an agent gets `agent.not_allowed`.",
            params: object(
                &[
                    ("from", string(FROM)),
                    (
                        "blocks",
                        super::boolean("The block of each of the first 64 public functions, as `functions.block` draws it, in `block`.", false),
                    ),
                ],
                &["from"],
            ),
            result: "a small object: `name`, `folder`, `version`, `description`, `functions`, `types`, `uses`, `truncated`, `link`, `copy`",
            errors: LOOKING_ERRORS,
            effects: &[],
            long: false,
            planned: None,
            undoable: false,
            at_once: false,
            direct: false,
            window: false,
        },
        editing(
            "library.copy_into_project",
            "Copy into the project",
            "Replace libraries of `dependencies` by copies in the project",
            "Copies libraries of `dependencies` into the project, each in a folder of its name, in one step, with the libraries of other folders that they use; their entries go. The files that use them are not changed. A copy takes the functions, the types, the simulation files and the manifests, byte for byte but the manifest, which says where it comes from in `copied_from`. When another library of `dependencies` uses one that would be copied, it is `name.taken`, and `needs` gives those to copy too. `names.libraries` gives all that were copied, at most 64, and `left_out` the `.toml` files that do not read as simulation files, which a copy leaves. Only the user calls it: an agent gets `agent.not_allowed`. It does not go in a `commands.batch`.",
            object(
                &[("names", names("The libraries, by their names in `dependencies`: `[\"meas\"]`.")), ("expected_revision", revision())],
                &["names"],
            ),
            LINKING_ERRORS,
            false,
        ),
        editing(
            "library.set_folder",
            "Choose another folder",
            "Write another path for a library of `dependencies`",
            "Writes another path for a library of `dependencies`, when its folder moved. The library found there must have the same name (`params.invalid`) and find what it uses, as for `library.add`. `names.path` gives the path written. Only the user calls it: an agent gets `agent.not_allowed`. It does not go in a `commands.batch`.",
            object(&[("name", string(ENTRY)), ("from", string(FROM)), ("expected_revision", revision())], &["name", "from"]),
            LINKING_ERRORS,
            false,
        ),
        editing(
            "library.unlink",
            "Remove the link",
            "Remove a library from `dependencies`",
            "Removes a library from `dependencies`, in the manifest of the project; the table goes with its last entry, and the manifest when nothing else is in it. The files that use the library are not changed: `diagnostics` says which. Nothing changes in the folder of the library. It does not go in a `commands.batch`.",
            object(&[("name", string(ENTRY)), ("expected_revision", revision())], &["name"]),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "library.set_mask",
            "Set library mask",
            "Write fields of the `[mask]` table of a library manifest",
            "Writes these fields of the table `[mask]` of the manifest of the library in `folder` (spec 11.3), and makes the manifest, holding the table alone, when the library has none; `null` removes one, the table when nothing is left in it, and the manifest when nothing else is left in it either. The rest of the manifest, its comments and its order are kept as written. A value that the mask refuses (a colour that is not `#RRGGBB`, a `band` that 11.3 refuses, an `outline` that `block.set_outline` would refuse) is `params.invalid`; `outline` is written as a multi-line literal TOML string.",
            object(
                &[
                    ("folder", string("The folder of the library, from the root of the project.")),
                    (
                        "band",
                        json!({ "type": ["string", "null"], "description": "The text of the band, one line of 64 characters at most; `null` removes it." }),
                    ),
                    (
                        "band_place",
                        json!({ "type": ["string", "null"], "description": "The place of the band; `null` removes it.", "enum": ["hidden", "inside", "above", null] }),
                    ),
                    ("color", json!({ "type": ["string", "null"], "description": "The colour of the band, `#RRGGBB`; `null` removes it." })),
                    ("fill", json!({ "type": ["string", "null"], "description": "The fill of the body, `#RRGGBB`; `null` removes it." })),
                    ("stroke", json!({ "type": ["string", "null"], "description": "The colour of the outline, `#RRGGBB`; `null` removes it." })),
                    ("outline", json!({ "type": ["string", "null"], "description": "The items of the outline, one per line; `null` removes it." })),
                    ("expected_revision", revision()),
                ],
                &["folder"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "panel.add",
            "Add panel element",
            "Add an element to the panel of the function",
            "Adds the item `direction name: kind` to the `panel` section (spec 10), in the order of canonical form (spec 5.2), and with `at` its `element` entry of `layout`, at the nearest point of the grid of 8 (spec 11.5); without it, the element is placed automatically. `name` is by default the kind, numbered when an element, an input or an output has it (`numeric_2`); an element with the name of an input or an output shows it. A kind that the table of spec 10 does not hold, or a direction that it does not take (`LC5020`), is `params.invalid`; so is a `name` given that the element cannot bear (`LC5001`, `LC5002`, `LC5011`, `LC5012`). `names.element` gives its name.",
            object(
                &[
                    ("file", string(FILE)),
                    ("kind", string("The kind of the element, from the table of spec 10: `numeric`, `button`, `chart`…")),
                    (
                        "direction",
                        json!({ "type": "string", "description": "Whether the element is a control or an indicator.", "enum": ["control", "indicator"] }),
                    ),
                    ("name", string("The name of the element; by default, the kind, numbered when taken.")),
                    (
                        "at",
                        position("Where to fix it, `[x, y]` in canvas units from the top-left corner of the panel; placed automatically without it."),
                    ),
                    ("expected_revision", revision()),
                ],
                &["file", "kind", "direction"],
            ),
            NAMING_ERRORS,
            false,
        ),
        editing(
            "panel.delete",
            "Delete panel elements",
            "Remove elements from the panel of the function",
            "Removes the items of the `panel` section and their `element` entries. The `ui.get` and `ui.set` nodes that name an element stay, and `check` gives them `LC2010`; an element with the name of an input or an output leaves the input or the output as it is.",
            object(
                &[("file", string(FILE)), ("elements", names("The elements to remove.")), ("expected_revision", revision())],
                &["file", "elements"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "panel.move",
            "Move panel elements",
            "Move elements of the panel by an offset, and fix them",
            "Moves the elements by about `[dx, dy]` and fixes each one, as `node.move` does: the first one named to the nearest point of the grid of 8, the others by as much. A free element gets its entry at its automatic place, moved; an element keeps its size.",
            object(
                &[
                    ("file", string(FILE)),
                    ("elements", names("The elements to move.")),
                    ("by", position("The offset `[dx, dy]`, in canvas units.")),
                    ("expected_revision", revision()),
                ],
                &["file", "elements", "by"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "panel.free",
            "Free panel elements",
            "Remove the fixed position of elements of the panel",
            "Removes their `element` entries: they are placed automatically again (spec 11.5), at the size of their kind.",
            object(&[("file", string(FILE)), ("elements", names("The elements to free.")), ("expected_revision", revision())], &["file", "elements"]),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "panel.resize",
            "Resize panel element",
            "Write the size of an element of the panel",
            "Writes the `size` of the `element` entry, on the grid of 8, at least the least size of its kind (spec 11.5); `null` removes it, and the element takes the size of its kind. A free element gets its entry at its automatic place.",
            object(
                &[
                    ("file", string(FILE)),
                    ("element", string("The element to resize.")),
                    (
                        "size",
                        json!({ "type": ["array", "null"], "items": { "type": "integer" }, "minItems": 2, "maxItems": 2, "description": "The size `[w, h]`, in canvas units; `null` removes it." }),
                    ),
                    ("expected_revision", revision()),
                ],
                &["file", "element", "size"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "panel.rename",
            "Rename panel element",
            "Rename an element of the panel, and what names it",
            "Renames the element, its entry, and in its function the `ui.get` and `ui.set` nodes and the arguments of element parameters (spec 10.1) that name it, in one step. An element with the name of an input or an output is renamed with it, as `signature.rename` does, its callers included. A name that the element cannot bear (`LC5001`, `LC5002`, `LC5011`, `LC5012`) is `params.invalid`. `names.element` gives its name.",
            object(
                &[
                    ("file", string(FILE)),
                    ("element", string("The element to rename.")),
                    ("name", string("Its new name.")),
                    ("expected_revision", revision()),
                ],
                &["file", "element", "name"],
            ),
            NAMING_ERRORS,
            false,
        ),
        editing(
            "panel.set_kind",
            "Set panel element kind",
            "Change the kind and the direction of an element of the panel",
            "Writes the kind and the direction of the element, and keeps the arguments that the new kind takes. A kind that the table of spec 10 does not hold, a kind that does not show the type that `check` gives the element (`LC5011`, `LC3017`, `LC3001`), or a direction that the kind does not take (`LC5020`) or that the name forbids (`LC5002`), is `params.invalid`, whose message gives the code.",
            object(
                &[
                    ("file", string(FILE)),
                    ("element", string("The element.")),
                    ("kind", string("Its new kind, from the table of spec 10.")),
                    (
                        "direction",
                        json!({ "type": "string", "description": "Its new direction; as it is without it.", "enum": ["control", "indicator"] }),
                    ),
                    ("expected_revision", revision()),
                ],
                &["file", "element", "kind"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "panel.set_argument",
            "Set panel element argument",
            "Write or remove an argument of an element of the panel",
            "Writes `argument: value` in the item, in its place, or last; `value` is a constant as an argument holds it (spec 10): a text as the file writes it (`\"Start\"`, `0.5 V`, `held`), or a JSON integer or boolean; `null` removes it. A constant that names a library that the file does not import adds its `use` (9.2). A `default:` of the wrong type or where none can be (`LC3017`, `LC5012`) and a `mode:` that is not a word of spec 10 (`LC5022`) are `params.invalid`; an argument of how the element looks is written as given, and `check` judges it (`LC5021`).",
            object(
                &[
                    ("file", string(FILE)),
                    ("element", string("The element.")),
                    ("argument", string("The name of the argument: `default`, `label`, `mode`, `format`, `history`…")),
                    (
                        "value",
                        json!({ "type": ["string", "integer", "boolean", "null"], "description": "The value as the file writes it, or a JSON integer or boolean; `null` removes the argument." }),
                    ),
                    ("expected_revision", revision()),
                ],
                &["file", "element", "argument", "value"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "structure.surround",
            "Surround with structure",
            "Put nodes in a new `match`, `handle`, `for`, `loop` or `events`, or make an empty one",
            "Puts the nodes of one frame in a new `match`, `handle`, `for`, `loop` or `events`, as section 9.6 of `docs/commands.md` says, one step: nothing moves on the screen. A `match` and a `handle` need `selector`, a value, and get the arms that make them complete; a `for` needs `over`, an array value or a range (`0..n`); each of them takes `?` instead, a hole to wire afterwards, and a `match` then has the single arm `_`; an `events` needs `arm`, the source of its one arm as the text writes it (`stop`, `voltage(x)`, `timeout 1 s`, `timeout ?`), and gets the nodes in that arm. Otherwise the nodes go into `arm`, by its patterns, or the first. A value made inside and read outside becomes an output that keeps its name, and the value inside takes a suffix (`renamed`); in a loop, a `collect`. With no `nodes`, the structure is empty: it goes `inside` a structure and its `inside_arm`, or in the body of the function, at `at` or placed automatically. `at` with `nodes` is the corner of the structure in their frame, moved up or to the left when it would not hold them, and `size` writes its size, grown when it is too small: `names.at` and `names.size` say what was written. `names.structure` names it and `names.outputs` gives its outputs.",
            object(
                &[
                    ("file", string(FILE)),
                    (
                        "kind",
                        json!({ "type": "string", "description": "The structure to make.", "enum": ["match", "handle", "for", "loop", "events"] }),
                    ),
                    ("nodes", names("The nodes to surround, of one frame; none for an empty structure.")),
                    ("selector", string("The value a `match` or a `handle` looks at, by its name or as `node.output`, or `?`.")),
                    ("over", string("The array or the range a `for` goes over: `readings`, `0..n`, or `?`.")),
                    ("arm", string("The arm that takes the nodes, by its patterns; by default, the first. For an `events`, the source of its arm.")),
                    ("inside", string("For an empty structure: the structure it goes in.")),
                    ("inside_arm", string("For an empty structure: the arm of `inside` it goes in, by its patterns.")),
                    (
                        "at",
                        position(
                            "The top-left corner of the structure, `[x, y]` in units of its frame; by default, where its nodes are, or placed automatically when it is empty.",
                        ),
                    ),
                    ("size", position("The size of the structure, `[w, h]` in canvas units, from its corner; automatic by default.")),
                    ("expected_revision", revision()),
                ],
                &["file", "kind"],
            ),
            WIRE_ERRORS,
            false,
        ),
        editing(
            "structure.add_arm",
            "Add arm",
            "Add an arm to a `match`, a `handle` or an `events`",
            "Adds an arm to a `match`, a `handle` or an `events`, with its patterns as the text writes them (`1, 3..=5`, `io.timeout(err)`), or for an `events` its source (`voltage(x)`, `stop`, `timeout 1 s`, `timeout ?`). Its `yield` gives a hole for each output of the structure; in a structure that gives nothing, it has none. Patterns that an arm has already, or a source that an arm names already, are `params.invalid`.",
            object(
                &[
                    ("file", string(FILE)),
                    ("structure", string("The structure.")),
                    ("patterns", string("The patterns of the arm, as the text writes them.")),
                    ("expected_revision", revision()),
                ],
                &["file", "structure", "patterns"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "structure.set_patterns",
            "Set patterns",
            "Change the patterns of an arm",
            "Changes the patterns of an arm, or the source of an arm of an `events`. `arm` names the arm by its patterns as the text writes them (`_`, not `other`), or by its source (`voltage(x)`, or `voltage` alone).",
            object(
                &[
                    ("file", string(FILE)),
                    ("structure", string("The structure.")),
                    ("arm", string("The arm, by its patterns.")),
                    ("patterns", string("The new patterns.")),
                    ("expected_revision", revision()),
                ],
                &["file", "structure", "arm", "patterns"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "structure.add_carry",
            "Add carry",
            "Add `carry name = initial` to a loop",
            imports_its_library!(
                "Adds `carry name = initial` to a loop (spec 6.2), and its output, numbered when the function has `name` already (`k2`). With `initial` the outer value `name` itself, what read it in the body reads the carry; without that, a `name` that the body reads from outside is `name.taken`. A `name` that the body, a clause or another carry binds always is. Without `initial`, the carry starts from a hole, and then needs `type`. Its `next` has no line until it is wired: `check` says so.",
                "constant"
            ),
            object(
                &[
                    ("file", string(FILE)),
                    ("structure", string("The loop.")),
                    ("name", string("The name of the carry.")),
                    ("initial", string("Its initial value; by default, a hole.")),
                    ("type", string("Its type; by default, that of `initial`.")),
                    ("expected_revision", revision()),
                ],
                &["file", "structure", "name"],
            ),
            PART_ERRORS,
            false,
        ),
        editing(
            "structure.add_clause",
            "Add clause",
            "Add the clause `name in over` to a `for`",
            "Adds the clause `name in over` to a `for`, after its other `in` clauses. `over` is an array value or a range (`0..n`); `name`, by default, comes from the value (`readings` gives `reading`). `names.clause` gives it.",
            object(
                &[
                    ("file", string(FILE)),
                    ("structure", string("The `for`.")),
                    ("over", string("The array value or the range: `0..n`.")),
                    ("name", string("The name of the element; by default, from the value.")),
                    ("expected_revision", revision()),
                ],
                &["file", "structure", "over"],
            ),
            PART_ERRORS,
            false,
        ),
        editing(
            "structure.add_collect",
            "Add collect",
            "Add `collect value` to a loop",
            imports_its_library!(
                "Adds `collect value` to a loop, and its output, at the height `y` of its right edge when it is given (`output scaled.all at y`).",
                "constant"
            ),
            object(
                &[
                    ("file", string(FILE)),
                    ("structure", string("The loop.")),
                    ("value", string("The value to collect, a constant, or `?`, a hole that a wire fills later.")),
                    ("name", string("The name of the output; by default, from the value.")),
                    ("y", height_of_the_output()),
                    ("expected_revision", revision()),
                ],
                &["file", "structure", "value"],
            ),
            PART_ERRORS,
            false,
        ),
        editing(
            "structure.add_last",
            "Add last",
            "Add `last value` to a loop",
            imports_its_library!(
                "Adds `last value` to a loop, and its output: the value at the last iteration, which needs no initial value. `y`, as for `structure.add_collect`, is its height.",
                "constant"
            ),
            object(
                &[
                    ("file", string(FILE)),
                    ("structure", string("The loop.")),
                    ("value", string("The value whose last one the loop gives, a constant, or `?`, a hole that a wire fills later.")),
                    ("name", string("The name of the output; by default, from the value.")),
                    ("y", height_of_the_output()),
                    ("expected_revision", revision()),
                ],
                &["file", "structure", "value"],
            ),
            PART_ERRORS,
            false,
        ),
        editing(
            "structure.add_until",
            "Add until",
            "Add `until value` to a `for`",
            "Adds `until value` to a `for` (spec 6.2), at the end of its body: the `for` then stops after the iteration where `value` is true. `value` is a value that the body sees, or a hole until it is wired. A `loop`, which has its `until` already, a `for` that has one, and a `for parallel` are `params.invalid`. `structure.remove_part` with `until` takes it away again.",
            object(
                &[
                    ("file", string(FILE)),
                    ("structure", string("The `for`.")),
                    ("value", string("The condition, a `bool` that the body sees; by default, a hole.")),
                    ("expected_revision", revision()),
                ],
                &["file", "structure"],
            ),
            UNTIL_ERRORS,
            false,
        ),
        editing(
            "structure.add_yield",
            "Add yield",
            "Add an output to a `match`, a `handle` or an `events`, that one arm yields",
            imports_its_library!(
                "Adds an output to a `match`, a `handle` or an `events` (spec 6.1), after the others: the arm `arm`, by its patterns as the text writes them (`_`, not `other`), yields `value`, and the other arms yield a hole for it, as a wire out of an arm does. On a structure that gives nothing (`_ = match …`), it is its first output. `value` is a value that the arm sees, a constant, or `?`, a hole in that arm too; one that the structure makes, or that depends on it, is `wire.cycle`, and one that a name of the arm hides `wire.out_of_scope`. The output is named after the value, or `name`; a name the function already has is `name.taken`. A structure that is not a `match`, a `handle` or an `events` is `params.invalid`, and an arm it does not have `edit.unknown`. `y` is its height, in tabs; an `error` that is the first one of the structure stays on the bottom line and takes none (`params.invalid`). `names.output` gives its output.",
                "constant"
            ),
            object(
                &[
                    ("file", string(FILE)),
                    ("structure", string("The `match` or the `handle`.")),
                    ("arm", string("The arm that yields the value, by its patterns: `true`, `_`, `1, 3..=5`.")),
                    ("value", string("The value that the arm yields, a constant, or `?`, a hole.")),
                    ("name", string("The name of the output; by default, from the value.")),
                    ("y", height_of_the_output()),
                    ("expected_revision", revision()),
                ],
                &["file", "structure", "arm", "value"],
            ),
            YIELD_ERRORS,
            false,
        ),
        editing(
            "structure.remove_part",
            "Remove part",
            "Remove an arm, a carry, a clause, a collect, a last, an output or the until of a structure",
            "Removes one part of a structure, with what it holds. `part` is an arm (by its patterns, by its source for an `events`), `carry x`, `in x`, `collect y`, `last y`, `yield y` (`y` is an output of a `match`, a `handle` or an `events`), or `until` of a `for`, which a `loop` keeps. The inputs that it fed become unwired, or get a hole. The last arm of a `match`, `handle` or `events` and the last clause of a `for` are `params.invalid`: delete the structure.",
            object(
                &[
                    ("file", string(FILE)),
                    ("structure", string("The structure.")),
                    ("part", string("The part: an arm by its patterns, `carry x`, `in x`, `collect y`, `last y`, `yield y` or `until`.")),
                    ("expected_revision", revision()),
                ],
                &["file", "structure", "part"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "structure.set_passage",
            "Set passage",
            "Make a carry, a collect or a last of a loop another of the three",
            "Changes how a loop takes one value out: `part` (`carry x`, `collect y` or `last y`) becomes a `carry`, a `collect` or a `last`, its output and what reads it kept. A carry that the body reads becomes neither; a `for parallel` takes no carry.",
            object(
                &[
                    ("file", string(FILE)),
                    ("structure", string("The loop.")),
                    ("part", string("The part: `carry x`, `collect y` or `last y`.")),
                    ("to", json!({ "type": "string", "description": "What it becomes.", "enum": ["carry", "collect", "last"] })),
                    ("expected_revision", revision()),
                ],
                &["file", "structure", "part", "to"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "structure.inline_carry",
            "Inline carry",
            "Make a carry of a loop the value it starts from",
            "The way back of a carry: what read the carry in the body reads its initial value, and a constant becomes a line before the loop that they read, named as the carry was, or numbered (`s2`). The carry, its `next` and its output go; a node that binds `next x` itself binds a value named after the carry, and what read the output outside becomes unwired, or gets a hole. A carry that starts from a hole, one that starts from a constant and writes its type (`carry n: f64 = 1`), which a named constant cannot keep, or one read where the body binds another value of the name of its initial value (R-3), is `params.invalid`. `names.value` gives the line of a constant.",
            object(
                &[
                    ("file", string(FILE)),
                    ("structure", string("The loop.")),
                    ("carry", string("The name of the carry.")),
                    ("expected_revision", revision()),
                ],
                &["file", "structure", "carry"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "structure.set_carry_type",
            "Set carry type",
            "Write, change or remove the type of a carry",
            "Writes `type` on the line of the carry (`carry k: f64 = 0`), or, without `type`, removes it, the carry then having the type of its initial value (spec 6.2). Its `next`, its readers and its output stay wired: `check` judges what the new type does to them. A carry that starts from a hole keeps its type (`params.invalid`). A `type` of a library adds its `use`.",
            object(
                &[
                    ("file", string(FILE)),
                    ("structure", string("The loop.")),
                    ("carry", string("The name of the carry.")),
                    ("type", string("The type, as the text writes it (`f64[V]`); without it, the carry writes none.")),
                    ("expected_revision", revision()),
                ],
                &["file", "structure", "carry"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "structure.set_option",
            "Set option",
            "Turn `continue_on_error` or `parallel` on or off",
            "Turns `continue_on_error` of a `loop` (spec 6.3) or `parallel` of a `for` (spec 6.2) on or off.",
            object(
                &[
                    ("file", string(FILE)),
                    ("structure", string("The structure.")),
                    ("option", json!({ "type": "string", "description": "The option.", "enum": ["continue_on_error", "parallel"] })),
                    ("on", json!({ "type": "boolean", "description": "Whether the option is on." })),
                    ("expected_revision", revision()),
                ],
                &["file", "structure", "option", "on"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "function.create",
            "New function",
            "Write a new function, `fn name() -> () {}`",
            "Writes a new function, `fn name() -> () {}`, named after its file (R-22). An existing file is `path.exists`; a name of a library that any file of its library imports is `name.taken` (R-1).",
            object(
                &[
                    ("path", string("The new `.lcf`, from the root of the project, written with `/`.")),
                    ("doc", string("Its documentation comment.")),
                    ("expected_revision", revision()),
                ],
                &["path"],
            ),
            MAKING_ERRORS,
            false,
        ),
        editing(
            "function.extract",
            "Make function from selection",
            "Move nodes into a new function, and put a call to it in their place",
            "Moves the nodes, of one frame, into a new function `name`, in a new `.lcf` in the folder of `file`, and puts a call to it in their place, one step over both files, as section 9.8 of `docs/commands.md` says. What the nodes read from outside becomes its inputs, what they give outside its outputs, named as the values, so that nothing outside changes; one error that enters and one that leaves become its `err`. The call stands where the nodes were. `names.function`, `names.file` and `names.node` give what it made. It does not go in a `commands.batch`.",
            object(
                &[
                    ("file", string(FILE)),
                    ("nodes", names("The nodes to move, of one frame.")),
                    ("name", string("The name of the new function, which names its file.")),
                    ("expected_revision", revision()),
                ],
                &["file", "nodes", "name"],
            ),
            EXTRACT_ERRORS,
            false,
        ),
        editing(
            "function.rename",
            "Rename function",
            "Rename a function and its file, and every call to it",
            "Renames the function and its file, in its folder. It updates every call and every reference to it in the project, in the same step; `names.file` gives the new file. It does not go in a `commands.batch`.",
            object(&[("file", string(FILE)), ("name", string("Its new name.")), ("expected_revision", revision())], &["file", "name"]),
            MAKING_ERRORS,
            false,
        ),
        editing(
            "function.set_doc",
            "Set documentation",
            "Write the documentation comment of a function",
            "Writes the documentation comment (`///`); an empty text removes it.",
            object(
                &[("file", string(FILE)), ("doc", string("The documentation; empty removes it.")), ("expected_revision", revision())],
                &["file", "doc"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "signature.add",
            "Add terminal",
            "Add an input or an output to a function",
            imports_its_library!(
                "Adds an input (`input x`) or an output (`output x`). A `type` written `element T` makes the input an element parameter (spec 10.1), which has no default; an output never is one. Callers are not changed: a new required input gives each of them `LC2101`. An output named like a value that a line of the body binds is given by that line.",
                "default"
            ),
            object(
                &[
                    ("file", string(FILE)),
                    ("terminal", string("The terminal: `input x` or `output x`.")),
                    ("type", string("Its type: `f64[V]`, or `element bool` for an element parameter.")),
                    ("default", string("Its default value, for an input; without it, the input is required.")),
                    ("position", integer("Its position among the terminals; by default, the last, before `err`.", 0, 1_000, None)),
                    ("expected_revision", revision()),
                ],
                &["file", "terminal", "type"],
            ),
            NAMING_ERRORS,
            false,
        ),
        editing(
            "signature.remove",
            "Remove terminal",
            "Remove an input or an output of a function, and its wires",
            "Removes an input or an output, and its wires in the body: what read the input becomes unwired or gets a hole, and its entry of `layout` and its line of `terminals`. Callers are not changed: `check` shows each of them.",
            object(
                &[("file", string(FILE)), ("terminal", string("The terminal: `input x` or `output x`.")), ("expected_revision", revision())],
                &["file", "terminal"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "signature.rename",
            "Rename terminal",
            "Rename an input or an output, and the calls that name it",
            "Renames an input or an output in the body, in `layout`, in the line of `terminals` that names it, and in the element of the panel that shows it (a `control` for an input, an `indicator` for an output), as `panel.rename` renames it. It also updates the calls that name it in the project (`high: 250 V`), and their `wire` entries (`wire x -> c.high`), in the same step.",
            object(
                &[
                    ("file", string(FILE)),
                    ("terminal", string("The terminal: `input x` or `output x`.")),
                    ("name", string("Its new name.")),
                    ("expected_revision", revision()),
                ],
                &["file", "terminal", "name"],
            ),
            NAMING_ERRORS,
            false,
        ),
        editing(
            "signature.set_type",
            "Set terminal type",
            "Change the type of an input or an output",
            "Changes the type of an input or an output; `check` judges the wires that it reaches. `element T` makes an input an element parameter (spec 10.1), `T` a value parameter again; an input with a default or variadic, and an output, never is one. Neither the body nor the callers change: `check` judges them.",
            object(
                &[
                    ("file", string(FILE)),
                    ("terminal", string("The terminal: `input x` or `output x`.")),
                    ("type", string("Its new type: `f64[V]`, or `element bool` for an element parameter.")),
                    ("expected_revision", revision()),
                ],
                &["file", "terminal", "type"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "signature.update_readers",
            "Update readers of an input",
            "Make the body read an input as its type now says",
            "Makes the body read an input as its type says, once `signature.set_type` changed its kind. For an element parameter, it adds one node, `reading_now = ui.get(reading)`, and what reads the input as a value reads that node: `names.node` gives its name. For a value, it takes the nodes `ui.get` of that input out, and what read them reads the input. A body that reads the input as its type says is left as it is.",
            object(
                &[("file", string(FILE)), ("terminal", string("The input: `input x`.")), ("expected_revision", revision())],
                &["file", "terminal"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "signature.set_default",
            "Set terminal default",
            "Set the default value of an input",
            imports_its_library!("Sets the default value of an input (a constant, spec 4); `null` makes the input required.", "default"),
            object(
                &[
                    ("file", string(FILE)),
                    ("terminal", string("The input: `input x`.")),
                    (
                        "default",
                        json!({ "type": ["string", "null"], "description": "The constant, as a file writes it; `null` makes the input required." }),
                    ),
                    ("expected_revision", revision()),
                ],
                &["file", "terminal", "default"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "signature.set_doc",
            "Set terminal description",
            "Write the description of an input or an output",
            "Writes the description of an input or an output (`///` before it), which `functions.list` gives with `docs`; an empty text removes it.",
            object(
                &[
                    ("file", string(FILE)),
                    ("terminal", string("The terminal: `input x` or `output x`.")),
                    ("doc", string("The description; empty removes it.")),
                    ("expected_revision", revision()),
                ],
                &["file", "terminal", "doc"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "type.create",
            "New type",
            "Write a new `.lct`: `type Name = definition`",
            "Writes a new `.lct`: `type Name = definition`, named after its file (R-22). `definition` is a type in text (spec 3.2); one that does not read is `params.invalid`, with why. An existing file is `path.exists`. It does not go in a `commands.batch`.",
            object(
                &[
                    ("path", string("The new `.lct`, from the root of the project, written with `/`.")),
                    ("definition", string("The type, in text.")),
                    ("doc", string("Its documentation comment.")),
                    ("expected_revision", revision()),
                ],
                &["path", "definition"],
            ),
            MAKING_ERRORS,
            false,
        ),
        editing(
            "type.rename",
            "Rename type",
            "Rename a type and its file, and every use of it",
            "Renames the type and its file, in its folder, and every use of it in the project (signatures, other types, constructions, variants), in the same step; `names.file` gives the new file. It does not go in a `commands.batch`.",
            object(&[("file", string(TYPE_FILE)), ("name", string("Its new name.")), ("expected_revision", revision())], &["file", "name"]),
            MAKING_ERRORS,
            false,
        ),
        editing(
            "type.add_member",
            "Add member",
            "Add a field to a struct, or a variant to an enumeration",
            "Adds a field to a struct, of `type`, or a variant to an enumeration, with the types of its `values` when it holds some. A member of that name is `name.taken`. What uses the type is not changed: a construction lacks the field, a `match` the variant, and `check` says so. A type of a library that the file does not import adds its `use`.",
            object(
                &[
                    ("file", string(TYPE_FILE)),
                    ("name", string("The name of the new field or variant.")),
                    ("type", string("The type of a field, its unit included: `f64[V]`. A struct needs it, and an enumeration takes none.")),
                    (
                        "values",
                        value_types("The types of the values that a variant holds, each as the text writes it: `[\"f64[V]\"]`; without it, none."),
                    ),
                    ("position", integer("Its position among the members, from 0; by default, the last.", 0, MAX_POSITION, None)),
                    ("expected_revision", revision()),
                ],
                &["file", "name"],
            ),
            NAMING_ERRORS,
            false,
        ),
        Command {
            result: "the result of an edit, and `unresolved`, `[{ \"file\", \"line\" }]`: the places left as written, whose type nothing tells",
            ..editing(
                "type.rename_member",
                "Rename member",
                "Rename a field or a variant, and every use of it",
                "Renames a field or a variant, and every use of it in the project in the same step: paths (`bench.source.limit`), constructions, constants and patterns, and the `wire` entries that end at the field of a construction. `files` lists what changed. What names the member after a value whose type nothing tells stays as written, and `unresolved` lists it, each its file and its line after the step, 200 at most. A member of that name is `name.taken`; a type that has an error, or that holds a type with one, whose uses cannot be found, is `params.invalid`; a `.lcf` that does not parse and writes the name of the member is `file.unparsed`.",
                object(
                    &[
                        ("file", string(TYPE_FILE)),
                        ("member", string("The field or the variant, by its name.")),
                        ("name", string("Its new name.")),
                        ("expected_revision", revision()),
                    ],
                    &["file", "member", "name"],
                ),
                NAMING_ERRORS,
                false,
            )
        },
        editing(
            "type.set_member",
            "Set member type",
            "Change the type of a field, or the types of the values of a variant",
            "Changes the type of a field, its unit included, or the types of the values of a variant (`[]` for none). The uses are not changed: `check` says which no longer fit. A type of a library that the file does not import adds its `use`.",
            object(
                &[
                    ("file", string(TYPE_FILE)),
                    ("member", string("The field or the variant, by its name.")),
                    ("type", string("The new type of a field: `f64[V]`.")),
                    ("values", value_types("The types of the values of a variant, each as the text writes it; `[]` for none.")),
                    ("expected_revision", revision()),
                ],
                &["file", "member"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "type.move_member",
            "Move member",
            "Move a field or a variant to a position",
            "Moves a field or a variant, with its comments, to a position, from 0: its place after the command.",
            object(
                &[
                    ("file", string(TYPE_FILE)),
                    ("member", string("The field or the variant, by its name.")),
                    ("position", integer("Its position among the members, from 0.", 0, MAX_POSITION, None)),
                    ("expected_revision", revision()),
                ],
                &["file", "member", "position"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "type.remove_member",
            "Remove member",
            "Remove a field or a variant; its uses stay as written",
            "Removes a field or a variant. Its uses stay as written, and `check` says which are unknown. The last variant of an enumeration is `params.invalid`, and so is the last field of a struct.",
            object(
                &[("file", string(TYPE_FILE)), ("member", string("The field or the variant, by its name.")), ("expected_revision", revision())],
                &["file", "member"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "type.set_alias",
            "Set alias",
            "Change the type that an alias names",
            "Changes the type that an alias names. A struct or an enumeration is `params.invalid`, as the type of the file and as the new type. A type of a library that the file does not import adds its `use`.",
            object(
                &[
                    ("file", string(TYPE_FILE)),
                    ("type", string("The type that the alias names now: `f64[V]`, `visa.Session`.")),
                    ("expected_revision", revision()),
                ],
                &["file", "type"],
            ),
            EDIT_ERRORS,
            false,
        ),
        editing(
            "type.set_doc",
            "Set type documentation",
            "Write the documentation comment of a type",
            "Writes the documentation of a type (`///`), as `function.set_doc` writes that of a function; an empty text removes it.",
            object(
                &[("file", string(TYPE_FILE)), ("doc", string("The documentation; empty removes it.")), ("expected_revision", revision())],
                &["file", "doc"],
            ),
            EDIT_ERRORS,
            false,
        ),
        Command {
            result: "`{ \"uses\": [{ \"function\" or \"type\", \"file\", \"node\", \"value\", \"terminal\" or \"element\", \"line\" }], \"unresolved\": [{ \"file\", \"line\" }], \"unread\": [file], \"truncated\" }`",
            ..plain(
                "type.uses",
                "Type uses",
                "List where a type, or one of its members, is used in the project",
                "Returns where a type, or one of its members, is used in the project: each function, its file and the node, 200 at most, then `truncated`. Each node comes once, named as an editing command names it, `@N` when its name does not tell it apart; `value` takes the place of `node` for a line that reads a field and draws no node (`k = step.low`), `terminal` (`input x`) or `element` for a use in the signature or in the panel, and an entry with `type` is another type that names it. `line` is where it starts in the file. A type of a shipped library is taken too, `<labcraft>/visa/Session.lct`. With `member`, `unresolved` lists the lines that name it after a value whose type nothing tells; `unread` lists the programs that do not read, whose uses are not known: 200 at most of each, then `truncated`. A type of the project that has an error, or that holds a type with one, is `params.invalid`. It changes nothing.",
                object(
                    &[
                        (
                            "file",
                            string("The `.lct` of the type, of the project, of a shipped library or of one of `dependencies`, written with `/`."),
                        ),
                        ("member", string("One of its fields or variants; without it, every use of the type.")),
                    ],
                    &["file"],
                ),
                EDIT_ERRORS,
                &[],
            )
        },
        Command {
            result: "`{ \"text\": … }`, the nodes as the text of a function `clipboard`",
            ..plain(
                "fragment.copy",
                "Copy fragment",
                "Return nodes as text, in canonical form; writes nothing",
                "Returns `{ \"text\": … }`, the nodes as the text of a function `clipboard`, in canonical form, with the `use` they need, the wires between them and their `layout` entries counted from the top-left corner of the selection. An input wired from outside is left out, or gets a hole. A line that gives an output takes a suffix when an arm of the copy waits on the input of its name. Writes nothing, and is not a step of history. `file` can be one of a shipped library, `<labcraft>/scpi/query_f64.lcf`, which no command edits. Nodes of several frames are `params.invalid`. A text above 4 MiB is `file.too_large`, never cut.",
                object(&[("file", string(FILE)), ("nodes", names("The nodes to copy."))], &["file", "nodes"]),
                EDIT_ERRORS,
                &[],
            )
        },
        editing(
            "fragment.paste",
            "Paste fragment",
            "Put the body of a function text into the frame",
            "Puts the body of the function that `text` holds into the frame, its top-left corner at `at`, each node that has a `node … at` entry fixed. Of its `layout` section, only the `node` and `wire` entries are taken. It adds the `use` that the file then needs. A name already taken in the function, or that a value cannot have (that of a library that the file or `text` imports, of a type of the library of the file, of an element), gets a suffix, and `renamed` lists them. A `text` that does not parse, or holds no function, is `params.invalid`; above 4 MiB, `file.too_large`. `names.nodes` gives the names of the nodes pasted.",
            object(
                &[
                    ("file", string(FILE)),
                    ("text", string("The text of a function, as `fragment.copy` returns it.")),
                    ("at", position("Where the top-left corner goes, `[x, y]` in canvas units.")),
                    ("inside", string("A structure, for a paste inside it.")),
                    ("arm", string("The arm of that structure, by its patterns; by default, the first.")),
                    ("expected_revision", revision()),
                ],
                &["file", "text", "at"],
            ),
            EDIT_ERRORS,
            false,
        ),
        plain(
            "settings.get",
            "Get settings",
            "Read the settings, with where each comes from",
            "Returns `{ \"settings\": [{ \"key\", \"value\", \"from\", \"project\" }] }`; `from` is `project`, `user` or `default`, and `project` says whether a project may hold the key. Without `key`, it returns all of them.",
            object(&[("key", string("The key of one setting; without it, all."))], &[]),
            SETTINGS_ERRORS,
            &[],
        ),
        Command {
            result: "`{ \"before\": …, \"scope\": \"user\" }`",
            ..plain(
                "settings.set",
                "Set setting",
                "Write a setting in the store of the user or of the project",
                "Writes the setting in the store of the user or of the project, and returns what that store held, `null` for nothing. `value: null` takes the key out of the store: the other store or the default gives it again. A setting is not a program, so this is not a step of history. An unknown key, a value of the wrong type, or `scope: \"project\"` for a key that a project may not hold, is `params.invalid`.",
                object(
                    &[
                        ("key", string("The key of the setting, `group.name` (`editor.drag_pans`).")),
                        ("value", json!({ "description": "Its value; `null` takes the key out of the store." })),
                        ("scope", one_of("Where to write it.", &["user", "project"], "user")),
                    ],
                    &["key", "value"],
                ),
                SETTINGS_ERRORS,
                &[Effect::Files],
            )
        },
        Command {
            effects: &[Effect::Files],
            ..window(
                "project.new",
                "New project…",
                "Make a folder with `main.lcf`, and open it",
                "Makes the folder with `main.lcf` (`fn main() -> () {}`), and opens it with `main` shown. A folder that exists and is not empty is `path.exists`.",
                object(&[("folder", string("The folder to make, anywhere on the computer."))], &["folder"]),
                PROJECT_ERRORS,
            )
        },
        window(
            "project.open",
            "Open folder…",
            "Open a folder as a project",
            "Opens the folder as a project: in this window when it shows the start page, in a new window otherwise.",
            object(&[("folder", string("The folder to open, anywhere on the computer."))], &["folder"]),
            PROJECT_ERRORS,
        ),
        window(
            "project.download",
            "Download",
            "Save the project held in memory as a zip",
            "Saves the project as a zip, `NAME.zip`, written from the files that the session holds: on the web page, which holds the project in memory. In the desktop app, whose files are on the disk, the window says so and saves nothing. A project past the limits of a zip without zip64 is `file.too_large`, a path that cannot name an entry `path.invalid`.",
            object(&[], &[]),
            DOWNLOAD_ERRORS,
        ),
        Command {
            direct: true,
            result: "`{ \"windows\", \"operator\", \"gesture\", \"truncated\" }`: the tabs, the selection and the zoom of each window, and the gesture of the user",
            ..window(
                "view.get_state",
                "Get view state",
                "Return the tabs, the selection and the zoom of the windows, and the gesture of the user",
                "Returns `{ \"windows\": [{ \"tabs\", \"shown\", \"selection\", \"zoom\" }], \"gesture\", \"truncated\": false }`: for each window of the project, its tabs (the function, its file, its view and the second view of a split), the index of the tab shown, the selection of the tab shown as the editing commands name it, and the zoom; the gesture of the user in progress (`rectangle`, `move`, `wire`, `route`, `resize`, `field`) or `null`: meanwhile an editing command of an agent waits for its end, at most 30 s, then is `gesture.busy`. It is the one command of the window that an attached agent may call.",
                object(&[], &[]),
                WINDOW_ERRORS,
            )
        },
        window(
            "view.select",
            "Select",
            "Set the selection of the window that shows a function",
            "Sets the selection of the window that shows the function, which `view.get_state` returns; all empty clears it. The function is the one shown, else `params.invalid`; each name names what it has, as an editing command names it (`#close`, `x -> s.b`, `input x`, an element of the panel by its name), else `edit.unknown`; a `yield` that two arms give to one output is `{ \"wire\": \"got -> kept\", \"arm\": \"voltage(v)\" }`, as `view.get_state` returns it. The window calls it on each click and rectangle of selection.",
            object(
                &[
                    ("function", string("The function shown.")),
                    ("nodes", json!({ "type": "array", "description": "The nodes selected.", "items": { "type": "string" } })),
                    ("wires", json!({ "type": "array", "description": "The wires selected.", "items": wire_item() })),
                    ("terminals", json!({ "type": "array", "description": "The terminals selected.", "items": { "type": "string" } })),
                    (
                        "elements",
                        json!({ "type": "array", "description": "The elements of the panel selected, by name.", "items": { "type": "string" } }),
                    ),
                ],
                &["function"],
            ),
            SELECT_ERRORS,
        ),
        window(
            "view.set_view",
            "Set view",
            "Show a function with a view, and a second one beside it",
            "Shows the function in its tab with that view, and with `split` the second view beside it: `text` with `diagram`, `block` or `panel`, or `panel` with `diagram`. The tab of a type, named by its `file`, has `type`, its form, and `text`, and that of a library, named by its manifest, `page` and `text`, without a split: another view, or a split, is `params.invalid`. `panel` shows the front panel, alone or with `diagram` or `text`; another pair is `params.invalid`. `divider` places the line between the two views, as a drag of it does. Returns `{ \"before\" }`: the `view`, `split` and `divider` the tab had.",
            object(
                &[
                    ("function", string("The function, or `file`.")),
                    ("file", string("The `.lcf`, the `.lct` or the `labcraft.toml` of the tab, in place of `function`.")),
                    ("view", json!({ "type": "string", "description": "The view.", "enum": ["diagram", "text", "block", "panel", "type", "page"] })),
                    (
                        "split",
                        json!({ "type": ["string", "null"], "description": "The second view, beside the first; `null` for none.", "enum": ["diagram", "text", "block", "panel", null], "default": null }),
                    ),
                    (
                        "divider",
                        json!({ "type": "number", "description": "With `split`: the share of the tab given to the first view, above 0 and below 1; `0.5` for the halves. Without it, the same split keeps its line and another one starts at the halves." }),
                    ),
                ],
                &["view"],
            ),
            WINDOW_ERRORS,
        ),
        window(
            "view.close_function",
            "Close the tab",
            "Close the tab of a function, of a type or of a library",
            "Closes the tab of the function, or of the type or the library of `file`; when it was shown, the next tab is shown, else the one before it. Returns `{ \"shown\" }`, the function shown after, `null` for the start page, a type or a library.",
            object(
                &[
                    ("function", string("The function whose tab is open, or `file`.")),
                    ("file", string("The `.lcf`, the `.lct` or the `labcraft.toml` of the tab.")),
                ],
                &[],
            ),
            WINDOW_ERRORS,
        ),
        window(
            "view.close_others",
            "Close others",
            "Close the other tabs of the window of the project",
            "Closes every tab of the window of the project but that of the function, or of the type of `file`, which is shown when the tab shown was closed; the detached windows stay. Returns `{ \"shown\" }`.",
            object(
                &[
                    ("function", string("The function whose tab is kept, or `file`.")),
                    ("file", string("The `.lcf`, the `.lct` or the `labcraft.toml` of the tab kept.")),
                ],
                &[],
            ),
            WINDOW_ERRORS,
        ),
        window(
            "view.close_to_the_right",
            "Close to the right",
            "Close the tabs after a tab of the window of the project",
            "Closes the tabs of the window of the project after that of the function, or of the type of `file`, which is shown when the tab shown was closed; the detached windows stay. Returns `{ \"shown\" }`.",
            object(
                &[
                    ("function", string("The function whose tab ends the tabs kept, or `file`.")),
                    ("file", string("The `.lcf` or the `.lct` of that tab.")),
                ],
                &[],
            ),
            WINDOW_ERRORS,
        ),
        window(
            "view.close_all",
            "Close all",
            "Close every tab of the window of the project",
            "Closes every tab of the window of the project, whose centre is then empty; the start page, which is the window's own, closes when the window runs the command. The detached windows stay. Returns `{ \"shown\" }`.",
            object(&[], &[]),
            WINDOW_ERRORS,
        ),
        window(
            "view.move_tab",
            "Move tab",
            "Move a tab of the window of the project to another place among its tabs",
            "Moves the tab of the function, or of the type of `file`, to the place `to` among the tabs of the window of the project, the first being 0, as a drag of its title does; the tabs between move by one. Returns `{ \"before\" }`, the place it had.",
            object(
                &[
                    ("function", string("The function whose tab moves, or `file`.")),
                    ("file", string("The `.lcf`, the `.lct` or the `labcraft.toml` of the tab.")),
                    ("to", integer("Its new place, 0 for the first; at most the number of tabs less one.", 0, MAX_TABS, None)),
                ],
                &["to"],
            ),
            WINDOW_ERRORS,
        ),
        window(
            "view.back",
            "Back",
            "Show the function that the last jump left, with its selection",
            "Goes back to where the last jump started (`jump` of `view.show_function` and `view.show_file`): shows that function or that type, in its tab, opened again if it was closed, or in its window, with the selection that it had, less what is gone. It never stays on the tab left, and passes over a function that no longer exists. `function` or `file` names the tab left, shown in a window; by default, that of the window of the project. Returns the tab shown, `{ \"function\" }` or `{ \"file\" }`; `history.empty` when there is none.",
            tab_left(),
            JUMP_ERRORS,
        ),
        window(
            "view.forward",
            "Forward",
            "Show the function that Back left, with its selection",
            "Goes where `view.back` left, the same way; a new jump leaves nothing to go forward to. Returns the tab shown, `{ \"function\" }` or `{ \"file\" }`; `history.empty` when there is none.",
            tab_left(),
            JUMP_ERRORS,
        ),
        window(
            "view.detach",
            "Open in a window",
            "Move the tab of a function, of a type or of a library into a window of its own",
            "Moves the tab of the function, or of the type or the library of `file`, into a window of its own, with what it shows; on the web, a floating panel. The window of the project shows its next tab. A tab already in a window of its own stays there. Returns `{ \"shown\" }`, the function that the window of the project shows.",
            object(
                &[
                    ("function", string("The function whose tab is open, or `file`.")),
                    ("file", string("The `.lcf`, the `.lct` or the `labcraft.toml` of the tab.")),
                ],
                &[],
            ),
            WINDOW_ERRORS,
        ),
        window(
            "view.dock",
            "Dock",
            "Move a detached tab back among the tabs of the project",
            "Moves the tab of the function, or of the type or the library of `file`, back among the tabs of the window of the project, as its last tab, and shows it there. A tab there already stays. With the setting `view.functions_in_windows`, it is `command.not_enabled`. Returns `{ \"shown\" }`.",
            object(
                &[
                    ("function", string("The function in a window of its own, or `file`.")),
                    ("file", string("The `.lcf`, the `.lct` or the `labcraft.toml` of the tab.")),
                ],
                &[],
            ),
            WINDOW_ERRORS,
        ),
        window(
            "view.dock_all",
            "Dock all windows",
            "Move every detached tab back among the tabs of the project",
            "Moves every detached tab back among the tabs of the window of the project, after those that are there; the tab shown stays shown, or with none the one where the user works. With the setting `view.functions_in_windows`, it is `command.not_enabled`: the setting turned off does it. Returns `{ \"shown\" }`.",
            object(&[], &[]),
            WINDOW_ERRORS,
        ),
        window(
            "view.operator_window",
            "Operator window",
            "Open the operator window of a function: its panel alone, with Run and Abort",
            "Opens the operator window of the function, by default the one of the tab shown: its panel alone, live, with `Run` and `Abort`, and no editing; on the web, a floating panel. A window of the run, not of a tab: no tab opens, moves or closes. One per project: a call shows the function asked in it. Returns `{ \"function\" }`.",
            object(&[("function", string("The function, named from the root; by default the one of the tab shown."))], &[]),
            WINDOW_ERRORS,
        ),
        window(
            "view.close_operator_window",
            "Close operator window",
            "Close the operator window",
            "Closes the operator window; no tab closes and no run stops. Returns `{ \"function\" }`, the function it showed, or `null` when none was open.",
            object(&[], &[]),
            WINDOW_ERRORS,
        ),
        window(
            "view.toggle_panel",
            "Toggle panel",
            "Show a panel of the window, or fold its area",
            "Shows `project`, `palette`, `search`, `build`, `inspector`, `agent`, `problems`, `run`, `console` or `debug`, in front of the other panels of its area, which unfolds; a panel on the screen already folds its area. With `on`, the one or the other.",
            object(
                &[
                    ("panel", json!({ "type": "string", "description": "The panel.", "enum": PANELS })),
                    ("on", json!({ "type": "boolean", "description": "Whether to show it; by default, the other state." })),
                ],
                &["panel"],
            ),
            WINDOW_ERRORS,
        ),
        window(
            "view.move_panel",
            "Move panel",
            "Move a panel to another area of the window",
            "Moves `project`, `palette`, `search`, `build`, `inspector`, `agent`, `problems`, `run`, `console` or `debug` to the left, the bottom or the right area, and shows it there, as its last tab.",
            object(
                &[
                    ("panel", json!({ "type": "string", "description": "The panel.", "enum": PANELS })),
                    ("area", json!({ "type": "string", "description": "The area.", "enum": ["left", "bottom", "right"] })),
                ],
                &["panel", "area"],
            ),
            WINDOW_ERRORS,
        ),
        window(
            "view.toggle_area",
            "Toggle area",
            "Show an area of the window, or fold it",
            "Shows the left, the bottom or the right area, with the panel that it showed, or folds it. With `on`, the one or the other. An area with no panel has nothing to show. In a narrow window, one area shows at a time.",
            object(
                &[
                    ("area", json!({ "type": "string", "description": "The area.", "enum": ["left", "bottom", "right"] })),
                    ("on", json!({ "type": "boolean", "description": "Whether to show it; by default, the other state." })),
                ],
                &["area"],
            ),
            WINDOW_ERRORS,
        ),
        window(
            "view.toggle_icon",
            "Toggle icon",
            "Take the icon of a panel off its bar, or put it back",
            "Takes the icon of a panel, named as in `view.toggle_panel`, off its bar, or puts it back; `console` and `debug` have none in the bottom area. With `on`, the one or the other. A panel with no icon stays in the menu `View` and in the command palette; its icon, and its tab in the bottom area, show only while it is on the screen.",
            object(
                &[
                    ("panel", json!({ "type": "string", "description": "The panel.", "enum": PANELS })),
                    ("on", json!({ "type": "boolean", "description": "Whether the bar has its icon; by default, the other state." })),
                ],
                &["panel"],
            ),
            WINDOW_ERRORS,
        ),
        window(
            "view.collapse_project",
            "Collapse all",
            "Fold every folder of the project in the panel Project",
            "Folds every folder under the root line of the panel `Project`, which shows, in front of the other panels of its area.",
            object(&[], &[]),
            WINDOW_ERRORS,
        ),
        window(
            "view.show_in_project",
            "Show the current function",
            "Find in the panel Project what the tab shown holds",
            "Selects the function, the type or the library of the tab shown in the panel `Project`, which shows: the folders above its line open, and the panel scrolls to it.",
            object(&[], &[]),
            WINDOW_ERRORS,
        ),
        window(
            "view.toggle_help",
            "Help",
            "Show the help under the Inspector, or fold it",
            "Shows the help of what is selected, under the `Inspector` of the window that has the focus, which shows too, or folds it. With `on`, the one or the other. Folded, it stays folded until F1, a click on its title or this command.",
            object(&[("on", json!({ "type": "boolean", "description": "Whether to show it; by default, the other state." }))], &[]),
            WINDOW_ERRORS,
        ),
        window(
            "view.reset_bar",
            "Reset the bar",
            "Put every icon back on the bars",
            "Puts back on the two bars the icons that were taken off, and changes nothing else.",
            object(&[], &[]),
            WINDOW_ERRORS,
        ),
        window(
            "view.reset_layout",
            "Reset panels",
            "Put the panels back and dock every detached tab",
            "Puts the panels back in the areas where the IDE puts them by default, with their icons on the bars, unfolds the areas and the help, and docks every detached tab; with the setting `view.functions_in_windows`, the windows stay.",
            object(&[], &[]),
            WINDOW_ERRORS,
        ),
        // The agents attached, as the pill shows them (ide.md 8; #298): the user's, never an agent's.
        window(
            "agents.disconnect",
            "Disconnect agent",
            "Disconnect an agent attached to the window",
            "Closes the connection of the agent, as Disconnect in the menu of the pill: its call in progress ends, and its MCP client sees the server go. Only the user calls it.",
            object(
                &[(
                    "agent",
                    string("The name its steps are signed with, as the pill shows it (`claude`, `claude 2`); by default, the one agent attached."),
                )],
                &[],
            ),
            WINDOW_ERRORS,
        ),
        window(
            "agents.set_policy",
            "Set agent policy",
            "Change the policy of an agent attached, for this connection or for its client and this project",
            "Sets the policy of the agent for this connection: `ask`, `edits` or `all`, as the menu of the pill does. With `keep`, also keeps it for its client and this project in `ai.policies`, which answers its next connection without asking. Only the user calls it.",
            object(
                &[
                    ("agent", string("The name its steps are signed with, as the pill shows it; by default, the one agent attached.")),
                    ("policy", json!({ "type": "string", "description": "The policy.", "enum": ["ask", "edits", "all"] })),
                    ("keep", json!({ "type": "boolean", "description": "Also keep it for its client and this project.", "default": false })),
                ],
                &["policy"],
            ),
            WINDOW_ERRORS,
        ),
        // The question of a run of an agent that opens a real endpoint or a path outside the project (io.md 4; #239).
        window(
            "agents.answer_consent",
            "Answer consent",
            "Answer the question of a run of an agent about a real endpoint or a folder",
            "Answers the question that the window shows when a run of an agent attached opens a real endpoint, or a path outside the project or under a hidden name: `run` allows it for this run, `window` for this client until the window closes, `refuse` refuses it, and the open then gets `io.not_allowed`. The answer is kept in no setting. Only the user calls it.",
            object(
                &[
                    ("question", json!({ "type": "integer", "description": "The number of the question, as the window shows it.", "minimum": 1 })),
                    ("answer", json!({ "type": "string", "description": "The answer.", "enum": ["run", "window", "refuse"] })),
                ],
                &["question", "answer"],
            ),
            WINDOW_ERRORS,
        ),
        // The question of a server started in a folder that no window shows (ide.md 8; mcp.md 1; #303).
        window(
            "agents.answer_project",
            "Answer project",
            "Answer the question of an agent started in a folder that no window shows",
            "Answers the question that the window shows when a server started in a folder that no window shows offers its agent to this project: `here` is Work here, and the agent attaches to this window, which asks next for its policy unless one is kept; `leave` is Leave it, and the agent stays on its folder. With `keep`, Work here is kept for that client and that folder in `ai.projects`; a Leave it is never kept. Only the user calls it.",
            object(
                &[
                    ("question", json!({ "type": "integer", "description": "The number of the question, as the window shows it.", "minimum": 1 })),
                    ("answer", json!({ "type": "string", "description": "The answer.", "enum": ["here", "leave"] })),
                    ("keep", json!({ "type": "boolean", "description": "Keep Work here for that client and that folder.", "default": false })),
                ],
                &["question", "answer"],
            ),
            WINDOW_ERRORS,
        ),
        // The `Text` panel (commands.md 9.1; decision of the owner, 2026-11-21).
        Command {
            effects: &[Effect::Files],
            undoable: true,
            result: "`{ \"written\": true, \"revision\" }`, or `{ \"written\": false, \"kept\", \"error\" }` or `{ \"written\": false, \"kept\", \"stale\": true, \"revision\" }`",
            ..window(
                "text.save",
                "Edit text",
                "Write the text of the Text panel when it parses, else keep it in the recovery folder",
                "Reads the text as `check` reads a file. When it parses (its grammar is right, whatever its errors of types or of `check`), writes it as `file.write` does, one step of history, and removes its copy in `.labcraft/recovery/`. When it does not, writes nothing in the project, keeps it in `.labcraft/recovery/` under the path of its file, and returns the error that stops the reading. With `expected_revision`, a file that changed since that revision is not written either: the text is kept, and `stale` says so.",
                object(
                    &[
                        ("path", string("A `.lcf` or `.lct` file of the project that exists, written with `/` from the root.")),
                        ("text", string("The whole text of the file.")),
                        (
                            "expected_revision",
                            string("The revision of the file that the text was made from; none writes over whatever the file holds."),
                        ),
                        ("keep", boolean("Only keep the text in the recovery folder, and write nothing in the project.", false)),
                    ],
                    &["path", "text"],
                ),
                TEXT_ERRORS,
            )
        },
        Command {
            result: "`{ \"texts\": [{ \"path\", \"text\", \"modified\" }], \"truncated\" }`",
            ..window(
                "text.recovered",
                "Recovered texts",
                "List the texts of the recovery folder that are newer than their file",
                "Lists the texts kept in `.labcraft/recovery/` whose file of the project exists and changed before them, with their time in nanoseconds since 1970. At most 4 MiB per text and 16 MiB in all; past that, `truncated`.",
                object(&[], &[]),
                TEXT_ERRORS,
            )
        },
        Command {
            effects: &[Effect::Files],
            result: "`{ \"discarded\": true }`, false when there was no copy",
            ..window(
                "text.discard",
                "Discard recovered text",
                "Remove the copy of a file in the recovery folder",
                "Removes the text that `.labcraft/recovery/` keeps for the file, if it keeps one.",
                object(&[("path", string("A `.lcf` or `.lct` file of the project, written with `/` from the root."))], &["path"]),
                TEXT_ERRORS,
            )
        },
    ]
}

/// The commands of the `Text` panel judge a path and write files.
const TEXT_ERRORS: &[&str] = &[
    "command.not_enabled",
    "agent.not_allowed",
    "params.unknown",
    "params.missing",
    "params.invalid",
    "path.outside_project",
    "path.not_found",
    "path.invalid",
    "file.unreadable",
    "file.unwritable",
    "file.too_large",
    "internal",
];

/// A command that is not a step of history: it reads, or it writes something that is not the program.
fn plain(
    id: &'static str,
    label: &'static str,
    summary: &'static str,
    description: &'static str,
    params: super::Params,
    errors: &'static [&'static str],
    effects: &'static [Effect],
) -> Command {
    Command {
        id,
        label,
        summary,
        description,
        params,
        result: RESULT,
        errors,
        effects,
        long: false,
        planned: None,
        undoable: false,
        at_once: false,
        direct: false,
        window: false,
    }
}

/// A command of the window of the IDE.
fn window(
    id: &'static str,
    label: &'static str,
    summary: &'static str,
    description: &'static str,
    params: super::Params,
    errors: &'static [&'static str],
) -> Command {
    Command { result: "a small object: what changed in the window", window: true, ..plain(id, label, summary, description, params, errors, &[]) }
}
