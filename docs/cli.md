# Command line: `fmt`, `check`, `run`, `diagram` and the IDE

This document is the contract of `labcraft-cli fmt`, `labcraft-cli check`, `labcraft-cli run`,
`labcraft-cli diagram` and of the command line of the desktop IDE `labcraft` (section 8): their arguments, exit codes, reports and diagnostic codes. An agent reads the reports below to fix a program without help,
so they are part of the interface and are tested (acceptance scenarios
[2, 4 and 5](acceptance-m0.md)).

It follows the Craft CLIs, `gridcraft-cli check` above all: exit codes 0, 1 and 2, `--json` that
prints one object, a named schema version, a report that counts everything even when it lists
only part of it, and an error when a scan finds nothing to check.

## 1. Common rules

```text
labcraft-cli fmt   [--check] [--json] [options] PATH...
labcraft-cli check [--json] [--deny-warnings] [--lib-path DIR]... [options] FOLDER...
labcraft-cli run   [--json] [run options] [options] FOLDER FUNCTION
labcraft-cli diagram --svg --out DIR [--json] [diagram options] [options] FOLDER [FUNCTION]...
labcraft-cli mcp  [--project DIR] [--lib-path DIR]... [--allow-hardware ENDPOINT]... [--allow-path DIR]... [options]
labcraft-cli mcp setup [--dry-run] [--client NAME]...
labcraft-cli exec [--project DIR] [--lib-path DIR]... [options] ID [PARAMS]
labcraft-cli new  [--json] FOLDER
labcraft-cli version
labcraft-cli --help
```

| Exit code | Meaning |
|---|---|
| 0 | No error. Warnings do not change the code, unless `--deny-warnings` is given. For `run`, an error outside what the run reaches does not count (section 6.1) |
| 1 | An error was found: a diagnostic of severity `error`, or a file that is not canonical under `fmt --check` |
| 2 | Wrong usage: unknown option, no path, a file given to `check`. A plain message on stderr, nothing on stdout, nothing read or written |

`mcp` ([mcp.md](mcp.md)) takes no `--json`, since stdout is MCP's, and ends with 0 when stdin closes.
`run` adds 3 (`aborted`) and 4 (`fault`), and uses 1 for the statuses `error` (spec 8.2) and `refused`
([commands.md](commands.md), section 7). `diagram` uses 1 when a function is not drawn, and not for the errors that
it marks on a drawing (section 7.1). `new` uses 1 when it makes no project (section 11). A missing
path is exit 1 with a diagnostic, not exit 2: a path is data, and a bad one does not hide the
diagnostics of the others.

| Option | Meaning |
|---|---|
| `--json` | One JSON document on stdout (section 4), nothing else |
| `--max-report N` | Diagnostics listed, default 1,000. Beyond it, errors are kept before warnings and `truncated` is true; the counts stay complete |
| `--max-file-size BYTES` | Default 4 MiB (scenario 4), for a file and for what `fmt` would write, at most 1 GiB: reading takes many times the size of a file, and running out of memory ends the process. A larger value is wrong usage. At the default, `fmt` and `check` of any file stay within the bounds of scenario 4; a function of 20,000 nodes, the most that a diagram draws, takes about 1.5 MiB with its `layout` |
| `--max-nesting N` | Depth of nested structures, parentheses of units, types and array literals, with one counter (spec 14.1), default 256, at most 1,024 (scenario 4): a stack is sized from it. A larger value is wrong usage. The WASM hosts stop at 256, so a file nested deeper reads only here ([architecture](architecture.md), section 4) |
| `--` | What follows is a path, even if it starts with `-` |
| `--help` | Prints the usage above on stdout and exits 0, whether given on its own or after any command (and before `--`); nothing is read or written |

The exit code describes the files, so a stdout that cannot be written does not change it.

Reaching a limit on the input is a diagnostic with a code, never a crash; `--max-report` only
shortens the report. Output is in English (D-21), an error of the operating system included, in UTF-8,
without color unless stdout is a terminal. Every failure gives a diagnostic and processing goes on
with the next file; the tool does not stop at the first bad file. A file that gets `LC0001`, `LC0003`,
`LC0004`, `LC0006`, `LC0007`, `LC0101` or `LC0102` is not read further, and gets no other diagnostic.

**Paths in reports** use `/` on every platform, relative to the current folder when the file is
under it. Files of the libraries built into the tool are shown as `<labcraft>/visa/close.lcf`.

**Walking a folder.** Recursive, in code point order of the paths: `.lcf` and `.lct` files, skipping
folders whose name starts with `.`. A symbolic link is not followed and gives the warning `LC0009`.
At most 32 levels of folders and 100,000 files (the limits of `gridcraft-cli check`), and
1 GiB in a library; what is left out gives the error `LC0010`. A path where nothing is found gives the error `LC0002`,
unless reading it gave an error of its own, or it holds a manifest, which makes it a library (spec 4.2):
a typo in CI must not look like a success. A file named explicitly on the command line must have
one of the two extensions, written in lower case; so must what it points to, if it is a link.

These bounds apply to each folder given, which is the first level and counts among its 100,000 folders. Folders
are walked in the order of their paths, depth first, so the same ones stay on every machine; among the files
found, the first ones in the order of the paths stay. A file over the size limit counts only for what would be
read of it. A file is known by its path without links, so one given twice, or also reached through a folder,
counts once; the order of the paths on the command line changes nothing. A symbolic link named on the command line is followed, and `fmt`
writes through it, so it stays a link. A device or a pipe with one of the two extensions is never read, and
gives `LC0001`. On Windows, a stream (`notes.txt:a.lcf`) gives `LC0008`.

## 2. `fmt`

Writes each file in canonical form (spec 5.2). It works **one file at a time and reads no other
file**, so its result depends only on the bytes of the file.

- Without `--check`: a file whose canonical form differs is rewritten atomically (a temporary file,
  then a rename). A file that is already canonical is not touched, so its modification time does
  not change and a watcher sees nothing.
- With `--check`: nothing is written. Each file that would change gets the error `LC6001`, located
  at the first line that differs. Exit 1 if there is one.

A file that cannot be read or parsed gets its diagnostics and stays unchanged, whatever the option.

**A canonical form over `--max-file-size`** gets the error `LC6003`, and the file stays unchanged, whatever the
option. Indentation grows with nesting, so 4 MiB of short lines nested 256 levels deep would take over 1 GiB, and a
text over the limit could not be read again. **A file that cannot be replaced**, such as a read-only one, gets
the same error.

**What `fmt` changes:** line endings and the end of the file, a byte order mark (section 2 of the
spec); names and units in their one spelling (R-20); `use` lines; the order of lines; the layout of
the text; the items of `panel` and `layout`; layout entries that name nothing (`LC5004`): a `node` entry
on no node, a `wire` entry that starts at no name that the function binds or label, or at a terminal
(`raw.session`), or ends at no node, an `input` or an `output` entry on no input or output of that kind, an
`input` entry of a notch (`input total.k`) on no structure or no value, an `output` entry (`output scaled.latest`) on no
structure or on no output that its line names, an `element` entry on no element of the panel.
An entry that names an input or an output of the function, or a line such as `k = step.low`, which a single
file cannot tell from a constant, stays for `check` (spec 11).

**Layout entries outside a function.** An `extern` file has no node, so `fmt` removes all of its
entries, even those that name a parameter (`LC5004`), and the `size` of a constant that cannot have one, whose position stays; an item kept for the containers of the panel stays, for `check` to
refuse (`LC4006`). In a type file it removes none: the section
stays for `check` to refuse (`LC0104`).

**What it never changes:** the text of strings and comments (apart from the space after `//` and
the spaces at the end of a line), the spelling of number literals, the meaning of the program
(scenario 5). **It never deletes a comment:** a duplicate `use`, a stale layout entry or an empty
section that has a comment attached stays (spec 5.2).

**A body it cannot order** (a cycle, a value or a label defined twice) keeps its written order: its
layout is still normalized, the warning `LC6002` says so, and no layout entry of the function is
removed. `fmt` does not know whether a name resolves in the library: a name that the file does not
define creates no dependency between lines, and that is all `fmt` needs to know. Finding it is the
job of `check`.

**What `fmt` reports**, and nothing else, so that it does not depend on the library: `LC0001` to
`LC0010`, `LC0099`, `LC0101`, `LC0102`, `LC1001` to `LC1005`, `LC5004` when it removes an entry, and
`LC6001` to `LC6003`. A number too large for any type, or a `panel` in a type file, is not its
business: the file parses, and `check` reports it.

## 3. `check`

Checks the libraries given as folders, without running anything: names, signatures, types and units,
dataflow rules, panel, layout, icon. It writes nothing and does not care whether a file is canonical.

**A library is a folder.** Its files are the `.lcf` and `.lct` files directly in it; each sub-folder
that holds such files, or a manifest, is a sub-library, and is checked as well. A folder with a manifest and no other file
is a library: it checks with no diagnostic, and `use` finds it.

**Its manifest**, `labcraft.toml`, is read whole (spec 4.2), whichever rule below found the library: a function marked
`always` runs, one marked `atomic` holds its resources (spec 8.1), and `diagram` draws the blocks of its functions
by its `[mask]` (spec 11.3). What it lists in `private`, only the files directly in its folder can name (spec 4.4). A manifest
that cannot be read (not TOML, larger than `--max-file-size`) is a warning, `LC0106`, and none of it is read: its
`dependencies` are unknown (`LC2004` in the files that use them). In a
library that declares a native function, which only it may mark `always`, or a function written in
LabCraft that receives a resource, which only it may mark `atomic`, it is the error
`LC0105` instead, so that a run that reaches that library never goes on without its `always` or its `atomic` and
without a word, even as a dependency. One that reads and says something wrong of `name`, `always`, `atomic` or
`resources`, or whose `private` is not a list of names, is `LC0105`; a name in `private` that the library does not have is the
warning `LC0111`; a key that a manifest does not have, or that is of the wrong kind, is the warning `LC0110`; what
its `[mask]` cannot say is the warning `LC0107`,
and the blocks keep that field's default. In a library shipped with LabCraft, each of these is `LC0105`, as is a manifest
without a `name` or a `version`, or with `dependencies`. Its `name` is that of its folder, whatever the path
that finds it (`visa` for `libs/visa`, which the folder given names `libs.visa`); it may be left out (a manifest that
holds a mask alone has none), and that of the folder given to `check`, or of a library of `dependencies`, is not compared
with its folder (`meas-main` can hold `meas`). A
file bears the name of what it declares, and the names of files and folders are names that every system can hold (spec, R-22:
`LC2023`, `LC2024`, `LC2025`). A folder given inside another one given
is one of its sub-libraries, even one that a walk of the outer folder would not reach, such as `.hidden`: each
file is checked once, under the outermost folder given.

**Resolving `use lib`**, first match wins:

1. the primitives of the language (`core`, `string`, `array`, `errors`, `time`, `ui`), which cannot
   be replaced. A primitive library added later ranks with rule 6 instead, after the folders of the
   project (spec, 14.1, new words);
2. the name that a manifest above the file gives to its own folder: `use meas.raw` in a file of `meas` (spec 4.2);
3. a sub-folder `lib` of the `FOLDER` given to `check` (`use a.b`: the folder `a/b`), when that folder has no `name` in its
   manifest;
4. the `dependencies` of the library that holds the file, then of each library that holds it, then of `FOLDER` (spec
   4.3);
5. `DIR/lib`, for each `--lib-path DIR`, in the order given;
6. the libraries shipped with LabCraft (`visa`, `scpi`, `net`, `serial`, `file`, `csv`, `console`, and the primitives
   `bytes`, `queue` and `notifier`, added after M0: rule 1), whose declarations are built into the tool, so that `check` works in any folder
   and in the WASM build.

A library shipped with LabCraft follows only rules 1 and 6: a folder or an entry `visa` in a project replaces
`visa` for that project, but not for `scpi`. In a project that has a `name`, the folder `visa` is `meas.visa` (rule 2):
`use visa` still takes the shipped one, or that of a `--lib-path`, with the warning `LC2029`; so for `bytes`, `queue`
and `notifier`. A library found by rule 4 or 5 follows the others but rule 3: it does not see the
folders of the project, so a library that needs one of them must be copied into the project. Its errors are reported once. A `--lib-path` gives a name to what it
holds, even to a folder given: `check p --lib-path .` reads `p` again as a dependency when a `use p` asks for it,
and if `p` itself says `use p`, that is a cycle (`LC2021`). A dependency whose files a folder given has all
reached says nothing more, apart from a cycle, and, for one of `dependencies`, the libraries that it does not find. Names are compared exactly, even on a file system that
ignores case: `use VISA` does not find `visa`.

Names of files and folders are compared with those of the program after normalization (R-20), so
that `use é` finds a folder whose name the file system decomposes. A folder with neither a file of its own nor a manifest is no
library, though its sub-folders can be: `use a` does not find it, and `use a.b` still finds `a/b`. A symbolic
link is not followed. A dependency found by rules 4
to 6 is read for its signatures, types and manifest only: its bodies are checked when it is itself
the library being checked, and so are its sub-folders, which nothing reads until a `use` names them. A
dependency that cannot be read is reported, since it is the cause; so are its other errors, and not its
warnings. The limits of the command line do not apply to the libraries built into the tool. A `--lib-path` that
cannot be listed gets `LC0001` once and is skipped, and a file given there is wrong usage.

**The libraries of another folder** (`dependencies`, spec 4.3). The bodies of one are checked when it is itself what is
checked, or when a run can reach them (6.1). Its path is
read where it leads, outside `FOLDER` too; a symbolic link is not followed. A check reads at most 256 of them and 1024
entries *(proposed)*, and of the files of all of them together at most what it reads of one library (`LC0010`). In the WASM build, and on the web page, a
path that leaves the project cannot be read: `LC0109` says so and proposes to copy the library on the desktop.

**The name of a file of `dependencies`**, in a report, a trace and a command, is `<linked>/meas/read_volts.lcf`, as
`<labcraft>/visa/open.lcf` is that of a shipped library: one name is one library, so it says which, and it is the same
on every computer.

A call to a function that a library does not have (`LC2002`) says which library it read, when it is one of
`dependencies`: ``the library `meas` 1.3.0, at `../bench_a/meas`, has no function `within` ``.

**One error, one diagnostic** (scenario 2). A value whose type is unknown because of an error
upstream takes an error type that matches everything; a call to a function whose file does not parse
gives no further diagnostic. A file with a syntax error gives at least one diagnostic and is not
checked further; the other files of the library are. Such a file may declare what its name says (R-22): `bad.lcf` the
function `bad`, `T.lct` the type `T`. So a name that the library does not seem to have, and that a file of that name
which does not read may declare, gives no `LC2001`, `LC2002` or `LC2003`; any other name does, and a library used
without `use` still gets its `LC2005`. A bug that stops a file (`LC0099`) hides any
name of its library.

`--deny-warnings` makes warnings count for the status and the exit code. This is what scenario 1
asks of an agent, and what a project can ask of its CI.

## 4. Reports

### 4.1 Human-readable form

```text
bench/power.lcf:9:27: error[LC3002]: cannot add `f64[V]` and `f64[A]`: different dimensions
  in function `power`, node `p`: p = core.add(voltage, current)
  wire `voltage`: fn.voltage -> p.a
  wire `current`: current.result -> p.b
  expected `f64[V]`, found `f64[A]`
check: 1 library, 14 functions, 3 types: 1 error, 0 warnings
```

The first line of a diagnostic always starts with `file:line:column: severity[code]: message`
(`file: severity[code]: message` when the problem has no position). Details follow, indented. The
last line is the summary. Everything goes to stdout. So that a file name cannot forge a line or drive a
terminal, control characters, line separators and bidirectional controls and marks show as escapes (`\u{a}`).

`fmt` first names each file it rewrote, and its summary counts files:

```text
formatted bench/power.lcf
bench/old.lcf:4:1: error[LC1001]: expected a statement, found `)`
fmt: 12 files, 1 changed: 1 error, 0 warnings
```

When the list is cut, the summary ends with the number listed: `(1000 listed)`.

### 4.2 JSON form

`--json` gives the same content. The same diagnostics come from the MCP server.

```json
{
  "schema": "labcraft-check/1",
  "status": "error",
  "summary": {
    "libraries": 1, "functions": 14, "types": 3,
    "errors": 1, "warnings": 0, "truncated": false
  },
  "diagnostics": [
    {
      "code": "LC3002",
      "severity": "error",
      "message": "cannot add `f64[V]` and `f64[A]`: different dimensions",
      "file": "bench/power.lcf",
      "span": { "start": { "line": 9, "column": 27 }, "end": { "line": 9, "column": 34 } },
      "function": "power",
      "node": { "name": "p", "text": "p = core.add(voltage, current)" },
      "wires": [
        { "value": "voltage", "from": "fn.voltage", "to": "p.a" },
        { "value": "current", "from": "current.result", "to": "p.b" }
      ],
      "expected": "f64[V]",
      "found": "f64[A]"
    }
  ]
}
```

A fix and a related place have this form:

```json
{
  "fixes": [
    {
      "title": "Convert with `core.round_to_i32`",
      "edits": [
        {
          "span": { "start": { "line": 4, "column": 5 }, "end": { "line": 4, "column": 5 } },
          "text": "n2 = core.round_to_i32(x)\n    "
        }
      ]
    }
  ],
  "related": [
    {
      "message": "`voltage` is already defined here",
      "file": "bench/power.lcf",
      "span": { "start": { "line": 5, "column": 5 }, "end": { "line": 5, "column": 12 } }
    }
  ]
}
```

`fmt --json` has the same form, with the schema `labcraft-fmt/1`, a summary
(`files`, `changed`, `errors`, `warnings`, `truncated`) and a list
`files: [{ "file": "...", "result": "unchanged" | "formatted" | "not_canonical" | "error" }]`, in the order of
the paths. `changed` counts the files rewritten, so it is 0 under `--check`. A folder or a path that does not
exist is not a file: its diagnostics stand alone.

| Field | Always | Content |
|---|---|---|
| `schema` | yes | Name and version of this schema (section 4.4) |
| `status` | yes | `ok` or `error`; `error` exactly when the exit code is 1 |
| `summary`, `diagnostics` | yes | Counts, complete even when the list is cut; the list, `[]` when there is none |
| `code`, `severity`, `message` | yes | Stable code, severity set by the code (`error` or `warning`), English text |
| `file` | yes | Path (section 1) |
| `span` | no | Start and exclusive end. Lines and columns count from 1; **columns count Unicode code points** of the file as read, a byte order mark excluded, like the line width of spec 5.2. A diagnostic said on a structure spans its statement from its start to its end, its body included, and one said on an arm spans the arm with its body, its `node` that of the structure, as the `span` of a fault ([commands.md](commands.md) 7); a place of `related` the same. A diagnostic that the table of codes places on a call has the span of the call expression, not of the whole line. Absent when the problem concerns the file as a whole |
| `function` | no | The function at fault: the one whose body holds the place of `span` (and the line of `node`), even when what it calls has a part in the fault; for a diagnostic of its `panel`, `layout` or other section, the function of the file |
| `node` | no | The name of its line (spec 5.2), absent if empty, and its text in canonical form |
| `wires` | no | The wires or terminals at fault: `value`, the name of the wire; `from` and `to`, terminals (section 4.3). Each is present when it exists: a bad unit argument has only `to` (`n = core.unitless(voltage, [A])`: `to` is `n.unit`) |
| `expected`, `found` | no | Types as written in the language, units included. The type of an input or an output of a function shows its units as its type writes them (`f64[mV/s]`), and so does the message, but for a few that keep the name of the unit, such as `LC3018` and `LC5013`; any other unit that has no name shows in its expanded form (`f64[m^2*g/s^4/A]`, spec 3.3). The language reads both back; a type that an error upstream left unknown shows as `unknown` |
| `fixes` | no | A fix when one exists: a `title`, and `edits` to apply to the file when the fix is mechanical |
| `related` | no | Other places: where a name is already defined, the first of two conflicting arms |

A field that does not apply is absent, not `null`. So that a hostile file cannot make the report huge,
every text that can repeat a name of the file (`message`, `function`, `node`, `wires`, a type, the title
of a fix, the message of a related place) is cut at 200 code points and ends with `…`, and a diagnostic
lists at most 32 wires, fixes, edits or related places. An edit is never cut, since it would change the
program when applied: a fix whose edits are too long or too many keeps its title alone. Paths are not
cut: walking a folder bounds them.

A fix that calls a function of another library also adds its `use`, in its sorted place, when the file lacks it. Fixes are suggestions and nothing applies them. `core.with_unit`, for example, asserts something
the tool cannot know, and the choice stays with the author.

Diagnostics are sorted by `file` in code point order, then line, column (those with no `span` first),
code and message, so that the same input always gives the same report. The expected results of the
corpora ([tests/acceptance](../tests/acceptance/README.md)) compare everything except the text of
`message` and `fixes`. A problem across files
(`LC2013`, `LC2016`, `LC2017`, `LC2024`) is reported once, on the last file in path order for `LC2013` and `LC2024` and on the first
for `LC2016` and `LC2017`, with the others in `related`.

A value that does not convert gets the code of where it goes: `LC3001` or `LC3004` on an input, `LC3003` on an
output, `LC3006` in an arm, `LC3007` on a carry, `LC3001` as an element of an array, `LC3015` on a field or a value of a
construction, element of an array included, `LC3017` in a default value, whatever it builds. A literal too large keeps its
`LC3018`, and a conversion whose ratio of scales is out of bounds its `LC3016`, wherever they go, a default included. So a narrowing to an output is
`LC3003`, and its fix still names the conversion. A default has no fix that adds a node, since it reads nothing of the
diagram; its terminal is that of the parameter, `fn.gain`, or of the panel element, `panel.gain`. A generic primitive that does not match what it goes to has
no type to compare: `LC3008`, except in a construction or a default, which keep their code. A type argument or an array makes a variable fixed, and an input against
it is an input like another: `LC3001` where two wires that meet would give `LC3002`. An array of wires, or a constant
whose rows differ, gets the code of where it goes when an `[f64; 2]` is expected, and the fix names `array.from_rows` or says
to give the rows one length. The wire on a `string.format` field gets `LC3001` for a type or a format that it cannot show.

### 4.3 Terminals

A terminal is written like the `wire` entries of the `layout` section (spec 11), with the names of
the signatures:

| Form | Terminal |
|---|---|
| `dmm.session`, `#close.err` | Output or input of a node, designated by the name of its line |
| `@12.err` | Output or input of a node with no name, on line 12: a call statement without a label, or a line whose outputs are all `_` or `next x` |
| `fn.power` | Input or output of the function: `fn` is reserved, so no node has that name |
| `next.n`, `until`, `collect.0`, `last.0`, `yield.1` | Carry `n`; the condition of the loop; a `collect`, a `last` and a value of a `yield`, by position from 0 among those of its kind |
| `p.x`, `r.0` | A field of a node that builds a struct or a `waveform`; a value of a node that builds a variant, by position from 0 |
| `limit.value` | The output of a named constant (spec 5.1) |
| `panel.gain` | A panel element, for its `default:`: a `panel` is a section, and no node has that name |

### 4.4 What is stable

- **Codes.** A code keeps its meaning forever. A code that is no longer used stays reserved, and is
  never given another meaning. Its severity can change only with a release note. A code of the form
  `library:code` (`visa:S001`) belongs to that library, which writes its meaning with its format
  ([libs/visa/simulation.md](../libs/visa/simulation.md), section 7) and keeps it by the same rule; how
  a library gives its diagnostics to the tool is written with the architecture.
- **Schema.** `labcraft-check/1`, as in the other Craft apps. Adding a field does not change it, and
  a reader ignores fields it does not know. Removing or redefining a field raises the version.
- **Human-readable form.** Its first line, as described above. The rest can change.
- **Messages** can improve at any time: a tool decides on `code` and on fields, never on the text of
  `message`.

## 5. Diagnostic codes

`LC` and four digits; the first two digits give the family. This first list comes from the rules of
the spec and from the corpora of scenarios 2 and 4. New codes can be added at any time, and the
message of each one is written with its implementation. `S2` marks a case of the corpus of
scenario 2.

Reserved: `LC7xxx` for `diagram` (section 7.6), `LC8xxx` for `run` (faults and
arguments, section 6.6).
`LC9xxx` stays free: MCP reports a failed call with a command error ([commands.md](commands.md),
section 3), not a diagnostic.

### Reading a file: `LC00`, `LC01`

| Code | Severity | Problem | Spec |
|---|---|---|---|
| `LC0001` | error | Path missing or unreadable, or not a regular file | scenario 4 |
| `LC0002` | error | Nothing to check: no `.lcf` or `.lct` file and no manifest under this path | 1 |
| `LC0003` | error | Not valid UTF-8 | 2 |
| `LC0004` | error | Forbidden character: a control character (Unicode category Cc) other than tab and line feed, a CR not followed by a line feed | 2 |
| `LC0005` | warning | Bidirectional control character (U+202A to U+202E, U+2066 to U+2069) in a string or a comment, once for each of them: the text does not read as it runs. In a name it is a syntax error | 2 |
| `LC0006` | error | File over the size limit | scenario 4 |
| `LC0007` | error | Nesting over the limit: the 257th level by default, all kinds counted together | 14.1, scenario 4 |
| `LC0008` | error | File named explicitly without the `.lcf` or `.lct` extension | 2 |
| `LC0009` | warning | Symbolic link met in a folder: not followed | scenario 4 |
| `LC0010` | error | Files left out: too many files, folders, levels of folders or bytes in a library | scenario 4 |
| `LC0099` | error | Internal error of the tool, reported instead of a crash: a bug, or a system that would not let the work start | scenario 4 |
| `LC0101` | error | First line is not a `labcraft N` header: a blank line or a comment before it, other text on its line, a version that is not an integer | 2, 14.2 |
| `LC0102` | error | Format version not supported: any integer other than the exact text `1`, such as a newer one (`labcraft 99999`), `0` or `01` | 2, 14.2 |
| `LC0103` | error | Declaration in the wrong kind of file: a `fn` in a `.lct`, a `type` in a `.lcf` | 2 |
| `LC0104` | error | `panel`, `layout`, `icon`, `terminals` or `outline` section in a type file | R-19 |
| `LC0105` | error | Manifest of a shipped library that is wrong in any way, or that lacks its `name` or its `version`, or that has `dependencies`; manifest of a library that declares a native function or a function written in LabCraft that receives a resource, that cannot be read; manifest of any library that names another library than its folder, gives `name`, `always`, `atomic`, `resources` or `private` of the wrong kind (`name = 1`, `always = "close"`, `atomic = "query"`, `private = "to_volts"`: everything is then public, and the error is on the key), an `always` on something other than a native function of the library, an `atomic` on something other than a function of the library written in LabCraft that receives a resource (spec 8.1), or a resource that is not an opaque type of it | 1, 4.4, 7.2, 8.1 |
| `LC0106` | warning | Manifest of a user library without a native function, and without a function that receives a resource, that cannot be read (not TOML, not UTF-8, larger than `--max-file-size`, a symbolic link, an error of the system): none of it is read, neither `always`, nor `atomic`, nor `resources`, nor `[mask]` | 1, 7.2, 8.1, 11.3 |
| `LC0107` | warning | Table `[mask]` of a manifest that cannot say something: `mask` that is not a table, a field that the mask does not know, a value that it refuses (a colour that is not `#RRGGBB`, a `band_place` other than `inside`, `above` or `hidden`, a `band` empty, of more than 64 characters, or holding a line break or another control character, an `outline` that does not read or that is an error as a section, `LC5016`); the field keeps its default | 11.3 |
| `LC0108` | error | Entry of `dependencies` with no path that every computer can read: an absolute path, a drive, a `\`, a network name (`//server`), an empty path, or one of more than 4096 bytes or 64 names *(proposed)*, no `path` (`git` and `version` need a newer LabCraft), or a name that no `use` can write. On the name of the entry, in the manifest | 4.3 |
| `LC0109` | error | Library of `dependencies` that is not there: no folder at its path, or a symbolic link on the way, or a folder that holds no library or one of another name; on the web page, any path that leaves the project. The message says where the path leads. On the name of the entry, once: the files that use it say nothing, and only a run that reaches one of them is refused | 4.3 |
| `LC0110` | warning | Key that a manifest does not have, a value of the wrong kind (`version = "1.2"`, a list `dependencies = ["visa"]`), or a key of an entry of `dependencies` beside its `path`: it is not read. An entry of `dependencies` named `core`, `string`, `array`, `errors`, `time` or `ui`, which nothing replaces: it is never used. On the key, or on the name of the entry. The keys reserved by spec 4.2 say nothing | 4.2, 4.3 |
| `LC0111` | warning | Name in the list `private` of a manifest that is neither a function nor a type of its library. On the name, quotes included. A name that a file which does not read may declare says nothing | 4.4 |
| `LC0112` | warning | Entry of `dependencies` that takes the place of a library shipped with LabCraft in the project. On the name of the entry | 4.3 |

### Syntax: `LC10`

| Code | Severity | Problem | Spec |
|---|---|---|---|
| `LC1001` | error | Syntax error; the message lists what was expected | 14 |
| `LC1002` | error | Unexpected end of file (truncated file) | 14 |
| `LC1003` | error | Unterminated string or unknown escape | 14.1 |
| `LC1004` | error | Call where a value is expected, nested call above all; the fix names the intermediate value, except in a default value, which has no line before it | R-9, 5.1, R-21 |
| `LC1005` | error | Reserved word where a name is expected | 14.1 |
| `LC1006` | error | Number or type out of bounds: `1e999`, an integer beyond `i64` and `u64`, a unit exponent or scale out of bounds (±127, 1e300), an array of 0 or more than 32 dimensions, a type nested beyond `--max-nesting`, through its lines or its files | 3, scenario 4 |

### Names: `LC20`

| Code | Severity | Problem | Spec |
|---|---|---|---|
| `LC2001` | error | Unknown value, also a path `foo.bar` whose `foo` is known neither as a value nor as a library being checked or a primitive, a type where a value is expected, or an element parameter used as a value; fix: the nearest value in scope when one is uniquely near | 5.2 |
| `LC2002` | error | Unknown function; for a function of `core` written without the prefix, the fix qualifies it first, and when a function of the library named (or of the library checked) that can be named there is uniquely near, a fix names it | 4 |
| `LC2003` | error | Unknown type; fix: the nearest type that can be named there when one is uniquely near | 3 |
| `LC2004` | error | Unknown library in `use`. When it is a library named without the name of the one that holds it (`raw` in a file of `meas`), the fix writes its whole name, `meas.raw`, in the file; else the fix is the nearest name that a `use` can write there, when one is uniquely near | 4, 4.2 |
| `LC2005` | error | Library used without `use`, once per library in a file; the fix adds it. In a call any unknown prefix counts as a library, and elsewhere only a primitive or a library being checked | 4 |
| `LC2006` | error | Unknown field | 3.2 |
| `LC2007` | error | Unknown variant, also a pattern written without its type or with an unknown one | 3.2 |
| `LC2008` | error | Unknown unit, in a `string.format` template too, where a unit with an invisible character counts as unknown | 3.3 |
| `LC2009` | error | Unknown named argument, a name given to a variadic parameter, or to a value of a variant | 4, 5.4 |
| `LC2010` | error | Unknown panel element in `ui.get` or `ui.set`, or in the argument of an element parameter: a name that is no element of the panel and no element parameter of the function. For an element parameter, on the name written as the argument, after `stop:`, with `to` the input (`reads.stop`) | 10, 10.1, R-1 |
| `LC2011` | error | Unknown label in `after:` | R-15 |
| `LC2012` | error | Value defined twice in a body | 5.1 |
| `LC2013` | error | Function or type defined twice in a library, or a function and a type with the same name. A copy in a file of another name, when the name has its own file, has `LC2023` instead | 4, R-22 |
| `LC2014` | error | Value with the name of a library that its file imports, of a type of its library, of a live panel element or of an element parameter, an output included; function or type with the name of a library that any file of its library imports, on the declaration, with the `use` in `related` | R-1 |
| `LC2015` | error | Label used twice in a function | R-17 |
| `LC2016` | warning | Function that calls itself, directly or across files: a run stops at the limit of call depth (8.2). Only a call counts, not a function reference | 8.2 |
| `LC2017` | error | Type that contains itself. A cycle of types that passes through a `use` gives only `LC2021`, since its libraries are in a cycle too | 3.2 |
| `LC2018` | error | `next` for a name that is not a carry of the loop | R-6 |
| `LC2019` | error | Two parameters, outputs, fields or variants with the same name | 4, 3.2 |
| `LC2020` | warning | Library imported twice: `fmt` removes the line, unless it has a comment | 5.2 |
| `LC2021` | error | Libraries that use each other in a cycle | 4 |
| `LC2022` | error | Type with a name that the language gives to a type: a base type, `waveform`, `queue`, `ref`, `event`, `notifier`, `map`, `set`, `opaque` | 3.2 |
| `LC2023` | error | File whose name is not that of what it declares, case included (`gain.lcf` holding `fn scale`). The fixes rename the function or the type as the file, when the name of the file is a name, or the file as the declaration, each only when that name is free in the library, case aside: neither leads to `LC2013`, `LC2014`, `LC2022`, `LC2024` or `LC2025`. With neither, the fix says to give them a name of their own, or to delete a copy. A copy of a declaration in a file of another name has this code alone, not `LC2013`, and a call binds to the one in its own file | R-22 |
| `LC2024` | error | Two functions, or two types, of one library, or two folders side by side, whose names differ only by their case or their spelling (`Scale` and `scale`). Once, on the last one in the order of the paths, with the others in `related` | R-22 |
| `LC2025` | error | Function, type or folder with a name that Windows keeps for a device: `con`, `prn`, `aux`, `nul`, `com1` to `com9`, `lpt1` to `lpt9`, whatever their case and their extension: Git for Windows refuses such a file. Such a declaration has no `LC2023` | R-22 |
| `LC2026` | error | Name of `dependencies` that is also that of the project, or of a folder of it that is a library or holds some, or that two manifests give to two folders: one name is one library. On the name of the entry, with the first one in `related` | 4.3 |
| `LC2027` | error | Name of a function or of a type that is in the list `private` of its library, written in a file that is not directly in the folder of that library: a call, a reference, a type, a construction or a variant of a private type. Each time it is written, on the whole path (`meas.to_volts`, `meas.Mode.Fast`), with the name in the list of the manifest, quotes included, in `related`. Nothing more is said of the name: what it means is known. It has no `wires`, as `LC2002` has none: the name is at fault, not the terminal that it goes to. No fix yet: the one that makes the name public comes with the command `library.set_private` (commands.md 9.12) | 4.4 |
| `LC2028` | warning | Private type written in the signature of a public function, or in a public type, of its library. Once for each such type in a declaration, on the first place that names it, with nothing in `related` | 4.4 |
| `LC2029` | warning | `use` of a file of the folder given that takes a library shipped with LabCraft, one of a `--lib-path`, or `bytes`, `queue` or `notifier`, while a folder of the project bears that name and the project has a `name`: the folder is `meas.visa`. On the `use`, once per file and library. Nothing in a file directly in that folder, which cannot use its own library (`LC2021`). No fix: both readings can be meant | 4.2 |

### Calls: `LC21`

| Code | Severity | Problem | Spec |
|---|---|---|---|
| `LC2101` | error | Required input not wired: once per call, on the first one, and not when the arguments of the call have a mistake of their own, which may be the cause. A hole `?` too, once per hole. A hole is an argument: it takes its place, it is not a mistake of the call, and `core.add(?)` gives two, one for the hole and one for `b` | 4, 5.1 |
| `LC2102` | error | Too many arguments, or an input wired twice | 4 |
| `LC2103` | error | Number of targets different from the number of outputs. A loop, a `match` or a `handle` that gives nothing takes one `_`. For a function or a primitive, the message names the outputs, and with too few targets a fix writes the line with a `_` for each output that has none | 5.1, 6.1, 6.2 |
| `LC2104` | error | Positional argument after a named one, `after:` included | 4 |
| `LC2105` | error | Invalid `after:` (a literal or a hole, or two in a call), or a parameter named `after` | R-15 |
| `LC2106` | error | `string.format`: template not a literal, a field or a format not written as 5.4 says, a value without a name, or fields and arguments that differ (one diagnostic per node, with up to 5 names, and none when a field is malformed) | R-12 |
| `LC2107` | error | Variadic parameter misplaced, or more than one | R-11 |

### Types and units: `LC30`

| Code | Severity | Problem | Spec | |
|---|---|---|---|---|
| `LC3001` | error | Wrong type on an input, or what is not a unit, a category or an element on a parameter of that kind | 3, R-5 | S2 |
| `LC3002` | error | Incompatible dimensions in an operation | 3.3 | S2 |
| `LC3003` | error | Wrong type or dimension on a function output | 3.3 | S2 |
| `LC3004` | error | Implicit narrowing on an input, or two number types with no type that both widen to; the fix names the conversion when there is one; from a float to an integer, the one that rounds (`core.round_to_i32` for an `i32`) | 3.4 | S2 |
| `LC3005` | error | Unit argument of another dimension, or the unit of a `string.format` field that does not convert each number of its value | 3.3 | S2 |
| `LC3006` | error | Arms that disagree in number or type of values, or an arm without `yield` beside one that has it (6.1) | R-7 | S2 |
| `LC3007` | error | Carry whose type changes at `next`, or whose initial value does not fit the type on its line | 6.2 | S2 |
| `LC3008` | error | Function reference of the wrong signature, or a primitive that has no function type: one that takes a unit, a category or an element, `core.call`, `string.format`. When the input receives a function of its own library by its name, not an `extern` one, the fix says to give that function the signature expected and to bind each output | 4, R-2 | S2 |
| `LC3009` | error | Pattern that cannot apply: of the wrong type, such as a variant of another enumeration, that binds another number of values than its variant holds, or a range that holds no value | 6.1 | S2 |
| `LC3010` | error | `match` without a branch for every value: a variant, `true` or `false` missing, or no `_` on an integer or a string. It names at most five variants. Silent on a boolean or an enumeration when one of the patterns has a diagnostic of its own, a repeated pattern included, since what it was meant to cover is unknown | R-8 | |
| `LC3011` | error | Overlapping literal or range patterns, in one branch or in two: on the pattern that starts inside another, with that one in `related` | R-18 | |
| `LC3012` | error | `handle` without `_` | R-10 | |
| `LC3013` | error | Selector of the wrong type in a `match` or `handle`. With a selector of unknown type, its arms get no `LC3010`, `LC3011`, `LC4106`, nor `LC3022` on a variant; a repeated `_` and a `handle` without `_` are still reported | 6.1, 7.3 | |
| `LC3014` | error | `until` that is not a `bool` | 6.3 | |
| `LC3015` | error | Struct, `waveform` or variant construction: a field or a value missing, given twice, in excess or of the wrong type, a narrowing and a function of the wrong signature included; `{ }` on what is neither a struct nor a `waveform`; `samples` that is not an array. What is missing is one diagnostic per node, naming at most five fields, and none when a field is unknown or given twice, which may be the cause | 3.2, 5.1 | |
| `LC3016` | error | Unit not computable: `sqrt` of an odd exponent or of a scale that is no exact square, `pow` without a constant integer exponent, an exponent or a scale that goes out of bounds through a chain of `mul`, a conversion whose ratio of scales goes out of those bounds (`f64[GV^26]` to `f64[mV^26]`, 1e312), on a wire, a literal or the unit of `core.unitless` | 3.3 | |
| `LC3017` | error | Default value of the wrong type, for a parameter or a panel element, or the default of a parameter that is not a constant: a value of the diagram, a call of a function, `after:`, a type argument. Every mistake in what a default builds has this code, in place of `LC3015` or `LC3019`, but `LC3016` and `LC3018`, which keep theirs. A parameter of unknown type says nothing of its default. A signature that is faulty as a whole (a name defined twice, `LC2019`, `LC2105`, `LC2107`), or a generic function, says nothing of any default | 4, 10, R-21 | |
| `LC3018` | error | Literal that does not keep its value in its type: `300` for an `i8`, `16777217` for an `f32`, a bound of a range even when it is excluded (`0..256` on a `u8`), a literal too large for its type by its value in the unit it goes to (`1e39` for an `f32` or a `c64`, `1e36 V` for an `f32[mV]`), in a default value too | 3.4, 6.1 | |
| `LC3019` | error | Type variable of a generic primitive that cannot be determined, a generic primitive as a value where no function type is expected, a `[]` whose type nothing says (on the line of a named constant, nothing does), the wrong number of type arguments, a `waveform` that does not hold numbers (`waveform<string>`, `samples` of `[[f64]]`), or a `queue.new` without a type argument whose line gives it no type, on the call, as for `array.concat()` | 3.2, 3.5, 4, 8.3 | |
| `LC3020` | error | `for` clause over something other than an array, or a range with bounds that are not integers | 6.2 | |
| `LC3021` | error | Unit on a type that is not a number: `string[V]`, `duration[s]`, a declared type, even an alias of a number | 3.3 | |
| `LC3022` | error | The same pattern twice, in one branch or in two: `_`, a variant, or in a `handle` `ok`, a code or a category. On the second one, with the first in `related` | 6.1, 7.3 | |

### Dataflow and structures: `LC40`, `LC41`

| Code | Severity | Problem | Spec |
|---|---|---|---|
| `LC4001` | error | Cycle: a value can be fed back only through a carry. An order wire counts, and so does each name that a line reads, that of a unit, a category or a panel element too, when another line of its body defines it; a cycle that only such names close is said once the function has no other error. Once per cycle, on its first written line, naming at most five values; what only waits for a cycle has nothing more to say | 5.2 |
| `LC4002` | error | Function output not bound (on its declaration), or bound twice (on the second written line, once per output) | R-2 |
| `LC4003` | error | Carry with no `next` (on its declaration, its `node` the loop), or with two (on the second one). Not on a loop where a `next` names no carry, which has its `LC2018`, nor on a `for parallel`, which has its `LC4004` | R-6 |
| `LC4004` | error | `for parallel` with a carry, or with an `until`, once per loop: on its first carry, its `node` the loop, or else on the whole `until` line, whose node is that line | 6.2 |
| `LC4005` | error | External function without an `err` output (except an `extern rust` function with no output at all) | R-13, 4.1 |
| `LC4006` | error | Feature planned for a later milestone: generic function or type written by the user, `ref<T>`, `event`, `map`, `set`…; a `layout` item that starts with `stack`, `grid`, `tabs` or `group`, the containers of the panel (spec 11.5) | 9, 11.5 |
| `LC4007` | error | More than 1,000,000 values passed into the structures of a function, each counted once on its frame and once in each region, each arm of a `match`, a `handle` or an `events`. Once per function, on the structure that weighs the most in what was counted, with its weight | 6, scenario 4 |
| `LC4008` | error | More than 1,000,000 terminals in the calls of a function: an input per parameter of what each calls, a default included, an element parameter (spec 10.1) not, per value of a variadic parameter and per free terminal, and an output per output, a call written alone included. Once per function, on the call that has the most among those counted when the limit is passed, the first in the file of those that have as many. A call of a function whose signature has an error is not counted | 4, scenario 4 |
| `LC4009` | error | A second `events` in the body of one loop, its arms and the arms of its `match` and `handle` included but not the loops inside it, or in the body of a function outside its loops; or an `events` in the body of a `for parallel`. On the second, with the first in `related` | 6.5 |
| `LC4010` | error | A wait for another loop in an `atomic` function: `queue.enqueue`, `queue.dequeue`, `notifier.wait` or an `events`, in its body or in a function written in LabCraft that it calls, at any depth, whatever its timeout. Said on the `atomic` function, where it is fixed: once per wait of its body, on the call of the waiting primitive or on the `events`; once per call of its body to a function that reaches a wait, on that call, with the chain of calls in the message and in `related` a wait it reaches by the fewest calls. A run that never reaches the `atomic` function is not refused for it. A way through the body of a dependency is said only by a run (section 6.1: `check` does not read those bodies) | 8.1 |
| `LC4011` | error | An arm of `events` whose source is an indicator, an element with the name of an input or an output of the function, or a value that is not a `notifier<T>`; a source named by two arms of one `events`; a second `timeout` arm; an `events` with no arm. On the arm, or on the structure for the last | 6.5, R-23 |
| `LC4101` | warning | `err` output of a call wired nowhere: `_`, a name that nothing reads, or a call alone. An order wire is a wire. Not for `errors.clear`, whose output is always `none`, nor for `time.now`, `time.elapsed` and `console.write_line` when their `err` input is not given, since they only pass on the error they receive | 7.5 |
| `LC4102` | warning | Concurrent access to a resource: two function calls that receive it, with no dependency between them. Once per resource, on the second node, with the first in `related` | 8.1 |
| `LC4103` | warning | Panel element written by two unordered nodes, once per element | 8.1 |
| `LC4104` | warning | `for parallel` body that uses a resource from outside, or writes a panel element, once per loop | 8.1 |
| `LC4105` | warning | Two reads of the same `button`, not in different arms: only one sees a press. Also a `ui.get` of a button that an arm of `events` names, which would see a press twice (spec 6.5, 10); two arms in two `events` give none. Once per element | 10 |
| `LC4106` | warning | `_` that can catch nothing, on a boolean or an enumeration whose values all have their pattern; the fix removes it from a list, and only says to remove its arm when it stands alone, since that arm can decide the type of the others (R-7). Silent when one of the patterns has a diagnostic of its own, a repeated pattern included | R-8 |
| `LC4107` | warning | (#14) The carry trap: the value given to the `next` of a carry depends on that carry (`next c = core.add(c, 1)`; not the previous value of `next prev = x`), and the `until` of a `loop` or a `for` reads the carry by a path that shares no node with the path from that carry to that value and passes through no value given to a `next` of the loop. Once per carry, on the whole `until` line, whose node is that line, with no wires; the fix names the new value after the carry, `c1` for `c`, or the next number that no value of the function bears (`c2`), and reads it: it gives the lines rewritten from the program (`c1 = core.add(c, 1)`, `done = core.ge(c1, limit)`, `next c = c1`); a `next` that names a value already (`next c = d`) keeps that name; when the lines cannot be rewritten soundly (a structure on the way, a carry named like a unit), the fix only names the new value | 6.3 |
| `LC4108` | warning | A queue made by `queue.new` in a function, read there by a `queue.dequeue` with no `timeout:`, that no `queue.close` of that function receives, no call of a function written in LabCraft receives, and no `queue.enqueue` nor `notifier.send` sends as a value: the loop can wait for ever. Once per queue, on the first such `queue.dequeue` in the order of the text (the canonical order); the fixes add a `queue.close` after the producer, or a `timeout:` | 8.3 |

### Panel, layout, icon: `LC50`

| Code | Severity | Problem | Spec |
|---|---|---|---|
| `LC5001` | error | Panel element declared twice, or with the name of an element parameter of its function | 10, 10.1 |
| `LC5002` | error | `control` with the name of an output only, or `indicator` with the name of an input only | 10 |
| `LC5003` | warning | Panel kind that LabCraft does not know (section 10); the element works, drawn as a plain box with its name and its value, and its arguments other than `default:` are not judged | 10 |
| `LC5004` | warning | Layout entry that names nothing: a `node` entry on no node (an input, an output, a line such as `k = step.low`), a `frame … size` entry on no structure, the `size` of a `node` entry on no named constant that is a text or an array, a `wire` entry that starts at no value or label, ends at no node or output, names an input that the node does not have (a place past its inputs included), or starts with a terminal (`raw.session`). An `input` or `output` entry on no input or output of that kind; an `input` entry of a notch (`input total.k`) on no structure, or whose value does not exist; an `output` entry of a structure (`output scaled.latest`) on no structure, or on no output that its line names. An `element` entry on no element of the panel (spec 11.5). Every entry of an `extern` but an item kept for the containers (`LC4006`). `fmt` removes those that a single file can tell (spec 11) | 11 |
| `LC5005` | error | Coordinate that is not an integer literal in the range, written in decimal (`5.0`, `1e3`, `2000000`, `0x10`); the `size` of an `element` entry, and that of a `node` entry, that is not above zero | 11, 11.5, 3.4 |
| `LC5006` | warning | Layout entry that is ambiguous (a `node` or `frame … size` entry, or an open wire, on a name defined in several bodies, a `wire` entry that matches several wires: naming the input settles it), or a `wire` entry whose value and node exist with no wire between them. An `input` entry of a notch whose structure and value exist, when the value cannot enter: the frame around the structure does not see it, each body of the structure hides its name (a carry, an `in` clause), it depends on what the structure gives, by the notches of the entries before it too, or the name of the structure is that of nodes of several bodies. An `output` entry of a structure whose output has no height of its own (a carry, the error on the bottom line of a `match`, a `handle` or an `events`), or whose structure has the name of nodes of several bodies: on the whole entry, with no `node` and no `wires`, as for a notch | 11 |
| `LC5007` | error | Two layout entries for the same node, wire, terminal, notch, output of a structure, frame or panel element, `node x at (…)` and `node x view standard` included, and two open wires of one value with the same end | 11, 11.5 |
| `LC5008` | error | Invalid icon: a side of the grid that is not an integer from 8 to 256 written in decimal digits, `path` syntax, a radius or a size not above zero, `inf` or `nan`, a number not written in decimal (`0x10`, spec 3.4), an `accent` token that is not in the visual notation, section 8, or is `select.stroke` or `node.active`, more than 256 shapes, or more than 4,096 segments or 64 KiB of path in all. Its calls show the label instead (spec 11.1) | R-14 |
| `LC5009` | warning | Icon shape that leaves the grid: what it draws goes below 0, past the width of the grid across or past its height down, a text by its box in the font of the notation (11.1) | R-14 |
| `LC5010` | error | Panel element that does not say its type (not an input or an output, a kind that holds several types or, that the table of the kinds does not hold, no `default:`, passed to no element parameter) and that a `ui.get` reads, or that no `ui.set` writes, when the function has no other mistake, which may be a `ui.set` that nothing could bind. Not for an element of a kind that the table does not hold and that no `ui.get` reads, whose type may stay unknown; never on an `extern`, which has no diagram | 10 |
| `LC5011` | error | Panel kind that does not show the type of the input or the output of its name: a wire that it refuses is `LC3001`, a `default:` `LC3017` | 10 |
| `LC5012` | error | `default:` on an input or an output, whether or not its signature has a default, or given twice | 10 |
| `LC5013` | error | Panel element that receives wires or constants of different types, `f64[V]` and `f64[mV]` included. On the element, naming at most five values. Not when its name, its kind or its `default:` gives the type, where each one goes to that type as on a terminal | 10 |
| `LC5014` | warning | Line of a `terminals` section that cannot apply, whose terminal keeps its default place: it names no terminal of the signature (`input x` where `x` is no input), a place outside its side (0, or past the last of a side whose size the section gives), a place that another line took, the place of `after:` (`top 1`), or a variadic parameter on the top or bottom side | 11.2 |
| `LC5015` | error | `terminals` section that cannot be read as one: two sizes for one side, two `band`, `color`, `fill` or `stroke` lines, two lines for one terminal, or a size outside 1 to 64 (`top`) or 0 to 64 (`left`), drawn at the nearest bound | 11.2 |
| `LC5016` | error | `outline` section that cannot be read as one: two `path` items, two pieces for one side, a piece without a `path`, a `template` with another item, a template that is not `d` or `block`, a `round` outside 1 to 16, an integer outside 0 to 1,024, more than 64 corners in the body or 16 points in a piece. The block is drawn ordinary | 11.4 |
| `LC5017` | warning | Outline that breaks a guard at a size that the block takes, in its section or at a call: it crosses itself, the body or a piece; a corner outside the box `w` × `h`; a piece outside its bounds; a side with a piece and a terminal with no straight edge 4 on each side of it; a terminal that the outline does not meet within 4 of the box; an anchor that names no terminal it can. On the item, in the file of the function or in the manifest of the mask of its library, once whatever the number of calls and functions; the block is drawn ordinary at that size | 11.4 |
| `LC5018` | warning | Colour of a `terminals` section whose string is not `"#RRGGBB"` (`color`, `fill` or `stroke`): the line does not apply | 11.2 |
| `LC5019` | warning | Icon `width` outside 0.25 to 8: drawn at the nearest bound | 11.1 |
| `LC5020` | error | Panel element in a direction its kind does not take: a `control` that is a `led`, a `chart`, a `graph` or an `error`, an `indicator` that is a `button`. On the whole element, `control enabled: led` | 10 |
| `LC5021` | warning | Argument of a panel element that its kind does not take, or a value that it cannot show (`history: 0`, a `format:` that is no format of 5.4, holds a brace, or whose unit has another dimension), an argument without a name or `after:`, or one given twice, whose first counts: the element is drawn as if it were not written. On the whole argument, its name and its value: `history: 0` | 10 |
| `LC5022` | error | `mode:` that is not `latched`, `held` or `released`, given twice, or on a kind of the table other than `button`. On the whole argument, `mode: pressed`; fix: the nearest word, which replaces the value alone | 10 |
| `LC5023` | error | Parameter of kind element where it cannot be: in an `extern` function, or in a function referenced as a value (spec 4); or the argument of an element parameter that is not the name of an element: the name of a value, a literal, a field. A default or `...` on one does not parse (spec 14.2). In an `extern`, on the whole parameter, `stop: element bool`; on a function referenced as a value, on the reference, its element parameter in `related`; on an argument, on what is written after `stop:`, with `to` the input (`reads.stop`), and for a value its wire too: `value`, `from` | 10.1 |
| `LC5024` | error | Element passed to an element parameter whose type is not exactly the type of the parameter, units included, or whose type is not settled, or whose kind does not show that type. On the name written as the argument, after `trend:`, with `to` the input (`shown.trend`) and both types | 10.1 |
| `LC5025` | error | Wire left open in `layout` (`wire value -> ? … at (x, y)`): the value goes nowhere yet, so the function does not run until the wire is wired or removed. On the entry, naming the value, with its wire in `wires`: `value` and `from`, no `to`, and no `node`; no `from` either when several bodies bind the name, or when an `in` or a pattern binds it, whose terminal has no form (4.3). Beside `LC5006` when several bodies bind the name; not when the entry names no value (`LC5004`), which `fmt` removes | 11 |
| `LC5026` | warning | A value brought to a structure that nothing reads there (`input total.k at 48` in `layout`): the function runs, and computes the same without it. On the entry, naming the value, with its wire in `wires`: `value` and `to` (`total.k`), no `from`, and no `node`. Once for a notch, and not for one that only a notch inside reads: the warning is on that one. An error (`err`) brought so keeps its `LC4101` | 11 |

### `fmt`: `LC60`

| Code | Severity | Problem | Spec |
|---|---|---|---|
| `LC6001` | error | `fmt --check`: file not canonical | 5.2 |
| `LC6002` | warning | Body left in written order: a cycle, or a value or a label defined twice | 5.2 |
| `LC6003` | error | Canonical form could not be written: over `--max-file-size`, or the file system refused it, as for a read-only file. The file is unchanged | section 2 above |

### `diagram`: `LC70`

| Code | Severity | Problem | Spec |
|---|---|---|---|
| `LC7001` | error | `FUNCTION` is not a function of `FOLDER`; fix: the nearest names | section 7.6 |
| `LC7002` | error | The function is too large to draw: more nodes than `--max-diagram-nodes`, every level counted, structures included, or more than five times as many terminals, an unwired input included, missing or optional. Gives the counts | section 7.6 |
| `LC7003` | error | `FOLDER` holds no function to draw: only types, or a manifest alone | section 7.6 |
| `LC7004` | error | An SVG cannot be written, with the message of the system; the other functions are still written | section 7.6 |
| `LC7005` | warning | Two nodes that the `layout` section places, in one body, whose blocks overlap, the frame that a structure grows upward included. Both stay where the file puts them. Going from the left, then from the top, each node that overlaps one met before it gets one warning, at its entry, naming the nearest above it of those. Touching edges are not an overlap. Judged in the view drawn (the export of `diagram`, or the view of the viewer), whose sizes it uses; a node is compared with the 64 placed nodes nearest above it at most, so that thousands in one column stay linear | notation 2.1 |
| `LC7006` | warning | A node that the `layout` section does not place, whose block a node that it places covers, in one body, the frame that a structure grows upward included: a node of the error chain that goes right, out of the way of a placed node or after what feeds it, stops the narrowest channel before the next node of the chain that the section places, so that the chain never runs backward, and can stay under a placed node. Each such node gets one warning, at the entry of the placed node over it. Touching edges are not an overlap. Judged in the view drawn, as `LC7005`; a node is compared with the 64 nodes nearest above it at most | notation 2.1 |
| `LC7101` | warning | The trace file does not exist or cannot be read, or its first line does not read, a limit cuts it, or it names another schema or a later version: no values | section 7.4 |
| `LC7102` | warning | The trace is that of another function: no values | section 7.3 |
| `LC7103` | warning | Reading the trace stopped at a line that does not read or at a limit: the values up to there, as in a cut trace. Gives the line and the limit | section 7.4 |
| `LC7104` | warning | Events of the trace fit nothing in the drawing and are ignored. Gives how many, and the line of the first | section 7.4 |

## 6. `run`

Runs one function of a library, against the simulated instruments of `--sim`, or without it against real ones, in real
time only ([io.md](io.md) 3), and reports what it did. It is the command line of `run.start` ([commands.md](commands.md), section 6.4): the same parameters, the same
report (`labcraft-run/1`, commands.md, section 7) and the same trace (`labcraft-trace/1`, section 8).

```text
labcraft-cli run [--json] [--deny-warnings] [--lib-path DIR]... [--sim FILE]
                 [--args FILE] [--arg NAME=VALUE]... [--set ELEMENT=VALUE@TIME]... [--replay TRACE]
                 [--real-time] [--schedule-seed N] [--timeout DURATION]
                 [--max-iterations N] [--max-nodes N] [--max-call-depth N] [--max-memory BYTES]
                 [--max-made BYTES] [--max-real-time DURATION] [--trace FILE | --no-trace]
                 [--timings] [options] FOLDER FUNCTION
```

`FOLDER` is the root of the project, as for `check`, and `FUNCTION` is named from it: `check_voltage`,
`dmm_driver.measure`. `[options]` are those of section 1. Paths given to options are relative to the
current folder, as for `check`.

### 6.1 What it does

1. **Checks** `FOLDER`, as `check` would with the same options, and also the bodies of every function
   the run can reach, in every library: what the function calls, what those call, and the functions
   named as references (spec 4), including those of a dependency found by `--lib-path` or by `dependencies`, whose bodies
   `check` alone does not read (section 3). A run executes them, so they are judged first. An error in
   what the run can reach, its types included, or under `--deny-warnings` a warning in a file of `FOLDER`
   that the run can reach, refuses the run: status `refused`, exit 1, and nothing reaches an instrument
   (scenario 2). An error
   elsewhere in `FOLDER` does not refuse the run: it is counted in the summary of the report, as
   everything `check` found, and the exit code follows the run, not that error. A warning in a shipped
   library, or in a library of `--lib-path` or of `dependencies`, never refuses a run, as `check` reports none (section 3):
   the user cannot fix it there.
2. **Reads the arguments and the panel settings** against the signature and the panel of the
   function (6.3, 6.4), and the simulation file. This is done even when step 1 refuses, as long as the
   signature could be read, so that one report gives every problem. A problem is a diagnostic with a
   code (6.6), and the status is `refused`.
3. **Runs** the function, in deterministic mode unless `--real-time` is given (spec 8), and ends in one
   of the statuses of spec 8.2: `ok`, `error`, `aborted`, `fault`. While a run in real time goes, LabCraft asks the
   system not to go to sleep because it is idle, whoever started the run (the command line, an agent or the window). The
   screen may still turn off and lock, except on KDE, where the request keeps it on too. GNOME does not read the request:
   where it is set to suspend an idle computer, it does so during a run as well. Closing the lid or choosing `Sleep` still
   puts the computer to sleep, and so can Windows on battery. A system that refuses, or has no such service (Linux without
   `systemd-logind`), changes nothing for the run or its report.
4. **Reports**: the human-readable form (6.7), or `labcraft-run/1` with `--json`. The report is written
   once, at the end; nothing else goes to stdout. The run id of a command-line run is `r1`. The lines
   that the program writes with `console.write_line` go to stderr as they come, with `--json` too, and the report
   keeps them ([io.md](io.md) 5).

Exit codes (section 1): 0 `ok`; 1 `error` or `refused`; 2 wrong usage; 3 `aborted`; 4 `fault`.

**The diagnostics of a run** (`LC81`, the simulation file) join those of `check` in `check.diagnostics`
and count in `check.summary`. Each has a file: the file of the function for an input, an argument or an
element, located at its name in the signature or the panel (at the signature for an unknown input); the
simulation file for its own problems; `FOLDER` itself, with no position, for an unknown `FUNCTION`; the file of the
function, at its declaration, for an `extern` one.

### 6.2 Options

| Option | Meaning |
|---|---|
| `--sim FILE` | The simulation file of the bench: TOML, one table per library that simulates, by its name (`visa`, whose format is [libs/visa/simulation.md](../libs/visa/simulation.md); also `net` and `serial`). A library may have one of its sub-libraries read its table, whose key stays the name of the library: `visa.sim` reads the table `visa`. `run` reads the file, gives each library its table, and each library judges its part and reports its problems with its own codes (`visa:S001`…). A path is data: a file that does not exist or cannot be read gives `LC0001`, one over `--max-file-size` `LC0006`, one nested deeper than `--max-nesting` or than 80 levels `LC0007` (the reader of TOML goes no deeper; the levels are counted from the root of the file to its deepest value, where a table header of n segments is n levels, a key of n segments n - 1, and an array or an inline table one), one that is not TOML `LC8109`, a key at its top level that no library claims `LC8110`, each with `refused`, not exit 2. A path that starts with `<labcraft>/` names a simulation file shipped with LabCraft, as for `run.start` (commands.md 2): `--sim "<labcraft>/visa/sim/dmm-230V.toml"`. Without it, no `SIM::` resource exists, and `visa.open` of one returns an error. `net` and `serial` simulate too, and the file is the whole bench: a real name it does not describe is not found; without `--sim`, a real name reaches the hardware, in real time only ([io.md](io.md) 3). A run started from the command line has the right to every endpoint and every file (io.md 4) |
| `--args FILE` | The values of inputs, as one JSON object, the `args` of MCP (6.3). A path is data, as for `--sim`; the file is bounded by `--max-file-size` |
| `--arg NAME=VALUE` | The value of an input of the function (6.3), which replaces the one of `--args` for that input. An input with a default may be left out |
| `--set ELEMENT=VALUE@TIME` | Sets a panel element of the function at a time of the run (6.4) |
| `--replay TRACE` | Takes the settings of a trace of an earlier run of the same function, each at its time, as `--set` would (6.4) |
| `--real-time` | Real time instead of deterministic mode. In real time, iterations, nodes and the bytes made are not limited unless a `--max-` option is given (spec 8.2) |
| `--schedule-seed N` | Deterministic mode only. The order among the nodes ready at the same time is drawn from `N` (an integer from 0 to 2^64−1) instead of the canonical order of spec 8 (scenario 3, point 1). The noise of simulated instruments does not depend on it: it belongs to each simulated quantity (spec 8) |
| `--timeout DURATION` | Aborts the run after `DURATION` on its clock: simulated in deterministic mode, real otherwise (spec 8.2, `abort.by` = `timeout`). A finite duration above 0, as for `--max-real-time` |
| `--max-iterations N` | Iterations of each `loop`, counted again each time the loop starts. Default 10,000 in deterministic mode, none in real time (scenario 4). A `for` ends with its array and does not count here, only in `--max-nodes`. Reached: fault `LC8001` |
| `--max-nodes N` | Nodes run in all, a skipped node (spec 7.2) and the node of a call included. A node counts when it starts, or when it is skipped: N nodes run, and the fault is on the next one. Default 1,000,000 in deterministic mode, none in real time. Reached: fault `LC8002` |
| `--max-call-depth N` | Depth of calls, always limited. The top-level function is depth 1, and each call of a function written in LabCraft adds one; a primitive or an `extern` function adds none. N allows N: the fault is at the node of the call that would go deeper, before the function it calls starts. Default 1,024, at most 4,096: a stack is sized from it. Reached: fault `LC8003` |
| `--max-memory BYTES` | The logical size of the values the run holds at once, default 1 GiB, at least 1 MiB. Reached: fault `LC8005`, at the node that would pass it, or at no node for a setting of `--set` that would pass it; a setting of `run.set_element` that would is refused instead, and the run goes on (commands.md 6.4) |
| `--max-made BYTES` | The bytes of logical size of the values that the nodes make, in all: an output of a node that nothing held, a copy or a new text or array, but not one that the node changed in place or passed through, a part read out of a value (a field, `array.get`), nor a value without parts. A part of a value is an element of an array, a field of a struct or a value of a variant; only a text, `bytes`, an `error` other than `none`, an array, a struct or a variant is counted as made, never a number, a `bool`, a `duration`, a `timestamp`, a function reference or an opaque value. A new value counts its parts that nothing else holds; a part that another value holds counts only its place, 16 bytes, so that a struct built again to change one field does not count the array it shares. Whether a change copies depends on which read of a value comes last (D-11), so with `--schedule-seed` the node where the limit is reached can change; for one seed it is always the same. Default 1 GiB in deterministic mode, none in real time; `none` removes it (about 1 s of copies of a large array on a runner of CI, where 2 GiB took up to 2.09 s). Reached: fault `LC8009`, at the node whose outputs pass it |
| `--max-real-time DURATION` | Deterministic mode only: the real time the run may take, less the time a run of an agent waits for the question of the window ([io.md](io.md) 4), default 10 min, since `--timeout` there counts simulated time, which a long computation does not advance. Reached: fault `LC8006`, at the node that was running. The only limit whose outcome depends on the speed of the machine, and the fault says so. With `--real-time`, `--timeout` counts real time already |
| `--trace FILE` | Writes the trace to `FILE` instead of `.labcraft/runs/` (commands.md, section 8). A `FILE` that ends in `.lcf`, `.lct`, `.toml` or `.json`, in any case (`main.LCF`), or that exists and does not start with the first line of a trace, is wrong usage, so that a typo cannot replace a program or a file of arguments |
| `--no-trace` | Writes no trace |
| `--timings` | Measures where the real time of the run went, by function and by node, and gives it after the report (section 6.7) and in its field `timings` ([commands.md](commands.md), section 7). A run works on one node at a time, on its own thread, so each moment of that thread goes to one node. Without it, nothing is measured |

The `N` of the `--max-` options is an integer from 1 to 2^63−1, and `none` removes the default of
`--max-iterations` and `--max-nodes`; `--schedule-seed` has its own range, above.

**The logical size of a value** is counted the same on every platform, whatever the memory of the
process: 16 bytes for each value, and inside it for each element of an array, each field of a struct and
each value of a variant, so that an empty string or an empty array still costs something; plus the bytes
of each number by its type (1 for a `bool`, 4 for an `f32`, 8 for an `f64`, an `i64` or a `duration`,
twice that for a complex number, 16 for a `timestamp`, 8 for a function reference, an opaque value, a queue or a notifier, 4 for which variant a variant is), and the
bytes of a `string` in UTF-8 and of `bytes`. An `error` counts its fields as a struct does. So `array.repeat("", 2147483647)` counts 32 GiB,
and the limit stops it. A value counts once while some wire holds it, however many share it (D-11), and a
value given to a panel element by `--set` or `run.set_element` counts until the run ends, since `panel` of the
report keeps it. A value counts too while a queue or a notifier holds it, and an event while the queue of an `events` keeps it (spec 8.3, 6.5). Each
region that runs (the body of a call, of an iteration, of an arm), each of its nodes, from when the region starts to
when it ends, and each frame of a call, counts 256 bytes, so that a `for parallel` over
millions of elements reaches the limit as a fault rather than the memory of the process.

**The clock of a run** counts whole nanoseconds from 0, and ends at 2^62 ns, about 146 years: a wait or
a timeout that would take it further ends the run with the fault `LC8007`, in deterministic mode and in real
time, rather than wrapping around. The fault comes when the wait starts, at its node, and the clock stays where it was;
a `--timeout` of the run past that end is the fault at the start, at no node.

**At one time on the clock**, a run does in this order: the `--set` settings of that time, then the
timeout if it is reached, which aborts before the nodes ready at that time run, then those nodes, which
can each end the run with a fault. So a timeout and a setting at the same time are exact (scenario 3,
point 5).

**Durations** on the command line are written as the language writes them, and the space before the unit
may be left out, since a shell splits on it: `--timeout 30s`, `--timeout "30 s"`, `@500ms`. A number with
no unit (`--timeout 30`) is wrong usage, and the message gives the form to write: seconds are not assumed.
A duration that is not finite, or below 0 (`@-1s`, `inf s`), is wrong usage.

**What is wrong usage** (exit 2, nothing run, nothing written) is what can be seen without reading the
program: an unknown option, a missing `FOLDER` or `FUNCTION` or one more positional argument, a
`FUNCTION` that is not names joined by `.`, an input or an element that is not a name (spec 14.1: a
reserved word such as `next` is none), an `--arg` with no `=`, the
same input given twice by `--arg`, an option that takes one value given twice, `--max-real-time` with `--real-time`, a `--set` with no `@TIME` or a time as
above, a `--schedule-seed` with `--real-time`, a number out of the range of its option, `--trace` with
`--no-trace`. What needs the program to be judged (an unknown function or input, a value that does not
convert) is a diagnostic, and the status `refused`: a value is data, as a path is (section 1).

**Ctrl-C before the run starts**, during the check, ends with the status `aborted`, at 0 ms, nothing run; but a
check that refuses the run still gives `refused`, exit 1, whose diagnostics say what to fix: nothing ran either way.

`run` is a command of the native tool: its limits are those of the native process. Running a program in the web page,
on the simulated instruments (D-22), is planned (#599).

### 6.3 Arguments

A `VALUE` takes the form that a value has in JSON (commands.md, section 5), read against the type of its
input, with two more freedoms: what JSON writes as a string may be written without its quotes, and the
space before a unit may be left out.

**`--args FILE`** holds a JSON object whose keys are input names and whose values take the JSON form
exactly, as the `args` of `run.start` do: `{"resource": "SIM::DMM0", "limits": {"low": "220 V", "high":
"240 V"}}`. No shell quoting is involved, so this is the form for structs and arrays in a script or on
Windows. An `--arg` replaces the value of the file for its input. A diagnostic about a value of the file is
located in the file, at its key; a file that is not a JSON object, or gives a key twice, gets `LC8104`, and then no
input is said to have no argument (`LC8103`), since the file may have given it. The keys that name no input are listed up
to `--max-report`, and counted after it.

| Input | Example |
|---|---|
| `string` | `--arg resource=SIM::DMM0`: the text after `=`, as it is, always; never read as JSON |
| a number with a unit | `--arg low="220 V"`, `--arg low=220V`, `--arg low=0.22kV` |
| a `duration` | `--arg settle=100ms`, `--arg settle="0.1 s"`; a number alone is refused, as for a unit |
| a number without a unit, `bool` | `--arg n=10`, `--arg gain=0.5`, `--arg verbose=true` |
| an enumeration | `--arg mode=Fast` or `--arg mode=Mode.Fast`; a variant with values in JSON: `--arg r='{"Reading.Value": ["230 V"]}'` |
| an array, a struct | JSON: `--arg limits='{"low": "220 V", "high": "240 V"}'`, `--arg points='["1 V", "2 V"]'`, `--arg xs='[1, 2]'` |
| `error` | `none` (or `null`) only: a run cannot be started with an error on its input |

A value is converted **as a literal of the language is** (spec 3.4, literals): it takes the number type of
its input, so `0.5` reaches an `f32` and `10` a `u8`, and `[1, 2]` an `[f64]`; a unit converts as a wire
does, so `0.22kV` reaches an `f64[V]` as 220 V. A number with no unit is refused for a type with a unit or
a `duration`, since the unit is what the run cannot guess. An integer type takes an integer written
without `.` or exponent (`10`, not `10.0` or `1e1`), and an `i64` or a `u64` beyond ±(2^53−1) as a string
of digits, as section 5 of commands.md writes it; `10.0` for an `i32` gets `LC8104`. Only a whole value may
leave out its quotes: inside JSON (`'[a, b]'`), a string is quoted. A JSON value nests at most `--max-nesting` levels, like a
file.

An input whose type holds an opaque type (`net.connection`; `visa.Session`, an enum that holds one; a struct with a session in it) or a function
reference cannot be given: a function that takes one is called by another function, which the run
starts. It gets `LC8107` whether it has a default or not.

**Quoting.** The examples are written for a POSIX shell and PowerShell 7. Windows PowerShell 5.1 drops the
double quotes inside an argument, so `'{"low": "220 V"}'` arrives as several broken arguments. `--args FILE`
works in every shell; writing the inner quotes as `\"` works in PowerShell 5.1 only, and breaks in
PowerShell 7, so a script that must run in both uses `--args`. PowerShell 5.1 writes UTF-16 with `>`, which is not the
UTF-8 that `--args` reads: write the file with `Set-Content -Encoding UTF8` (its byte order mark is skipped).

### 6.4 Panel elements: `--set` (Q-20)

`--set ELEMENT=VALUE@TIME` changes a panel element of the function at `TIME` on the clock of the run,
counted from its start: simulated in deterministic mode, so that a run replays exactly (scenario 3,
point 4), real otherwise. The time is after the last `@`, so a value may hold one (`--set
note=a@b@0s`); `@0s` sets it before the first node runs.

- **Which elements.** Any element of the panel of the function that is run (spec 10) and that is not an
  input or an output of it, and its element parameters, which are elements of its own when it is run
  directly, and are set (spec 10.1, #612): panel elements belong to their call (spec 8.2), and a subfunction's are out of reach. An element with the name of an input is set with `--arg`, since it is read once, at the
  start; one with the name of an output is written by the function. An `indicator` is written by the
  function as well, and an operator cannot write one (it takes no gesture): `--set`, `set` and `run.set_element`
  refuse it, a `control` is set (#612). An element whose type `check` could
  not settle cannot be set. Each of these gets `LC8108`.
- **What a setting does**, as a user's action on the panel would: a `switch` keeps the value until
  something changes it again; a `button` set to `true` is pressed, and set to `false` released, what it then reads
  following its mode (spec 10): `--set stop=true@1s --set stop=false@3s` holds a `held` button down for 2 s, and a
  `released` button counts the press at 3 s. A `latched` button, the default, has nothing to release: its press stays
  true until its first read, and `false` gets `LC8108`. Any other element holds the value
  until the diagram or another setting changes it. The value converts as an argument does (6.3), to the
  type of the element. Each setting is also an event for each `events` structure that names the element
  (spec 6.5): this is how a test drives a loop that waits for the operator, on the simulated clock.
- **When it is seen.** Before the nodes ready at that time run, so the reads made at `TIME` see it
  (spec 8, and 6.2 above). Two settings at the same time apply in the order given. A setting after the
  end of the run never applies, and the report says so.
- **In the report**, `panel` lists each setting with its time, its value, how it came (`set` or
  `run.set_element`) and whether it applied (commands.md, section 7).

**`--replay TRACE`** (#520) takes the settings of a trace
(`labcraft-trace/1`, commands.md 8) of an earlier run of the same function, in real time or not: each `set` event of
the top-level call that came from outside (`by` `set` or `run.set_element`; the window sets an element by
`run.set_element`), with its value and its time, rounded to the nanosecond, as a `--set` of that time. With the
simulation file of that run, a run in deterministic mode then gets the events that the operator made, in their order:
the trace of a run on a bench replays on the simulation. A trace of another function, one that does not read as a
trace, one whose files changed since (their SHA-256 in its first line), or one that is cut gets `LC8114`. The files
are compared by their contents, not by their names: each SHA-256 of its first line is that of a file the run reads, and
each file the run reads has its SHA-256 there, as many times, so that a trace of the window, whose files are named
from the root of the project, replays from the command line, which names them from the current folder. The `set` events written by the program (`by` `ui.set`) are not settings, and are left out. The
values of the settings together hold at most `--max-file-size` bytes, as the text of a file, since they are held before
the run starts; past it, `LC8114`. A trace that is not there, or whose bytes cannot be read, gets `LC0001`, as for `--sim`. Only the
settings are replayed: the inputs are given again, with `--args` or `--arg`. `--set` given with it applies after the
settings of the trace of the same time. A setting of the trace that the function refuses (`LC8108`, or the code of a
value that does not convert) is said at the trace. In `panel` of the report, a setting of the trace is a setting of
this run, `by` `set`.

MCP takes the same settings in `run.start`, as `set: [{ "element": "stop_switch", "value": true,
"at": "5 s" }]`, and in real time also sets an element while the run goes, with `run.set_element`
(commands.md, section 6.4). The command line has no way to set an element live: a human at a
terminal stops a run with Ctrl-C.

### 6.5 Stopping

- **Ctrl-C** aborts the run (spec 8.2, `abort.by` = `interrupt`): no node starts any more, waits end,
  native calls end or reach their timeout within the grace period (5 s), then the
  resources are released and the report is written, with exit 3. A second Ctrl-C ends the grace period
  at once: the calls still going are abandoned and their resources reported as leaked. The report is
  still written.
- **`--timeout`** aborts the same way, `abort.by` = `timeout`.
- **A limit** (`--max-…`) ends the run with a fault (exit 4), at the node and the iteration where it was
  reached.

### 6.6 Codes of `run`

This table is the reference of these codes, which stay out of the tables of section 5 and of the enumeration `Code`:
they are said by a run, not by `check`; a test of `engine` checks that each code a
run gives for its arguments, settings and simulation file is a row here. The
family `LC80` is for faults, `LC81` for arguments, panel settings and the simulation file as a whole. What a
library finds in its own part of the simulation file has a code of that library, not of the tool: a library
ships its own format, and the tool does not read it.

| Code | Severity | When |
|---|---|---|
| `LC8001` | error | Fault: the iteration limit of a `loop` is reached. Gives the loop and the iteration, which the message counts from 1 and the report from 0 |
| `LC8002` | error | Fault: the limit of nodes run is reached |
| `LC8003` | error | Fault: the call depth limit is reached. Gives the chain of calls, shortened |
| `LC8004` | error | Fault: a bug of the runtime, caught. Gives where |
| `LC8005` | error | Fault: the memory limit of the run is reached, at the node that would pass it |
| `LC8006` | error | Fault: the real-time limit of a deterministic run is reached; the message says that this limit depends on the machine |
| `LC8007` | error | Fault: the clock of the run would pass 2^62 ns, about 146 years: a wait or a timeout that long, or one that is not finite |
| `LC8008` | error | Fault: a value that its operation cannot take, where no `err` can say it (spec 8.2, Q-25): a number that its type cannot hold (an integer that overflows, `core.to_i32` or `core.round_to_i32` of `nan` or beyond the `i32`, a `duration` that is not finite or does not fit), a division by 0 of `core.quotient` or `core.remainder`, a negative count of `core.shl` or `core.shr`, or the empty separator of `string.split`, or a call of the default of a function type that has no output of type `error` to say that it designates no function (spec 7.2). Gives the node and the values |
| `LC8009` | error | Fault: the bytes of the values the nodes made, in all, pass `--max-made`. Gives the node, and the bytes made |
| `LC8010` | error | Fault: a deadlock in deterministic mode (spec 8.3). No task is ready or asleep, no setting is still to come, and tasks wait on a queue, a notifier, an `events` or a lock. At the first wait in the global order; `waits` of the report names each loop that waits, and the message the first 16 and how many others, its function and its node, and what it waits for: the queue (empty or full), the notifier, the sources of the `events`, the lock. A deadlock of locks alone stays `LC8004` |
| `LC8101` | error | `FUNCTION` is not a function of the library; fix: the nearest names |
| `LC8102` | error | An `--arg`, a key of `--args` or of `args` names no input of the function; fix: the nearest names |
| `LC8103` | error | An input with no default has no `--arg`; an element parameter (spec 10.1) is not such an input: `--set` sets it, and without it it has the default value of its type |
| `LC8104` | error | A value does not read as its type (for a number with a unit or a `duration`, a JSON value that is neither a number nor a string: `true`, `null`), or as JSON where JSON is needed, or nests too deep; an `--args` file that is not a JSON object, or that gives a key twice |
| `LC8105` | error | A value has no unit (a JSON number, or a text without one), or a unit of another dimension, for a type with a unit or a `duration` |
| `LC8106` | error | A value is out of the range of its type (`300` for a `u8`, `1e999`), or an integer is not exact |
| `LC8107` | error | An input whose type holds an opaque type, a function reference, or a queue or a notifier, which an argument cannot give; it replaces `LC8103` for such an input |
| `LC8108` | error | A `--set` names no panel element of the function, an element that is an input, an output or an `indicator` (written by the function), or one whose type is not settled, or sets a `latched` `button` to `false` |
| `LC8109` | error | The simulation file does not read as TOML (syntax, encoding, a key given twice, an integer that does not fit in 64 bits) |
| `LC8110` | error | A key at the top level of the simulation file names no library that simulates; fix: the nearest name |
| `LC8111` | error | The functions the run reaches hold more than 2,000,000 terminals of calls in all, or 2,000,000 values passed into structures: each function is bounded by `LC4008` and `LC4007`, and the run as a whole by this, before anything is built for it. At the function given |
| `LC8112` | error | An endpoint of [io.md](io.md) 2 described by two libraries of the simulation file, such as a `serial.device` on `serial:COM3` and a `visa` instrument `ASRL3::INSTR`: the real port opens once, the simulator would give two devices (io.md 6). At the value of the `endpoint` or `resource` of the second, in the order of the file. Only the sections that a library judges without error take part: a section refused gives no endpoint, so `LC8112` shows once its diagnostics are fixed |
| `LC8113` | error | `FUNCTION` is a function of the library declared `extern` (spec 4.1), at which a run does not start: only a function written in LabCraft does. At its declaration; nothing is reached |
| `LC8114` | error | The trace of `--replay` or of `replay` cannot be replayed: it does not read as `labcraft-trace/1`, its function is not `FUNCTION`, the files it names and those the run reads do not hold the same contents (their SHA-256: a file changed since, or read by one run only), its settings hold more than `--max-file-size` bytes, or it is cut: an event `truncated`, no `end`, a line that does not read or passes a bound of reading, or a `set` whose value is cut (`$cut`, or `$len` and `$head`: commands.md 5), since a part of the input would be replayed as the whole. At the trace, with the first file that differs |

A value that its operation cannot take, a number that its type cannot hold first, is `LC8008` (spec 8.2, Q-25).

### 6.7 Human-readable form

Without `--json`, the outputs one per line, then what a reader checks first: the resources, the error, the
trace. Values are written as the language writes constants, cut as commands.md, section 5 cuts them, and
with the escapes of section 4.1, so that the answer of an instrument cannot drive a terminal.

```text
check_voltage: ok, 0 ms simulated, 2 ms real
  verdict = Verdict.Pass
  voltage = 230.071217 V
  err     = none
resources: 1 opened, 0 open
trace: .labcraft/runs/check_voltage.trace.jsonl, 41 events
```

The diagnostics of the report come first, in the form of section 4.1, whatever the status: those of what the run
reaches, and the errors found elsewhere in the folder. A `refused` run then ends with `check_voltage: refused`. An
`error` gives the error with its category, its message and where it came from (spec 7.1); a `fault`,
the first line of a diagnostic (`file:line:column: error[LC8001]: fault: …`); an `aborted` run, how and
when it was aborted, where each loop was, and the warning that the instruments are in an unknown state.
After the outputs, each error that the run lost (`lost_errors`, [commands.md](commands.md), section 7) is a line, at the
node whose `err` output is wired nowhere, whatever the status, which it does not change, nor the exit code:

```text
main: ok, 0 ms simulated, 4 ms real
  text = ""
main.lcf:6:5: warning: `text` lost an error: file.not_found: `missing.txt`: No such file or directory (os error 2)
resources: 0 opened, 0 open
```

A node that lost the same error several times, in a loop, has one line with the count (`lost 100 errors`), and an error made at
another node says where it came from, as the error of a run does. A node with no name is said by the function that it calls
(`` `file.read_text` lost an error ``).

With `--timings`, where the real time of the run went comes last, whatever the status, up to the end of the run:

```text
timings: 1832 ms real, 124613 nodes run
  function    calls      total        own
  fit.line      200  1702.4 ms  1688.1 ms
  sweep           1  1798.6 ms    96.2 ms
  fit.weight  40000    14.3 ms    14.3 ms
  node                               runs      total        own
  fit.lcf:12:5  s in fit.line       40000  1391.0 ms  1391.0 ms
  fit.lcf:9:5   sorted in fit.line    200   240.6 ms   240.6 ms
  main.lcf:7:5  @3 in sweep             1  1789.7 ms    38.5 ms
  and 31 other nodes: 128.5 ms own
```

`own` is the work on the node itself, without the nodes inside it (a loop, an arm) and without the function it calls; that of a function
is that of its nodes. Nodes that run side by side each have only their own part, so the `own` times never add up to more than the run.
`total` is `own`, and that of all it holds or calls, what calls itself counted once. In real time a column `waited` follows: from when a
node starts to wait (`time.wait`, an instrument, a queue, a lock) until it goes on. It is in neither of the two others, and since waits
overlap it can add up to more than the run; that of a function is that of its nodes. In deterministic mode a `time.wait` takes no real time,
and a file is read on the thread of the run, so that it is `own`. Both lists have the largest `own` first, at most 10 functions and 20
nodes *(proposed)*, then one line for the others. A node skipped on an error (spec 7.2) is not in `runs`.

While a run goes on, a terminal on stderr shows the clock and where each loop is, once a second; never
with `--json` or when stderr is not a terminal.

## 7. `diagram`

Draws the functions of a library as SVG, following the [visual notation](visual-notation.md): the
drawing of the viewer's canvas, which paints only the shapes that the `diagram` crate computes, for tests
and for agents (scenario 6 of [acceptance-m0.md](acceptance-m0.md)). Through MCP, the command `diagram.svg` of the
catalog returns the same SVG (D-18, [commands.md](commands.md), 6.5), in the field `image` of each entry of its
report, with the options below as its parameters.

```text
labcraft-cli diagram --svg --out DIR [--json] [--lib-path DIR]... [--theme light|dark]
                     [--one-ink] [--arms all|tabs] [--trace FILE] [--max-diagram-nodes N]
                     [--max-trace-size BYTES] [options] FOLDER [FUNCTION]...
```

`FOLDER` is the root of the project, as for `check` and `run`. Without `FUNCTION`, every function of
`FOLDER` and of its sub-libraries is drawn, not those of a dependency or of a shipped library. A
`FUNCTION` is named from the root, as for `run` (`check_voltage`, `dmm_driver.measure`), by the path of its file:
a folder whose name is not one of the language still names one (`my-lib/f.lcf` is `my-lib.f`), and two files that
give one name (`a.b.lcf`, `a/b.lcf`) are both drawn, each at its path. A function given twice is drawn once.
`[options]` are those of section 1.

```sh
labcraft-cli diagram --svg --out diagrams .
labcraft-cli diagram --svg --out diagrams --trace .labcraft/runs/check_voltage.trace.jsonl . check_voltage
```

### 7.1 What it does

1. **Checks** `FOLDER`, as `check` would with the same options: the drawing needs what `check` finds,
   the types of the wires, the badges and the marks of the notation.
2. **Draws** each function, as the viewer draws it:
   - each node in the view that its file gives it: compact, unless the `layout` section writes `view
     standard` for it (notation, section 3; spec 11). There is no option for all the nodes at once:
     the view belongs to each node;
   - as every exported image: `match`, `handle` and `events` unfolded (notation 5.2), or in tabs with `--arms tabs`
     (7.2), a construction as its block (notation 3.1), and the rest of the view state at its default (notation 2.1);
   - at 100%, at which everything is shown (notation 7).

   A function is **drawable** when its file parses, no two of its names conflict and it has no cycle (scenario 6,
   point 3): in codes, when its file has no error of the families `LC00`, `LC01` and `LC10`, no error from `LC2012` to
   `LC2025`, and no `LC4001`. A name private to another library (`LC2027`) is drawn as what it names (notation 3.4). A name that is
   not known (`LC2001` to `LC2011`) is drawn as the text writes it (notation 3.4), and so is one that `check` does not report, because its cause has a diagnostic of its own in another file (a
   file of the library that does not read). A type error or another
   error of `check` is drawn with the marks of the notation (7.2). A
   function that is not drawable, or that is too large to draw (`LC7002`), gets an SVG that shows its
   diagnostics in place of the drawing (7.2), so that the SVG of a function never shows a drawing that
   its file no longer gives. A file that does not parse is known by its path. An unknown `FUNCTION`
   (`LC7001`) gets no SVG, and the SVG of a function that no longer exists stays: `diagram` removes
   nothing.
3. **Puts the values of a run** on the wires with `--trace` (7.3).
4. **Writes** an SVG for each function at the path of its file under `DIR`, with `.svg` for `.lcf`
   (`DIR/check_voltage.svg`, `DIR/dmm_driver/measure.svg`), so that two functions never share one, then
   the report (7.5). `DIR` and the folders under it are created when they do not exist. On a file
   system that ignores case, a path that differs from one before it, in code point order, only in case
   gets `LC7004`. Each SVG is
   written to a temporary file of `DIR`, then renamed over the old one, so that a reader never sees
   half an image. Nothing else in `DIR` is written or removed. `DIR` may be inside `FOLDER`: no walk
   reads an `.svg`, but its folders count toward the bounds of a walk (section 1).

Exit codes (section 1): 0 when every function is drawn; 1 when one is not (not drawable, `LC7002`), when
a `FUNCTION` is unknown (`LC7001`), when there is nothing to draw (`LC0002`, `LC7003`), or when an SVG
could not be written (`LC7004`), or when an error is in no file of a function drawn (in a file of types, about a
folder, such as files that a walk leaves out, `LC0010`, or in a dependency); 2 wrong usage. An error that `check`
finds in a function that is still drawn does not change the exit code, and neither does a problem of the trace
(7.4): they are marked on the drawing and listed in the report.

**The diagnostics of `diagram`** (`LC70`, `LC71`) join those of `check` in `check.diagnostics` and count in
`check.summary`, as those of a run do (6.1). One about a function is located in its file, with no
position; one about the trace in the trace file, at its line; one about an unknown `FUNCTION` at
`FOLDER`, with no position.

**What is wrong usage** (exit 2, nothing drawn, nothing written): no `--svg` or no `--out`, an unknown
option, a missing `FOLDER`, a `FUNCTION` with an empty name between its dots (`a..b`, `.a`), `--trace` without exactly one
`FUNCTION`, a `--theme` other than `light` or `dark`, an `--arms` other than `all` or `tabs`, an option that takes one value given twice, a
number out of the range of its option. A `DIR` that exists and is not a folder, or a `--trace` file that
does not exist or cannot be read, is data: `LC7004` for each function, `LC7101` for the trace.

### 7.2 The SVG

- **The drawing of the notation**, with its font named and not embedded (notation 2.3), and its colors as
  CSS variables named after the tokens, light and dark under `prefers-color-scheme` (notation 8).
  `--theme light` or `--theme dark` writes one theme only, without the media query. The `viewBox` holds
  the frame of the function, what stands outside of it (its squares and the defaults of its inputs, notation 2) and 16 units
  around them, and above the frame the banner of a trace,
  when there is one, which makes the image taller (notation 6.1), and one unit is one pixel at 100%.
- **The colours of the types.** Each data wire, its terminals and its name have the colour of its type (notation 4.3), as
  in the window with its settings by default. `--one-ink` draws them all in one neutral ink, for a page printed in black
  and white. The settings of the user are not read, so that the same command gives the same picture on every computer.
- **The arms.** `--arms all`, the default, draws every arm of a `match`, a `handle` and an `events`, one above the other.
  With `--arms tabs`, each of them is in tabs, as in the window (notation 5.2), with one arm: the one that the run of
  `--trace` took (notation 6.1), else the first of the text. The titles of the others stay on their tabs, and nothing
  else of them is in the SVG: no node, no value, no mark of an error, which the report lists all the same.
- **What each shape is**, for an agent and for the tests, in attributes that name the program as the
  reports do (sections 4.2 and 4.3), and only in their forms: an attribute is absent where the reports
  have no form for it.
  - the root carries `data-schema="labcraft-diagram/1"` and `data-function` (`check_voltage`), and
    `data-drawn="false"` when the function is not drawn;
  - each node, a structure included, is a `<g data-node="dmm2">`, named as the terminals of section 4.3
    name a node (the name of its line, `#close`, `@12`), and its `<title>` holds the full name of what it
    calls (`visa.open`), as its tooltip does (notation 3.2);
  - each wire is a `<g>` with the fields of a wire of a diagnostic (4.2): `data-wire`, the name of its
    value; `data-from`, the terminal it leaves; `data-to`, the terminals it reaches, separated by
    spaces, those that have a form; `data-conversion`, when one of its pills shows a conversion in part (`→`, `→V`,
    notation 4.2), each conversion whole, in the order of its readers, separated by `, ` (`data-conversion="f32→f64"`).
    In `check_voltage`, `<g data-wire="e2" data-from="dmm2.err"
    data-to="e3.err">`: the line `#close: e3 = visa.close(…)` is named `e3`, the name of its line, as `check` names its
    terminals; `e2` also enters the `handle` as its selector, which has no form. One `<g>` holds a value
    in one body: a path per reader, the first from the source, each other from where it leaves those before, its
    junction points, its pills and its name; a value read as an order (`after:`) and as a value is one `<g>`. A wire left open is a `<g>` of its
    own, without `data-to`. A value that crosses into a
    structure has one `<g>` per body;
  - each branch of a `match` or `handle` is a `<g data-arm="State.Init">`, its patterns as the text writes them (`other`
    for `_`), whereas its tab shows the variant alone (`Init`, notation 3.3). With `--arms tabs`, only the arm shown has
    one, and the tabs, in a `<g>` with no attribute each, stand over the wires and the nodes;
  - the terminals of a frame and their names are a `<g>` drawn over the wires of its body (notation 5), with the
    `data-arm` of its branch when the frame is one, so that a branch has two: its frame, then its terminals; those of
    the function and of a loop have no attribute;
  - each mark of a diagnostic carries `data-code` (`LC3002`), so that the place of a diagnostic in the
    image can be found. On a function that is drawn, each error among the first 32 diagnostics of its file, in
    the order of a cut of the report (section 1), has a mark, a `<g data-code>` drawn over the rest, in
    `mark.invalid`: each wire it names drawn again, from its source to the terminal it names
    (notation 4.2), and for `LC5025` the open wire alone, not the other wires of its value; else the node it
    names, outlined 3 units around its block; else the frame of the function. The names at the terminals
    of a frame stay over a wire drawn again, as over any wire
    (notation 5): the mark holds them too, after its wires. A
    warning has no mark: the report lists it. On a function that is not drawn, each line of a diagnostic is its
    mark. Which diagnostics an SVG shows does not depend on `--max-report`;
  - each node that a mark outlines has the disc of an error on its corner, once, and with `--arms tabs` so has each tab that leads to an
    error ([diagram-editing.md](diagram-editing.md) 2.5): a `<g>` with no attribute, over the marks;
  - each value of a run (7.3) is a `<g data-value="raw">`, named after its wire, and its `<title>` holds
    the value, as its tooltip does (notation 6.1); a value whose bubble finds no place has its `<g>` and its
    `<title>` with no shape drawn.

  A name or a text in an attribute or a `<title>` is cut at 200 code points and ends with `…`, as in a
  report (4.2), so that a long name repeated on every node cannot make the SVG huge; two names that
  differ only after the cut then read the same, as in a report. A character that
  XML 1.0 cannot hold, even escaped (a control character other than tab and line feed, U+FFFE, U+FFFF),
  is written as its code, `⟨U+0000⟩`, as the notation shows a bidirectional control (notation 2.3);
  `<`, `>`, `&` and quotes are escaped as XML escapes them.
- **A function that is not drawn** shows its frame with its name, and its diagnostics, one per line, as
  the first line of section 4.1 writes them (`check_voltage.lcf:4:9: error[LC2012]: …`), each cut at
  200 code points, at most 32, then how many are left out. The place is in `ink.muted`, the
  severity and the code of an error in `mark.invalid` and those of a warning in `node.title`, the message in
  `node.title` (notation 8).
- **The same bytes every time.** The same files, the same options and the same trace give the same SVG,
  on every platform and in the WASM build (scenario 6, point 2): no date, no time (the banner of a
  trace that no longer matches names the files, without the time of the trace), a path relative to
  `FOLDER` whatever the current folder, numbers in the shortest form with at most two decimals and no exponent
  (those of an icon too, a coordinate beyond a million drawn as a million, which its grid cuts anyway; the data of a
  `path` as its file writes it), elements in the order of drawing and attributes in a fixed order, UTF-8 without a
  byte order mark, LF line endings.
- **An icon once.** Each icon is a `<symbol>` in `<defs>`, once however many nodes show it, that each of them
  `<use>`s; its id is `icon-` and a 64-bit hash of what it draws, so that two SVGs inlined in one page share a symbol
  when they draw the same icon. The hash is not cryptographic: two icons built on purpose to meet could show each
  other's in one page, never in one SVG.
- **The marks of a long wire once.** Where a wire runs straight past more than 512 chevrons of an error, or beads of a
  queue (notation 4.1), they are one `<rect>` filled with a `<pattern>` of one mark, in `<defs>`, so that the size of an
  SVG does not follow the length of its wires; its id is `marks-` and such a hash. They stand where each would be drawn alone.
- **What is stable** (section 4.4): the `data-` attributes and the names of the CSS variables, under
  `labcraft-diagram/1`; a reader ignores those it does not know. The geometry is not: a change of the
  drawing is a reviewed change of the snapshots of CI.

### 7.3 Values of a run: `--trace`

`--trace FILE` reads the trace of a run (`labcraft-trace/1`, [commands.md](commands.md), section 8) and
draws its values on the wires of the function, as the viewer does (notation 6.1): the bubbles, the
banners of a run that did not end well and of a trace that no longer matches, the branches that the run
did not take muted, or left out with `--arms tabs` (7.2). An image does not move, so each loop shows its last iteration, the default of its
iteration selector, and there is no selector and no curve; the `<title>` of a bubble gives the whole
value.

The trace is named on the command line, never taken from `.labcraft/runs/` on its own, so that a
snapshot does not depend on the last run. A trace of another function gives `LC7102`, and the function
is drawn without values. A trace is of the function drawn when its first line gives its name from `FOLDER`, or its
name from a folder above, which a run started there gives (`power.check_power` for `check_power` of `power/`,
commands.md 8), together with the file of the function named from that folder (`power/check_power.lcf`). Whether the trace matches the files is judged as in the viewer, on the files
that `diagram` resolved to draw the function: the file of the function, and each file of `FOLDER` that the first line of
the trace lists, each once. The report and the banner name them from `FOLDER`, so that the SVG does not depend on the
current folder (7.2); the first line names them from where the run started: the name of the file of the function
ends one of them at a `/`, which gives where `FOLDER` was, and every other file of `FOLDER` is that place followed by
its name, so that a file of a library with the name of one of `FOLDER` is never taken for it. When the name of the file
of the function ends several, the place that gives the most files of `FOLDER` wins, then the shortest; when it ends
none, a file of `FOLDER` is the longest end of a name, at a `/`. A function that is not drawn shows no values, and its trace is still read
and judged. Through MCP, `diagram.svg` takes the same trace
in its parameter `trace`, a file of the project, with exactly one function in `functions` (commands.md 6.5).

### 7.4 Reading a trace: limits (scenario 4)

The trace is an input like a file (notation 6.1), and the viewer reads it with the same limits and the
same code. Reading it never crashes and never stops the drawing: what was read before a problem stands,
as in a cut trace, and the banner says that the trace was cut.

| Limit | Bound | Reached |
|---|---|---|
| Size of the file | `--max-trace-size`, default 512 MiB, twice the 256 MiB after which a run stops tracing (commands.md, section 8), at most 4 GiB; a larger value is wrong usage | The values read up to there; `LC7103` |
| A line | 16 MiB, every line, of every frame: the bound of a whole line that a run writes (commands.md, section 8) | The values end before that line; `LC7103` |
| Lines | 1,000,002 after the first: the 1,000,000 events of a run, then `truncated` and `end` | The values read up to there; `LC7103` |
| Nesting of a line | 256 levels; a value of a trace nests at most 64 (commands.md, section 5) | A line that does not read |

- **A line that does not read** (not JSON, not an object, a field of the schema missing or of the wrong
  kind, a negative number where an iteration, a frame or a sequence number is expected) ends the values
  there, with `LC7103`, which gives its line. A first line that does not read, or that names another
  schema or a later version of it, gives `LC7101` and no values; so does a first line that a limit cuts, the size of
  the file or of a line, and the warning names the limit. A first line that ends exactly at the size of the file, only
  its line feed cut, is whole and reads.
- **Only frame 0 gives values**, the call of the function drawn: the events of the other frames are
  not decoded beyond what tells their frame, within the limits above.
- **An event that fits nothing in the drawing** is ignored: an event of frame 0 that names a node or a
  wire that the function drawn does not have, a value of another type than its wire or longer than the 64 KiB
  that a run writes (commands.md, section 5), an iteration whose
  levels are not the loops around the node, or a value already given for that node and iteration, an
  iteration number from 2^63 on; an event that names a frame that no `call` opened. Iterations may come in any order (`for parallel`,
  `--schedule-seed`). A trace that matches its files never holds such an event. `LC7104` counts them and
  gives the line of the first, and every other value is shown. A loop counts its iterations up to the
  highest that the trace gives.
- **Bounded resources.** Reading a trace at these limits takes at most 5 s and 512 MB on a CI runner,
  measured by `cargo xtask bounds`, whatever the numbers it holds: memory follows the
  values of frame 0 that it keeps, not the size of the file, and a hostile iteration number allocates
  nothing. What it keeps, the index of the values included, is bounded too: past 384 MiB,
  reading stops there, with `LC7103` ([architecture.md](architecture.md), section 11.2). The viewer draws the function at once,
  without values, reads the trace beside the drawing, and shows the values once it is read; the canvas
  stays responsive meanwhile (scenario 6, point 5). A trace replaced while it is read (a new run) is read
  again from its start.
- `diagram` opens the trace so that a run can replace it while it is read (commands.md, section 8).

### 7.5 Reports

The human-readable form gives the diagnostics as section 4.1 does, then one line per function, in code
point order of their names, then the summary:

```text
broken.lcf:7:5: error[LC2012]: `a` is defined twice in this body
  in function `broken`, node `a`: a = 1.0
drawn check_voltage: diagrams/check_voltage.svg, 12 nodes
not drawn broken: diagrams/broken.svg, its diagnostics
diagram: 2 functions, 1 drawn, 1 not drawn: 1 error, 0 warnings
```

An unknown `FUNCTION` has the line `not drawn powr: unknown function`, and an SVG that could not be written has
`not written` in place of its path.

With `--trace`, a line before the summary says what was read: `trace: …/check_voltage.trace.jsonl, 41
events, ok`: the status of its `end` event or `no end`, then `cut` when the run or a limit of
reading cut it, and the files that have changed since the run (`changed since the run: check_voltage.lcf`).

`--json` prints `labcraft-diagram/1`:

```json
{
  "schema": "labcraft-diagram/1",
  "status": "error",
  "summary": { "functions": 2, "drawn": 1, "not_drawn": 1 },
  "diagrams": [
    { "function": "broken", "file": "broken.lcf", "svg": "diagrams/broken.svg", "drawn": false, "nodes": 2, "codes": ["LC2012"] },
    { "function": "check_voltage", "file": "check_voltage.lcf", "svg": "diagrams/check_voltage.svg", "drawn": true, "nodes": 12 }
  ],
  "check": {
    "summary": { "libraries": 1, "functions": 2, "types": 1, "errors": 1, "warnings": 0, "truncated": false },
    "diagnostics": [ … ]
  }
}
```

| Field | Always | Content |
|---|---|---|
| `schema` | yes | Name and version of this schema (section 4.4) |
| `status` | yes | `ok` or `error`; `error` exactly when the exit code is 1 |
| `summary` | yes | `functions`, the entries of `diagrams`: one per file drawn or not, and one per unknown `FUNCTION`; how many are `drawn` and `not_drawn` |
| `diagrams` | yes | One entry per function, in code point order of their names: `function`, `file` (absent for an unknown `FUNCTION`), `svg` (absent when it could not be written, and in the result of the command `diagram.svg`, which writes no file and gives the SVG itself in `image`), `drawn`; `nodes`, the nodes counted against `--max-diagram-nodes`, when the file parses; `codes`, the codes that keep it from being drawn |
| `trace` | no | With `--trace`: `file`; `events`, the events read; `status`, that of its `end` event, absent when it has none; `cut`, true when the run or a limit of reading cut it; `stale`, the files that have changed or are gone since the run, `[]` when it matches; `ignored`, the events counted by `LC7104` |
| `check` | yes | As in the report of a run (commands.md, section 7): the `summary` and the `diagnostics` of `check`, those of `diagram` included |

### 7.6 Codes of `diagram`

These codes are in the tables of section 5 too, as `cargo xtask codes` requires. The
family `LC70` is for drawing, `LC71` for reading a trace.

| Code | Severity | When |
|---|---|---|
| `LC7001` | error | `FUNCTION` is not a function of `FOLDER`; fix: the nearest names |
| `LC7002` | error | The function is too large to draw: more nodes than `--max-diagram-nodes`, every level counted, structures included, or more than five times as many terminals, an unwired input included, missing or optional. Default 20,000, at most 100,000; above the default, the bounds of scenario 4 are not promised. Gives the nodes, or the nodes built when the terminals passed the limit |
| `LC7003` | error | `FOLDER` holds no function to draw: only types, or a manifest alone |
| `LC7004` | error | An SVG cannot be written, with the message of the system; the other functions are still written |
| `LC7005` | warning | Two nodes that the `layout` section places, in one body, whose blocks overlap, the frame that a structure grows upward included. Both stay where the file puts them. Going from the left, then from the top, each node that overlaps one met before it gets one warning, at its entry, naming the nearest above it of those. Touching edges are not an overlap. Judged in the view drawn (the export of `diagram`, or the view of the viewer), whose sizes it uses; a node is compared with the 64 placed nodes nearest above it at most, so that thousands in one column stay linear |
| `LC7006` | warning | A node that the `layout` section does not place, whose block a node that it places covers, in one body, the frame that a structure grows upward included: a node of the error chain that goes right, out of the way of a placed node or after what feeds it, stops the narrowest channel before the next node of the chain that the section places, so that the chain never runs backward, and can stay under a placed node. Each such node gets one warning, at the entry of the placed node over it. Touching edges are not an overlap. Judged in the view drawn, as `LC7005`; a node is compared with the 64 nodes nearest above it at most |
| `LC7101` | warning | The trace file does not exist or cannot be read, or its first line does not read, a limit cuts it, or it names another schema or a later version: no values |
| `LC7102` | warning | The trace is that of another function: no values |
| `LC7103` | warning | Reading the trace stopped at a line that does not read or at a limit (7.4): the values up to there, as in a cut trace. Gives the line and the limit |
| `LC7104` | warning | Events of the trace fit nothing in the drawing and are ignored (7.4). Gives how many, and the line of the first |

## 8. `labcraft`, the desktop IDE

```text
labcraft [--lib-path DIR]... [--theme light|dark] [--style FILE] [FOLDER | FILE]
```

- **`FILE`**, a `.lcf` or a `.lct` (the extension in any case, as the Explorer gives it; only a lower-case one is a
  program of the project, spec 2), opens its project and shows it, as a double click on
  it in the Explorer does once the installer of Windows has registered the two types (#332). Its project is the nearest
  folder that holds `.labcraft/` (a folder a session opened once: its journal, its settings), from the folder of the
  file up, at most 64 folders, never the home folder, a folder above it or the root of a drive
  ([mcp.md](mcp.md), 1); with none, the folder of the file. The function of a `.lcf` is shown first, in a tab that
  stays, as a double click opens it (ide.md 3), and so is the type of a `.lct`, in its tab. The `labcraft.toml` of a library opens the
  project that it lives in, looked for from the folder above that of the library, else the library alone, on its page when the manifest gives it a name;
  that of the root of a project (a folder that holds `.labcraft/`, whose manifest gives no name) opens that folder. A file that is no function
  and no type of the project opens its project and says so. When a window shows that project already, that window
  shows the file and comes to the front (the system may only make it flash in the task bar), and the process ends: one
  project per window, which keeps its own `--lib-path`, theme and `--style`. It asks through the control channel of the window (mcp.md 1), proving that it holds the token
  of the window, as `labcraft-cli mcp` does; it is no agent, and the switch of AI does not refuse it. A window whose
  channel does not answer is not asked: the process opens the project in a window of its own. Several files of a project
  opened together (Enter in the Explorer) start one process each: the first opens the project, and the others wait for
  its window, then hand it their files, one after the other (#344). When that window does not open the project, or is
  closed first, the next process opens it; one that is still opening after 30 s *(proposed)* is not waited for any longer. Another file is a wrong
  usage (exit 2).

- It opens `FOLDER` as a project in the window of [ide.md](ide.md), as `diagram` reads it (section 7.1): the
  functions named from it, `--lib-path` as for `check`, the limits of section 1 at their defaults. It draws the
  function shown, and checks and draws again when a program file (`.lcf`, `.lct`), a manifest `labcraft.toml` or a folder changes in
  the folder, in a `--lib-path` or in a library of its `dependencies` (scenario 6, point 3); a `--lib-path` that cannot be watched is looked at every second, and the
  window says so. Without `FOLDER`, the window opens on the start page (ide.md 10). One project per window: a project
  opened from a window that shows one opens in a window of its own, a process of its own (`docs/architecture.md`,
  12.9). The command palette runs any command, an editing one too, a
  step of the history that undo takes back. `New project` writes `main.lcf`, which is no step; a step undone or redone
  writes back; and the session keeps its journal under `.labcraft/journal/` (`docs/architecture.md`, 12.5). The home
  folder and the root of a disk are no project (`docs/mcp.md`, 1).
- **The values of the last run** of the function shown are drawn on its wires (visual-notation 6.1), read once it is
  drawn: from `FOLDER/.labcraft/runs/<function>.trace.jsonl`, as `labcraft-cli run FOLDER` writes it, or from
  `.labcraft/runs/<path>/<function>.trace.jsonl` or `.labcraft/runs/<library>.<function>.trace.jsonl` in a folder above
  `FOLDER`, up to 64 folders above, `<path>` being that of `FOLDER` from there and `<library>` the same path
  with `.` for `/`, as a session whose root that folder is writes it for an agent, for a run given that `folder` or for
  the function named from the root (`power.check_power`, commands.md 8), and as `labcraft-cli run` from that folder
  writes the second; of those that exist, the most recent, and at the same time the nearest. The window looks at it every second, and a new run shows within that second; the traces that a run writes
  check nothing again, nor does anything under a hidden name. A bar above the canvas names the trace and says how its run
  ended; a button hides the values and shows them again, for the window only. In the canvas, the selector of a loop
  chooses its iteration (a click on `‹` or `›`, the wheel over it, or its number typed), a click selects a node, whose
  input values stay shown, or a wire, whose value stays pinned, and for a wire inside a loop its values over its
  iterations, a click on one of them choosing it; Escape selects nothing (notation 6.1). **Open a trace…** shows the values of
  another trace, anywhere on the disk, looked at in the same way, until another function is shown, and its name has a
  cross that goes back to the last run. The diagnostics of reading a trace
  (`LC71`, section 7.6) are in `Problems`.
- `--theme light` or `--theme dark`: the theme of this window, instead of the one of the settings, and not kept. The
  window keeps the settings of the user (the layout of the panels, the theme, every node in standard view, no glide,
  preview tabs, the values on the wires, the projects opened last) in the folder of settings of the system, those of
  the former read-only viewer taken into them once. It keeps no view state on the disk: the tabs, the view of each tab, the arm
  shown in tabs, a structure or a construction unfolded, a node in standard view, the iteration chosen of a loop, the selection last as
  long as the session.
- `--style FILE`: draw with the values of the notation in `FILE` (visual-notation, 10), a file of TOML, read again
  each time it is saved; when it does not exist, the window writes the defaults into it. A value unknown or out of its range leaves the values before, and `Problems` says why, with `Open the file`; colours below the
  contrasts of visual-notation 8 are taken, and said. It is a tool to tune the notation, not a preference: nothing
  else reads the file, and every export draws with the defaults.
- `--after-update CODE` and `--finish-update …` are what LabCraft gives itself as it opens again after `Install now`
  (ide.md 2): the exit code of the Windows Installer, when it is not 0, and the copy that waits for the installer, which opens no window. `--help`
  does not list them.
- `--help` and `--version` print and exit with 0. On Windows `labcraft` is a program of the window, which opens no
  console (#662): what it prints shows only when its output is redirected (`labcraft --version > file` in cmd) or
  read through a pipe (`labcraft --version | Out-String` in PowerShell, whose `>` does not wait for it), and
  `labcraft-cli --help` is the command for the console. A terminal does not wait for it either, so its exit code
  reaches only a caller that waits for it (a pipe, a script). A wrong usage (exit 2) and a window that cannot start
  (exit 1) write their message to stderr and, when stderr goes nowhere (no redirect, no pipe), show it in a message
  box. On Linux the window needs `libxkbcommon`, and under X11 `libxkbcommon-x11` too: when one does not load, the
  message names it. A bug that stops the program (a panic of the window, or one before it opens; one caught in the session is the
  `internal` error of its command, `docs/commands.md`, section 3) does the same with what the panic said, its message and where it happened,
  and where to report it, the issues of the repository; it exits with 101, that of a Rust program that panics.
- **`LABCRAFT_FRAMES`**, set to any value, times the frames, to see 60 frames/s by hand (`docs/architecture.md`,
  11.6; `cargo xtask frames` sets it): the window paints without pause, a corner of the canvas shows the frames of
  the last 2 seconds (frames a second, the time between two frames and the CPU time of a frame, at the median, the
  95th percentile and the longest, and the frames later than 1.5 times 1/60 s), and stderr says which adapter draws.
  One second after the first drawing, the viewport moves by itself for 12 s, panning and zooming along the nodes of
  the function shown, and stderr gets the figures of each move and of the whole. Then it drags 100 nodes of the frame
  of the function for 3 s and drops them (scenario 6 of [acceptance-m1.md](acceptance-m1.md)): stderr gets the figures of the drag with the time of
  the preview of each frame, then, after the drop, which writes the move, the time the new drawing took to come and
  the figures of the frames meanwhile; then the window moves by hand, and stderr gets the figures of that when it
  closes. It holds 60 frames/s when there are at least 59 frames a second
  and at most 1 % of them late, on a display at 60 Hz: on a faster one, a frame between 1/60 s and 1.5/60 s misses
  60 frames/s without counting as late.
- **`LABCRAFT_NO_UPDATE_CHECK`**, set to any value but empty, stops every request of the window for a
  newer release, for a machine without network or under a policy: `Help > Check for updates` says that this computer
  does not check ([ide.md](ide.md) 2, "A newer version").
- **`LABCRAFT_NO_SEND`**, set to any value but empty, takes `Send` away from the form `Report a bug`, for a machine under a policy: a
  report leaves by the browser or the clipboard alone ([ide.md](ide.md) 2, "A report").
- Exit codes: 0 when the window closes, 1 when it cannot open (no graphics device), 101 for a bug of the window, with
  its message on stderr, 2 for wrong usage, with the
  reason and the usage on stderr: an unknown option, a second folder, `--theme` given twice or with another value,
  `--lib-path` without a folder, `--style` given twice or without a file.
- What the window does goes through the commands of [commands.md](commands.md), sections 6.5 and 6.7, which a session
  of `engine` answers, one for each project opened, its root that folder (`docs/architecture.md`, 12.5); the layout of
  the panels and the actions that only the window has (`ide.*`: the command palette, the start page, fit, the theme)
  never reach the session (`docs/architecture.md`, 12.7).

## 9. `exec`, one command

```text
labcraft-cli exec [--project DIR] [--lib-path DIR]... [options] ID [PARAMS]
```

Runs one command of the registry ([commands.md](commands.md), section 1), as its MCP tool would run it, on a
session of its own whose root is `--project`, or the current folder, under the rules of `mcp` ([mcp.md](mcp.md),
section 1: not the home folder, a folder above it or the root of a drive). `PARAMS` is its parameters as one JSON
object, `{}` when it is left out: `labcraft-cli exec node.add '{"file": "check_voltage.lcf", "call": "core.abs"}'`.
It is how a script, or an agent without MCP, edits a project from the command line.

- **Output:** what the command returns, as one JSON document on stdout, or `{ "error": { … } }` (commands.md,
  section 3). `--json` is taken and changes nothing: the output is always JSON.
- **No history:** each process runs one command, so there is nothing to undo; `history.*` is
  `command.not_enabled` (commands.md 9.5), and an editing command returns `"step": null`. Its writes reach an open
  IDE as external writes (commands.md 9.1).
- **Journal:** the command is a line of `.labcraft/journal/cli.jsonl`, which the processes of the command line share
  ([architecture.md](architecture.md), 12.5).
- **Settings:** `settings.get` and `settings.set` read and write those of the project (`.labcraft/config.toml`) and
  of the user (`settings.toml` in the folder of LabCraft, which `LABCRAFT_CONFIG_DIR` chooses; empty, none is read or
  written) ([commands.md](commands.md), 9.7). `mcp` reads and writes them the same way.
- **Exit codes:** 0 when the command succeeds, whatever the diagnostics it returns; 1 when it returns an error; 2 for
  wrong usage (no id, parameters that are not one JSON object, an unknown option), with the reason and the usage on
  stderr, nothing written.

## 10. `mcp setup`, the MCP clients

```text
labcraft-cli mcp setup [--dry-run] [--client NAME]...
```

Writes the server `labcraft` in the configuration of the MCP clients found on the computer, changing nothing else in
their files, as `Connect an AI agent` does in the IDE: which clients, which files, and what it says (including the
previous program path on an update and the `.bak` copy kept when a file existed), are in [mcp.md](mcp.md), section 9.
`--client` names one, and can be given several times; `--dry-run` writes nothing. Exit codes: 0; 1 when a client could
not be set up; 2 for wrong usage (an unknown client or option), with the reason and the usage on stderr, nothing
written.

## 11. `new`, a new project

```text
labcraft-cli new [--json] FOLDER
```

Makes a project in `FOLDER`, as `New project` does in the IDE ([ide.md](ide.md), section 10): the folder, when it is
not there, and in it `main.lcf`, with an empty function `main`. Nothing else is written. For `labcraft-cli new gauge`:

```text
created gauge/main.lcf

Check it: labcraft-cli check gauge
Open it:  labcraft gauge
```

**A folder that exists** can hold other files, such as the `README.md` of a new repository: `main.lcf` goes beside
them. When it holds a `.lcf` or a `.lct` directly, it is a project or a library already, and nothing is written; its
sub-folders are not looked at. The error is on stdout, with exit code 1:

```text
error[path.exists]: gauge holds main.lcf already: nothing was written
```

A folder or a file that the system does not let it make is `path.invalid`, in the same form.

With `--json`, for the two cases above:

```json
{ "schema": "labcraft-new/1", "status": "ok", "file": "gauge/main.lcf" }
```

```json
{ "schema": "labcraft-new/1", "status": "error", "error": { "code": "path.exists", "message": "gauge holds main.lcf already: nothing was written", "parameter": "folder" } }
```

**Exit codes:** 0; 1 for the errors above; 2 for wrong usage, with the reason and the usage on stderr, nothing
written: no folder, two of them, an unknown option, a path that is a file, and a folder that is no project
([mcp.md](mcp.md), section 1): the home folder, a folder above it or the root of a drive.

## 12. Left for later

Each of these can be added without breaking anything: applying fixes
(`check --fix`), reading from stdin, a `--diff` for `fmt`, per-project configuration of severities,
giving `check` a file or a selection of functions, `--json-out FILE` (as in `solidcraft-cli`, since a
shell's `>` can re-encode the output), a `--target web` for the error on external functions
(spec 4.1), and an `--exclude` for folders such as `target/` and `node_modules`, which are walked like any
other: a folder over the bounds of section 1 gives `LC0010` even if it holds no program.

For `run`, besides what [commands.md](commands.md), section 10 lists: setting a panel element live from
the command line (the first Ctrl-C as a press of a Stop switch, the second as an abort), arguments from a
JSON file read from stdin (`--args -`).

For `diagram`: other formats (`--png`), an SVG on stdout, the view state from the command line (every
node in standard view, as the preference of the IDE, folded constructions, the branch of a `match` in
tabs), an iteration chosen with `--trace`, an SVG that embeds a subset of the font with its notice.
