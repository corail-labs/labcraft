//! The registry: each command as data (`docs/commands.md`, section 1), the same data that `commands.describe` returns
//! and that the MCP server makes its tools from. `cargo xtask commands` checks it against the tables of section 6.

use std::sync::OnceLock;

mod editing;

use serde_json::{Map, Value, json};

/// What a command can change (`docs/commands.md`, section 1). A command with none only reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    Files,
    Hardware,
    Run,
}

impl Effect {
    pub fn as_str(self) -> &'static str {
        match self {
            Effect::Files => "files",
            Effect::Hardware => "hardware",
            Effect::Run => "run",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Command {
    pub id: &'static str,
    pub label: &'static str,
    pub summary: &'static str,
    pub description: &'static str,
    /// Its parameters, in order: a JSON Schema of an object, in the part that every MCP client reads.
    pub params: Params,
    pub result: &'static str,
    pub errors: &'static [&'static str],
    pub effects: &'static [Effect],
    pub long: bool,
    /// The milestone or step that brings it, when it is registered but not built yet.
    pub planned: Option<&'static str>,
    /// It makes a step of history (commands.md 9.1).
    pub undoable: bool,
    /// The MCP server answers it outside its queue, so that an agent can always stop what it started (mcp.md 5).
    pub at_once: bool,
    /// It is a tool of its own; the others are reached through `commands_execute` (architecture 12.8).
    pub direct: bool,
    /// A command of the window (`project.*`, `view.*`), which a headless server does not give (ide.md 8).
    pub window: bool,
}

impl Command {
    /// Its full description, as `commands.describe` gives it.
    pub fn describe(&self) -> Value {
        let mut described = json!({
            "id": self.id,
            "label": self.label,
            "summary": self.summary,
            "description": self.description,
            "params": self.params.schema(),
            "result": self.result,
            "errors": self.errors,
            "effects": self.effects.iter().map(|effect| effect.as_str()).collect::<Vec<_>>(),
            "long": self.long,
        });
        if let (Some(planned), Some(object)) = (self.planned, described.as_object_mut()) {
            object.insert("planned".to_owned(), json!(planned));
        }
        described
    }

    /// The names of its parameters, in order.
    pub fn parameters(&self) -> Vec<&'static str> {
        self.params.properties.iter().map(|(name, _)| *name).collect()
    }

    /// Those it cannot do without.
    pub fn required(&self) -> &'static [&'static str] {
        self.params.required
    }
}

/// The parameters of a command, in the order that the documents and the errors give them.
#[derive(Clone, Debug)]
pub struct Params {
    pub properties: Vec<(&'static str, Value)>,
    pub required: &'static [&'static str],
}

impl Params {
    /// The schema of each parameter, by name.
    pub fn get(&self, name: &str) -> Option<&Value> {
        self.properties.iter().find(|(property, _)| *property == name).map(|(_, schema)| schema)
    }

    /// As a JSON Schema of an object, which refuses a parameter it does not name.
    pub fn schema(&self) -> Value {
        let mut map = Map::new();
        for (name, schema) in &self.properties {
            map.insert((*name).to_owned(), schema.clone());
        }
        json!({ "type": "object", "properties": map, "required": self.required, "additionalProperties": false })
    }
}

/// Every command, in the order of `docs/commands.md`, section 6.
pub fn commands() -> &'static [Command] {
    static COMMANDS: OnceLock<Vec<Command>> = OnceLock::new();
    COMMANDS.get_or_init(|| {
        let mut all = catalog();
        all.extend(editing::catalog());
        all
    })
}

/// The command of this id.
pub fn command(id: &str) -> Option<&'static Command> {
    commands().iter().find(|command| command.id == id)
}

/// The parameters of a command: its properties in order, and those required.
fn object(properties: &[(&'static str, Value)], required: &'static [&'static str]) -> Params {
    Params { properties: properties.to_vec(), required }
}

fn string(description: &str) -> Value {
    json!({ "type": "string", "description": description })
}

fn boolean(description: &str, default: bool) -> Value {
    json!({ "type": "boolean", "description": description, "default": default })
}

fn integer(description: &str, minimum: u64, maximum: u64, default: Option<u64>) -> Value {
    let mut schema = json!({ "type": "integer", "description": description, "minimum": minimum, "maximum": maximum });
    if let (Some(default), Some(object)) = (default, schema.as_object_mut()) {
        object.insert("default".to_owned(), json!(default));
    }
    schema
}

fn one_of(description: &str, values: &[&str], default: &str) -> Value {
    json!({ "type": "string", "description": description, "enum": values, "default": default })
}

/// A limit of a run that `null` can remove (`docs/commands.md`, 6.4).
fn limit(description: &str) -> Value {
    json!({ "type": ["integer", "null"], "description": description, "minimum": 1, "maximum": 9_223_372_036_854_775_807_u64 })
}

const PATH_RULES: &str = "Paths are relative to the root of the project, written with `/`; a shipped library reads as `<labcraft>/visa/open.lcf`, and one of `dependencies` as `<linked>/meas/read_volts.lcf`.";

/// `jump` of `view.show_function` and `view.show_file`.
const JUMP: &str = "For the window: the user goes there from another tab, to which `view.back` then goes back. It names the tab left, `{ \"function\" }` or `{ \"file\" }`; `{}` is that of the window of the project. Without it, the tab is shown as by a click on its title. What an agent shows is never a jump.";

const CHECK_ERRORS: &[&str] = &["params.unknown", "params.missing", "params.invalid", "internal"];
const EXPORT_ERRORS: &[&str] =
    &["params.unknown", "params.missing", "params.invalid", "path.outside_project", "path.invalid", "path.exists", "file.unwritable", "internal"];

const FILE_ERRORS: &[&str] = &[
    "params.unknown",
    "params.missing",
    "params.invalid",
    "path.outside_project",
    "path.not_found",
    "path.invalid",
    "file.unreadable",
    "file.unwritable",
    "file.too_large",
    "file.not_simulation",
    "internal",
];
/// `view.open_trace`: a trace that does not exist or does not read is a warning of its `trace` part (`LC7101`).
const TRACE_ERRORS: &[&str] = &["params.unknown", "params.invalid", "path.outside_project", "path.invalid", "internal"];
const RUN_ERRORS: &[&str] =
    &["params.unknown", "params.missing", "params.invalid", "path.outside_project", "path.invalid", "run.unknown", "internal"];
/// `run.set_element` on a deterministic run is not enabled (commands.md 6.4).
const SET_ELEMENT_ERRORS: &[&str] = &["command.not_enabled", "params.unknown", "params.missing", "params.invalid", "run.unknown", "internal"];

#[allow(clippy::too_many_lines)]
fn catalog() -> Vec<Command> {
    let run = "An optional run id (`r1`); without it, the run of the session: the one going, or the last one.";
    vec![
        // 6.1 Learning the language
        Command {
            id: "guide.read",
            label: "Read the guide",
            summary: "Read the skills that teach the language, starting with the one that writes a program",
            description: "Without `skill`, lists each skill with the line that says when to use it, followed by the SKILL.md of the skill that writes a program, so that one call starts the loop; with one, returns that file of it, in Markdown. Read once at the start of a session.",
            params: object(
                &[
                    (
                        "skill",
                        json!({
                            "type": "string",
                            "description": "The name of a skill, as the list gives it.",
                            "enum": crate::guide::skills().iter().map(|skill| skill.name).collect::<Vec<_>>(),
                        }),
                    ),
                    ("file", json!({ "type": "string", "description": "A file of the skill.", "default": "SKILL.md" })),
                ],
                &[],
            ),
            result: "a small object: the skills, or one file of a skill",
            errors: &["params.unknown", "params.invalid", "internal"],
            effects: &[],
            long: false,
            planned: None,
            undoable: false,
            at_once: false,
            direct: true,
            window: false,
        },
        Command {
            id: "functions.list",
            label: "List functions",
            summary: "List every function and type the project can call, as signatures of the language",
            description: "Every function and type the project can call: the primitives (`core`, `string`, `array`, `errors`, `time`, `ui`, `bytes`, `queue`, `notifier`), the shipped libraries (`visa`, `scpi`, `net`, `serial`, `file`, `csv`, `console`), the project's own and those of the libraries of its `dependencies`, each as a signature written in the language, with `always`, its error categories and the first line of its documentation (with `docs`, all of it and the description of each input and output). The project's own entries come from the last check of the root. At most 1,000 entries, primitives and shipped libraries first, those of `dependencies` last; `library` or `filter` narrow it. Call it once before writing a first program.",
            params: object(
                &[
                    ("library", string("Only this library: `core`, `visa`, `dmm_driver`.")),
                    ("filter", string("Only the names that contain this text.")),
                    (
                        "docs",
                        boolean("All of the documentation of each entry, not its first line, and the description of each input and output.", false),
                    ),
                ],
                &[],
            ),
            result: "a small object: `entries`, `truncated`",
            errors: &["params.unknown", "params.invalid", "internal"],
            effects: &[],
            long: false,
            planned: None,
            undoable: false,
            at_once: false,
            direct: true,
            window: false,
        },
        Command {
            id: "functions.block",
            label: "Function block",
            summary: "Draw one call of a function or a primitive alone, as the canvas would draw it once added",
            description: "One call of `name`, named as `node.add` names it (`core.add`, `visa.write`, `settle`), alone, as the function of `file` in the folder open draws it once added there: its block, its terminals and where they are, in the view of a node that the settings give (compact, or standard with `view.standard_everywhere`), and the same call once a wire goes into each of its inputs, the required inputs it leaves unwired drawn as holes. A library that the folder does not use yet is found as `node.add` finds it. Returns `{ \"block\": { \"drawing\", \"inputs\", \"outputs\", \"into\" } }`, the drawings as `labcraft-diagram` writes them, or `null` for a name that gives no block. With `names` in place of `name`, `{ \"drawings\": { name: … } }`, the drawing of the call of each name alone, without what going into a wire changes, `null` for one that gives none: what the grid of the palette shows. A name alone is a function of the library of `file`, or else of the project; with `outside`, it is drawn as another library draws it, with its band: what the page of a library shows. The IDE draws the ghost of a function dragged from the palette with it (visual notation 2.5).",
            params: object(
                &[
                    ("name", string("The function or the primitive, as a call names it: `core.add`, `visa.write`, `settle`.")),
                    ("file", string("The file of the function it would be added to, as `node.add` takes it: `main.lcf`.")),
                    (
                        "names",
                        json!({ "type": "array", "items": { "type": "string" }, "maxItems": 256, "description": "In place of `name`, at most 256 functions or primitives: the drawing of the call of each alone, as `drawings`." }),
                    ),
                    ("outside", boolean("As another library than that of `file` draws it: with the band of its library.", false)),
                ],
                &["file"],
            ),
            result: "a small object: `block`, or `drawings` for `names`",
            errors: CHECK_ERRORS,
            effects: &[],
            long: false,
            planned: None,
            undoable: false,
            at_once: false,
            direct: false,
            window: false,
        },
        // 6.2 Files and libraries
        Command {
            id: "project.describe",
            label: "Describe project",
            summary: "Describe the project: its libraries, their files and what each declares, its simulation files",
            description: "The root, its libraries and sub-libraries, their `.lcf` and `.lct` files with what each declares, the simulation files with the resources they define (those of the project, and those shipped with `visa`, as `<labcraft>/visa/sim/...`), and the summary of a check of the root, without its diagnostics (`library.check` gives them). At most 1,000 files listed, then `truncated`. While the first check of the session is still going, the summary says `pending`.",
            params: object(&[], &[]),
            result: "a small object: `root`, `libraries`, `simulations`, `summary`, `truncated`",
            errors: &["params.unknown", "internal"],
            effects: &[],
            long: false,
            planned: None,
            undoable: false,
            at_once: false,
            direct: true,
            window: false,
        },
        Command {
            id: "file.read",
            label: "Read file",
            summary: "Read a program, a type or a simulation file of the project or of a shipped library",
            description: "The text of a `.lcf`, `.lct` or simulation file from line `from`: `{ file, text, from, lines, lines_total, truncated }`. At most 1 MiB of text per call, as JSON writes it, cut at the end of a line: the next call starts at `from + lines`.",
            params: object(
                &[
                    ("path", string(PATH_RULES)),
                    ("from", integer("The first line to read, from 1.", 1, u64::from(u32::MAX), Some(1))),
                    ("lines", integer("How many lines to read; all of them by default.", 1, u64::from(u32::MAX), None)),
                ],
                &["path"],
            ),
            result: "a small object: `file`, `text`, `from`, `lines`, `lines_total`, `truncated`",
            errors: FILE_ERRORS,
            effects: &[],
            long: false,
            planned: None,
            undoable: false,
            at_once: false,
            direct: true,
            window: false,
        },
        Command {
            id: "file.write",
            label: "Write file",
            summary: "Write a file of the project, then check its library",
            description: "Writes a `.lcf`, `.lct` or simulation file atomically, creating its folder if needed; CR LF becomes LF, and nothing else changes (`file.format` puts it in canonical form). With `check`, then checks the root and returns its report, as `library.check` does: one call writes and checks. `text` holds at most 4 MiB. A simulation file must read as one: TOML whose top-level keys each name a library that simulates.",
            params: object(
                &[
                    ("path", string(PATH_RULES)),
                    ("text", string("The whole text of the file.")),
                    ("check", boolean("Check the root once written, and return its report.", true)),
                ],
                &["path", "text"],
            ),
            result: "labcraft-check/1, or `{ written }` without `check`",
            errors: FILE_ERRORS,
            effects: &[Effect::Files],
            long: false,
            planned: None,
            undoable: true,
            at_once: false,
            direct: true,
            window: false,
        },
        Command {
            id: "file.rename",
            label: "Rename file",
            summary: "Rename a file of the project, then check",
            description: "Renames a `.lcf`, `.lct` or simulation file of the project, a change of case alone included (the fix of `LC2023` can be a new name), then checks the root and returns its report.",
            params: object(&[("from", string(PATH_RULES)), ("to", string("The new path, under the rules of `from`."))], &["from", "to"]),
            result: "labcraft-check/1",
            errors: FILE_ERRORS,
            effects: &[Effect::Files],
            long: false,
            planned: None,
            undoable: true,
            at_once: false,
            direct: true,
            window: false,
        },
        Command {
            id: "file.delete",
            label: "Delete file",
            summary: "Delete a file of the project, then check",
            description: "Deletes a `.lcf`, `.lct` or simulation file of the project, then checks the root and returns its report.",
            params: object(&[("path", string(PATH_RULES))], &["path"]),
            result: "labcraft-check/1",
            errors: FILE_ERRORS,
            effects: &[Effect::Files],
            long: false,
            planned: None,
            undoable: true,
            at_once: false,
            direct: true,
            window: false,
        },
        Command {
            id: "library.check",
            label: "Check library",
            summary: "Check a library and every library it uses, and return the diagnostics",
            description: "`labcraft-check/1`, exactly what `labcraft-cli check --json` gives for the folder: read each library, find what it uses, check what it declares, each body, its types, its dataflow and its panel. A library that does not check is not a failed command: its report has `status: error`. The session keeps its last check, so this answers at once when nothing changed.",
            params: object(
                &[
                    ("folder", string("A library folder of the project; the root by default.")),
                    ("deny_warnings", boolean("Warnings count for the status.", false)),
                ],
                &[],
            ),
            result: "labcraft-check/1",
            errors: &["params.unknown", "params.invalid", "path.outside_project", "path.not_found", "path.invalid", "internal"],
            effects: &[],
            long: false,
            planned: None,
            undoable: false,
            at_once: false,
            direct: true,
            window: false,
        },
        Command {
            id: "file.format",
            label: "Format",
            summary: "Write a file or each file of a folder in canonical form",
            description: "`labcraft-fmt/1`, exactly what `labcraft-cli fmt --json` gives: each `.lcf` and `.lct` file in canonical form (spec 5.2), written atomically. With `check_only`, writes nothing and reports the files that are not canonical, with the first line that differs. The next command that reports a check sees what changed.",
            params: object(
                &[("path", string(PATH_RULES)), ("check_only", boolean("Write nothing; a file that would change is an error.", false))],
                &["path"],
            ),
            result: "labcraft-fmt/1",
            errors: &["params.unknown", "params.missing", "params.invalid", "path.outside_project", "path.not_found", "path.invalid", "internal"],
            effects: &[Effect::Files],
            long: false,
            planned: None,
            undoable: true,
            at_once: false,
            direct: true,
            window: false,
        },
        Command {
            id: "project.uses",
            label: "Find uses",
            summary: "List every use in the project of a function, a type or an element of a front panel",
            description: "Returns what uses a function, a type or an element of a front panel in the project, before you change it. Name one: `function`, as a call names it (`settle`, `bench.width`, `core.add`, `visa.open`); `type`, the same way (`bench.Step`); or `element`, with the `function` whose panel has it. It gives what `library.check` resolves, never a search in the text: a function of the same name in another library is not in it, nor a name in a comment. A function is used by the calls of it and where it is passed by its name; a type where its name is written, a member of it read or a value of it built; an element by `ui.get`, `ui.set`, an argument or an arm of an `events`, and an element that shows an input or an output is not used by that terminal. Each node comes once, named as an editing command names it, `@N` when its name does not tell it apart; `terminal` (`input x`), `value` or `element` takes the place of `node`, and `type` that of `function`, as in `type.uses`. `line` is where it starts and `text` the first line of its text. `unread` lists the programs that do not read, whose uses are not known. At most `limit` uses, then `truncated`. It changes nothing.",
            params: object(
                &[
                    ("function", string("The function, as a call from the root of the project names it.")),
                    ("type", string("The type, in place of `function`.")),
                    ("element", string("An element of the front panel of `function`: its uses, in place of those of the function.")),
                    ("limit", integer("The most uses to return.", 1, crate::edits::MOST_USES, Some(crate::edits::MAX_USES as u64))),
                ],
                &[],
            ),
            result: "`{ \"uses\": [{ \"function\" or \"type\", \"file\", \"node\", \"value\", \"terminal\" or \"element\", \"line\", \"text\" }], \"unread\": [file], \"truncated\" }`",
            errors: &[
                "params.unknown",
                "params.missing",
                "params.invalid",
                "path.invalid",
                "file.unreadable",
                "file.too_large",
                "file.unparsed",
                "internal",
            ],
            effects: &[],
            long: false,
            planned: None,
            undoable: false,
            at_once: false,
            direct: false,
            window: false,
        },
        Command {
            id: "project.search",
            label: "Search the project",
            summary: "Search the project for a text, in the names, the constants and the documentation",
            description: "Returns where the programs of the project say `text`: in a name (`name`), a constant as the diagram shows it, such as `240 V` or `\"MEAS:VOLT:DC?\"` (`constant`), a documentation line or a comment (`documentation`). Small and capital letters are the same unless `match_case`. A name is found where it is given, not where it is read: that of a function, a type, a value, a label, an input, an output, an element of a panel, a field or a variant, and, as a name of its node, the function that a node calls or the type that it builds; the names that one line gives to one node are one result. For every use of a function or a type, call `project.uses`. Each result names what holds it as `project.uses` does (`node`, `terminal`, `value` or `element`, and none for the function or the type itself), with `arm`, the rank of the arm from 0, when an arm of the structure `node` says it, and its `kind`, its `line`, its `text` and `match`, where the text found starts in `text` and its length, in code points. `unread` lists the programs that do not read, which are not searched. At most `limit` results, then `truncated`; a search too long for its time stops with `timed_out`, and gives what it found. It changes nothing.",
            params: object(
                &[
                    ("text", string("The text to look for, on one line.")),
                    ("match_case", boolean("Tell small and capital letters apart.", false)),
                    ("whole_word", boolean("Leave out what is a part of a longer name.", false)),
                    (
                        "kinds",
                        json!({ "type": "array", "description": "The kinds to look in; every one by default.", "items": { "type": "string", "enum": crate::edits::KINDS } }),
                    ),
                    (
                        "libraries",
                        boolean("Look in the shipped libraries too, but those of primitives (`core`, `array`), which have no diagram.", false),
                    ),
                    (
                        "file",
                        string(
                            "Look in this program alone (`main.lcf`), or in one of a shipped library (`<labcraft>/visa/open.lcf`) or of `dependencies` (`<linked>/meas/within.lcf`), whatever `libraries` says.",
                        ),
                    ),
                    ("limit", integer("The most results to return.", 1, crate::edits::MOST_USES, Some(crate::edits::MAX_USES as u64))),
                ],
                &["text"],
            ),
            result: "`{ \"results\": [{ \"function\" or \"type\", \"file\", \"node\", \"value\", \"terminal\" or \"element\", \"arm\", \"line\", \"kind\", \"text\", \"match\": [start, length] }], \"unread\": [file], \"truncated\", \"timed_out\" }`",
            errors: &["params.unknown", "params.missing", "params.invalid", "internal"],
            effects: &[],
            long: false,
            planned: None,
            undoable: false,
            at_once: false,
            direct: false,
            window: false,
        },
        // 6.3 Instruments
        Command {
            id: "simulation.describe",
            label: "Describe simulation",
            summary: "Describe what a simulation file defines: instruments, resources, queries, faults",
            description: "What a simulation file of the project or of `<labcraft>/visa/sim/` defines, part by part: for each library that simulates, the description it gives of its part (for `visa`, each instrument with its resource, its `*IDN?` answer, its latency, the queries it answers and what each reads, the writes it accepts, its faults); or the diagnostics of the file. It gives the resource names to open, without reading the file.",
            params: object(&[("path", string(PATH_RULES))], &["path"]),
            result: "a small object: `file`, `parts` or `diagnostics`",
            errors: FILE_ERRORS,
            effects: &[],
            long: false,
            planned: None,
            undoable: false,
            at_once: false,
            direct: true,
            window: false,
        },
        // 6.4 Runs
        Command {
            id: "run.start",
            label: "Start run",
            summary: "Check a library, then run one of its functions and return its report",
            description: "Checks the library, then runs the function and returns `labcraft-run/1`, or `running` if it lasts longer than `wait`. `function` is named from the root (`check_voltage`, `dmm_driver.measure`); `args` gives inputs by name; `sim` a simulation file; `set` the panel elements to set and when, on the clock of the run; `replay` a trace whose settings the run takes again; `panel` the values of the panel, which the run splits into arguments and settings at 0 s. An unknown function, an argument that does not convert or a simulation file that does not read gives a `refused` report with its diagnostic, not a command error.",
            params: object(
                &[
                    ("function", string("The function to run, named from the root.")),
                    ("folder", string("The library folder; the root by default.")),
                    ("sim", string("A simulation file of the bench.")),
                    (
                        "args",
                        json!({ "type": "object", "description": "The value of each input, by name, in the JSON form of its type.", "additionalProperties": true, "default": {} }),
                    ),
                    (
                        "set",
                        json!({
                            "type": "array",
                            "description": "Panel elements to set, each at a time on the clock of the run.",
                            "items": object(&[("element", string("A panel element of the function.")), ("value", json!({ "description": "Its value, in the JSON form of its type." })), ("at", string("A duration from the start of the run: `5 s`."))], &["element", "value", "at"]).schema(),
                            "default": []
                        }),
                    ),
                    (
                        "replay",
                        string(
                            "A trace of the project, `labcraft-trace/1`, of an earlier run of this function: the run takes its settings, each at its time, before those of `set` of the same time.",
                        ),
                    ),
                    (
                        "panel",
                        json!({ "type": "object", "description": "The values of the panel by element, as the operator window starts a run: an input's is its argument, another element's is set at 0 s where it differs from its starting value; a `button` that is an input with no default and that nothing gives is released. An element named here and in `args` or `set` is refused.", "additionalProperties": true }),
                    ),
                    ("mode", one_of("Deterministic, with a simulated clock, or real time.", &["deterministic", "real_time"], "deterministic")),
                    (
                        "schedule_seed",
                        json!({ "type": ["integer", "string"], "description": "Deterministic mode: the seed of the order among ready nodes, 0 to 2^64-1; a string of digits beyond 2^53-1." }),
                    ),
                    ("timeout", string("Aborts the run after this duration on its clock: `30 s`.")),
                    ("max_iterations", limit("Iterations of each loop; default 10,000 in deterministic mode, none in real time; `null` removes it.")),
                    ("max_nodes", limit("Nodes run in all; default 1,000,000 in deterministic mode, none in real time; `null` removes it.")),
                    ("max_call_depth", integer("Depth of calls.", 1, 4096, Some(1024))),
                    (
                        "max_memory",
                        integer("The logical size of the values held at once, in bytes.", 1_048_576, 9_223_372_036_854_775_807, Some(1_073_741_824)),
                    ),
                    (
                        "max_made",
                        limit(
                            "The bytes of the values the nodes make, in all; default 1 GiB in deterministic mode, none in real time; `null` removes it.",
                        ),
                    ),
                    ("max_real_time", string("Deterministic mode: the real time the run may take; default `10 min`.")),
                    ("deny_warnings", boolean("Warnings of the folder refuse the run.", false)),
                    ("timings", boolean("Measures the real time of each function and of each node, given in `timings` of the report.", false)),
                    (
                        "trace",
                        one_of(
                            "Where the trace goes: a file under `.labcraft/runs/`, inline in the report, or nowhere.",
                            &["file", "inline", "none"],
                            "file",
                        ),
                    ),
                    (
                        "wait",
                        json!({ "type": "string", "description": "How long to wait for the end of the run before returning `running`, at most `300 s`.", "default": "30 s" }),
                    ),
                ],
                &["function"],
            ),
            result: "labcraft-run/1",
            errors: &[
                "params.unknown",
                "params.missing",
                "params.invalid",
                "path.outside_project",
                "path.invalid",
                "file.not_simulation",
                "run.busy",
                "internal",
            ],
            effects: &[Effect::Hardware, Effect::Run],
            long: true,
            planned: None,
            undoable: false,
            at_once: false,
            direct: true,
            window: false,
        },
        Command {
            id: "run.wait",
            label: "Wait for run",
            summary: "Wait for a run to end, and return its report",
            description: "Waits up to `wait` for the run, then returns its final report, or `running` again.",
            params: object(
                &[
                    ("run", string(run)),
                    ("wait", json!({ "type": "string", "description": "How long to wait, at most `300 s`.", "default": "30 s" })),
                ],
                &[],
            ),
            result: "labcraft-run/1",
            errors: RUN_ERRORS,
            effects: &[],
            long: false,
            planned: None,
            undoable: false,
            at_once: false,
            direct: true,
            window: false,
        },
        Command {
            id: "run.status",
            label: "Run status",
            summary: "Return the report of a run so far, at once",
            description: "The report so far: `running` with the clock and where each loop is, or the final report.",
            params: object(&[("run", string(run))], &[]),
            result: "labcraft-run/1",
            errors: RUN_ERRORS,
            effects: &[],
            long: false,
            planned: None,
            undoable: false,
            at_once: true,
            direct: true,
            window: false,
        },
        Command {
            id: "run.panel",
            label: "Run panel",
            summary: "Return the values of the panel of a run that changed, at once",
            description: "The elements of the panel of the top-level function that changed after `since`, each once with its last value, while the run goes and after it ends, until the next run; a `chart` gives the values set that it added. `seq` is the `since` of the next call. It never waits and never slows the run.",
            params: object(
                &[("run", string(run)), ("since", integer("The `seq` of the last answer read: 0 gives every element.", 0, (1 << 53) - 1, Some(0)))],
                &[],
            ),
            result: "`run`, `seq`, `ended`, `more`, `elements`: each `element`, `frame`, `value` (`points`, `from_start` and `kept` for a `chart`), `at_ms`, `by`",
            errors: RUN_ERRORS,
            effects: &[],
            long: false,
            planned: None,
            undoable: false,
            at_once: true,
            direct: true,
            window: false,
        },
        Command {
            id: "run.queues",
            label: "Queues of a run",
            summary: "Return the open queues of a run, each with how many values it holds, at once",
            description: "The queues of a run that are not closed, in the order they were made, each with how many values it holds now and how many it can, while the run goes and after it ends, until the next run. It never waits and never slows the run. How a queue fills shows which loop is too slow.",
            params: object(&[("run", string(run))], &[]),
            result: "`run`, `ended`, `made` (how many the run made), `open`: each `function`, `node`, `items`, `capacity`, at most 1,000, then `open_more`",
            errors: RUN_ERRORS,
            effects: &[],
            long: false,
            planned: None,
            undoable: false,
            at_once: false,
            direct: false,
            window: false,
        },
        Command {
            id: "run.set_element",
            label: "Set panel element",
            summary: "Set a panel element of the running function, in real time",
            description: "Sets a panel element of the running top-level function, in real time only; in deterministic mode, give the change to `run.start` in `set`, at its time on the simulated clock. The change is seen by the reads that start after it.",
            params: object(
                &[
                    ("run", string(run)),
                    ("element", string("A panel element of the function.")),
                    ("value", json!({ "description": "Its value, in the JSON form of its type." })),
                ],
                &["element", "value"],
            ),
            result: "its entry of `panel` in labcraft-run/1, with `run`: `element`, `value`, `at_ms` (`null` when the run ended first), `by`, `applied`",
            errors: SET_ELEMENT_ERRORS,
            effects: &[Effect::Run],
            long: false,
            planned: None,
            undoable: false,
            at_once: true,
            direct: true,
            window: false,
        },
        Command {
            id: "run.abort",
            label: "Abort run",
            summary: "Abort a run and return its final report",
            description: "Aborts the run (spec 8.2): no node starts any more, the resources are released, and its final report comes back with status `aborted`. A run that has already ended is left as it is.",
            params: object(&[("run", string(run))], &[]),
            result: "labcraft-run/1",
            errors: RUN_ERRORS,
            effects: &[Effect::Run],
            long: false,
            planned: None,
            undoable: false,
            at_once: true,
            direct: true,
            window: false,
        },
        Command {
            id: "run.trace",
            label: "Read trace",
            summary: "Read the trace of a run, in pages, filtered by frame, node or kind of event",
            description: "The events of the trace written by a run from number `from` that match the filters, at most `limit`, with the first line of the trace and the `call` events of their frames, so that every value decodes, and `next`, the `from` of the next page, or `null`. `node: \"raw\"` gives what `raw` bound in each iteration.",
            params: object(
                &[
                    ("run", string(run)),
                    ("function", string("The last trace of this function, in place of `run`.")),
                    ("folder", string("The folder `function` was run from; the root by default.")),
                    ("frame", integer("Only the events of this frame.", 0, u64::from(u32::MAX), None)),
                    ("node", string("Only the events of the nodes of this name.")),
                    (
                        "event",
                        json!({ "type": "string", "description": "Only the events of this kind.", "enum": ["call", "ran", "skipped", "arm", "set", "end"] }),
                    ),
                    ("from", integer("The number of the first event.", 1, u64::MAX >> 11, Some(1))),
                    ("limit", integer("How many events, at most 2,000.", 1, 2000, Some(500))),
                ],
                &[],
            ),
            result: "a small object: `file`, `header`, `calls`, `events`, `next`, and `truncated` when the page was cut",
            errors: RUN_ERRORS,
            effects: &[],
            long: false,
            planned: None,
            undoable: false,
            at_once: false,
            direct: true,
            window: false,
        },
        // 6.5 Diagrams and the viewer
        Command {
            id: "diagram.svg",
            label: "Draw diagram",
            summary: "Draw functions of a folder as SVG, with the report of each drawing",
            description: "The SVG of each function asked for, the same as `labcraft-cli diagram --svg` gives, in the field `image` of its entry, and the report `labcraft-diagram/1`, so that an agent sees the drawing of what it wrote; with `trace`, the values of that run on the wires of the one function asked for, and the part `trace` of the report. Past the bound of a result, the SVGs give way from the last function, each as `{ \"$cut\": true }`, and the result says `truncated`: ask for one function at a time, or use `labcraft-cli diagram`, which writes files.",
            params: object(
                &[
                    ("folder", string("A library folder of the project.")),
                    (
                        "functions",
                        json!({ "type": "array", "items": { "type": "string" }, "description": "The functions to draw; all of them by default." }),
                    ),
                    ("theme", one_of("One theme only, instead of both.", &["light", "dark", "both"], "both")),
                    ("one_ink", boolean("Every data wire in one ink, for a print in black and white, not in the colour of its type.", false)),
                    (
                        "arms",
                        one_of(
                            "Every arm of a `match`, a `handle` and an `events`, or their tabs with one arm: the one that the run of `trace` took, else the first.",
                            &["all", "tabs"],
                            "all",
                        ),
                    ),
                    ("max_diagram_nodes", integer("A function with more nodes is not drawn.", 1, 100_000, Some(20_000))),
                    (
                        "trace",
                        string(
                            "A trace of the project, `labcraft-trace/1`, with exactly one function in `functions`: the values of that run on its wires.",
                        ),
                    ),
                    (
                        "max_trace_size",
                        integer(
                            "The trace is read up to this size, in bytes.",
                            1,
                            crate::drawings::MAX_TRACE_SIZE,
                            Some(crate::drawings::DEFAULT_TRACE_SIZE),
                        ),
                    ),
                ],
                &["folder"],
            ),
            result: "labcraft-diagram/1",
            errors: &["params.unknown", "params.missing", "params.invalid", "path.outside_project", "path.not_found", "path.invalid", "internal"],
            effects: &[],
            long: false,
            planned: None,
            undoable: false,
            at_once: false,
            direct: true,
            window: false,
        },
        Command {
            id: "diagram.export",
            label: "Write diagram",
            summary: "Write the diagram of a function in a PNG or an SVG file of the project",
            description: "The whole function as the viewer draws it, with the settings of the reader (`view.standard_everywhere` and those of `appearance`), every arm of a `match`, a `handle` and an `events` drawn but with `arms`, in one theme. An SVG holds its colours as values, with no CSS variable, for a tool that is not a browser; a PNG is drawn from it with the font Hack, at 2 pixels for a unit, or less when it would be too large. The file is written whole or not at all; one that exists is replaced only when it is such a picture. A function that does not draw now is refused.",
            params: object(
                &[
                    ("function", string("A function of the open folder or of a shipped library.")),
                    ("path", string("The file to write, of the project, whose name ends with `.png` or `.svg`, which gives its format.")),
                    ("theme", one_of("The theme of its colours.", &["light", "dark"], "light")),
                    ("values", boolean("The values of the run that the viewer shows over the function.", false)),
                    (
                        "arms",
                        one_of(
                            "Every arm of a `match`, a `handle` and an `events`, or their tabs with the arms that the viewer shows.",
                            &["all", "tabs"],
                            "all",
                        ),
                    ),
                ],
                &["function", "path"],
            ),
            result: "`{ written, scale }`: `scale`, the pixels for a unit, of a PNG alone",
            errors: EXPORT_ERRORS,
            effects: &[Effect::Files],
            long: false,
            planned: None,
            undoable: false,
            at_once: false,
            direct: false,
            window: true,
        },
        Command {
            id: "view.open",
            label: "Show folder",
            summary: "Open a library folder in the viewer",
            description: "The functions of the folder, each with its file and whether it is drawable, and the report of `check`. The viewer shows it in place of the folder open before, and watches its files. `changed_libraries`, there only when one did, names the libraries of other folders that changed since the project was last open on this computer. Libraries are looked for as `library.check` looks for them.",
            params: object(&[("folder", string("A library folder of the project: `.` for its root."))], &["folder"]),
            result: "a small object: `functions`, and labcraft-check/1",
            errors: &["params.unknown", "params.missing", "params.invalid", "path.outside_project", "path.not_found", "path.invalid", "internal"],
            effects: &[],
            long: false,
            planned: None,
            undoable: false,
            at_once: false,
            direct: false,
            window: true,
        },
        Command {
            id: "view.show_function",
            label: "Show function",
            summary: "Draw a function of the open folder in the viewer",
            description: "Draws it in the viewer, as its file gives it, and returns its entry of `diagrams` in `labcraft-diagram/1`.",
            params: object(
                &[
                    (
                        "function",
                        string(
                            "A function of the open folder, or of a shipped library (`scpi.query_f64`) or one of `dependencies` (`meas.read_volts`), shown read only.",
                        ),
                    ),
                    (
                        "preview",
                        json!({ "type": "boolean", "description": "Open its tab as a preview, which the next preview replaces.", "default": false }),
                    ),
                    ("jump", json!({ "type": "object", "description": JUMP })),
                ],
                &["function"],
            ),
            result: "an entry of labcraft-diagram/1",
            errors: CHECK_ERRORS,
            effects: &[],
            long: false,
            planned: None,
            undoable: false,
            at_once: false,
            direct: false,
            window: true,
        },
        Command {
            id: "view.show_file",
            label: "Show file",
            summary: "Show a function, a type or a library of the open folder in its tab",
            description: "Shows the function or the type of a file of the open folder, or of a shipped library or one of `dependencies` read only, in its tab: a function as `view.show_function` shows it, a type in the view it had while its tab was open, else in its form, the view `type`, or in `text` when its file does not read, and the library of a manifest in the same way, on its view `page`. Returns, for a function, its entry of `diagrams` in `labcraft-diagram/1`; for a type, `{ \"type\", \"file\" }`; for a library, `{ \"library\", \"file\" }`.",
            params: object(
                &[
                    (
                        "file",
                        string(
                            "A `.lcf` or a `.lct` of the open folder, from its root, its folders joined by `/`; or of a shipped library (`<labcraft>/visa/Address.lct`) or one of `dependencies` (`<linked>/meas/Range.lct`), shown read only; or the `labcraft.toml` of a library of the folder, there or not.",
                        ),
                    ),
                    (
                        "preview",
                        json!({ "type": "boolean", "description": "Open its tab as a preview, which the next preview replaces.", "default": false }),
                    ),
                    ("jump", json!({ "type": "object", "description": JUMP })),
                ],
                &["file"],
            ),
            result: "an entry of labcraft-diagram/1, or { type, file }",
            errors: CHECK_ERRORS,
            effects: &[],
            long: false,
            planned: None,
            undoable: false,
            at_once: false,
            direct: false,
            window: true,
        },
        Command {
            id: "view.set_standard_view",
            label: "Standard view everywhere",
            summary: "Show every node in standard view, or not",
            description: "Writes `view.standard_everywhere` in the settings of the user (commands.md 9.7), which shows every node in standard view; returns the value it had, as `{ \"before\": false }`. Changes no file of the project.",
            params: object(&[("on", json!({ "type": "boolean", "description": "Every node in standard view." }))], &["on"]),
            result: "a small object: `before`, the value it had",
            errors: editing::SETTINGS_ERRORS,
            effects: &[],
            long: false,
            planned: None,
            undoable: false,
            at_once: false,
            direct: false,
            window: true,
        },
        Command {
            id: "view.set_state",
            label: "Set view state",
            summary: "Change the view state of a function that its file does not hold",
            description: "The tab shown of a structure, a construction folded or not, a node in standard view or not, the iteration chosen of a loop, by the key of each node; returns the drawing's entry of `diagrams`.",
            params: object(
                &[
                    ("function", string("A function of the open folder, or of a shipped library shown in a window.")),
                    ("state", json!({ "type": "object", "description": "`arms`, `unfolded`, `standard`, `iterations`, each optional." })),
                ],
                &["function", "state"],
            ),
            result: "an entry of labcraft-diagram/1",
            errors: CHECK_ERRORS,
            effects: &[],
            long: false,
            planned: None,
            undoable: false,
            at_once: false,
            direct: false,
            window: true,
        },
        Command {
            id: "view.open_trace",
            label: "Values of the last run",
            summary: "Show the values of a run on the function shown",
            description: "Reads a trace (`labcraft-trace/1`) and shows its values on the wires of the function shown in a window, until that window shows another function; without `file`, those of its last run again. The window is the one that shows `function`, else the window of the project. Returns the `trace` part of `labcraft-diagram/1`, or null when the function has no trace.",
            params: object(
                &[
                    ("file", string("A trace file of the project; without it, the last run of the function.")),
                    ("function", string("The function of the window; without it, the one the window of the project shows.")),
                ],
                &[],
            ),
            result: "the trace part of labcraft-diagram/1, or null",
            errors: TRACE_ERRORS,
            effects: &[],
            long: false,
            planned: None,
            undoable: false,
            at_once: false,
            direct: false,
            window: true,
        },
        // 6.6 The registry itself
        Command {
            id: "commands.list",
            label: "List commands",
            summary: "List the commands, whether each is enabled, and why not",
            description: "Each command with its id, summary, effects, whether it is long, whether it is enabled now, and why not. `commands.describe` gives one in full.",
            params: object(&[("filter", string("Only the ids that contain this text."))], &[]),
            result: "a small object: `commands`",
            errors: &["params.unknown", "params.invalid", "internal"],
            effects: &[],
            long: false,
            planned: None,
            undoable: false,
            at_once: false,
            direct: true,
            window: false,
        },
        Command {
            id: "commands.describe",
            label: "Describe command",
            summary: "Describe a command in full: its parameters, result, errors and effects",
            description: "Its full description: id, label, summary, description, the schema of its parameters, its result, its errors, its effects, whether it is long, and when a command is planned, what brings it.",
            params: object(&[("id", string("The id of a command: `run.start`."))], &["id"]),
            result: "a small object: the command, and `enabled`",
            errors: &["params.unknown", "params.missing", "params.invalid", "command.unknown", "internal"],
            effects: &[],
            long: false,
            planned: None,
            undoable: false,
            at_once: false,
            direct: true,
            window: false,
        },
        // 6.8 A report for the project
        Command {
            id: "diagnostics.bug_report",
            label: "Draft a report",
            summary: "Draft the report of a bug, an idea or a question, and the link of a GitHub issue",
            description: "Makes the text of a report and the link of a new GitHub issue filled with it, as the form `Report a bug` of the window makes them. It opens nothing and sends nothing: give the link to the user, who reads the issue and submits it. An issue is public: keep it generic, with no detail of a real or client project. The report holds the version of LabCraft, the operating system, what is given here, and a file or the journal only when asked for.",
            params: object(
                &[
                    ("kind", one_of("What the report is.", &["bug", "idea", "question"], "bug")),
                    ("title", string("Its title, on one line.")),
                    ("description", string("What was done, what happened, and what was expected.")),
                    ("contact", string("How to answer the user, if they gave a way: it is written in the report.")),
                    ("file", string("A `.lcf` or a `.lct` file whose text the report holds: its names and constants leave with it.")),
                    (
                        "journal",
                        boolean("The report holds the last lines of the journal of the session, which name files and what was typed.", false),
                    ),
                ],
                &[],
            ),
            result: "a small object: `text`, `attached`, `link`, `fits`",
            errors: &[
                "params.unknown",
                "params.invalid",
                "path.outside_project",
                "path.not_found",
                "path.invalid",
                "file.unreadable",
                "file.too_large",
                "internal",
            ],
            effects: &[],
            long: false,
            planned: None,
            undoable: false,
            at_once: false,
            direct: false,
            window: false,
        },
    ]
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn ids_are_unique_and_give_distinct_tool_names() {
        let mut ids = HashSet::new();
        let mut tools = HashSet::new();
        for command in commands() {
            assert!(ids.insert(command.id), "{} twice", command.id);
            assert!(tools.insert(command.id.replace('.', "_")), "{} gives the tool name of another", command.id);
        }
    }

    #[test]
    fn each_summary_is_one_short_line_and_each_parameter_is_described() {
        for command in commands() {
            assert!(command.summary.chars().count() < 100 && !command.summary.contains('\n'), "{}", command.id);
            for (name, schema) in &command.params.properties {
                assert!(schema["description"].is_string(), "{}: {name} has no description", command.id);
            }
            for required in command.required() {
                assert!(command.parameters().contains(required), "{}: {required}", command.id);
            }
        }
    }
}
