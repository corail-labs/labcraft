# Commands: the catalog v0

Everything LabCraft does is a command (D-18, [Craft conventions](craft-ecosystem.md)): the MCP server,
the IDE, scripts and plugins call the same ones, with the same parameters, results and errors. This
document is their contract: how a command is named and described, how it is called, what it returns,
and the catalog of the commands. The MCP server that exposes them is in [mcp.md](mcp.md); the command line,
which calls the same code, in [cli.md](cli.md).

The reader that matters most here is an agent. It reads the description of a command once, calls it
with what it understood, and has to fix its call from the error alone. So every rule below is judged
on that: few commands, results that say what to do next, errors that name the parameter at fault.

## 1. What a command is

A command lives in the registry of `engine` as data, the same data that `commands.describe` returns:

| Field | Content |
|---|---|
| `id` | `domain.verb`, lower case, words joined by `_`: `file.write`, `run.start`, `run.set_element`. The domain is what it acts on, the verb what it does; a domain can have parts (`view.zoom.fit`), as in SolidCraft (`sketch.rectangle.two_point`). An id keeps its meaning forever, like a diagnostic code |
| `label` | The name a person reads in a menu or a palette, with a capital on its first word alone: "Start run". Translated in the interface (D-21); the id never is |
| `summary` | One line, under 100 characters, imperative: "Write a file of the project, then check its library" |
| `description` | What it does, its defaults, and what to call next. English, for an agent as much as for a person |
| `params` | A JSON Schema (2020-12) of an object, in the part that every MCP client reads: `type`, `properties`, `required`, `items`, `additionalProperties`, `default`, `enum`, `minimum`, `maximum`, and `description` on each property. `args`, whose keys are the inputs of a function, is an object with `additionalProperties`; `set` is an array with `items` |
| `result` | The name of what it returns: a schema of this document (`labcraft-run/1`) or of [cli.md](cli.md) (`labcraft-check/1`), or a small object described with the command |
| `errors` | The error codes it can return (section 3) |
| `effects` | What it can change, among `files` (writes in the project), `hardware` (can reach real hardware, or files outside the project, with the consent of [io.md](io.md) 4) and `run` (starts, steers or stops a run). A command with none only reads |
| `long` | `true` when it can outlast a call: it returns a task to follow (section 4) |
| `planned` | Present when the command is registered but not built yet: the milestone or the issue that brings it. Such a command is never enabled, and says why |

The registry also holds, beside this data, what a caller does with a command: `undoable` (it makes a step of
history, 9.1), `direct` (it is a tool of its own, [mcp.md](mcp.md) 2), `at_once` (the MCP server answers it outside its
queue) and `window` (a command of the window, 6.7) ([architecture.md](architecture.md), 12.5).

`enabled`, as in the Craft apps, is a state, not a field of the description: `commands.list` gives it
with each command, and a call to a command that is not enabled gets `command.not_enabled` and the
reason (`run.set_element` in deterministic mode). A planned command lets a milestone
register its commands before it builds them, as SolidCraft does with `planned!`: the catalog and the
agent see them, with the reason; the window lists none of them ([ide.md](ide.md) 6).

`cargo xtask commands` checks the registry against the tables of section 6, as `cargo xtask codes`
checks diagnostic codes against cli.md: the ids, the parameters of each in order, whether each is
required, and their defaults, both ways: every default of the registry is written in the row as a value in code or
a number (`` (`false`) ``, `` (`30 s`) ``, `(20,000)`), and every default written so is the registry's. A default
in prose ("the root") is one the command works out, and the registry has none. A cell that starts in prose gives its
parameters after its first colon, outside code and parentheses, that a parameter follows, and is an error without
them. It also refuses two ids that would give one MCP tool
name, `a.b_c` and `a_b.c` ([mcp.md](mcp.md), section 2).

## 2. Calling a command

- **Parameters are a JSON object.** A missing parameter takes its default, or is an error if it has
  none: a command never asks a question (no dialog on a programmatic call; the one exception, the consent of the
  user to an agent attached to the IDE, is in [ide.md](ide.md), 8). An unknown parameter is an
  error, not ignored, since a misspelt `max_iteration` would otherwise run with the default and the
  agent would never know.
- **Paths** are relative to the root of the project ([mcp.md](mcp.md), section 1), written with `/`
  on every platform, as in the reports of cli.md. `..` may not leave the root, an absolute path must be
  inside it, and a symbolic link is not followed out of it: each is `path.outside_project`. Only the `from` of
  `library.add`, `library.look` and `library.set_folder`, which the user alone calls, names a folder outside (9.12). Paths are
  resolved before they are compared, and a link counts by its target. The libraries shipped with
  LabCraft are read as `<labcraft>/visa`, those of `dependencies` as `<linked>/meas` (9.12), and neither is ever written.
- **Hidden files are out of reach**: a file or folder whose name starts with `.` (`.git`, `.env`) is
  `path.outside_project`, except `.labcraft/`, which LabCraft writes (section 8). The components `.` and
  `..` of a path are not names, and fall under the rule above.
- **`.toml` files** are reached only as simulation files: an existing one is read, written, renamed or
  deleted only if it reads as a simulation file, and a new one must read as one. It reads as one when
  it is TOML and every key at its top level names a library that simulates (such as `visa`:
  [libs/visa/simulation.md](../libs/visa/simulation.md)), so an empty file,
  as `no-instrument.toml` may be, is one. The name `labcraft.toml` is refused whatever it holds, since it
  names the manifest of a library. So `Cargo.toml`, `pyproject.toml` and the manifests of the shipped
  libraries are out of reach, and so is a user library's manifest. The commands
  of a library write it, each its part: `library.create`, `library.move` for the library that it makes, `library.set_manifest`, `library.set_private`, `library.rename`,
  `library.set_mask`, and those of its table `dependencies`, `library.add`, `library.copy_into_project`, `library.set_folder` and
  `library.unlink` (6.7). `function.rename`, `type.rename`, `file.delete` and `library.move` keep its list `private` right (6.2, 6.7).
- **On every system**, these are refused before any call to the file system, as SolidCraft does on Windows, then
  checked again once the path is resolved, so that a link or a junction cannot lead to them, and a project behaves the
  same wherever it is opened: UNC and device paths
  in any spelling (`\\server\share`, `//server/share`, `\\?\UNC\…`, `\\.\…`, `\??\…`), a drive-relative
  path (`C:file`), a `:` in a name (a stream), a name that Windows reserves with any extension (`NUL`,
  `com1.lcf`, as `LC2025` does for a program), a short 8.3 name (`PROGRA~1`). Each is `path.invalid`.
- **A hard link** cannot be told apart from an ordinary file, so one that leads out of the project is
  reachable through it. This is a limit, as in SolidCraft.
- **A result is a JSON object.** A report carries its `schema`, and a reader ignores the fields it does
  not know (cli.md, section 4.4).
- **A result is bounded**, whatever the project: at most 4 MiB of JSON. Each list that can
  grow with the project or the run (diagnostics, files, functions, resources and the commands each one
  received, events of an inline trace) has its own bound, given with the command, and says `truncated`
  when it is reached; values are cut as section 5 says. If the result would still pass 4 MiB, what helps
  the reader least gives way first, until it fits: the SVGs of `diagram.svg` (6.5), then the events of an
  inline trace, then the commands seen by instruments, then the diagnostics (warnings before errors), then the errors that a run lost, then the values of the outputs, each shown
  as `{ "$cut": true }`. Each list shortened says `truncated`, and the result carries `"truncated": true`
  at its top level. `engine` cuts what still passes the bound once each command has bounded its own lists, as
  section 5 cuts a value, what comes first in the result staying. The message of an error, which can repeat a path or
  an id the caller sent, is cut past 200 code points, as a message of a diagnostic is (cli.md 4.2). A path of a command
  holds at most 64 names and 4,096 bytes, `path.invalid` otherwise. The status, the run id, the error, the fault and the counts are never cut. MCP sends a
  result twice ([mcp.md](mcp.md), section 3), so a reply on the wire stays under about three times the
  bound, quoting included.
- **A program with errors is not a failed command.** `library.check` on a library that does not check
  succeeds, and returns a report whose `status` is `error`. A command fails only when it could not do
  what it was asked: a bad parameter, a path that does not exist, a run that is not there.

## 3. Errors of a command

A failed command returns one object:

```json
{
  "error": {
    "code": "params.unknown",
    "message": "unknown parameter `max_iteration`: did you mean `max_iterations`?",
    "parameter": "max_iteration",
    "expected": ["function", "folder", "sim", "args", "set", "replay", "panel", "mode", "schedule_seed",
                 "timeout", "max_iterations", "max_nodes", "max_call_depth", "max_memory", "max_made",
                 "max_real_time", "deny_warnings", "timings", "trace", "wait"]
  }
}
```

`code` and `message` are always there; `parameter` names the parameter at fault, `expected` lists what
would have been accepted, when that list is short. As for diagnostics, a tool decides on `code`, never on
the text of `message`. These codes are strings, not `LC` codes: they describe a call, not a program.

| Code | When |
|---|---|
| `command.unknown` | No command has this id. `expected` gives the nearest ids |
| `command.not_enabled` | The command exists but cannot run now; `message` says why |
| `params.unknown` | A parameter the command does not have |
| `params.missing` | A required parameter is absent |
| `params.invalid` | A parameter of the wrong JSON type, out of its range, or not one of its values |
| `path.outside_project` | A path that leaves the root of the project, or a file of a shipped library or of one of `dependencies` to write |
| `path.not_found` | A file or folder that does not exist |
| `path.invalid` | A path the system cannot hold, or a file name that `check` would refuse (`LC2024`, `LC2025`), or an extension the command does not take |
| `file.unreadable`, `file.unwritable` | The system refused; `message` holds its error, in English |
| `file.too_large` | A file over `--max-file-size` (cli.md, section 1), read or about to be written |
| `file.not_simulation` | A `.toml` file that does not read as a simulation file, to write, rename or delete (section 2) |
| `run.unknown` | A run id that this session does not know, or no longer keeps, or no run at all |
| `run.busy` | `run.start` while another run of this session is going (section 4); `run` gives its id |
| `file.stale` | An editing command whose `expected_revision` is not the revision of the file (section 9); `message` gives the current one. Also `history.undo` or `history.redo` when a file of the step changed since: the step is not replayed over that change |
| `file.unparsed` | An editing command on a file whose text does not parse (9.2) |
| `path.exists` | A new function or type in a file that already exists; a new project in a folder that is not empty; a diagram exported over a file that is not one |
| `edit.unknown` | A node, value, wire, terminal, structure or arm that the function does not have (9.2); `expected` gives the nearest names |
| `edit.ambiguous` | A name that names several things, such as a name defined in two arms; `expected` lists them |
| `name.taken`, `name.invalid` | A new name that the function already binds, or that only a wire gives (notation 2.4), or that is the name of a library that the command imports; an input or an output that bears the name of a library that the command imports (9.2); a name that is not an identifier, or is a keyword. For a library, a name that the project or LabCraft has already; when another library of `dependencies` uses one that would be copied, `needs` gives those to copy too (9.12) |
| `wire.occupied` | An input that is already wired or that holds a constant, without `replace` (6.7); `message` says what is there |
| `wire.type_mismatch` | A value or a constant of a type that the input does not take, without `accept_mismatch`; `message` gives both types |
| `wire.cycle`, `wire.out_of_scope` | A wire that would close a cycle, or an editing command, with the exceptions of 6.7, that would write a body whose lines wait for one another by the names they read, that of a unit or a category too (spec 5.2); a text that had such a cycle, or a name or a label defined twice, before the command is still edited; a wire from a value that the input cannot see (6.7) |
| `history.empty`, `history.not_yours` | Nothing to undo or redo, or nowhere to go back or forward (6.7); a step that an agent may not undo, since it is not its own (9.5) |
| `library.left_behind` | A `library.move` after which a file could not name what it uses, or two libraries would use each other (9.12); `needs` gives the files that would have to move too, an empty list when no move of more files would do |
| `library.missing` | A `library.move` after which a file moved would not find a library that it uses: one that only the `dependencies` of the library it leaves name. A library of another folder, to link or to copy, that would not find in the project a library that it uses, or that is not where its entry says (9.12) |
| `gesture.busy` | An editing command of an agent waited 30 s for the end of a gesture of the user, and changed nothing (9.1) |
| `agent.not_allowed` | A command of an agent attached to the IDE that its policy does not allow, that the user refused or did not answer in time, or that only the window calls ([ide.md](ide.md), 8). A command of any agent, attached or not, that reads a folder outside the project (9.12) |
| `internal` | A bug of LabCraft, caught: `message` says where. The session goes on |

A request too large to read is not a command error: no command was reached ([mcp.md](mcp.md), section 5).

## 4. Long commands: runs

A run can last for days on a bench, or a few milliseconds of real time in deterministic mode. It follows
the task model of SolidCraft (`render.start`, `render.status`, `render.cancel`), with one change for
agents: **`run.start` waits**. It returns the report of the run if the run ends within `wait` (30 s by
default, at most 300 s), which is what nearly every deterministic run does, so that one call
runs a program and reads its result. Otherwise it returns, here for a run of `two_benches` whose `count` and
`period` keep it going past the wait,

```json
{
  "schema": "labcraft-run/1", "status": "running", "run": "r3", "function": "two_benches",
  "mode": "real_time", "outputs": [], "clock": { "real_ms": 30000 },
  "resources": { "opened": 2, "open": [], "leaked": [] },
  "loops": [ { "function": "two_benches", "node": "n_a", "iteration": 4 },
             { "function": "two_benches", "node": "n_b", "iteration": 4 } ],
  "check": {
    "summary": { "libraries": 1, "functions": 2, "types": 0, "errors": 0, "warnings": 0, "truncated": false },
    "diagnostics": []
  }
}
```

and the run goes on. The report of a run going also holds `console`, the lines the program wrote so far with
`console.write_line` (section 7), when it wrote some. `run.wait` waits again and returns the same thing; `run.status` returns at once;
`run.set_element` sets a panel element of the running function (Q-20, [cli.md](cli.md), section 6.4);
`run.abort` aborts it (spec 8.2) and returns its final report.

- **The default wait stays under the timeouts of clients.** Many MCP clients give up on a request after
  60 s, and a cancelled request gets no answer, so a wait as long as that would lose the id of the run.
  A client that allows longer calls may ask for a longer `wait`.
- **The run id is optional.** `run.wait`, `run.status`, `run.set_element` and `run.abort` act on the run
  of the session when `run` is not given, so an agent that lost the id can still follow or stop its run.
  With no run going, `run.wait`, `run.status` and `run.abort` return the final report of the last run,
  with the status it ended with, and give `run.unknown` if there was none; `run.set_element` gives
  `run.unknown`.
- **One run at a time per session**: a second `run.start` gets `run.busy`, which gives the id
  of the run going. A simulation belongs to its run, so two runs never share an instrument, but one at a
  time keeps reports, traces and the panel unambiguous for whoever reads them.
- **A run id** (`r1`, `r2`…) is given by the session. The session keeps the reports of its last 16 runs; an older id gets `run.unknown`.
- **A run never outlives its session.** When the MCP client goes away, its run is aborted.

## 5. Values in JSON

Arguments, outputs, panel elements and the trace write values the same way. A value is read and written
**against its type**, which the report gives next to it and the trace with each frame (section 8), so the
encoding stays short. The keys of every object of a result, a report or a trace come in the order the tool writes them:
the fields of a struct in their declared order, a report in the order of section 7, a result in the order of its
example, the same through `--json` and MCP:

| Type | JSON | Example |
|---|---|---|
| `bool` | a boolean | `true` |
| integers | a number, exact; an `i64` or `u64` beyond ±(2^53−1) as a string of digits | `12`, `"9007199254740993"` |
| `f32`, `f64` without a unit | a number: the fewest digits that read back the same, in decimal notation from 10^-5 up to below 10^16 and with an exponent outside, written as the language writes it (`1.5e-7`, `1e16`); between two texts as short and as near, the one whose last digit is even, as Python writes them (`1658206780088562.2`); a float with no fraction keeps `.0`, so that it is not taken for an integer; `"nan"`, `"inf"`, `"-inf"` | `0.5`, `12.0`, `0.0015` |
| a number with a unit | a string, as the language writes a constant, in the unit of the type: the number as above, a space, the unit | `"230.03 V"`, `"-0.0015 A"`, `"-3.0 mV"` (an `f64[mV]`; the same value in an `f64[V]` is `"-0.003 V"`) |
| `duration` | a string, written in seconds, exactly from its nanoseconds; read in any unit of time | `"0.1 s"`, `"2 s"`; `"100 ms"` as an argument |
| `c64`, `c128` | `{ "re": …, "im": … }`, each as above | `{ "re": "1.0 V", "im": "0.0 V" }` |
| `string` | a string | `"MEAS:VOLT:DC?"` |
| `bytes` | `{ "base64": "…" }` | |
| `timestamp` | a string, RFC 3339, UTC, to the nanosecond. In deterministic mode, a time of the simulated clock, which starts at `1970-01-01T00:00:00Z` (Q-21, spec 7.2) | `"2026-11-08T12:00:00.000000250Z"` in real time, `"1970-01-01T00:00:00.100000000Z"` 100 ms into a deterministic run |
| array | an array; an `[f64; 2]` is an array of rows | `[1, 2]`, `[[1, 2], [3, 4]]` |
| struct, `waveform` | an object, fields in declared order | `{ "t0": …, "dt": "0.001 s", "samples": […] }` |
| enumeration | a variant without values as a string, `Type.Variant`; with values, an object of one key | `"Verdict.Pass"`, `{ "Reading.Value": ["230.0 V"] }` |
| `error` | `null` for `none`; otherwise an object (spec 7.1) | below |
| opaque, function reference | an object that names it, read-only; the default of an opaque type designates nothing, and that of a function type no function (Q-21) | `{ "opaque": "visa.sim.instrument", "resource": "SIM::DMM0", "open": false }`, `{ "opaque": "net.connection", "open": false }`, `{ "function": "measure" }`, `{ "function": "core.add" }`, `{ "function": null }` |
| queue, notifier | an object that names its type, read-only | `{ "opaque": "queue<f64[V]>" }`, `{ "opaque": "notifier<bool>" }` |

```json
{
  "category": "io.timeout", "code": -1073807339,
  "message": "no answer to `MEAS:VOLT:DC?` within 2 s",
  "origin": { "function": "scpi.query_f64", "node": "text", "file": "<labcraft>/scpi/query_f64.lcf", "line": 20,
              "callers": [ { "function": "check_voltage", "node": "dmm2", "file": "check_voltage.lcf", "line": 15 } ] },
  "others": []
}
```

`origin` is the node that made the error, always in a function written in LabCraft: the call of the primitive or of
the library function that failed (`text`, the `visa.query` inside `scpi.query_f64`, not `visa.query` itself). It gives
its `function`, its `node`, named as in section 8, its `file`, a path as reports write it (`<labcraft>/…` for a shipped
library), and the `line` where its statement starts. `callers` are the nodes of the calls that led there, innermost
first, up to the top-level function, each the same way, and `[]` for an error made in the top-level function; they are
cut as any list (section 2).

`others` is flat: the errors that `errors.merge` gathered, each without its own `others`, however they
were merged, at most 32, then `others_more` gives how many are left out.

Every key of an error is written, even empty: `message` is `""` for an error with no message, `others` is `[]` when
nothing was merged. Only `others_more` is left out, when nothing is cut, and the `others` of an error listed in `others`,
which has none of its own.

- **An argument** takes the same forms, and a little more, since it is converted as a literal of the
  language is (spec 3.4, literals; cli.md, section 6.3): `"230 V"`, `"230V"` or `"0.23 kV"` for an
  `f64[V]`, `2` for an `f64`, `0.5` for an `f32`, `"Verdict.Pass"` or `"Pass"` for a `Verdict`. A number
  with no unit is not accepted for a type with a unit or a `duration`: the unit is what the run cannot
  guess. An argument that does not convert is a diagnostic of the run, with the name of the input
  (section 7).
- **Durations given to a command** (`wait`, `timeout`, the times of `set`) take the form of a `duration`:
  `"30 s"`, `"500 ms"`.
- **Order.** Objects and lists keep the order of the program: inputs and outputs in the order of the
  signature, the values of a node in the order of its outputs, the types of a frame in the order of the
  lines, resources in the order they were opened, loops in the global order of spec 8, whatever
  `schedule_seed`, so that each loop comes before the loops inside it. Resources are in code point order
  of their names (section 7). So two runs of one program write the same text, apart from the clock of real
  time.
- **A value too large for a report** is cut in the report, never in the program:
  - an array of more than 64 elements shows `{ "$len": 100000, "$head": [ …16 elements… ] }`, at every
    level of nesting;
  - a string over 1,000 code points shows `{ "$len": 4000, "$head": "…" }`, so that a string that ends
    with `…` is never taken for a cut one; `bytes` over 1,000 bytes show
    `{ "$len": 4000, "$head": { "base64": "…" } }`, the first 1,000 bytes;
  - beyond that, **each value has a budget** of 64 KiB of JSON, and a depth of 64 levels: once either is
    spent, what is left of it shows as `{ "$cut": true }`: in an array, in the place of the elements left; in an
    object, as the value of the field that does not fit, or, when its name does not fit either, as the member
    `"$cut": true` that ends the object. A level is an array or an object, the
    two of `$len` and `$head` and the mark of a cut included. A struct, deep arrays or many strings cannot pass it,
    and a client's JSON reader never meets a document deeper than it reads.

  A name of the language never starts with `$`, so an object whose keys start with `$` is a cut, never a
  struct. The trace cuts the same way.

## 6. The catalog

What an agent needs to write, check, run and fix a program, and nothing it does not. A command marked
`direct` is a tool of its own, and the MCP server reaches the others through
`commands_execute` ([mcp.md](mcp.md), section 2). Parameters in *italics* are optional.

### 6.1 Learning the language

| Command | Parameters | Returns |
|---|---|---|
| `guide.read` | *`skill`*, *`file`* (`SKILL.md`) | The skills of `skills/`, from the copies built into LabCraft: without `skill`, each skill with its name and the line that says when to use it, followed by the `SKILL.md` of the skill that writes a program, so that one call starts the loop; with one, that file of it, in Markdown. The same files that a client which supports skills installs, so there is one text to keep right. Never reads a path from disk; an unknown skill or file is `params.invalid`, with the choices in `expected`. No skill holds the programs of the acceptance scenarios |
| `functions.list` | *`library`*, *`filter`*, *`docs`* (`false`) | Every function and type the project can call: primitives (`core`, `string`, `array`, `errors`, `time`, `ui`, `bytes`, `queue`, `notifier`), shipped libraries (`visa`, `scpi`, `net`, `serial`, `file`, `csv`, `console`), the project's own, and those of the libraries of its `dependencies` with their sub-libraries (`meas.read_volts`, whose `file` is `<linked>/meas/read_volts.lcf`; 9.12), but not those that only another library names. Each as a signature written in the language, as appendix A writes it (`fn visa.open(resource: string, timeout: duration = 2 s, err: error = none) -> (session: visa.Session, err: error)`), with `always`, its error categories, and the first line of its documentation; with `docs`, all of it, and the description of each input and output. `filter` keeps the names that contain it. A private function or type (spec 4.4) of a library of the project has `"private": true`: only the files directly in the folder of its library can name it, and the command, which has no function to judge from, leaves that to its reader. So has one of a library of `dependencies`, which no file of the project can name. Those come last: the bound of 1,000 entries leaves them out first. Those of the other libraries are left out |
| `functions.block` | *`name`* (a function or a primitive, as a call names it: `core.add`, `visa.write`, `settle`; a name alone is a function of the library of `file`, or else of the project), `file` (the file of the function it would be added to, as `node.add` takes it), *`names`* (in place of `name`, at most 256 of them: the drawing of each), *`outside`* (`false`) | One call of it alone, as the function of `file` in the folder open draws it once `node.add` adds it there: its block, its terminals and where they are, in the view of a node that the settings give, compact or, with `view.standard_everywhere`, standard (9.7), and the values of the notation in force. `{ "block": { "drawing", "inputs", "outputs", "into" } }`: `drawing` the call on the empty canvas, as `labcraft-diagram` writes a drawing; `inputs` the terminal of each parameter in order, by its index in the `ports` of the drawings, `null` for one that no wire reaches; `outputs` that of each output; `into` for each parameter the call once a wire goes into it (`node.add` with `into`), the required inputs it leaves unwired drawn as holes, the pill `?` dashed in `select.stroke` where a constant of that input would sit (visual notation 2.5), `null` for a parameter that cannot take a wire. `block` is `null` for a name that gives no block (a type, a name that is not there). With `names` in place of `name`, `{ "drawings": { name: … } }`: for each name, once however often it is given, the `drawing` of its call alone, without `into` and the rest, `null` for one that gives no block or fails to draw, a library that the folder does not use checked once for all its names: the grid of the palette asks so for the cells it shows (ide.md 4). Neither `name` nor `names` is `params.missing`; both, or more than 256 names, `params.invalid`. A library that the folder does not use yet is found as `node.add` finds it, which adds its `use`. No folder open, or a `file` it does not hold, is `params.invalid`. The IDE draws with it the ghost of a function dragged from the palette (visual notation 2.5), the blocks of the grid of the palette (ide.md 4), and those of the page of a library (ide.md 3), with `outside`: each as another library than that of `file` draws it, with the band of its library |

`guide.read` returns, without `skill`, `{ "skills": [{ "name", "description", "files" }], "skill", "file", "text" }`:
each skill with the `description` of its `SKILL.md` and the paths of its files, then the `SKILL.md` of
`labcraft-writing`; with `skill`, `{ "skill", "file", "text" }`. The schema of `skill` lists the skills (`enum`), so
an agent sees them before its first call. The text is the file as `skills/` holds it, front matter included.

`functions.list` answers "what can I call" in one call: an agent writing its first program calls it
once, with no filter. The project's own entries come from the last `check`, so they agree with it. It
lists at most 1,000 entries, primitives and shipped libraries first, those of `dependencies` last, from 5,000 files and as many folders of theirs at most *(proposed)*, then says `truncated`:
`library` or `filter` narrow it. Each entry is `{ "name", "library", "kind", "signature" }`, `kind` being
`function` or `type`, with `file`, the file that declares it as reports show it (`check_voltage.lcf`, `<labcraft>/visa/open.lcf`
for a shipped one; none for a primitive, whose signature is that of appendix A), and `always`, `categories` and `doc`
when they have something to say, each line of `doc` cut
past 200 code points, as a message is; `library` is `""` for the root, whose functions are named without one; a type of a
library is named by it in the signatures (`session: visa.Session`), as a program that uses it writes it. The
categories of a function of a library are those its manifest declares for the library, which say no more.

Beside its signature, which stays the text to read, each entry gives its types as data, so that a client never reads
the signature again: a function its `inputs` and `outputs`; a type its `fields` (a struct), its `variants` (an enum,
each `{ "name", "values" }`) or `is` (an alias, what it names); an opaque type none of them. Each input, output, field
and value is `{ "name", "type", "fit" }`, `name` absent for a value of a variant, `type` the type as the signature
writes it, and `fit` what the rule of fit (spec 3.3, 3.4) judges it by, which holds outside a check:

- `{ "number": "f64", "unit": "mV" }`: a number, its kind and its unit, `unit` absent for a number without one;
- `{ "base": "duration" }`: `bool`, `string`, `bytes`, `timestamp`, `duration` or `error`;
- `{ "variable": "T", "bound": "Number" }`: a type variable of the signature, `bound` absent when it has none;
- `{ "numbers": ["A", "B"] }`: a number that the call works out from the type variables or the parameters it names
  (`A·B`, `√T`, `f64[unit]`);
- `{ "array": { "variable": "T" }, "dimensions": 2 }`: an array of a type variable, `dimensions` absent when the type
  does not write them; any other array is a `shape`, and so is one in more than 16 arrays;
- `{ "shape": "visa.Session" }`: any other type, by its text; two such types match when their texts are equal, a `…`
  matching any part (`fn(…) -> (…)`, the input of `core.call`, takes any function). A shape that writes type variables of
  the signature names them, `{ "shape": "queue<T>", "variables": ["T"] }`: each stands for one type, the same at each
  place, so `queue<T>` takes `queue<f64[A]>`. An alias
  is followed to what it names, across libraries: an output of type `psu.Session`, an alias of `visa.Session`, has the
  fit `{ "shape": "visa.Session" }`, and one of an alias of `f64[mV]` the fit of that number.

An input also says, only when it is true, `required` (no default, and not variadic), `variadic`, `named_only` (a
default after a variadic parameter, wired by name only, R-11) and `literal` (it takes only text written in the call,
never a wire: a `kind` parameter, the template of `string.format`); a `literal` input has no `fit`. With `docs`,
an input or an output that its file describes (spec 4) has that text in `doc`, its lines joined and each cut as those of
the documentation are; the signature never holds it. What a signature
writes `…` (the inputs that the template of `string.format` adds, the outputs of `core.call`) is not listed. The
typed parts of one entry hold about 64 KiB at most, each type cut as a signature is: past that, the
rest is left out and the entry says `truncated`; a `doc` does not count in it. So `visa.open` is:

```json
{
  "name": "visa.open",
  "library": "visa",
  "kind": "function",
  "signature": "fn visa.open(resource: string, timeout: duration = 2 s, err: error = none) -> (session: visa.Session, err: error)",
  "inputs": [
    { "name": "resource", "type": "string", "fit": { "base": "string" }, "required": true },
    { "name": "timeout", "type": "duration", "fit": { "base": "duration" } },
    { "name": "err", "type": "error", "fit": { "base": "error" } }
  ],
  "outputs": [
    { "name": "session", "type": "visa.Session", "fit": { "shape": "visa.Session" } },
    { "name": "err", "type": "error", "fit": { "base": "error" } }
  ],
  "categories": ["io.closed", "io.invalid_text", "io.timeout", "io.unsupported", "visa.invalid_session", "visa.resource_not_found"],
  "doc": "Opens a session on the instrument with that name; on any failure, the session is `Closed`."
}
```

### 6.2 Files and libraries

| Command | Parameters | Returns |
|---|---|---|
| `project.describe` | | The root, its libraries (folders, sub-libraries), their `.lcf` and `.lct` files with what each declares, the simulation files with the resources they define, none for a file that is not valid (those of the project, and those shipped with `visa`, as `<labcraft>/visa/sim/…`), and the summary of a `check` of the root (cli.md, section 4.2), without its diagnostics: `{ "root", "libraries": [{ "library", "folder", "files": [{ "file", "declares" }] }], "simulations": [{ "file", "resources", "valid" }], "summary", "truncated" }`, a simulation file `valid` when `simulation.describe` gives it no diagnostic, the root being the library `""` in the folder `.`. At most 1,000 files listed, and at most 8 MiB of `.toml` files read to find the simulation files, those over `--max-file-size` not counted, then `truncated` |
| `file.read` | `path`, *`from`* (1), *`lines`* (all) | The text of a `.lcf`, `.lct` or simulation file of the project, of a shipped library or of one of `dependencies` (`<linked>/meas/read_volts.lcf`, 9.12), from line `from`: `{ "file": …, "text": …, "from": 1, "lines": 120, "lines_total": 120, "truncated": false }`. At most 1 MiB of text per call, counted as JSON writes it, cut at the end of a line, then `truncated`: the next call starts at `from + lines`. A line longer than that is cut at the end of a character, and counts as read |
| `file.write` | `path`, `text`, *`check`* (`true`) | Writes the file, atomically, creating its folder if needed. With `check`, then checks the root and returns its report (`labcraft-check/1`), as `library.check` would: one call writes and checks. `text` holds at most 4 MiB, whatever `--max-file-size`, so that a request stays within the bound of [mcp.md](mcp.md), section 5; a larger file is `file.too_large`. A step of history (9.1), signed by its caller, which undo reverses; none when the bytes are those of the file, or when the file it replaces is over `--max-file-size`, since the history cannot keep it |
| `file.rename` | `from`, `to` | Renames a file in the project, a change of case alone included (R-22: the fix of `LC2023` can be a new name), then checks as `file.write` does. A final `/` or `.` of `to` names no file: `b.lcf/` is `b.lcf`. A step of history (9.1): the file is removed under its old name and made under the new one |
| `file.delete` | `path` | Deletes a `.lcf`, `.lct` or simulation file of the project, then checks. A step of history (9.1), which undo reverses; none for a file over `--max-file-size`, which the history cannot keep: the step then holds the change of the list below alone, when there is one. The name that the file declares leaves the list `private` of its library (spec 4.4), in the same step, unless another file declares it, or may, not being readable now. The manifest goes too when nothing else is in it. A manifest that is not TOML or not UTF-8 and holds the name is `file.unparsed`, one that cannot be read or is over the limit is `file.unreadable` or `file.too_large`, and nothing is deleted |
| `library.check` | *`folder`* (the root), *`deny_warnings`* (`false`) | `labcraft-check/1`, exactly what `labcraft-cli check --json` gives (cli.md, section 4.2) |
| `file.format` | `path` (a file or a folder), *`check_only`* (`false`) | `labcraft-fmt/1`, exactly what `labcraft-cli fmt --json` gives. The files it rewrites are one step of history (9.1) |
| `project.uses` | *`function`*, *`type`*, *`element`*, *`limit`* (`200`), 1000 at most | Every use in the project of a function (`settle`, `bench.width`, `core.add`), of a type (`bench.Step`), or of an element of the front panel of `function`: `function` or `type` is given, never both, and each name is as a call from the root of the project writes it. It gives what the check resolves, not a search in the text: a call of the function and a function passed by its name; a type where it is written, a member of it read or a value of it built; an element named by `ui.get`, `ui.set`, an argument or an arm of an `events`, but not by the input or the output that it shows. Returns `{ "uses": [{ "function", "file", "node", "line", "text" }], "unread", "truncated" }`: `node`, or what takes its place, `type` in place of `function`, `line` and `unread` are as `type.uses` gives them (6.7), and `text` is the first line of the text of the node. A name that is nothing in the project is `params.invalid`. It changes nothing |
| `project.search` | `text`, *`match_case`* (`false`), *`whole_word`* (`false`), *`kinds`*, *`libraries`* (`false`), *`file`*, *`limit`* (`200`), 1000 at most | Where the project says `text`, 1000 bytes at most, on one line. It is looked for as it is written, and no character of it is special. The kinds, every one unless `kinds` says which: `name`, a name where it is given, not where it is read: that of a function, a type, a value, a label, an input, an output, an element of a panel, a field or a variant, and, as a name of its node, the function that a node calls or the type that it builds; `constant`, a constant whole, as the diagram shows it (`240 V`, `"MEAS:VOLT:DC?"`), a variant with its type (`State.Live`), a function passed by its name, and the pattern of an arm; `documentation`, a line of documentation or a comment. The names that one line gives to one node are one result. Small and capital letters are the same unless `match_case`; `whole_word` leaves out what is a part of a longer name. `libraries` adds the shipped libraries, after the project, but those of primitives (`core`, `array`), which have no diagram. `file` looks in one program alone, of the project (`main.lcf`) or of a shipped library (`<labcraft>/visa/open.lcf`) or one of `dependencies` (`<linked>/meas/within.lcf`), whatever `libraries` says; one that is not there is `params.invalid`. Returns `{ "results": [{ "function", "file", "node", "line", "kind", "text", "match" }], "unread", "truncated", "timed_out" }`: what holds a result is named as `project.uses` names it, with none of `node`, `terminal`, `value` and `element` for the function or the type itself; `arm`, there when `node` is a structure and one of its arms says it (a value that it yields, its pattern), is the rank of that arm from 0, as `view.set_state` takes it; a line of documentation is held by what it describes; `text` is the line of the name, from the start of what holds it when that is near on that line, the constant or the line of documentation, cut around what matches when it is long, and `match` is `[start, length]` in it, in code points. The programs that do not read are in `unread`, and are not searched. It stops at `limit` results, with `truncated`, or after a second, the checks of the project and of the libraries not counted, with `timed_out`, and gives what it found until then. It changes nothing |

`file.write` writes the text as given, but for two changes: CR LF becomes LF, as the repository keeps
its programs (cli.md, section 1 reads both), and the entries of `layout` of a node that the text renamed take its new
name (spec 11, 9.1), which an agent never writes. It does not reformat, so that the next edit of an agent finds
the file it wrote; `file.format` puts it in canonical form when asked. It checks the root, and not the
library of the file alone, since `use` is resolved from the folder that `check` is given (cli.md,
section 3): the report is the one `library.check` gives. Writing only programs and simulation files keeps
an agent inside what LabCraft knows; other files are written by the client's own tools, if it has any.

**The session keeps its last `check`**, so that a command that checks answers quickly
whatever the size of the project, well under the timeouts of clients ([mcp.md](mcp.md), section 1):

- When the session starts, it checks the root in the background and keeps the result.
- Before a command that reports a check, the session reads the files again and compares them with those the check
  read (their content, and the files each folder holds), so that a file written by the client's own tools is seen,
  even one rewritten with the same size within one tick of the clock of the file system. When nothing changed, the
  kept report is given at once; when something did, the folder is checked again, whole
  (`examples/` takes 45 ms, 21,000 files 2.7 s). Checking again only the
  library of a change and those that use it is for later, when a measure asks for it.
- The report is always the one a full `check` of the root would give: keeping work is a speed, never a
  different answer. A command that needs the first check before it has ended waits for it, except
  `project.describe`, whose summary then says `"pending": true`, with no file saying what it declares.

How the session keeps its checks is written in the architecture (section 10.8).

### 6.3 Instruments

| Command | Parameters | Returns |
|---|---|---|
| `simulation.describe` | `path` | What a simulation file of the project or of `<labcraft>/visa/sim/` defines, part by part, `{ "file": …, "parts": [{ "library": "visa", "description": … }] }`: for each library that simulates, the description that library gives of its part (for `visa`, each instrument with its resource, its `*IDN?` answer, its latency, the queries it answers and what each one reads, the writes it accepts, the faults it injects: [libs/visa/simulation.md](../libs/visa/simulation.md), section 9); or `{ "file": …, "diagnostics": […] }`, the diagnostics of each library, then `LC8112` for an endpoint that two libraries describe (cli.md, 6.6), as a run refuses the file. A file that is not a simulation file at all (not TOML, nested too deep, a key that no library claims: `LC8109`, `LC0007`, `LC8110`) is `file.not_simulation` by the rule of section 2, whose message gives that diagnostic; one over `--max-file-size` is `file.too_large` |

### 6.4 Runs

| Command | Parameters | Returns |
|---|---|---|
| `run.start` | `function`, *`folder`* (the root), *`sim`*, *`args`* (`{}`), *`set`* (`[]`), *`replay`*, *`panel`*, *`mode`* (`deterministic`), *`schedule_seed`*, *`timeout`*, *`max_iterations`*, *`max_nodes`*, *`max_call_depth`* (1,024), *`max_memory`* (1,073,741,824), *`max_made`*, *`max_real_time`*, *`deny_warnings`* (`false`), *`timings`* (`false`), *`trace`* (`file`), *`wait`* (`30 s`) | Checks the library, then runs the function and returns `labcraft-run/1` (section 7), or `running` (section 4). `function` is named from the root (`check_voltage`, `dmm_driver.measure`); `args` by input name (section 5), at most `--max-file-size` bytes written as JSON, as a file of `--args` (cli.md 6.3), and `set` too; `sim`, a simulation file; `set`, panel elements and the time on the clock of the run at which each is set, `[{ "element": "stop_switch", "value": true, "at": "5 s" }]` (Q-20, cli.md, section 6.4); `replay`, a trace of the project (`labcraft-trace/1`, section 8) whose settings the run takes, each at its time, before those of `set` of the same time, as `labcraft-cli run --replay` does (cli.md, section 6.4), and one that cannot be replayed refuses the run with `LC8114`; `panel`, the values of the panel by element, `{ "volts": 5.0, "fast": true }`, as the operator window starts a run (ide.md 9), which the run splits by the rule of the window: the value of an input of the function is its argument, as in `args`, whether a control shows it or not; any other element is set at 0 s as by `set`, and left out, before it is judged, when its value is its starting value (ide.md 3), so that the report and the trace name only what was changed; an `indicator` that is not at its starting value is refused with `LC8108`, as `set` refuses it, since the function writes it (#612); a `button` that is an input with no default and that neither `panel` nor `args` gives is given released, `false`, as it is at rest. The rest is judged as `args` and `set` are, at most `--max-file-size` bytes too; `panel` has no option of the command line (#554); `schedule_seed`, the seed of the order among ready nodes (scenario 3); `timings`, whether the run measures the real time of each function and of each node, given in `timings` of the report; `trace`: `file` (the default, so that whoever watches the viewer sees the values of every run on the wires), `inline` or `none` (section 8) |
| `run.wait` | *`run`*, *`wait`* (`30 s`) | The final report, or `running` again |
| `run.status` | *`run`* | The report so far, at once: `running` with the clock and where each loop is, or the final report |
| `run.panel` | *`run`*, *`since`* (0) | The values of the elements of the panel of the top-level function (spec 10), while the run goes and after it ends, until the next run of the session: `{ "run", "seq", "ended", "more", "elements": [{ "element", "frame", "value", "text", "at_ms", "by" }] }`. Each element comes at most once, with its last value, as a read of the program would see it (a press of a `button` that a read took shows `false`, set by `program`), when it changed after `since`; `since: 0` gives every element, one never set with its default and `"at_ms": null`, `"by": null`, once the top-level call has started. `text`, only for an element with a `format:` (a `numeric`), is its value as `string.format` writes a field with that format (spec 10, 5.4), which the window shows as it is; it is left out when the format cannot write the value (`LC5021`). A `chart` gives the values set after `since` that its history keeps, each as `ui.set` wrote it (a number, an array, a waveform), as `"points"` in place of `"value"`, `"from_start": true` when they are its whole history, which the reader takes in place of what it held, and `"kept"`, how many values set its history keeps now, as many of the last as a reader keeps of what it holds; its history keeps the last values set that hold its `history:` points of each curve (a waveform of 1,000 samples with `history: 500` keeps one), and never more than `history:` values set (an empty array holds no point). Values are written whole, without the `$len` and `$head` of section 5, since a widget draws all of them. `seq` is the `since` of the next call; the numbers start again with each run, so a `since` read from one run means nothing to the next. `element` is a path, one name today (a part of a composed element will be `reading.ok`); `frame` is the frame of the call (section 8), the top-level call today; `at_ms` and `by` are as in `panel` (section 7), `by` being `program` for a `ui.set`. An indicator that has the name of an output of the top-level function shows that output when the call produces it (spec 10): when the node that gives it ends, or as the call starts for an output that is an input or a constant; its `by` is `program`, and its `at_ms` that time. Neither the `panel` of the report nor the event `set` of the trace holds it, since `outputs` gives it already (#557). An answer holds at most 4 MiB of JSON, the bound of every result (section 2): when more changed, it gives the elements in the order of their changes up to that size, with `"more": true`, and its `seq` is where the next call goes on; one element larger than that comes alone in its answer, cut to fit as section 5 cuts a value past its budget, and a `chart` gives the newest of its values set that fit, as its whole history (`"from_start": true`, `kept` as many), the newest alone cut when it does not fit by itself. It reads and never waits, in either mode: a window calls it once per frame, and who watches never slows the run (architecture 13.3). No run: `run.unknown` |
| `run.queues` | *`run`* | (spec 8.3) The queues of the run that are not closed, while it goes and after it ends, until the next run of the session: `{ "run", "ended", "made", "open": [{ "function", "node", "items", "capacity" }] }`. `made` is how many queues `queue.new` made so far; `open` gives them in the order they were made, each named by where it was made, as in `waits` (section 7), with `items`, how many values it holds now, and `capacity`, how many it can; at most 1,000, then `open_more`, how many others. A queue that stays full has a consumer slower than its producer. It reads and never waits, in either mode, as `run.panel` does: the panel `Run` of the window calls it once per frame, and the run goes on meanwhile. Each number is that of the moment it is read, so that two queues of an answer can be one value apart. After the end, they are those of `queues` in the report |
| `run.set_element` | *`run`*, `element`, `value` | Sets a panel element of the running top-level function (spec 10, Q-20), in real time only: in deterministic mode the time a call arrives would date the change, and a run would no longer replay, so a change is given to `run.start` by `set`, at its time on the simulated clock, and this command is not enabled. The element and its value follow the rules of `--set` (cli.md, section 6.4), so an `indicator` is refused, as an operator cannot write one (#612), and `true` presses a `button` and `false` releases it, following its mode (spec 10); the change is seen by the reads that start after it. The run is going, so a setting that `--set` would refuse is a command error, `params.invalid`, whose `message` gives the code of cli.md, section 6.6 (`LC8108: …`, `LC8104: …`), and the run goes on; so is a value that does not fit in the memory of the run (`LC8005: …`), which counts each value its `panel` keeps until it ends. On a deterministic run, `command.not_enabled`. It returns once the run has taken the setting, between two nodes: its entry of `panel` (section 7), with `run`, as `{ "run": "r3", "element": "stop_switch", "value": true, "at_ms": 5012.25, "by": "run.set_element", "applied": true }`; a setting given as the run ends is never taken, and its entry says `"at_ms": null, "applied": false`. The window sets an element by this command when the user operates a control of the panel (9.9) |
| `run.abort` | *`run`* | Aborts the run (spec 8.2) and returns its final report, status `aborted`. A run that has already ended is left as it is, and its final report is returned with its own status (section 4) |
| `run.trace` | *`run`* or *`function`*, *`folder`* (the root), *`frame`*, *`node`*, *`event`*, *`from`* (1), *`limit`* (500) | Reads the trace written by a run (section 8), in pages: the events from number `from` that match the filters, at most `limit` (at most 2,000), with the first line of the trace, the `call` events of the frames they belong to, so that every value decodes, and `next`, the number to give as `from` for the next page, or `null`. `run` reads the trace of that run, or the one going; `function`, the last trace of that function run from `folder`; neither, the run of the session. `node` keeps the events of the nodes of that name, `frame` those of one frame, `event` those of one kind. A run with `trace: none`, or whose trace is no longer the last of its function, gives `run.unknown` with the reason |

`run.trace` is how an agent debugs a run without reading the whole trace, which can reach 256 MiB:
"what did `x` bind in each iteration" is one call with `node: "x"`. It reads the same file as the
viewer, and needs no file tool of the client.

The parameters of `run.start` are the options of `labcraft-cli run`, named in `snake_case`
(`--max-call-depth` is `max_call_depth`), with these differences: `--args FILE` and `--arg` give `args`, an object, and
`--set` gives `set`, an array; `--real-time` is `mode`; `--trace FILE` and `--no-trace` are `trace`,
which writes only under `.labcraft/runs/` and can also be `inline`; `wait` exists only for a call;
`--json`, `--lib-path` and the options of section 1 of cli.md are those of the server ([mcp.md](mcp.md),
section 1). `schedule_seed` is a number, or a string of digits beyond 2^53−1. Ranges and defaults are
written once, in [cli.md](cli.md), section 6.2.

**What `run.start` judges as the command line does.** An unknown function, an `extern` one (`LC8113`), a `folder` or a
`sim` file that does not exist or does not read, a `sim` that is not a simulation file (not TOML, `LC8109`; a key of no library,
`LC8110`), an argument or a setting that does not convert, give the report of a
`refused` run with the diagnostic of cli.md, section 6.6, as `labcraft-cli run` does, not a command error:
an agent reads one answer, whichever way it calls. A call that breaks the other rules of section 2 (a path out of
the project, a hidden one, a form that Windows reads otherwise) is a command error, and so is what the command line
calls wrong usage (cli.md, section 6.2): a time of `set` below 0, an input name or a key of `panel` that is not a name, an
element of `panel` that `args` or `set` names too, a
`schedule_seed` or a `max_real_time` with `mode: "real_time"` are `params.invalid`. `null` removes the
default of `max_iterations` and `max_nodes`, as `none` does on the command line.

### 6.5 Diagrams and the viewer

None writes a
file; the `view.*` commands change only the state of the viewer, which the session holds. The files they read are those
of the session's root, and the libraries those of its `--lib-path`, as for `library.check`: the desktop viewer makes a
session for each folder it opens, whose root that folder is. A command that writes
a file (section 6.2) leaves the viewer to read its folder again at its next command, so that what a command of the
viewer returns is never a drawing its files no longer give; a change made outside the session is drawn when the app that
watches the files says so.

| Command | Parameters | Returns |
|---|---|---|
| `diagram.svg` | The options of `labcraft-cli diagram` ([cli.md](cli.md), section 7), less the file it writes to and the folders of `--lib-path`, which are the session's: `folder`, *`functions`* (all by default), *`theme`* (`both`), *`one_ink`* (`false`) (every data wire in one ink, not in the colour of its type), *`arms`* (`all`) (or `tabs`: each `match`, `handle` and `events` in tabs, with one arm, [cli.md](cli.md), 7.2), *`max_diagram_nodes`* (20,000), *`trace`* (a trace of the project, with exactly one function in `functions`: its values on the wires, [cli.md](cli.md), 7.3), *`max_trace_size`* (536,870,912) | The SVG of each function asked for, the same as `labcraft-cli diagram --svg` writes, in the field `image` of its entry, and its report `labcraft-diagram/1` without `svg`, since no file is written, with its `trace` part when `trace` is given, so that an agent sees the drawing of what it wrote (D-18). When the result would pass the bound of a result (section 2), the SVGs give way from the last function to the first, each `image` as `{ "$cut": true }`, until it fits, and the result says `truncated`: an agent can ask for one function at a time, or use `labcraft-cli diagram`, which writes files and has no such bound |
| `diagram.export` | `function` (of the open folder, of a shipped library or of one of `dependencies`), `path` (a `.png` or a `.svg` of the project, which gives the format), *`theme`* (`light`) (or `dark`), *`values`* (`false`) (the values of the run that the window shows over the function), *`arms`* (`all`) (or `tabs`) | Writes the diagram of the function, whole, as the window draws it: the settings `view.standard_everywhere` and those of `appearance` apply, and every arm of a `match`, a `handle` and an `events` is drawn. With `arms` at `tabs`, each of them is in tabs, with the arm that the window shows, picked or taken by the run, the first for a function that no window has shown; one unfolded there (`view.set_state`) stays unfolded. The SVG has the colours of one theme as values, with no CSS variable, for a tool that is not a browser; its font is named, not embedded (notation 2.3). A PNG is drawn from that SVG with the font Hack alone, at 2 pixels for a unit; past 16,384 pixels on a side or 64 million in all, the scale goes down. Returns `{ "written": path }`, and `scale`, the pixels for a unit, for a PNG. The file is written whole or not at all, and is no step of the history: one that exists is replaced only when it is the picture of a diagram, and is `path.exists` otherwise. A function that does not draw now is `params.invalid`. It serves a session that has a viewer |
| `view.open` | `folder` (a library folder of the project, as the `folder` of `library.check`: `.` for its root) | The functions of the folder, each with its file and whether it is drawable, and the report of `check` (`labcraft-check/1`). `changed_libraries`, there only when one did, names the libraries of other folders that changed since the project was last open on this computer, once (9.12). The viewer shows the folder in place of the one open before, and watches its files. It shows the first function, in a window of its own with the setting `view.functions_in_windows`. The desktop app, opening a project, gives it back the tabs and the windows kept for it in place of the first function, unless `view.restore_tabs` is off (ide.md 3) |
| `view.show_function` | `function` (a function of the open folder, of a shipped library or of one of `dependencies`, named as the `FUNCTION` of `diagram`, cli.md 7), *`preview`* (`false`) (its tab is a preview, which the next preview replaces, ide.md 3; shown again without it, the tab stays), *`jump`* (for the window: the tab from which the user goes there, `{ "function" }` or `{ "file" }`, or `{}` for the one that the window of the project shows; `view.back` goes back to it, 6.7; without it, the tab is shown as by a click on its title) | Draws it in the viewer, as its file gives it (cli.md 7.1); returns its entry of `diagrams` in `labcraft-diagram/1` (function, file, drawn, nodes, codes). A function of a shipped library (`scpi.query_f64`, #697) is shown too, read only, drawn from its built-in file (`<labcraft>/scpi/query_f64.lcf`) as a run of a folder that uses its library would check it: every command that edits it is `path.outside_project` (9.2), and no operator window opens on it. So is one of a library of `dependencies` (`meas.read_volts`), or of a sub-library of it, drawn from its file where it is (`<linked>/meas/read_volts.lcf`) and again when that file changes. A function in a window of its own (ide.md 9) stays there: no tab opens, and its entry is returned as its window last drew it. With `view.functions_in_windows` (9.7), a function with no tab opens in a window of its own, and `preview` changes nothing. An unknown function is an error of the command |
| `view.show_file` | `file` (a `.lcf` or a `.lct` of the open folder, from its root, its folders joined by `/`, or of a shipped library, `<labcraft>/…`, or of one of `dependencies`, `<linked>/…`; or the `labcraft.toml` of a library of the folder or of `dependencies`, there or not), *`preview`* (`false`), *`jump`* (as in `view.show_function`) | Shows the function or the type of the file in its tab (ide.md 3; #360): the function of a `.lcf` as `view.show_function` shows it, and returns the same; the type of a `.lct` in its tab, on the view it had while its tab was open, else on its form, the view `type`, or on `text` when the file does not read (ide.md 3), and returns `{ "type", "file" }`. The manifest of a library shows the library in its tab, on its `page`, or on `text` when it does not read, and returns `{ "library", "file" }`; that of the root of a project, which is no library (spec 4.2), is `params.invalid`. A tab in a window of its own stays there, and one opens there with `view.functions_in_windows`, as for `view.show_function`. A file of a shipped library (`<labcraft>/visa/Address.lct`) is shown the same way, read only (#697), a type named by its library (`visa.Address`), and so is one of a library of `dependencies` (`<linked>/meas/Range.lct`). A file that gives no function, no type and no library of the folder, nor a function or a type of one of these libraries, is `params.invalid` |
| `view.set_standard_view` | `on` (boolean) | Writes `view.standard_everywhere` in the settings of the user (9.7), which shows every node in standard view (notation 3); returns the value it had, as `{ "before": false }`. Changes no file of the project; a store of the user that cannot be written is `file.unwritable` |
| `view.set_state` | `function`, `state`: the view state of notation 2.1 that the file does not hold, in part, as `{ "arms": { KEY: N }, "unfolded": { KEY: true }, "standard": { KEY: false }, "iterations": { KEY: N } }`, each part optional, `KEY` the key of a node of the drawing that follows it across a change of the file (per structure: the branch shown in tabs or unfolded; per construction: folded or not, one that a window showed with a hole staying unfolded once it is filled, until a later call folds it, notation 3.1; per node: standard view or not; per loop: the iteration chosen, from 0, kept across runs and bounded by the last of each, the last following the last of the runs to come, the loops inside going to their last unless the same call chooses theirs, notation 6.1). Choosing an iteration also gives the tabs back to the arms that the run took | The drawing's entry of `diagrams` in `labcraft-diagram/1`. A click on a tab, a fold or an iteration selector goes through it |
| `view.open_trace` | *`file`* (a trace of the project, `labcraft-trace/1`), *`function`* (the one the window of the project shows) | Shows the values of that run on the function shown in a window (notation 6.1), read with the limits of cli.md 7.4, until that window shows another function; without `file`, those of its last run again (cli.md 8). The window is the one that shows `function` (ide.md 9: the IDE names the function of the window that has focus), else `params.invalid`; without it, the window of the project. Returns the `trace` part of `labcraft-diagram/1` (file, events, status, cut, stale, ignored), or `null` when the function has no trace. A file that does not exist or does not read is `LC7101` in that part, not an error of the command |

### 6.6 The registry itself

| Command | Parameters | Returns |
|---|---|---|
| `commands.list` | *`filter`* | Each command: `id`, `summary`, `effects`, `long`, `enabled` |
| `commands.describe` | `id` | Its full description (section 1) |

### 6.7 Editing

Every command of this section also takes *`expected_revision`*, except `history.*`, `settings.*`, the commands of
the window (`project.*`, `view.*`, `agents.*`), `fragment.copy` and `type.uses`, which write nothing, `text.recovered` and
`text.discard`, which touch only the recovery folder, and `commands.execute`, whose
`params` carry the `expected_revision` of the command it runs. It is an object that maps a path to a revision, for the files that the command may write
(9.1). A file it does not name is not judged. Each row lists it. An editing command can return `params.*`, `path.*`, `file.*` (section 3), `edit.unknown`,
`edit.ambiguous`, `wire.cycle` and `internal`; a command that takes a new name, `name.taken` and `name.invalid`; a command that adds a
`use` line, `name.taken` (9.2); a command that
makes or renames a file, `path.exists`. `function.create`, `function.rename`, `type.create` and `type.rename` do not return
`wire.cycle`, nor does `text.save`, which writes the body as given. Each command of a `commands.batch` is judged alone: one that would
close a cycle is `wire.cycle`, even if a later command of the batch would take that cycle away.
Each row names only its other errors. A command that also changes other
files of the project (a rename that updates the callers) refuses, and writes nothing, when one of them does not
parse: `file.unparsed`, which names it.

**Nodes and constants**

| Command | Parameters | What it does |
|---|---|---|
| `node.add` | `file`, `call`, *`inside`* (the body of the function), *`arm`* (the first arm), *`at`* (placed automatically), *`name`* (from its output, N-14), *`into`*, *`expected_revision`* | Adds a node. `call` is what quick insertion lists (notation 2.6): a function as a call names it (`visa.open`, `settle`), a struct type or a variant that holds values (a construction, spec 5.1); a call of a generic function may give its type arguments (`queue.new<f64[A]>`, spec 3.5), judged and imported as `node.set_types` judges them. A name of the library of the file, whole or short, is written short, without a `use` (spec 4). The command adds the `use` that the file then needs, and renames a value named after its library (9.2). `inside` names a structure, and `arm` an arm of it, for a node inside it. `at` fixes the node (a `node … at` entry). Without it, the node is free and is placed near its neighbours (spec 11). `into` names a wire to insert the node into: the value enters the first input that takes its type, and the first output that the reader of the wire takes goes where the wire went, each judged as `wire.connect` judges a wire, and written as it writes one (a `core.unitless` takes the unit of the value, #833), among the first 64 inputs and the first 64 outputs; a parameter that takes only a literal (the template of `string.format`) never takes it. The notifier of an arm of an `events` (`h.source.quit`, 9.2) takes no node: `params.invalid`. When no input of the node takes the value, or none of its outputs goes where the wire went, it is `params.invalid`, and nothing is written. The required inputs stay unwired (`LC2101`, 9.1). A variadic parameter (spec 5.4) is written with two holes, `string.concat(?, ?)`, after a hole for each parameter before it; with `into`, the value takes the place of the first of the two, `string.concat(a, ?)`. `string.format` is written with the empty template, `string.format("")`. `names.node` gives its name: that of its first output, numbered when taken (`timestamp2`); an output named `result`, which says nothing, gives the name of its function, `sum`, `difference`, `product` and `ratio` for `add`, `sub`, `mul` and `div` of `core` (N-14); the other outputs are `_` until wired (9.2); a node with no output gets a label (`#beep`) |
| `node.set_template` | `file`, `node`, `template`, *`expected_revision`* | Writes the template of a `string.format` (spec 5.4), a string literal as the text writes it. Each new field gets its named input, unwired; the named argument of each field that is gone goes, with its wire; the others keep their wires, by name. A node that is not a `string.format`, or a template that is not a literal or whose fields do not read (R-12), is `params.invalid`, with the message of `check`. A field is an input of its own, by its name (`text.u`): `wire.connect` and `input.set_constant` give it by name |
| `node.set_types` | `file`, `node`, `types` (a list of types as the text writes them, `["f64[A]"]`; `[]` removes them, on any call: the fix of type arguments written by hand on a function that takes none, `LC3019`), *`expected_revision`* | Writes the type arguments of a call (spec 3.5): `queue.new<f64[A]>`, `notifier.new<bool>`, and as well `ui.get<T>` or `array.concat<f64>`. A type of a library adds its `use`, and renames a value named after that library (9.2). A node that is no call is `params.invalid`, and so are types given to a call of a function that is not generic, or more types than it has variables; a type that does not read, `params.invalid` with the message of the parser. What the new type does to the wires, `check` says (`LC3001`, `LC3019`) |
| `node.set_unit` | `file`, `node`, `unit`, *`expected_revision`* | (#378) Writes the unit of a `core.with_unit` or a `core.unitless` (spec 3.3), as the text writes it without its brackets: `V`, `kg/(m*s)`. `null` takes it away, and `check` gives `LC2101`. A text that is no unit is `params.invalid`, with the message of `check`, and so is another node; a unit of another dimension is written, and `check` says so (`LC3005`) |
| `constant.add` | `file`, `value`, *`inside`* (the body of the function), *`arm`* (the first arm), *`at`* (placed automatically), *`name`* (`constant`, numbered when taken), *`expected_revision`* | Adds a named constant (spec 5.1): `limit = 240 V`. A function reference is taken too (9.11), and so is `?`, a hole with a name, which a wire fills later (9.1). A constant that names a library that the file does not import adds its `use`, and renames a value named after that library (9.2); a `name` that is the name of that library is `name.taken` |
| `constant.set` | `file`, `constant`, `value`, *`expected_revision`* | Writes the value of the named constant `constant`, named as 9.2 names a node (`limit`), in place of the old one: `limit = 250 V`. `value` is a constant as `constant.add` reads it; `?` and what does not read as a constant are `params.invalid`. A function reference is taken too (9.11). Its type is not judged, since a named constant takes its type at each terminal it reaches (spec 3.4): `check` reports a mismatch. Its name, its wires and its place in `layout` stay, with its size when the new value can have one; only a name that is that of a library its new value imports changes, renamed by R-1 as any other value (9.2). A node that is not a named constant (a line whose value is a call, a wire or a value read) is `params.invalid` (#380). A constant that names a library that the file does not import adds its `use`, and renames a value named after that library (9.2) |
| `node.delete` | `file`, `nodes`, *`expected_revision`* | Deletes the nodes, their wires and their entries in `layout`. A structure goes with all it holds. No other node is deleted: an input that a deleted node fed becomes unwired (`LC2101` when it is required), or gets a hole where the text cannot leave it out (9.1), and an output of the function that it gave loses its value. A notifier that an arm of an `events` waits on and that does not go with it is `params.invalid`, and nothing is written: the source of an arm has no hole (spec 14.5), and the arm is not deleted with it; delete the `events` with it, or first change that source (`structure.set_patterns`) or remove that arm (`structure.remove_part`) |
| `node.move` | `file`, `nodes`, `by`, *`expected_revision`* | Moves nodes of one frame by about `[dx, dy]` and fixes each one: the first one named to the nearest point of the grid of 8 of its frame, counted from its origin (the larger coordinate on a tie), so that a node off it comes back to it, and the others by as much, so that they keep their distances (notation 2.4). A move that comes to nothing once on the grid changes nothing: no entry is written and no step of undo is made. Nodes of several frames are `params.invalid`. A node that the `layout` section cannot name (no name, or a name of several bodies, 9.2) gets a label first, from the name of its line or of what it calls, numbered when another label has it (N-14): `names.nodes` gives the nodes as named after it, and `renamed` each `@N` that became a label |
| `node.place` | `file`, `node`, `at`, *`expected_revision`* | Places one node at `at` in its frame, and fixes it. A node that the `layout` section cannot name gets a label first, as for `node.move`; `names.node` gives its name |
| `node.reframe` | `file`, `nodes`, *`inside`* (the body of the function), *`arm`* (the first arm), *`at`* (placed automatically), *`through`*, *`expected_revision`* | Moves nodes of one frame into another one, as one step of undo (visual notation 2.4, "Moving nodes into another frame"). `inside` and `arm` name the frame as for `node.add`; the frame the nodes are in, nodes of several frames, and a structure among the nodes (moving a structure into another frame comes later) are `params.invalid`. `at` places the first node in the new frame, on its grid of 8 as `node.move` places it, and the others as far, each fixed; without it, they are free and placed automatically, the `size` of a constant going with its position (spec 11). With `at`, a wire between two of the nodes keeps its route, moved as far as they are; without it, that route goes. The route of a wire that now crosses an edge goes, and the automatic routing draws it, as for `structure.surround` (9.6). Where many nodes of one name are inside one another, many bodies bind one name, or one wire has many names, the command reads only so much (architecture 12.7): past that, the names of an entry alone say whether its route goes. **What crosses the edges** is judged as for `wire.connect`, the source of an arm of an `events` reading its notifier in the frame of the structure as a node there would (spec 6.5): a value that the new frame sees is passed in (spec 6) and nothing is written for it; a value that leaves an arm, one the nodes define and that is read outside their new frame or one they read from the frame they leave, adds an output to each structure that it leaves, that arm yielding it and the other arms a hole (9.1), as "Out of an arm" says; a value that leaves a loop goes out through each loop as `through` says for it. `through` maps the name of each such value to `last`, `collect`, `carry` or a list of them, one per loop, with the meaning and the names of `wire.connect`; a value that leaves a loop and that `through` does not name is `wire.out_of_scope`, and a name of `through` that leaves no loop is `params.invalid`. So is a carry for a value whose type names a private type of another library (spec 4.4), as for `wire.connect`. The IDE fills it so that each value keeps its type, by a `last` or, for an `error`, by a carry; Alt takes the other passage (visual notation 2.4, 2.5). The nodes keep their labels and their values their names, but a value that leaves a structure: it keeps its name outside and takes a suffix inside (N-14), its readers there following; a value that was bound to an output of the function takes inside the name that inserting its node gives it, as for `structure.surround`. **Refused**, and nothing is written: a move that would make a structure read its own output, or close a cycle otherwise, `wire.cycle`; a value that a name of the new frame hides (R-3), and an order wire (`after:`) that would cross an edge (R-17), `wire.out_of_scope`; a value of the same name in the new frame, and a value named as an output of the function moved into its body, where it would give that output (R-2), `name.taken`. The entry of a node moved keeps its `view`. `names.nodes` gives the nodes as named after the move, `names.outputs` the outputs it adds, and `renamed` what it renamed |
| `node.set_view` | `file`, `nodes`, `view`, *`expected_revision`* | Writes `view standard` or `view compact` on each node; with `default`, removes it (spec 11) |
| `value.rename` | `file`, `value`, `name`, *`expected_revision`* | Renames a value or a label (`#close` to `#shut`) everywhere in the function: its readers, the source of an arm of an `events` that names a notifier, its `node` line and its `wire` lines. A name that the function already binds is `name.taken`, and so is the name of an output of the function, which only a wire gives (notation 2.4). A name that is not an identifier, or is a keyword, is `name.invalid`. An input or an output of the function is renamed by `signature.rename` (`params.invalid`). A name bound in several arms is renamed in each. `names.value` gives the new name; for a label, `names.node` |
| `node.set_label` | `file`, `line`, `label`, *`expected_revision`* | Gives a label (`#close`) to the node that starts on line `line` of the file (from 1, as diagnostics count), or replaces its label. This is the one command that names a node by its line, so that a node with no name, or with an ambiguous one, can be named (9.2). A line where no node starts is `edit.unknown`. `label` is written with or without its `#`; `names.node` gives it, `#close`. Whichever command gives a label to a node, the `wire` entries whose wire ends at that node name it by the label from then on, and those of another node of the same name keep that name (spec 11). An entry that is ambiguous (`LC5006`) follows no label when several nodes of the name read its value. Where many nodes of one name are inside one another, or one wire has many names, a command reads only so much: past that, an entry follows no label (architecture 12.7) |
| `input.set_constant` | `file`, `to`, *`arm`*, `value`, *`replace`* (`false`), *`accept_mismatch`* (`false`), *`comments_of`*, *`expected_revision`* | Writes a constant on the input (spec 5.1). A function reference is taken too (9.11). For an input that is already wired or that holds a constant, and for a constant of a type that the input does not take, `replace` and `accept_mismatch` act as in `wire.connect`. An output of the function, which a wire feeds, `after`, the template of `string.format` (`node.set_template`) and the argument of an element parameter, of a function or of `ui.get` and `ui.set`, which names an element (spec 10.1) and which `input.set_element` writes, take no constant: `params.invalid`. `comments_of` names a named constant of the function, by its name or its label as `node.delete` does: its comments are copied above the line that holds the input, under those that this line has, the one before the constant first, then the one at the end of its line. The constant stays: to move it to the input, `node.delete` comes after, in the same `commands.batch` (9.11, "What a gesture calls"). With no comment, nothing is copied; a name that nothing has is `edit.unknown`, a node that is not a named constant `params.invalid`. A constant that names a library that the file does not import adds its `use`, and renames a value named after that library (9.2) |
| `input.clear_constant` | `file`, `to`, *`arm`*, *`expected_revision`* | Removes the constant of an input: the input goes back to its default, is unwired, or gets a hole (9.1). A constant is never the text `?`: clearing is what writes a hole (`params.invalid`). A name that `check` does not know is cleared as a constant, a unit and a variant included; an argument of a name that the callee does not have goes with its name, and so does a field that the type of a construction does not have (9.1); and on `node.after`, the command takes the names not known out of the `after:`. An input that holds no constant (a wire, a hole, nothing) is `params.invalid`, and so is the argument of an element parameter, of a function or of `ui.get` and `ui.set`, which names an element (spec 10.1): `input.set_element` clears it |
| `input.set_element` | `file`, `to`, `element`, *`expected_revision`* | Writes the name of an element as the argument of an element parameter (spec 10.1), of a function or of `ui.get` and `ui.set`, in place of what it held, a wire and its `wire` entry included: an element of the panel of the function, or an element parameter of the function, which passes it further down. A call that does not give the argument gets it as `wire.connect` adds one. `element` is `null` to clear it: the argument becomes the hole `?` (9.1), which `check` gives `LC2101`, since an element parameter has no default; an argument that holds no element (absent, or a hole) is `params.invalid`. What `check` would then find wrong is `params.invalid`, whose message gives the code: for a function, a name that is neither an element nor a value (`LC2010`), a value or anything else that is no element (`LC5023`), and an element of another type (`LC5024`); for `ui.get` and `ui.set`, a name that is no element (`LC2010`), a value included; so is an `element` that is not one name, and an input that is no element parameter |
| `input.add_value` | `file`, `to`, *`count`* (1), *`expected_revision`* | Adds `count` holes `?` (1 to 256) after the last value of a variadic parameter (`e3.errs`) or the last element of an array (`k`): the pair of `input.remove_value`, which the bottom edge of the block calls (notation 2.6). A parameter given no value yet gets its first one, and a required parameter before it that the call leaves out gets a hole too, as `wire.connect` gives it one. Each hole is `LC2101` until a wire or a constant fills it. A parameter that is not variadic, a node that is no array, or a value named by its place (`e3.errs.1`) is `params.invalid`; an unknown node or parameter, `edit.unknown` |
| `input.remove_value` | `file`, `to`, *`expected_revision`* | Removes a value of a variadic parameter or an element of an array (`msg.parts.2`, `k.1`), with its wire or its constant. The values after it move up one place: this command alone moves them, on purpose (9.1), and the `wire` entries that name them follow. Another input is `params.invalid`; a place that holds no value, `edit.unknown` |

**Wires and placement**

| Command | Parameters | What it does |
|---|---|---|
| `wire.connect` | `file`, `from`, `to`, *`arm`*, *`replace`* (`false`), *`accept_mismatch`* (`false`), *`through`*, *`expected_revision`* | Wires `from` to `to` (9.2), `from` being also a path that reads a field (below); `arm` names the arm of a `yield`. **Occupied input:** an input that is already wired, or that holds a constant, is `wire.occupied`, and the message says what is there. With `replace`, the old wire and its `wire` entry go. The IDE passes `replace` for a drop on such an input, unless its setting "replace only with Alt" is on and Alt is up (notation 2.4); an agent passes it only when it means it (9.5). **Wrong type:** a value of a type that the input does not take is `wire.type_mismatch`, and the message gives both types. With `accept_mismatch`, the wire is written and `check` gives `LC3001`; the IDE passes it when its setting "accept it" is on. **Refused wires:** a wire that would close a cycle is `wire.cycle`. A wire to the template of `string.format`, which is text written in the call and has no terminal, is `params.invalid` (`node.set_template` writes it, spec 5.4), and so is a wire to the argument of an element parameter, of a function or of `ui.get` and `ui.set`, which names an element (spec 10.1): `input.set_element` writes it. So is a wire to a parameter that takes a unit (`[V]`, R-5), which `node.set_unit` writes, or an error category (`io.timeout`, R-1), which `input.set_constant` writes: both are text written in the call. A wire from a value that the input cannot see is `wire.out_of_scope`: one of a value that a name of the input's own frame hides (R-3), or one from inside a loop to outside it without `through`. **Out of a loop:** with `through`, each loop that the wire leaves, up to the frame that the input sees, takes the value out: `last`, its value at the last iteration, `last v`, its output named as `structure.add_last` names it; `collect`, an array of its values, `collect v`, its output named as `structure.add_collect` names it; or `carry`, a carry that holds its last value, `carry v2: T = ?` and `next v2 = v`, the carry and its output named after the value (N-14), of its type (without one when `check` does not know it, which `check` then reports), its initial value a hole (9.1), or `carry e2 = none` for a value of type `error`. `through` is `last`, `collect` or `carry` for every loop, or a list of them, one per loop from the inside out; a list of another length, and `carry` for a `for parallel` (spec 6.2) or for a value whose type names a private type of another library (spec 4.4), which the carry could not write, are `params.invalid`, and so is `through` on a wire that leaves no loop; an order wire (`after`) leaves no structure (R-17): `wire.out_of_scope`. With `through`, a bare name names the value inside the loop, even when an outer value of that name is seen (R-3); `node.output` names one value wherever its name is defined. An arm on the way gives the value as below. A loop whose first output changes keeps its entries of `layout`, which follow the name of its line (spec 11). **Out of an arm:** a wire from inside an arm of a `match`, a `handle` or an `events` to outside, into the frame around or into a structure beside it, adds an output to each structure that it leaves, up to the frame that both see: that arm yields it, the other arms yield a hole for it (9.1), and `names.output` gives the output that the input reads. Into another arm of the same structure, the structure would read its own output: `wire.cycle`. **Into a structure that gives nothing:** `to` naming a `match`, a `handle` or an `events` that gives nothing (`_ = match …` without a `yield`, spec 6.1), with `arm`, names the `yield` of that arm: the wire adds an output to the structure, named after the value (N-14) as "Out of an arm" names it and given by `names.output`, which that arm yields and the other arms yield a hole for (9.1). A constant there has no output to go to: `params.invalid`. **Names:** wiring a value to an output of the function names the value as notation 2.4 says, and `renamed` lists what that renamed. **A hole with a name:** `to` naming a line `b = ?` (9.2) gives the value to all that reads the hole, and the line goes, its comments before the first line that read it: what read `b`, by a wire, in an array, in an `after:`, reads the value of `from`, or the field that it names. The `wire` entries of the hole keep their points, and its notches their heights, under the name of the value; where the value has an `input` entry of its own, that one stays. Each reader is judged as the end of a wire: a value that one of them does not take, that a name of its frame hides (R-3) or that depends on the hole refuses the whole wire, with the same codes, and a field where one of them takes no field is `params.invalid`. So is a hole that nothing reads. The arms of a `match` that reads the hole stay as they are. **The unit of `core.unitless`:** a wire to `x` of a `core.unitless` that gives no unit, or a hole for it, from a value whose type is a number with a unit (`f64[V]`, as `check` types it), writes that unit as `node.set_unit` writes it (`core.unitless(v, [V])`); a unit already written stays, and a wire of a type without one writes nothing, `check` then giving `LC2101` (#833) |
| `wire.disconnect` | `file`, `wire`, *`arm`*, *`at`*, *`expected_revision`* | Removes the wire and its entry. Its input goes back to its default, is unwired, or gets a hole (9.1). A value unwired from an output of the function takes the name of another output it still gives (the first in the signature, unless that output is also an input and the value has other readers, notation 2.4), or else takes back the name of its node. `wire` ends where `wire.connect` names an input, a bound of a range also by the range alone (`b -> y.i`, 9.2): a `yield` by the output of its structure, with `arm`, which can be left out when one arm alone yields that value and the selector does not read it; a `collect` or a `last`, an `until` or `n.next.x`; the line `next x = …` of a carry goes. The notifier of an arm, `h.source.quit`, is `params.invalid`: the arm writes its source (9.2). The argument of an element parameter, of a function or of `ui.get` and `ui.set`, names an element and is no wire (spec 10.1): `params.invalid`; `input.set_element` clears it. `k -> total.k`, or `k -> total`, is also the wire to a notch that nothing in `total` reads (spec 11): its entry goes, with its route. `value -> ?` is an open wire of that value (spec 11), with *`at`*, the place of its end, when the value has several (`edit.ambiguous` without it); on another wire, `at` is `params.invalid`, and so is `arm` on an open one |
| `wire.leave` | `file`, `from`, `at`, *`via`* (a straight route), *`inside`* (the body of the function), *`arm`* (the first arm), *`expected_revision`* | Writes an open wire (spec 11): `wire from -> ? via … at (x, y)`, in the frame of the value. `from` is named as for `wire.connect`, an output without a name getting one; a label, a constant and a path are `params.invalid`. A name that several bodies bind means the value of the body of the function when it binds it; `inside`, with `arm`, means the one that the body of that structure binds, as a carry named as the output of its loop, and it is `edit.unknown` when that body binds none. An entry of that value with the same `at` is replaced, and two become one (`LC5007`). A name that several bodies bind cannot be named in `layout`: the value of `from`, when a structure holds it, then takes a name of its own, with the suffix of N-14; when it is in the body of the function, or is an input, the values of that name in the structures take one each, so that a name of the signature never changes. `renamed` lists them. `check` gives `LC5025`. What the other commands do with it is in 9.11 |
| `wire.enter` | `file`, `from`, `structure`, `y`, *`via`* (an automatic route), *`expected_revision`* | Brings a value into a structure, whether or not something there reads it yet: it writes `input total.k at y` (spec 11), the notch by which `from` enters `structure`, `y` from the origin of its frame. `from` is named as for `wire.connect`, an output without a name getting one; a label, a constant and a path are `params.invalid`. `structure` is named as a node, and one that the `layout` section cannot name gets a label first, as for `node.move`; a node that is no structure is `params.invalid`. The entry of a notch that is there is replaced. Each name of a value has its notch: with `m = k`, `k` and `m` enter by two. **Refused:** a value that the frame around the structure does not see, or whose name every body of the structure binds for itself (R-3), is `wire.out_of_scope`; a value that depends on what the structure gives, `wire.cycle`. `via` is the route outside, `wire k -> total via …`, as `wire.route` writes it. The grid of 8 and the 24 units between two notches are rules of the gesture (notation 2.6). While nothing inside reads the value, `check` gives the warning `LC5026`. `names.wire`: the wire, `k -> total.k` |
| `wire.route` | `file`, `wire`, *`arm`*, *`at`*, `via`, *`expected_revision`* | Writes `wire … via` with the points of `via` (one at least, 256 at most), in the frame of the wire (spec 11), in place of the entry that named that wire. `wire` names a wire as `wire.disconnect` does, a bound of a range by the range alone (9.2), the input left out when one wire joins them, and also a wire into a structure (`k -> total.k`; for `m = k`, that of `m` is `k -> total.m` or `m -> total.m`) or, from inside, to its `next`, `until`, `collect`, `last` or `yield` (`stop -> n`); the entry names the input only when the value reaches that node by several wires. The notifier of an arm, `h.source.quit` (9.2), is written `wire quit -> h.quit`, the input always named. `arm` names the arm of a `yield` as for `wire.disconnect`; a `yield` that several arms give to one output is named by it (`edit.ambiguous` without it), and its route is `params.invalid`, as is the route of a `yield` that bears the name of the selector, since the `layout` section keeps the automatic route of such a wire (spec 11). A wire that the function does not draw is `edit.unknown`, and a function that is not drawn `params.invalid`. A branch starts at its first point when that point lies on a wire of the same value, its junction (notation 2.4). `value -> ?` is an open wire, whose end stays, with *`at`* as for `wire.disconnect`. `names.wire`: the wire |
| `layout.arrange` | `file`, *`nodes`*, *`wires`*, *`terminals`*, *`inside`*, *`arm`*, *`expected_revision`* | Arrange (9.1). It removes the entries of what it arranges, and the automatic placement places that again around the rest, which stays fixed. It arranges the `nodes` and the routes of the wires between them, the routes of the `wires` (each named as `view.select` names it, 9.2), and the `terminals` (`input x`, `output x`, and `output scaled.latest`, an output of a structure): their `input x at y` and `output x at y` entries (spec 11). With `inside` (and `arm`), it arranges that branch. The size of a structure among the nodes it arranges goes (`frame … size`), and of each structure inside the branch it arranges; with `inside`, the structure itself keeps its size. With none of these, it arranges the whole function, and every `frame` entry goes too. "Remove the fixed position" of a node or a terminal calls it with that node or terminal. The `size` of a constant goes with its position; an open wire, `value -> ?` in `wires` too, loses its `via` points and keeps its end. The outputs of a structure it arranges (`output scaled.latest at y`) lose their entry. The notches of a structure it arranges (`input total.k at y`) lose theirs, and so does a notch among the `terminals` (`input total.k`), but one that nothing reads, which the entry alone keeps (9.11). An agent calls it only when asked to (9.1) |
| `frame.resize` | `file`, `size`, *`inside`*, *`expected_revision`* | Writes `frame size (w, h)` from `[w, h]` (spec 11), or with `inside` `frame ys size (w, h)` for that structure, measured from the origin of its frame; its entry replaces the one there. A size too small for the content is `params.invalid`, and the message gives the smallest size; `inside` on a node that is no structure is `params.invalid`. `size` `null` removes the entry, and the size is automatic again ("Remove the fixed size", visual notation 2.4). A structure that the `layout` section cannot name gets a label first, as for `node.move`; `names.nodes` gives its name |
| `node.resize` | `file`, `node`, `size`, *`expected_revision`* | Writes `size (w, h)` on the `node … at` entry of a named constant that is a text or an array (spec 11), placing it where it stands when it has no entry; `null` removes it. Another node is `params.invalid`, and so is a size below one line, with the smallest size in the message. The size of a structure is `frame.resize` |
| `terminal.move` | `file`, `terminal`, `y`, *`expected_revision`* | Writes `input x at y` or `output x at y` (spec 11), with `y` as given: the grid of 8 and the 24 units between two terminals are rules of the gesture (notation 2.4), and a file that places them closer draws them as written. `input total.k` is a notch, the square by which the outer value `k` enters the structure `total`, named as a node: it writes `input total.k at y`, `y` from the origin of the frame of `total`, for a notch that is there, read inside or not; a value that does not enter, or that enters by the header (a selector, a source or a duration of an `events`), is `edit.unknown`, and `wire.enter` brings one in. `output scaled.latest` is the output `latest` of the structure `scaled`: it writes `output scaled.latest at y`, `y` from the same origin; a carry, and the error on the bottom line, have no height to set (`params.invalid`). A structure that the `layout` section cannot name gets a label first, as for `node.move`. `names.terminal`: the terminal |

**A field of a value.** `wire.connect` takes as `from` a path that reads a field of a value, `step.high`,
`bench.source.limit` (#276), judged as a wire of the type of that field, its unit included; the argument written is that
path. A field that the struct does not have is `edit.unknown`, and `expected` gives its fields. A path that could also be read as
`node.output` (9.2) is the field, as the text of the language reads it, when that output has a name of its own, which
names it; otherwise it is `edit.ambiguous`, which a name given to that output settles. With `replace`, a path from the
same value keeps the `wire` entry of the input, since the wire is the same but for its field. A value wired with its
struct where a field would fit is still `wire.type_mismatch`, and the message names the fields that fit: it tries eight
at most, the likest first (the type expected, then a type that the bound of its variable holds, spec 3.5),
so that a field that fits past them goes unnamed. A field goes to an input of a node or of a structure (the selector of
a `match`, the `in` of a `for`); to `collect`, `last`, `until`, `yield` or `next`, an `after:`, an output of the
function or a new output of a structure or of an arm, a path is `params.invalid`, and the value itself goes there. The text
may still write a path there (spec 5.1: `collect s.high`, `top = s.high`): the rule is the command's and the gesture's, not the language's. The path may also start at `node.output`
(`@41.result.high`), and a path past the fields that the window lists (three levels down) is written all the same, as
`check` judges it.

**The block of a function and the mask of a library**

These write the file of the function whose block they change, or the manifest of its library, never the file of a
caller (spec 11.2, 11.3, 11.4). A function or a library that the project does not hold (shipped with LabCraft, or found with
`--lib-path`) is `path.outside_project`.

| Command | Parameters | What it does |
|---|---|---|
| `block.set_terminal` | `file`, `terminal`, `side`, `place`, *`expected_revision`* | Writes the line `side place name` of the `terminals` section (spec 11.2), with `input` or `output` before the name when the name alone would mean the other terminal. `terminal` is `input x` or `output x`, as `layout.arrange` names it; `side` is `top`, `left`, `right` or `bottom`; `place` is a number, `last` or `middle`. A terminal has one line: a new place replaces the old one. `null` removes the line, and the section when nothing is left in it. A place outside its side, a place that another line holds, the place of `after:`, or a change that would leave another line of the section unable to apply (a pair named alone that would follow onto a place held) is `params.invalid`; a place that a terminal holds by default is free, and that terminal takes the first free place from the top, as the defaults do. The IDE calls it on the file of the function called when a terminal of a block is dropped on a place (notation 2.4), and in the view `Block` (ide.md 3) |
| `block.set_size` | `file`, *`top`*, *`left`*, *`expected_revision`* | Writes `top N` and `left N`, `top` 1 to 64, `left` 0 to 64 (spec 11.2); `null` removes one. A size whose places cannot hold the terminals that the section names is `params.invalid`, and the message gives the smallest |
| `block.set_band` | `file`, `band`, *`expected_revision`* | Writes `band hidden`, `band inside` or `band above`; `null` removes it, and the function follows the mask of its library |
| `block.set_color` | `file`, `color`, *`expected_revision`* | Writes the line `color "#RRGGBB"` of the `terminals` section (spec 11.2), the colour of the band and, without `fill`, the tint of the body; `null` removes it, and the function follows the mask of its library. A colour that is not `#RRGGBB` is `params.invalid`; `fmt` writes it as given, in either case |
| `block.set_fill` | `file`, `fill`, *`expected_revision`* | Writes the line `fill "#RRGGBB"`, the fill of the body, as written, in both themes; `null` removes it. A colour that is not `#RRGGBB` is `params.invalid` |
| `block.set_stroke` | `file`, `stroke`, *`expected_revision`* | Writes the line `stroke "#RRGGBB"`, the colour of the outline, as written, in both themes; `null` removes it. A colour that is not `#RRGGBB` is `params.invalid` |
| `block.set_outline` | `file`, `outline`, *`expected_revision`* | Writes the `outline` section (spec 11.4) from `outline`, its items one per line (`template d`, `template primitive`, or a `path` and its pieces), in canonical form; `null` removes the section, and the block takes the outline of its mask or the ordinary one. Items that do not read or that close the section, two `path` items, two pieces for one side, a piece without a `path`, a `template` with another item, an unknown template, a `round` outside 1 to 16, an integer outside 0 to 1,024, or more than 64 corners in the body or 16 points in a piece are `params.invalid`; an outline that reads but breaks a guard of 11.4 is written, and `check` gives its warning, as the drawing judges it at every size |
| `block.reset` | `file`, *`expected_revision`* | Removes the `terminals` and `outline` sections: the block goes back to the defaults of notation 3.2, with the outline of the mask of its library when it has one |
| `library.create` | `path`, *`description`*, *`expected_revision`* | Makes a library: its folder, with those above it that are missing, and its manifest, with `name` and `version = "0.1.0"`. A folder that exists is `path.exists`; the name of a library of LabCraft (`visa`, `core`), or of one of the `dependencies` of a manifest of the project, or that a `use` of the project finds in a `--lib-path`, is `name.taken`; one that a `use` cannot write is `name.invalid`. `names.library` gives its name, and `names.folder` its folder. Undo removes the folders that it made and that hold nothing else (`history.undo`) |
| `library.describe` | `folder` (`.` for the root; `<linked>/meas` for a library of `dependencies`) | What the page of a library of the project, or of one of its `dependencies`, shows (ide.md 3); it changes nothing. Returns `{ "folder", "file", "name", "manifest", "text", "unread", "version", "description", "license", "band", "color", "copied_from", "functions", "types", "uses", "used_by", "truncated" }`. `file` is its manifest, there or not, and `manifest` whether it is there; `text` is its text, 1 MiB at most, `null` when it cannot be read, and `unread` why it does not read; `version`, `description`, `license`, and the `band` and the `color` of its mask are what it says, `null` for what it does not; `copied_from` is `{ "path", "version" }` for a copy, else `null`. Each function and each type is `{ "name", "file", "doc", "private", "reads", "outside", "outside_count" }`: `doc` is the first line of its documentation, and `outside`, for a private one, the first 10 files *(proposed)* that are not directly in the folder and name it, each `{ "function" or "type", "file", "errors" }`, `errors` the number of its `LC2027`, and `outside_count` how many such files there are. `uses` lists the libraries that it uses, less those of the primitives, each `{ "library", "from", "folder" }`, `from` being `project`, `linked` (a library of `dependencies`), `labcraft`, `lib_path` or `missing`. `used_by` lists the files outside that name something of it, each `{ "function" or "type", "file", "names", "private" }`, its private names apart. At most 5,000 functions and 5,000 types, and 200 of each other list *(proposed)*, then `truncated`. Of a library of `dependencies`, the files are named `<linked>/meas/…`, and `used_by` lists those of the project. A folder that is no library is `params.invalid`, and a library that `dependencies` does not give, or that is not found, `path.not_found` |
| `library.set_manifest` | `folder`, *`version`*, *`description`*, *`license`*, *`expected_revision`* | Writes these keys of the manifest, and keeps the rest as written, byte for byte; `null` removes one, and the manifest goes when nothing is left in it. Makes the manifest when the library has none, with its `name`, but at the root of a project, where a `name` would make a library of it (spec 4.2): it is never written there, nor in a library whose files say that name for another one, which they would no longer find. A `version` not of the form `1.2.3` is `params.invalid`. A manifest that is not TOML or not UTF-8 is `file.unparsed`, as for the three other commands of a manifest |
| `library.set_private` | `folder`, `name`, `private`, *`expected_revision`* | Puts a function or a type of the library in the list `private` (spec 4.4), as the list is written, or takes it out; the key goes with its last name, and the manifest when nothing else is in it. Makes the manifest, holding the list alone, when the library has none. What calls it from outside is not changed: `check` says so, in the `diagnostics` of the result. A name that the library does not have is `params.invalid`, except to take it out |
| `library.rename` | `folder`, `name`, *`expected_revision`* | Renames a library of the project, in one step: its folder, with all it holds, what LabCraft does not read included; the `name` of its manifest, when it gives one; and every `use` and every name written with it in the project. A name that `library.create` would refuse is refused as there; one already taken in a file it changes is `name.taken`, as for `function.rename`, and so is one that would make a `use` of the project find another library than before (spec 4.2). A file that does not parse and writes the old name is `file.unparsed`. For each, nothing is written. For a root that has a `name`, a library opened alone, the manifest and the files change, and the folder, which is the project open, keeps its name; a root without one, and a folder that is no library, are `params.invalid`. `names.library` gives its name and `names.folder` its folder after the step; `files` lists the files written, under their new paths, and not those that only moved. The paths of `dependencies` of the project that go through the folder follow it. The tabs and the windows that show its functions and its types follow it |
| `library.move` | `files`, `folder`, *`create`* (`false`), *`expected_revision`* | Moves functions and types of one library of the project, at most 256 files *(proposed)*, to the library in `folder` (`.` for the root), in one step, every call and every use following (9.12). Files of several libraries are `params.invalid`, and a folder that does not exist is `path.not_found`, unless `create` asks to make the library in the same step, as `library.create` does, with what it refuses; `create` on a folder that exists is `path.exists`. Without `create`, one that exists and holds no library becomes one, without a manifest, if a `use` can write its name. `names.files` gives the new paths, `names.library` and `names.folder` where they are, and `made_public` the names that were private. The tabs and the windows that show them follow, at undo and redo too. Files that are in that library already make no step |
| `library.add` | `from`, *`mode`* (`link`), *`expected_revision`* | Uses the library of another folder, `from`, which is absolute or from the root (9.12). `link` writes its entry in the `dependencies` of the manifest of the project, `meas = { path = "../bench_a/meas" }`, and makes the manifest when there is none; `copy` makes it a folder of the project, with the libraries of other folders that it uses. Its name is the `name` of its manifest, or that of its folder. `names.library` gives it, with `names.path` for a link, and `names.folder` and `names.libraries`, all those copied, for a copy; `left_out`, for a copy, gives the `.toml` files that do not read as simulation files and were not copied, at most 100 *(proposed)*, there only when there is one. The user's alone |
| `library.look` | `from`, *`blocks`* (`false`) | What the library of another folder holds, and what `library.add` would do with it (9.12): `{ "name", "folder", "version", "description", "functions", "types", "uses", "truncated", "link", "copy" }`. `folder` goes from the root of the project, or is absolute when no relative path leads there, as from another drive. `functions` and `types` are those directly in its folder, each `{ "name", "file", "doc", "private", "reads" }`: `doc` the first line of its documentation, or `null`, and `reads` whether its file reads; at most 5,000 of each *(proposed)*, then `truncated`. With `blocks`, the first 64 *(proposed)* public functions that read have their `block`, a drawing as `functions.block` with `names` gives it, or `null`, as for those past 4,096 inputs and outputs in all *(proposed)*. `uses` gives the libraries that it uses, those of the language left out, each `{ "library", "from", "folder" }`: `from` is `linked` (another folder, by its `dependencies` or those of the project), `project` (a folder of the project, which a copy alone would see), `labcraft`, `lib_path` or `missing`. `link` is `{ "path" }`, the path that the entry would have, `copy` is `{ "folder", "libraries" }` with `left_out` as `library.add` gives it; each is `{ "error" }` in its place when `library.add` would refuse that mode (section 3). It changes nothing. The user's alone |
| `library.copy_into_project` | `names`, *`expected_revision`* | Replaces these libraries of the `dependencies` of the project by copies, in one step, with the libraries of other folders that they use (9.12); the files that use them are not changed. At most 64 *(proposed)*, those that they bring included. `names.libraries` gives all those copied, and `left_out` what `library.add` says. The user's alone |
| `library.set_folder` | `name`, `from`, *`expected_revision`* | Writes another path for a library of the `dependencies` of the project. The library found there must have the same name, when its manifest gives one (`params.invalid`), and find what it uses, as for `library.add`. `names.library` and `names.path` give what is written. The user's alone |
| `library.unlink` | `name`, *`expected_revision`* | Removes a library from the `dependencies` of the project; the table goes with its last entry, and the manifest when nothing else is left in it. The files that use it are not changed: the `diagnostics` say which |
| `library.set_mask` | `folder`, *`band`*, *`band_place`*, *`color`*, *`fill`*, *`stroke`*, *`outline`*, *`expected_revision`* | Writes these fields of the table `[mask]` of the manifest of the library in `folder` (spec 11.3), and makes the manifest, holding the table alone, when the library has none; `null` removes one, the table when nothing is left in it, and the manifest when nothing else is left in it either. The rest of the manifest, its comments and its order are kept as written. A value that the mask refuses (a colour that is not `#RRGGBB`, a `band` that 11.3 refuses, an `outline` that `block.set_outline` would refuse) is `params.invalid`; `outline` is written as a multi-line TOML string. |

**The panel**

On the `panel` section and the `element` entries of `layout` (spec 10, 11.5), on the model of `block.*`; see 9.9.

| Command | Parameters | What it does |
|---|---|---|
| `panel.add` | `file`, `kind`, `direction` (`control` or `indicator`), *`name`* (the kind, numbered when an element, an input or an output has it: `numeric_2`), *`at`* (placed automatically), *`expected_revision`* | Adds the item `direction name: kind` to the `panel` section, and with `at` its `element` entry, at the nearest point of the grid. A kind that the table of spec 10 does not hold, or a direction that it does not take (`LC5020`), is `params.invalid`, and so is a `name` that would make `check` find the element wrong: that of an element parameter (`LC5001`), of an input or an output that its direction or its kind cannot show (`LC5002`, `LC5011`), or of an input while it has a `default:` (`LC5012`), the message giving the code. Returns `{ "element" }` |
| `panel.delete` | `file`, `elements`, *`expected_revision`* | Removes the items and their `element` entries. The `ui.get` and `ui.set` nodes that name an element stay, and `check` gives them `LC2010`; an element with the name of an input or an output leaves the input or the output as it is |
| `panel.move` | `file`, `elements`, `by`, *`expected_revision`* | Moves the elements by about `[dx, dy]` and fixes each one, as `node.move` does: the first one named to the nearest point of the grid along each axis it moves on, the others by as much. A free element gets its entry at its automatic place, moved; by `[0, 0]` nothing goes to the grid, and the free elements get their entries exactly where they are while the fixed ones stay, which the editor sends before a gesture that would make the free ones jump (spec 11.5); a move that comes back on the grid to where it started does the same |
| `panel.free` | `file`, `elements`, *`expected_revision`* | Removes their `element` entries: they are placed automatically again (spec 11.5), at the size of their kind |
| `panel.resize` | `file`, `element`, `size` (`[w, h]`, or `null`), *`expected_revision`* | Writes the `size` of its entry, on the grid, at least the least size of its kind; `null` removes it. A free element gets its entry at its automatic place |
| `panel.rename` | `file`, `element`, `name`, *`expected_revision`* | Renames the element, its entry, and in its function the `ui.get` and `ui.set` nodes, the arguments of element parameters (spec 10.1) and the sources of the arms of `events` (spec 6.5) that name it, in one step. A new name that an arm of an `events` of the function already names, a notifier for instance, is `name.taken`: that arm would hear the element (R-23). An element with the name of an input or an output is renamed with it, as `signature.rename` does, its callers included. A name that would make `check` find the element wrong, that of an element parameter (`LC5001`), of an input or an output that its direction or its kind cannot show (`LC5002`, `LC5011`), or of an input while it has a `default:` (`LC5012`), is `params.invalid`, whose message gives the code |
| `panel.set_kind` | `file`, `element`, `kind`, *`direction`* (as it is), *`expected_revision`* | Writes the kind and the direction of the element, and keeps the arguments that the new kind takes. A kind that the table of spec 10 does not hold, a kind that does not show the type that `check` gives the element (`LC5011` for the type of its input or its output, `LC3017` for that of its `default:`, `LC3001` for what a `ui.set` writes), or a direction that the kind does not take (`LC5020`) or that the name forbids (`LC5002`), is `params.invalid`, whose message gives the code |
| `panel.set_argument` | `file`, `element`, `argument`, `value` (`null` removes it), *`expected_revision`* | Writes `argument: value` in the item, in its place, or last; `value` is a constant as an argument holds it (spec 10), written as the file writes it (`"Start"`, `0.5 V`, `held`), or a JSON integer or boolean, written as it is. A constant that names a library that the file does not import adds its `use`, and renames a value named after that library (9.2). A `default:` of the wrong type or where none can be (`LC3017`, `LC5012`) and a `mode:` that is not a word of spec 10 (`LC5022`) are `params.invalid`; an argument of how the element looks is written as given, and `check` judges it (`LC5021`) |

**Structures**

| Command | Parameters | What it does |
|---|---|---|
| `structure.surround` | `file`, `kind`, *`nodes`* (none: an empty structure), *`selector`*, *`over`*, *`arm`* (the first arm; required for an `events`, its source), *`inside`* (the body of the function), *`inside_arm`* (the first arm), *`at`* (where its nodes are, or placed automatically), *`size`* (automatic), *`expected_revision`* | Puts the nodes in a new `match`, `handle`, `for`, `loop` or `events`, or makes an empty one; see 9.6. A `match` on an enumeration of a library adds its `use`, and renames a value named after that library (9.2) |
| `structure.add_arm` | `file`, `structure`, `patterns`, *`expected_revision`* | Adds an arm to a `match`, a `handle` or an `events`, with its patterns as the text writes them (`1, 3..=5`, `io.timeout(err)`), or for an `events` its source (`voltage(x)`, `stop`, `quit(asked)`, `timeout 1 s`, `timeout ?` for a duration not given yet; spec 6.5). Its `yield` gives a hole for each output of the structure (9.1); in a structure that gives nothing, it has none. The arm goes before a last arm `_`, which would take its values, and at the end otherwise. Patterns that do not read as the patterns of one arm of that kind of structure are `params.invalid`, with the message of the parser, and so are patterns that an arm has already, or for an `events` a source that an arm names already or a second `timeout` (spec 6.5). The duration of a `timeout` is judged as a wire to `h.timeout` (9.2): a value that the frame sees, and not one that the structure makes. `names.arm` gives them as the text writes them. A pattern of an enumeration of a library adds its `use`, and renames a value named after that library (9.2) |
| `structure.set_patterns` | `file`, `structure`, `arm`, `patterns`, *`expected_revision`* | Changes the patterns of an arm, or the source of an arm of an `events`. `arm` names the arm by its patterns as the text writes them (`_`, not `other`), or by its source (9.2). The nodes of the arm stay; a value that the old patterns bound and the new ones do not leaves a hole where they read it (9.1), a notifier that an arm of an `events` waits on being `params.invalid` as for `node.delete`, and a new name that the arm reads from outside, which the pattern would hide (R-3), is `name.taken`. Patterns that another arm has, a source that another arm names and a second `timeout` are `params.invalid`, and a duration is judged as `structure.add_arm` judges it. `names.arm` gives the new patterns. A pattern of an enumeration of a library adds its `use`, and renames a value named after that library (9.2) |
| `structure.add_carry` | `file`, `structure`, `name`, *`initial`* (a hole), *`type`* (that of `initial`), *`expected_revision`* | Adds `carry name = initial` to a loop (spec 6.2), after its other clauses, and its output, after the outputs of the other carries. The carry keeps `name`, though the frame around has it already: it hides it in the body (R-3). The output is also named `name`, or takes the first free name when that one is taken in the function, or that of a type or an element that R-1 refuses to a value (`k2`, N-14). With `initial` the value `name` itself (`carry k = k`), what read it in the body reads the carry (#785). Otherwise, a `name` that the body reads from outside is `name.taken`: its readers would read the carry without a word. So is a name that a clause, another carry or a line of the body binds, that of an element parameter (R-1), and that of a value with an open wire, which starts at a name that one body binds (spec 11). `initial` is a value that the frame of the loop sees, or a constant; one that the loop makes, or that depends on it, is `wire.cycle`. Without `initial`, the carry starts from a hole, and then needs `type`. A `type` of a library adds its `use`, and renames a value named after that library (9.2). A constant that names a library that the file does not import adds its `use`, and renames a value named after that library (9.2). A `name` that is the name of a library that it imports is `name.taken`. Its `next` has no line until it is wired: `check` says so. A `for parallel` takes no carry (spec 6.2): `params.invalid`. A first output that changes the name of the line of the loop takes its entries of `layout` with it (spec 11). `names.output` gives its output |
| `structure.add_clause` | `file`, `structure`, `over`, *`name`* (from the value, N-14, as 9.6 names a clause), *`expected_revision`* | Adds the clause `name in over` to a `for`, after its other `in` clauses. `over` is an array value, by its name or as `node.output` (9.2), or a range (`0..n`), as for `structure.surround`; a value that the loop makes, or that depends on it, is `wire.cycle`. `names.clause` gives its name |
| `structure.add_collect` | `file`, `structure`, `value`, *`name`* (from the value, N-14), *`y`* (an automatic height), *`expected_revision`* | Adds `collect value` to a loop, at the end of its body, and its output, after the others. `value` is a value that the body of the loop sees, by its name or as `node.output` (9.2), a constant, or `?`, a hole that a wire from inside fills later (9.1), its output then named `collected` without `name`; an outer one that the loop makes, or that depends on it, is `wire.cycle`. `y` is the height of that output, from the origin of the frame of the structure: it writes `output total.x at y` (spec 11), as `terminal.move` does, in the same step; without it, the placement chooses. A structure that the `layout` section cannot name then gets a label first, as for `node.move`. `names.output` gives its output. A constant that names a library that the file does not import adds its `use`, and renames a value named after that library (9.2) |
| `structure.add_last` | `file`, `structure`, `value`, *`name`* (from the value, N-14), *`y`* (an automatic height), *`expected_revision`* | Adds `last value` to a loop (spec 6.2), at the end of its body, and its output, after the others. `value`, `name` and `y` are as for `structure.add_collect`. `names.output` gives its output. A constant that names a library that the file does not import adds its `use`, and renames a value named after that library (9.2) |
| `structure.add_until` | `file`, `structure`, *`value`* (a hole), *`expected_revision`* | Adds `until value` to a `for` (spec 6.2), at the end of its body: the `for` then stops after the iteration where `value` is true. `value` is a value that the body sees, by its name or as `node.output` (9.2), or a hole until it is wired (9.1); a `loop`, which has its `until` already, a `for` that has one, and a `for parallel` (spec 6.2) are `params.invalid`. `structure.remove_part` with `until` takes it away again; `wire.connect` and `wire.disconnect` wire it as the `until` of a `loop` (9.2) |
| `structure.add_yield` | `file`, `structure`, `arm`, `value`, *`name`* (from the value, N-14), *`y`* (an automatic height), *`expected_revision`* | Adds an output to a `match`, a `handle` or an `events` (spec 6.1, 6.5), after the others: the arm `arm`, by its patterns as the text writes them (`_`, not `other`), yields `value`, and the other arms yield a hole for it (9.1), as a wire "Out of an arm" of `wire.connect` does. On a structure that gives nothing (`_ = match …`), it is its first output, as "Into a structure that gives nothing" adds it. `value` is a value that the arm sees, by its name or as `node.output`, a constant, or `?`, a hole there too, the output then named `value` without `name`; another path that reads a value (`p.v`, where `p` is no node) is `params.invalid`, and `node.output` of a node without that output `edit.unknown`; one that the structure makes, or that depends on it, is `wire.cycle`, and one that a name of the arm hides (R-3) `wire.out_of_scope`. The output is named after the value (N-14), as "Out of an arm" names it; `name` names it, and a name that the function already has is `name.taken`. A loop, and a node that is no structure, is `params.invalid`, and an arm it does not have `edit.unknown`, as for `structure.set_patterns`. A first output that changes the name of the line of the structure takes its entries of `layout` with it (spec 11). `y` is as for `structure.add_collect`; the first output of type `error` stays on the bottom line, and `y` is then `params.invalid`. `names.output` gives its output (#380). A constant that names a library that the file does not import adds its `use`, and renames a value named after that library (9.2). The IDE calls it for a wire dropped on the right edge of an arm, in a structure that gives nothing too |
| `structure.remove_part` | `file`, `structure`, `part`, *`expected_revision`* | Removes one part of a structure, with what it holds: an arm with its nodes, a carry with its `next`, a `collect`, a `last` or a `yield` with its output. `part` is an arm (by its patterns, by its source for an `events`), `carry x`, `in x`, `collect y`, `last y`, `yield y` (`y` is its output), or `until` of a `for`, which a `loop` keeps (`params.invalid`). Removing the last output of a `match`, a `handle` or an `events` leaves the structure giving nothing (`_ = match …`, no `yield`), with the nodes of its arms kept. The inputs that it fed become unwired, or get a hole (9.1), and a notifier that an arm of an `events` outside the part waits on is `params.invalid`, as for `node.delete`; the entries of `layout` of the structure follow the name of its line, or a label when it has none now (spec 11). The last arm of a `match`, `handle` or `events` and the last clause of a `for` are `params.invalid`: delete the structure |
| `structure.set_passage` | `file`, `structure`, `part`, `to`, *`expected_revision`* | Changes how a loop takes one value out: `part`, a `carry x`, `collect y` or `last y` as `structure.remove_part` names it, becomes a `to`: `carry`, `collect` or `last`. Its output keeps its name and what reads it, and the outputs their order (spec 6.2): the carries, then the `collect` and `last` lines in their written order. **Between `collect` and `last`**, the word of the line changes, and the type of the output with it: `check` reports a reader that does not take it. **A carry into a `collect` or a `last`:** the carry and its initial value go, and its line `next x = v` becomes `collect v` or `last v`, in its place; a node that binds `next x` binds a value named after the carry (N-14), which a new line reads after it; without a `next`, `collect ?`; the label of a line `next x = v` goes, and the `after:` that name it lose it (a `collect` takes no label). A body that reads the carry itself (`next acc = core.add(acc, x)`, an `until`) is `params.invalid`: the message names the carry. So is a carry with several `next` lines, which `check` refuses (R-6). **A `collect` or a `last` into a carry:** `carry y = none` for a value of type `error`, `carry y: T = ?` otherwise (`T`, the type of the value; none when `check` does not know it), as `wire.connect` writes it with `through`, after the other carries; the line becomes `next y = v`, in its place. A value of the body or an `in` clause named `y` would be defined twice: `params.invalid`, rename one first. A `T` that names a private type of another library (spec 4.4), which the carry could not write, is `params.invalid`. **An `error`:** a carry of one stops a `loop` on the first error (spec 6.3), a `collect` or a `last` does not: the change adds or removes that stop, and the IDE says so in the tooltip of the entry. A `for parallel` takes no carry (spec 6.2): `params.invalid`. A `to` that is already the kind of the part, an arm and an `in` clause are `params.invalid`. A first output that changes the name of the line of the loop takes its entries of `layout` with it (spec 11); an entry of a wire to the input that goes, from a value of the loop, is forgotten, unless it may be the route of another wire of that value to an input without a name (a `last`, an `until`). `names.output` gives its output |
| `structure.inline_carry` | `file`, `structure`, `carry`, *`expected_revision`* | (#808) The way back of a carry: `carry`, the name of a carry of the loop, gives way to its initial value. What read the carry in the body, in the structures it holds too, reads that value, whatever the name of the carry (`carry acc = k`: the readers of `acc` read `k`; `carry lo = step.low`: `step.low`, and `lo.margin` `step.low.margin`). A carry that starts from a constant (`carry s = 5`), or from an array (`carry v = [a, ?]`, a node, spec 5.1), leaves the line `s = 5` before the loop (spec 5.1), named as the carry was, or the first free name when the function has that one, or R-1 refuses it to a value (`s2`, N-14), which they read. The carry and its `next` go: a line `next x = v` with its label, which the `after:` that name it lose; a node that binds `next x` itself binds a value named after the carry (N-14), numbered when a unit, a category or an element of the body keeps that name (`V2`, spec 5.2), as `structure.set_passage` names it. The output of the carry goes, and what read it outside is left as `structure.remove_part` leaves it, unwired or with a hole (9.1), never wired to the initial value, which would change the result without a word. A carry that starts from a hole, which has no outer value to read, one that starts from a constant or an array and whose text writes its type (`carry n: f64 = 1`), which a named constant cannot keep (spec 5.1: `core.div` would divide integers, `[]` would have no type), and one read where the body, or a structure in it, binds another value of the name of its initial value (R-3), which the reader would read instead, are `params.invalid`, with the reason that the IDE gives in the tooltip of its entry. So are a path read where only a name goes (`carry lo = step.low` read alone in brackets, an array of one value, or as the source of an arm), and an output that an arm of an `events` waits on, as for `structure.remove_part`. The wire of the initial value keeps its route, as the wire by which the value enters the loop, for what read the carry or by a notch that `layout` places, and loses it when the value enters the loop no more. The wires inside, from the carry, keep theirs too, as those of the value read now, into a structure of the body by its name; those to the `next` go, and so do those from the output to its readers outside; an entry that would name a wire that another names already goes (spec 11). A first output that changes the name of the line of the loop takes its entries of `layout` with it. `names.value` gives the line of a constant |
| `structure.set_carry_type` | `file`, `structure`, `carry`, *`type`* (none), *`expected_revision`* | (#829) Writes, changes or removes the type of a carry (spec 6.2): `carry`, the name of a carry of the loop, writes `type`, as the text writes it (`carry k: f64 = 0`), or without `type` writes none (`carry k = 0`), and then has the type of its initial value. The carry keeps its name, its `next`, its readers and its output, which keep their wires and their entries of `layout`: `check` judges what the new type does to its initial value and its `next` (`LC3007`) and to what reads it. A carry whose initial value gives it no type, a hole or `[]` (spec 6.2), keeps the type it writes, as `structure.add_carry` needs one: without `type`, `params.invalid`. **Without `type`** the carry loses its type only when that changes nothing: when `check` gives its initial value, a constant by its own type (spec 3.4) or a value by its type, another type than the one written (`carry n: f64 = 100` would be an `i32`, and a `core.div` would divide integers), `params.invalid`, and the message gives both types; when `check` does not know one of them, it judges the result (as for `structure.inline_carry`). A `type` that its initial value does not have is written: `check` judges it (`carry acc: f64 = k`, `k` an `i32`, widens), and what its readers read is a question of its own. A `type` that does not read is `params.invalid`, and a `type` of a library adds its `use`, and renames a value named after that library (9.2). A carry that the loop does not have is `edit.unknown` |
| `structure.set_option` | `file`, `structure`, `option`, `on`, *`expected_revision`* | Turns `continue_on_error` of a `loop` (spec 6.3) or `parallel` of a `for` (spec 6.2) on or off. An option of the other kind of loop is `params.invalid`, and so is `parallel` on a `for` that has a carry or an `until` (spec 6.2) |

**Functions, signatures and types**

| Command | Parameters | What it does |
|---|---|---|
| `function.create` | `path`, *`doc`*, *`expected_revision`* | Writes a new function, `fn name() -> () {}`, named after its file (R-22). An existing file is `path.exists`; a name of a library that any file of its library imports is `name.taken` (R-1) |
| `function.extract` | `file`, `nodes`, `name`, *`expected_revision`* | Moves the nodes, of one frame, into a new function `name`, in the folder of `file`, and puts a call to it in their place, one step over both files; see 9.8. |
| `function.rename` | `file`, `name`, *`expected_revision`* | Renames the function and its file, in its folder (R-22). It updates every call and every reference to it in the project, in the same step: a call (`f(…)`, `lib.f(…)`, `a.b.f(…)` from a sub-library) and a function passed as a value (`measure: f`, or alone in an array, `[f]`), but not a value of the function that holds it whose name it bears (spec 4). A new name that a file it changes already gives a value, a generic variable or a library it uses, which would read the renamed uses as that, is `name.taken`, and nothing is written; so is a name of a library that any file of its library imports (R-1). `names.file` gives its new file; a name whose file exists is `path.exists`. The tabs and the windows that show the function follow it. The list `private` of its library (spec 4.4) follows too, the rest of the manifest kept as written. A manifest that does not read is refused as by `file.delete` (6.2), and nothing is written |
| `function.set_doc` | `file`, `doc`, *`expected_revision`* | Writes the documentation comment (`///`); an empty text removes it |
| `signature.add` | `file`, `terminal`, `type`, *`default`* (required), *`position`* (the last, before `err`), *`expected_revision`* | Adds an input (`input x`) or an output (`output x`). A `type` written `element T` makes the input an element parameter (spec 10.1, `stop: element bool`); for an output, with a `default`, or with the name of an element of the panel of the function (`LC5001`), it is `params.invalid`, whose message gives the code. Callers are not changed: a new required input gives each of them `LC2101`, and a new element parameter too, and a reference to the function as a value `LC5023` (spec 10.1). An output named like a value that a line of the body of the function binds is given by that line, as the text writes it (spec 5.2). A `type` of a library adds its `use`, and renames a value named after that library (9.2). A `default` can be a function reference (9.11). A `default` that names a library that the file does not import adds its `use`, and renames a value named after that library (9.2) |
| `signature.remove` | `file`, `terminal`, *`expected_revision`* | Removes an input or an output, and its wires in the body: what read the input becomes unwired or gets a hole (9.1), and its entry of `layout` and its line of `terminals` (spec 11, 11.2). An input that an arm of an `events` waits on is `params.invalid`, as for `node.delete`. Callers are not changed: `check` shows each of them |
| `signature.rename` | `file`, `terminal`, `name`, *`expected_revision`* | Renames an input or an output in the body, in `layout`, in the line of `terminals` that names it (spec 11.2), and in the element of the panel that shows it, a `control` for an input and an `indicator` for an output, with its entry and the `ui.get`, `ui.set` and element arguments that name it, as `panel.rename` renames them (spec 10). A new name that makes an element show the terminal when `check` would find it wrong is `params.invalid`, as for `panel.rename`. It also updates the calls that name it in the project (`high: 250 V`), and their `wire` entries (`wire x -> c.high`), in the same step |
| `signature.set_type` | `file`, `terminal`, `type`, *`expected_revision`* | Changes the type of an input or an output; `check` judges the wires that it reaches. `element T` makes an input an element parameter (spec 10.1), and `T` a value parameter again; `element T` for an output, for an input that has a default or is variadic (spec 14.2), or for one that an element of the panel of the function names (`LC5001`), is `params.invalid`. Neither the body nor the callers change: `check` judges what reads the input, what the calls give it and a reference to the function as a value (`LC5023`), as for another type. A `type` of a library adds its `use`, and renames a value named after that library (9.2) |
| `signature.update_readers` | `file`, `terminal`, *`expected_revision`* | Makes the body read an input as its type now says, once `signature.set_type` changed its kind. For an element parameter, it adds one node, `reading_now = ui.get(reading)` (the name numbered when taken, `names.node` gives it), in the frame of the function, and what read the input as a value reads that node, an `after:` included. For a value parameter, it takes the nodes `ui.get` of the input out, and what read them reads the input; a node that gives an output of the function or a `next` leaves a second name in its place (`y = reading`), and so does each of them when another value has the name of the input (`carry reading = reading`). What read a node, or waited for it, takes over its `after:`; when it cannot, since only a call has one or since a name of that `after:` means another value there, the command is `params.invalid` and names the node. The comments of a line that goes, go with it. When an element of the panel has the name of the input, the nodes read that element and nothing changes. The wires whose start changes take an automatic route. A `ui.set`, an argument or an arm of an `events` that names the input stays as it is, and a body that reads the input as its type says is not written. An output is `params.invalid` |
| `signature.set_default` | `file`, `terminal`, `default`, *`expected_revision`* | Sets the default value of an input (a constant, spec 4); `null` makes the input required. A function reference is taken too (9.11). A `default` that names a library that the file does not import adds its `use`, and renames a value named after that library (9.2) |
| `signature.set_doc` | `file`, `terminal`, `doc`, *`expected_revision`* | Writes the description of an input or an output (`///` before it, spec 4), as `function.set_doc` writes the documentation of the function; an empty text removes it. The other commands of a signature keep it with its terminal. As for them, a file that holds no function with a body, an `extern` one (spec 4.1), is `params.invalid`: its description is written in the text |
| `type.create` | `path`, `definition`, *`doc`*, *`expected_revision`* | Writes a new `.lct`: `type Name = definition`, named after its file (R-22). `definition` is a type in text (spec 3.2): one that does not read, that is more than one type, or that a section follows (`layout`), is `params.invalid`, with why. A type of a library adds its `use`, as for `type.add_member`. An existing file is `path.exists` |
| `type.rename` | `file`, `name`, *`expected_revision`* | Renames the type and its file, in its folder (R-22), and every use of it in the project, in the same step: a type written in a signature, a carry or another type (`Step`, `lib.Step`), a construction (`Step { … }`), a variant (`State.Init`, `lib.State.Init`, `a.b.State.Init`), the `default:` of an element of the `panel` (`default: Verdict.Pass`), but not a generic variable of its name. A new name taken in a file it changes is `name.taken`, and the list `private` follows, as for `function.rename`. `names.file` gives its new file; a name whose file exists is `path.exists` |
| `type.add_member` | `file`, `name`, *`type`*, *`values`*, *`position`* (the last), *`expected_revision`* | Adds a field to a struct, of `type`, or a variant to an enumeration, with the types of its `values` when it holds some. A member of that name is `name.taken`. What uses the type is not changed: a construction lacks the field, a `match` the variant, and `check` says so. A field needs its `type` and takes no `values`, a variant the reverse. A type of a library that the file does not import adds its `use`, as that of an input does (9.2). `names.member` gives its name |
| `type.rename_member` | `file`, `member`, `name`, *`expected_revision`* | Renames a field or a variant, and every use of it in the project in the same step: paths, constructions, constants and patterns. `files` lists what changed. The `wire` entries that end at the field of a construction (`wire v -> step.limit`) follow it. A member of that name is `name.taken`. The uses are those that `check` resolves, and where it gives a value no type (a generic function, a cycle), those that the signature and the lines say. What they do not tell (the value of an unknown function, a node with another number of outputs, and there an element of an array written in place or of a container in a container) stays as written, and `unresolved` lists it, `[{ "file", "line" }]`, each line once, as the files are after the step: 200 at most, then `truncated`; empty when there is none. In a `commands.batch`, it is in the result of the command. A type that has an error, or that holds a type with one, has values without a type: `params.invalid`, with the file of the error. A `.lcf` that does not parse and writes the name of the member, as a whole name, is `file.unparsed`, and nothing is written |
| `type.set_member` | `file`, `member`, *`type`*, *`values`*, *`expected_revision`* | Changes the type of a field, its unit included, or the types of the values of a variant (`[]` for none). The uses are not changed: `check` says which no longer fit. A type of a library adds its `use`, as for `type.add_member` |
| `type.move_member` | `file`, `member`, `position`, *`expected_revision`* | Moves a field or a variant to a position, from 0: its place after the command. Its comments go with it |
| `type.remove_member` | `file`, `member`, *`expected_revision`* | Removes a field or a variant. Its uses stay as written, and `check` says which are unknown. The last variant of an enumeration is `params.invalid`, and so is the last field of a struct (spec 14.3) |
| `type.set_alias` | `file`, `type`, *`expected_revision`* | Changes the type that an alias names. A struct or an enumeration is `params.invalid`, as the type of the file and as the new type: an alias names a type that exists (spec 3.2). A type of a library adds its `use`, as for `type.add_member` |
| `type.set_doc` | `file`, `doc`, *`expected_revision`* | Writes the documentation of a type, as `function.set_doc` writes that of a function; empty, removes it |
| `type.uses` | `file`, *`member`* | Where a type, or one of its members, is used in the project: each function, its file and the node, 200 at most, then `truncated`. It changes nothing. Returns `{ "uses": [{ "function", "file", "node", "line" }], "unresolved", "unread", "truncated" }`: each node once, named as the drawing names it to a command (9.2), `@N` when its name does not tell it apart, and `line` is where it starts. `value` takes the place of `node` for a line that reads a field and draws no node (`k = step.low`, spec 11). `terminal` (`input x`, `output y`) takes the place of `node` for a type or a default of the signature and for an output that a field gives without a node, `element` for a `default:` of the panel; `type` takes the place of `function` for another type that names this one. A type of a shipped library is taken too (`<labcraft>/visa/Session.lct`), and one of `dependencies` (`<linked>/meas/Range.lct`). Without `member`, it finds what `project.uses` finds (6.2). With `member`, `unresolved` lists the lines that name it after a value whose type nothing tells, as for `type.rename_member`. `unread` lists the programs of the project that do not read, whose uses are not known. Both are empty when there is none, and hold 200 at most, then `truncated`. A type that has an error, or that holds a type with one, is `params.invalid`, as for `type.rename_member` |

What the editing commands of a type refuse in common, and how those of a member count the uses they broke, is in 9.11.

**Copy and paste**

| Command | Parameters | What it does |
|---|---|---|
| `fragment.copy` | `file`, `nodes` | Returns `{ "text": … }`, the nodes as the text of a function `clipboard`, in canonical form, with the `use` they need, the wires between them and their `layout` entries counted from the top-left corner of the selection (notation 2.6). An input wired from outside is left out, or gets a hole (9.1), and the route of its wire stays behind, whatever name the value shares with one of the copy (R-3). The arm of an `events` keeps the name of the notifier that it waits on; where that is an input of the function and a line of the copy gives the output of its name (spec R-2), that line takes a suffix in the text (N-14), so that the arm does not wait on it. So does a line that gave a value from outside a second name (`d = x`, spec 11) when it becomes a hole and one node of the copy has its name: the entries of that node still name it, and what reads the line follows. Where many nodes are inside one another, many bodies bind one name, or one wire has many names, a command reads only so much: past that, such a route can come too, and when a node has the name of an output, `structure.surround`, `layout.arrange` and `function.extract` can lose the route to that output (architecture 12.7). A node without a name has no entry. Writes nothing, and is not a step of history. `file` can be one of a shipped library, `<labcraft>/scpi/query_f64.lcf`, which nothing else of this section takes: what the nodes name of that library bare is then named by it, with its `use` (`write` is copied as `visa.write`). Nodes of several frames are `params.invalid`. A text above 4 MiB is `file.too_large`, never cut |
| `fragment.paste` | `file`, `text`, `at`, *`inside`* (the body of the function), *`arm`* (the first arm), *`expected_revision`* | Puts the body of the function that `text` holds into the frame, its top-left corner at `at`, each node that has a `node … at` entry fixed. Of its `layout` section, the entries of its nodes, of their notches and outputs, and of its wires are taken (notation 2.6). It adds the `use` that the file then needs, and renames a value of the function named after its library (9.2). A name already taken in the function, labels and the outputs of the function included, gets a suffix (N-14), and its readers in the fragment follow; so does a value, the clause, carry or pattern of a structure included, that has a name that R-1 refuses to it: that of a library that the file or `text` imports (`a` for `use a.b`), of a type of the library of the file or of an element; `renamed` lists them. The suffix of a pasted value also avoids a name that the fragment still reads though nothing there binds it: beside an arm that waits on `q2`, a `q` that is taken becomes `q3`. A constant whose name nobody chose (notation 2.7, "Its name") takes the next free name of the same base: `constant9` gives `constant10`, not `constant9_2` (#741). A name that the fragment reads without binding it is left out, or gets a hole (9.1), whose line takes a suffix where that of a copy would, and the route of its wire stays behind, except past what a command reads, as for `fragment.copy`. A `text` that does not parse, or holds no function, is `params.invalid`, with the message of the parser; above 4 MiB, `file.too_large`, as for `file.write`. `names.nodes` gives the names of the nodes pasted, as a command names them; a node without a name, which a command names only by its line, is not in it |

**History, batches and settings**

| Command | Parameters | What it does |
|---|---|---|
| `history.undo` | *`step`* | Undoes the last step of the project (9.1), and returns what an editing command returns, for the files it restored. When there is nothing to undo, it is `history.empty`. With `step`, the number of the step meant (`history.list`), another step last is `file.stale` and nothing changes, so that a step that came since is never undone in its place (the notice of an agent, ide.md 8). Undoing `library.create` never removes a folder where something was put since: `kept_folders` lists those that stay, there only when there is one. For an agent, see 9.5 |
| `history.redo` | | Redoes the last step undone, under the same rules |
| `history.list` | *`limit`* (`50`) | The steps, newest first, and where undo and redo stand: `{ "steps": [{ "step", "author", "label", "files", "time" }], "undo": 42, "redo": null, "truncated": false }` |
| `commands.execute` | `id`, *`params`* (`{}`) | Runs the command `id` with `params`, as its own tool would (mcp.md 2): the MCP server reaches through it every command that is not a tool of its own. It returns what that command returns, and its errors. Its effects are those of the command it runs: the policy of an agent (ide.md 8), the author, the line of the journal and the label of the step are that command's. `commands.execute` itself and `commands.batch` are `params.invalid`, and so is `commands.execute` inside a batch |
| `commands.batch` | `commands`, *`label`* (the labels of its commands), *`expected_revision`* | Runs a list of `{ "id", "params" }` in order, as one step of undo (9.1). If one fails, nothing is written, and the command returns its error with its `index`. Otherwise it returns, for each command, its `names` and `renamed`, and, for all, one `step`, one `files`, and the `diagnostics` and `summary` of one check of the root, made at the end. It takes the commands of 6.7 that edit, and at most 1,000: `history.*`, `settings.*`, `fragment.copy`, the commands of the window, `function.create`, `function.extract`, `function.rename`, `type.create` and `type.rename`, which make or rename a file, those of a library (`library.*`), which write a manifest, and `commands.batch` itself are `params.invalid`. The `expected_revision` of the batch is judged once, before its first command; its commands do not take one (`params.unknown`). Before its commands, each node that they name by its line (`@N`, 9.2) and that the `layout` section cannot name gets its label, as `node.move` gives it, in one pass over the text before the batch, and each `@N` is read as that label (for the line of a `collect` or a `last`, the label of its loop, whose line `renamed` gives): a label that a command gives can move lines (spec 5.2), and a later `@N` would name another node. The `renamed` of the first command that names it says so. In a parameter that names a node, a wire or an input (9.2), `$i` names the node that the earlier command `i` of the batch named, its `names.node`: `[{ "id": "node.add", "params": { "file": "f.lcf", "call": "core.abs" } }, { "id": "wire.connect", "params": { "file": "f.lcf", "from": "reading", "to": "$0.x" } }]` is quick insertion from a wire (notation 2.6), one step; a node renamed later in the batch (folded into an output, given a label) keeps its `$i` under its new name. A `$i` is a whole name, at the start of the parameter or of the end of a wire after its arrow, followed by `.`, a space or nothing, its number without a leading zero (`$0`, `$0.x`, `reading -> $0.x`; not `$0x`, `$01`), and the `$i` of one command bring at most 1 MiB; otherwise, or for a `$i` of a command that is not earlier, or that named no node, it is `params.invalid`. A `wire.route` right after a `wire.connect` that folded its value into an output of the function (notation 2.4, its `renamed`), with only other `wire.route` between them, names its wire by the value it had, as the window drew it: `wire.connect` from `product` to `output o` writes `o = …`, and the `wire.route` of `product -> o` after it routes `o -> o`, the wire with bends of 9.11 (#884). Only the value of its `wire` is read so, in the same `file` |
| `settings.get` | *`key`* (all) | `{ "settings": [{ "key", "value", "from", "project" }] }`, in the order of the table of 9.7; `from` is `project`, `user` or `default`, and `project` says whether a project may hold the key. An unknown key is `params.invalid` |
| `settings.set` | `key`, `value`, *`scope`* (`user`) | Writes the setting in the store of the user or of the project (9.7), and returns `{ "before": …, "scope": "user" }`, `before` being what that store held, `null` for nothing. `value: null` takes the key out of the store: the other store or the default gives it again (`Reset`). A setting is not a program, so this is not a step of history. An unknown key, a value of the wrong type, `scope: "project"` for a key that a project may not hold, or a scope `user` for one that only a project holds, is `params.invalid` |

**The window**

The commands of the window of the IDE ([ide.md](ide.md)). They change what the window shows, and `project.new` writes the first file of a new project; none is a step of
the history; the layout they change is a setting of the user. An agent attached to the IDE may call
`view.get_state` only: the others are `agent.not_allowed` (ide.md 8). `project.*` takes a folder anywhere on the
computer, chosen by the user in a dialog of the system, so it is not a path of a project (section 2); the root of a
project keeps the rules of mcp.md 1 (the home folder and the root of a disk are refused). In `labcraft-cli` and in the MCP server alone, which
have no window, they are `command.not_enabled`. The `view.*` commands of the viewer (6.5) stay, for the window; to an attached agent, those that change
what the window shows are `agent.not_allowed` too (ide.md 8).

| Command | Parameters | What it does |
|---|---|---|
| `project.new` | `folder` | Makes the folder with `main.lcf` (`fn main() -> () {}`), and opens it with `main` shown (ide.md 10). A folder that exists and is not empty is `path.exists` |
| `project.open` | `folder` | Opens the folder as a project: in this window when it shows the start page, in a new window otherwise |
| `project.download` | | Saves the project as a zip, `NAME.zip`, `NAME` being the name of its folder: on the web page, which holds the project in memory, the files that its session holds (ide.md 12). The desktop window, whose files are on the disk, says so in a notice and saves nothing; in `labcraft-cli` and the MCP server alone it is `command.not_enabled`, and to an attached agent `agent.not_allowed`, as the other commands of the window. A project past the limits of a zip without zip64 (65,534 entries, 4 GiB) is `file.too_large`, a path that cannot name an entry `path.invalid` |
| `view.get_state` | | `{ "windows": [{ "tabs": [{ "kind", "function", "file", "view", "split", "divider" }], "shown", "selection", "zoom" }], "operator", "gesture", "truncated": false }`: the function of the operator window (9.9), or `null` when it is closed; the gesture of the user in progress, one of `rectangle`, `move`, `wire`, `route`, `resize` and `field` (a text typed and not written yet), or `null` (9.1); for each window of the project, the window of the project first and then the detached ones in the order they were detached (a detached window has the one tab of its function, its type or its library), its tabs (its `kind`, `function`, `type` or `library`; the function named as in 6.5, `null` for the two others; its file, the manifest of a library; its view among `diagram`, `text`, `block` and `panel`, `type` or `text` for a type, `page` or `text` for a library; the second view of a split or `null`; the share of the tab given to its first view, as `view.set_view` takes it, or `null` without a split), the index of the tab shown or `null` on the start page, the selection of the tab shown as the editing commands name it (9.2), as `{ "nodes", "wires", "terminals", "elements" }` (`elements`: element names, spec 10; a wire as the drawing names it, with its arm as the text writes its patterns when its name alone does not tell it apart, and without it otherwise, whatever form `view.select` was given, one per branch selected), at most 1,000 items, and the zoom. Not `view.set_state` (6.5), which sets the view state of a drawing |
| `view.select` | `function`, *`nodes`*, *`wires`*, *`terminals`*, *`elements`* (each `[]`) | Sets the selection of the window that shows the function, which `view.get_state` returns; all empty clears it. The function is the one shown, else `params.invalid`; each name names what the function has, as an editing command names it (9.2): a node, a wire that exists (by its name, or `{ "wire", "arm" }` for a `yield` that its name alone does not tell apart, 9.2; one name for each reader that a command can name, so one of them is one branch of a value, and all of them the whole value, which is how the window draws the selection, notation 2.5), `input x` or `output x`, an element of the `panel` section by its name (spec 10), else `edit.unknown` (or `edit.ambiguous`) on its parameter; at most 1,000 names. The window calls it on each click and rectangle of selection ([architecture.md](architecture.md), 12.5). A node named by its line (`@N`, 9.2) leaves the selection, with the wires into it, when the file changes so that its line names another node or none; an element leaves the selection when the file changes so that the panel no longer has an element of that name (a rename does not carry it along) |
| `view.close_function` | *`function`* (a function whose tab is open) or *`file`* (the `.lcf` or the `.lct` of a tab open, or the manifest of a library), one of the two | Closes its tab, that of a function, of a type or of a library (ide.md 3); when it was shown, the next tab is shown, else the one before it. A tab in a window of its own closes with its window (ide.md 9). Returns `{ "shown" }`, the function that the window of the project shows after, or `null` for the start page, a type or a library |
| `view.close_others` | *`function`* or *`file`* (as in `view.close_function`), a tab of the window of the project | Closes the other tabs of the window of the project; the detached windows stay (ide.md 3). When the tab shown was closed, this one is shown. A tab in a window of its own, or with no tab open, is `params.invalid`. Returns `{ "shown" }` |
| `view.close_to_the_right` | *`function`* or *`file`*, as in `view.close_others` | Closes the tabs of the window of the project after this one, as `view.close_others` does. Returns `{ "shown" }` |
| `view.close_all` | | Closes every tab of the window of the project, as `view.close_others` does, even when none is open; the centre of the window is then empty (ide.md 2). The start page, which is a tab of the window alone, closes too when the window runs the command, not when an agent does. Returns `{ "shown" }` |
| `view.move_tab` | *`function`* or *`file`* (as in `view.close_others`), `to` | Moves the tab to the place `to` among the tabs of the window of the project, the first being 0, as a drag of its title does (ide.md 3); the tabs between move by one, and the tab shown stays shown. With the tabs split in groups, the tab keeps its group: the window puts it back among the tabs of its group, in the order asked. A place past the last tab is `params.invalid`. Returns `{ "before" }`, the place it had |
| `view.set_view` | *`function`* or *`file`* (as in `view.close_function`), `view`, *`split`* (`null`), *`divider`* | Shows the function in its tab with that view, and with `split` the second view beside it: `text` with `diagram`, `block` or `panel`, or `panel` with `diagram`. The tab of a type has `type`, its form, and `text`, and that of a library `page` and `text`, without a split (ide.md 3): another view, or a split, is `params.invalid`; the view chosen stays while its tab is open. `panel` shows the front panel, alone or with `diagram` or `text`; another pair is `params.invalid`. `divider` places the line between the two views of the split, as a drag of it does (ide.md 3): the share of the tab given to the first view, above 0 and below 1, `0.5` for the halves; the window keeps each view at least 160 pixels wide whatever the share, and gives each half of a tab too narrow for both. The same view and split asked again without `divider` leave the line where it stands; another split, or one view alone, starts at the halves. `divider` without `split`, or not above 0 and below 1, is `params.invalid`. Returns `{ "before" }`, the `view`, `split` and `divider` the tab had |
| `view.back` | *`function`* or *`file`* (the tab left, shown in a window; by default the one that the window of the project shows) | Goes back to where the last jump started (`jump` of `view.show_function` and `view.show_file`, 6.5; ide.md 3): shows that function or that type, in its window when it has one of its own, else in its tab, opened again on the views it had if it was closed, with the selection it had, less what is gone or has another name. It never stays on the tab left, and passes over what no longer exists. Only the window calls it (ide.md 8). Returns the tab shown, `{ "function" }` or `{ "file" }`; with nowhere to go, `history.empty` |
| `view.forward` | *`function`* or *`file`* (as in `view.back`) | Goes to where `view.back` left, the same way. A new jump leaves it nowhere to go. Returns what `view.back` returns |
| `view.detach` | *`function`* (a function whose tab is open) or *`file`* (as in `view.close_function`) | Moves the tab of the function, of the type or of the library, into a window of its own (ide.md 9), with what it shows: its drawing, its values, its selection, its zoom, or the form or the text of the type; on the web, a floating panel. When it was shown, the window of the project shows the next tab, else the one before it. A tab already in a window of its own stays there. Returns `{ "shown" }`, the function that the window of the project shows, or `null` |
| `view.operator_window` | *`function`* (the function of the tab shown) | Opens the operator window of the function (9.9; ide.md 9): its panel alone, live, with `Run` and `Abort`, and no editing; on the web, a floating panel. It is a window of the run, not of a tab: no tab opens, moves or closes. One operator window per project: a call shows the function asked in it and brings it to the front. It closes when the function it shows goes from the folder, as a detached window does. Returns `{ "function" }` |
| `view.close_operator_window` | | Closes the operator window (ide.md 9); no tab closes and no run stops, as when the user closes it. Returns `{ "function" }`, the function it showed, or `null` when none was open |
| `view.dock` | *`function`* (a function in a window of its own) or *`file`* (as in `view.close_function`) | Moves it back among the tabs of the window of the project, as its last tab, shown there with what its window showed; its window closes. A tab there already stays. With `view.functions_in_windows` (9.7), it is `command.not_enabled`. Returns `{ "shown" }` |
| `view.dock_all` | | Moves every detached tab back among the tabs of the window of the project, after those that are there; the tab shown stays shown, or with none the one where the user works. With `view.functions_in_windows` (9.7), it is `command.not_enabled`: the setting turned off does it. Returns `{ "shown" }` |
| `view.toggle_panel` | `panel`, *`on`* (the other state) | Shows `project`, `palette`, `search`, `build`, `inspector`, `agent` (refused with AI off), `problems`, `run`, `console` or `debug`, in front of the other panels of its area, which unfolds (ide.md 2); a panel on the screen already folds its area. With `on`, the one or the other |
| `view.move_panel` | `panel`, `area` (`left`, `bottom` or `right`) | Moves the panel to that area, and shows it there, as its last tab |
| `view.toggle_area` | `area` (`left`, `bottom` or `right`), *`on`* (the other state) | Shows the area, with the panel that it showed, or folds it (ide.md 2). With `on`, the one or the other. The window says so when the area has no panel, and nothing changes. In a narrow window, showing one folds the other |
| `view.toggle_icon` | `panel` (as in `view.toggle_panel`), *`on`* (the other state) | Takes the icon of the panel off its bar, or puts it back (ide.md 2); refused for `console` and `debug` in the bottom area, where they have none. A panel whose icon is off has it, and its tab in the bottom area, only while it is on the screen; when it was, its area shows another panel that has its icon, else folds |
| `view.collapse_project` | | Folds every folder under the root line of `Project` (ide.md 4), which shows, in front of the other panels of its area |
| `view.show_in_project` | | Selects the function, the type or the library of the tab shown in `Project`, which shows: the folders above its line open, and the panel scrolls to it (ide.md 4). With no tab shown, the window says so and nothing changes |
| `view.toggle_help` | *`on`* (the other state) | Shows the help under the `Inspector` of the window that has the focus, and the `Inspector` with it, or folds it (ide.md 4). With `on`, the one or the other. Folded, it stays folded in every window until F1, a click on its title or this command |
| `view.reset_bar` | | Puts every icon back on the two bars, and moves nothing |
| `view.reset_layout` | | Puts the panels back in the areas where ide.md 2 says, each with its icon on its bar, unfolds the areas and the help, and docks every detached tab; with `view.functions_in_windows` (9.7), the windows stay |
| `agents.disconnect` | *`agent`* (the one agent attached) | Disconnects the agent attached that signs its steps with that name (`claude`, `claude 2`, 9.5), as Disconnect in the menu of the pill (ide.md 8): its call in progress ends, and its MCP client sees the server go. With no agent of that name, or none named while several are attached, the window says so and nothing changes |
| `agents.set_policy` | *`agent`* (the one agent attached), `policy` (`ask`, `edits` or `all`), *`keep`* (`false`) | Sets the policy of the agent for this connection, as the menu of the pill does (ide.md 8); with `keep`, also keeps it for its client and this project in `ai.policies` (9.7), which answers the next connection of that client to that project without asking |
| `agents.answer_consent` | `question`, `answer` (`run`, `window` or `refuse`) | Answers the question that the window shows when a run of an agent attached opens a real endpoint, or a path outside the project or under a hidden name ([io.md](io.md) 4): `run` is For this run, `window` Until the window closes (for that client), `refuse` Refuse, and the open then gets `io.not_allowed`, code 0, on its wire. `question` is the number the window gave the question. The answer is kept in no setting; a question already answered, gone with its run or past its 60 s is let be. The buttons of the question call it, and an agent never: it has no tool for it ([mcp.md](mcp.md) 6) |
| `agents.answer_project` | `question`, `answer` (`here` or `leave`), *`keep`* (`false`) | Answers the question that the window shows when a server started in a folder that no window shows offers its agent to this project (ide.md 8; [mcp.md](mcp.md) 1): `here` is Work here, and the agent attaches to this window, which asks next for its policy unless one is kept; `leave` is Leave it in FOLDER. With `keep`, Work here is kept for that client and that folder in `ai.projects` (9.7) once the agent is taken, and not when another window took it or the server stopped waiting; a Leave it is never kept. `question` is the number the window gave the question; a question already answered, taken by another window, gone with its server or past its 60 s is let be. The buttons of the question call it, and an agent never: it has no tool for it ([mcp.md](mcp.md) 6) |

**The `Text` panel**

The commands of the `Text` panel (9.1). They are commands of the window: in
`labcraft-cli` and in the MCP server alone they are `command.not_enabled`, and to an attached agent
`agent.not_allowed`, since an agent writes a text with `file.write`. Each takes a `.lcf` or `.lct` file of the project
(`path.invalid` otherwise); the recovery folder is `.labcraft/recovery/`, where the copy of a file has the path of the
file ([architecture.md](architecture.md), 12.6), and a folder of it that a link leads elsewhere is neither written nor
read.

| Command | Parameters | What it does |
|---|---|---|
| `text.save` | `path` (a file that exists), `text`, *`expected_revision`* (none), *`keep`* (`false`) | Reads the text as `check` reads a file (CR LF made LF, at most 4 MiB, as `file.write`). When it parses (spec 14: its grammar is right, whatever its errors of types or of `check`), writes it as `file.write` does, one step of history labelled `Edit text` (none when the bytes are those of the file), removes its copy in the recovery folder, and returns `{ "written": true, "revision" }`, the revision of the file written: not that of `text` when a rename moved entries of `layout` (9.1), and the panel then shows the file. When it does not parse, writes nothing in the project, keeps the text in the recovery folder, and returns `{ "written": false, "kept", "error" }`, `error` being the diagnostic that stops the reading, as `labcraft-check/1` writes one, and `kept` whether the copy could be written. `expected_revision` is the revision of the file that the text was made from, a text: when the file has another one, nothing is written either, the text is kept, and it returns `{ "written": false, "kept", "stale": true, "revision" }`, the revision the file has. With `keep`, it only keeps the text in the recovery folder, and returns `{ "written": false, "kept" }`: the window keeps so a text that the file changed under |
| `text.recovered` | | The texts of the recovery folder whose file exists and changed before them (a time that the system does not give counts as before): `{ "texts": [{ "path", "text", "modified" }], "truncated": false }`, `modified` in nanoseconds since 1970, by path. A copy over 4 MiB, or that is not UTF-8, is not given; at most 16 MiB of text in all and 1,000 entries of the folder looked at, then `truncated`. The window calls it when the project opens |
| `text.discard` | `path` | Removes the copy of the file in the recovery folder: `{ "discarded": true }`, `false` when there was none |

### 6.8 A report for the project

| Command | Parameters | Returns |
|---|---|---|
| `diagnostics.bug_report` | *`kind`* (`bug`) (or `idea`, `question`), *`title`*, *`description`*, *`contact`* (how to answer the user), *`file`* (a `.lcf` or a `.lct` of the project, of a shipped library or of one of `dependencies`), *`journal`* (`false`) (the last lines of the journal of the session) | The draft that the form `Report a bug` of the window makes ([ide.md](ide.md), 2), and nothing else: no page opens, no text is copied, nothing is sent. `{ "text", "attached", "link", "fits" }`: `text`, the title on its first line, the description, the version of LabCraft, the operating system and `contact`; `attached`, what `file` and `journal` add after it, `""` with neither; `link`, the page of a new issue of `corail-labs/labcraft` filled with both; `fits`, whether that link holds all of it, else its issue says to paste the report. An agent gives the link to the user, who reads the issue and submits it |

In every part of a report, the folder of the user is written `~`. A file over 40,000 bytes *(proposed)* is `file.too_large`: an
issue of GitHub holds 65,536 characters. Of the journal ([architecture.md](architecture.md), 12.5), the report has the last 50
lines at most, 14,000 bytes in all, each cut past 1,000 characters *(proposed)*; for an agent, less those on a setting that it
does not read ([ide.md](ide.md), 8); a session of `labcraft-cli exec`, one for each command, has none to give. A link is at most 6,000 bytes once it is encoded again *(proposed)*, since GitHub puts it
in the address of the page that asks to sign in, and refuses an address past about 7,000.

## 7. The report of a run: `labcraft-run/1`

What `run.start`, `run.wait`, `run.status` and `run.abort` return, and what `labcraft-cli run --json`
prints. One example, then the fields.

```json
{
  "schema": "labcraft-run/1",
  "status": "ok",
  "run": "r2",
  "function": "check_voltage",
  "mode": "deterministic",
  "outputs": [
    { "name": "verdict", "type": "Verdict", "value": "Verdict.Pass" },
    { "name": "voltage", "type": "f64[V]", "value": "230.071217 V" },
    { "name": "err", "type": "error", "value": null }
  ],
  "clock": { "simulated_ms": 0.0, "real_ms": 2 },
  "resources": { "opened": 1, "open": [], "leaked": [] },
  "instruments": [
    { "resource": "SIM::DMM0", "commands": [ { "t_ms": 0.0, "sent": "MEAS:VOLT:DC?", "answer": "230.071217" } ] }
  ],
  "trace": { "file": ".labcraft/runs/check_voltage.trace.jsonl", "events": 41, "truncated": false },
  "check": {
    "summary": { "libraries": 1, "functions": 1, "types": 1, "errors": 0, "warnings": 0, "truncated": false },
    "diagnostics": []
  }
}
```

| Field | Always | Content |
|---|---|---|
| `schema`, `run`, `function`, `mode` | yes | `mode`: `deterministic` or `real_time` |
| `status` | yes | `ok`, `error`, `aborted`, `fault` (spec 8.2); `running` while it goes on (section 4); `refused` when `check` found an error in what the run can reach (or, under `deny_warnings`, a warning in a file of the folder that the run can reach), or the function is unknown or `extern`, or an argument, a setting or the simulation file was refused, and nothing ran (cli.md, section 6.1). `labcraft-cli run` exits with 1 on `refused`, as `check` does on an error |
| `outputs` | yes | The outputs of the function, in the order of its signature, each with its type and its value (section 5); `[]` when it did not finish (`aborted`, `fault`, `refused`). Those that the bound of a result leaves no room for, even with their value cut, are counted in `outputs_more` (section 2) |
| `error` | no | When `status` is `error`: the error on the `err` output, as in section 5, repeated here so that it is found without looking for the output |
| `lost_errors` | no | (spec 7.5) The errors that the run lost, whatever its status: those that came out of the `err` output of a call wired nowhere, the case of `LC4101`. One entry for each error of a node, the same category, code and message being one error, in the order the run first lost each: the node (`function`, `node`, `file`, `span`, as for `fault`), `calls`, the function that it calls (`file.read_text`), only for a node with no name (`@7`, section 8), `count`, how many times it lost that error, and `error`, the first of them, as in section 5. An error that a node lost and that another one, which received it too, loses after it is given for the first alone; one that the `err` output of the function gives, by itself or merged into another, is not given here, since `error` has it. At most 1,000, within the budget of `logs`, then `lost_errors_more`, how many errors are left out. Absent when the run lost none |
| `timings` | no | With `timings` (`--timings`): where the real time of the run went, up to its end, whatever its status (cli.md, section 6.7, says what `own`, `total` and `waited` are): `{ "nodes_run": 124613, "own_ms": 1837.1, "functions": [ … ], "nodes": [ … ] }`, `nodes_run` as `--max-nodes` counts them, `own_ms` the time of all the nodes, `functions` each function that the run called, `{ "function": "fit.line", "calls": 200, "total_ms": 1702.4, "own_ms": 1688.1 }`, and `nodes` each node that it reached: `function`, `node`, `file` and `span`, as for `fault`, then `runs`, `total_ms` and `own_ms`. In real time each has `waited_ms` too. The largest `own_ms` first, at most 1,000 of each *(proposed)*, within the bound of a result (section 2), then `functions_more` and `nodes_more`, how many are left out |
| `fault` | no | When `status` is `fault`: `code` (an `LC` code, family `LC80`, cli.md, section 6.6), `message`, `function`, `node` (`null` for a fault at no node), `file`, `span` (that of the statement of the node, from its start to its end, a loop or an arm with its body; `null` with `node`), `loops`, the loops around it as below, at most 1,000, then `loops_more`, and for `LC8001` `iteration`, that of the loop itself which would pass the limit, from 0 |
| `abort` | no | When `status` is `aborted`: `by` (`request`, `timeout`, `interrupt`), `at_ms` on the clock of the run, `loops` (as below, when the abort came), and `warning`: the instruments are in an unknown state. When a native call was in progress, the run ends after `at_ms`: when that call ends, or when the grace period ends if it is abandoned (spec 8.2); `clock` says when |
| `loops` | no | When `status` is `running`: each loop going, in the global order of spec 8, each loop before the loops inside it, with its `function`, its `node` (section 8) and its `iteration`, from 0 |
| `clock` | yes | `simulated_ms` in deterministic mode; `real_ms` always. In real time, the times of the report and of the trace (`at_ms`, `t_ms`) are on the real clock, from the start of the run |
| `resources` | yes | The resources the run opened (spec 8.1: any opaque type a library declares as one, such as `visa.sim.instrument`, `net.connection` or `serial.port`, which a `visa.Session` holds). `opened`: how many; `open`: those still open at its end, each with its `type` (`visa.sim.instrument`), what it designates (`resource`: `SIM::DMM0`, the name as the program gave it, also for an instrument of `visa.sim` opened by a real name) where it was opened (`function`, `node`, `file`, `span`, that of the statement of the node, as for `fault`: for a session of `visa`, the node in `<labcraft>/visa/open.lcf`) and the `callers` of that node, innermost first, as for the `origin` of an error (section 5), so that the node of the program shows too (the `callers` of all the entries take at most 256 KiB, past which a list is cut as a value is and `resources` says `truncated`), which scenario 1 wants empty; `leaked`: those an abort could not release (spec 8.2), the same way. At most 1,000 of each, then `"truncated": true` |
| `instruments` | no | Per resource that received a command, simulated or real, in code point order of the resource names so that two seeds give the same list, the commands it received in order, each text cut as a string is (section 5). Each command gives `t_ms`, when the instrument handled it, after its latency; `sent`, the command as the instrument read it (simulation.md, section 4); and `answer`, its answer, or `null` for a command that has none: a write, or a query never answered (a timeout, an unknown query). A resource that received no command is not listed; when none did, the field is absent. At most 64 resources and 1,000 commands per resource in the report: past them, a resource says `"truncated": true` and how many commands it leaves out in `more`, and `instruments_more` after the list how many resources; the bound of a result (section 2) can shorten it further. The field also lists the endpoints that `net` and `serial` reached, simulated or real, by their endpoint (`tcp:10.0.0.7:502`), with one entry per write, its `sent` and an `answer` of `null`, and one per read, its `answer` and a `sent` of `null`, in order, since a stream has no pairs; in text, or in hexadecimal with `"hex": true` ([io.md](io.md) 6). An open of a simulated `serial` device with settings it does not expect is said on its endpoint, listed for it even with no command: `settings`, one item per such open, or per `serial.configure` to such settings, each with its `t_ms` and, for each setting that differs only (`baud`, `data_bits`, `parity` as `"none"`, `"odd"` or `"even"`, `stop_bits` 1 or 2, `flow` as `"none"`, `"software"`, `"hardware"` or `"dtr_dsr"`), `{"expected": X, "opened": Y}`; at most 1,000 per resource, then `"truncated": true` and how many it leaves out in `settings_more` |
| `logs` | no | What libraries kept of the values a run gave them, such as `results_log.append_csv` (spec A.4), which writes no file: `{ "entries": [ … ], "truncated": false }`, one entry per call, in the order of the calls, `{ "library": "results_log", "function": "append_csv", "t_ms": 0.0, "type": "[results_log.StepResult]", "value": … }`, the value as in section 5, with the type of the input of the signature it was given on. At most 1,000 entries for each library, and what the libraries of a run keep for its report, the commands of `instruments` included, within 16 MiB, or `--max-memory` when lower, a value counting its logical size (cli.md 6.2): the entries after them are counted, not kept, and `truncated` is then `true`, with their number in `more`, so that the log of each library, as the commands of each instrument, is the start of what it was given, and what they keep stays within that bound. Entries of two libraries come in the order of `t_ms`, then of the libraries. The bound of a result (section 2) can shorten it further |
| `console` | no | ([io.md](io.md) 5) The lines the program wrote with `console.write_line`, in order: `{ "lines": [{ "t_ms": 12.5, "text": "T = 23.5" }], "truncated": false }`, each text cut as a string is (section 5), and kept as given: a line feed in it makes one entry, not two. At most 10,000 lines, within the budget of `logs` (16 MiB for the run, a line costing its text and 64 bytes): the lines past them, or past what the report holds (the bound of a result, section 2), are counted in `more`, not kept, and `truncated` is then `true`. Absent when the run wrote none. While the run goes (`running`), it holds the lines so far, which `run.status` gives |
| `queues` | no | (spec 8.3) The queues of the run: `made`, how many queues `queue.new` made (one that failed made none), and `open`, those never closed when it ended, in the order they were made, each with where it was made (`function`, `node`, `file`, `span`, as for `fault`) and `items`, how many values it still held. At most 1,000, then `"truncated": true`. Absent when the run made none |
| `events` | no | (spec 6.5) Each `events` structure that dropped an event past the bound of its queue, in the order its call ended (those of the calls that the end of the run closes last), with where it is (`function`, `node`, `file`, `span`), its `frame`, and `dropped`, how many, per source, an object by the name of each source as its arm writes it, in the order of the arms, a source that dropped none left out: `"dropped": { "level": 2 }`. At most 1,000, then `events_more`, how many others. Absent when none dropped any |
| `waits` | no | (spec 8.3) When `status` is `fault` for `LC8010`, or `aborted`: each task that waited when the run ended, in the global order, with its `function`, `node`, `loops` (as above), and `for`: `{ "queue": …, "state": "empty" }` (or `"full"`), `{ "notifier": … }`, `{ "events": [the sources] }` (each a string, its name as its arm writes it, `timeout` left out, in the order of the arms), `{ "lock": … }` or `{ "timeout_ms": … }` (a `time.wait`, for the time it still had to sleep), the queue, the notifier and the lock named by where they were made or opened, as an object: `{ "queue": { "function": "two_loops", "node": "readings" }, "state": "empty" }`. At most 1,000, then `waits_more` |
| `panel` | no | Each setting of `set` or `run.set_element`, in the order applied: `element`, `value`, `at_ms` on the clock of the run when it applied (in real time, a setting of `set` can apply a little after the time it was given for), `by` (`set`, `run.set_element`), and `applied` (`false` for a setting after the end of the run); then those that never applied, a setting of `run.set_element` given as the run ended with `at_ms: null` |
| `check` | yes | The `check` made before the run: its `summary`, which counts everything found in the folder, and its `diagnostics`, the fields of `labcraft-check/1` (cli.md, section 4.2): those of what the run can reach, and the errors found elsewhere in the folder, which do not refuse the run but are listed, so that the counts and the list agree |
| `trace` | no | With `trace: file`: `{ "file": ".labcraft/runs/check_voltage.trace.jsonl", "events": 41, "truncated": false }`; with `trace: inline`: `{ "header": …, "events": […], "truncated": false }`, the first line and the events themselves (section 8), at most 2,000, and fewer if the bound of a result is reached (section 2). A trace that cannot be written (a read-only project, a full disk) does not stop the run: `trace` then gives `error`, a command error of section 3 (`file.unwritable`) |

An argument that does not convert, an input with no value and no default, or an unknown input is a
diagnostic in `check.diagnostics`, with the name of the input, and the status `refused`: like a type
error, it is found before anything reaches an instrument (scenario 2). Its codes are those
of the family `LC81` (cli.md, section 6.6).

## 8. The trace of a run: `labcraft-trace/1`

What a run did, node by node, for the agent that debugs and for the viewer that puts values on the
wires (scenario 6, point 7). JSON Lines: one object per line, written as the run goes, so that a long
run can be followed and a cut file still reads.

```text
{"schema":"labcraft-trace/1","run":"r2","function":"check_voltage","mode":"deterministic","files":[{"file":"check_voltage.lcf","sha256":"…"},{"file":"Verdict.lct","sha256":"…"},{"file":"<labcraft>/scpi/query_f64.lcf","sha256":"…"},{"file":"<labcraft>/visa/open.lcf","sha256":"…"},…]}
{"seq":1,"t_ms":0.0,"event":"call","frame":0,"function":"check_voltage","in":[{"name":"resource","type":"string","value":"SIM::DMM0"},{"name":"low","type":"f64[V]","value":"220.0 V"},{"name":"high","type":"f64[V]","value":"240.0 V"},{"name":"err","type":"error","value":null}],"types":{"dmm":"visa.Session","e1":"error","dmm2":"visa.Session","raw":"f64","e2":"error","measured":"Verdict"}}
{"seq":2,"t_ms":0.0,"event":"call","frame":1,"parent":0,"node":"dmm","function":"visa.open","in":[…],"types":{…}}
{"seq":5,"t_ms":0.0,"frame":0,"node":"dmm","event":"ran","out":{"dmm":{"visa.Session.Simulated":[{"opaque":"visa.sim.instrument","resource":"SIM::DMM0","open":true}]},"e1":null}}
{"seq":6,"t_ms":0.0,"event":"call","frame":2,"parent":0,"node":"dmm2","function":"scpi.query_f64","in":[{"name":"session","type":"visa.Session","value":{"visa.Session.Simulated":[{"opaque":"visa.sim.instrument","resource":"SIM::DMM0","open":true}]}},{"name":"command","type":"string","value":"MEAS:VOLT:DC?"},{"name":"err","type":"error","value":null}],"types":{"text":"string","s":"visa.Session","e1":"error","value":"f64","e2":"error"}}
{"seq":9,"t_ms":0.0,"frame":2,"node":"text","event":"ran","out":{"text":"230.071217","s":{"visa.Session.Simulated":[{"opaque":"visa.sim.instrument","resource":"SIM::DMM0","open":true}]},"e1":null}}
{"seq":12,"t_ms":0.0,"frame":0,"node":"dmm2","event":"ran","out":{"dmm2":{"visa.Session.Simulated":[{"opaque":"visa.sim.instrument","resource":"SIM::DMM0","open":true}]},"raw":230.071217,"e2":null}}
{"seq":24,"t_ms":0.0,"frame":0,"node":"measured","event":"arm","arm":"true"}
{"seq":41,"t_ms":0.0,"event":"end","status":"ok"}
```

The example leaves lines out, and files from the first line.

- **The first line** names the schema, the run, the function and its mode, and each file the run read
  (the program, its types, the files of the libraries it calls, those found through `--lib-path` or `dependencies` and the shipped ones
  included) with its SHA-256, so that a viewer knows
  whether the trace matches the files it shows. The manifest `labcraft.toml` of each library the run reaches is listed
  too, since a manifest changes what a run does (`always`, `atomic`, `resources`): after the program files, each once,
  in the order of the first program file of its library, and shown as they are (`labcraft.toml` for the project's own,
  `lib/labcraft.toml` for a library of the project, `libs/visa/labcraft.toml` for one found through `--lib-path libs`,
  `<linked>/meas/labcraft.toml` for one of `dependencies` (cli.md 3), `<labcraft>/visa/labcraft.toml` for a shipped one, hashed from its built-in text). A library without a manifest, or
  whose manifest is not UTF-8 text (`LC0106`), adds none. When the run read libraries of `dependencies` (spec 4.3), the line also gives
  `libraries`, before `files`: for each, its `name`, its `version` when its manifest gives one, and its `path`, as the entry writes
  it and never where it leads on the computer of the run: `"libraries":[{"name":"meas","version":"1.2.0","path":"../bench_a/meas"}]`.
  A sub-library counts as its library, and a library that another brings has the `path` of the manifest that names it.
- **A frame** is one call of a function: the `call` event gives it a number, the number of the frame that
  called it (`parent`), the node of the caller and its `iter` there, the function, its inputs (`in`: name,
  type and value of each, in the order of the signature, an element parameter left out since it holds no value, as the outputs of a report), and the type of each
  value its body binds, by name (`next.n` for a carry), so that the values that follow decode alone
  (section 5). A name that two bodies bind with different types (two arms, spec 11) is left out of
  `types`, and each `ran` that binds it gives its type in a `types` of its own. Frame 0 is the top-level
  function. Every other event names its frame by number, so a line stays short however deep the calls are.
- **`node`** names the line as a terminal does (cli.md, section 4.3): its first output, its label
  (`#close`), or `@12` for a line with neither. A name that several bodies bind is told apart by `loops`, for
  bodies of two loops, and by the `arm` event that came before it in its frame and iteration, for two arms.
- **`iter`**, when the node is in loops of its function: the iteration of each, outermost first, from 0,
  after **`loops`**, the loop of each level, named as `node` names it (`"loops":["n_a"],"iter":[3]`), so that two
  loops that bind the same names (the two branches of `two_benches`) are told apart. A `for` is a loop here. With the `iter` of each `call` up the chain of frames, a value inside a subfunction is placed in the
  iteration of every loop around it.
- **`event`**: `ran` (the node ran; `out` gives each value it bound, by the name of the value, which is
  the name of its wire, as the node gives it: before a conversion that the line puts on it to bind it, spec 3.3, and
  of the type that `types` gives); `skipped` (an error on its `err` input, spec 7.2; `out` gives the defaults and the
  error passed on); `call` (a call to a function written in LabCraft begins: its nodes follow, then the
  `ran` of the calling node); `arm` (a `match` or `handle` took `arm`, written as its pattern; an `events`
  took the arm of a source, written as the text writes it, `voltage(x)`, `timeout 1 s`, with the `value` of the event,
  and `from`, the `seq` of the event of the trace that made it, the `set` of the element or the `ran` of the
  `notifier.send`, or none for a `timeout`); `dropped` (an `events` dropped the oldest event of its queue,
  `node`, `source`, `value`, `from`); `set` (a
  panel element changed by `ui.set`, `set` or `run.set_element`: `element`, `value`, `by`; the element where it lives,
  in the frame of the call it belongs to, whichever function writes it: a subfunction that writes the element of its
  caller through an element parameter, spec 10.1, gives the name of that element and the frame of that caller); `truncated`;
  `end` (the last line, with the status; absent if the process died).
- **`t_ms`** is the clock of the run when the event happened: simulated in deterministic mode. Events come in
  the order the run made them: among the nodes ready at one time, the global order of spec 8, or the order drawn from
  `schedule_seed`.
- **Bounded**. Values are cut as in section 5. A whole line stays within 16 MiB, its
  `types`, the `libraries` and the `files` of the first line included: past it, the values of the line that are left show as
  `{ "$cut": true }`, then the entries of `types`, `libraries` and `files` that are left are dropped and the line says
  `"truncated": true`; a line that would still pass 16 MiB (a signature of hundreds of thousands of inputs) keeps
  only its `seq`, `t_ms`, `event`, `frame`, `node` and `"truncated": true`. So a reader that takes 16 MiB per line
  reads every line whole. After 1,000,000 events
  or 256 MiB, a line `{"seq":…,"t_ms":…,"event":"truncated"}` is written, then only `end`. A run in real time that lasts a day traces if
  asked, within that bound.
- **Where.** With `trace: file`, the trace of the last run of each function is
  `.labcraft/runs/<function>.trace.jsonl` under the root of the project, the function named from its folder
  (`dmm_driver.measure`), and `.labcraft/runs/<folder>/<function>.trace.jsonl` for a function run from a `folder` that is
  not the root, so two functions never share a file. The folder starts with `.`, so no walk reads
  it as a library, and LabCraft writes a `.gitignore` in `.labcraft/` when it creates that folder, so that runs
  leave nothing for git to see. That `.gitignore` holds `*`, `!.gitignore` and `!config.toml`, so that it and the settings of
  the project are versioned (section 9). A run or the journal that finds `.labcraft/` leaves its `.gitignore` as it is;
  a write of the settings of the project adds the lines it lacks, those there kept, since a project can have
  `.labcraft/` already. The run writes `<function>.trace.jsonl.<id>.partial` as it goes, where
  `<id>` is unique to the run (the process, the session and the run), which can be followed, and renames it over the
  last trace when it ends, so the trace of the last finished run is always whole, and two runs of one
  function at once never write the same file: the one that ends last stays. A run first removes the
  `.partial` files of its function left by a process that no longer runs, so a killed run leaves nothing
  for long. A process that writes a `.partial` holds the lock of `.<process>.lock` in its folder until it ends, and
  the system lets it go however the process ends: the `.partial` of a process whose lock is free, or missing, was left
  by one that no longer runs, and its lock file goes with it once no `.partial` of it is left there. A `refused` run writes no
  trace, and the last one stays. A reader opens a trace so that it can be replaced while open (on Windows, with `FILE_SHARE_DELETE`);
  if the rename still fails, the trace stays as `.partial` and the report says so in `trace.error`. The
  viewer shows the values of the last run of the function it draws; an agent reads it with
  `run.trace` (section 6.4); `labcraft-cli run --trace FILE` writes elsewhere, its `.partial` beside `FILE`, and
  leaves the last trace of the function as it was.

## 9. Editing

The commands that edit a function as a graph add a node, wire, move, rename, arrange. Their catalog is in
6.7, where `cargo xtask commands` checks it against the registry.

### 9.1 The editing model

What all editing commands share (spec, section 11;
[diagram-editing.md](diagram-editing.md), section 2.4).

- **The file is the truth.** A command that succeeds writes the canonical form of each file it touches (spec 5.2)
  at once: there is no unsaved state of a function and no "save". The IDE, the agent and the command line edit
  the same files through the same commands.
- **One history per project.** Every step is signed by its author: the user, the agent, or an external write.
  Undo (Ctrl+Z) undoes the last step, whoever made it, and the status bar says what it undid and whose it was;
  in a text field, Ctrl+Z stays in the field. A step restores the text of each file it touched byte for byte,
  even a text that was not canonical (written by an agent), from a snapshot of each file before the step. Redo
  replays it. A gesture is one step: a drag, a wire drawn, a rename with what follows it, a run of presses of
  Ctrl and an arrow on the same nodes (spec 11, notation 2.4 and 2.6).
- **External writes.** A file of the project that changes on disk, and whose hash is not that of the bytes LabCraft
  last saw, is read again, and the change becomes a step signed "external": undo goes back over it as over any other.
  Every program and simulation file of the project is followed from the first command, and those that appear: a
  `git checkout` is a step that undo takes back, a file it made included. Writes in a burst, of one file or of several,
  are one step: those whose files were modified less than 1 s apart, by the time the system gives them. The session
  looks before each command, and when the app says that files changed: a write
  made while no window watches the files, under `labcraft-cli mcp`, is a step before the next command reads the file.
- **A rename in the text.** When an external write, a `file.write` or a `text.save` changes a function, the session
  recognizes the values and labels that the new text renamed (spec 11) and moves their entries of `layout` to the new
  names, in their place in the text, in the same step: undo gives back the file as it was before the write. For an
  external write, the session writes the file again; a command writes that text, whose revision `text.save` returns.
- **Revisions.** The revision of a file is the hash of its bytes. Every editing command can carry
  `expected_revision`, per file: when it is stale, the command is refused, changes nothing and returns the
  current revision (`file.stale`, section 3), so that an agent that read a file before the user changed it
  cannot overwrite that change.
- **`batch`.** Several commands in one call, applied in order, written once at the end, one step of undo. A
  command that fails rolls the whole batch back, and nothing is written.
- **A write that the system refuses.** A command that writes several files writes them all or none, and so do undo and redo: those
  written before the one that the system refuses (`file.unwritable`) are given back. The message names the files that the
  system does not let go back, when there are some.
- **The agent and a gesture.** While the user is in a gesture (a wire being drawn, a field being typed in), an
  editing command of the agent waits for the end of the gesture, then applies to the result; a stale
  `expected_revision` then refuses it as above. It waits at most 30 s, then is `gesture.busy`; until
  the gesture ends, the next ones are `gesture.busy` at once. A command that changes no file does not wait.
- **The `Text` panel.** The text of a function, edited by hand in the IDE, is written when it parses (grammar
  correct, with or without errors of types or of `check`, which the diagram shows), after about 0.5 s without a
  key, when the panel loses the focus, or at once on `Save` (Ctrl+S, [ide.md](ide.md) 2); each such write is one step
  (`text.save`, 6.7). A text that does not parse stays in the IDE, with a banner, and in the recovery folder; the file
  keeps the last text that parsed, and its diagram cannot be edited until the text parses again. When the file changes
  while the panel holds a text not yet written, the text stays in the panel and in the recovery folder, and a banner
  offers the file or the text; with no such text, the panel follows the file, and the change is one step of the undo of
  the panel.
- **Incomplete is normal.** A node added without its required inputs writes a file that has `LC2101`: the
  diagram shows it, and wiring it removes the error. **Where the text cannot leave a place out** (a selector, an
  `until`, a `yield`, `collect`, `last`, `next x`, the initial value of a carry, a bound of a range, the duration of the
  `timeout` arm of an `events`, a value of a variant,
  of an array or of a variadic parameter, a field of a construction), and before a positional argument, which
  would otherwise move, a command writes a hole `?` there (spec 5.1), which is `LC2101` too. An input of a call left
  out is otherwise left out, but the argument of an element parameter, which `input.set_element` clears to
  a hole wherever it is (`stop: ?`). A field that the type of the construction does not have is left out too, unless it is
  the only one, since a construction writes one at least. A removed order wire takes its name out of
  `after:`, and an empty `after:` goes. So no command ever writes a file that does not
  parse, and a value removed never shifts the positions after it. `constant.add` of `?` writes a hole with a name,
  `b = ?`, for a value that what reads it waits for: a wire to it gives that value to each reader and takes the line away
  (`wire.connect`, 6.7), and `constant.set` makes it a constant. Wiring the
  place, or setting a constant on it, fills the hole, and naming an element (`input.set_element`) fills that of an
  element parameter; a hole is not an occupied input.
- **Arrange.** One command, on the selection, a branch or the whole function: it removes the `layout` entries
  of what it arranges (spec 11), and the automatic placement places it again, around the fixed nodes outside
  the selection; one step. An agent calls it only when asked to: arranging is the user's choice.
- **Each wire keeps its route.** An entry of `layout` without an input names the only wire of its value to its node, or of
  several the one to an input without a name (spec 11), so a command that draws or removes another wire of that value to that
  node would change what it names. After every editing command, whoever calls it, an entry that was there before names the
  wire that it named, in the same step: by its input when it must (`wire e -> m via …`, the wire outside, becomes
  `wire e -> m.e via …` once an arm of `m` yields `e`), and the new wire takes its automatic route. A second name of a value
  (`h = e`, spec 11) counts as that value: the entry changes in the same way once an arm of `m` yields `h`, or reads it, since
  each name enters `m` by a wire of its own. The entry goes when the
  command removed its wire, whether others still join the two or not, or when no entry can name that wire any more, a `yield`
  that a second arm gives too. An entry that names its input keeps it when its wire is alone again; one that names more than 64
  places of one value, in an array or a variadic parameter, stays as it is. So does one of several places whose route is too
  long: each place would take an entry with all its points, and one command copies at most 100,000 points in all.
- **A junction follows its trunk.** After every editing command, whoever calls it, the first point of a branch that
  lay on a wire of its value keeps its distance from the start of that segment, or goes when the trunk no longer has
  it (visual notation 2.5), in the same step; a branch whose entry the command wrote is as the command wrote it.
  When the drawing after the command has no wire of the trunk's name (the command
  removed it, as `wire.disconnect`, `node.delete` and `node.set_template` do, or renamed its reader, as `value.rename`
  does), the other wires of the value in the same frame decide: one through the point keeps it, some but none through
  it drop it, none leave the branch its whole route.
- **Settings.** The settings of a project are in `.labcraft/config.toml`, versioned with the project, and those
  of the user in the folder of the user (`craft-settings`); a key of the project wins over the same key of the
  user. The commands `settings.get` and `settings.set` read and write them, for the IDE, the agent and the
  command line; `labcraft.toml` stays the manifest of the libraries (D-25). In `.labcraft/`, git sees `config.toml`
  and the `.gitignore` only; the runs and the traces stay out of it (section 8). Section 9.7 lists the keys.

### 9.2 Naming what a command edits

An editing command uses the names of the `layout` section (spec 11), written the same way. So an agent that reads a
file and calls a command uses one vocabulary.

- **A function is its file.** An editing command takes `file`, the path of a `.lcf` of the project (section 2), or
  of a `.lct` for the commands of a type (`type.*`); a file holds one function or one type. A command that makes a file takes `path`. The shipped libraries are never written: `path.outside_project`. A file whose text does
  not parse cannot be edited as a graph: `file.unparsed`, and `file.write` or the `Text` panel mends it. A file with
  errors of types or of `check`, names that are not known included, is edited like any other.
- **A node** is named by its label (`#close`) or by the name of its line, and a named constant by its name (spec 11).
  It is also named by `@N`, the line where it starts in the file, from 1 as diagnostics count, as the reports write a
  node with no name (`docs/cli.md`, 4.3): `@41`, and `x -> @41.b` for a wire into it. So a node with no name, or with
  a name defined in two arms, is named without a label. The line is that of the
  text as the file holds it; when canonical form would move a line, `@N` names nothing. The `layout` section has no
  such name (spec 11).
  A structure is a node. **A wire** is named by `value -> node` or `value -> node.input`, and **a terminal of the
  frame** by `input x` or `output x`; for `terminal.move` and `layout.arrange`, a notch by `input node.value`, `input total.k`, and an
  output of a structure by `output node.output`, `output scaled.latest`.
- **An input**, which a command wires or sets (`to`), is named as the end of a wire in spec 11: `verdict`,
  `sq.b`, `total.sum` (the initial value of the carry `sum`), `n.stop`. A node alone names its only input, or its
  only input without a name, such as the selector of a `match`; with `arm`, the structure names the `yield` of
  that arm. There are eight additions:
  - `next x` of a loop `n`, by `n.next.x`, since `n.x` names the initial value of `x`, and an outer value can
    reach both;
  - an input without a name, by its position among those of its node, from 0: `r.0` for the value of
    `r = Reading.Value(v)`. So is an argument of a function that is not known, `y.1` for `d` in `y = gone(x, d)`, or by the
    name that the text gives it: nothing says what such a function takes, so an argument that the text does not write is
    `edit.unknown`;
  - a value of a variadic parameter, by its position in it, from 0 (`msg.parts.2`, its third value); the position
    just after the last one adds a value;
  - a bound of a range, by its position in it, from 0: for `y = for i in a..b`, `y.i.0` is the start, which `y.i` names
    too, and `y.i.1` the end. A wire or a constant that goes there leaves the other bound as it is written. The wire of a
    bound is named by the range, `b -> y.i`, as `layout` names it (spec 11). `wire.disconnect`, and `node.add` with `into`,
    also name it by the place of the bound, `b -> y.i.1`: when one value gives both bounds, `s -> y.i` is
    `edit.ambiguous`, and `expected` lists `s -> y.i.0` and `s -> y.i.1`. For `view.select`, `layout.arrange` and
    `wire.route`, which name a wire as it is drawn, a place names no wire of a range (`edit.unknown`);
  - a `yield`, a `collect` or a `last`, by the output of the structure that it gives: `verdict`, for `verdict = match …`.
    For a `yield`, the command also takes `arm`, the patterns of its arm as the text writes them; where a command takes a
    list of wires (`view.select`, `layout.arrange`), an item is the name, or `{ "wire": "got -> kept", "arm": "voltage(v)" }`
    when the name alone does not tell it apart: two arms yield the same value to the same output, or the selector reads it
    too (the name alone, like `x -> m.0`, is then the selector). A `collect` or a `last` whose
    output is also an output of the function is named by it no more: that name names the output, and the drawing names the
    `collect` or the `last`, and the wire into it, by its line. A command that writes an
    input also takes a `collect` or a `last` by its own line, `@9`, as it takes a node. Where another loop gives the name, or
    another node bears it and takes a wire by it alone (the selector of a `match`), the name is `edit.ambiguous` for such a
    command, and `expected` gives the line of each (`@4`, `@9`). A wire that is there is named by the output still, and the value
    that it carries tells which line it enters: only when that value goes to several lines of the name is it `edit.ambiguous`, and
    `expected` gives each by its line (`on -> @4`, `on -> @9`), as the drawing then names the wire into the `collect` or the
    `last`. The `layout` section has no such name (spec 11);
  - the `until` of a loop `n`, by `n.until`, which stays one name when `n` is also an output of the function (`until`
    is a keyword, so no carry bears that name), or by `n` alone when no `collect` or `last` of `n` gives an output named
    `n`: one that does is what `n` alone names. The `until` of a `for`
    is named the same way. The selector of a `match` or a `handle` likewise by `m` or by `m.0`;
  - the duration of the `timeout` arm of an `events` `h`, by `h.timeout` (an element named `timeout` is not an
    input: it is named in the arm, not wired), and a notifier that an arm names, by `h.source.` and its name
    (`h.source.quit`), the wire that enters the structure for that arm, so that a notifier named `timeout` stays apart. That
    wire is the source that the arm names, which `structure.set_patterns` changes: the name serves the selection
    (`view.select`, `layout.arrange`) and its route (`wire.route`, whose entry of `layout` names it by the notifier,
    `wire quit -> h.quit`, spec 11), and `wire.connect`, `wire.disconnect` and `node.add` into it refuse it
    (`params.invalid`). An arm of an `events` is named by its source as the text writes it
    (`voltage(x)`, `stop`, `timeout 1 s`), or by the name of its source alone (`voltage`, `timeout`), which is one arm;
  - for `wire.connect` alone, a hole on a line of its own, `b = ?`, by its name, its label or its line, as a node: the wire fills it (6.7). The
    line of an output of the function, `y = ?`, is no such hole: `output y` names its end.

  An order wire ends at `node.after` (spec 5.3).
- **An output**, where a wire starts (`from`), is named as one of two things:
  - a value: a name that the body binds (an input of the function, a line, a carry, an `in` clause, a pattern),
    or a label for an order wire;
  - `node.output`, an output of a node by its name in the signature. If that output has no name (`_`), it gets
    one (N-14), which the result gives. So does one that only gives the `next x` of a loop: `next x = f(a)` becomes
    `v = f(a)` and a line `next x = v`, and the other outputs of the node stay as they are. The one output of a constant,
    of an array and of a construction (a struct, a variant) is `value`, as the diagram names it.
- **Names that fail.** A name that names nothing is `edit.unknown`, and `expected` gives the nearest names. A name
  that names several things, such as a name defined in two arms, is `edit.ambiguous`, and `expected` lists them: a
  label, its line (`@N`) or the name of the input settles it. A node that has no name, such as a call statement
  without a label, or a name defined in two arms, gets a label from `node.set_label`, which names the node by its line. The editor never
  makes such a node, since it names every node it places (N-14), but a text written by hand can.
- **A library that a command imports.** A command that adds a `use` line (`node.add`, `fragment.paste`, a type of a
  library written in a signature or a carry, `structure.surround` with a `match` on an enumeration of a library, a
  constant that names a library written by `input.set_constant`, `constant.add`, `constant.set`, the default of an
  input, the initial value of a carry, a `collect`, a `last` or a `yield`) makes the name of that library one that no value of
  the function can bear (spec R-1). Each value that bears it, a line, a carry, an `in` clause or a pattern, is renamed
  with the suffix of N-14 (`array` gives `array2`, or the next free name: the names that the command gives come
  first), its readers and its entries of `layout` following, in the same step; `renamed` lists it. A name bound in
  several bodies takes one new name in all of them, so that what hid what still does (R-3). For `fragment.paste`, the
  values of the file are renamed before the fragment comes in, to a name that the fragment does not bring either; a
  path of the fragment (`visa.State.Open`) names the library. A constant names a library when the first name of its
  path names a library that the project knows, its own, one delivered with LabCraft or one of its lib paths, and the
  library is then the longest prefix of the path that names one: `serial` in `serial.StopBits.Two`, `a.b` in `a.b.T.V`
  (spec 4), `visa` in `visa.read`, the name of a function as a default (#474).
  The library of the file is never imported: its whole name, `meas.to_volts` in a file of `meas`, is written
  short, `to_volts` (spec 4). A constant whose short name a value of the function bears is `params.invalid`.
  Another path, `Verdict.Pass` of a type of the library of the file or `p.volts` of a value, is written as it is:
  nothing is imported or renamed. When the first name is also a value of the function, a line, a carry or an input,
  the path names the library only if the rest of it is something that the library holds, a function, a type or a
  variant of an enumeration (`serial.StopBits.Two`); otherwise it reads a field of the value (`file.volts`), written
  as it is. The library of a constant comes in with it, the values of the function
  renamed before it is written, so that its path still names the library. An input or an output of the function that
  bears it is `name.taken`, and nothing is written: renaming it would change its callers, so `signature.rename` comes
  first; so is a `name` that the caller gives, which is never renamed behind their
  back. A `use` that the file already had changes nothing.
- **Positions** are `[x, y]` in canvas units, in the frame of what they place (spec 11). They are integers in the
  range of spec 11; any other value is `params.invalid`.
- **Text of the language.** Where a command takes a constant (`240 V`, `"MEAS?"`, `Verdict.Pass`), a type
  (`f64[V]`) or a pattern (`1..=5`, `io.timeout(err)`), it is written as in a file and read by the grammar
  (spec 14). Text that does not parse is `params.invalid`, with the message of the parser. Where a parameter takes a
  value or a constant, a bare name is a value.

### 9.3 What an editing command returns

```json
{
  "step": 42,
  "files": [{ "file": "check_voltage.lcf", "revision": "…" }],
  "names": { "node": "reading2" },
  "renamed": [{ "file": "check_voltage.lcf", "from": "voltage", "to": "voltage2" }],
  "diagnostics": [],
  "summary": { "errors": 1, "warnings": 0 },
  "truncated": false
}
```

- **`step`** is the number of the step of history that the command made (9.1); `history.list` shows it. A command
  that changes nothing, such as a node moved to where it is, writes nothing and gives `"step": null`.
- **`files`** gives each file written and its new revision, which the next command can send as
  `expected_revision`. The revision is opaque text: the SHA-256 of the bytes of the file, `sha256:` and 64 lowercase hexadecimal
  digits ([architecture.md](architecture.md), 12.5).
- **`names`** gives what the command named: the node it added, the output that got a name. The next command can
  name it without reading the file.
- **`renamed`** gives each value that the rules of the gestures renamed as well (notation 2.4: a value unwired from
  an output of the function takes back the name of its node). So an agent never loses track of a name.
- **`diagnostics`** gives those of the files written, and of each other file whose diagnostics the command
  changed: a caller that a new required input leaves with `LC2101`. They come from the check of the root that
  follows every editing command, as after `file.write` (6.2). There are at most 200 diagnostics; after that, the
  result says `truncated`. **`summary`** is that of the whole root (cli.md, section 4.2).

### 9.4 The catalog

The catalog of the editing commands is in 6.7, where `cargo xtask commands` checks it against the registry.

### 9.5 The agent and the work of the user

The agent and the user share the history, but the agent never undoes or replaces the user's work without
saying so.

- **The author of a call** is its client. A command from the window of the IDE is the user's. A command from an MCP
  client, attached to the IDE or not, is the agent's; two MCP clients are two authors, each its own. A client is
  named by the `clientInfo.name` it gives at `initialize`; one with no name, or named `user` or `external`, is
  `agent`, so that a step of an agent is never shown as the user's. The name is cut past 200 code points, as a message
  is, then to at most 256 bytes at a character, ending with `…`, the bound of a client in `ai.policies` (9.7).
  Two clients of one name attached to a window at once are numbered: the second is `agent 2` (or `claude 2`), the
  third `agent 3`.
- **Undo.** Called by an agent, `history.undo` undoes the last step only when that step is its own. Otherwise it is
  `history.not_yours`, and the message names the author and the label of that step. Called by an agent,
  `history.redo` redoes only a step that this agent undid, so that it never brings back what the user chose to
  undo. The user's Ctrl+Z undoes the last step, whoever made it (9.1).
- **Replace.** A wire or a constant on an occupied input is written only with `replace`. The agent passes it when it
  means to replace what is there, never by default.
- **Arrange** is called by the agent only when it is asked to (9.1).
- **The command line** runs one command per process, with no history to undo. In `labcraft-cli`, `history.*` is
  `command.not_enabled`. Its writes reach an open IDE as external writes (9.1).

### 9.6 Surrounding with a structure

`structure.surround` puts nodes in a new structure, as one step of undo.

- **Where.** The `nodes` are in one frame: the body of the function, of a loop, or an arm. Nodes of several frames
  are `params.invalid`. The structure goes in that frame, around them. Their entries in `layout` are rewritten in its
  frame, and the structure gets a `node … at` entry where it stands, so that the nodes surrounded do not move on the
  screen: a node that was free gets an entry where it was drawn, and a wire between two of them keeps its route, in the
  new frame; the route of a wire that now crosses the edge of the frame goes, as does that of a value of the nodes in a
  structure outside, and the automatic routing draws it. A structure among the nodes keeps the size of its frame
  (`frame … size`) and, in that frame, the routes of the wires as they are written (spec 11), with the names given inside.
  There, a route goes when its entry names the wire by another name than the one that is read: `wire a -> b` where `b`
  reads `z`, of a line `z = a`. When the line that gives an output is surrounded, `y = m`, the route to that output by
  another name of the wire of `m` goes too: `wire w -> y`, of a line `w = m`. With `w = y` it stays, and so does an
  entry that then names the wire into a node `y`. When the line surrounded, `k = m`, stands between two names of a wire,
  `w = k` and `m`, a route goes when its entry has one of them and its end reads the other: `wire w -> y` of `y = m`, or
  `wire w -> n` of `n = core.abs(m)`. A route goes too when several nodes have the name of its end and it
  can end only at those inside: the command does not follow it to one of them. The nodes around that are placed
  automatically are placed again, as after any change of the file (notation 2.1). The size of the new structure is
  automatic (spec 11).
- **A place and a size** (the structure drawn by its two corners, visual notation 2.7). `at` is the top-left corner
  of the structure, in the frame of its nodes, or for an empty one in the frame it goes in; `size`, `[w, h]`, is written
  as `frame … size`, with or without `at`, both as given: the grid of 8 is a rule of the gesture. The nodes do not move on
  the screen. An `at` too low or too far right for the
  frame to hold them, with their pills, its band, its tabs and the wires that enter it, goes up or to the left as far as
  needed, on the grid of 8, and `size` grows by as much; a `size` under what the structure needs grows to it. `names.at`
  and `names.size` say what was written.
- **An empty structure.** With no `nodes`, the structure is empty. It goes in the frame that `inside` and
  `inside_arm` name, as `inside` and `arm` do for `node.add` (the body of the function by default), at `at`, or placed
  automatically without it. It gives nothing (spec 6.1, 6.2): its target is `_`, each arm of a `match`, a `handle` or an `events`
  has empty braces, a `for` has an empty body, and a `loop` has `until ?`. With `nodes`, `inside` and `inside_arm` are
  `params.invalid`: the frame is that of the nodes.
- **A hole.** `?` as `selector` or `over` starts the structure from a hole (9.1), wired afterwards: a `match` has the
  single arm `_`, a `handle` its `ok` and `_(other)`, and the clause of a `for` is named `item`. It is not a bound of a range.
- **An output without a name.** `selector`, `over` and the notifier of `arm` are named by the name of the value, or
  as `node.output` (9.2; `n.level(x)` in `arm`), which gives that output a name when it has none, as `wire.connect` does; a
  bound of a range is a name.
- **The head of each kind:**
  - `match` needs `selector`, a value. Its arms are those that make it complete: `true` and `false` for a boolean,
    each variant of an enumeration, and `_` alone for an integer, a string or an enumeration private to another library
    (spec 4.4). A variant that holds values binds
    each of them under a name from its type, as N-14 names a value (spec 6.1): the name of a value of its type
    (`step` for `Step`), `value` for a type of 3.1, numbered when taken.
    A selector of a type that a `match` does not take (spec 6.1: a float, a struct) is `wire.type_mismatch`; a value
    with no type yet gets the single arm `_`.
  - `handle` needs `selector`, an error value. Its arms are `ok` and `_(other)`: its last arm binds the error to `other`,
    numbered when taken (N-14, #828).
  - `for` needs `over`, an array value or a range (`0..n`, each bound an integer or a value). Its clause takes a name
    from the value (N-14): `readings` gives `reading`, a value whose name does not end in `s` gives `item`, and a range
    gives `i`, each numbered when taken.
  - `loop` needs neither. Its `until` is a hole until it is wired (9.1).
  - `events` needs neither, and takes `arm`, the source of its first arm as the text writes it (`stop`,
    `voltage(x)`, `timeout 1 s`, `timeout ?`), since a source is a pattern, which no command writes as a hole (spec 5.1);
    without `arm`, `params.invalid`. The nodes go in that arm; the other sources come with `structure.add_arm`. The
    structure is one `events` of its loop (spec 6.5): a second is written, and `check` says `LC4009`. The value of the
    event (`x` in `voltage(x)`) may hide a name (R-3), but not one that the nodes read or make, which would read it:
    `name.taken`. What the source reads is judged as a `selector`: the duration of a `timeout`, a value that the frame
    sees, and a source that the nodes make, `wire.cycle`.
  - `arm` names the arm that receives the nodes, by its patterns; by default, the first, in the order above. A
    `selector` or an `over` that a kind does not take is `params.invalid`, and so is a `selector` or an `over` that the
    frame cannot see.
- **What crosses the frame.** A value that the nodes read from outside is passed in (spec 6), and nothing is written
  for it. A value that the nodes define and that is read outside becomes an output:
  - in a `match`, a `handle` or an `events`, the arm that holds the nodes yields it, and the other arms yield a hole for it
    (9.1). When the nodes give nothing outside, the structure gives nothing: its target is `_`, and its arms have no
    `yield` (spec 6.1);
  - in a loop, it becomes a `collect` output, an array of its values. A reader that does not take an array shows
    `LC3001`, and an arm of an `events` whose source is the value shows `LC4011`.

  The output keeps the name of the value, so that what reads it outside, an output of the function included, does not
  change; inside, the value takes a suffix (N-14: `b2`, `e2_2` for a name that ends in a digit, and `e2_3` for `e2_2`), and its readers there follow, which `renamed` lists. A value that was
  bound to an output of the function takes inside the name that inserting its node gives it (notation 2.4). The `in` clause
  of a `for` and the arms take their names before the values inside, so that the names of the clause and of the arms are
  the same whichever nodes are surrounded: around the value `reading`, `for reading2 in readings` holds `reading3`.
- **The error chain.** Sometimes exactly one value of type `error` enters the nodes and exactly one leaves them. In a
  `match` or a `handle`, that output is then given by the other arms from the error that entered (`yield e1`). In a
  loop, it becomes a carry of type `error` (`carry err = e1`, `next err = e4`), named `err`, numbered when taken: the
  nodes that read the error that entered read the carry, and what read the error that left outside reads the output of
  the carry. That carry stops a `loop` on an error (spec 6.3); a `for` runs to its end.
- `names.structure` gives the name of the structure as a command names it (a label when it gives nothing: `#match_node`,
  spec 11), and `names.outputs` its outputs, in order.

### 9.7 The settings

- **Two stores.** The project's is `.labcraft/config.toml` (9.1). The user's is `settings.toml`, in the folder that
  `craft-settings` gives LabCraft on that computer, beside the `config.toml` where the window keeps its layout and
  the projects opened last; on the web, the storage of the page (architecture 12.9). A key of the project wins over the same key of
  the user; a key in neither has its default. The session reads both when it opens; a store that reads and that another
  process changes meanwhile is read at the next opening. A write changes only its key, in the file as it is then: what another
  process wrote there stays.
- **A `settings.toml` that cannot be read or written** is a problem of LabCraft that lasts (ide.md 2). The desktop window
  reads it again each time the user comes back to LabCraft, and before it writes a setting, until it reads and is
  written. Then the file gives its keys to the window, and the settings that the user changed in the window meanwhile are
  written over them, entry by entry where the key is a table (`ai.policies`).
- **The `config.toml` of the window** is moved aside when it does not read as TOML, and a value of it that does not read has its
  default; one that cannot be written, or that a later version wrote, stays as it is. The window says each (ide.md 2).
- **A key is `group.name`**, and in a file, the key `name` of the table `[group]`: `[editor]` then `drag_pans = true`.
  What else a file holds (comments, keys LabCraft does not know) stays as written. A key of the table below whose
  value has the wrong type, or that a project may not hold, is ignored where it is written. A project's file that does
  not read as TOML gives no key, and `settings.set` does not write it (`file.unparsed`) until it is mended. It is a problem
  of LabCraft that lasts (ide.md 2): the desktop window reads it again each time the user comes back to LabCraft, until it
  reads, and its keys are then in force.
- **What a project may hold** is said by each key: what one person sees (the
  theme, the colours, motion, what the canvas shows) is theirs, and a project never imposes it; how the editor reacts
  to a gesture can be a rule of the team, so a project may fix it.
- **Who follows them.** The window, and what it draws: a drawing that a command gives (`diagram`, 6.5) is that of the
  code, whatever the settings. An agent reads and writes them as the window does; `settings.set` is an edit for its
  policy (ide.md 8). `labcraft-cli exec` and `mcp` read and write the store of the user, but do not follow it: what
  they draw, and the places their edits write, start from the defaults and follow only the keys of the user that a
  command of that process sets, so that a command gives the same file on every computer.
- **Bounds**: a store holds at most 1 MiB, and one that holds more gives no key and is not written;
  `appearance.library_colors` names at most 1,000 libraries, each name of 1 to 256 bytes. Taking out the last key of a
  table takes the table out, unless a comment stands above it.

| Key | Values | Default | Project | What it does |
|---|---|---|---|---|
| `appearance.theme` | `light`, `dark` | `light`; on the web page, what the system asks for | no | The theme of the window and of the canvas (ide.md 2) |
| `appearance.look` | `studio`, `lab`, `labcraft` | `studio` | no | The look of the window (ide.md 2) |
| `appearance.language` | `auto`, `en`, `fr` | `auto` | no | The language of the window; `auto`, that of the system when the window speaks it, else English (ide.md 2). The diagnostics and what a command answers stay in English |
| `appearance.reduced_motion` | boolean | `false`; in the window, what the system asks for | no | No glide (visual notation 2.1) |
| `appearance.block_fill` | `code`, `neutral` | `code` | no | `neutral` draws every block in the neutral tokens, whatever its `color`, `fill` and `stroke` (spec 11.2), except the D of the primitives of `core`, whose slate, fill and outline alike, is already neutral (spec A.1). The same in standard view, for the headers and the outlines (visual notation 3.1) |
| `appearance.library_colors` | a table: library → `"#RRGGBB"` | `{}` | no | The `color` of a library's blocks, in place of that of its mask (spec 11.3), from which the theme derives the band and the tint in both themes, as for a `color` written; a function's own `color` stays |
| `appearance.color_by_type` | boolean | `true` | no | The data wires, their terminals and their names in the colour of their family (visual notation 4.3) |
| `appearance.whole_pixels` | boolean | `true` | no | The window draws the wires, the terminals and the outlines of a diagram on whole pixels of the screen once the zoom has settled (visual notation 7); off, exactly where the zoom puts them. Under `Advanced` in the dialog (ide.md 2). An image exported does not change |
| `view.standard_everywhere` | boolean | `false` | no | Every node in standard view (visual notation 3); `view.set_standard_view` writes it |
| `view.values_shown` | boolean | `true` | no | The values of the last run on the wires (visual notation 6.1) |
| `view.preview_tabs` | boolean | `true` | no | A single click on a file opens it as a preview (ide.md 3); not with `view.functions_in_windows` |
| `view.functions_in_windows` | boolean | `false` | no | Every function and every type opens in a window of its own, and the window of the project is a narrow column (ide.md 9). On the web, and where the desktop does not say where windows are, it changes nothing |
| `view.click_raises_window` | boolean | `true` | no | While every function has its window, a single click in `Project` on a function or a type that has one brings it to the front, and the keyboard stays in `Project` (ide.md 9); off, the click only chooses the line |
| `view.restore_tabs` | boolean | `true` | no | A project opens with the tabs and the detached windows that it had when it was last closed (ide.md 3); off, on its first function. Not on the web |
| `view.scroll_bars` | `auto`, `always` | `auto` | no | When the scroll bars of the canvas show: `auto` while the pointer is over it or the view moves, `always` whenever the drawing goes past the view (visual notation 2.6, "Scroll bars") |
| `view.gesture_hints` | boolean | `true` | no | With the pointer over a node, a wire or a terminal, the status bar names the gestures that act on it, and a modifier held keeps its own and shapes the cursor (visual notation 2.6, ide.md 2) |
| `view.constant_names` | boolean | `false` | no | The name of every named constant beside it, those that a gesture gave included (visual notation 2.7) |
| `editor.drag_pans` | boolean | `false` | yes | A drag on the empty canvas pans; off, it selects with a rectangle (visual notation 2.6) |
| `editor.fix_every_node` | boolean | `false` | yes | A move fixes every free node of the function (visual notation 2.4) |
| `editor.mark_fixed` | boolean | `true` | no | A pin on each fixed node (visual notation 2.4) |
| `editor.replace_with_alt` | boolean | `false` | yes | A wire dropped on an input that holds something replaces it only with Alt down (visual notation 2.4) |
| `editor.accept_mismatch` | boolean | `false` | yes | A wire of the wrong type is written, and `check` gives `LC3001` (visual notation 2.4) |
| `editor.drag_on_wire` | `route`, `branch` | `route` | yes | What a drag on a wire does: `route` moves its segment (`wire.route`), and Alt with it starts a branch; `branch` swaps the two (visual notation 2.6) |
| `editor.drag_between_frames` | `move`, `stay` | `move` | yes | What a drag of nodes released over another frame does: `move` moves them into it (`node.reframe`), and Shift with it keeps them in their frame; `stay` swaps the two (visual notation 2.4) |
| `editor.route_with_shift_alt` | boolean | `false` | yes | Shift+Alt in place of Alt, for the drag on a wire with the modifier and on a terminal of a block (visual notation 2.6) |
| `editor.autopatch` | boolean | `true` | yes | Autopatch from the keyboard (visual notation 2.6) |
| `editor.into_wire` | boolean | `true` | yes | Inserting into a wire (visual notation 2.6) |
| `editor.right_click` | `list`, `menu` | `list` | yes | What a right-click on the empty canvas opens: the list of quick insertion, or a menu with `Add a node…`, `Select all`, `Arrange`, `Fit` and `Paste` (notation 2.6) |
| `editor.click_terminal` | `select_then_wire`, `wire`, `select` | `select_then_wire` | yes | What a click on a terminal does: `select_then_wire` selects it, and starts a wire when it is already selected; `wire` selects it and starts a wire at once; `select` only selects it. The same for a hole, for a notch, and for the end of an open wire, which is taken up (visual notation 2.6 and 2.7) |
| `run.record_values` | boolean | `false` | no | A run records its values, its trace, for the wires (ide.md 3) |
| `run.real_time` | boolean | `true` | no | A run of the window goes on the real clock (`mode: "real_time"`); off, on the simulated clock; the operator window runs in real time whatever it says, and `run.start` keeps its own default (ide.md 3) |
| `ai.enabled` | boolean | `true` | no | The switch of AI: off, no agent attaches to the window, and the window shows nothing of AI (ide.md 8) |
| `ai.policies` | a table: MCP client → canonical folder of a project → `ask`, `edits` or `all` | `{}` | no | The policy the user kept for a client on a project, which answers its first connection without asking (ide.md 8) |
| `ai.projects` | a table: MCP client → canonical folder it started in → canonical folder of a project | `{}` | no | The project the user chose, and kept, for a client started in a folder that no window shows: its next start there attaches to the window of that project without asking, while one shows it (ide.md 8; mcp.md 1) |
| `updates.check` | boolean | `true` | no | The desktop window asks GitHub for a newer release at start and once a day; off, only `Help > Check for updates` asks (ide.md 2) |
| `updates.skipped` | a version, or `""` | `""` | no | The release that "Skip this version" set aside: its button does not show, that of a newer one does; `Help > Check for updates` clears it when it finds that release again (ide.md 2) |

Two more keys are described with what they set: `panel.operator_window` in 9.9 and `appearance.channel_color` in 9.10.

The settings of AI and of the agents (`ai.*`, ide.md 8), and those of the checks for a newer version (`updates.*`,
ide.md 2), are the user's: an agent neither reads nor writes them (`agent.not_allowed`), and `settings.get` without a
key leaves them out for it. Where the
panels are, the detached windows and the insertions of the user are the state of the window, kept with it, not keys.

### 9.8 Making a function from a selection

`function.extract` moves nodes into a new function, and puts a call to it in their place, as one step of undo over
both files.

- **The nodes** are in one frame, as for `structure.surround` (9.6): the body of the function, of a loop, or an arm;
  a structure goes with all it holds. Nodes of several frames, or none, are `params.invalid`, and so is a `next`, a
  `collect`, a `last` or an `until`, which stays in its loop (R-6). So is a node that reads or writes a panel element
  (`ui.get`, `ui.set`, spec 10), or holds an `events` with an arm on one (spec 6.5, R-23): the elements belong to their
  call (spec 8.2), and in a new function the node would reach other ones (Q-24). A notifier that an arm waits on is a
  value, and an input as any other.
- **The new file** is `name.lcf`, in the folder of `file`: the same library, so the call needs no `use`. It holds the
  `use` lines that its body needs, the signature, and the lines of the nodes in the order of the text, what each
  holds (constants, the nodes inside a structure) and the order wires between them; no documentation comment, and no description of an
  input or an output. A
  `name` that is not an identifier or is a keyword is `name.invalid`; one that a function or a type of the library
  already bears, that names a library that any file of the library imports (R-1), or that the caller gives a value or
  a generic variable, which would read the call as that (as for `function.rename`), is `name.taken`; an existing file
  is `path.exists`. Nothing is written then.
- **Inputs.** Each value that the nodes read and that is bound outside them (an input of the function, a line, a
  carry, an `in` clause, a pattern) is an input, in the order of the text where the nodes first read it, named as
  the value, with no default, of the type that `check` gives it; the new file imports the library that such a type
  names (`visa.Session`). Where a body of the nodes hides that name (R-3), its readers read the value of that body,
  which is no input. A value whose type is not known yet, or whose type names a generic variable of the caller,
  is `params.invalid`, and the message names it: wiring it or typing it comes first. So is a value, or an output below,
  whose type names a private type of another library (spec 4.4), which the new function could not write. An
  order wire from outside (`after: #beep`) goes to the call.
- **Outputs.** Each value that the nodes bind and that is read outside them, an output of the function included, is
  an output, in the order of the text, named as the value: the call binds the same names, so what reads them outside
  does not change. A labelled node of the selection named by an order wire from outside (`after: #close`) gives its
  label to the call; two such labels are `params.invalid`. When nothing leaves, the call has no output and gets a
  label, `#name`, numbered when taken (N-14). A node outside that reads what the nodes make and that they read is
  `wire.cycle`: the call would read its own output.
- **The error chain**, as in 9.6: when exactly one value of type `error` enters the nodes and exactly one leaves
  them, and neither another value of the new function nor a type of the library (except an opaque type or an alias of
  one, R-1) bears `err`, they become `err: error = none`, the last input, and
  `err`, the last output (spec 7). Inside, the readers of the error that entered read `err`; the error that leaves is
  renamed `err`, or, when the nodes also read it, given by a line `err = e2`, since a reader of `err` reads the input
  (R-2): an error that leaves under the name `err` takes a suffix there (N-14), `err = err2`. `renamed` lists the errors
  that took another name.
- **The call** is one line, where the first line of the nodes was: its positional arguments in the order of the
  inputs, `err:` named, as the examples write it (`raw, dmm2, e2 = read_dmm(resource, err: err)`).
- **Places.** In the caller, the entries of `layout` of the nodes and of the wires between them leave, and the call
  gets a `node … at` entry at the top-left corner of the box of the nodes as drawn, so that it stands where they were;
  the route of a wire that crossed the edge of the selection goes, and the automatic routing draws it. The route to an
  output of the function stays while a value outside the selection still gives its wire the name in the entry, as
  `w = z` does for `wire w -> z` when the node `z` is selected, unless a selected line of the body of the function gives
  that name to the same wire. In the new function, each node gets an entry, the nodes keeping their places relative to
  one another, the top-left corner of their box where the automatic placement of that function puts the top-left corner
  of its nodes, and the wires between them keep their `via` points, as for `fragment.paste`. Inside a structure of the nodes,
  so does the wire of a value from outside, which an input gives there: its points stay as written, in the frame of
  the arm or of the loop (spec 11), and its entry starts at the name that the value has in the new function, `err` in
  the error chain. The entry of a value from outside goes when it names no wire there, or several: by a second name
  that the caller alone gives the value, for example. The same holds for an entry to one of several nodes of one name.
  Of two entries of one wire, one goes, unless only one of them numbers the input. An entry whose name is now that of
  an output too goes when it can mean the wire to that output or another, as `wire k -> k` for
  `k = for k in xs { … }`. Any entry to a node goes when no wire of its name reaches that node. Where many nodes are
  inside one another, many bodies bind one name, or one wire has many names, the command reads only so much
  (architecture 12.7). Past that, the route to one of several nodes of one name can be lost, and the other entries
  that the new function takes are not judged.
- **What stays.** The `use` lines of the caller stay, as after `node.delete`. The callers of the caller do not
  change: its signature does not.
- `names.function` gives the name of the new function, `names.file` its file, and `names.node` the call, as a command
  names it; `files` gives both files. Undo removes the new file and gives the caller back, byte for byte (9.1).
  Like `function.create`, it makes a file: `commands.batch` refuses it.

### 9.9 The panel

The commands of the panel ([ide.md](ide.md) 3 and 9; spec 10, 10.1 and 11.5). Each is in the catalog
of section 6 and the registry of `engine`, and
the key below is a setting as those of 9.7.

**The values of a run.** The window shows the elements of a run through `run.panel`, and sets one through
`run.set_element` (6.4) when the user operates a control: a click and a call of an agent are the same for the run,
with the same refusals and the same event of the trace. A number typed alone into a `numeric` whose type has a unit is
sent in the unit the control shows (`"5 V"`, ide.md 3, #610), which the element
drawn gives: the window adds it, and `run.set_element` still refuses a number with no unit for a type with a unit
(section 5), as it refuses a unit of another dimension. An agent reads the panel with the same command as the window.
`run.panel` and `run.set_element` are in 6.4.

**The window.** The view `panel` (`view.set_view`, `view.get_state`), and `view.operator_window` and
`view.close_operator_window`, the window of the run of ide.md 9, are in 6.7.

**Editing the panel.** The commands `panel.*` are in 6.7 (**The panel**). Each is one step of the
one history of the project, beside the steps of the diagram, takes *`expected_revision`* (6.7), and an agent has it under
its policy (ide.md 8). Elements are named by their name (9.2); a place and a size are in the units of the canvas, on the
grid of 8, but for the free elements that `panel.move` by `[0, 0]` fixes exactly where they are (6.7). The fuzz of `edit` (architecture 12.10) runs them with the others.

**The setting.**

| Key | Values | Default | Project | What it does |
|---|---|---|---|---|
| `panel.operator_window` | a function, named as in 6.5, or `""` | `""` | yes | The operator window of that function opens with the project (ide.md 9); a name that is no function of the folder opens none. Only a project holds it: `settings.set` refuses it without `"scope": "project"`, and the keys of the user never give it |

### 9.10 Several loops

The commands and the setting for several loops (spec 6.2, 6.5, 8.3; [diagram-editing.md](diagram-editing.md) 2.4,
[visual-notation.md](visual-notation.md) 4.1 and 5.3). Each is in the catalog of section 6 and the registry of `engine`,
and the key below is in the table of 9.7.

**Runs.** `run.start` takes the settings of a trace by *`replay`* (6.4). The report gives `queues`, `events` and `waits`
(section 7), and the trace the `arm` of an `events` and `dropped` (section 8).

**Editing.** `structure.surround` takes the kind `events` (9.6). The arms of an `events`, named by their source
(`structure.add_arm`, `structure.set_patterns`, `structure.remove_part`), the `until` of a `for` (`structure.add_until`,
`structure.remove_part`) and the type arguments of a call (`node.set_types`, `node.add`) are in 6.7. Every command that
takes a `match` or a `handle` for its arms and its outputs takes an `events` the same way, its arms named by
their source: `structure.add_yield`, `wire.connect` "Out of an arm" and "Into a structure that gives nothing",
`wire.disconnect` of a `yield`, the error chain of `structure.surround` (9.6), `node.add` and `node.reframe` with `arm`.

The fuzz of `edit` (architecture 12.10) runs these commands with the others.

**The setting.**

| Key | Values | Default | Project | What it does |
|---|---|---|---|---|
| `appearance.channel_color` | `"#RRGGBB"`, or none | none | no | The colour of the wires of a queue or a notifier, in place of `wire.channel` of the theme: in each theme the colour as written, its lightness moved until it holds 4.5:1 on the grounds of that theme, as every wire token (visual notation 4.1, 8) |

### 9.11 Drawing with the mouse

The commands and the settings for the gestures of the mouse ([diagram-editing.md](diagram-editing.md) 2.7) and for
the view `Type` ([ide.md](ide.md) 3). Each is in the catalog of section 6, the registry of `engine` and the table of 9.7.

**Commands described elsewhere.** `structure.surround` takes a hole, a place and a size (9.6). In 6.7: `wire.connect` from
a path that reads a field (**A field of a value**), `structure.add_yield`, `wire.leave`, `wire.enter`, `node.resize`, `node.set_unit`,
what `wire.disconnect`, `wire.route`, `layout.arrange` and `constant.set` do with an open wire or a size, and the
commands of a type (`type.*`). The view `type` of a `.lct` (ide.md 3) is in 6.5
(`view.show_file`, which says when it opens a type on it) and 6.7 (`view.set_view`, `view.get_state`).

**A function reference.** `constant.add` and `constant.set` take one too (`measure = one`, spec 4), and so do
`input.set_constant` (`core.call(one, x)`): a bare name that names a function of the
library of the file, when no value of the function bears it. The `default` of `signature.add` and of
`signature.set_default` takes one as well, even when a value of the function bears that name: a default reads no value.

**The commands of a type.** Each editing command that takes a `.lct` refuses one that does not parse
(`file.unparsed`) and a type of a shipped library (`path.outside_project`). The commands of a
member never ask: their result counts what they broke (`summary`, 9.3), which the window says in the status bar, and undo
puts it back.

**An open wire and the other commands.** It belongs to the node that gives its value. When that node changes frame
(`structure.surround`, `node.reframe`), goes into a new function (`function.extract`) or is copied, its open wires go
with it, their points in the new frame; `node.delete` deletes them; `value.rename` renames them; and a frame holds the
end of an open wire as it holds a node. Those of an input of the function, of a carry or of a name bound by a pattern
stay with it.

**A notch that the file places and the other commands.** Its entry, `input total.k at 48` (spec 11), follows its structure
and its value through every command: a rename of either renames it, and a structure that has no name left gets a label. It
goes with its structure when that one changes frame, goes into a new function or is copied; when the text made does not have
the value, or has it under a name that cannot enter, the entry goes, as it does when one of the two is deleted. It stays when
the last node that read the value inside goes, with the route of its wire: the notch is then one that nothing reads, and `check`
says so (`LC5026`). `wire.disconnect` of `k -> total.k` then removes it, with its route. A command that would make the value
depend on the structure is `wire.cycle`, as one that closes a cycle in a body is.

Such a notch reads its value as a node does: when the node that gives the value goes into a new function (9.8), into a new
structure (9.6) or into another frame (`node.reframe`), the value comes back to the notch as an output, and the entry stays. In
the structure of the notch itself, the value is inside: the entry goes.

**An output that the file places and the other commands.** Its entry, `output scaled.latest at 152` (spec 11), follows its
structure and its output in the same way: a rename of either renames it, a wire that gives the output another name
(`wire.connect` to an output of the function) too, and it goes with its structure into another frame, a new function or a copy.
It goes when the output or the structure is deleted, and when the output becomes that of a carry (`structure.set_passage`). It stays when a
wire into a hole makes the output the error of the bottom line, where it places nothing (`LC5006`).

**What a gesture calls.** One `commands.batch` when there are several, so one step:

| Gesture | Commands |
|---|---|
| Moving a constant off its terminal | `constant.add` with `name` and `at`, then `wire.connect` with `replace` |
| Enlarging it there | the same, then `node.resize` |
| "Detach the constant" in the context menu of its input | `constant.add` with `name` and without `at`, then `wire.connect` with `replace` |
| Making a named constant wider or narrower by its left edge | `node.place`, then `node.resize` |
| Bringing it back to its terminal, by a drag or by "Attach to its input" in the context menu | `input.set_constant` with `replace` and `comments_of`, then `node.delete` |
| Editing an element of an enlarged array | `input.set_constant` with `replace` on its place (`k.1`) |
| Adding one by its `+` | `input.add_value`, then `input.set_constant` on the new place |
| A wire with bends | `wire.connect`, then one `wire.route` per frame with bends |
| An open wire, wired | `wire.disconnect` of `value -> ?`, `wire.connect`, `wire.route` |
| Moving the end of an open wire | `wire.disconnect` of `value -> ?`, then `wire.leave` |
| A wire dropped on the left edge of a structure | `wire.enter`, with `via` for its bends and its junction; `structure.add_clause` for an array on a `for`, Alt up |
| A wire from inside dropped on the right edge of a structure | `structure.add_collect`, `structure.add_last` with Alt, or `structure.add_yield`, with `y` for the height of the drop, but on arms unfolded and for the error on the bottom line; `structure.add_until` in the corner of a `for` |
| A wire drawn back from an input dropped on the right edge of a structure | `structure.add_last`, `structure.add_collect` or `structure.add_yield` of `?`, with its `name`, and `y` as from inside, or `structure.add_carry` from `none` for an `error` of a loop; then `wire.connect` from that output to the input |
| A wire drawn back from an input dropped on the left edge of the structure that holds it | `constant.add` of `?` with its `name`, in the frame of the structure, `wire.enter` of it with `y`, then `wire.connect` from it to the input |
| A wire dropped on a hole with a name, on its pill or its notch | `wire.connect` to the hole |
| Delete on a notch that nothing reads | `wire.disconnect` of `value -> structure.value` |
| The first wire of a `match` with the arm `_` alone | `wire.connect`, `structure.set_patterns` of `_` to the first arm, then `structure.add_arm` for each other one; `wire.connect` alone, and `_` stays, for an enumeration of more than 256 variants or that `functions.list` cuts, and for an output asked from outside, whose hole has no type yet |

`input.set_constant` never deletes the constant that `comments_of` names. This batch moves `limit = 1.5`, its comments with it, to the input
that reads it:

```json
{ "commands": [
  { "id": "input.set_constant", "params": { "file": "f.lcf", "to": "y.b", "value": "1.5", "replace": true, "comments_of": "limit" } },
  { "id": "node.delete", "params": { "file": "f.lcf", "nodes": ["limit"] } }
] }
```

The fuzz of `edit` (architecture 12.10) runs the commands that edit with the others.

**The settings.** `editor.right_click`, `editor.click_terminal` and `view.constant_names` are in 9.7.

### 9.12 Libraries

Release 0.10.0 ([acceptance-0.10.0.md](acceptance-0.10.0.md); spec 4.2 to 4.4). The commands of a library are in the catalog
of 6.7; what is not built yet is marked *(planned)* here. Each writes a part of a `labcraft.toml` and keeps the rest as written,
its comments and its order included; `file.write` and the others of 6.2 still refuse that name.

`library.move` keeps the list `private` right, in the same step, as `function.rename`, `type.rename` and `file.delete` do (6.7,
6.2): a name that goes takes its comma, or its line when it is alone on it, and the key goes with its last name.
All the commands of a library that write are steps of history, and `commands.batch` refuses them (`params.invalid`), as it
does the others that make a file: its row names them. A step can make or rename a folder beside its files: when the system
refuses one of its changes, all of them are given back, and undo and redo do the same.

"The user's alone": the command is `agent.not_allowed` for an agent, attached to a window or under `labcraft-cli mcp`,
since it reads a folder outside the project. `labcraft-cli exec` runs it: whoever types it is the user. An agent can
make a library, set what its manifest says, and move functions; to use a folder outside, it asks the user.

**What they reach** outside the project:

- **The files of a library of `dependencies`** are read as `<linked>/NAME/…`, and are never written, as those of
  `<labcraft>/`: `file.read`, `view.show_function`, `view.show_file`, `functions.list`, `library.describe` and the reports take and give
  this name, as do the other commands that only read one file (`project.search` with `file`, `type.uses`, `view.select`, `fragment.copy`). So do those of a library that one of them brings by its own `dependencies`, but for `functions.list`, since the project cannot
  call it. An agent reads them too, since the user chose that folder. No other path outside the project is opened by
  it: a name that no entry gives is `path.not_found`, and a hidden file, a manifest or a link that leads out of the library is
  `path.outside_project`, as in the project.
- **`from`**, in `library.add`, `library.look` and `library.set_folder`, is the one parameter that takes a folder outside the project,
  absolute or relative to its root; the network and device paths of section 2 stay refused, as written and once the links on
  the way are followed, except a folder of the network share that holds the project. `<linked>/meas` and `<labcraft>/visa` are
  `params.invalid`: the project uses them already.

**Moving functions.**

`library.move` takes functions and types of one library of the project, at most 256 *(proposed)*, and puts them in
another.

- **What follows**: every call and every reference in the project gets its new name (`read_volts` becomes
  `meas.read_volts`, and the other way when it comes home) with the `use` it needs; a `use` that nothing needs any
  more goes; its comment stays, above the others. In the files moved, what stays in the library they leave is named from
  their new place. The entries of `layout` do not change: no block moves. A file whose text does not change is moved byte for
  byte.
- **What refuses it**, before anything is written: a file that calls what stays in a root without a `name`, which
  nothing can use, or a private function or type that stays in the library it leaves; a file that stays in a library and
  calls what goes to such a root; a cycle between the two libraries, or through others; a function or a type of that name
  there, case aside (`path.exists`); a name that a changed file already gives to a value, or that a library imported there
  has (`name.taken`); a file that does not parse and writes the name of what is moved (`file.unparsed`); a library that
  only the `dependencies` of the library it leaves name (`library.missing`).
- **What would have to come too.** For what stays behind and for a cycle, the error is `library.left_behind`, with in `needs`
  all the files that would have to come too, so that the command with them as well leaves nothing behind: the window offers
  to move them all. It is empty when no move of more files would do: another library is in the way, one of them cannot go
  there, or they are more than one command takes. A cycle goes away by moving what the other library uses, or what uses it:
  `needs` gives the shorter list. A name that one of them would take from a value is said by the command that moves them.
- **Into a new library**, with `create`: its folder and its manifest are made in the step that moves the files, so that one undo takes
  all of it back. A refusal leaves no folder.
- **What a manifest lists** in `always`, `atomic` or `resources` is not moved (`params.invalid`), neither out of its library, where
  what the list says of it would be lost, nor into one whose list has its name.
- **The project is checked as it would be**, before anything is written: a move that would give a file any other diagnostic
  that it does not have is `params.invalid`, with that diagnostic.
- **`private`**: a private function leaves the list of the library it leaves, and arrives public, which the result
  says; its name leaves the list of the library where it arrives, if that one had it.
- **Each file is written where it goes before it is removed**, so that a computer that stops in the middle loses none.
- A project that uses the library from another folder is not open here: its calls do not follow, and its `check` names
  what is missing.

**A library of another folder.**

- **`library.add`** reads the folder first, and writes nothing when: it holds no library (`params.invalid`); its manifest does not
  read, or for a copy that of a sub-library (`file.unparsed`); its name is taken, by a
  folder of the project, a shipped library or an entry (`name.taken`, with which one). Then it resolves every `use` of
  the library, those of its sub-libraries included, as `check` would in this project: a library that it does not find is `library.missing`,
  with its name, and one that it brings in its own `dependencies` under a name that another folder has here is `name.taken`, as is a
  `use` of it or of the project that would find another library than before. A folder
  of the project that a linked library would need is missing to it (cli.md 3): the message proposes the copy. A
  sub-library that uses the library above it, or one beside it, is missing it, as is a folder that names one of its own as the root of a
  project does: the message proposes to add that one first. To link, a
  relative path must exist: a folder of another drive can only be copied. A folder inside the project is `params.invalid`: it
  is already a library of it.
- **What does not stop it**: an error that the library has where it is, in a file that does not parse or in a body. The
  `diagnostics` of the result say what `check` says of it in the project.
- **The name** is the `name` of its manifest, or that of its folder; one that no `use` can write is `name.invalid`.
- **`library.look`** says all this before the click, by the same rules, and writes nothing. What keeps the library from being read at all (no
  folder, no library in it, a manifest that is not TOML, a name that no `use` can write) is the error of the command, as it is that of `library.add`. Else it
  describes the library, and `link` and `copy` each hold what `library.add` would give in that mode, or its `error`.
- **A copy** takes the `.lcf`, the `.lct`, the simulation files and the manifest of the library and of its
  sub-libraries, no hidden file and no link, byte for byte but the manifest, which gets `copied_from` and loses the
  entries of `dependencies` that were copied, and those that no `use` reads (`core`, `LC0110`); a library without a manifest gets one that holds `copied_from` alone. It takes with
  it the libraries of other folders that it uses, by its own `dependencies`, used or not, or by those of the project: a project
  never keeps half of what it needs. Each copy is a folder at the root of the project, under its name, and the entries
  of the project for it go. When another linked library uses one that would be copied, there would be two of that
  name: the error is `name.taken`, with that library in `needs`, and the window offers to copy both, as `names` takes several. A
  copy whose files the history cannot keep (`--max-file-size`, or 64 MiB in all) is `file.too_large`. A folder or a file of
  the project that bears the name, whatever its case, is `name.taken`. A file whose name not every system can hold, or that differs from
  another by its case alone, is `path.invalid`, and two libraries to copy whose names do so are `name.taken`. A library that holds the project itself can only be linked. In a project that has a
  `name` (spec 4.2), the folder is `bench.meas`: a copy of a library that its files use as `meas` is `params.invalid`.
- **Undo** gives back the link or removes the copy, in one step. Undo and redo never write in the original: a step whose folder is now a
  link is `file.stale`, for every command.
- **An entry written in a way that no command follows** (`{ dsp.path = "../dsp" }` in a table on one line) is `file.unparsed`, and nothing
  is written.
- **A change in an original**, its manifest included, is seen as a change of a file of the project is, and checked again; it is no
  step of the history of the project, since the project did not change. So are a folder that goes away, one that comes back, and
  the libraries that a linked one brings by its own `dependencies`. The home folder or a whole disk, which is no library, is not
  followed, and the window says so. On Windows, as for the folder of the project, no folder above one that is followed can be renamed or
  removed while the project is open.
- **Since last time.** `.labcraft/libraries.toml`, which git does not see, keeps the SHA-256 of what each library of
  `dependencies`, and each of its sub-libraries that something uses, held when the project was last open on this computer. When it
  differs at the next opening, `view.open` names the library in `changed_libraries`, and the window says so once
  (ide.md 4). The first opening says nothing, nor does a library seen for the first time, or a change
  that the window saw while the project was open. A library that is not there is still known when it comes back. Only a window
  on the root of the project writes the file: what an agent or the command line reads, the user has not seen. A file that does
  not read is as one that is not there, and one that cannot be written is left: neither is ever an error.
- **In a trace**, the first line names the libraries of `dependencies` that the run read, in `libraries` (section 8).

## 10. Left for later

Each can be added without breaking anything above: the other commands of the viewer (zoom, pan), probes and breakpoints (M5),
scripts of commands in a file, run by `labcraft-cli script` (D-18; `run` runs
a program), pasting with the wires from outside kept (notation 2.6), taking nodes out
of a structure, reordering a signature, moving a function to another library, crash reports that replay the commands
that led to a bug (a Craft rule).
