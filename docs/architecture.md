# Architecture

How the Rust code is arranged, for whoever changes it, person or agent. The contract to meet is elsewhere:
[spec](language-spec-v0.md), [command line](cli.md), [commands](commands.md), [visual notation](visual-notation.md),
[diagram editing](diagram-editing.md),
[window](ide.md), [real I/O](io.md), [corpora](../tests/acceptance/README.md) and the acceptance scenarios
(`acceptance-*.md`). The layers are in the [roadmap](roadmap.md). The code sketches below show shapes, not final
signatures. A number missing among the sections is one that was removed: numbers are not used again.

**Where a crate is described.** A crate is told by subject, so in several sections; the tables of 12.1, 13.1, 14.1 and
15.1 say what each one does for that subject.

| Crate | Sections |
|---|---|
| `types` | 2, 11.1 (`text`), 13.2 (the kinds of the panel) |
| `graph` | 3, 12.2 |
| `format` | 4, 12.2 |
| `trace` | 10.7, 11.2 |
| `check` | 5, 10.1, 12.2, 14.3, 15.5, 15.7 |
| `ir` | 10.2 |
| `edit` | 12.3, 12.7 (copy and paste, structures), 15.5, 15.7 |
| `runtime` | 10.3 to 10.7, 13.3, 14.2 |
| `diagram` | 11.3, 12.4, 14.4, 15.2, 15.6, 15.7 |
| `engine` | 10.8, 11.5 (`engine::view`, `engine::drawings`), 12.5, 13.3 |
| the native crates (`libs/`, `examples/results_log`) | 10.6 |
| `mcp` | 10.9, 12.8 |
| `editor` | 11.4, 12.6, 15.2, 15.4, 15.6, 15.7 |
| `panel` | 13.4 |
| `ide`, `kit-*` | 12.7, 13.5, 15.4, 15.6, 15.7 |
| the apps, `libs/embedded` | 6, 10.10, 11.5, 12.9 |
| `xtask` | 7 |
| tests | 8, 10.11, 11.6, 12.10, 13.6, 14.5 |

The layout is the one shared by the Craft apps (SolidCraft, GridCraft, VectorCraft, FigCraft, DeckCraft,
WordCraft): `crates/`, `apps/<app>`, `apps/<app>-cli`, `apps/<app>-web`, `xtask/`, with a crate
`format`, then `engine`, `mcp` and the window above it (`ide`, section 12). GridCraft's `formula` crate (lexer, parser,
printer, by hand) is the nearest thing to our `format`. What the suite already provides is used, not
rewritten (section 7).

## 1. Principles

- **Only an app touches the file system.** `format` and `check` take bytes and return values, and `engine`
  reaches files through what the app gives it (section 10.8). That is what makes them run in WASM (D-22), in the
  viewer and in tests with no setup.
- **A diagnostic is a value, and failure is a diagnostic.** No function of these crates fails with
  anything else on bad input. A hostile file is an ordinary input.
- **Everything is bounded on purpose.** Depth, size, the number of files and the length of the report
  have limits (`Limits`, section 2). Algorithms stay near linear in the size of the input: 300,000
  nodes must take at most 2 s and 512 MB (scenario 4).
- **Recursion only where a limit bounds it.** The parser, and code that walks the syntax tree, may
  recurse: the nesting limit bounds them. Anything whose depth comes from the meaning of a program
  (types built up over lines, chains across files, calls between functions) is iterative or interned.
- **One model.** `fmt`, `check`, the runtime and the drawing all read the same `graph`.

```text
apps/labcraft-cli ──> check ──> format ──> graph ──> types
       └──────> libs/embedded (the declarations of libs/)
```

`ir`, `runtime`, `engine` and `mcp` are above `check` (section 10).

## 2. `types` (L0)

What everything needs, with no knowledge of files.

- `Name`: an identifier or unit name, always normalized (R-20): `Interner::intern` is the only way to
  make one. It is an interned `u32` from an `Interner` the caller owns: a file of 4 MiB can hold
  2 million occurrences of a name, and a pointer per occurrence would threaten the memory bound. A frozen
  interner (`Interner::freeze`) no longer changes: each copy of it knows its names under the same `Name`, and says which
  one it is a copy of, so that what was read with it can be taken by a check that starts from a copy.
- `Unit`: 7 exponents in `i8`, a scale (exponents of 2, 3 and 5, which every unit of the table is exact
  in, so that equal units are equal whatever the order of the operations, on every target) and an
  offset for `°C` and `°F` (3.3). The table of named units and prefixes; multiply,
  divide and root as **checked** operations, since a chain of `mul` can overflow an exponent (`LC3016`);
  display (`V`, otherwise the expanded form, `m/s^2` or `km/h`, which `parse_unit` reads back). `parse_unit`
  is public: `check` also needs it for the fields of a `string.format` template. In a compound unit, a
  temperature counts as a difference: `V/°C` has no offset. Q-3 stays open on the rest.
- `Ty` and `TyId`: types are interned, and a value refers to its type by `TyId`. So `a1 = [a0]`,
  `a2 = [a1]`… cannot make a deep structure to drop, compare or print, and depth has a limit (`LC1006`).
  A type with `Ty::Error` anywhere inside matches everything, so that one error gives one diagnostic
  (cli.md, section 3). `TypeTable::matches` takes constant time, whatever the size of the types.
  So does `TypeTable::private_in`, the private type (spec 4.4) that a library could not write in a type: `check` says what
  each library keeps with `keep_private` before it interns any type.
  A named type is identified by a `LibraryId` that `check` makes and by its name, since two libraries
  can bear one name, and it is written from where it is seen: `Verdict`, `visa.Session`.
- `Diagnostic`, `Span`, `Code`, `Severity`, `Report`: the schema of cli.md, section 4, with `serde`.
  `Code` is an enumeration; each variant gives its text and its severity. `cargo xtask codes` checks
  that it equals the tables of cli.md, section 5. `Report` holds at most twice `--max-report`
  diagnostics while they arrive, with complete counts, since a file of 4 MiB can hold millions of
  errors; which ones it keeps does not depend on when it prunes. Its counts are complete for each file too
  (`counts_of`), since a run is refused for an error in a file it reaches (10.1). The app calls `finish` last, once all
  folders and `LC0009`, `LC0010` are merged.
- `Limits`: file size, total size of a library (1 GiB), nesting, report, with their defaults.
  `max_nesting` has a hard ceiling (cli.md, section 1), lower in WASM: a stack is sized from it (section 4).
- `text`: the font of the notation and the counting of cells (section 11.1).

Run-time values are in `runtime` (section 10.3).

## 3. `graph` (L1)

The semantic model of one file. It is **syntactic**: it holds what the file says, and resolving what
that means is the job of `check`.

```rust
pub struct File { version: u32, header_comment: Option<Comment>, use_comments: Vec<Comment>,
                  uses: Vec<Use>, decl: Decl, panel: Option<Panel>, layout: Option<Layout>,
                  icon: Option<Icon>, end: Vec<Comment> }
pub enum Decl { Function(Function), Extern(Extern), Type(TypeDecl) }  // each with its comments
pub struct Signature { generics: Vec<Generic>, params: Vec<Param>, outputs: Vec<Output> }
pub struct Body { statements: Vec<Statement>, end: Vec<Comment> }
pub struct Statement { id: Id, comments: Attached, label: Option<Label>, kind: StatementKind }
pub enum StatementKind { Binding { targets: Vec<Target>, value: Rhs }, Call(Call),
                         Collect(Operand), Until(Operand) }
pub enum Rhs { Call(Box<Call>), Match(Box<Branching>), Handle(Box<Branching>), For(Box<For>),
               Loop(Box<Loop>), Struct(Box<StructLit>), Operand(Operand) }
pub struct Arm { id: Id, comments: Attached, pattern: Pattern, others: Vec<Pattern>,
                 open: Option<Comment>, body: Body, yields: Yield }
pub enum Operand { Path(Path), Number(Id, Numeral, Option<Box<UnitExpr>>), Text(Id, Box<str>),
                   Bool(Id, bool), None(Id), Array(Id, Vec<Operand>), Bracket(Id, Box<UnitExpr>) }
```

Decisions:

- **No concrete syntax tree.** The writer regenerates everything from the model, since canonical form
  leaves nothing else free. What survives from the source is kept in the model:
  - **Numbers keep their text** (`1e3`, `1e999`) and their unit as a `UnitExpr`, with no value: `check`
    evaluates them and reports `LC1006`, while `fmt` never fails on them. The same goes for the
    dimensions of an array and for coordinates.
  - **`TypeExpr` and `UnitExpr` keep the written form** (`kg/(m*s)`, `·`, `V/A`), which `Unit` and `Ty`
    would lose. `check` turns them into `Unit` and `TyId`.
  - **`[x]` as an argument stays a `Bracket`** until `check` knows the kind of the parameter (R-5), and
    so does `[1]`, since `1` is also a unit term. `fmt` does not need to know.
  - **The text of numbers is interned**, like names, and they are ASCII, so normalizing leaves them alone:
    a file can hold millions of them.
- **Every comment has a place:** on each item that can carry one, by `Attached` (the comments before it,
  the one that ends on its line): declarations with their documentation, `use` lines, parameters,
  outputs, fields, variants, loop clauses, statements, arms, `panel`, `layout`, `terminals`, `outline` and `icon` items, sections.
  Also after an opening `{`, on a closing `}`, and at the end of a list (`end`). The tests of 5.2 are
  written against these slots.
- **Ids instead of positions.** Everything that a diagnostic can point at has an `Id`: statements, and
  also operands, arguments, patterns, targets, yields, items. `SourceMap`, returned beside the `File`,
  maps ids to spans (`arms-that-disagree` points at a whole `yield`, and relates another). Ids are
  renumbered by `canonicalize`, and comparing two models ignores them, so scenario 5, point 3 is
  `canonicalize(read(f))` compared with `canonicalize(read(write(canonicalize(read(f)))))`.
- **Layout is separate data** (D-07): `Layout` refers to nodes by name or label, as the file does.
- The graph as edges (which output feeds which input) is not stored here. Names are the wires, and
  `check` builds what it needs. Bodies stay trees of statements until the `ir` crate ([ir.md](ir.md)).

## 4. `format` (L2)

```rust
pub fn read(bytes: &[u8], names: &mut Interner, limits: &Limits) -> Read;  // file, source map, diagnostics
// `Name` is an index with no order, and numbers are names too: sorting and printing need the interner.
pub fn canonical_order(body: &Body, signature: Option<&Signature>, names: &Interner) -> Result<Vec<usize>, Unorderable>;  // 5.2, public: a run needs it (8); the signature, for the body of a function
pub fn canonical_orders(body: &Body, signature: &Signature, names: &Interner) -> BodyOrders;  // every body of a function, in one walk (10.1)
pub fn canonicalize(file: File, map: &SourceMap, names: &mut Interner, report: &mut Report) -> File;  // all the fixes of `fmt`; ids renumbered, so `map` no longer applies
pub fn write(file: &File, names: &Interner, limits: &Limits) -> Result<String, TooLarge>;  // prints what is stored
pub fn write_line(statement: &Statement, names: &Interner) -> String;      // `node.text` of a diagnostic
pub fn format(bytes: &[u8], names: &mut Interner, limits: &Limits) -> Formatted;  // the above, for one file
```

- **Decoding, in this order**, stopping at the first failure (cli.md, section 1): size (`LC0006`),
  UTF-8 (`LC0003`), byte order mark removed, CR LF accepted, forbidden characters (`LC0004`).
- **Lexer:** a hand-written iterator of tokens that ends at the first lexical error. Names and unit
  names become `Name`, numbers keep their text, comments and line endings are tokens. Columns count the
  code points of the source as read. A bidirectional control gives `LC0005` once per string or comment,
  and is an unexpected character elsewhere (`LC1001`, with no `LC0005`, as `encoding-bidi-in-a-name`
  expects). Warnings go straight to the file's own `Report`, which bounds them, since a file can hold
  millions. The caller names the file with `Report::set_file` before merging. A file that gets a code that
  stands alone (cli.md, section 1) gets a new report from `read`, with that code only.
- **Parser:** hand-written recursive descent on spec 14. Line endings are significant by context
  (14.1), and error messages must name what was expected for an agent to read: both are easier by hand
  than with a generator. A depth counter gives `LC0007` before the stack is in danger. It reads one token
  at a time, keeping none, and stops at the first syntax error, as the lexer does: a file that does not
  parse has no model and one error, after the warnings met before it. `Read` holds the model, the source
  map and the report of that file alone, replaced when the code stands alone.
- **The stack.** Depth is bounded by the ceiling of `max_nesting`, and `format::STACK_SIZE` is what each
  host gives. `crates/format/tests/stack.rs` measures the bytes per level at the ceiling, for each kind of
  nesting, covering parsing, `Clone`, `Eq`, `Drop`, `canonicalize` and `write`, and requires at most half of
  `STACK_SIZE`, so that it is raised before a host runs out. `crates/check/tests/stack.rs` does the same for
  `check`. `cargo xtask stack` runs both without optimization, which takes the most stack. `labcraft-cli` and
  the desktop viewer run the work on a thread of that size.
- **The stack in WASM** is two stacks. The linked stack is ours: `.cargo/config.toml` links `STACK_SIZE`, which
  a harness test checks (a debug build traps with the default of 1 MiB, a release build passes). The call
  stack of the engine is not: a browser does not let a page enlarge it, and the web viewer works in a worker
  (section 5), which has half the stack of a page. Measured on a release build, the deepest `match` that reads
  is about 990 levels on a page and 500 in a worker with Chrome and Edge, 2,300 and 1,300 with Firefox, and
  varies with the tier of the engine; Safari was not measured. So `MAX_NESTING` is 256 in WASM, which is also
  the default everywhere: a program within the default limit reads on every host, and no option can ask a WASM
  host for what would overflow it. `cargo xtask wasm` runs the harness on 492 KiB, about what V8 gives a worker.
  That build is a debug one, which takes 300 to 400 KiB at 256 levels: this keeps the release build at about
  twice what it needs, and is not a margin for the debug build.
- **Attaching comments** happens while parsing, following 5.2. A comment inside a statement written
  over several lines goes before the statement. A comment also gets its one spelling there (a space after
  `//`, none at the end of the line), as a name does, so that the model does not change when `fmt` writes the
  file. So does `after: ([x])`: without its parentheses, it is a `Bracket`.
- **`canonicalize`** does everything else that `fmt` changes in the model: sorts `use` lines, orders bodies
  by their canonical order (a body that cannot be ordered keeps its order, with `LC6002`), orders the items
  of `panel` and `layout`, removes what may be removed (never with a comment attached), renumbers ids. Its
  warnings go to a `Report`, which bounds them.
- **`canonical_order`** uses a binary heap of ready lines: the "repeatedly emit" of 5.2 is quadratic if
  written naively. Dependencies are read from syntax alone (5.2), and one walk finds them for every body: a name
  read goes to the innermost scope that binds it, so that a file nested deep does not read its text once per level.
- **`write`** owns all of the layout of 5.2, and prints bodies in their stored order. A form that may go on one line
  is tried in the text and taken back if it does not fit, and each try stops at the width of a line. It stops
  at `max_file_size`, since a text over it could not be read again (`LC6003`).
- **Migration** of older format versions has a place here. There is only version 1 today.

## 5. `check` (L3)

```rust
pub trait Libraries {                       // how `use` finds a library: the caller decides
    fn find(&self, name: &str, by: Origin) -> Found;
    fn linked(&self, place: &Path, path: &str) -> Linked;    // where a `path` of `dependencies` leads (spec 4.3)
    fn under(&self, place: &Path, rest: &[&str], shown: &str) -> Found;  // a library there, or below it
    fn last_panic(&self) -> Option<String>;  // where a panic happened, which only a panic hook can see
}
pub enum Found { Library(LibrarySource), NotFound, Unreadable(Box<Diagnostic>) }  // LC2004, or LC0001
pub struct LibrarySource { name: String, shown: String, files: Vec<SourceFile>,
                           place: PathBuf,          // where its host found it, which gets it back in `linked` and `under`
                           holders: Vec<Holder>,    // the folders above it with their manifests, for one of a `--lib-path`
                           manifest: Option<Result<String, Box<str>>>,  // `labcraft.toml`, or why it did not read
                           sub_libraries: Vec<LibrarySource>, origin: Origin,
                           report: Report,          // what its host met while gathering the files
                           checked_elsewhere: bool }  // a dependency in a folder that a run checks anyway
pub fn check(root: LibrarySource, libraries: &dyn Libraries, names: &mut Interner,
             limits: &Limits) -> Checked;
pub struct Checked { report: Report, dependencies: Vec<DependencyReport>, counts: CheckCounts,
                      files: Vec<CheckedFile>, types: TypeTable,
                      libraries: Vec<DeclaredLibrary>,             // what each library declares, by name
                      bodies: Report, for_run: bool,               // for a run (10.1)
                      block_files: Vec<String> }                   // left out as blocks of primitives (spec A.1, A.2)
pub struct CheckedFile { shown: String, file: File, source_map: SourceMap, resolved: Resolved,
                         library: u32, orders: Option<BodyOrders>, counts: FileCounts }
pub struct DependencyReport { shown: String, linked: bool, report: Report }  // merged once per `shown`, a linked one per what it says
```

`Checked` is what the layers above read, so that they never resolve again: the viewer draws wires with
their types, and a run starts from it. `Resolved` gives, by `Id`:

- what each path is (value, field, variant, category, panel element, function, unit), in a table that holds one
  small `Meaning` per `Id`, since a file can hold millions of operands;
- the kind of each `Bracket` (R-5);
- the callee of each call, and the terminals of that call, which a signature alone does not give for
  `string.format` and variadics;
- the type of each wire, and the coercions to show (3.3, 3.4); the type of what a `_` target binds, and of the outputs of
  a call written alone (`Resolved::outputs_of`), which lowering gives the node.

`root` includes its sub-libraries, which are checked even if nothing uses them (cli.md, section 3).
`Limits` bounds the total size of a library, since the caller hands all its files at once.

Passes, each one over all the files, so that a bad file does not hide the others:

1. **Load:** `format::read` on each file, but a shipped file that its host gives already read (10.8); the set of
   libraries through `Libraries`, with cycles (`LC2021`). A file that does not parse is marked, and what it declares is
   known as broken.
2. **Declarations:** functions and types per library, duplicates, R-1, R-19, bad types.
3. **Bodies:** names resolved in scopes (inputs, carries, patterns, lines), `use`, calls bound to
   signatures, labels, `after:`, the bounds of each number of a body, a default value or a `default:` (the rest of a `panel`
   comes with pass 6), `LC5012`. Only what can be told without a type: a field of a value and
   the values of a variant wait for pass 4, and so does a `string.format` template, whose fields ask something of their types (`LC2106`). Only for the
   libraries being checked: of a dependency, the others read the signatures, except for a run (10.1).
4. **Types and units:** wire by wire, in dependency order, with `Ty::Error` to stop cascades. That order is one graph for
   the whole function, walked with a queue, since a chain of lines is as long as the file. A structure is two steps, one
   before its body and one after. What is left in a cycle stays unknown, and pass 5 says why. A panel element adds nothing to that
   order (spec 10): one that is read says its type before the walk, by its name, its kind or its `default:`, and the wires of one that
   is never read are compared when the walk ends. So no wire of the diagram depends on the type of an element that its wires decide.
5. **Dataflow:** cycles of values, outputs bound once, carries, the values passed into structures (`LC4007`, counted in `passed_in.rs`
   as `labcraft-ir` builds them, and stopped a little past the limit), the terminals of the calls (`LC4008`, in `terminals.rs`,
   the same way). In a function with no error, the cycles that only the names close (spec 5.2), which the canonical order gives
   (`waits_in_cycles`); then the warnings of 7.5, 8.1 and 10.
6. **Panel, layout, icon:** kinds that the table of the kinds does not hold (13.2), their directions and arguments, elements declared twice or of the wrong direction, references to nodes, coordinates, the icon (R-14: grid,
   a validator of the SVG path syntax, a table of `accent` tokens). A `wire` entry is matched against the wires of the function, one per frame (spec 11): each
   value read, with the input it reaches, and for a value from outside a structure, one more wire per edge it crosses. The entries of a function wait for its
   errors, as the warnings of pass 5 do: a name with a mistake reads nothing. In `declare/body/sections.rs`, the icon in `sections/icon.rs`.

Types across files (`.lct` chains, `LC2017`) and calls between functions (`LC2016`) are walked with an
explicit stack. A function is checked against the signatures of the others, never by following a call.

**Concurrent access (8.1)** gives one warning per resource, not one per pair. Sort the nodes that receive
the resource in a topological order, and compare each with those that still stand before it. A path between
two nodes can only pass through nodes between them in that order, so in the plain case, where each node takes
the place of the one before, the searches of one resource cover disjoint windows: linear in total. A node takes
the place of what it reaches only if it is the same part and every arm that holds the node also holds the other, since
"does not count" does not carry over: two nodes in different arms of a `match` or `handle` never run together (8.1), and
`bench.dmm` and `bench.source` are apart, while `bench` overlaps both. So what stands in an arm does not hide what stands
before the structure, and a part does not hide the whole. What stays is not searched again: what reaches the last node it
reached reaches this one, when that node reaches this one. A budget caps the total work across resources, so that many resources cannot make it
quadratic again: beyond it, a warning less. A value follows at most sixteen resources, for the same reason, and
beyond that the written order chooses which. Pass 5 has its own graph, in `declare/body/flow.rs`, since an order
wire counts there and not for types. Its warnings wait for the errors of the function, one of which can be their cause.

**Signatures of the primitives** (`core`, `string`, `array`, `errors`, `time`, `ui`, `bytes`) live here as data,
in the form of appendix A, with a rule attached where a signature cannot say it all: the units of `mul`,
the template of `string.format`, the variadic `errors.merge`. A test compares this table with appendix A, types included.
`runtime` depends on `check` and tests that each signature has a body. The bodies
stay in `runtime`, as the roadmap says.

**Last resort.** `check` is one call over a library, so it runs each function under `catch_unwind`: a
panic is a bug, reported as `LC0099` on that function while the others go on. Pass 2 does the same for each
declaration, a type included, and pass 3 for each body; what pass 2 walks across declarations has no such net yet. `format` is covered per file
by the app. The release profile keeps `panic = "unwind"`. WASM traps instead, so the web viewer runs
this work in a worker that it can restart (scenario 6, point 5).

## 6. `labcraft-cli` and `libs/embedded`

The app holds the arguments, walking folders (32 levels, 100,000 files, no symbolic links), reading
files, atomic writes, and turning a `Report` into text or JSON. Nothing else: the logic stays in the
crates, where WASM reaches it.

- **Libraries:** implements `Libraries` by the rules of cli.md, section 3.
- **`libs/embedded`** (`labcraft-libs`) is a small crate outside `crates/` that embeds the files of
  `libs/` at build time. Apps and test harnesses depend on it, including WASM, where `wrong-input-type`
  needs `scpi`; no crate of `crates/` does.
- **Arguments:** by hand, like `gridcraft-cli` and `solidcraft-cli`, with no parsing crate.
- **A report as text** (`docs/cli.md`, 4.1) is `labcraft_types::printed`, which the desktop and web viewers show the
  same way.
- **Writing a file:** through `craft-atomic` (`craft-libs`), the suite's crash-safe save: a crash leaves
  the old file or the new one. It also keeps a symbolic link a link. A read-only file is refused before it is
  called, since on Windows its rename retries for most of a second. A crash can leave its staging file next to the program, named `.name.pid-n.craft_tmp`, which no
  walk reads.
- **The work** runs on a thread of `format::STACK_SIZE`. A panic on one file is a bug, reported as `LC0099` on
  that file while the others go on; a hook keeps it out of stderr, which is for wrong usage alone.
- **The walk**, the check of folders and the formatting of files live in `engine`, over its
  `Workspace` (section 10.8), and the app gives it the disk (`labcraft_cli::disk::Disk`): `std::fs`, and writes through
  `craft-atomic`. `check` and `fmt` call `engine::folders::check_folders` and `engine::fmt::format_paths`, the code behind
  the commands `library.check` and `file.format`, not the commands themselves: the command line takes folders and files
  anywhere on the disk, named from the current folder, which a command never reaches (commands.md, section 2).
- **The bound of a result** (commands.md 2) is kept by each command for its own lists, then by `Session::execute`,
  which cuts what still passes 4 MiB as section 5 of commands.md cuts a value, and marks it `truncated`
  (`engine::bound`): the small fields of the top level (the schema, the status, the summary, the counts) are kept whole
  first, then the large ones take what is left.

## 7. `xtask` and the workspace

As in SolidCraft and GridCraft: edition 2024, resolver 3, `rust-version` 1.95, licence
`MIT OR Apache-2.0`, shared lints and profiles at the root, and their `rustfmt.toml`. A folder
`crates/format` holds the package `labcraft-format`; this document and the table of layers use the
short names, as theirs do. As in GridCraft, `clippy.toml` refuses `Instant::now` and
`SystemTime::now`, which trap in WASM.

```toml
[workspace.lints.rust]
unsafe_code = "forbid"

[workspace.lints.clippy]
dbg_macro = "warn"
todo = "warn"
```

Every production crate root carries the same line as theirs, with two additions, and `clippy.toml`
allows these in tests:

```rust
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo,
        clippy::unreachable, clippy::indexing_slicing, clippy::string_slice)]
#![forbid(unsafe_code)]
```

`indexing_slicing` and `string_slice` make the shared rule "`get()`, not `[i]`, on input-derived values"
a check of the compiler: our input is hostile by scenario 4, a lexer is where a slice panics on a
character boundary, and these crates hold little numerical code.

| `cargo xtask` | Checks |
|---|---|
| `ci` | The whole gate: `lint`, `stack`, `test`, `bounds` and `wasm`, in that order, stopping at the first failure. Everything below but `fast`, `setup`, `figures`, `frames`, `unicode`, `fuzz-licences`, `pr-body`, `release-notes`, `notices`, `web`, `web-smoke` and `web-serve`. The workflow `checks` runs these parts in jobs of their own, side by side (section 8). Under Windows `test`, `fast` and `wasm` run without `RUSTC_WRAPPER` (sccache), and say so when it was set: through a wrapper, some command lines go over the limit of Windows |
| `fast` | For a branch, once before a push, when `ci` does not fit the machine: `lint`, then the tests of each crate that owns a changed file, in one command (`-p A -p B`), through `cargo-nextest` and with the test-group `clock` last, then the doctests, as `test` does. The files are those that `ci --changed` takes, a file renamed under both names, and the folder of a crate comes from `cargo metadata`; a branch that changes only prose gets what `ci --changed` runs for it. Every part goes to the end, and the command says which failed. It lists the files that are code and that no crate owns (an example, `Cargo.lock`), and names what it leaves to GitHub: the tests of the crates that depend on those that changed, `stack`, `bounds` and `wasm`. `fast --list` prints the files, the crates and the commands, and runs nothing |
| `setup` | Not a check: installs what `ci` needs beyond the toolchain of `rust-toolchain.toml` and is missing, the target `wasm32-unknown-unknown` and `wasm-bindgen-test-runner` at the version of `wasm-bindgen` in `Cargo.lock` (`cargo install --locked`), printing each command before it runs it; then reports Python (for `hooks`) and `cargo-nextest`, which it does not install, and fails on Windows when a folder of the path of the repository starts with `x` or `u`, which the WASM test runner writes raw into JavaScript, where it reads as an escape |
| `lint` | `cargo fmt --check`, then `layers`, `licences`, `libs`, `codes`, `commands`, `assets`, `clean-room`, `docs` and `packaging` below, then `clippy -D warnings` |
| `test` | The tests of the workspace: through `cargo-nextest` when it is installed, which runs the test binaries side by side (but the tests that `.config/nextest.toml` runs alone), in two runs: every test but the test-group `clock`, then that group, last and alone (section 11.6); then the doctests, which nextest does not run; through `cargo test` otherwise, so that the gate needs no other tool. The runs before the doctests all go to the end, and the command says which failed. Our crates are built with `opt-level = 1` there (`[profile.test]` of `Cargo.toml`) |
| `stack` | `tests/stack.rs` of `format`, `check` and `ir` at `opt-level = 0`, since an optimized build takes far less stack. At the ceiling of nesting, `format` and `check` each take at most half of `STACK_SIZE` (section 4), and the figures are printed; `ir` lowers within `STACK_SIZE` (section 10.2) |
| `layers` | A crate depends only on lower layers, and directly on no UI toolkit below L7, from `cargo metadata` and a table, as in GridCraft. A crate missing from the table is an error |
| `licences` | No GPL, LGPL or AGPL dependency (D-23), on any platform, tests and tools included; a licence that cannot be read is an error. Refusing is ours: SolidCraft's command of that name lists the licences for a release |
| `libs` | No crate of `crates/` depends on `libs/` (`libs/embedded`, and the native crates of libraries such as `libs/visa`), nor on a native crate of `examples/` (`examples/results_log`); and no source file of `crates/` embeds a file of `libs/` or `examples/` (`include_str!`, `include_bytes!`), but `crates/check/src/primitive_blocks.rs`, the files of `libs/core`, `libs/string`, `libs/errors`, `libs/queue`, `libs/notifier`, `libs/array`, `libs/time`, `libs/ui` and `libs/bytes`: the blocks of the primitives (spec A.1, A.2, A.5), which are no library and which every drawing needs, in WASM too |
| `codes` | `Code` equals the tables of cli.md, section 5; the codes of each native library equal the table of its document (section 10.6) |
| `commands` | The registry of `engine` equals the tables of commands.md, section 6, and no two ids give one MCP tool name (section 10.8) |
| `bounds` | `fmt` of each file of scenario 4, and `check` of a folder that holds only that file, take at most 2 s and 512 MB, the library of 100,000 files at most 60 s: the corpora, and files built to cost the most just under the limit of size (section 8); `run.start` of programs built to cost the most up to a default limit of the run, 2 s and 512 MB, 4 s when the trace reaches its bound, `--max-memory` and 30 % when the run fills its memory (10.11). In release, each case in a process of its own; the memory on Linux only |
| `wasm` | `format`, `check`, `trace` and `ir` build for `wasm32-unknown-unknown`, and pass the corpora there, at `opt-level = 0`, on the call stack of V8 in a worker (section 4); some test must have run. The deterministic part of `runtime`, and `engine` without runs build there too (section 10), and so do `diagram`, `editor` and `labcraft-web`, whose library passes its tests there (section 11.5) |
| `web` | Clippy of `labcraft-web` for WASM, then `trunk build --release` into `target/web` (section 11.5). Not part of `ci`, which needs no Trunk: the job `web` runs it |
| `web-smoke` | `target/web` in headless Chrome: the page draws a function, traps its worker, and a new one draws again; then scenario 8 of [acceptance-m1.md](acceptance-m1.md): it edits, undoes and redoes, sets a setting of the user and one of the project, posts the zip of `Download`, which is unpacked and checked, opens that zip, and loads again with the setting of the user (section 11.5). Not part of `ci`, which needs no browser: the job `web` runs it |
| `web-serve` | Not a check: serves `target/web` on the loopback, to try the viewer in a browser |
| `frames` | Not a check: writes the function of 1,000 nodes and 2,000 wires of `bounds` into `target/frames/`, builds `labcraft` in release, and opens it there with `LABCRAFT_FRAMES` (cli.md 8), to see 60 frames/s by hand before a tag (section 11.6) |
| `assets` | Every file of `assets/`, and every file that `unicode` writes, has its line in `ATTRIBUTION.md`, and every file that it names exists |
| `clean-room` | No LabVIEW file (D-23): no file that git tracks, or would add (untracked and not ignored), ends with an extension of `.ignore`, in any case. In `lint`, so the job `lint` refuses such a pull request even when it changes only prose; the hook of `.claude/hooks/` protects Claude Code alone. A test keeps its list, `.ignore` and the hook's in step |
| `docs` | A document says what is true today: no date `YYYY-MM-DD`, `Last updated` nor `decision of the owner`, outside a code block or a code span, in the files of `docs/` itself, but `decisions.md` and `acceptance-*.md`, which are a history. A date that is a name, such as a revision of a protocol, goes in a code span |
| `packaging` | Every `.xml` and `.wxs` file of `packaging/` that git tracks or would add is well-formed XML, read with `roxmltree` (MIT or Apache-2.0), so that the WiX source of the MSI and the configurations of SignPath are read before a run of `release`; no such file is an error. Its scripts of PowerShell are parsed by the job `lint`, since Rust has no parser of PowerShell (section 8) |
| `hooks` | The Python tests of the hooks of the agents (`.claude/hooks/`), with the standard library only: the interpreter is `python`, then `python3`, and a missing interpreter is an error that says so. Prints `ok` or `FAIL` and the output of a failure. Not part of `ci`, which needs no Python: the job `lint` of the workflow `checks` runs it. The code blocks of the spec and of `skills/`, and the programs of `examples/`, `libs/` and `docs/rfc/`, are checked by tests of `ci` (`doc_blocks.rs` of `format`, `check.rs`, `fmt.rs` and `corpora.rs` of `labcraft-cli`) |
| `figures` | Not a check: the size of each function of `examples/`, the zoom at which it fits in the canvas of the window, and the figure of stability (section 11.6), in Markdown on standard output, which the workflow `checks` adds to its summary. Not part of `ci`. With `--against FILE`, it fails when a figure of stability is worse than in `FILE`, which the job `checks` gives as `tests/figures/m1-wires-840.md` (scenario 5 of [acceptance-m1.md](acceptance-m1.md), point 2) |
| `unicode` | Not a check: writes the tables of `types::text` and the test file of UAX #29 from the Unicode Character Database of spec 14.1, downloaded once into `target/` with `curl` and refused when a SHA-256 is not the one it pins (section 11.1). Not part of `ci`, which needs no network |
| `fuzz-licences` | The same as `licences`, for `fuzz/`, which is outside the workspace, and refuses a stale `fuzz/Cargo.lock`. Not part of `ci`: the job `fuzz` runs it (section 8) |
| `pr-body` | `pr-body FILE`: the description of a pull request in `FILE` holds every box of the checklist of `.github/pull_request_template.md`, read from the template, and ticks the two of the clean room, those that start `D-23:` and `No GPL` (`[x]` or `[X]`); the others may stay empty. A box of the description stands for one of the template when its text starts with what the box of the template states, its text without its final period nor a parenthesis that ends it (advice, such as the one that names `cargo xtask setup`), or its whole text for the two of the clean room, every run of spaces and line breaks as one space, so that a note may follow it. A box in an HTML comment or a fenced code block, which GitHub does not show, does not count. Under the heading `What a user sees`, the description has one sentence for the release note, or `Nothing.` when nothing changes for a user, with a reason or not (`Nothing: a test changes.`); empty, or the comment of the template left alone, fails. Not part of `ci`, which has no description: the workflow `pr-body` runs it (section 8) |
| `release-notes` | `release-notes [TAG]`: what the pull requests merged since `TAG`, by default the last tag `v*` before the commit checked out, say under `What a user sees`, in Markdown on the standard output. Those that say nothing of it come apart, to look at one by one, then those that say `Nothing`. The commits give the numbers, and `gh` the descriptions as they are now, so a sentence corrected on GitHub after the merge counts. Not part of `ci`: it needs the network and `gh` signed in |
| `notices` | Not a check: `notices TARGET OUT` writes into `OUT` the licences of the crates built into the binaries of a release for `TARGET`, from `cargo metadata` filtered for it, ours left out, each text once. Not part of `ci`: the workflow `release` runs it (section 8) |

**Dependencies** of the crates, kept few and permissive: `unicode-normalization` (R-20),
`unicode-properties` (the Unicode categories of 14.1), `serde` and `serde_json` (reports), `toml` (manifests of libraries),
`thiserror` for the error type of a crate, where a function can fail on something other than the program,
such as a file that cannot be written (the versions the Craft apps use). `serde` is optional in `diagram`, behind its feature
`serde`, and `postcard` (MIT or Apache-2.0) carries a drawing from the worker of the web viewer to its page (section 11.5). In tests: `wasm-bindgen-test`,
`cargo-fuzz`.

**From the suite.** `craft-atomic`, from [`craft-libs`](https://github.com/storytold/craft-libs)
(MIT or Apache-2.0), pinned to a revision as the apps do, is the only shared crate that `labcraft-cli` needs to write files. The window takes the others that
serve it (section 12.7), `craft-i18n` for its texts among them. Messages of the tool stay in
English (D-21). The reusable workflows of
[`craft-common-actions`](https://github.com/storytold/craft-common-actions) (`gate`, `supply-chain`,
`release`) are not used. A release goes through a workflow of our own, `release` (section 8), with an installer for Windows, an MSI, signed from the first
release after its certificate arrives (section 8; the theme Distribution in [roadmap.md](roadmap.md)). `gate` is not adopted for now: it
follows the `main` branch of another organization, and its job name would replace `checks`, the
check required on `main`. Our jobs take the same steps, split into parts that run side by side (section 8), with
their actions pinned by commit.

**Where `craft-libs` comes from.** Every crate of `craft-libs` comes from upstream,
[`storytold/craft-libs`](https://github.com/storytold/craft-libs), pinned to one revision for all of them
(`Cargo.toml`), so that no crate is built twice; the forks of egui (section 11.4) and winit, and the copy of `linesweeper` that
`craft-svg` needs, move with it, by `[patch.crates-io]`. LabCraft takes
the crates it uses directly (`craft-ui-contract`, `craft-ui-shell`, `craft-ui-panels`, `craft-ui-patterns`,
`craft-ui-widgets`, `craft-menu`, `craft-keymap`…), not the facades `craft-ui` and `craft`; the facade `craft-ui`, and
`craft-cloud-ui` with it, still come in through `craft-menu`, which depends on it. The revision moves to upstream `main`
once per release, in a pull request of its own (#463). Between two moves no change of ours goes into `craft-libs`: what
LabCraft needs goes to upstream as a pull request from its own branch of upstream `main`, nothing here waits on its
merge, and the next move takes it. Our fork, [`corail-labs/craft-libs`](https://github.com/corail-labs/craft-libs),
stays for an urgent fix only. D-03 is unchanged (egui and `craft-libs`).

## 8. Tests

A crate is tested on its own first: the corpora need no CLI to reach `format` and `check`, and the
harness runs natively and in WASM. It lives in `tests/harness`, outside `crates/`, and embeds the corpora
and `libs/embedded`. `forbid(unsafe_code)` holds there too: what `wasm_bindgen_test` expands to needs no
exception.

| What | Where | Scenario |
|---|---|---|
| Unit tests: units, lexer, each rule and comment slot of 5.2 | in each crate | |
| Maximum nesting: parse, `Drop`, `Clone`, `Eq`, `canonicalize`, `write`: bytes per level, with the stack of each host | `format` tests, `tests/harness` | 4 |
| `type-errors` and stored `hostile`, compared with their reports; Truncation and Nesting | `tests/harness`, native and WASM | 2, 4 |
| Every canonical file written back byte for byte; `fmt(fmt(f)) = fmt(f)`; model unchanged | `format` tests, `tests/harness` | 5 |
| Exit codes, paths, walking, JSON, atomic writes, the generated families | `apps/labcraft-cli/tests` | 4 |
| `examples/`, `docs/rfc/`, `docs/help/`, `libs/` clean under `check` and `fmt --check` | `apps/labcraft-cli/tests` | |
| Time and memory of `fmt`, `check`, the drawing of `diagram` (11.6) and runs (10.11), in release: `cargo xtask bounds` | `tests/harness/tests/bounds.rs` | 4 |
| Fuzzing the parser, `check`, the round trip and `diagram` | `fuzz/` | 4 |

`cargo fuzz` needs Rust nightly and works poorly on Windows, so `fuzz/` stays out of the workspace: the
product builds and ships on stable, and a separate CI job fuzzes on Linux with a pinned nightly. That job is
the workflow `fuzz`, next to `checks`, which knows nothing of it and stays the only check GitHub requires on
`main`; a red `fuzz` still stops the merge unless a maintainer decides otherwise for that pull request. It builds
the targets once, then runs them side by side, one per CPU of the runner. Like the jobs of `checks`, it keeps a
cache of its own, which only `main` saves. Its job `long`, started by hand, runs the long fuzzing of one target before a
tag, spread over the CPUs of the runner (`fuzz/README.md`).
`fuzz/README.md` says how to run a target and what becomes of a crash.

The workflow `checks` runs the parts of `cargo xtask ci` side by side, one job each: `lint` (`actionlint` on every
workflow, any finding an error, at a version pinned with the SHA-256 of its archive, and so is the `shellcheck` it gives
to each `run:` step (without pyflakes), so that the findings are those of these versions alone; the parser of
PowerShell on every `.ps1` of `packaging/`, through
`.github/scripts/parse-powershell.ps1`; then `cargo xtask hooks`, the tests of `relay/` with Node.js, and `cargo xtask lint`), `stack` (`cargo xtask stack`), `test` (`cargo xtask test`, with `cargo-nextest`) and `release`
(`bounds`, `wasm` and the figures of the viewer) and `web` (`cargo xtask web` and `web-smoke`, which keeps the site
built to download, section 11.5). A last job, `checks`, passes only when the five passed, or were skipped for prose (below). It runs
even when one of them failed or was cancelled, since GitHub counts a skipped required check as passed, and it is
the only check GitHub requires on `main`. Each job but `stack` and `windows-stack` keeps a cache of its own, which only `main` saves and pull
requests restore. `test` and `windows` build without the line tables of `[profile.dev]`, which makes them faster: a
backtrace there has no line, but a panic still says where it is. Past the 10 GB that GitHub keeps for a repository, it removes the caches used least recently,
which are the older ones. `rust-toolchain.toml` pins the version of Rust,
for CI and for every machine: a new stable must not empty the caches or bring new lints of clippy by itself, so
it changes in a pull request of its own.

The workflow `checks` also has a job `windows`, which runs the tests of `labcraft-cli`, `labcraft-libs` and `labcraft` with
`cargo-nextest` (the test-group `clock` last, then the doctests, as `cargo xtask test` does; section 11.6), and a job
`windows-stack`, which runs `cargo xtask stack`: paths, walking folders, atomic writes and the stack taken differ there,
and the crates are the same. GitHub requires neither, and a red one stops the merge in the same way.

A pull request that changes only prose skips `stack`, `test`, `release`, `web`, `windows`, `windows-stack` and `fuzz`; `lint` always runs,
since it checks the documents too, and so does every job on `main`. A first job, `changes`, in each of the two
workflows, decides with `.github/scripts/code-changed.sh`, from the files of the merge commit against the base: a
changed file is prose when it is a Markdown file at the root, directly in `docs/`, in `.claude/agents/` or
anywhere under `.claude/skills/` (the `*` of the pattern crosses `/`), or a file of `docs/images/` or `design/`,
and no string of the Rust code of `crates/`, `apps/`, `fuzz/` or `tests/` names it (the tests read the spec,
`docs/cli.md`, `docs/visual-notation.md` and
`docs/diagram-editing.md`): a file of the root or of `docs/` is named when a string ends with
its name, a file of `.claude/` when a string holds its whole path or starts with `.claude`; a mention in a comment
does not count, and `.claude/README.md` and `.claude/skills/README.md` stay code, since neither sits in a
subfolder. A template of GitHub (`.github/ISSUE_TEMPLATE/`, `.github/pull_request_template.md`) is prose with no
test of the strings: GitHub reads it, and `cargo xtask pr-body` the checklist and the headings of the second, in a workflow that runs on
every pull request (below). Every other file is code. For `fuzz` the test of the strings is left out, since the fuzz targets read no
document of `docs/` apart from `docs/rfc/`: a document that a test reads is prose for it (the script takes the name of
its workflow, `checks` or `fuzz`). The job `checks` then accepts a skipped part only when `changes` passed and said prose.

The workflow `pr-body` runs `cargo xtask pr-body` on the description of every pull request, when it is opened,
reopened, pushed to or its description edited, with the right to read the contents only. The description is text that
anyone writes: it comes through an environment variable into a file, never into the script. The job restores the
cache of `lint`, the dependencies of xtask built, and saves none. Like `checks`, it runs the code and reads the template
of the pull request itself: a reminder, not a barrier, so a pull request that changes `xtask/src/pr_body.rs` or the
template is read for that too. GitHub does not require it, and a red one stops the merge as a red
`windows` does.

The workflow `release` runs on a tag `v<version>`, which must name the version of `Cargo.toml`, have its note in
`docs/releases/` and be on a commit of `main` (this catches a mistake: a tag runs the workflow of its own commit). It builds `labcraft-cli` and `labcraft` in release for Linux x64 (on Ubuntu 22.04, for an older
glibc), Windows x64 (the C runtime linked in) and macOS, Apple Silicon and Intel (both on an Apple Silicon runner).
Each archive holds the binaries, our licences and `ATTRIBUTION.md` with the licences it names, the examples, the
simulated instruments of `visa`, and `THIRD-PARTY-LICENSES.txt`: `cargo xtask notices` writes there the licences of
the crates built in for that target, those that the apps reach through normal dependencies, with the licence files
each ships, and the faces that `craft-ui` embeds from a build dependency with the licences of those faces. A copy of the archive is tried as the note says: `check` of the examples, the run of `check_voltage`, its
trace, the run of `first_bench`, `labcraft --version`. Then `labcraft` opens its window on `examples/first_bench.lcf`
with `LABCRAFT_FRAMES` (cli.md 8), and the job fails unless stderr gets the figures of the motion over the function
before the process ends and within 3 minutes; the figures are not judged, most runners drawing in software. On Linux
the window opens on a virtual display (Xvfb), with Vulkan in software. The web viewer is built and tried as in the job `web`, and zipped with the same
notices. The last job, for a tag pushed only, makes a draft release with the archives and their `SHA256SUMS`, marked
pre-release when the version has a suffix, and stops when a release of the tag exists already; a maintainer reads the
draft and publishes it. A pull request that changes the workflow, a note or `packaging/` runs
it without the release, and so does a run by hand; GitHub does not require it, and a red one stops the merge, as a
red `windows` does.

On Windows the job also builds an MSI, `labcraft-<version>-windows-x64.msi`, with WiX from the folder of the archive
(`packaging/windows/labcraft.wxs`), so that both hold the same files; it goes in the draft and in `SHA256SUMS` with the
archives, also as `labcraft-windows-x64.msi`, a name that does not change with the version, for a link or an update
(#331). Its version is that of `Cargo.toml` without its suffix, since Windows Installer reads three numbers. It
installs per machine in `Program Files\LabCraft`, with a Start menu shortcut to `labcraft` and the folder in the
`PATH` of the system, for `labcraft-cli`; it registers the types `.lcf` ("LabCraft function") and `.lct` ("LabCraft
type"), opened by `labcraft.exe -- "%1"` with the icon of the program (cli.md 8, `FILE`), and the App Paths of
`labcraft.exe`, so that Win+R `labcraft` starts it (#332); its upgrade code never changes, so that a later version replaces an earlier
one, and the same version replaces itself; a file in use never restarts the
machine. The icon of the program is the filled icon of the logo, `assets/brand/labcraft.ico`: `apps/labcraft/build.rs`
puts it in `labcraft.exe` with its version, which the shortcut and the two types show, and the MSI gives it to the
program in the list of installed apps (`ARPPRODUCTICON`). A build without a resource compiler only warns; the job sets
`LABCRAFT_REQUIRE_ICON`, so that a release never ships an exe without its icon. `wix build` and `wix msi validate` treat a warning as an error, but ICE61, which that replacement brings. `packaging/windows/try-msi.ps1` tries it on the runner: installed silently,
`labcraft-cli version`, `check` of the installed examples and `labcraft --version` from the installed folder, the
`PATH`, the shortcut, the two types and the App Paths, then uninstalled, leaving none of them.

The binaries are not signed for the platforms yet. Windows is signed through SignPath (#255), on a tag pushed only,
once the repository has the secret `SIGNPATH_API_TOKEN` and the variable `SIGNPATH_ORGANIZATION_ID`: the job sends
`labcraft.exe` and `labcraft-cli.exe` first (artifact configuration `binaries` of the project `labcraft`, policy
`release-signing`), so that the archive and the MSI are made from the signed binaries, then the MSI (configuration
`msi`). The two configurations are kept in `packaging/windows/signpath/`, changed there first and pasted into
SignPath; each request waits up to an hour for a maintainer to approve it there. The step `Signatures` reads the three files with `Get-AuthenticodeSignature`: `Valid` when signing ran,
`NotSigned` otherwise, and fails on anything else. Without the secret (a fork, a pull request, a run by hand, until
the certificate arrives) the steps of signing are skipped. macOS comes later (the theme Distribution in
[roadmap.md](roadmap.md)).

To release: the version in `Cargo.toml` (and both `Cargo.lock`), without its `-dev`, the note `docs/releases/v<version>.md`, written
from what `cargo xtask release-notes` lists (section 7), merged through a pull request; then, on a maintainer's word, the annotated tag on the merge commit, pushed; then a maintainer
publishes the draft. Right after the tag, a pull request sets the version of `main` to the next one with `-dev`
(`0.9.0-dev` after `v0.8.0`), so that a build of `main` never calls itself the release.

## 10. Running and agents

How a program runs, and how an agent reaches it: the crates `ir`, `runtime`, `engine` and `mcp`, the native crates of the
libraries, and what `check` and `labcraft-cli` do for them. The
contract is elsewhere: [spec](language-spec-v0.md) 8 and 10, [`run`](cli.md) (section 6), the
[command catalog](commands.md), the [MCP server](mcp.md), [`visa`](../libs/visa/README.md) and its
[simulation](../libs/visa/simulation.md), [acceptance scenarios 1, 3, 4](acceptance-m0.md).

```text
apps/labcraft-cli ──> mcp ──> engine ──> runtime ──> ir ──> check ──> format ──> graph ──> types
       │                                    ├──> trace
       ├──> libs/visa (labcraft-visa) ──────┤
       ├──> examples/results_log ───────────┘
       └──> libs/embedded
```

| Layer | Crate | What it holds |
|---|---|---|
| L1 | `trace` | The events of `labcraft-trace/1`, the JSON form of values with its bounded writer (commands.md 5), the bounded reader of the trace; shared with the drawing (section 11) |
| L4 | `ir` | The dataflow IR: [ir.md](ir.md) |
| L5 | `runtime` | Values, the scheduler, the interpreter, the primitives, the interface of a native library, the report of a run |
| L6 | `engine` | The session, the registry of commands, runs as tasks |
| L6 | `labcraft-visa`, `labcraft-results-log`, `labcraft-net`, `labcraft-serial`, `labcraft-console`, `labcraft-file` | The native crates of the libraries `visa`, `results_log`, `net`, `serial`, `console` and `file` |
| L7 | `mcp` | The MCP server over stdio, made from the registry |

**A native crate lives beside the declarations it gives bodies to**: `labcraft-visa` in `libs/visa/`,
`labcraft-results-log` in `examples/results_log/`. A library is its `.lcf` files and, when it has native functions,
its crate (spec 4.1: a Rust crate linked into the application). Each depends on `runtime` and below, and no crate of
`crates/` depends on it (`cargo xtask libs`): the apps and the test harness link them and give them to the session.
`xtask layers` places them at L6, beside `engine`, which does not see them.

### 10.1 What `check` gives a run

`check` judges files; a run also needs what it found, in a form that lowering can read. So `check` has an interface
for runs:

```rust
pub fn check_for_run(root: LibrarySource, libraries: &dyn Libraries, names: &mut Interner, limits: &Limits) -> Checked;
impl Checked {
    pub fn function_named(&self, path: &str, names: &Interner) -> Option<usize>;  // `dmm_driver.measure`, from the root
    pub fn reach(&self, function: usize) -> Reach;                                 // by index in `files`
    pub fn counts_of(&self, file: usize) -> FileCounts;                            // its errors and warnings, complete
}
pub struct Reach { functions: Vec<u32>, types: Vec<u32>, unresolved: Vec<Unresolved> }  // `refuses(&checked, deny_warnings)`
```

- **The bodies of every library the folder uses**, those of `scpi` and of a `--lib-path` folder included, are resolved
  and typed as the folder given is; `check` alone reads them for their signatures. What such a body says goes to
  `Checked::bodies`, one report for all of them, bounded as one, so the report is the one `check` gives, and a run says
  it only of what it reaches (cli.md 6.1). `Checked::files` then holds the files of every library, each with its
  `library`, and `for_run` says so.
- **What a run reaches**, by a work list: the functions it calls and names as references, in every library, and the
  `.lct` files of the types they use, down through fields, items and variants. An error in one of them refuses the run,
  and so does a warning in one of the folder given under `--deny-warnings`; a warning of a dependency never does.
  **One error gives one diagnostic**, so what a reached file leans on can be broken with no word of its own: a name that
  a file that did not read may declare (a call, a function reference, a construction, a variant), or a value whose type
  an error left unknown, such as a struct with a field of an unknown type. Wherever passes 3 and 4 stay silent for that
  reason, they mark the file (`Resolved::leans_elsewhere`); `Reach::unresolved` names it, with the calls that bind to
  nothing, the values left without a type, and as a net under all of these the types that hold the error type (`[Place]`
  with a `Place` that has an error); the run is refused, and the cause has its diagnostic elsewhere. The counts
  of each file (`CheckedFile::counts`) come from `Report::counts_of`, complete whatever the lists keep, and are added up
  once, when `check` ends.
- **Limits:** a run of the CLI reaches a file of the folder given through a `--lib-path` copy of it as that dependency,
  whose warnings `Reach::refuses` counts as those of the folder, by the name the file is shown with. When
  `Checked::bodies` lists fewer diagnostics than it counts, those of a reached file may be among the ones it left out:
  the run is refused all the same, by the counts.
- **What the manifests say**, normalized and in their order, in each `DeclaredLibrary`: `always`, `atomic` (spec 8.1), `resources`, `private` (spec 4.4), `categories`; and `file`
  for each function, `type_files` for each type, by index in `Checked::files`. The **defaults** of inputs are the
  operands of the signatures, typed in `Resolved`; those of outputs are the defaults of their types (spec 7.2).
- **The table of primitive signatures** is public (`check::primitives`), with the value of each default: `none`, `0`,
  `""`, and `…` for the `length` of `array.slice`, which reaches the end of the array and is no constant. `runtime`
  tests its bodies against it.
- **The canonical order of every body**, in one walk: `format::canonical_order` called body by body is not linear
  in a function nested deep, so `format::canonical_orders` gives them all from the walk that finds them, by the id of
  the statement or arm that holds each body, in `CheckedFile::orders`.

### 10.2 `ir` (L4)

[ir.md](ir.md) defines it: a program as regions of nodes, the nodes of the diagram, each
region reading only its arguments, every node with its origin and its canonical position, every value typed. It is
written to last: the interpreter, the trace, the debugger (M5) and the linear IR (M6) build on it.

```rust
pub fn lower(checked: &Checked, start: usize, names: &mut Interner) -> Result<Program, LowerError>;  // LowerError: LC8004
pub fn verify(program: &Program) -> Vec<Violation>;
pub fn print(program: &Program, names: &Interner) -> String;     // print_function: one of them, for a snapshot
pub fn apply_scale(value: f64, scale: &Scale, single: bool) -> f64;  // the conversions of 3.3, for the runtime too
```

- **Lowering** takes the `Checked` of a run that is not refused (10.1) and the file of the function to run, and
  lowers it, then each function it names, through a work list; the signature of a callee, with its defaults, is made
  when it is first named. A function is walked once to find its shape (its bodies, where each value is defined, the
  lines that make no node, the values each structure passes in, the orders of `after:`), then its bodies are lowered
  innermost first. Nothing recurses on the nesting of bodies; a constant and a type recurse, as `check` does, on the
  stack of the host. `crates/ir/tests/stack.rs` lowers loops, `match` and an array constant nested to `MAX_NESTING`.
- **What it adds to `check` and `types`**, for it: `Resolved::outputs_of` and the type of `_` targets (section 5);
  `check::unit_of`, `check::read_escapes` and `check::template_fields`, so that a unit, a text and the order of the
  fields of a template are read as `check` reads them; `Unit::scale_ratio` and `Unit::offset`, the integers and the
  offsets of spec 3.3.
- **Tests:** a test per construct and per kind of node in `crates/ir/src/tests.rs`, their expected text written by hand;
  the snapshots of every function of `examples/`, `libs/` and `docs/rfc/` in `tests/harness/snapshots/ir/`, natively
  and in WASM, with `ir::verify` on each.

### 10.3 Values

A run-time value is one enum, `runtime::Value`: booleans, the integers, floats and complex numbers of 3.1, `string`,
`bytes`, arrays, structs, variants, `error`, a `duration` in whole nanoseconds (spec 3.1, Q-2), a `timestamp`, a
function reference, and a **handle** for an opaque type (the library that made it and its number there). Arrays,
strings, structs and variants are behind an `Arc`, and a change works on a copy only when the value is shared
(`Arc::make_mut`): values never change once made (5.1, D-11), and a wire read by ten nodes is not copied ten times.

- **A number is kept in the unit of its type** (3.3), and converted on a wire as spec 3.3 says, one rounding where the
  ratio of the two units allows it, so that the interpreter, the WASM build and Cranelift give the same bits (D-10).
- **The logical size** of cli.md 6.2 is counted as values are made, not by asking the allocator, so a limit gives the
  same fault on every platform. A value counts once while some wire holds it: what it holds behind an `Arc` is counted
  by that `Arc`, once, however many wires share it. Each region that runs, each of its nodes, and each frame count too
  (cli.md 6.2), so that a `for parallel` over millions of elements reaches the limit as a fault
  rather than exhausting the memory of the process.
- **Operations are defined bit for bit**: the primitives of `core` use operations that IEEE 754 rounds correctly, and
  those it does not (`core.pow` with an integer exponent, for one) are written as a fixed sequence of such operations,
  rather than a function of the platform's library: `pow` by squaring, a complex magnitude as the larger part times
  `√(1 + r²)`, Smith's complex division (spec, appendix A.1). For `1.1^10`, CPython's `pow` gives `2.5937424601000023`
  and the squaring `2.593742460100002`, which is what every platform gives.
- **What it is in Rust:** an integer of each kind, `f32`, `f64`, a complex number as two of them; `String` and `Bytes`
  as `Arc<str>` and `Arc<[u8]>`; `Array(Arc<Items>)` for one dimension, whose items keep their logical size as they
  change, so that a push in a loop does not count the array again; `Grid` for an `[T; 2]` or more, its shape and its
  items row after row; `Struct`, `Variant`; `Error(Option<Arc<ErrorData>>)`, `none` being `None`; `Function(ConstId)`,
  since a reference is always a constant of the program; `Handle`; and `ToTheEnd`, the `length` of `array.slice` with no
  wire. `runtime::constant` gives each constant of the program its value, `runtime::read` what a wire delivers (its
  fields, then its conversion, by the steps that `ir` evaluates constants with: `ir::apply_scale`, `ir::nanoseconds`), and
  `runtime::Writer` its text (spec 5.4), with the number writers of `trace`, so that a report and `string.format` agree.
  The default of a `timestamp` is the origin of the clock, and that of a function type a reference that fails when called
  (spec 7.2, Q-21); that of a `queue<T>` or a `notifier<T>` is an invalid `Handle` (spec 7.2), and `ref<T>`,
  which Q-21 has not settled, has no value.

### 10.4 The scheduler

In `runtime::run`, for deterministic mode and real time. Every point of spec 8 (scenario 3) falls out of one design.

- **Each node that runs is a task**, and a structure is a task that starts the nodes of its region as their inputs
  arrive and waits for them. A task keeps its own context: the frames of its calls, the iterations of its loops, its
  **position** (spec 8: the positions of what contains it, each loop adding its iteration), kept as a link to the
  position of what contains it plus one index, so that a task costs the same at any depth. **Readiness is counted,
  not searched**: a node knows how many of its inputs are still missing, and the producer of a value decrements the
  count of each node that reads it. Searching the pending lines of a body each time a node ends would be quadratic in
  the size of a body.
- **Ready tasks** are kept by position in a binary heap: the first runs. With a schedule seed, they are kept in a plain
  list, one is drawn, then swapped with the last, so a draw costs one step; rebuilding a heap on each draw would be quadratic.
- **Time.** A task that takes time sleeps until a time on the clock of the run, in a heap of wake-ups. When no task is
  ready, the clock jumps to the next wake-up in deterministic mode, or the scheduler waits until then in real time. At
  one time, the settings of `--set` apply first, then the timeout, then the tasks (cli.md 6.2).
- **The times of `--timings`** (`run/timings.rs`, cli.md 6.7): the real clock is read before a node runs or goes on, after it, and after each
  region that ends with it, whose time is that of what holds the region. An instance keeps what is around its nodes, each call, structure and
  function once, and each time read is added to all of them, so that recursion counts once and a run that ends early needs nothing more. A run
  that does not ask for it makes none of this and reads no clock for it.
- **Real time** is the same scheduler on the real clock, which the `Control` gives (`real_ns`): it is read
  between two nodes, never back and never past the end of the clock, and what is due by then (the settings, the
  timeout, the sleepers whose time has come, the native calls whose work has ended, the settings of `run.set_element`)
  is taken before the next node, in that order. With no node ready, the scheduler waits on a `runtime::run::Wake` until
  the next time it knows of, or until it is woken: by the end of work on the pool, or by what reaches the run from
  outside (an abort, a second Ctrl-C, `run.set_element`, `run.status`), which the app wakes it for. A condition variable
  wakes on the tick of the system, 15.6 ms on Windows by default, which made each wait of 100 ms last about 113 ms: it
  waits until 16 ms before its time (`COARSE`), and a sleep of the high-resolution timer does the rest, so that a wake
  comes at most 16 ms late. Measured on Windows, debug build: two loops of 10 × 100 ms end in 1,005 to 1,009 ms.
  `time.now` gives the UTC time of the start, which the app's clock gives (`engine::Clock::utc_ns`), plus the clock of
  the run, which is monotonic, so that it never goes back when the system sets its time (spec 8). A run in real time has no limit of iterations, nodes or real time unless it is given one (cli.md 6.2).
- **One thread runs the diagram.** The scheduler and the nodes it runs share one thread: the interpreter is cheap, and
  a single thread keeps the order of spec 8 a fact of the code rather than of locks. What can block is a **native
  call** (a VISA read, a file): in real time its work (`Step::Blocking`, 10.6) runs on a thread of the pool, and
  its end comes back to the scheduler, which `Wake` wakes, so a call that waits for an instrument does not stop the
  other loops (D-12). **The pool** (`runtime::run::Pool`) is one per session of
  `engine`: its threads start when work comes and no thread is idle, at most 64 at once, and each ends after
  10 s without work. Work beyond that waits its turn, never a fault; work that a run abandons keeps its thread until it
  returns, and counts. A simulated instrument never blocks: what blocks is a real device or a file (10.6). In deterministic mode a simulated call does not block: it does its work at once and says how long it took,
  and its task sleeps that long, so the waits of parallel branches overlap and the run replays exactly; work that blocks
  runs at once on the thread of the run, as it does without threads. The two modes share all the code but the clock and
  where that work runs.
- **The locks of `atomic` functions** (spec 8.1, #374). The scheduler keeps a table of locks by
  handle (`Handle`: the library that made it and its number there, taken in the order of the name of the library, then
  of the number), each with the frame of the call that holds it and the queue of the tasks that wait for it, in the
  order they started to wait, and in the global order of spec 8 among those that started at one time: at its release the
  lock passes at once to the first, so that a replay is exact in deterministic mode and a loop that calls again at once
  does not starve a call that waits. A task knows the frames of its calls (above), so a lock that one of them holds is
  re-entrant for it, and a call that takes it again takes nothing. A call of an atomic function takes the locks of the
  handles that its inputs `holds` (ir.md 3) before its body starts, in the order of the handles; a native call that runs
  waits for those of its own that another branch holds or waits for, and takes them for its own length, so that it comes
  in its turn among the atomic calls. A frame that ends, by its end or by an error, releases what it took; an abort or a
  fault drops the table with the run, after the waits have ended (spec 8.2). **Cost:** a native call looks at its inputs
  only while the table holds a lock or a wait, so a run without an atomic call pays nothing; an atomic call walks what
  its inputs `holds` once, at its start, which costs as much as those values, as passing them did. **No deadlock to
  find** (spec 8.1): a body reaches only the handles its call holds or those it opens; a deterministic run in which
  tasks wait for a lock while none is ready and none sleeps is therefore a bug of the runtime, caught as the fault
  `LC8004`.
- **Running compute nodes on several threads**, D-12's blocks on a thread pool, comes when a program needs it. Nothing above stops it: the order of spec 8 binds deterministic mode, and a real-time run may run ready
  nodes side by side.
- **Calls are iterative.** A call is a frame on the heap, not a call of the interpreter on the stack: the depth limit
  (`LC8003`) is a count, and a deep recursion of the program cannot overflow the process. Every thread that runs a
  command or a run (the thread of a run, the thread of the session, the threads of the MCP server) has the stack of
  `format::STACK_SIZE`, like the other work of the app.
- **Stopping** (spec 8.2). Stop is the program's own: the scheduler does nothing special. An abort or a fault winds down
  the same way: no task starts; waits end at once; a native call in progress ends within the grace period, on the clock
  of the run, or is abandoned when the period ends and its resource reported as leaked; then each resource the run
  opened is released by its library. In real time the grace period waits on the real clock for the calls that sleep and
  the work on the pool, and a second Ctrl-C (`Control::grace_over`, which wakes it) ends it at once. An abort and a fault go through one
  function, so that neither releases a resource that a call still uses.
- **A panic** of a primitive or of a native body, on the thread of the run or on a thread of the pool, is caught there
  and ends the run with the fault `LC8004`, released as any fault is; the session goes on. The call whose library
  panicked ends there, its keys given back: the resources it was given are released with the others, not leaked.
- **Two clocks.** The app gives the runtime a `runtime::run::Control`: the real time, which `--max-real-time` bounds in
  deterministic mode and which is the clock of a run in real time, the waits of real time, an abort asked from outside,
  and the settings of `run.set_element`; the clock of a deterministic run is the runtime's own. The runtime never calls
  `Instant::now` itself, which `clippy.toml` refuses and which traps in WASM. So the scheduler in real time is tested
  without the real clock: a `Control` of the tests jumps to the time each wait waits for (`crates/runtime`, and scenario 3,
  point 2 in `tests/harness`), and only the corpus of runs (10.11) and the run in real time of the test of replay (14.5)
  wait on the real one.

### 10.5 The interpreter and the primitives

A frame holds the values of a region instance and the state of the panel of its call (spec 10: a `switch` holds, a
`button` is seen by one read). A node runs by its kind (ir.md, section 4), skips by its `Skip` (ir.md, section 5), and
checks the limits of cli.md 6.2 as it goes: iterations of a loop, nodes run, depth, memory, the real time of a
deterministic run. A limit reached is a fault at that node.

The primitives (`core`, `string`, `array`, `errors`, `time`, `ui`, `bytes`) have their bodies here, by the names of `check`'s
table of signatures; a test requires a body for every signature, and no body without one. A primitive that takes
simulated time (`time.wait`) is a native call of the runtime's own.

```rust
pub fn primitives::run(library: PrimitiveLibrary, name: &str, call: &mut Call, host: &mut dyn Host) -> Result<Outcome, Fault>;
pub enum Outcome { Done(Vec<Value>), Fail(Value), Wait(i64), Call { function: Value, inputs: Vec<Value> } }
pub trait Host { fn now(&mut self) -> i64; fn element(..); fn set_element(..); fn room(&self) -> u64; fn error(..) -> Value; }
pub fn outputs_on_error(env: Env, skip: &Skip, inputs: &[Value], failed: Option<Value>) -> Result<Vec<Value>, Fault>;
```

- **A body** reads its inputs in the order of ir.md, section 4, and its statics (units, categories, elements, the
  template). It gives its outputs; or fails with a new error, which the host makes, so that the error has the origin of its
  node; or, for `time.wait`, a wait on the clock of the run; or, for `core.call`, the function to run.
- **A node that fails gives the outputs of a node that skips** (spec 7.2): `outputs_on_error` passes through each input
  with the name and the type of an output (`ir::passes_through`), gives the others their default, and the `err` output the error received, else the new one. So
  `array.slice` and `array.set` that fail give their array unchanged.
- **What `err` cannot say is a fault** (`runtime::Fault`): `LC8008` for a value that its operation cannot take, a number
  that its type cannot hold first (spec 8.2, Q-25), `LC8005` when a body would build a value beyond the memory the host
  has left (`Host::room`, asked before `array.repeat`, `ramp`, `sort`, `reverse`, `concat`, `push`, `set`, `errors.merge` and the texts of `string`),
  `LC8004` for a bug. A change asks for what it adds when nothing else holds what it changes, which then changes in
  place, and for a whole copy when it is shared (D-11): the interpreter gives a body the last hold of a value it can.
- **An `[T; 2]`** is a `Grid`: `array.get` gives a row, and `array.set`, `push` and `concat` work on its rows and give an
  `[[T]]` (appendix A.2); a node of them that fails passes through the rows, in the type of its output.
- **The template of `string.format`** is read by `check::template_pieces`, so a field and its format are read as `check`
  judged them.
- **Tests:** in `crates/runtime/src/primitives/tests.rs`, each body against appendix A and the spec, the expected values
  worked out by hand or with Python's doubles; in `lowered.rs`, programs that go through `check` and `ir`, whose nodes a
  small walk runs through the bodies with the `Skip` that lowering built; in the harness, every constant of `examples/`,
  `libs/` and `docs/rfc/` is a value of its type that writes as text, and every primitive their nodes call has a body.
- **Limits:** the logical size is below what the process holds: `string.split` of 4 million commas counts 61 MB and
  takes 153 MB, `array.repeat(true, 50000000)` counts 810 MB and takes 1.1 GB (measured on Windows); a run under the default limit of 1 GiB may hold about 2.5 times that. `cargo xtask codes` checks section 5 of
  cli.md, not the codes of `run` (6.6) that `FaultCode` gives.

**`runtime::run`** runs `functions[0]` of a `Program` to its end and gives a `RunEnd`: the status of spec 8.2,
the outputs, the fault or the abort and where it was, the clock, the resources each with what its library says of it, the
commands of the instruments and the logs of the libraries, the settings of the panel and whether each applied. It is given
the `Checked` files, which name where an error was made, the native libraries of the run with what they judged of the
simulation file, the inputs, and the `Settings` of cli.md 6.2. A `Control` gives it the real time, which it never reads
itself, and an abort asked from outside; an `Observer` hears each `call`, each node that `ran` or skipped, each `arm` and
each `set`, which `runtime::trace` writes (10.7).

- **An instance of a region** holds a slot per argument and per output of its nodes, how many reads each still has, and
  how many nodes each node still waits for, from a plan made once per region. The last read of a wire takes its value, so
  that a body can change it in place (D-11). A structure, a call, a wait and a native call are tasks, which wait for
  their instances, the clock or their library.
- **An `always` node** that ran passes on the error it received on its `err` output (spec 7.2), whatever its library gave
  there.
- **After an abort or a fault** no node starts and waits end; the native calls in progress go on, until the grace period
  ends on the clock of the run; those still going are cancelled and their handles reported as leaked; then each handle the
  run received from a native call and that its library still says open is released.
- **A panic** of a primitive or of a library is caught where it happens and ends the run with `LC8004`.
- **Tests:** in `crates/runtime/src/run/tests.rs`, programs through `check`, `ir` and the run, with a library `bench` of
  the tests for native calls, keys, the grace period and leaks; in `tests/harness`, the six points of scenario 3 on
  `two_benches` with `visa`, `scpi` and the simulation files of `libs/visa/sim/`, the times and the counts worked out by
  hand. The trace, the report and the corpus of runs: 10.7 and 10.11.

### 10.6 Native libraries

The runtime defines what a library with native functions gives it (`runtime::native`):

```rust
pub trait NativeLibrary: Send + Sync {
    fn name(&self) -> &str;                                              // "visa": as its manifest says
    fn codes(&self) -> &'static [LibraryCode];                           // `visa:S001`…, for `xtask codes`
    fn simulates(&self) -> bool;                                         // it reads a section of a simulation file
    fn simulate(&self, section: &Section) -> Result<Simulation, Vec<LibraryDiagnostic>>;
    fn endpoints(&self, simulation: &Simulation) -> Vec<FileEndpoint>;   // the io.md 2 endpoints its section describes, each at its value
    fn start_run(&self, start: Start<'_>) -> Box<dyn LibraryRun>;
}
pub struct Start<'a> {                                                   // what one run of a library is given
    pub library: u32,                                                    // its index among the libraries of the run
    pub simulation: Option<&'a Simulation>,                              // its section, if the file has one
    pub budget: LogBudget,
    pub mode: Mode,                                                      // Deterministic, RealTime
    pub context: &'a Context,
}
pub struct Context {                                                     // what the host says of the run (io.md 7)
    pub simulation_file: bool,                                           // `--sim` given, a section for this library or not
    pub project: Option<PathBuf>,
    pub started_by: StartedBy,                                           // Human, Agent { client, rights }
    pub endpoints: Arc<[String]>,                                        // those of the whole file, every library's
}
pub trait Consent: Send + Sync { fn ask(&self, question: &Question<'_>) -> bool; } // io.md 4; it may wait
pub struct Question<'a> { pub run: &'a str, pub client: &'a str, pub project: Option<&'a Path>, pub reach: &'a Reach }
pub trait LibraryRun: Send {                                             // its sessions, its instruments, for one run
    fn call(&mut self, function: &str, inputs: Vec<Value>) -> Option<CallId>;   // starts an `extern rust` body
    fn step(&mut self, call: CallId, cx: CallContext) -> Step;           // asked again after each wait
    fn resume(&mut self, call: CallId, done: Box<dyn Any + Send>);       // what its `Job` returned, before the next step
    fn cancel(&mut self, call: CallId);                                  // a call the run abandons
    fn describe(&self, handle: Handle) -> Option<HandleInfo>;            // what it designates, whether it is open
    fn release(&mut self, handle: Handle);                               // after an abort or a fault
    fn instruments(&self) -> Vec<InstrumentLog>;                         // the commands each instrument saw, for the report
    fn logs(&self) -> Logs;                                              // what it kept of the values it was given, for the report
    fn console(&self) -> ConsoleLines;                                   // the lines it kept of the console of the program so far (io.md 5)
}
pub enum Step { Done(NativeOutcome), Sleep(i64), Exclusive(Key), Release(Key), Blocking(Job) }
pub type Job = Box<dyn FnOnce() -> Box<dyn Any + Send> + Send>;          // work that blocks, apart from the run
pub enum NativeOutcome { Outputs(Vec<Value>), Fail { category, code, message }, Memory(String) } // Memory: the fault `LC8005` at its node
pub struct CallContext { pub now: i64, pub room: u64 }                 // the clock of the run; the memory it has left (cli.md 6.2)
```

- **The library keeps its calls.** A call is a state machine, but the run of its library holds it and steps it
  (`LibraryRun::step`), rather than a `NativeCall` object of its own: a call reads and changes the sessions and the
  instruments of its run, which an object apart from the run could only borrow from it while the run lends itself to
  another call. A call that fails gives its error, without origin: the host makes it, at its node, and the outputs are
  those of a node that fails (`outputs_on_error`, 10.5).
- **A library judges its section** of the simulation file and returns its diagnostics with its own codes
  (`LibraryDiagnostic`, cli.md 4.4), each at its key or its value; they join the report of the run. What it judged (`Simulation`, its own type) serves every run that uses the file.
- **The file as a whole** is read by `runtime::simulation`: its nesting is counted first, on the tokens of the lexer of
  `toml` and without recursion, along the path from its root to its deepest value (cli.md 6.2): 80 levels at most, or
  `--max-nesting` when lower, since the parser recurses and stops at 80, and since the tree it builds is dropped by
  recursion, so that the levels of keys and of containers multiply there: 80 inline tables each led by a key of 80
  segments make 6,400 levels, which overflow a stack of 1 MiB. A parse error of the reader's own limit is `LC0007` too. Then it is parsed, its integers checked to fit in 64 bits, and each library given its table
  (`SimulationFile::judge`). A position is a binary search in `simulation::Places` (the start of each line, and the code
  points before every 1,024 bytes), so a file of many problems is placed in linear time. The codes of the tool that this
  gives have their rows in cli.md, `LC0007` in section 5, `LC8109`, `LC8110` and `LC8112` in 6.6;
  `cargo xtask codes` checks that each has its row there. A library says its problems in the order of the keys of its
  section, which `toml` sorts: the tool sorts the diagnostics of a run by place (cli.md 4.2).

- **What a library learns of its run** (io.md 7), besides its section: whether a simulation file was given at all
  (`Context::simulation_file`: with `--sim visa-only.toml`, `net` finds no device and never goes to the hardware), the
  mode, the project, and who started the run (`StartedBy`): the human, who has every right (io.md 4), or an agent by the
  name of its client, with its `runtime::io::Rights`. The host makes them for each run: `labcraft-cli run` and `exec`,
  and Run in the IDE, start runs of the human; a run that `run.start` starts for an MCP client is the agent's, with what
  the app gave `engine::Session::allow_agents` (`io::Allowed`: the endpoints of `--allow-hardware`, the folders of
  `--allow-path`, and the `Consent` of the window that asks the rest), nothing until it gives it. `Context` is in
  `runtime::io`, beside what it holds, and `runtime::io::endpoint` reduces a name to its endpoint (io.md 2), the same
  for `net`, `serial`, `visa` and `--allow-hardware`. `runtime::io::serial_lines_refused` is the rule of the lines of a
  serial port (libs/serial, `dtr` and `rts`) for `serial` and `visa.sim`, which are of one layer and do not depend on
  each other; it names `serial.Flow` by the places of its values, and a test of `serial` holds them to `Flow.lct`.
- **The console** (io.md 5, `labcraft-console`) is the first library whose body each host completes: `Console::new()` keeps
  the lines of the program for the report alone (`LibraryRun::console`, which the run asks for at its end, into `console` of
  the report, and as it goes, into `Progress::console`, which `run.status` gives: bounded at 10,000 lines within the budget of
  the run, `ConsoleLines`), and `Console::with_sink` also gives each line, as it is written, to the `Sink` of the host:
  stderr for `labcraft-cli run`. `labcraft-cli mcp` and the IDE give no sink: the first writes only protocol on stdout, the
  second reads the field `console` of the report that it asks `run.status` for, every quarter of a second (ide.md 4).
- **Files** (io.md 5, `labcraft-file`) are real in every mode and under `--sim`. A call resolves its paths once,
  as `Blocking` work: against the project, then in their real form (`io::real_form`, which the window uses too): the
  part that exists made canonical, found by halves, and the rest as given; none when that rest climbs with `..` or its
  first part exists and does not resolve. A run of an agent reaches with no consent what is inside and under no hidden
  name, in the form given or the real one, and judges the rest with `Context::judge`, at every call; a form that Windows
  reads otherwise is refused from its text, before that work. The call then takes the keys of what it touches, a hash
  of each path and of the folders whose entries it changes, in their order, and does its work as `Blocking`: a write
  goes to a hidden file of the same folder, synced, that then takes the place of the old one, an append is cut back on
  a failure. A read takes its bytes from the room of the run (`CallContext::room`), shared by the reads in flight,
  before it reads them, and ends in `NativeOutcome::Memory`, the fault `LC8005` at its node, when they do not fit. The
  browser gives no native library yet, so `io.unsupported`, which the crate gives under WASM, is not reached there.
- **`runtime::io`** is what every transport shares. Its categories (io.md 8), which a manifest declares as any other
  (spec 7.1); `io.not_allowed`, `io.needs_real_time` and `io.unsupported` with code 0. `io::open_real` applies the
  table of io.md 3 to a real name, once the library has read the name and knows it has the transport: with a file,
  the device it describes or not found; without one, `io.needs_real_time` at once in deterministic mode, else the
  rights. `Context::judge` gives the right to reach an endpoint or a path outside the project: allowed, `io.not_allowed`
  (code 0, its message naming the endpoint and how it is allowed), or a question, which is a `Job`: the call returns
  `Blocking` with it, so that in real time the other branches go on while the human answers, and in deterministic mode
  the run stops, its clock with it (io.md 4). `Context::answered` reads what the job returned. **An answer holds for the
  run**: `Rights` keeps one per endpoint and per folder, shared by the libraries of the run, an answer for a folder
  holding for what is under it but the hidden names below it, as an `--allow-path` folder does (`io::covers`), and a second call that asks while the first waits waits for its answer, so that `net`
  and `visa` on one endpoint ask once. The `Question` names the run by its id, its client and its project, which the
  window shows; `Consent::ask` returns `false` when that run is aborted: the host that aborts the run takes its question
  away. A call that waits for a question holds a thread of the pool (10.4) while it waits.
- **The endpoints of the whole file**: each library says the endpoints of io.md 2 that its section describes
  (`NativeLibrary::endpoints`, none by default; `visa.sim` those of its instruments with a real name), and
  the engine gives their union, sorted, to every library of the run (`Context::endpoints`), so that `net` and `serial`
  know an endpoint of `visa` (io.md 6). An endpoint that two libraries give refuses the run with `LC8112` (cli.md 6.6), at
  the value of the second in the order of the file, which each library places by the span of the value it read
  (`FileEndpoint`): `SimulationFile::judge` says it once every library has judged its section, and
  `simulation.describe` and `project.describe` say it by the same function (`simulation::described_twice`).
- **The order of the checks at an open** is the library's, and the same in every transport (io.md 3): its name first
  (`resource_not_found` for a text that is no name), then `io.unsupported`, then `open_real`, then the open itself.
- **What a run holds is the library's own** (`LibraryRun`): its sessions and simulated instruments live and end with
  the run, and `describe` and `release` read them there.
- **A native library gives the bodies of its sub-libraries too**: `labcraft-visa` those of `visa` and of
  `visa.sim`. The engine gives it every library of the run that is its own or one of its sub-libraries, and one run of it
  serves them all, so that they share its handles and its instruments; the kind of a handle names its type from the
  library (`sim.instrument`, which the report writes `visa.sim.instrument`). A call reaches it by the `function` of its
  `extern rust` alone, so the native functions of its libraries have names apart (`open`, `sim_open`). A sub-library of a shipped library is
  embedded with its manifest, as `visa.sim` from `libs/visa/sim/`, its files shown as `<labcraft>/visa/sim/open.lcf`; the
  simulation files there stay those of `visa`. Its manifest names its folder, `sim` (cli.md 3).
- **What libraries keep for the report has one budget per run** (`LogBudget`): 16 MiB,
  or `--max-memory` when lower (`LogBudget::of_run`), which every library of the run is given and takes
  from, so that what a program sends to instruments or logs stays within that bound. A library that finds it spent counts
  what it no longer keeps, from the first entry that does not fit, so that what it keeps is the start of what it was given.
- **A call is a small state machine.** It returns `Sleep` to wait on the clock of the run (the latency of a simulated
  instrument, a read that waits for its timeout), `Exclusive` to wait for a key and `Release` to give one back, in
  the middle of a call if it must (an instrument is free once its latency has passed, while the session waits for
  the answer: simulation.md 4), `Blocking` for work that blocks, and `Done` with its outputs; the keys it still holds are
  given back then. **The work of `Blocking`** is a closure that owns what it needs, since the run of the library stays on
  the thread of the run: in real time it runs on the pool (10.4) while the call waits, holding its keys; in deterministic
  mode and without threads it runs at once. What it returns is given to the call by `resume`, then the call steps on. The scheduler calls `step` again after each wait, so a
  call can wait in its middle, as an instrument that is busy makes it (simulation.md 4).
- **A library owns what it guarantees** (spec 8.1): `visa.sim` keeps each of its calls atomic on
  its handle, and each instrument handling one command at a time, through keys that the runtime lends (`Exclusive`).
  A key is a queue of the
  scheduler that gives it to the call that waits for it first in the global order of spec 8, so that a replay is exact;
  in real time too, since one thread steps every call, and work on the pool keeps the
  keys of its call. The runtime locks nothing on its own but the resources of the functions marked `atomic` (spec 8.1;
  10.4). **A lock and a key never deadlock**: a native call waits for the locks of its resources before it
  starts, so before its first `step` and before it holds a key, and gives its keys back by its end, so a call that holds
  a key never waits for a lock.
- **The simulation file** is split by the tool (cli.md 6.2): each library gets its table, with the spans of its keys,
  so that a diagnostic points at its key (simulation.md 7), and judges it with its own codes. `cargo xtask codes` also
  checks that the codes of each library equal the table of its document.
- **Resources** are what the manifest declares (`resources = ["instrument"]` for `visa.sim`, and none for `visa`, whose `Session` holds the handle of a transport). The
  runtime counts what was opened, what
  stays open and what leaked, for the report (`resources`, commands.md 7), which shows each by what `describe` gives;
  and it calls `release` on what a run leaves open after an abort or a fault.

`labcraft-visa` holds the handles of `visa.sim`, the `SIM::` backend of [simulation.md](../libs/visa/simulation.md) (the
clock in whole nanoseconds, the noise generator, the error queue and the status registers, the faults), and the native
bodies of `visa.sim` and `visa.resolve`, over the same instruments. The fuzz target `simulation` reads and judges simulation
files, and runs every instrument of a file it accepts (`fuzz/README.md`).

`visa` itself is written in LabCraft ([libs/visa](../libs/visa/README.md)), in the `.lcf` and `.lct` files of `libs/visa`,
and its crate keeps two things. The native `visa.resolve` reduces a name by `runtime::io::endpoint` and gives its route by
`Context::simulation_file`, so that the name a human allows and the name `visa` opens are read by the same code. The
sub-library `visa.sim`, in `libs/visa/sim/` beside the files shipped there, is the `SIM::` backend behind a handle:
its instrument is opened by its name (a `SIM::` name or a real one), takes each write as one command, and
gives its answers followed by `\n`, with the keys, the clock and the log; a write that ends in a terminator of its own,
such as `X\r`, is sent as `X\r\n` and the simulator takes the command `X`.
A real instrument is reached by `labcraft-net` and
`labcraft-serial`, which know nothing of VISA. The report counts the resources of the transports
(`visa.sim.instrument`, `net.connection`, `serial.port`), since a session is no handle but a
value that holds one.

`labcraft-results-log` keeps the results it is given, and the report shows them (`logs`,
commands.md 7): one entry per call, with its time and the input it holds, whose type in the
signature the host writes it against; the first 1,000 entries, each costing the logical size of its value from
the budget of the run, then a count of the others, so that the log is the start of what the run wrote. A call stepped once it has ended, which only a defect of the
scheduler does, gets the error `results_log.not_in_progress`.

- **The keys of `visa.sim`:** a call takes the key of its handle for all of its length, so it is atomic on its handle; a
  command takes the key of its instrument for its latency only, so an instrument handles one command at a time, whichever
  handle sends it, and is free while a handle waits for its answer or its timeout (simulation.md 4). A handle is the
  number `n` of its run, from 1, so the default of a `visa.sim.instrument`, numbered 0, is no handle.
- **What it keeps for the report:** the first 1,000 commands of each instrument, then a count of the others;
  of each command and answer, its first 1,000 code points and its length (commands.md 5); each command kept costs its two
  texts as kept and 64 bytes from the budget of the run, past which commands are counted, not kept. A handle holds the
  index of its instrument, not its name.
- **Tests:** `libs/visa/src/tests.rs`, with a small driver that gives the keys and the clock as the scheduler does; the
  expected values worked out by hand, or by a Python script written from simulation.md 3 alone, which gives the factor that
  the document states. `cargo xtask codes` compares `labcraft_visa::CODES` with simulation.md 7. `labcraft-visa` builds for
  WASM.

`labcraft-net` ([libs/net](../libs/net/README.md)) holds the connections and sockets of a run, real or simulated. An
open reduces the host and the port to its endpoint (io.md 2), then follows `io::open_real`; a real open, read or write is
`Blocking` work over the standard library, and a call holds the key of its handle for all of its length. A real
connection keeps the bytes received and not taken behind a mutex its work owns, and a clone of its stream outside, so that
`release` shuts it down without waiting for the mutex. The runtime calls `release` only once no call of the run is in
progress: a call that waits ends, or reaches its timeout, within the grace period, or is abandoned and its handle reported
as leaked (io.md 7). A simulated device keeps, per connection, the bytes it received and
not matched, and its responses each with the time it is ready; a read sleeps on the clock of the run until it has what it
needs, its timeout, or `close_ms`. One rule judges what a read takes, for both. The report gets one entry per write and per
read, in text or in hexadecimal (`LogText::hex`), a read with no `sent`, kept by `native::ResourceLog` as `visa` keeps its commands. On WASM every open gives `io.unsupported`.
`cargo xtask codes` compares `labcraft_net::CODES` with the table of its README; its tests start TCP and UDP servers on
`127.0.0.1`.

`runtime::stream` holds what `net` and `serial` share, so that a TCP connection and a port read the same: what a read
needs and takes (`Need`, `Got`, `Terminator`, `Scan`, `Taken`), the simulated device of a stream and one step of a write
or a read on it, and the reader of the keys every device of the file has (`latency_ms`, `reply`, `unknown`, the times,
the bounds), with the codes of the library that reads its section (`stream::Codes`). What is a library's own stays in it:
the datagrams of UDP, the endpoints, the faults, the settings of a port.

`labcraft-serial` ([libs/serial](../libs/serial/README.md)) holds the ports of a run, real or simulated, as `net` its
connections: an open reduces the name to its endpoint (io.md 2), gives `io.unsupported` on a host without serial ports
(WASM), then `io.invalid_argument` for a setting out of range, refuses a port open in this run (`serial.port_busy`, kept as
a set of the endpoints open or opening), then follows `io::open_real`; a real open, read or write is `Blocking` work over
`serial2`, which builds outside WASM only;
`settle` sleeps on the clock of the run, then the input is emptied. A simulated device opened with settings it does not
expect takes the writes and never answers, and the report says which settings differ (`InstrumentLog::settings`).
`cargo xtask codes` compares `labcraft_serial::CODES` with the table of its README; no real port is in its tests (io.md 7).
`labcraft_libs::natives()` is the one list of the native libraries shipped, which `labcraft-cli` (`run` and `mcp`), the
harness, the fuzz targets and the IDE (`apps/labcraft`) give a session; the web host (`apps/labcraft-web`) gives none
yet.

### 10.7 The trace and the report

The runtime writes the trace (`labcraft-trace/1`, commands.md 8) as it runs, to a sink the caller gives, and the values
of its report (`labcraft-run/1`, commands.md 7), both through the crate `trace` (L1): the events, and the JSON form of
values with its bounds (commands.md 5), so that the report, the trace and its reader cut a value the same way.
The runtime turns its `Value` into that form; `trace` never sees `runtime`. Neither the trace nor the report knows
where it is written: `engine` and the app decide.

- **`runtime::json`** writes a `Value` against its type, through the `ValueWriter` of `trace`. A handle shows what its
  library says of it when it is written (`Describe`): open in the trace while the run holds it, closed in the report once
  the run released it.
- **`runtime::trace::TraceObserver`** is an `Observer` of the run: the first line from a `Header` that the caller gives (the
  files the run read and their SHA-256), one event per `call`, `ran`, `skipped`, `arm` and `set`, and `end` from the
  `RunEnd`. What a frame binds, by name and type, and the text of each arm (its patterns as `format` writes them, as the
  title of an arm in a diagram, never cut) are found once per function, by walks that keep their own stack. `types` holds the values
  that the body binds, not the inputs, which `in` gives; a name bound with two types is left out, and each event that binds
  it gives its type. `out` names each value by its first name: a second name that a line gives (`err = e3`) makes no event. Each event of a node in loops names them in `loops`, with its `iter`, from the same walk; the reader
  uses them to tell apart the nodes that share a name (11.2).
- **`runtime::report`** writes `labcraft-run/1` from the `RunEnd`, with what the run does not know given by the caller: the
  id of the run, the `check` made before it and what became of its trace, each already JSON, and the real time. `refused`
  writes the report of a run that nothing ran.
- **Tests:** in `runtime`, the values of each kind in a report and the events of a loop, worked out by hand; in
  `tests/harness`, the corpus of runs (10.11), and the trace of `check_voltage` read back by the reader of the viewer
  (`trace::Reader`), against an `Expected` written by hand from the nodes the function draws, with no event left over.
- **A report is bounded** by `ReportOf::limit`, 4 MiB for a result (commands.md 2): what is never cut is written first,
  then the values of the outputs and of the panel take what is left, each within its own budget, then the errors that the run lost, then the commands of the
  instruments and the logs, which give way first, each list with its brackets counted. The outputs and the settings of
  the panel that do not fit even with their value cut are counted in `outputs_more` and `panel_more`, and the loops of a
  fault or an abort past 1,000 in `loops_more`. The `check` and the trace are given within their own bounds: in the order
  of commands.md 2, the diagnostics give way before the values of the outputs, which `engine` does when it
  makes them (10.8).

### 10.8 `engine` (L6)

As in the Craft apps: a **session** and a **registry** of commands (D-18).

- **The registry** holds each command as the data of commands.md 1: id, label, summary, description, schema of its
  parameters, result, errors, effects, `long`, `planned`. `Session::execute(id, params)` is the only way in: the CLI,
  the MCP server and the IDE call it. A panic in a command is caught there and returned as `internal`, the last
  resort that the app holds for a file (section 6). `cargo xtask commands` checks the registry against the tables of
  commands.md 6.
- **The session** holds the root of the project, the libraries (those shipped, which the app hands it as files, and
  the folders of `--lib-path`), the native libraries the app gave it, its kept checks, and its runs. The parameters of
  a call are judged against the schema of its command before it runs (`params.unknown` with the nearest name,
  `params.missing`, `params.invalid`), and its paths by the rules of commands.md 2, which `engine::paths` applies on every
  system, the forms that Windows reads otherwise included, so that a project behaves the same wherever it is opened.
- **The kept check** (commands.md 6.2): the session keeps the last report of each
  folder it checked, at most 8, with what that check saw, noted while it ran: the files that the walk of the folder
  found or refused and what it said, the folders of `--lib-path` that could be listed, for each library looked for the
  folder found under each and its files, where each path of `dependencies` leads and the files there, and for each file read the SHA-256 of its bytes (or the size that refused it,
  or the error of the system). A command that reports a check looks again the same way, reading every file but parsing
  none, and compares: equal, the report is given at once; different, the whole folder is checked again, so that the
  answer is always the one a full check gives. Size and time of change are not enough: a file rewritten with the same size within one tick of NTFS keeps both. A command that writes also drops what is
  kept. Measured in release on one machine, files in the cache of the system: a first check, then a kept one, of
  `examples/` 4 ms and 1 ms, of 2,100 files 311 ms and 200 ms, of 21,000 files 3.1 s and 2.1 s: reading the files is
  most of the cost, and keeping saves what parsing and typing take. The command line notes nothing of what it reads. Measured in release on one machine: `examples/` in 45 ms, 2,100 files in 0.4 s, 21,000
  in 2.7 s, reading included; reusing the work library by library waits for a measure that asks for it, with a test
  against a full check. The first check of the root runs on a thread of its own when the session starts, but in WASM,
  where the first command that needs it makes it.
- **Runs** are long commands (commands.md 4), in `engine::runs`: `run.start` judges the run on the caller's thread
  (`prepare`: the parameters, the folder checked for a run, the function, the arguments, the settings, the simulation
  file), then runs it on a thread of `format::STACK_SIZE` and returns its report, or `running` after `wait`; one run at a
  time per session; the last 16 reports are kept. **A caller waits on the run, not in the session**: the runs are an
  `engine::Runs`, shared, which `Session::runs` hands out, and `Runs::execute` answers `run.wait`, `run.status`,
  `run.panel`, `run.queues`, `run.abort`, `run.set_element` and `run.trace` without the session, so the MCP server (10.9) answers them while another
  request holds it. A waiter blocks on the condition of the runs; `run.abort`, `run.set_element` and Ctrl-C reach the
  scheduler through `runtime::run::Control`, which also asks the run where it is (`wants_progress`, `progress`), and wake
  it when it waits in real time: the scheduler writes the `running` report, with its clock and its loops, only when someone
  waits for it. **`run.set_element`** queues the setting with the run and waits: the
  thread of the run judges it against the panel of its program as `prepare` judges `set` (`prepare::judge_setting`), so that
  the program never crosses threads, gives it to the scheduler, which applies it between two nodes, and answers with its
  entry of `panel` (`runtime::report::panel_entry`), or `params.invalid` with the code of the refusal; a setting the run
  never took, because it ended first, is in `panel` with `applied: false`. On a deterministic run it is
  `command.not_enabled`. The pool of a session (10.4) is in `Runs`. A run is going from the
  moment its id is given, so `run.abort` reaches it while it is judged, and it never outlives its session: dropping the
  session aborts it (commands.md 4). The kept reports are held as text. The app gives the real clock
  (`engine::Clock`, with the UTC time for `time.now` in real time; `engine::Still` in tests, whose reports say
  `real_ms: 0`, and on which `run.start` refuses a run in real time, `command.not_enabled`, since its clock would never
  move: `Clock::moves`), the request to the system not to sleep during a run in real time (`Clock::stay_awake`, made and
  dropped on a thread of its own beside that of the run, so that a system slow to answer never delays it) and the id of the process,
  which names the `.partial` of a trace. `engine::run_to_end`, without threads, refuses a run in real time
  (`command.not_enabled`).
- **What a run is given** is converted by `engine::runs::convert` (cli.md 6.3, 6.4), a value read against its type as a
  literal is: a number reads once in the kind of its type and converts as a wire does, through `ir::literal_number`, so
  an argument has the bits of the literal it would be. `args` take the JSON form exactly: a number
  without a unit is a JSON number, but for `nan`, `inf`, `-inf` and a wide integer written as digits. The arguments and
  the settings are judged on the lowered program, each problem at its name; when `check` refuses the run, it is not
  lowered, and the arguments are judged against the signature that `check` found, without a position, so that one report
  still gives every problem (cli.md 6.1, step 2), but the settings, which need the panel as lowering settles it, are not
  judged. Every problem is found before the report is written: the codes of
  cli.md 6.6, said as JSON, out of the enumeration `Code`.
- **The report** is written by `runtime::report`, which takes the `check` and the trace as parts that give way
  (`runtime::report::Part`), in the order of commands.md 2: the values of the outputs first, then the diagnostics,
  warnings before errors, then the commands of instruments and the logs, then the events of an inline trace.
- **The trace** of `trace: file` goes to `<file>.<process>-<session>-<run>.partial` as the run goes, `<file>` being
  `.labcraft/runs/<function>.trace.jsonl`, or `.labcraft/runs/<folder>/<function>.trace.jsonl` for a folder that is not
  the root, through `Workspace::create`, then is renamed over the last trace; the
  session is numbered in its process, so two sessions never write one `.partial`. `.labcraft/.gitignore` is written when
  `.labcraft` is made, and given the lines it lacks when the settings of the project are written (commands.md 8). A folder of traces that a link leads elsewhere is refused, for writing and for `run.trace`
  (commands.md 2), and the report says so in `trace.error`. A run removes the `.partial` of its function that its own
  session left, and those of a process that no longer runs: a process holds the lock of `.<process>.lock` in each
  folder where it writes a `.partial` (`Workspace::try_lock`), kept in a table of the process until `runs::let_go`, and
  one whose lock is free or missing has ended. `run.trace`
  reads a trace through `Workspace::open`, one pass a page, keeping each `call` by its place in the file. The first line
  names the files of the folder and of the shipped libraries that the run reaches; a file of a `--lib-path` library is
  not named yet.
- **Files** are reached through `engine::Workspace`, which the app implements: the disk with atomic writes for the CLI
  (`labcraft_cli::disk::Disk`), memory for tests and the web viewer (`engine::Memory`, with files, folders and links).
  So principle 1 holds: only an app touches the file system. Its operations are those of a walk, with the meaning of
  `std::fs`: a folder is listed one entry at a time, since it can hold millions, and a read is bounded before it reads.
- **The libraries shipped with LabCraft** reach the session as files (`engine::Shipped`), which the app takes from
  `labcraft-libs`, the simulation files of `libs/visa/sim/` included: no crate of `crates/` sees `labcraft-libs`
  (`cargo xtask libs`). `Shipped` has them all read once, at its first check, by `check::read_shipped`, which then
  freezes its interner; each check starts from a copy of it (`Shipped::names`) and takes them as they were read
  (`check::Content::Read`), so that the check after each command does not parse them again. Its clones share what it read.
- **The skills of `skills/`** are built into `engine` by its `build.rs`: a folder with a `SKILL.md` is a
  skill, and each Markdown file of it is served by its path in the folder, so a new file needs nothing declared.
  `engine::guide` holds them and `guide.read` serves them, by exact names, never as paths: they are the documentation
  of the tool, of its version, and not programs that a library ships, so they need no app to hand them over.
  `tests/harness` checks their code blocks (`skills/README.md`), and `crates/format/tests/doc_blocks.rs` reads them as the spec's.
- **What a library that simulates says of its part** of a simulation file, for `simulation.describe` and the resources
  of `project.describe`, comes through two methods of `runtime::native::NativeLibrary`, `describe` and `resources`: a
  tree of plain values (`Described`), which `engine` writes as JSON as it is. `visa` describes each instrument as
  simulation.md 9 says.
- **The state of the viewer** (the folder open, the function shown, the view state that the file does not hold, the
  preference of the standard view, the trace shown) is held by the session too, and the `view.*` commands change it;
  the app reads it each frame, as in the Craft apps (`engine::view`, section 11.5).
- **`engine` builds for `wasm32-unknown-unknown`**, where the commands of runs are not enabled, having no threads (D-22);
  `engine::run_to_end` runs one there on the caller's thread, the same judging, run and report, which the corpus of runs
  uses in WASM. The web viewer
  runs a session in a worker and sends it commands as an id and parameters in JSON, so the boundary of the worker is
  that of the commands, and a trap restarts the worker with a new session. On the desktop, the session runs on a
  thread of `format::STACK_SIZE`, and the interface sends it commands through a channel.
- `fmt` and `check` are the commands `file.format` and `library.check` for a client of the session. The MCP server
  exposes a command once it is enabled.

### 10.9 `mcp` (L7)

The MCP server of [mcp.md](mcp.md): JSON-RPC over stdio, one tool per enabled command, named from its id (`run.start`
gives `run_start`), its schema from the registry, a command error returned with `isError`. Written by hand over
`serde_json`, without an async runtime: a thread reads requests, bounded as mcp.md 5 says (size, nesting, a queue of 16);
requests run in order on another thread, while `ping`, `run_status`, `run_set_element` and `run_abort` answer at once
from the reading thread, so an agent can always stop what it started; progress and cancellation are notifications
on the same stdout, written one whole line at a time. `labcraft-cli mcp` starts it on a session of its own (D-18),
headless, or on that of the window (12.8). The instructions it gives point to `guide.read`, the first call of an agent (mcp.md 8).

`labcraft_mcp::serve` takes the session and the two ends of stdio. The caller's
thread reads: a line is read within 16 MiB and dropped as it comes past that, then read as JSON by
`engine::read_json`, the reader of `--args`, without recursion; it answers `initialize`, `ping`, `tools/list`,
and `run_status`, `run_set_element` and `run_abort` through `Runs::execute`, which needs no session. A worker
thread of `format::STACK_SIZE` holds the session and runs the other calls of the queue in order (each kept as the
text of its request, at most 16 of them and 16 MiB in all, read again when its turn comes), through
`Session::execute_waiting`: `run.start` and `run.wait` wait on the run with an `engine::Waiter`, told where the
run at each second from the start of the wait, and stopped by a cancellation, which `Runs::wake_waiters` makes it see at once. The tools are those the
registry enables, less `view.*` when no window serves the session. When stdin closes, the queue is dropped,
the call going stops waiting, the worker ends, `run.abort` waits for the final report of a run still going,
and `labcraft-cli` lets go of the locks of the process (`runs::let_go`), whose one session ends with it.

### 10.10 `labcraft-cli`

`run` (cli.md 6) and `mcp` go through `engine`. `--real-time` gives `mode: "real_time"`. `run` starts a session on `FOLDER` and calls
`Session::start_run`: the parameters of `run.start`, judged as `execute` judges them, and `engine::runs::CommandLine`,
what the command line gives beyond them: the current folder, which paths are shown
from as `check` shows them; the values of `--arg` and `--set` as text, which `engine` reads against their types with the
freedoms of cli.md 6.3 (`Converter::text_value`), before the converter that MCP uses, whose `args` stay in their exact JSON
form; and its files outside the project, `--args`, `--sim` and `--trace FILE`, whose `.partial` is written beside it.
The file of `--args` is read without recursion, so that its bound is `--max-nesting`, a key given twice is refused, and
each problem is at its key. Then `run.wait`, once a second, which also writes where the run is on stderr when it is a
terminal. The human form (cli.md 6.7) writes each output as the language writes a constant, cut as commands.md 5 cuts
a value: `runtime::constant_text`, the writer of `string.format` with its cuts, which `engine` keeps with the report
when the command line asks for it (`CommandLine::texts`, `Runs::output_texts`), at most 16 KiB for an output and 1 MiB
for all; past that, an output shows its JSON form. It implements `Workspace` (its locks through `File::try_lock` of `std`) and the real `Clock`
(`engine::Clock`), whose `stay_awake` goes through the `keepawake` crate (MIT), and gives the id of its process, which names the `.partial` of a trace and its lock (10.8). It gives
the session the native crates it links (those of `labcraft_libs::natives()`, 10.6, and `labcraft-results-log`), and turns Ctrl-C into an abort
(`Runs::abort_going`), a second one into the end of the grace period (`Runs::end_grace`, which
`runtime::run::Control::grace_over` gives the scheduler; cli.md 6.5), through the `ctrlc` crate (MIT OR Apache-2.0).
Wrong usage that only `run.start` sees is still exit 2. `run` is not in the WASM build (D-22); the deterministic part of `runtime` still builds for `wasm32-unknown-unknown`, which `cargo xtask wasm`
checks, for the web simulation of M10.

### 10.11 Tests

| What | Where | Scenario |
|---|---|---|
| The IR of every file of `examples/`, `libs/`, `docs/rfc/`, against snapshots; `ir::verify` after every lowering | `tests/harness` (`snapshots/ir/`) | |
| One lowering test per construct of the language, and per row of ir.md, section 4 | `ir` tests | |
| A body for every primitive signature, and no other | `runtime` tests | |
| **The corpus of runs**: each case a program, a simulation file, arguments and settings, and the expected report | `tests/acceptance/runs/` | 1, 3, 4 |
| The MCP loop of scenario 1, scripted, through a real stdio client | `apps/labcraft-cli/tests` | 1 |
| The skills: their whole files checked, their simulation files read, none that holds an acceptance program | `tests/harness` (`skills.rs`) | 1 |
| Limits of a run: each fault of cli.md 6.6 reached, hostile simulation files, programs built to cost the most | `tests/acceptance/runs/`, `xtask bounds` | 4 |
| Fuzzing simulation files, and runs of fuzzed programs under small limits: no crash, every outcome a report | `fuzz/` | 4 |

**The corpus of runs is the reference of `run`**, as the corpus of `type-errors` is for `check`. A case holds what a run
needs and the parts of `labcraft-run/1` it asserts: status, outputs, clock, resources, abort, panel, the commands each
instrument saw. Its expected values are worked out by hand, and each says how.

It holds, among others, scenario 1 on `check_voltage`, the six points of
scenario 3 on `two_benches`, one case for each fault of `LC80` that a deterministic run reaches, and runs refused by
`check` or by the simulation file. A case is `run.json`, the parameters of `run.start` (commands.md 6.4), so that `engine`
runs it as it is, and `expected.json`, the parts of the report it asserts. The values of noisy quantities are exact, given
by `tests/acceptance/runs/noise.py`, written from libs/visa/simulation.md alone. Its paths are those of `run.start`, from the
root of the project, which is the repository. `tests/harness` gives each `run.json`
to `run.start` unchanged, on a session of `engine` on the repository in memory, natively through the command and in WASM
through `engine::run_to_end`.

**A case in real time**, `s3-2-real-time`, runs natively on the real clock,
and WASM skips it. It asserts what does not depend on the speed of the machine: the status, the outputs, exact since the
noise of a quantity depends on how many times it is read and not on time, the resources, the commands and answers of
each instrument in order but not their times, and `clock.real_ms` as a range, `{"at_least": 1000, "below": 1500}`: the
lower bound is a fact, the upper one, that of scenario 3, point 2, is given three tries, and only it.

## 11. The drawing and its canvas

How a function is drawn, with the values of a run: the crates `trace`, `diagram` and `editor`,
the module `text` of `types`, the apps `labcraft` and `labcraft-web`, and `labcraft-cli diagram`. Editing on that canvas is
in section 12. The contract
is elsewhere: the [visual notation](visual-notation.md), [`diagram`](cli.md) (section 7), the commands of the
viewer ([commands.md](commands.md), section 6.5), the trace (commands.md, section 8),
[acceptance scenarios 4 and 6](acceptance-m0.md).

```text
apps/labcraft ──> engine ──> diagram ──> check ──> format ──> graph ──> types
      │                         └──────> trace
      └──> editor ──> diagram, egui (the fork of the suite)
apps/labcraft-web: the same, with the session in a worker
apps/labcraft-cli ──> engine ──> diagram (diagram --svg), and mcp ──> engine (diagram.svg)
```

| Layer | Crate | What it holds |
|---|---|---|
| L0 | `types` | The module `text`: the metrics of the font and the counting of cells (notation 2.3) |
| L1 | `trace` | The trace of a run (`labcraft-trace/1`): its events, the JSON form of values with its bounded writer, and the bounded reader of cli.md 7.4 |
| L5 | `diagram` | From what `check` gives to shapes: sizes, placement, routing, values, the SVG. Headless, no egui |
| L7 | `editor` | The egui canvas that paints the shapes of `diagram`; its gestures are in 12.6 |

The window around the canvas is `ide` (section 12.7).

### 11.1 `text` in `types` (L0)

The numbers of notation 2.3, low enough for `check` (L3), which judges the
text of an icon by its box (`LC5009`, spec 11.1), and for `diagram` (L5), which places:

- the metrics of Hack 3.003 Regular in units of 2048: advance 1233, ascent 1901, descent 483, capital height
  1493, and the SHA-256 of the file they come from;
- `graphemes(text)` by UAX #29, extended grapheme clusters, and `drawn(grapheme)`, its first 32 code points, all
  that a drawing keeps (a grapheme cut short ends the text that `cut` gives, with `…`); `cells(text)`: two cells for a grapheme one of whose code points is East Asian Wide or
  Fullwidth or `Emoji_Presentation`, or is U+FE0F (notation 2.3), one otherwise; `cut(text, cells)`, in logical
  order, with `…`, which reads no further than the grapheme that passes its limit, and `cut_middle` for the bands
  that would read the same (notation 3.2); `shown(text)`, each control replaced by its sign as a drawing shows it
  (`↵`, `⇥`, or its code, `⟨U+202E⟩`), and `show(text, cells)`, the same cut on those pieces, in runs of one ink,
  a bidirectional control of `LC0005` in `mark.invalid`;
- `width(cells, size)` and `scale`: a length from the font, in hundredths of a unit from a size in hundredths,
  rounded to the nearest hundredth, a half up, the one rounding of every such length (722 for a cell at 12).
  `check` judges the box of a text of an icon with the same constants in floating point, as the other shapes, since
  the size of an icon is a decimal of any precision.

The tables (the grapheme break property, `Indic_Conjunct_Break`, East Asian Width, `Extended_Pictographic` and
`Emoji_Presentation`) are generated by `cargo xtask unicode` from the Unicode Character Database of the version that
names are read with (spec 14.1), rather than taken from a crate, which can lag behind that version: Unicode 18.0
changed rule GB9c. They are committed, with the notice of the Unicode License V3 and their line in `ATTRIBUTION.md`,
and a test checks their version against the spec. The test file of UAX #29 that Unicode publishes with them is
committed too, and every one of its cases passes. A test of `types` reads the font file in `assets/fonts/`, and
checks its SHA-256 and its metrics from its tables; the app, which installs that file, does the same: another
version of the font is a reviewed change of the drawing.

### 11.2 `trace` (L1)

The trace of a run (commands.md, sections 5 and 8). This crate is where the writer and the readers meet, so that what a run writes and what the viewer
reads cannot drift apart, and a test reads back what the writer writes. It depends on no other crate of LabCraft, and on
`sha2` (MIT or Apache-2.0).

```rust
pub trait WriteValue { fn write_value(&self, writer: &mut ValueWriter<'_>); }    // `runtime` implements it
pub fn write_value(out: &mut String, value: &dyn WriteValue) -> Written;          // a value of a report, 64 KiB
impl<W: io::Write> TraceWriter<W> {
    pub fn new(sink: W, header: &Header) -> Self;                                  // the first line
    pub fn event(&mut self, t_ns: u64, event: &Event);                             // `call`, `ran`, `skipped`, `arm`, `set`
    pub fn end(&mut self, t_ns: u64, status: &str);
}
impl Reader {
    pub fn new(expected: Expected, limits: ReadLimits) -> Self;
    pub fn feed(&mut self, bytes: &[u8]) -> bool;                                  // false: the rest is not needed
    pub fn finish(self) -> Trace;
}
pub fn stale<'a>(header: &TraceHeader, files: &[(&'a str, Option<&[u8]>)]) -> Vec<&'a str>;
```

- **Values in JSON** (commands.md 5), with the bounded writer: `$len`, `$head`, `$cut`, 64 KiB and 64 levels. The
  caller drives it, as it knows its values: it gives scalars, and begins and ends arrays and objects; the writer
  decides as it goes, so an array of a million elements costs the 16 it writes, and a caller can stop when it is
  `spent`. `runtime` implements `WriteValue` for its `Value` with its type, and the report of a run uses the same
  writer; `trace` never sees `runtime`. Numbers are written by `trace::number`, the same for the report and the trace:
  the fewest digits that read back the same, decimal from 10^-5 up to below 10^16, `.0` on a float with no
  fraction; durations and the clock exactly, from their nanoseconds.
- **Events** as plain data (`Event`), written one per line to an `io::Write` that the caller gives, with the bounds
  of commands.md 8 (`WriteLimits`): a line of 16 MiB, its values cut, then its entries dropped, then only what
  places it; 1,000,000 events or 256 MiB, then `truncated` and `end`. A sink that fails stops the trace and says why
  (`error`), never the run (section 10.7); `flush` gives the sink what it holds, so that a run can be followed, and
  `end` flushes. The reader reads every line that the writer shortens: such a line cuts the trace, and a value
  whose type it left out is dropped without counting under `LC7104`.
- **The reader** of cli.md 7.4. It takes the bytes of the file in parts, so that it never holds the whole file, and
  cuts at the limits of a file, a line, the number of lines and nesting (`ReadLimits`), with a scanner of JSON that
  does not recurse. The caller gives it, as plain data, what the function drawn has (`Expected`, from `diagram`,
  section 11.3): its inputs; its nodes by name, each with the arms that hold it (`ArmOf`: the `match` or `handle`
  and its arm as the trace writes its pattern) and the loops around it, by index; and its wires by name, each with
  its type as the trace writes it. So the reader decides what fits nothing (`LC7104`) as it reads, and keeps nothing
  for it: a name that no node has, a value of another type than its wire (by the `types` of the `call` of frame 0,
  or of the event), a name that the `arm` events before it do not tell apart from another, an iteration whose
  levels are not the loops around the node or that reaches 2^63, a value given twice, an event of a frame that no
  `call` opened, a value whose text passes the 64 KiB that the writer never passes (commands.md 5). A name shared
  by several nodes is resolved in a few lookups, however many share it: by the names of the loops around it, which
  the `loops` of an event gives (two loops that bind the same names), and a node becomes a candidate once
  the `arm` of its innermost structure is taken, that structure having been resolved the same way. A line is decoded only as
  far as its frame, whatever the order of its fields: the events of frame 0 are kept, the other frames are skipped. What it keeps is
  an index sorted by node, wire and iterations, a node and a wire as their numbers in what the caller gave
  (`Trace::value`, `Trace::values`); the `arm` and `skipped` events by node and iteration, which choose the tab
  shown and keep the defaults of a skipped node out of sight (notation 6.1); the iterations of each loop within
  those of the loops around it (`Trace::iterations`, and `Trace::values_within` for the values of one outer
  iteration); and the text of the values, as the file gave them: `diagram`
  decodes only the values it shows, one at a time, so that decoding never holds more than one value of at most
  64 KiB. **What it keeps, the index included, is bounded**: 384 MiB, each entry counted as its
  text, its iterations and 112 bytes, its share of the index and of what an allocator adds, the texts kept in one
  buffer; past it, reading stops as at the other limits (`LC7103`, cli.md 7.4). Measured with a counting allocator,
  the memory really taken at the bound is about 0.65 of what is counted, and 1,000,000 events of three small outputs
  each, the most a run writes, fit; values of 60 bytes each would stop near line 930,000. So its
  memory follows the values of frame 0 that fit the drawing, never the size of the file, the depth of an iteration
  or a hostile number.
- **Its findings are plain data**, and `diagram` makes the diagnostics `LC7101` to `LC7104` from them, with the file
  of the trace, when it adds them to cli.md 5: `Trace::header` (or why the first line gives no values),
  `other_function`, `stop` (the line and the limit), `ignored` and the line of the first. The time and memory of
  cli.md 7.4 are measured by `cargo xtask bounds`.
- `stale(header, files)` compares the SHA-256 that the first line gives with the bytes of the files that `diagram`
  resolved to draw the function (notation 6.1); a file gone, or that the first line does not list, is stale too.
  The session gives the bytes and the time of the trace file, which it reads through the `Workspace` of the app
  (section 10.8).

### 11.3 `diagram` (L5)

The graph with its wires, the sizes, placement and routing (the steps below), with the SVG of the frames, the nodes and the
wires, their names and their pills, are checked by
`tests/harness/src/routing.rs` on every drawing of the repository, on cases built to break the rules
(`tests/harness/routing-cases/`) and, by the fuzz target `diagram`, on the drawings it makes; their time and memory
are bounded by `cargo xtask bounds`. Structures are unfolded, as an export shows them by default, unless `ViewState::tabs` asks for
the tabs of the window. The marks of diagnostics on a drawing and the SVG of a function that is
not drawn (`mark`, `undrawn`) are what `labcraft-cli diagram` uses. For the values of a run (`values`), a
`Drawing` holds its `TracePlan`, found when it is drawn, the nodes that `expected` gives the reader and where each wire
takes its value from, so that `values` reads only the drawing and the trace, and `Judged` says which files have changed
(the caller reads them) and `Choice` which iteration each loop shows. The parts of the overlay that only the window
shows: the value of every wire (`Overlay::wires`, those that enter by a notch too), the iteration selectors
(`Overlay::selectors`, with where a click steps back, types a number or steps forward), the arm that the run took
(`Overlay::taken`), and, worked out on demand, the values of a wire over the iterations of its loop (`series`, its
`Sample`s: for a curve, every iteration up to `CURVE_READS`, 10,000, else that many spread evenly by `sampled`; for a
list, `SERIES`, 1,000, in a row around the one shown), the values at the inputs of a node (`inputs_of`) and their boxes,
with the group of each wire (`input_boxes`: the bubble of that wire that one covers is not drawn), the loops inside a
loop (`loops_inside`) and the shapes of the selection (`selected_node`, `selected_wire`). A reading indexes the elements
of an array that a `for x in` walks once, so that a series does not scan the array again for each element. `draw` takes the index of the file of the function in `Checked::files`, as `ir::lower` does,
and the `Interner`.

What the notation says, computed once, for the canvas and the SVG alike: the canvas paints only what this crate
gives (scenario 6). It reads `check::Checked` and never resolves again: names, callees, the terminals of each call
and the type of each wire are in `Resolved` (section 5). It does not build on `ir`: a function with a type error is
still drawn, with its marks (cli.md 7.1), and `ir` lowers only a run that `check` accepts. A node is named as `check`
names its terminals (cli.md 4.3); the trace names it by its first output (commands.md 8), which `expected` follows.
So is a function with a name that `check` does not know: `Resolved` gives it `Meaning::None`, `Code::keeps_from_drawing` lets
its codes through, and the graph says where the name stands (`Form::Unknown` of a constant, `Node::unknown`,
`Node::unknown_after`, `Pill::unknown`), which `size` draws dashed (notation 3.4).

```rust
pub struct ViewState { standard_everywhere: bool,   // the preference of the IDE (notation 3)
                       fold_constructions: bool, tabs: bool,          // the viewer's defaults (3.1, 5.2)
                       unfolded: BTreeSet<String>, kept_open: BTreeSet<String>,  // by key: what placement depends on (2.1);
                       standard: BTreeSet<String> }                   // kept_open: constructions shown with a hole (3.1)
pub struct Shown { arms: HashMap<String, usize>, ... }  // in `editor`: what it does not depend on (5.2, 6.1)
pub fn draw(checked: &Checked, function: &FunctionRef, view: &ViewState, limits: &DiagramLimits) -> Drawn;
pub enum Drawn { Drawing(Drawing), NotDrawn(Vec<Diagnostic>) }      // LC7002, or a function that is not drawable
// Drawing::warnings: what drawing finds about the file (LC7005), which the caller adds to its report
pub fn expected(drawing: &Drawing) -> trace::Expected;              // what the reader keeps (11.2)
pub fn values(drawing: &Drawing, trace: &trace::Trace, judged: &Judged, choice: &Choice) -> Overlay;  // 6.1
pub fn series(drawing: &Drawing, trace: &trace::Trace, choice: &Choice, group: usize) -> Option<Series>; // a wire in a loop
pub fn inputs_of(drawing: &Drawing, overlay: &Overlay, placed: usize) -> Vec<Shape>;  // hovered or selected
pub fn input_boxes(drawing: &Drawing, overlay: &Overlay, placed: usize) -> Vec<(usize, (i64, i64, i64, i64))>;
pub fn svg_with(drawing: &Drawing, overlay: Option<&Overlay>, theme: Theme) -> String;  // cli.md 7.2 and 7.3; in tabs, `taken`
pub fn svg_not_drawn(function: &FunctionRef, diagnostics: &[Diagnostic], theme: Theme) -> String;
```

- **A `Drawing`** is a list of shapes: boxes, paths with their rounded corners, texts in logical order with their
  cells, hatching, marks. Each carries the name of its theme token (notation 8), the densities it shows at
  (notation 7), and what it stands for, in the forms of the reports: the node, the wire, the arm, the code
  (cli.md 7.2). With it come a stable key for each node, from the body that holds it and the name that designates
  it (notation 2.1), so that the canvas can make it glide, and an index of where each node, wire and terminal is,
  for hovering.
- **The values of the notation** are in one place, the module `style` (notation 10): sizes, gaps, widths of the
  wires, zooms and the colours of each token. `size`, `place`, `route`, the marks, the SVG and the canvas read them
  there, never as constants of their own. The values in force are those of the thread, for the time of
  `style::scope`, and the defaults everywhere else, so that `labcraft-cli`, the snapshots, the fuzz and the bounds
  draw with the defaults; the desktop app draws and paints with the values of `--style` (cli.md 8), in the
  thread of its session and in the canvas. A value is read through a thread-local, which costs a few nanoseconds:
  the snapshots of the repository are unchanged and `cargo xtask bounds` holds. The numbers that are still written in the
  code of a shape or of a size (notation 10 lists some) are not in it yet. A `Drawing` holds the values it was drawn
  with (`Drawing::style`), and the SVG and the canvas paint it with them, so that nothing that paints a drawing can
  take other values. A thread-local does not follow work to another thread: **before drawing on several threads**
  (a pool, tasks that move between threads), or if values of placement ever became those of a document, pass the
  values as a parameter (`&Style`) instead.
- **Every branch is placed.** A structure shown in tabs is as large as its largest branch (2.1, 5.2), so the
  `Drawing` holds the shapes of every branch, and the tab shown is chosen when painting, by `Drawing::arms_shown`, from `Shown` on the canvas and from
  `Overlay::taken` or the arms of the window in an SVG: picking a
  tab, choosing an iteration (the tab follows the branch the run took, 6.1) or hiding the values places nothing.
  In tabs, the arms (which draw no box of their own: notation 5.2) start from one corner, moved down so that their
  error chains meet on one axis, and
  each arm draws its own wires in the margins of the frame. `Drawing::arms` lists the arms in tabs, each with the
  key of its structure and the arm in tabs around it; each `Group` names the innermost arm that holds it
  (`within`), as each mark of a diagnostic does, and the node it draws (`placed`), which glides with it; `Drawing::tabs` gives each tab, its place for a
  click and its shapes shown or not.
- **What shows at each zoom** (notation 7) is in the `Drawing` too: each text has a `Detail` (a title at every zoom,
  a label from 40 %, the name of a terminal or its unit from 75 %), and below 40 % a node is the rectangle of its
  `Placed` in its paint `coarse`: the body and the outline of a compact block, as `colour::Inks::of` gives them, and
  `COARSE_NODE` for another node.
- **An icon** comes in two forms: its numbers as its file writes them, for the SVG, and in numbers of its grid, a
  path in absolute segments read by `check` (`check::path_segments`, the reader of `LC5008`), for the canvas.
- **Coordinates are integers**, in hundredths of a unit, in `i64`: every text is cut before it is measured, and
  `LC7002` bounds the nodes and the terminals, so a text of millions of cells cannot wrap a position. No floating point decides a position, and no map is walked in an order that a
  hash gives: the native and the WASM builds give the same bytes of SVG (scenario 6, point 2).
- **Steps**, each in a module of its own:
  1. **The graph of the function**, from `Resolved`: nodes, terminals in signature order, wires with their
     families, structures and their frames. A value from outside a structure enters by a notch and has one wire
     per frame it crosses, its readers inside sharing the part outside (spec 11). `LC7002` is decided here, before
     anything is placed: the nodes are counted from the text, the terminals as the graph is built, notches
     included, which stops at the first one too many, so that a signature of thousands of inputs called thousands
     of times costs no more than the limit. What a call needs of its callee is worked out once per callee.
  2. **Sizes**: the view of each node (its file, then the preference), compact and standard blocks (3.1, 3.2),
     every text cut in cells by `types::text` (3.2, 6.1, and 40 cells for the others, 2.3), icons, bands,
     badges.
  3. **Placement** (2.1): each body on its own, the innermost first, so that a structure is a node of the size of
     its frame in the body around it; columns, the error chain on one line through every level, stacks ordered by
     four sweeps of barycentres each way, the terminals of each frame, the positions of a `layout` section and the
     unplaced nodes around them, right of what feeds them; then, when what feeds the notches of a frame outside asks
     for another order than the text's, all once more with the notches in that order (notation 5), a fixed number of passes. The `Drawing` keeps where each node is, by the key that follows it across a change
     of the file (notation 2.1), with its column and its rank: for the glide, and for the figure of stability.
     The notches that the file places are fixed on their edge as the terminals of the function are, and one that nothing
     reads is an input of the graph like the others, whose terminal inside no wire leaves (`Seldom::unread`). The outputs that the
     file places are fixed on the right edge, below the header and above the error on the axis (`fix_outputs`).
  4. **Routing** (2.2), `route.rs`, in two passes: a plan on the heights alone, before anything is placed across,
     so that each channel is as wide as its verticals need (their slots, from a tree over their intervals, after
     the constraints of the wires that enter and leave at one height); then, once the columns are placed, a
     polyline per wire and the junction points of each value. Tracks stack on a skyline over channels and columns; one
     that goes far out of the way changes its height from a column to the next (`stepped`): the shortest way over the
     free heights of each column, found column after column, whose changes are verticals of the plan as the others: the
     placement makes the channels as wide as they need, and where the file places the nodes, a channel with no room for a
     vertical takes no change (`BodyIn::tight`).
     The plan is made again on the placed heights, and is the first one moved: its lanes and jogs are on a grid that
     starts on the main chain of the body, or where it would run (`BodyIn::origin`), itself on the grid of 8 of the
     frame, as each column is across (notation 2.2), so each channel needs the slots
     that its width was given (a test on random bodies checks it). A body that the file places can need more: there,
     each wire whose route crosses a node has a second try, `detour.rs`, once the others are drawn: a shortest path (A*)
     on the lines 8 or 16 from what it goes round, from its source or from the routes of its value, in a window around
     its two ends that grows while it holds no way; then, with the steps left, in wider ones for each way that one out of
     its window could better. A way counts its length, 160 for each wire that it crosses, 32 times what it runs within 8
     of another wire or below the main chain, 4 times what it runs within 8 of a node or over a name, then its bends. A wire
     that crosses no node keeps its route, to the unit, but one that goes back a little to the left (notation 2.2): it has a
     search too, once the others have had all of theirs, in a window between the heights of its two ends, where nothing goes
     within 8 beside the wires of other values and a way may start anywhere on the short ways that its value has there. It
     takes the way found when that is more than 250 shorter than its route. That search does not read the wires of its
     value with waypoints, so that a branch drawn from the short way does not move it; when one of them
     starts on the route and not on the way found, the route stays. A wire with waypoints that starts on a wire that has a way
     now (notation 2.4) starts there still, or at its source when that way leaves its first point.
     The names and the pills of the wires, `names.rs`, are placed where they cover nothing, tested against the
     edges of what the body draws, kept merged by line.
  5. **Shapes**, with their tokens, marks and badges.
- **The values of a run** are an `Overlay`, drawn over the `Drawing` and never moving it (6.1): opening a trace
  computes no placement. `values` makes the short forms of 6.1 from the
  text that the reader kept and the type of each wire.
- **The theme**: the values of the tokens, light and dark, are data here, and the test of the contrasts of
  notation 8 reads them. The canvas maps each token to a colour; the SVG writes them as CSS variables. A colour that a
  file writes (`color`, `fill`, `stroke`, spec 11.2) is a `Colour::Written` with its value in each theme, which
  `colour` derives by the rules of notation 8; the SVG gives it a variable named after its two values
  (`--rgb-64748B-64748B`).
- **Bounded on purpose.** Every step is near linear: a fixed number of sweeps to lower crossings, intervals
  sorted once for channels and tracks, no search whose cost grows with the square of the nodes: the search for a
  lane between the nodes (notation 2.2) reads at most 4,096 items and 64 more for each node and wire of its body, past
  which a track goes over the nodes; the search for the heights of the tracks that change theirs, as much again, past which a track
  keeps one height; the second tries of a body that the file places share 262,144 steps, or its share of
  4,194,304 in a function of more than 16 bodies, and 512 more for each of its nodes and wires, past which a wire keeps
  its first route, or the way it has when a better one is looked for; the searches for its wires that go back a little, as
  much again, past which such a wire keeps its first route. All count steps, not time, so that a file has
  the same routes on every machine. A function of
  20,000 nodes is placed and routed within 2 s and 512 MB, one of 1,000 nodes and 2,000 wires within 1 s
  (scenarios 4 and 6). Above `--max-diagram-nodes`, `LC7002` (cli.md 7.6).
- **Text.** `diagram` cuts texts and counts their cells; it does not reorder them. The canvas and the SVG both
  give a text in logical order, isolated, with a left-to-right base, to an engine that applies UAX #9 (notation
  2.3): epaint of the fork for the canvas, the browser for the SVG. A bidirectional control is replaced here by its
  code, so neither engine sees it.

### 11.4 `editor` (L7)

The canvas that a Craft app can embed (D-27). It depends on egui, and on `diagram`, `check`, `format` and `types` below it: no
engine, no file, no window. It embeds Hack, and `editor::install_fonts` adds the family of the notation to the fonts of its host.
epaint panics on a family with no face, and fonts that a host sets take effect only at the next pass: so `show`
looks, at each frame, whether the family is there, and when it is not (a host that never called
`install_fonts`, or set its fonts again without it), installs it and paints that frame without text.

```rust
pub struct Canvas { /* the drawing shown, the viewport, caches, the glide, the overlay */ }
impl Canvas {
    pub fn set_drawing(&mut self, drawing: Arc<Drawing>, glide: bool);   // glide: the file of the function shown changed
    pub fn show(&mut self, ui: &mut egui::Ui, theme: Theme, shown: &Shown) -> CanvasResponse;  // hover, a tab, an iteration
    pub fn set_values(&mut self, overlay: Option<Arc<Overlay>>, run: Option<(Arc<Trace>, Choice)>);
    pub fn set_reduced_motion(&mut self, reduced: bool);
    pub fn set_whole_pixels(&mut self, on: bool);   // off until the host asks for it
    pub fn set_viewport(&mut self, zoom: f32, origin: Vec2); pub fn fit(&mut self); pub fn open(&mut self);
}
```

The overlay that `values` gives is set
apart from the drawing (`Canvas::set_values`), its layers, its banner and its bubbles cached as the groups are, culled
by their boxes, not painted while nodes glide, the bubbles from `zoom.values` on and their values on hover down to
`zoom.coarse`, the value of the run under the name of a wire in its tooltip, and `Canvas::set_values_shown` for the
button that hides them; with it come the iteration selectors (a click, the wheel, a number typed, each coming back
as `CanvasResponse::iteration`), the values
at the inputs of the node hovered or selected, and the values of a wire over the iterations of its loop, from the
trace that `set_values` gives with the overlay, worked out once per wire, in its tooltip or pinned. The selection is
the host's (12.6), the hover the canvas's own. No gesture folds a structure: `view.set_state` does; "Unfold" and
"Fold", in the menu of a construction of constants (notation 3.1), come back as `CanvasResponse::unfold`. The
middle button pans, the wheel scrolls, the wheel with Ctrl or a pinch zooms around the pointer, between 5 % and
400 %; the first drawing is fitted, at 100 % at most, in the IDE opened readable (`Canvas::open`, notation 7), or takes the zoom that the
project kept for it (ide.md 3), one that was chosen and not that of a fit, and a new one keeps the viewport. Scroll bars show where the
view is and move it (notation 2.6, `editor::scroll`, #383). A gesture that holds the pointer near an edge scrolls
the view before the frame reads that gesture (notation 2.6, `editor::edge_scroll`, #941). Tested without a
window (`editor` tests, and every function of the repository painted in both themes, unfolded and in tabs, each arm
shown, at three zooms, in `tests/harness`); 60 frames/s is measured by hand before a tag (11.6).

- **It paints, and decides nothing of the notation.** Every position, text and colour comes from the `Drawing`.
  What a click asks for (a tab, an iteration, a construction unfolded) comes back in `CanvasResponse`, and the host
  makes it a command (`view.set_state`). A fold, which the command changes, comes back as a new drawing, like any
  other; a tab or an iteration only changes the `Shown` that the host passes at the next frame, and the overlay that
  `values` gives for it, so nothing is placed again. The tab that a run took is resolved into `Shown` by `values`, from the `arm` events.
- **egui is the fork of the suite**, `storytold/egui` at the revision of `craft-libs`, by `[patch.crates-io]` in
  the workspace. A text is a `LayoutJob` in the family of the notation (Hack, then its fallbacks), at its size
  times the zoom, with `direction: LeftToRight`, in logical order; epaint applies UAX #9, joins Arabic, and sets
  fallback glyphs on the baseline. The canvas never gives it a text already reordered, which would be reordered
  twice. A text that a fallback font makes wider than its cells is drawn smaller, as a whole, to fit them.
- **60 frames/s with 1,000 nodes and 2,000 wires** (notation 7). The shapes of each group are tessellated once per
  drawing and per step of zoom (a sixteenth of an octave while the zoom moves, the zoom itself once it has not
  changed for 120 ms), and kept; panning and zooming within a step is a transform of the mesh. egui still copies
  and transforms each mesh it paints, every frame, so only what the viewport shows is painted, found through a
  grid of cells of 256 units; if that does not reach 60 frames/s, the meshes go to the GPU once, through a paint
  callback of wgpu, and only the transform changes. It reaches it, so there is no paint callback: measured with
  `cargo xtask frames` (11.6) on a laptop of 2022 (Core i7-12700H, drawn by its integrated Iris Xe
  through Vulkan, a display at 60 Hz), the motion holds 60 frames/s in each of four runs, no frame late of 721; the
  CPU time of a frame is under 5 ms at the 95th percentile while the viewport pans, about 11 ms while the zoom moves,
  and 19 ms at the longest. The galleys of the texts are kept with the meshes, laid out
  again at the end of a zoom, so that a text is never shown scaled for long, and dropped when the atlas of the fonts
  is reset. An icon is tessellated with its group, cut to its grid when painted: a text of an icon at twice the larger side of its grid
  at most, a path at `check::MAX_PATH_SEGMENTS` segments, a filled path closed for its fill and cut into
  triangles one ear at a time, as the SVG fills it, up to 512 points. The tabs are culled as the groups are.
- **On whole pixels** (notation 7, `editor::pixels`): while the zoom is settled, a group is tessellated from its shapes moved to the
  pixels of the screen, by one rule from the place and the width of a line; a terminal or a junction takes the rule of the wire that
  ends there, in its arm (`Ends`, found once per drawing), and a curve follows the straight edges around it. The corner of an icon is a whole
  number of pixels from that of its node, so that two calls of one function look the same. The meshes are in pixels from the corner of
  the drawing, so the canvas paints them from a whole pixel, and a glide goes by whole ones; the viewport keeps what was scrolled. The nodes that a
  drag carries and the wires that follow them are painted where they are, by a cache of their own, until the drop: each rounded by
  itself, a terminal would come a pixel apart from its wire. A pan makes
  no mesh again: the alignment is a part of the key of the cache, as the density of pixels is. While the zoom moves, and with
  `appearance.whole_pixels` off, the shapes are where the drawing puts them. Nothing outside the painting reads the places moved.
- **The glide** (2.1): when a new drawing comes, each node goes from its old place to its new one in about 150 ms,
  eased, found by its key; the new wires and the marks show at the end. The host asks for it when the file of the
  function shown changed, not for another function. No glide when `appearance.reduced_motion` is on; until the user sets it,
  it is what the system asks for: `prefers-reduced-motion` in the browser, read when the page starts; on the desktop, what
  `craft-platform` reads (the animation effects of Windows, "Reduce motion" of macOS, the portal, GNOME or KDE on Linux),
  followed while the window is open. Where the system gives no answer, it is off.
- **Tooltips** come from the index of the `Drawing`: the full name of what a node calls, the value of a wire,
  the values over the iterations of a loop (6.1), each cut at 200 code points (notation 2.3).

### 11.5 The apps

**`apps/labcraft`**, the desktop app: eframe with wgpu (DX12, Vulkan or Metal), the window of `ide` (12.7), and what 12.9 says of
editing. This section says how it reads a folder, follows it and shows a trace.

The state of the view and the `view.*` commands are in `engine::view`,
and the folder is read, checked and drawn by the code that `labcraft-cli diagram` and `diagram.svg` use
(`engine::drawings`), through `engine::Workspace`. The app makes a session of `engine` for each folder it opens, its
root that folder and its libraries those of `--lib-path`, on the disk; it watches the files and calls `Session::files_changed`, and hands the values of `--style` to
`Session::set_style`: neither is a command, the first coming from the system, the second being a tool to tune the
notation. A command of the session that writes a file marks the view stale, and the next `view.*` command reads the
folder again. The command line is cli.md, section 8.
Only a change of a program file (`.lcf`, `.lct`), of a manifest `labcraft.toml` or of a folder is a change: a log that a bench writes into its
folder checks nothing again. The changes of the 50 ms after the first are taken together, a window that does not
move. Each path is watched on its own, before it is read; a path that cannot be watched is the only one looked at
every second. The folders of the libraries of other folders (commands.md 9.12), but the home folder and a whole disk, are followed the same way
(`apps/labcraft/src/linked.rs`): the check names each one to the app before it reads it (`engine::linked::Follow`), there or not, then
those that are left. As the watch of a folder does not see it renamed or replaced, the folder above is watched too, for that name
alone, and every second each is looked for. With `--style FILE`, the session draws with the values of `FILE` (notation 10), watched in its folder
and read again within the same 50 ms, and publishes them with the drawing, which the canvas paints with.
The trace (cli.md 8): after each command the thread of the session publishes the
drawing, then calls `Session::look_at_trace`, which reads the trace of the function shown when the drawing is new or
the file of the trace changed (its length or its time), and publishes the overlay and the `trace` part, the diagnostics
of reading it joining the report; and it calls it every second, when no message comes. The trace read is kept with
the drawing: choosing an iteration (`view.set_state`) works the values out again from it, without reading the file, and
publishes them with the trace and the iterations chosen, from which the canvas works out a series. The trace read thus
stays in memory while its function is shown, within the limits of reading (cli.md 7.4), one copy shared by the
session and the canvas; while a new one is read, the one shown stays, so that its values do not go away meanwhile. The arm shown of a
structure is the one the developer picked, else the one the run took; the picks give way when an iteration moves or
another trace arrives (notation 6.1). The trace is looked at, not
watched by `notify`: it may be in a folder above the one open, and a second is the time a person reads a run in. A trace
replaced while it is read is read again, three times at most. `Session::open_trace_at` takes a trace that the window
chose anywhere on the disk, which a command cannot name (commands.md 2): not a command, as `files_changed`, nor is
`Session::export_at`, which writes the picture of `diagram.export` where the save dialog says. The engine writes the SVG; the app
gives it what draws a PNG from it (`Session::with_png`, `apps/labcraft/src/picture.rs`), so that `resvg` with its texts, and the font, are in the desktop app alone. The sending of a report is there too (`apps/labcraft/src/send.rs`), on a thread of its own: only the form of the window asks for it (`Outward::SendReport`), never a command. The watcher
leaves out every path under a hidden name below what it watches, which a walk never reads: a run renaming its
`.partial` in `.labcraft/runs/` would check the folder again.

- **The session** of `engine` runs on a thread of `format::STACK_SIZE`. It holds the state of the viewer: the
  folder open, the function shown, the view state that the file does not hold, the preference, the trace. The
  window sends it commands through a channel (`view.open`, `view.show_function`, `view.set_standard_view`,
  `view.set_state`, `view.open_trace`, commands.md 6.5), and reads its state; the drawings come back as
  `Arc<Drawing>`. While a drawing is computed, the one before
  stays on screen; a function that is no longer drawable keeps its last drawing with its diagnostics
  (scenario 6, point 3).
- **Watching.** `notify` (CC0-1.0) watches the folder, the folders of `--lib-path` and those of the libraries of `dependencies`, without
  following symbolic links (cli.md, section 1); the changes of 50 ms are taken together, then the session checks
  again what they touch and draws the function shown. The trace shown is looked at every second, and read again when
  a run has replaced it. File
  change to new drawing within 200 ms (scenario 6, point 3). When the system refuses to watch more (a limit of
  watches), the app says so and looks at the files every second.
- **Fonts.** `craft-ui`'s `UiFonts` installs them: Hack first in the family of the notation, Inter Regular for
  the panels, which the developer can change (notation 2.3), then the faces of `craft-fonts` when the build embeds
  them, the fonts of the system and the emoji. egui and eframe are built without `default_fonts`; behind those faces,
  `craft-ui` embeds egui's default faces (Hack, Ubuntu Light, egui-icons) and its subset of Inter, as they are on the
  desktop and deflated in the web page, which the build script of its crate `craft-ui-contract` makes from
  `epaint_default_fonts`. `cargo xtask layers` checks both in
  the graph: no `default_fonts` feature, and no crate but that build script reading `epaint_default_fonts`. Hack (MIT
  and the Bitstream Vera licence) and Inter (OFL-1.1) are in `assets/fonts/` with their licences, and every face that
  a build embeds, those of `craft-fonts`, the emoji face and those of `craft-ui` included, has its line in
  `ATTRIBUTION.md`; `cargo xtask assets` checks in `ci` the lines of the files of this repository.

**`apps/labcraft-web`**, the same window in the browser: eframe on WebGPU or WebGL2. The session runs in a Web
Worker, and the page sends it the same commands as JSON. The page keeps the files it gave the worker, so that a
trap of WASM (section 5) restarts the worker with a new session and the same files. The page knows the command
in flight: when a drawing trapped, that function is not drawn again and shows `LC0099` with its last drawing;
when another command trapped (`view.open`, or checking again after a change), the worker restarts once for
that set of files, and a second trap shows `LC0099` for the folder until another folder is opened, `Download` giving the
files that the page holds. A file that traps
cannot restart the worker forever. The drawing crosses to the page in a compact binary form (`postcard`, MIT or
Apache-2.0), through the derives of `serde` that `diagram` has behind its feature `serde`: a token of the theme as its
index in the table of the theme, which the worker and the page share, being one build, and refuse when it names nothing;
the warnings of the drawing stay behind, with the report. A test sends the drawings of the viewer through it and back,
natively and in WASM (section 11.6). It opens the
bundled examples and libraries (`libs/embedded`) or a folder dropped on the page, walked with the limits of
section 6 and read once; there is no trace in the browser (scenario 6, point 7). The fallback faces are the served faces of
`craft-ui` when the build has them; otherwise a character that Hack lacks shows in its cells as a missing glyph.

CI builds the site and keeps it to download, and each release has it as a zip, to serve with any static server; it is
not hosted.

- **Build.** Trunk 0.21.14, as the Craft apps build theirs: `cargo xtask web` runs clippy for WASM, then
  `trunk build --release` into `target/web`, which holds the page (`labcraft-web`) and the worker (`labcraft-worker`),
  two binaries of one crate, each optimized by `wasm-opt`. `cargo xtask web-serve` serves it on the loopback. eframe
  draws on wgpu: WebGPU, or WebGL2 when the browser has no WebGPU; `?webgl` asks for WebGL2.
- **What is tested without a browser** is a library: what the page and the worker say to each other, in `postcard`
  both ways, a message refused when bytes are left after it (`protocol`); what the worker does with each message,
  a session of `engine` on the files in memory (`engine::Memory`), its root `/folder` (`host`); what the page
  knows of its worker and does when it traps (`supervisor`); the walk of a folder (`folder`). Natively, and in WASM by
  `cargo xtask wasm`.
- **A worker says when it listens** (`Ready`), once its WASM is loaded: a message that comes before is lost, so the
  page sends nothing until then, and one message at a time. It names each function just before it draws it
  (`Drawing`), through `Session::before_drawing`, which `engine` calls before each drawing, whichever command draws
  (`view.open` draws the first function, or that of `Session::open_on`): a trap after that name is put down to that
  drawing, any other to the folder.
- **After a trap**, the new session opens the same files and shows the function shown before: `Session::open_on`
  makes `view.open` show it, when the folder has it, instead of drawing and opening the first function. A function
  whose drawing trapped is never drawn by it: `Session::skip_drawing`. Neither is a command, as `files_changed` is
  not: only the page knows what trapped and what it shows. The state of the view that the file does not hold (the
  tab of a `match`) starts again.
- **A folder dropped or chosen** (the dialog of the browser, which gives the path of each file) is not judged by the
  page: it gives the session the tree that a walk of `engine` sees, its folders, its program files and its manifests, and that walk
  judges it with its bounds and its diagnostics (`LC0010`), as on the desktop; a test compares the two on a tree that
  passes every bound. The page only bounds what it lists and what it reads (`folder::plan`): no hidden folder; a
  folder deeper than the walk goes, given empty, so that the walk says it left it out; the first 100,001 program files
  in the order of their paths; at most 400,000 files and folders listed of a drop; each file read one byte past the
  largest file that `check` reads, so that a larger one is still refused by its size; and 64 MiB of them in all,
  the page saying where it stopped. The dialog lists files only: an empty folder too deep for the walk,
  which a drop and the desktop report (`LC0010`), goes unseen from it. The page keeps the files for a restart and holds them about three
  times while it sends them; the worker, about twice while it takes them, then once. A drop of files and folders
  together opens them as the files of a folder named `dropped`.
- **Large folders.** The lists of functions and of diagnostics lay out only the rows in sight; the page takes what the
  supervisor shows once after each message, not at each frame; the worker sends the functions and the text of
  `Problems` only with a new report, and a drawing only when it is a new one.
- **A failure** of a command is said until the next one that succeeds. A worker that never says it listens (its WASM
  could not be loaded) is said as such, not as a trap of the folder, and not started again for the same files. The
  preference of the standard view kept in the browser is the one the session has: a command that trapped changed
  nothing.
- **The preferences** (theme, standard view everywhere) are kept in the storage of the browser; the theme and the motion
  follow the system until they are chosen. What the system asks for is the default of the key (`Ide::set_system`), asked at
  each start and never stored: another setting that changes stores neither.
- **The address** (`link`, tested without a browser): `?folder=` names a bundled folder and `?fn=` its function;
  a function without a folder is one of the examples, and the examples without a function open on `check_voltage`, through
  `Session::open_on`, so that no other function is drawn or opened; the link of the start page opens them on
  `projectile` (12.9). A folder that the viewer does not bundle opens
  the examples, and a function that the folder lacks its first function; the page says so, the second until another
  function is shown (`supervisor`). An address is anyone's to write: the page does not repeat a folder that it does
  not bundle, and takes as a function only a name of letters, digits, `_` and `.`, of 128 bytes at most. As the
  developer moves, the page writes the address of what is on screen, without a new entry in the history, and the name
  of the function in the title: the address is always a link to it. A folder of the developer's has no address.
  `?webgl` stays in it.
- **Welcome and loading.** The top of the window says in one line what LabCraft is, that the files opened stay in the
  browser, and links to the repository. While its WASM loads, the page says what it loads; when it cannot start (no
  WebAssembly, a file that does not load, eframe that finds neither WebGPU nor WebGL2) it says why, in place of the
  canvas. Until the first drawing, the canvas says that the folder opens.
- **The smoke test**, `cargo xtask web-smoke`, serves `target/web` on the loopback and opens `?smoke` in headless
  Chrome, as a browser opens it, then `?smoke&webgl`: a runner has no GPU, so both draw with WebGL2 on SwiftShader,
  the first by falling back to it. The page opens the examples, traps its worker once it drew, and posts to the server
  whether a new worker drew anew, not the drawing the page kept; CI fails otherwise. Then scenario 8 of [acceptance-m1.md](acceptance-m1.md), through the host the window talks to: it adds `core.not` to `check_voltage` and wires `in_range` to it, undoes until its copy of
  the file is the bytes it opened, and redoes; sets `editor.mark_fixed` in the store of the user and `editor.drag_pans`
  in that of the project; and posts the zip of `Download`. The server unpacks it in memory with the `zip` crate,
  refusing an entry whose path would leave its folder, and fails unless `check`, run in the process with the
  libraries shipped, gives no error, the file edited differs from that of `examples/` and holds the node, every other
  program file of `examples/` is there byte for byte, and `.labcraft/config.toml` holds the key of the project. With the zip
  saved, leaving the page must ask nothing, but while a letter typed in the field of `Rename` is not written. The page
  gives up a zip that takes minutes to unpack, while it draws, then opens that zip as one dropped, which must give the same name and the same files, and loads itself again (`?smoke&reloaded`) and reports whether its session holds the setting of the user. WebGPU
  itself is seen only in a browser that has it. The server serves only the names of `target/web`, on the loopback, one
  request at a time.
- **The order of a trap.** A trap is put down to a drawing when the message that names it reaches the page before the
  error of the worker. Messages of a worker come in order, but the HTML standard does not order them with its error;
  Chrome kept that order 400 times out of 400 with a real trap. Were it reversed, a drawing that traps would count as a
  trap of the folder: two would close the folder with `LC0099`, never a loop.

**`labcraft-cli diagram`** (cli.md 7) reads, checks and draws through `engine::drawings`, as `diagram.svg` does, and
writes the files, with `craft-atomic`: an SVG of 20,000 nodes can pass the 4 MiB of a command result (commands.md,
section 2), which `diagram.svg`, the way in of MCP, keeps. Both give the same SVG and the same report, but the paths
of the files, from the same code, which a test compares on `examples/`.

### 11.6 Tests

| What | Where | Scenario |
|---|---|---|
| The metrics, the cells, the Unicode version of the tables, the SHA-256 of Hack | `types` tests, `apps/labcraft` tests | 6 |
| The SVG of each function of `examples/`, `docs/rfc/` and `libs/`, as its file gives it and with every node in standard view, compared byte for byte with a snapshot, native and WASM | `tests/harness` | 6.2 |
| The rules of 2.2, checked on every drawing by a checker of their own, not by comparing with an output: no wire crosses a node, a label, a pill, a band or a wire name, no bubble covers a node, a pill or another bubble, parallel wires 8 units apart, nothing but error wires below the main chain, which no other wire crosses, except the way into a terminal of the bottom side of a block; in a body whose file places a node, the one rule that still holds there: no wire crosses a node | `tests/harness` | 6.1 |
| The figure of stability: a neutral node on each data wire between two nodes, the nodes that move, and those whose column holds other nodes or another order (2.1) | `tests/harness/tests/figures.rs`, `cargo xtask figures`, in the summary of the job `checks` | 6.3 |
| The size of each example and the zoom at which it fits whole in the canvas of the window (notation 7), a figure without a threshold | the same | — |
| The SVG of `diagram --trace` for each case of the corpus of runs that traces, as a snapshot in `tests/harness/snapshots/trace/`, native and WASM; every trace of that corpus fits its drawing, no event ignored | `tests/harness` | 6.7 |
| The contrasts of the tokens (notation 8) | `diagram` tests | |
| The drawings that the web viewer sends, through `postcard` and back, the same bytes again: every function of `examples/`, `libs/` and `docs/rfc/` as its file gives it, in standard view and in tabs; those of the corpora of scenarios 2 and 4, with their marks; a function not drawn; an icon with every kind of segment. A token that the theme does not name is refused both ways | `tests/harness` | 6.1 |
| Every function of the repository painted on the canvas without a window: both themes, unfolded and in tabs, each arm shown, at the three zooms of notation 7; no colour of an unknown token. The tabs, the glide, the zoom, the font installed by the canvas, the grid | `tests/harness`, `editor` tests | 6.1 |
| The seven families of scenario 4 through `diagram`, native and WASM, and Traces through the reader | `tests/harness`, `apps/labcraft-cli/tests` | 4 |
| Maximum nesting through `diagram`: 256 levels on the stack of a worker, as for `format` (section 4) | `tests/harness` | 4 |
| Placing and routing within 2 s and 512 MB, 1,000 nodes within 1 s, the median frame of the preview of a drag just under its budget within 4 ms (12.4), reading a trace within 5 s and 512 MB, and `diagram --trace` as a whole within 7 s and 1 GB, on the corpora and on cases built to cost the most (wires over many columns, deep chains of structures, values kept just under 384 MiB): `cargo xtask bounds` | `tests/harness/tests/bounds.rs` | 4, 6.4 |
| File change to new drawing within 200 ms, through the session and the watcher, without a window; such a test of the clock goes in `timing.rs`, which runs alone (`.config/nextest.toml`) | `apps/labcraft/tests/timing.rs` | 6.3 |
| The test-group `clock` of `.config/nextest.toml`: `timing.rs` and every test of `apps/` that bounds a duration from above against a budget, one at a time, which `cargo xtask test` runs last, alone, after every other test. `threads-required` keeps the other tests out, not the windows, servers and processes they leave closing, which take the processor while the clock is read (#420). A test that only bounds a duration from below, or a wait far above what it waits for, which only turns a hang into a failure, stays out; no test is retried. Each file of the group checks that its filter still names its tests | `apps/labcraft/tests/timing.rs`, `elsewhere.rs`, `agents.rs`, `session.rs` | — |
| On Windows, the whole of `elsewhere.rs` in the test-group `clock`: beside other tests, a connection relayed by `labcraft-cli mcp` may be reset as it closes, or a question may stay in the window that was not chosen. The lock of the file keeps its tests apart under `cargo test`, but nextest runs each test in a process of its own. The file checks that the filter still names it | `apps/labcraft/tests/elsewhere.rs` | — |
| The web viewer: the messages of the page and the worker, the session of the worker on every bundled function, a drawing that traps (the first function's included) and a folder that traps twice, the walk of a folder at its limits, the zip of `Download` read back by another reader and by the page, and the zips that the page refuses, natively and in WASM; the page in headless Chrome, which draws, traps its worker and draws again, then plays scenario 8 of [acceptance-m1.md](acceptance-m1.md) | `apps/labcraft-web`, `cargo xtask web-smoke` | 6.5 |
| Every example opened, no file changed | `apps/labcraft/tests` | 6.6 |
| Fuzzing placement and routing (target `diagram`, which also checks the rules of 2.2), and the reader of a trace | `fuzz/` | 4 |
| 60 frames/s with 1,000 nodes and 2,000 wires, on a reference machine | by hand, before a tag: `cargo xtask frames`, its motion of 12 s, then the window moved by hand | 6.4 |

`cargo xtask wasm` also builds `trace`, `diagram` and `editor`, and passes the snapshots there.

## 12. Editing

The contract is in the
[spec](language-spec-v0.md) (section 11: what `layout` holds, a node known by its name), [commands.md](commands.md)
(9.1 the editing model, 9.4 the catalog, 9.5 the agent), [diagram-editing.md](diagram-editing.md) (2.4 editing by
hand, 2.6 the keys) and [ide.md](ide.md) (the window); the scenarios are [acceptance-m1.md](acceptance-m1.md).

The file is the truth, and the editor never writes a file itself. A gesture becomes a command of
`engine`, which edits the text, writes it in canonical form and keeps the step; the drawing is made again from the
file, as when an agent writes it. An editing command targets a section of a file (`body`, `layout`, `panel`…), not the
canvas: the panel is edited with the same commands, selection, undo and `batch` as the diagram.

### 12.1 Crates and layers

| Layer | Crate | For editing |
|---|---|---|
| L1, L2 | `graph`, `format` | The entries of `layout` of spec 11 (`frame size`, `input x at y`, `output x at y`), `terminals` and `outline` (spec 11.2 to 11.4), holes `?` (spec 5.1) |
| L3 | `check` | Judges them (`LC5004`, `LC5007`, the codes of 11.2 to 11.4). The places of the terminals of a compact block and the geometry of its outline are worked out there once (`places`, `outline`), for `check`, which judges them at every size a block takes, and for the drawing and `edit`, so that the three never disagree; unchanged otherwise |
| L4 | **`edit`** | The editing operations on the text of a file: text in, text out, and what changed (12.3). No history, no file, no thread; what it needs of the check and of the drawing comes through a trait, but for the reading of an outline, which it takes from `check` (`outline`), as the drawing does |
| L5 | `diagram` | Stable placement around what is fixed; the preview of a drag (12.4) |
| L6 | `engine` | The editing commands, the history, the revisions, the journal, the settings, the gesture lock (12.5) |
| L7 | `editor` | The canvas turns gestures into intents (12.6) |
| L8 | **`ide`** | The window of LabCraft, once for the desktop and the web (12.7), on the canvas of `editor` (L7), hence a layer of its own |
| L7 | `mcp` | The direct tools, `commands_execute`, attached to the window (12.8) |
| kit | **`kit-i18n`**, **`kit-text`**, **`kit-text-egui`**, **`kit-shell`** (in `kit/`) | The pieces of the window that are not about LabCraft (ide.md 11; 12.7) |
| apps | `labcraft`, `labcraft-web` | The window; the control channel on the desktop (12.9) |

`cargo xtask layers` has a rule for `kit/`: a crate of `kit/` depends on no crate of LabCraft (`labcraft-*`), and
`kit-i18n` and `kit-text` depend on no UI toolkit. They sit outside the table of layers, as the crates of `craft-libs` do, and are
offered to `craft-libs` once stable (ide.md 11). `edit`, `ide` and the crates of `kit/` are in the list of `cargo
xtask wasm` (section 7), with `engine`, `editor` and `labcraft-web`.

### 12.2 `graph`, `format` and `check`

`graph` and `format` read and write the new entries and keep them in canonical order (spec 5.2): writing is
`format` alone, so every command that succeeds writes the canonical form of each file it touches, comments in place
(spec 5.2). `format` keeps the spans of what it reads, so that `edit` can name what it changes by line, as
`node.set_label` does (commands.md 9.4). `check` judges the new entries as it judges the others; a hole is
`LC2101`. These crates have no notion of an edit.

### 12.3 `edit` (L4)

The operations of the catalog of commands.md 9.4, as pure functions over the model: each reads the files it needs
(their text), applies one operation, and returns the new texts with what it named and renamed (commands.md 9.3), or
an error of section 3 of commands.md (`edit.unknown`, `edit.ambiguous`, `wire.type_mismatch`, `wire.occupied`,
`name.taken`, `file.unparsed`…). The rules of the gestures that change the text are here, once, for the IDE and the agent:
the name that an insertion gives (N-14), a value bound to an output that takes the name of the output and gives it
back when unwired, the hole written where the text cannot leave a place out, the `layout` line that follows a rename,
what a delete removes with a node (commands.md 9.1, notation 2.4).

```rust
pub struct Files<'a> { /* the texts the operation may read, by path */ }
pub struct Edited { pub texts: BTreeMap<String, String>, pub names: Names, pub renamed: Vec<Renamed> }
pub fn apply(files: &Files, op: &Op, check: &dyn Judge) -> Result<Edited, EditError>;
```

`Op` is one variant per command of 9.4, read from its parameters by `engine`. `Judge` gives what an operation must know
of the checked program, from the kept check of the session, so that `edit` reads no library itself: the signature of a
call (`callable`), and the errors of a file with a text in its place (`errors`), from which `edit` tells a wire of the
wrong type: one that adds an error of type (`LC30`) to the file is `wire.type_mismatch`. Scopes and cycles
are read from the file alone, in `edit`. `Judge` also gives what an operation must know of the drawing, which
`diagram` (L5) computes above it: the place and the box of a node placed automatically (a move by `[dx, dy]` of a free
node, the top-left corner of what `fragment.copy` copies, where `structure.surround` puts the structure), and the
smallest size of a frame (`frame.resize`, `Judge::frames`, from `BodyDrawn::least` and `Placed::least`, which the
placement gives whatever the `frame` entries). `engine` implements it from the kept check and the drawing of the function,
so that `edit` stays below `diagram`. `Judge::places(file, text)` gives each node of the drawing
of `text`, where it is in its frame, in units: `engine` checks the text with the others in memory, unless it is the
one on the disk, and draws it in the view state of the window and the values of the notation in force, so that a
move starts from what the window shows. `node.move` and `node.place` make or change the one entry of the node (its
view kept), and give a label first to a node that the section cannot name, from the name of its line or of what it
calls. `Judge::wires(file, text)` gives each wire of the
drawing of `text` that a `wire` entry can name, one per reader: its name (`reading -> verdict.a`, `WireOf::entries`),
its value, its body and its path in the frame of its body. `wire.route` finds with it the wire it is given.
`Judge::open_wires(file, text)` gives each open wire of that drawing (`wire v -> ?`): its value, its body, its free end
and its waypoints, so that `apply` takes the trunk of an open branch from the body that binds its value alone. After every
operation, `keep::routes` compares, for each `wire` entry of a node that the operation changed, the inputs that its value
reached in the drawing before and reaches in the one after, and makes the entry name the wire that it named (commands.md
9.1). The value of a wire drawn is the one that its name reads in the body of the wire (`Bindings::read`, R-3), with every
name that a line `x = y` gives it (`Bindings::wires`), as `check` counts it. `WireDrawn::body` numbers the bodies as the
drawing walks them, each before those inside it, in the canonical order of the lines (spec 5.2). An operation can leave the
lines of `Edit::file` in another order until the text is written, so `keep::bodies` asks for the canonical one. The input at
the edge of a structure bears the names of the value that crosses there, which `keep::reads` finds from what the structure
reads. An operation that puts another value on an occupied input (`wire.connect`, `input.set_constant`) says so in
`Edit::replaced_input_of`, the node of that input, so that the entry of the wire it removed goes with it; the others have
nothing to say. A file where no such node changed is not drawn for it. Then `apply` makes each junction follow its trunk
(notation 2.5): an entry that the operation left as it was, whose first point lay on another wire of its value in the
drawing before, gets the point at the same distance from the start of the same segment of that wire in the drawing after,
cut to its length, or loses it when that wire has another number of segments and the point is no longer on it. In the body
that binds a value, its wires start at one point, by whatever names they are read; inside a structure, they start at the
notch of the name that is read, and two names have two notches. `follow` looks for a trunk among the wires that start at the
point where the branch starts, which are never those of another value of the same name (R-2, R-3). There, in `wire.route`
and in `layout.arrange`, an entry finds the wire that it designates through one index of the wires, by their value, their
input and their node (`route::Wires`), and costs about the wires that it can name. Only a file that has a `wire … via` entry
is drawn again for it. The commands of a batch share their last four drawings *(proposed)*, each kept with every text in
memory that it read, so the text after one command, which is the text before the next, is drawn once. No operation has to say what becomes of the entry of a notch (`input total.k at 48`, spec 11): `Edit::read` keeps the ids
of the structure and of the value that each entry names, and `Edit::finish` gives the entry the names that they have then, or
removes it when one is gone (`notches.rs`; `outputs.rs` for that of an output, `output scaled.latest at 152`). A notch is in no body, so the search for a cycle in the text that a command writes
(`cycle.rs`) asks `check` whether the value of one depends on its structure (`Judge::notches_in_a_cycle`), when the command changed the program or
its notches. `notches::readers` gives the notches as readers of their values to the commands that move the node that gives one. An operation never writes a file that does not parse: `apply` reads back each text it gives, and a
text that does not read is `internal`, a bug of `edit`, which the fuzzing looks for (12.10).

### 12.4 `diagram` (L5)

- **Placement around what is fixed.** The fixed nodes, the terminals at their height, the size of the frame,
  negative coordinates (spec 11). The placement still depends on the file alone (notation 2.1); that a small change
  moves few nodes is a figure, measured as the figures of stability (`cargo xtask figures`), not a memory of
  the previous drawing.
- **The preview of a drag.** While nodes are dragged, nothing is written: the canvas moves their shapes and asks
  `diagram` for the wires that the drag draws otherwise, `diagram::preview`, which
  routes again with the router the bodies where they stand, around the drawing as it is, as the drawing after the drop
  routes them, within a budget of 4 ms: the wires that touch the nodes dragged take their new routes, and
  so do the other wires of those bodies whose route the drop changes, though their nodes stay, so that nothing changes
  shape at the drop (#707). Over that
  budget, on a large function, the wires that touch them go on a square route through the middle, and the others stay.
  At the drop the command writes the file, and the new drawing replaces the preview without a glide of the moved nodes:
  the wires keep the route of the preview, unless what is placed automatically moves (a node, a terminal of a frame) or
  a frame grows across; a figure of `cargo xtask figures` counts the other wires that still change at the drop, as the
  figures of stability count the nodes that move (#363). The new drawing of a function of 1,000 nodes comes within 300 ms *(proposed)*, off the
  thread of the window; the canvas keeps the preview until it comes, so no frame waits for it.

- **One box per shape**: the box of a shape is that of `diagram::extent`, which the canvas uses to hit,
  to cull and to fit. A hit on a node is a hit on its box; a hit on a wire is within 4 units of
  its route.
- **What the preview reads.** `diagram::preview(&Drawing, &[usize], by) -> Preview` reads the drawing alone: the nodes
  that move (those dragged and every node inside a structure dragged, `carried`), the bodies that go with them
  (`bodies`, whose wires move whole), and the shapes of each wire that reaches a node dragged from outside, each of its
  readers from its start to its end, the end that moves moved, on a square route through the middle (`wires`). It
  computes nothing of the placement, so no part of `drawing` is called again during a drag; `drawing` itself is cut into `sizes`, `place::place`, `shapes` and `extent_and_margin`. A drag
  of 100 nodes of the function of 1,000 is timed by `cargo xtask frames` (12.10). For a move by `[dx, dy]` of a node
  placed automatically, `Judge::places` gives where the drawing puts each node in its frame, `Drawing::in_frame`, from
  `BodyDrawn::origin`, the origin of the coordinates of `layout` in each frame (spec 11); `Placed::view` says the view
  that its entry writes, for the inspector. So that a node goes where it is dropped, a frame keeps its origin: in a
  loop or an arm, the axis of the chain stays where the placement puts it, and a node fixed off it bends the chain
  (notation 2.1); what the frame of a loop or of an arm in tabs grows upward stands
  above the block of its structure (`Sized::over`, `Placed::over`), which the placement of the body around does not
  count, so that the structure keeps its place and the frame around grows upward instead. What a frame grows to the left is
  in the block of its structure (`Sized::back`, `Placed::back`), which starts that much left of the corner that its entry
  gives (`Placed::corner`); without an entry the block stays, and the canvas follows the origin, which goes right, for a
  waypoint or the end of an open wire as for a node (`shift_between`). The routes are found from the left edge of the
  frame and kept from its origin (`Routing::lean`). What such a frame grows downward raises a structure off the chain, which stands on what is below it: the canvas follows its frame (12.6, #724),
  and the frame of the function too, whose axis follows the first node of its chain (#755). The scenario 5 test holds
  both, the scroll of the canvas counted, moving each node down and up.
- **One router for the preview and the drawing** (#363). The routes of a body are made from what its placement leaves (`Routing`, by body in
  `Drawing::routing`, which the web viewer gets too, empty for a body past the budget below): where each node stands and
  what it reaches across, up and down; where each wire leaves and reaches its terminals, at a node from the corner of
  that node, at a terminal on the right of the frame from its width; the waypoints of the file, the axis and the frame.
  `layout_body` routes it, and the preview routes it again with the nodes dragged moved, through the same function
  (`Routing::routes_where_they_stand`): the columns of the routes where the nodes stand, as in a body where the file
  places a node, which the body is once one is dropped. The wires of a value are drawn by the same two functions in both
  (`net_shapes`, `to_frame_terminals`), so when the drop moves nothing else, the preview and the new drawing route the
  same input and draw the same routes. The preview keeps the frame as it is drawn. The budget of 4 ms is a number of
  nodes, wires and waypoints of the bodies that one preview routes again, `PREVIEW_WORK`, 400: in release,
  routing again a chain of 100 nodes where each adds the two before it (300 nodes and wires) took 2 ms, one of 200 about
  4 ms. `cargo xtask bounds` times it just under the budget, 60 frames of a drag, whose median stays within 4 ms on the
  machines of CI, on two shapes: the chain of `frames_case` cut to 132 nodes, which counts 395, one node or 20 together
  (#708); and 15 calls whose wires cross over up to 5 columns, with a value read in all 15 columns, 64 of its wires by a
  waypoint, 381, one node or 10 together (#713). For about the same count the second costs up to twice the
  first: on the Linux machine of CI the medians are about 0.8 ms and 1.5 ms; on a Windows laptop with a Core i7-8550U, two to
  three times slower, 2.6 ms and 3.5 ms. A wire by a waypoint is held against each wire of its value once, however many rounds it takes to find
  the one that it starts on. The drawing reads no clock, which WASM lacks, and a count gives the same preview
  everywhere.
  Past it the preview keeps the square route, as the drag of 100 nodes of the function of 1,000 that
  `cargo xtask frames` times does; a move by nothing routes nothing again. The second
  tries of wires that cross nodes (11.3) have a budget of their own, the same in the preview as in the drawing: on that
  laptop, a body of 130 nodes thrown one over the other, which spends it all, takes 10 ms a frame (#795). The searches for
  the wires that go back a little to the left have as much again, in the preview too.
  The preview routes again the body
  where a node dragged stands (#707) even when no wire reaches it, and `Preview::others` holds the other wires of the bodies
  routed again whose routes as drawn (`stubbed_net_shapes`, the stub of a field included) differ from the drawing, with
  their pills and their names as the drawing draws them, which stand where their ends do; a wire drawn as it is stays
  out, so that the canvas does not paint it again on each frame. The canvas draws them only while the drop stays in the
  frame of the nodes: over a frame that it would enter, or a constant over its terminal, they keep their routes. The tests of `diagram` hold the
  preview to the drawing after the drop, every wire of the body (`tests/preview.rs`); the figure of the drop drags each
  node of each example 16 units across and 40 down, and counts, among the drags that put the node where it was dropped
  and after which nothing else moved, those that the drop draws as the preview did, and the wires that the preview left
  where they were whose route changed at the drop.
- **The preview of a square that slides**, a notch, an output or a square of the function (`diagram::preview_slide`), goes by the same router and the same
  budget: the body around the structure, and that of a loop or of the function, are routed again with the height of the square changed in `Routing::ends`. The nodes stay, so
  a body that the file does not place keeps the columns that the placement gave it (`Routing::columns`). It gives
  every group that the drop draws otherwise, those of the frame itself included: the square with its name, what stands outside of the function for an input, and in tabs the
  wires between the square and the arms, whose vertical can still change at the drop when several values enter or leave. An open wire that
  starts at an output, or at an input of the function, follows it by its first bend. Two things wait for the drop: a square without an entry that this one
  had pushed down and frees, and the frame of the function, which grows. Of two squares that the file puts less than 4 apart, both move until then. The editor shows it for a drag and for a run of presses of Ctrl and an arrow
  alike (`edge::Sliding`); meanwhile it leaves out the halos of the wires drawn otherwise, and of the marks of the diagnostics what they draw again of
  those wires and of the square, which stand where they were.
- **The ports.** The drawing lists its terminals as ports (`Drawing::ports`, `Port`), not in the SVG:
  where a wire meets each, the node or the frame it belongs to, its body, whether it takes a wire, its name as
  `wire.connect` names it (commands.md 9.2: `sq.b`, `msg.parts.2`, `n.after`, `output y` for an end, a value or
  `node.output` for a start; empty for what no command wires yet), what it holds (a wire, a constant, a default, a hole,
  nothing), each value that it reads in an array or in a range (`Port::in_parts`), and the style of a wire
  from it. Its types are listed once each (`Drawing::types`), with what the rule of
  fit reads of each (`Drawing::type_keys`, `labcraft_types::FitKey`: a number, its kind and its unit, `duration`, a
  type of no parts, or the shape that the table gives the others), so that the drawing judges a type without the table
  and its size grows with the number of types, not with its square. `TypeTable::fit`, the rule of `check`, reads the
  same keys. An input judges a wire by what it takes (`graph::Expects`): the type that its signature declares; for a
  primitive, its fixed type (`f64` without a unit), its family (an array of a type variable: an array of as many
  dimensions), or the type of the input of the same type variable that holds something (a number when nothing does);
  anything when the call settles it. `diagram::wiring(&Drawing, port)` judges a wire from a port to every other one, in
  the order of `wire.connect`: a field where a value itself goes (`takes_field`), out of scope (a body between that binds
  the name hides the value, R-3), a cycle (between the nodes of a body, a structure standing for what it holds, and
  through what reads an output of the function back, R-2), what the input holds, the type. A test holds it to the
  command on the functions of `examples/` (`apps/labcraft-cli/tests/engine.rs`), from both ends of each wire, with and
  without `replace`; what it leaves to the command, which judges again at the drop, is counted there: an input judged
  by its family or one whose type the call settles, where only `check` follows what the new wire changes downstream; a
  name that the reader sees for another value; the template of `string.format`, which no wire reaches (spec 5.4); and
  an input of the function to the output of its name (R-2).

### 12.5 `engine` (L6)

- **Editing commands.** Each command of 9.4 is a function of `engine::edits` that judges the parameters and the paths, judges `expected_revision`, reads the files through the `Workspace`, calls `edit::apply`, writes each text
  that changed (atomic writes, 10.8), records a step, checks the root again and returns the result of 9.3. A file is
  checked again by the kept check of the session (10.8), which reads what changed; `drawings::load` goes through the same
  kept check, so that a drawing never checks the folder apart from the check that the session keeps.
- **The registry** holds one table: for each command its data of commands.md 1 and
  what the servers need, as fields: `undoable` (it makes a step), `at_once` (it answers outside the
  queue of the MCP server: `run.status`, `run.set_element`, `run.abort`), `direct` (it is a tool of its own, 12.8),
  `window` (a command of the window, `project.*` and `view.*`), and the function that runs it (commands.md 1). The MCP
  server reads them; it keeps no list of its own.
- **The history** (commands.md 9.1) is one per project, held by its session, in memory: a list of steps, each with
  its author, its label, its time and, for each file it touched, the bytes before and after (`None` for a file made or
  removed), shared with `Arc<[u8]>` from one step to the next: bytes, since an external write need not be text. At most 1,000 steps and 64 MiB of texts: the
  oldest steps go. It is not kept on disk: closing the project ends it, and git keeps the rest. Undo writes back the
  text before of each file, when the file still has the text after; a file that changed since is `file.stale`, and the
  external write that changed it is a step of its own first (below). A new step drops what redo would replay.
- **The revision** of a file is the SHA-256 of its bytes, as lowercase hexadecimal, with `sha256:` before it; it is
  opaque to a caller (commands.md 9.3).
- **External writes.** The app tells the session of the files that changed (`Session::files_changed`, 11.5), and the
  session looks again before each command, so that `labcraft-cli mcp`, which
  watches no file, needs no watcher. It follows every `.lcf`, `.lct` and `.toml` file of the project, at most 10,000,
  a link and a folder whose name starts with `.` left out, from its first command: it keeps the bytes it
  last saw of each, 64 MiB in all (past them a file is followed by its
  size and time only, and a change of it from outside is no step), and reads a file again unless its size and time of change are those it saw, the file then being
  older than 2 s (a file system whose clock ticks slowly gives two writes of one tick the same time). A file whose
  bytes are not those it saw becomes a step signed `external`, and so does a file that appears or goes; writes whose
  files were modified less than 1 s apart, by the time the system gives them (the clock of the session for
  a file removed), merge into one step, of one file or of several, which has the time of the session, and a file written back to its bytes before the step
  leaves it. The step is a line of the journal, `"author": "external"` and `"id": null`. The commands of files
  (`file.write`, `file.rename`, `file.delete`, `file.format`) are steps of their caller, as the editing commands are,
  so that a write of the session is never taken for an external one; a file over `--max-file-size` is replaced or
  deleted with no step, since the history cannot keep it, and a write of the bytes the file holds makes none. Undo of a
  rename of the case alone, where the system compares names without their case, takes the old name for missing when
  the system reaches it only through the new one. In `labcraft-cli`, which runs one command per process, there is no
  history (commands.md 9.5).
- **A folder in a step** (`engine::edits::folders`). `library.create`, and `library.move` into a library that it makes, make folders and `library.rename` renames one, so a step
  can hold a change of a folder beside those of its files (`history::FolderChange`), done before them and taken back after them.
  `Workspace::rename` moves a folder at once, with what LabCraft does not read, and the session moves what it knew of its files
  with it, so that they are no external write. The changes of the step name its files under the new name; redo looks for them
  under the old one. When the system refuses a change, those before it are given back, and the error names what could not be.
  `engine::edits::write_changes` does so for the files of every command, of undo and of redo. The files are written before any is removed, but where names
  differ only by their case. `Workspace::remove_folder` removes an empty folder only: nothing is
  ever removed with what it holds.
- **The name of a library** (`library.rename`). What each `use` of a file finds comes from `check` (`DeclaredLibrary::imports`), and
  `labcraft_edit::rename_library` writes the new segment in the `use` lines and in the paths that start with them. When something of
  the project bears the new name already, the project is checked once as it would be, through a `Workspace` that shows the folder
  under its new name, and a `use` that would find another library refuses the rename.
- **A move to another library** (`library.move`, `engine::edits::moving`). `Checked::written` gives each name of a function or of a
  type that a file writes, with its library and how many segments name it: `engine` works out from it what each file will write,
  what would stay behind and the cycles, and `labcraft_edit::write_prefixes` writes it. The project is then checked once as it
  would be: each name must mean the same thing as before, each `use` find the same library, and no file get a diagnostic that it
  did not have. The rules of names (R-1) are so asked of `check`, and not written twice.
- **A library of another folder** (`library.add`, `library.copy_into_project`, `library.set_folder`, `library.unlink`:
  `engine::edits::linking`). The library is checked where it is, alone, then the project as it would be, before anything is written: each
  `use` must find the same library in both, and what `check` finds nowhere is what the command refuses. `check` reads a sub-library of a
  link only once a `use` names it, so that the second check sees a file that uses them all, and that is never written. A copy takes what
  `check` read of `dependencies`, until nothing of it comes from another folder. `engine::edits::compared` keeps the two reports for these
  commands and for `library.move`. `engine::edits::dependencies` changes the table in the text of a manifest. Every path written is under
  the root, and undo and redo refuse any step whose folder is now a link (`folders::are_in_place`), so that nothing is written in an original.
  `paths::folder_outside` is the one way to a folder outside, and `session::refuse_to_agents` keeps agents from it; the gate of a window
  asks it before it asks the user. `library.look` (`engine::edits::looking`) asks the same judges and writes nothing; what it describes comes from
  a check of the library as the only folder of a project that is not on the disk.
- **The files of a library of another folder**, `<linked>/meas/…`, have one way in, `engine::linked::reading::judge`, which finds the folder in the
  check of the root. `functions.list` parses each library once for what its files hold. A window shows one from a check for a run of a file
  that uses it, with the `dependencies` of the folder open (`engine::view::originals`), as it shows a shipped library; that check is kept with
  what it saw while a tab shows something of the library, and made again when the folder is read again and something of it changed.
- **A rename in the text** (spec 11, commands.md 9.1). `labcraft_edit::follow_renames` takes the bytes of a function
  before and after a write, pairs each name that a line lost with the one another line gained when the two lines are
  the same once those renames are applied (their tokens, comments left out, in the same body), pass by pass, each pass
  telling apart the lines that the renames found before it do (at most 64 passes, and 4,096 pairs of lines of one shape
  compared: past them, nothing is guessed), and rewrites in place
  the names of the `layout` entries that the pairs move. The session calls it on each `.lcf` of an external write,
  then writes the file again, unless it changed since, and records those bytes as the step's, and in `file.write` and
  `text.save` before it writes: the session is the reference. The `Text` panel calls it too, on its field, before it
  sends `text.save`, so that the field holds what is written; a revision returned that is not that of its text makes
  it read the file again.
- **`commands.batch`** applies its commands to the texts in memory, one after the other, writes once at the end and
  records one step; a failure writes nothing.
- **The gesture lock.** The window says when a gesture starts and ends (`Session::set_gesture`). Meanwhile an
  editing command of an agent waits, with the progress `waiting for the user` that its MCP call sees, and runs when
  the gesture ends; its `expected_revision` is judged then. Its client can cancel it while it waits. It waits at most
  30 s, then is `gesture.busy` and changes nothing (commands.md 3), so that a field left in the middle of
  a word never holds the queue of the server (mcp.md 5) for long; after that, until the gesture ends, the next ones
  are `gesture.busy` at once. A command that changes no file does not wait: a read, `run.start`.
- **The journal.** Every command that a session runs that can change something, from any author, is a line of JSON in
  `.labcraft/journal/<process>-<session>.jsonl`, or, for `labcraft-cli`, whose processes run one command each, in
  `.labcraft/journal/cli.jsonl`, the process holding the lock of that folder (10.8), and `cli.lock` while it appends to
  `cli.jsonl` or cuts it: the time, the author, the id, the parameters (cut beyond 64 KiB,
  the cut said), the result as a code (`ok` or the error) and the revisions of the files written. It is
  appended through `Workspace::append`, which the apps implement, at most 16 MiB per file, and the 20 newest files are
  kept, `cli.jsonl` apart, cut to its newest half when it passes 16 MiB. It is for replaying a bug: the crash reports of mcp.md 10 will be built on it. Git does not see it
  (commands.md 9.1). In WASM the journal is kept in memory, the last 1,000 lines. It never fails a command: a journal
  that cannot be written (a read-only folder) is given up, and so is one whose file is a link: a line never
  goes out of the project. A line names at most 1,000 files, and `files_cut` counts them all. `labcraft-cli exec` writes `cli.jsonl`;
  `labcraft-cli run` writes no line, since a run whose trace goes to `--trace FILE` writes nothing under the root
  (commands.md 8), and nor do the commands that the MCP server answers outside its queue (`run.status`,
  `run.set_element`, `run.abort`), which never reach the session. A command that can change something is one that
  makes a step or has an effect (commands.md 1: files, hardware, a run), and `commands.execute` is judged by the
  command it runs; a read (`file.read`, `functions.list`, `history.list`, `view.*`) is no line, so that what a window reads
  to draw itself never fills the journal.
- **What the libraries held** (commands.md 9.12, "Since last time") is in `.labcraft/libraries.toml`, which `engine::linked` compares
  at `view.open` and writes after each check that finds something else, for a window on the root of the project.
- **The recovery folder** of the `Text` panel is `.labcraft/recovery/`: a text that does not parse is kept there under
  the path of its file, and removed when the text parses again. When the project opens and a recovery file is newer
  than its file, the window says so and offers to take it back. The session writes and reads it through its
  `Workspace` (`engine::text`: `text.save`, `text.recovered`, `text.discard`, commands.md 6.7), so the web keeps it as
  it keeps the files.
- **The settings** are two stores (commands.md 9.7), merged key by key by `engine::settings`, the project first;
  `settings.set` says which one it writes. Both are TOML that `toml_edit` writes key by key, comments and unknown keys
  kept: a store of `craft-settings` merges a table into its file and never takes a key out, so a `Reset` would come
  back. A write changes only the keys that changed, in the file as it is then, read again: what another process wrote
  stays. The project's, `.labcraft/config.toml`, the session reads and writes through its `Workspace`. The user's is the
  host's: `settings.toml` in the folder that `craft-settings` resolves (`labcraft_cli::user_settings`), or the storage of
  the page on the web (12.9). The host gives its keys to the session (`Session::set_user_settings`); the command line
  writes them back at each change (`Session::on_user_settings`) and does not draw with them
  (`Session::draw_without_user_settings`), and a window reads them in what the session publishes
  (`Published::settings`), keeps them with its own settings, and its app writes them. `Stores::unread` says why the store
  of the project does not read, until `Session::read_project_settings_again` reads it. A session whose keys the host
  has not given (`Stores::given` at 0, a worker started again) gets them from the window. `given` counts the times: the
  window does not follow what a session published before it took the last keys that it was given.
- **The state of the view** is `engine::view::View`, the only one; what the window
  reads is a snapshot, `Arc<Published>`, made from it after each command that changed it, and kept nowhere else. It
  holds the selection of each window and the gesture in progress, which `view.get_state` returns (ide.md 8). The
  selection is set by the window (`view.select`, refused to an agent), so that an agent reads it.
- **Authors and policies.** A call carries its author (the window, or an MCP client by its name); `engine` judges the
  policy of an agent (ide.md 8) before the command runs (`agent.not_allowed`), and `history.undo` by an agent under the
  rules of commands.md 9.5.

### 12.6 `editor` (L7)

The canvas stays the canvas of D-27: it depends on egui, `diagram`, `check`, `format` and `types` (11.4), never on `engine`. It turns gestures into
**intents**, which the host makes commands:

```rust
pub enum Intent { Select(Selection), Move { nodes: Vec<Key>, by: Vec2 }, Wire { from: Port, to: Port, replace: bool },
                  Route { wire: Key, via: Vec<Pos2> }, Resize(Vec2), MoveTerminal { name: String, y: f32 }, Insert { at: Pos2 },
                  Delete(Selection), Arrange(Selection), /* … one per gesture of notation 2.4 */ }
pub struct CanvasResponse { pub intents: Vec<Intent>, pub gesture: Option<Gesture>, /* hover, tabs, iterations */ }
```

- **A gesture in progress is the canvas's own state**: a wire being drawn, a drag, a rectangle of selection. The
  canvas shows it (the preview of 12.4, the wire under the pointer, the reason of a refusal at the point of the drop)
  and reports that one is going (`gesture`), so that the host holds the lock of 12.5. A refusal at the drop (a wire
  of the wrong type, notation 2.4) is judged by the canvas from what the `Drawing` says of the ports; the command judges
  it again.
- **`show_in_style` is cut in two**: the input (pointer and keys to intents and the state of the
  gesture), then the painting, which reads the drawing, the state of the gesture and the selection, and decides nothing.
- **The selection** comes from the host, as the session holds it (12.5); a click gives `Intent::Select`.
- **What a click takes is worked out once**, by `Canvas::click_takes` (`lit`): the click acts on it, the canvas lights it before the
  click (notation 2.5), the tooltip describes it, and the hint of the status bar reads it for what the click does; what a drag does
  there is the hint's own. The terminal that a press takes there is that of one function, `port_pressed`, which the drag,
  the double-click, the right click and the hint ask too, so that the reach that a small zoom takes back inside a node
  (2.6) is said once; a wire under way has the whole reach. On the square of a value on the edge of a structure it gives none:
  `wiring::square_at` gives the square, by one of its terminals, which the same gestures ask.
- **The keys** of notation 2.6 come through `craft-keymap`, from the keys the host gives, so that the user changes
  them.
- **Selecting.** One intent, `Intent::Select(Selection)`: a click, Shift or Ctrl with a click, a rectangle
  on the empty canvas (or Shift and a drag, with the setting "drag on the empty canvas pans"), and on the canvas that has the focus Tab, the arrows, Enter and Escape, which it
  reads itself; Ctrl+A and Shift+Alt+Left or Shift+Alt+Right are keys of `ide` in the scope `Diagram` of its keymap, which asks the
  canvas for the selection (`Canvas::step_selection`). A rectangle adds to the selection with Ctrl, or with Shift when
  the setting is off; Tab and the arrows pass a node that no command names (its line unknown), and the canvas scrolls
  to keep the focus in view. The selection is named as the commands name it, `ide` makes it
  `view.select`, and the canvas finds on the drawing what `Shown::selection` names. The drawing names what can be
  selected: `Placed::name`, `WireOf::named` (each wire of the value that a command names: a click selects the whole
  value) and `Hint::selects` (`input x`, `output x`); a node with no name, or with a name that another line has (two arms,
  or a line that draws no node, `d = w`), is named by its line, `@N` (commands.md 9.2), which `edit` reads by the lines of
  the text kept before canonical form; a name that no command reads is left out, and the wire keeps its halo and its
  values pinned.
  A test holds every name of the drawings of `examples/` to `view.select` (`apps/labcraft-cli/tests/engine.rs`).
  `show_in_style` is `begin` (the viewport, the glide, what the viewport shows and the pointer is over), `input` and
  `paint`; `describe` gives the tree of AccessKit, the canvas a list box and each node and terminal of the frame an
  option, selected or not, in the units of the drawing under a container that carries the viewport as its transform: a
  pan or a zoom changes that container alone (#651). The box of a shape is `diagram::extent`; a node is hit on its box,
  a structure on its header and its edges, 6 units wide inside its box (`select::EDGE_GRAB`; the rest of its frames is
  canvas, `BodyDrawn::header` saying how high its header is), a wire within 4 units of its route.
- **Moving.** `Intent::Move { nodes, by }` and `Intent::Arrange(Selection)`, and `Gesture::Move`. A move
  under way is the canvas's own state (`moving.rs`): the nodes dragged, by whole steps of the grid of 8, the first of the move landing on the grid of its
  frame and the others going as far (`Moving::set_by`, notation 2.4): the node held in a drag, the first of the
  selection for the keys; or moved by a
  run of presses of Ctrl and an arrow, which the canvas reads on the focus and ends after a second, at a press of the
  pointer or at another key; `ide` ends it too before a key of its own (`Canvas::end_run`), so that the move comes
  before what the key does. Meanwhile the nodes are painted at their offsets, as a glide paints them, and the wires
  of the preview in place of theirs; the intent comes at the drop, or at the end of the run, and the canvas keeps the
  nodes there until the next drawing, which they do not glide to (`Glide::after_move`), or until the host says the
  command failed (`Canvas::cancel_move`). Escape during a drag puts them back. When the file of the function shown changes,
  the viewport follows the whole drawing (`labcraft_diagram::shift_between`, notation 2.1): across, the frame of the
  function, which a node placed left of it moves (spec 11); down, the shift that the most nodes share among those that
  kept their `layout` entry, as when the placement grows upward or a node is placed above the frame. A node that the file
  moves does not count in that shift; when the file placed nodes in one frame alone, the viewport follows that frame
  instead, so that they stay where they were dropped (#724): a node moved there, or that came into it with its place
  (`node.reframe`, `node.add` with `at`), or else went from it (#755). The glide and the figure of stability count from
  the same shift; the highlight of what an agent touched compares the waypoints of a wire from the origin of the frame
  that holds it, which can move by itself. The menu of a fixed node has "Arrange", which frees it; the pin is drawn by `pins.rs` under the setting "mark the fixed nodes"
  (`Shown::mark_fixed`). `Canvas::hold_move` and `Canvas::drop_held` let a host drive a move: the scripted drag of
  `LABCRAFT_FRAMES`.
- **Wiring.** `Intent::Wire { from, to, replace, accept_mismatch }`, `Intent::Rewire` (the wires that
  Ctrl and a drag take to another terminal: `wire.disconnect`, then `wire.connect`, in one batch),
  `Intent::QuickInsert` (a wire dropped on the empty canvas) and `Intent::Say` (why a drop wrote
  nothing), and `Gesture::Wire`. A wire under way is the canvas's own state (`wiring.rs`): from a port, by a drag, or by
  W on the terminal in focus (`Canvas::start_wire`); the canvas judges each port once at its start
  (`diagram::wiring`), rings those that take it, snaps within 12 units, and paints it on a square route (`diagram::square`), or
  dashed in `mark.invalid` with the reason over one that refuses it. The settings "replace only with Alt" and "accept
  it" come from the host (`Shown`), and Alt is read at the drop: held when the drag starts, it moves a terminal of a
  block, and the Alt that starts a branch counts at its drop only once let go and pressed again
  (`Canvas::alt_held`). After the drop, the wire shows until the new drawing, or until the host says the command failed
  (`Canvas::cancel_wire`), and the old wire that it replaced retracts. Enter on a node gives the focus to its terminals
  (`Canvas::port_focus`): the arrows go along a side and across, Enter on a wired one selects its wire, Escape goes
  back; Tab then goes through the terminals that take the wire, and Enter wires it. Each terminal of a node is an
  element of the tree of AccessKit.
- **Inserting.** `Intent::QuickInsert(Quick)`: where the node falls, in units of the frame of the function
  (none for a node that quick insertion puts into a wire, placed automatically), where the list opens, and its `Source`: nothing, a
  terminal (a wire dropped on the empty canvas, or Space on the terminal in focus or while a wire is drawn from the
  keyboard), the one node selected (autopatch, its first output) or the wire selected (`into`). `Canvas::quick_insert`
  works it out for Space, which is a key of the host; the context menu of a terminal or of a wire works it out when it
  opens, and greys its entry when `Catalog::offers`, on the catalog of the host (`Shown::catalog`), finds nothing for it.
  For a wire that was right-clicked, `Source::Wire` holds the `middle` of the node, and the host, which knows the size of
  its block, that of a primitive until its drawing comes, makes `at` of it (`centred`).
  `Intent::Drop { call, at, into }`: a function dragged from the
  panel `Palette` (an egui drag and drop, its payload `Dragged`), the wire it would go into shown in `select.stroke`,
  under the setting "inserting into a wire" (`Shown::into_wire`); the node falls where its ghost is, `at` always, with
  `into` over a wire (`node.add` takes both). Over the notifier of an arm, `into` names it, `h.source.X` as the drawing
  gives it (`WireOf::arm_sources`), though nothing is shown: the command refuses it, and the status bar says why (#683). The ghost is the block that `functions.block` draws (commands.md 6.1):
  the IDE asks for it when the drag starts, in the file shown, and puts the reply in `Dragged::block`, a cell that the
  canvas reads at each frame without waiting for it (12.7), a dashed box until it is there; over a wire, the canvas
  draws the block that the reply gives for the input that takes the wire, its holes placed by `diagram` as it places a
  constant, and rings the terminals of the insertion (`editor/src/ghost.rs`). The grid of `Palette` (ide.md 4) paints the same blocks with the same code (`labcraft_editor::paint_call`), 1.25 times their size, in one piece with the grid of the kinds of the panel (`ide/src/grid.rs`): it asks `functions.block` with `names` for the cells it showed at the last frame, a batch at a time, which gives the drawing of each call alone and not what going into a wire changes, keeps each drawing by its call, and asks again after a check, a change of the settings or of the file, the drawing before still shown; a cell is a box of the size of a block of a primitive until its drawing comes. `insertion.rs` is the
  catalog of quick insertion, read from the inputs and outputs that `functions.list` gives as data
  (`labcraft_types::listing`, commands.md 6.1; no signature text is read again): the type of each input and output,
  the type variables and the inputs that take only a literal, the filter of a wire by the rule of fit
  (`FitKey::fit`), and the order of notation 2.6. `Canvas::wires_of_terminal` gives what Delete removes from a terminal.

### 12.7 The window: `kit-*` and `ide` (L8)

- **`kit-i18n`**: the texts of the window in the language of its thread, on `craft-i18n`, with no UI toolkit. Every text that the
  window shows goes through it, by the rules below.
- **`kit-text`**: the text, the selection, the undo of the field, and two traits, one that colours a line and the
  language service (diagnostics, completions, hover, definitions, in the types of `lsp-types`), with no UI toolkit
  (ide.md 7). **`kit-text-egui`** paints it and takes its keys. **`kit-shell`**: the top bar, the bars of icons, the row of buttons
  of a tab and its menu of what has no room (`toolbar`), the
  header of a panel, the line of a list or of a tree and what the arrows do from it (`lines`), a key drawn as caps
  (`key`), the panel of a feature to come, its sketch included (`planned`), a card (`card`), the start page, the command palette and its JSON form, the
  inspector as a list of fields, the settings view (`settings`), the line of the title, the place, the room, the spaces, the buttons and the keyboard of a dialog (`dialog`), a dialog in a window of the system of its own (`dialog_window`),
  what a text field keeps behind a dialog (`behind`), the window of one document (`document`), the kinds of file that open in a tab and their views (`kinds`; ide.md 3 and 11), on egui
  and `craft-ui`. The content of a dialog or of a panel is made of the widgets of `kit-*`, laid out by the rules of ide.md 2, whose sizes have
  their names in `kit_shell::dialog`; `craft-libs` gives the docking, the windows, the menus and the keys. Docking and detached windows come from `craft-ui-panels` and `craft-ui-patterns` (a detached tab is a
  floating window of the dock, which keeps its place; with the feature `native-windows` of `ide`, which the desktop app
  turns on, `ide` draws it in a window of the system of its own, `kit_shell::document` (a `DocumentWindow` of
  `craft-ui-shell` with a bar like the top bar), and the dock does not draw it; on the web the dock floats it in the
  page). While every function has its window (ide.md 9), the session opens each in its own (`view::window::open_in_window`,
  where `Session::with_windows` said that the app has windows of the system), never by way of the tabs; `ide` makes the window
  of the project a column (module `column`): when it is one depends on the mode and on the tabs, never on a width, and the
  layout of the column is made at each frame from the areas, so that the one the user has stays as it is.
  `Settings` has then its own window too (module `settings_window`): its content is that of the dialog, and a dialog that is not seen
  takes the clicks and the keys of the window of the project. The frame of the window and its title bar from the Craft runtime (`craft-ui-shell`: `ShellRegion::window()` and
  `TitleBar`), what `craft-window` decides of it on each desktop, menus from `craft-menu`.
- **`ide`** is the window of LabCraft on these pieces: the views of a tab (`Diagram`, `Text`, `Block`, `Split`), the
  panels (`Project`, `Palette`, `Search`, `Inspector`, `Problems`, `Run`, and those to come, a list of data in `planned`), the language service of `kit-text` made of the lexer
  of `format` and the check of the session, the canvas of `editor`, and what turns intents and keys into commands of
  `engine`. It talks to a session through a trait, `Host`, that sends a command and gives the last `Published`: a
  thread and a channel on the desktop, a worker on the web (10.8). So the window is written once.
- **Back and Forward** (ide.md 3). The session has the history (`engine::view::jumps`), beside the tabs, so that a rename, a
  function gone and a tab closed reach it as they reach the tabs. A place is a tab, its views and its selection. The
  window says what is a jump: `jump` on `view.show_function` and `view.show_file` names the tab where the user is
  (`Ide::standing`), even for a tab in a window of its own, which it brings to the front by itself. The session holds one
  history for all the windows, and publishes only the tabs of the places (`Published::jumps`). `Jumps::next` says where to
  go from a tab, to the arrows, to the menu and to the command alike. The window knows from it which window to bring to
  the front before the reply comes. A selection given back is counted (`Jumps::landed`): its canvas, once it draws,
  moves only when none of it is seen (`Canvas::reveal_selection`).
- **The host and the layout.** `Host` has three methods: `send(id, params) -> Reply`, a reply that the window takes
  when it comes, never waiting for it; `snapshot() -> Snapshot`, the `Arc<Published>` of the session with the folder
  of the project and the problems of LabCraft that last (`Notice`); `set_zoom(function, zoom)`, the zoom of the canvas of a function with a
  tab, which is no command (each window has its canvas). What only
  an app does, the window asks for as `Outward`: a new project, a folder to open, a recent project, an example, a
  link, a trace anywhere on the disk, a file to open in the editor of the system, a check for a newer version (ide.md 2), which the desktop app makes on a thread
  of its own and gives back with `Ide::update_found`. The layout is a `Workspace<Pane>` of `craft-behavior`, kept in the settings of the
  user without the tabs of functions, which are the session's (`opened`): the window follows them each frame. The
  module `areas` of `ide` alone knows the shape of its tree, the three areas around the centre (ide.md 2): it builds the
  tree and reads the areas back from it, converts a layout of LabCraft 0.8, keeps the centre there when its last tab
  leaves (`areas::apply`, which every change of the dock goes through), and says where a pane dragged may go. A view is always in
  the layout: the views of an area folded are there, and the dock does not draw them. What the user folded, the icons off
  their bars and the size of an area left empty are settings beside the layout. In a narrow window, `Areas::fit` holds the
  one area called back apart from what the user folded, so that the wide window comes back as it was. The bars of icons
  (`icon_bar` of `kit-shell`, given its views by `bars` of `ide`) are outside the dock, and so are the headers of the left
  and the right area (`panel_header` of `kit-shell`), which the dock leaves to the window (`DockPanels::group_view`); an icon or a header dragged carries
  a `ViewDrag`, which the bars and the areas take, as the dock takes its own tabs. The
  start page is a tab of its own, the house of the top bar brings it back, and it gives way to the first function
  opened in its place. The actions that only the window has are named `ide.*` (the command palette, the start page,
  fit, the theme, reduced motion, the values on the wires, a trace to open): the menus,
  the keys and the palette run them as they run commands, and the session never sees them. **One table**, `table` of
  `ide`, gives each command its name, its sentence and its default keys; a command of the session with no row there has
  those of the registry, and one that turns a setting on and off the title and the help of the setting. The menus, the
  keymap, the palette and the hovers read it, and write no name. A test of `table` fails on a command of the table or of the
  registry that is in no menu, in no setting and not in the list of those that the palette alone has; the menus outside
  the bar are lists of the test. The icons of `kit-shell`
  are drawn as lines: a glyph that no installed face has stops egui, and the web has no fonts of the system.
- **The lines of `Project`** are made by the module `project` of `ide`, from the `Published` and the catalog that it is
  given, and made again only when the functions, the types or the catalog change, or a line folds: a selection or another
  tab makes none. Only the lines that show are drawn, and the one that has the keyboard, which egui would take from a
  widget not drawn. Each line is a widget of egui, named by its file, so that the keyboard follows it when the lines are
  made again.
  What a line can do now is asked of the window (`Given::can_run`, `Given::can_delete`), and the key of `Run` on a line is
  read by the window with its other keys. A file deleted keeps its line until the session has checked the folder again
  (`Ide::deleting`): the keyboard then goes to the line after it, and until then the key asks for nothing more.
- **The list of `Search`** is the module `search` of `ide`: the answer of `project.uses` or of `project.search`, kept until it is asked again, with the
  number of the check it was asked at, which says when it is of an earlier state. What is looked for is a `Sought`, which every menu makes and
  `ide.find_uses` takes as its parameters; with none, `Ide::sought` says what it is. A use clicked is `view.show_function` then
  `view.select`; the canvas centres on it once it draws that selection (`Search::land`, `Canvas::centre_selection`), after
  the arms that hide it are shown (`Canvas::arms_around`, `view.set_state`). A problem of `Problems` lands the same way: the drawing
  says by which name its node is selected (`name_of`), and the canvas moves only when nothing of it is seen. Its lines are drawn and named as those of `Project`.
  The text of the field is a `Query`: a letter typed sets when it is to be asked (`due`), and `Search::follow` asks it, one search at a
  time. An answer to a text that has changed since is dropped, so a slow session is never sent a search for each letter.
- **The field of `Find…`** is the module `find` of `ide`: one `Find`, over one view of one tab. Over a canvas, it asks `project.search` with
  the `file` of the function, as `Search` asks; over a text, `Find::follow_text` looks in the field itself, whose text may not be written
  yet, with `labcraft_engine::places`, which compares as the command does. `Ide::marks_of` says what is marked on a canvas, from
  the field or from the list of `Search`, and the canvas draws it (`Marks`, `Shown::marks`), below its selection.
- **The keyboard.** The pane that has it is the one that drew the widget with the focus (`stops_in` of the Craft runtime),
  and `Content::keyboard_of` draws the line under its header: the rule that the dock has for its current group does not
  follow a widget of egui, and the headers of the left and the right area are the window's. `Asked::Enter` opens a tab,
  kept in `Ide::keys_to` until the tab shows. Each view then says what takes the keyboard in it (`KeysAt`: its canvas, its
  panel, its text or a line of its form, or that it is still to come), and `Content::give_keys` gives it, or gives it to the toggle of the
  view when nothing in the view takes the keys. It is given up when the keyboard leaves `Project` before, or goes to
  another line. Neither a line nor that toggle is a text field: `Ide::key_hits` leaves the window all its keys, Ctrl+Z
  included. A line of the view `Type` is a widget of egui over its cells, named by the file and its member (`TypeView::line`):
  the form reads its keys while a line has the keyboard, and `TypeView::take_back` gives it back once a field, a list or a dialog that
  took it is closed, unless another widget has it.
- **The page of a library** (ide.md 3) is `library_page` of `ide`. Its tab is `Opened::Library`, named by the manifest of the library,
  there or not, as a type is by its file; `Published::libraries` lists those that have a page. `Pages` keeps one `LibraryPage` for each tab,
  which asks `library.describe` once for each check and after each of its own writes: everything that the page and its `Inspector` say
  comes from there, and who breaks a private name is what `check` found. A field holds its text while it is typed, sent, or refused, and
  gives it up once an answer asked for after the write has it, so that the old value never flashes. The ids of its widgets are made from a
  number of its own, which a rename keeps, and the keyboard with it. What `Problems` offers for an `LC2027` is asked of
  `labcraft_check::kept_by`, never read in the message by the window.
- **The libraries of other folders** (ide.md 4) are `Published::linked`, made with the check of the root, found or not: the tree lists them
  (`What::Linked`), and the page of one is a `LibraryPage` that sends nothing that writes (`LibraryPage::send` is its one way out).
  `linking` of `ide` holds what is asked of them, each one command whose answer comes at a later frame: a copy in the place of a link, another
  folder, the question of a copy that another library needs too, and the dialog `Add library` (`add_library`), which asks
  `library.look` of the folder given and keeps its answer with that folder, so that it never shows for another one. A folder of the disk
  is asked of the app (`Outward::ChooseFolder`, then `Ide::folder_chosen`), and so is the window of an original (`Outward::EditOriginal`): a
  process started on its manifest, which finds its project (`target::resolve` of `apps/labcraft`).
- **What the window says** (ide.md 2, "The messages") goes through the module `messages` of `ide`, which draws nothing.
  `Messages` holds the message that passes, one at a time for all the windows, with the window that says it and its kind (a refusal, a tip, the end of a run, the answer
  of `Save`, the step that an undo undid), which says how long it stays and what takes it away; the canvas gives a refusal as `Intent::Say` and a tip
  as `Intent::Tip`. `status` of `kit-shell` draws it in the `Middle` of the bar. What is said while a detached window of the
  system is drawn, or while what it asked for runs (`Wanted`, module `detached`), is said there (`Messages::here`); an answer that
  comes later is said in the window that asked (`Reply::asked_in`), else in that of its function, and by the window of the project when
  the tab has no window or a minimized one. A problem that lasts is a `Notice`, its
  text and what it offers: those of the session come in the `Snapshot`, those that the app finds outside a session by
  `Ide::set_lasting`, which takes them away too.
- **The commands of a move.** `Intent::Move` is `node.move`; with the setting "fix every node at the first move", a
  `commands.batch` of a `node.place` of every other free node where the drawing puts it, then the `node.move`, one
  step. `Intent::Arrange` and `ide.arrange` (Shift+Alt+F, on the canvas that has
  the focus, menu `Edit`) are `layout.arrange` on the selection, or on the whole function when nothing is selected. The
  window follows the result of each of these commands (`Ide::edits`): a failure puts the nodes of a move back, and a
  node named by its line that got a label stays selected by its label (`renamed`). The settings "fix every node at the
  first move" (off) and "mark the fixed nodes" (on) are preferences of the user, in the dialog `Settings` and the palette.
  The inspector of `kit-shell` (`Page`) draws sections of fields (`Shows`), some of which edit, and gives back what the user
  did (`Answer`), two answers when a click leaves a field where a text was typed; it knows neither a node nor a function.
  `inspect.rs` says what the selection is in such fields, and turns the answer into a command: for a node, X and Y
  (`node.place`), its position (`node.place` where it is drawn, or `layout.arrange`) and its view (`node.set_view`); for
  several, the last two, each one step. The sections folded are a preference of the window (`Prefs::folded_sections`).
- **The help** (ide.md 4). `foot` of `kit-shell` draws a panel at the foot of another: its line, its header, and its body, which
  scrolls. The module `help` of `ide` says what it holds: `Subject::of` reads what F1 pinned, else the selection. Each panel
  notes what the pointer is on as it is drawn (`help_on::note`), and `help_on::Follow` keeps what was touched last and the pin,
  which the next selection takes away. The texts are in `help_texts`; what a code means is read from the table of
  [cli.md](cli.md) 5, built into the app. A function is what
  `functions.list` gives of it, and its block is one of those of the grid of `Palette` (`Callables::want_block`), asked in the
  same batches, its room kept until it comes. `NamedCall` of `editor` lays the names and the wires out around that
  drawing, each wire in the style that its `Port` has: nothing draws a block a second time. `foot::Keyboard` keeps the
  widget that had the keyboard before F1.
- **The commands of a wire.** `Intent::Wire` is `wire.connect`, `Intent::Rewire` a `commands.batch` ("Move wire"),
  followed as a move is (`Ide::edits`): a failure says why and takes the wire back. `ide.wire` (W, scope `Diagram`, menu
  `Edit`) starts a wire from the terminal in focus. The settings "replace only with Alt" and "accept it" (both off) are
  preferences of the user, in the dialog `Settings` and the palette, as those of a move.
- **Quick insertion and Delete.** `ide.quick_insert` (Space) and `ide.delete` (Delete, Backspace), scope `Diagram`, menu
  `Edit`. The list of quick insertion (`insert.rs`) opens where the canvas says, takes the keyboard, and gives it back
  to the canvas when it closes; a choice is one `node.add` or `constant.add`, or a `commands.batch` ("Insert node") of
  it and its `wire.connect`, which names the new node `$0` (commands.md 6.7). A structure chosen there becomes the tool of two points of the canvas (15.4). Delete
  is a `commands.batch` ("Delete") of the `wire.disconnect` of the wires selected and of those of the terminals, then
  `node.delete`. The catalog is read again after each check (`Callables::catalog`); the recent insertions, at most 32,
  and the settings "autopatch from the keyboard" and "inserting into a wire" (both on) are preferences of the user.
- **The fields in place.** They are the canvas's own (`fields.rs`): a double-click, `ide.rename` (F2,
  scope `Diagram`, menu `Edit`) or "Label…" of the context menu of a node opens one, and Enter, or the loss of the focus
  to anything but a dialog (ide.md 2), gives `Intent::Field`, which the window sends as one command (`value.rename`,
  `node.set_label`, `input.set_constant` with `replace`, `input.clear_constant` for an empty field on a constant,
  `node.set_template`) and follows apart
  (`Ide::field_edits`): done, the field closes; refused, it stays open with the message. A `string.format` that quick
  insertion adds opens its template field once the drawing holds it. Delete on a terminal in focus clears its constant
  too. `edit` reads a template through `Judge::template`, which the session gives from `check` (`template_read`), so
  that a template refused has the message of `check`; a field of the template is an input by its name (`text.u`). A
  field opens on `Port::literal`, the constant as the file writes it, escapes kept, which `diagram` gives up to 4 KiB: a longer one is edited in the view `Text`. When a field closes, the canvas takes the keyboard back, unless a list in use has it.
- **Behind a dialog** (ide.md 2). egui says whether a layer is behind a modal (`Memory::allows_interaction`), from the
  frame after the dialog comes. `editor/src/sources.rs` asks it for the lists, the menu of the agents and the picker
  of a colour: `in_front`, `take_key` and `clicked_elsewhere`; the palette of `kit-shell` asks it for its keys, and
  `panel` for the list of a `dropdown`. The fields of the inspector, of `Project` and of a type each keep a
  `kit_shell::behind::Behind`: it tells the keyboard lost to a dialog, which ends no edit, from the keyboard that a
  widget in front took, as the search of the palette does. Once the dialog is closed and the window has the focus, it
  gives the keyboard back with the selection, unless a widget of another layer has it, as the search of a list opened in
  front of the dialog (`behind::taken`): the edit then ends. The size of a block is a number field of egui, which drops
  its text when it is drawn without the keyboard: another one is drawn in its place meanwhile. A view `Block` that two
  passes in a row do not draw drops its sizes and the colour of its picker (`BlockPane::drop_unseen`), so that they
  hold no agent up (12.5). A text left as its edit found it takes the value that the field shows now
  (`Behind::take_value`), so that a field that was only opened never writes over the edit of an agent. The field of a
  name closes when what it names is gone. The texts of the inspector are kept for each function, terminal, node and
  element: one goes away with its field when an agent selects something else behind the dialog. The ids of the fields of
  a node are made of a number (`inspect::Inspected`), not of its name: an edit of the user that renames the node, or gives
  it a label, leaves the keyboard and the text of its next field where they are.
- **The context menus** (notation 2.6) are data before they are drawn (`editor/menu.rs`). `Canvas::under_a_right_click` says
  what the click is on, in the order in which a click takes things (`Target`); `Canvas::open_menu` selects it; `Around`
  builds the groups of its menu from the drawing, each `Item` an `Entry`, what it does, and why it is greyed. The canvas
  knows no name and no key: the window gives both for each `Entry` (`Shown::words`, from `table::menu_words`), from the row of
  the command that the entry runs, or in the table when no command has that name. An entry asks for what the gesture or the key
  asks for, by an `Intent` that carries what it acts on, so that the menu never waits for the selection it has just asked for.
  `Shown::read_only` greys what edits. The usual kind of an element for a type is `labcraft_types::panel::usual_kind`, which
  `diagram` gives on each terminal of the frame (`Port::on_panel`).
- **Copy, cut, paste, duplicate.** `ide.copy`, `ide.cut`, `ide.paste` and `ide.duplicate` (Ctrl+C, Ctrl+X, Ctrl+V, Ctrl+D,
  scope `Diagram`, menu `Edit`); the dispatcher of `craft-keymap` takes the clipboard events of egui
  (`with_clipboard_events`), and a text field keeps them. Copy is `fragment.copy`, whose text the window puts on the
  clipboard of the system (`copy_text`); cut is that, then a `commands.batch` ("Cut") of `node.delete`; duplicate is
  `fragment.copy`, then a `commands.batch` ("Duplicate") of `fragment.paste` at the corner of the selection
  (`Canvas::selection_corner`) plus 16 and 16, the clipboard untouched. Ctrl+V brings its text (`Hit::pasted`); the menu asks egui for it
  (`ViewportCommand::RequestPaste`) and takes the Paste event that comes back, or gives up after a second, egui sending
  none for a clipboard without text; that of the view `Text` asks in the same way, and the text goes to the field of its file (`PasteInto`). A paste falls under the
  pointer on the canvas, else in the middle of what the view shows of the frame, on the grid of 8 (`Canvas::paste_at`), and what it names becomes the selection. In `edit`, `fragment.rs`: the copy is
  the function `clipboard` made of the statements selected, the values and labels read from outside taken out as
  `node.delete` takes them (9.1), a `node … at` entry for each node that has a name (its entry, or where the drawing
  places it), the `wire` entries between them (an order wire from a label too), and the `use` lines whose library the
  text names; a line that gives an output takes a suffix there when an arm of the copy waits on the input of its name (R-2);
  the paste reads the text into the names of the file, takes out what the fragment reads without binding it
  where it reads it (R-3), gives a suffix to each name of a line and each label already taken in the function, and to each
  value, bound by a line or by the head of a structure, whose name R-1 refuses to it (a library, a type, an element), free of
  every name of the fragment (N-14), in one pass, moves its `node` and `wire` entries so that the top-left corner of its
  nodes is at `at`, and adds the `use` lines whose library the text names. Both find the nodes through one index of the
  lines by their label and their name, and through it those that the entries of `layout` name (spec 11: a line that only gives a
  new name leaves the name to a node). Whether an entry ends at an output that has the name of a node is asked of one table of the
  wires, each with every name that a line `x = y` gives it (`OutputWires`, `bindings.rs`). When the line of the output reads the
  value by another name, an entry without a number ends at the node that reads that value by the name of the entry, and follows its
  label, where the label then names one wire that no other entry names: no entry with a terminal carries that wire to a node of the
  name, and the value reaches one input of the node, or one input without a name. A node that reads another value of that name by a named
  input leaves the entry to the output. For an entry without a number, `check`
  counts one value given several times to an array, to a variant or to a variadic parameter as one wire; here only the elements of an
  array count as one input, so beside the other two the entry stays at the output. Any other entry of a value that goes to the
  output stays there, unless it names an input that the output does not have, or numbers an element that does not read the
  value. An array that has the name of an output is a node in an arm or a loop, and none in the body of the function, where
  its line gives that output. `OutputWires` asks the judge once for each callee, and only of a call that reads the value:
  whether an argument is a unit, a category or an element, and which input one without a name fills. When an entry can mean
  several nodes of one name, `Namesakes` (`bindings.rs`) finds the one where it ends, for a label, for `node.reframe`, for
  `structure.surround` and for `function.extract`. It counts the wires of all these nodes, as `wire_entry` of `check` does
  (`declare/body/sections.rs`), and the two change together. Outside the cases above, an entry ends at the only one of these
  nodes that reads its value, or else at the node of the one wire that it matches, and at none when it matches several. Nodes
  can hold one another, many bodies can bind one name, and one wire can have many names, so each reading of the entries (one
  `OutputWires`) has one budget for `Namesakes`, by the size of the file. Past it, no further entry is given a node: a label
  moves none of those left, `node.reframe` judges them by their names alone, and `structure.surround` and `function.extract`
  take them for entries that end elsewhere. The walk of a node that alone has the name of an output is paid from that budget
  too, and past it the entry goes with the node (`end_of`, `fragment.rs`). So a copy, a paste and a label stay near linear in
  the size of the file. What a node reads, and the value that a `wire` entry carries, are asked of the values
  (`Bindings::read`, R-3), but for two questions, which are asked of the wire, since any of its names can be in the entry:
  whether the wire ends at a structure from inside (`InsideEnds`, `bindings.rs`), and whether a value that stays still names
  the wire that an output takes once the nodes have gone (`WiresLeft`): when none does, `function.extract` takes the route
  to that output away. The same is asked of the wires that a node reads (`WiresLeft::reaches`) when the node sees no value of the
  name and the nodes that go bind it. The text of a name decides in two cases only: where no value of the name that stays is on such
  a wire, and where a
  line `v = w` that goes gave a wire that name and the entry ends at a node; in a copy, it also picks the entries that the
  text written is asked about. One list of what the nodes read from outside gives the holes of a copy and the inputs of
  `function.extract`, which shares `clip` with the copy. The text
  written is asked whether a wire is left for an entry (`Namesakes::designated`): by a copy and a paste, for an entry whose
  value is not one that they bind where its reader sees the name; by `node.reframe`, for an entry whose end has the name of a
  structure around the frame that the nodes leave or the one that takes them, with the node where the entry ends now
  (`Namesakes::end`), the value where its wire starts, and whether an entry without an input names there the input without a
  name, since a value can enter that structure no more, or only now, and another one can have its name; and by
  `function.extract`, for each `wire` entry, since the new function has other outputs, and errors with other names. An entry
  without an input that no longer names its wire alone after `node.reframe` takes the input that this wire had before the
  move (`Namesakes::inputs`). The edge of a structure is one input with each name of its value: an entry that names it, and
  no longer tells its wire, takes the first name that does. One value given to several places of an array or of a variadic
  parameter then has one entry for each place, and past 64 places the entry stays as it is. So does one whose copies would
  take the points that the command copied over 100,000 (`keep::copies`); `node.reframe` and `keep.rs` count them together,
  in `Edit::points_copied`. When no entry names the wire by an input, the entry goes, but for one that fits several inputs
  of its node and whose value goes to no other node of that name: that one is left to the pass that keeps the routes after
  every command (`keep.rs`). The reads of a wire are paid from the budget for each of its names, before they are walked, and
  past the budget the entry stays.
- **Structures.** In `edit`, `frame.rs` turns `inside` and `arm` into the body that they name (an arm by its
  patterns, spaces aside), for `node.add`, `constant.add`, `fragment.paste` and `layout.arrange`; `surround.rs` makes
  `structure.surround`: its head is read from its text (`_ = match ok { … }`), so that what the grammar reads is what it
  writes, the nodes move into it, the values read outside become outputs that keep their names, the nodes are fixed in
  the new frame, and the structure is placed from a drawing of the text, asked again until the first node is where it
  was (`Place::absolute`). The crossing of the frame is written once there: each structure adds only its head
  (`check_params`, `head`, `fill`), and a new one, such as the access to a `ref<T>`, adds a variant and its head. The type of a selector, of what a `for` goes over and of the values that cross comes from
  `Judge::value_type`, which the session reads from the kept check (`edits/value_type.rs`). In `wire.rs`, a `yield` is an
  end with `arm`, a `collect` by its output, an `until` by its loop (`n` or `n.until`), a `next` by `n.next.x`, written as
  a line `next x = v`; a wire out of arms gives each structure between a new output (`lift`). The window: each port has
  its `arm`, the inputs of a structure and the parts of its frames have their names (`diagram/ports.rs`), and the wire
  out of an arm is judged on the canvas as the command judges it. `editor/frames.rs` finds the frame under a point
  (`InFrame`), where quick insertion, a drop from the panel `Palette` and a paste put what they make; Duplicate pastes
  into the frame of its nodes. "Surround with ▸" is in the context menu of a node and in the menu `Edit`
  (`ide.surround_match`, `ide.surround_handle`, `ide.surround_for`, `ide.surround_loop`, `ide.surround_events`); quick
  insertion lists the five structures after the other rows; a `match`, a `handle` and a `for` first open the list of
  values (`ide/values.rs`), from `Canvas::values_seen`, filtered by the type that the kind takes, and an `events` the
  list of its sources (`editor/sources.rs`, from `Canvas::sources_offered`), which the fields of its arms open too.
  The parts of a structure are `edit/parts.rs`, and a wire out of loops goes through `lift` in `wire.rs`, which
  gives each structure on the way an output: an arm a `yield`, a loop a carry or a `collect` (`through`; a `last` too, #211). On the canvas,
  the verdict of a wire lists the loops it leaves (`Verdict::Takes::exits`), each body says whether it is a `for`, a
  `for parallel` or a `loop continue_on_error`, and a terminal of a frame names the part it stands for (`Port::part`);
  `editor/wiring.rs` chooses the passages from the types (`passages`; `passages_kept` when nodes move), and `editor/parts.rs` gives the entries of the parts to the
  context menu of a structure (`editor/menu.rs`) and to the commands of the palette (`ide.add_arm`, `ide.add_carry`, `ide.add_clause`,
  `ide.continue_on_error`, `ide.parallel`).
  `last` (#211): a `collect` and a `last` are one statement of the graph, `StatementKind::Gather`, whose `Gather` says
  which, so that every place that counts the outputs of a loop counts both, in the order of their lines. The IR gives a
  loop its `gathers`, a `last` with the constant of the default value of its type; the run keeps, for a `last`, the value
  of the iteration of the highest index so far (`Gathered`). The diagram draws it as `Edge::Last`; `through` and
  `structure.add_last` write it, and the gesture out of a loop makes a `last` or a `collect`, never a carry.
  `structure.set_passage` (#215) turns one part into another in `edit/parts.rs`, in place: `next x = v` and `collect v`
  are the same line of the body, and the output moves among the targets so that the carries stay first. The menu of a
  terminal knows whether the body reads a carry by `Port::read`, the wire that leaves the terminal inside.
  `structure.inline_carry` (#808, `edit/parts/inline.rs`) gives a carry up for its initial value: its readers read that
  value, by the same places that `node.delete` takes a value out of, and the routes of the carry move to that value. The
  menu greys it with the reason that the drawing has (`Port::no_notch`), found with its wires (`carries_hidden`,
  `diagram/graph/flow.rs`): a carry that starts from a hole, one that writes its type over a constant, and one read where
  a body binds another value of the name of its initial value. The command judges the text itself and refuses with the
  same reason (`labcraft_check::carry_is_no_notch`).
  `structure.set_carry_type` (#829, `edit/parts/carry_type.rs`) changes the type on the line of a carry alone: no name
  changes, so no wire nor entry moves, and `check` judges the rest. The menu offers "No type" from the same
  `Port::typed`, and not where `Port::untyped_start` says that the initial value gives no type (`Operand::gives_no_type`,
  a hole or `[]`), which the command refuses by the same function. "No type" that would change the type is refused by the
  command from `check` itself, the type of the carry before and after (`Judge::value_type`), asked on a copy where the
  carry alone bears a name of its own, which no output of the loop or of the function hides, and greyed by the menu from
  the drawing: the own type of a constant (`labcraft_check::literal_type`, `Port::literal_type`, which the default of a
  new input shares, #827) or the type of the terminal of the value wired, in the frame of the loop.

**The texts of the window.** `engine`, `diagram`, `check` and every crate under them write English and know no language: what they
return is read by agents, by the CLI and by tests. The window translates where it shows. So, in `editor`, `panel`, `ide`, `kit-*`
and the two apps:

- A text is written in English where it is used, as a whole sentence, with a macro of `kit_i18n`: `tl!("Open")`, `tf!("Open {name}", name = …)` for a
  sentence with values, `tn!` for one with a count. A sentence is never put together from pieces: another language has another order. A short
  word that means two things takes its meaning, by `tc!`.
- A `const` or a `static` keeps the English, marked with `en!`, and the code that shows it asks for the text: a table never keeps a
  translated text.
- A text kept from one frame to the next (a message, a hint, a notice) is a `Said` (`says!`, `counts!`, `Said::kept_english` for a constant), which
  follows the language when it is shown; so is a text that goes in another, such as the name of a command. A `String` does not become a
  `Said` by itself, so that a text that nobody translated does not compile.
- What the session returns and the window says as its own (a step of the history, the note of a drawing, why the canvas refuses a gesture) goes
  through `message`, which finds the sentence by its template, and shows the English when it has none. The refusal of a command stays in English:
  it is kept by `Said::as_it_is`; but that of a library moved, added or copied, whose dialogs say it as their own, goes through `message` too. The label that the window gives to a batch is marked with `en!`, since the history shows it.
- The names of the project, the text of a file, the id of a command, a type, a key of the settings and a diagnostic stay as they are.
- No code compares a shown text, and the id of a widget never comes from one: both would change with the language.

The catalogs are in `i18n/`, a file for each language, in the format of `craft-i18n` (a context, the English, the translation), and `crates/ide/src/language.rs`
embeds them, for the desktop and the web alike: nothing is read from the disk. `kit-i18n` knows none of them: the window gives them to it as it is made, and follows
`appearance.language`. A search compares by `kit_i18n::searched`, and looks in the English too.

`crates/ide/tests/catalog.rs` reads the source for what is looked up, and fails on a text with no row and on a row that nothing looks up.
`crates/ide/tests/window/translated.rs` opens the surfaces of the window in a language made for tests, which marks each text that went through
`kit_i18n`, and fails on a text without the mark, painted or said to a screen reader; what stays the same in every language is in its lists, with the reason.

### 12.8 `mcp` (L7)

- **Tools.** A command with `direct` is a tool of its own; the others are reached through `commands_list`,
  `commands_describe` and `commands_execute` (mcp.md 2). The direct tools are the 19 of reading, checking and running that the skills use, and `commands_execute`, `commands_batch`, `node_add`, `node_delete`, `constant_add`, `wire_connect`, `wire_disconnect`,
  `input_set_constant`, `value_rename`, `history_undo`, `run_panel`, and, attached, `view_get_state`.
- **`destructiveHint`** is given only to a command whose effect the history cannot undo. Every command that makes a
  step of history is undoable, `file.delete` and `node.delete` included, and so is not destructive; a command that
  writes outside the history (none today, `settings.set` apart, which is not destructive) would be.
- **The session is not the server's.** `serve` takes a `dyn Executor` that runs a command for an
  author: headless (`labcraft-cli mcp --project DIR` with no window), it is a session of its own on a worker thread; attached, it is the session of the window, reached through the control channel. `labcraft-cli mcp`
  looks for the file of the port of the window whose project is its own, `--project DIR` or the current folder (ide.md
  8); when there is one, it connects to `127.0.0.1`, gives the token, and relays stdio both ways; otherwise it starts
  headless (mcp.md 1). A test sets the folder of that file (`LABCRAFT_ATTACH_DIR`), so that it never finds
  a window of the user. The server takes an `Executor`, which runs a call (the session of its own, or the session of
  the window, reached through a channel of its thread), and a `Gate`, which says whether the policy of the client lets
  it run (ide.md 8). Attached, `run.start` goes to the session with `wait` `0 s`, and the wait, as every call on a
  run that needs no session, is answered off its thread, also when it comes by `commands.execute`, so that a run of
  the agent never holds the window.

### 12.9 The apps

- **`labcraft`** (desktop): eframe, the disk with atomic writes and `append`, the watch of the files (11.5), a thread of
  `format::STACK_SIZE` per project for its session, the window of `ide`, a window of the system for each detached tab
  (`craft-window`), and the control channel of mcp.md 1: a listener on `127.0.0.1`, the token and the port in a file of
  the folder of the user that only the user can read, one channel per project, which also takes the file that
  `labcraft FILE` asks it to show (cli.md 8). One project per window is one process per project: a project opened from a window that shows one starts
  the program again on that folder, with the same `--lib-path` and `--style`. `New project` makes the folder, refuses
  one that is not empty (`path.exists`) and writes `main.lcf` (`labcraft 1`, then `fn main() -> () {}`) by
  `file.write`; the examples of the start page are the program files and the simulation files of `examples/` and
  `docs/rfc/`, built into the app and copied into the documents of the user, off the thread of the window
  (`labcraft::examples::own_copy`): the copy is made beside its place, then renamed, so that one cut in the middle is never
  taken for a whole one; where that fails, into a folder the user chooses. One table, `catalog::EXAMPLES` of `ide`, says
  the file and the simulation file of each example; the page, the web, the bench of the window (`running::default_bench`)
  and the test that runs them read it. The app writes `.labcraft/examples` in a copy of the examples, as the page holds it in its own, and tells the
  window that a project which has it is one (`Ide::set_examples`). The settings of the user hold the
  projects opened last (12), looked at off the thread of the window, and what each had open (`ide::LeftOpen`, ide.md 3),
  written as it changes and merged by project, whole: two windows, each on its project, lose nothing of the other's.
  Opening, the tabs and the windows go to the session before its first command (`Session::reopen`), which `view.open`
  puts back, and the places of the windows and the zooms to the window (`Ide::reopen`).
- **After an update** (ide.md 2): `labcraft::reopen` copies the program beside the MSI and starts the copy, which starts `msiexec`, says on its
  standard output that it runs, so that the window closes, waits for its exit code and for the end of the window, then starts the program that
  `App Paths` names. Neither the elevated installer nor the MSI starts LabCraft. Whoever starts `msiexec`, the copy or the
  window itself, checks the MSI again first (`HeldMsi` of `craft-update`) and gives it to `msiexec` as its standard input, opened
  without the sharing of writes and deletions: the file stays as it was checked until `msiexec` ends, even when what started it ends before.
- **The computer of a report** (commands.md 6.8) is a `Machine` that each app gives to its session and to its window: the name
  and the version of the system, and the folder of the user, which a report writes `~`. `labcraft_cli::machine` reads it for `labcraft` and
  `labcraft-cli mcp`; the web page names itself, with no folder.
- **`labcraft-web`**: the same window, its session in a worker (10.8). The project is in memory (`engine::Memory`): an
  example, or a folder or a zip dropped on the page; `Download` gives it as a zip, written in the worker from the files of its
  session: every file under the root but the journal (the program files, the simulation files of an example, `.labcraft/config.toml` and its `.gitignore`,
  `.labcraft/recovery/` when there) and each empty folder; deflated, or stored when deflate does not make a file
  smaller; names in UTF-8 with `/`; no zip64, so that a project past 65,534 entries or 4 GiB is refused,
  `file.too_large` (`archive`). The page saves it as `NAME.zip`, `NAME` the name of the folder, a name that Windows
  keeps for a device (`con`, `lpt1`) given a `_` before it. The page keeps a copy of the texts of the project, which the worker sends with each write, so
  that a worker that traps (10.8) starts again from them: the history goes with the worker, the files stay. The settings of the user are in the `localStorage` of the
  page, which a worker cannot reach: the page sends them to the worker when it starts it, and the worker sends back each
  `settings.set` of the user's store, which the page writes. Those of the project are its `.labcraft/config.toml`, in
  memory and in the zip. Opening a folder of the computer to write it in place (the File
  System Access API, in Chromium only) is not done. No agent is attached on the web (ide.md 12).
- **The page and its worker.** The page is the window of `ide`, with no frame of its own; its `Host` is the supervisor of
  the worker (`supervisor::Shared`): a command waits there, one in flight at a time, and its answer comes back to its
  reply. The worker says what the session published (`protocol::Seen`), the listing and the diagnostics when a check
  gives new ones, the drawing when it is a new one, and the files that the command wrote, renamed or removed, the
  journal left out (`engine::Memory::files` compares their times of change); the page makes a `Published` of them, whose
  generation changes only with what the session published, so that a read (`history.list`) changes nothing. With no
  watcher in the browser, the worker tells the session of the files a command changed, as the watch does on the desktop.
  `Download` is one more message of the worker (`ToWorker::Download`), in flight alone as a command is, its zip in the
  answer; a trap while the worker writes it fails that download, and the files stay. With no worker left (a second trap, or
  one that does not start), the page writes the zip itself, from its copy, with the same files (`host::zip_of_copy`).
  The session of the worker has a window (`with_window`). There is no trace and no value on the web: a run needs threads
  (D-22). Without an address the page opens on its start page (ide.md 10): its examples open in memory, as they are, and
  it lists no recent project; a project that changed (a file written, or a step in its history) since it opened or its
  last `Download` asks before another replaces it, or the page is left. A worker that traps starts again on the files as they are, on the function shown:
  the history, the other tabs, their views and the selection go with it; a trap after the files changed counts again
  as a first. A folder read keeps its program files and its `.labcraft/config.toml`, 1 MiB at most (a larger or
  unreadable one is left out, and said); one of more entries than a zip holds, `archive::MAX_ENTRIES`, is refused
  when it opens (`folder::too_many`). A zip is unpacked (`unzip`) into what the page reads of a folder, in a worker of its own, which
  the page ends after `unzip::MAX_SECONDS`, since deflate data can take any time and give no byte:
  its central directory is judged whole first, then `folder::plan` chooses the files, and their bounds count the bytes that
  come out, not the size that the zip gives. The compressed sizes of its entries fit in it together, so that no two
  share their bytes. `Download` marks its zips with a comment, `archive::COMMENT`: the root of such a zip is the project, even when it
  holds one folder alone.
  The address names the folder always, `?folder=examples&fn=check_voltage`. The settings of the window are kept as JSON in `localStorage`.
- **`labcraft-cli`** has the editing commands through `engine`, one per process, with no history (commands.md 9.5).

### 12.10 Tests

| What | How |
|---|---|
| The operations of `edit` | Unit tests per command of 9.4, the expected texts written by hand |
| Undo byte for byte (scenario 3) | A test runs every command of 9.4 on every function of `examples/`, `docs/rfc/` and `libs/`, then undo, and compares the bytes; then redo |
| One entry of `layout` per move (scenario 5) | A test moves each node of each example and counts the entries that change; `cargo xtask figures --against` compares the figure of stability with a file of figures |
| Commands at random (scenario 4) | A target of `fuzz/`: a sequence of editing commands, undo and redo, on `engine::Memory`; never a panic, every text written reads again, n undo give the start back. 8 hours before a tag |
| The window | Tests without a window: intents from scripted pointer events on the canvas; the `ide` driven through its `Host` by a session of `engine` on `Memory`, its frames run by `egui_kittest`, what it shows read from its AccessKit tree (`crates/ide/tests/window.rs`; with `LABCRAFT_IDE_SHOT`, each test renders its last frame, for a person to look at). `window/widths.rs` opens every panel, view and dialog at 1280 and 640 wide, and the panels of the column at 280 (with the feature `native-windows`), with the words of today and 30% longer. It fails on a text that is cut, on a control that no scroll reaches, and on a dialog of the code that it does not open |
| The agent attached (scenario 2) | A test of `mcp` over the control channel, on the loopback, against a session of `engine`; the rest by hand |
| 60 frames/s while editing (scenario 6) | `cargo xtask frames` has a scripted drag of 100 nodes of the function of 1,000, and reports the time of the preview and of the new drawing; by hand before a tag |

## 13. The panel

The contract is in the [spec](language-spec-v0.md) (10 the kinds and the modes of a `button`, 10.1 an element passed
to a subfunction, 11.5 the places of the panel, 14.6), [commands.md](commands.md) (9.9), [ide.md](ide.md) (3 the view
`Panel`, 9 the operator window) and [visual-notation.md](visual-notation.md) (3.1); the scenarios are
[acceptance-0.6.0.md](acceptance-0.6.0.md).

The file is the truth, an edit is a command of `engine`, and the run never waits for who
watches it. The panel adds one thing to editing a diagram: values that leave a run while it goes, at the rate of the
window and not of the program.

### 13.1 Crates and layers

| Layer | Crate | For the panel |
|---|---|---|
| L0 | `types` | A module `panel`: the table of the kinds as data (13.2), and the automatic place of an element (spec 11.5), which `engine` needs to fix an element that was free |
| L1, L2 | `graph`, `format` | The `element` entries of `layout`, the parameter `name: element T`, the words kept for the containers |
| L3 | `check` | The kinds from the table: what each shows, its directions and its arguments (`LC5020` to `LC5022`); the element parameters (`LC5023`, `LC5024`, `LC2010`), resolved by name as `ui.get` resolves its element |
| L4 | `ir` | `Static::Element` for an element parameter: the element of the caller, given at the call ([ir.md](ir.md)) |
| L4 | `edit` | The operations of the `panel.*` commands on the text |
| L5 | `runtime` | The modes of a `button` read from the table, not from the name of the kind; the history of a `chart` kept by the run; an element parameter that reads and writes the element of the frame of the caller; the panel of the top-level call kept for the window (13.3) |
| L6 | `engine` | `run.panel`, the `panel.*` commands, `view.operator_window`, the view `Panel`, the setting `panel.operator_window`, the real time of a run whose panel is operated (ide.md 3) |
| L7 | **`panel`** | Draws and edits a panel, as `editor` draws and edits a diagram: from the panel that `engine` gives, to the display list of each element, its egui painting, its AccessKit node, and the intents of the gestures. No dependency on `engine`, so that the executable of M6 draws a panel with it (D-13, D-15) |
| L8 | `ide` | The view `Panel` in a tab and in a split, the `Palette` of the kinds, the inspector of an element, the operator window; `Running` reads `run.panel` |
| apps | `labcraft`, `labcraft-web` | The operator window on the desktop; the view `Panel` on the web, with no value of a run |

`panel` is in the list of `cargo xtask wasm`, and `cargo xtask layers` places it at L7, beside `editor`, which it does
not depend on.

### 13.2 The kinds, as data

One table says what each kind of spec 10 is, read by `check`, the runtime, the panel and the window, so that they
never disagree. It is data,
static in the crate `types`, not a `match` per kind: a kind that a library or a plugin brings later (`lib.kind`,
M9) is declared in the same form, and `check`, the CLI and MCP read it without running its widget.

For each kind: its name; the types it shows, as patterns of types (a number with or without a unit, a `bool`, an
enumeration whose variants hold no values, a struct of arrays of numbers…); whether it can be a control, an indicator,
or both; its arguments, each with its type, its default, and whether `check` judges it (`default:`, `mode:`) or only the
drawing reads it (`label:`, `format:`, `history:`); what it does with a value at run time (`chart` adds to a history,
`button` follows its mode); its default size and its least size; its AccessKit role; the widget that draws it. A kind
that the table does not hold keeps `LC5003` and is drawn as a plain box with its name and its value: a widget that is
missing never stops a run, nor the drawing of the rest of the panel.

### 13.3 The values of the panel, from the run to the window

The runtime keeps the state of the panel of each call (10.5), and the trace writes each `set` when `Record values` is
on. For the top-level call only (ide.md 3), there is a **store of the panel** that the window reads while the run
goes, without the trace:

- **Kept by the run.** For each element: its last value, as a read of the program sees it, the time it was set on the
  clock of the run, how (`program`, `set`, `run.set_element`), and a sequence number that each change takes from one
  counter of the run; for a `chart`, its history, the last values set that hold its `history:` points of each curve,
  and never more than `history:` values, each with its number. The store is `runtime::run::PanelStore`, which `engine` gives each run and keeps until the next
  one; the values stay those of the runtime, written in JSON by `runtime::report::panel_answer` when they are read. The memory is that of one value per element and of the
  histories, whatever the rate of the program: a `ui.set` at 10 kHz replaces a value, it queues nothing. It counts in the
  memory of the run (`LC8005`), as the panel already does.
- **Read by the window**, through `run.panel` and `since` (commands.md 9.9): the elements changed after `since`, each
  once, with its last value, and the points that a `chart` added. A window calls it once per frame, so it receives at
  most one value per element per frame, the last one. The store is behind a lock that the run takes to write a value
  and a reader to copy what changed, a copy that stops at about what an answer holds; neither waits longer than that copy,
  and the run never waits for a window that is slow or gone.
- **Serializable and independent of the host.** What `run.panel` returns is JSON (commands.md 5), whose message names
  an element by a path (`stop_button`, and later `reading.ok` for a part of a composed element), the frame of its call
  and the time of the run: the same for the window of the IDE, an agent, and later another process or a page that
  shows a panel from afar (outline.md, Beyond M5). Today only the window of the IDE shows it, in the process of the
  session: no network.
- **Back to the run**, a control operated is `run.set_element` (6.4), the way the commands already take, with its
  refusals and its event of the trace. An `events` takes the same identity (element, frame, time) for a
  "value changed" (14.2).

`Running` of `ide` follows a run by `run.status` every 0.25 s; beside it, `ide::panel_values` calls `run.panel` once per
frame while a view `Panel` or the operator window shows the function run, one call at a time from the `seq` of the last
answer, and keeps the values after the run ends, until the window starts another or the file of the function run changes:
its body, its signature or its panel (ide.md 3). The session gives the SHA-256 of each file that it checked with the list
of the functions, and the window compares it after each check. A change of any other file leaves the values; the values on
the wires still come from the trace.

### 13.4 The crate `panel`

As `editor` takes the shapes of `diagram` and gives intents (12.6), `panel` takes a panel and gives intents:

- **In**: the elements of the function as `engine` gives them (`Drawing::panel` of the drawing that a window shows,
  from the file as it was checked, with the inputs of the function and their defaults: the picture of a function that
  never drew and the drawing kept of one that no longer draws hold them too, ide.md 3), each with its name, kind,
  direction, arguments, place and size (written, or the automatic place of `types::panel`), and its value of the run
  when there is one, otherwise its starting value (the panel lowered alone by `ir::lower_panel`, its values written by
  `runtime::report::panel_start`), with the text of a `numeric` that has a `format:` as the runtime writes it, which
  the panel shows and steps as it is, and the variants of the enumeration of a `dropdown`; the table of the kinds; the
  theme. Whether a function reads its panel live, whose controls are operated only in a run in real time (ide.md 3), is
  found by `check` (`Resolved::reads_panel_live`).
- **The display list.** Each widget turns an element and its value into a list of what to draw, in data: rectangles,
  lines, polylines, polygons, circles, texts, each with a token of the theme, never an egui call. The mark of an element that shows an
  input or an output is such a list too, made from the shapes of its terminal that `diagram` gives (`Element::terminal`). One painter turns the lists into
  egui shapes. Every widget draws that way, which is the interface a widget of a plugin will
  have (M9, outline.md), and which an SVG of the panel can use later. A chart of 100,000 points draws at most four points
  per pixel of its width (the first, the least, the most and the last of the points behind each column, so that the line
  ends on the last value), so its list has the size of the widget, not of the history.
- **Out**: intents, as those of the canvas: select, move by, resize, drop a kind from the palette, rename in place,
  operate a control (a value, a press, a release), which `ide` turns into commands, a drop, a move or a resize preceded
  by a `panel.move` by `[0, 0]` of the free elements in the same batch (spec 11.5). Its state is what is in progress:
  a gesture (a drag, a run of the keys of a move, a value typed and not entered yet, the list of a `dropdown` open), a
  move or a resize asked and shown where it lands until `engine` gives the elements back, or `ide` says it was refused,
  and the field of a name open over its element. The field of a `numeric` or a `text_box` that has the focus while the panel is operated
  is likewise a text field of egui over its widget, with the id of its element, so that its caret, its selection and its
  keys are those of every text field of the window (#614); its widget draws the rest of it, and the whole of it at rest.
  When a dialog takes the focus, this field and that of a name go on without it, and get it back once the dialog is closed,
  unless a widget of another layer has it (`behind.rs`, the rule of `kit_shell::behind`, 12.7). The selection is the session's (`view.select` with `elements`). The list of a `dropdown` is drawn on a layer
  of egui above the panel, so that it shows over the elements under it and past the edge of the panel.
- **Accessibility**: each element allocates its own response, with a stable id from its name and the role of its kind
  (D-03), as the nodes of the canvas do.

### 13.5 The window

`ViewKind::Panel` is beside `Diagram`, `Text` and `Block` in `engine::view::window`. The `Palette` of the view lists the
table of the kinds; the inspector of an element builds its fields from the arguments of its kind, so that a kind added
to the table needs no code in `ide`. The operator window is a window of the system as a detached one is (12.7, #463),
with a layout of its own: the bar, `Run`, `Abort`, the panel; it shows the run of the session, whatever the tab shown in
the window of the project.

### 13.6 Tests

| What | How |
|---|---|
| The kinds, the arguments, the modes (scenario 4) | Unit tests of the table; cases of `tests/acceptance/type-errors/` for `LC5020` to `LC5024`; run cases of `tests/acceptance/runs/` per mode, driven by `--set`, their `expected.json` worked out by the oracle agent from the documents alone |
| An element passed to a subfunction (scenario 5) | Run cases and type-error cases, by the oracle agent; `examples/soak/` checks and runs on its simulation file |
| The store of the panel (scenario 6) | A run whose loop does `ui.set` with no wait, read by `run.panel` every 16 ms on the clock of the test: one entry per element per read, the last value, the memory of the run flat, every `set` in the trace with `Record values`; each answer read back after a round trip through its JSON |
| The `panel.*` commands | Unit tests per command, the expected texts written by hand; undo byte for byte, as 12.10; the fuzz of `edit` runs them with the others, 8 hours before a tag |
| The widgets (scenario 8) | Snapshots with `egui_kittest`, under Linux only (the fonts of the other systems differ): each kind, as control and indicator where it is both, in the light and the dark theme, at rest and with a value, against a reference image of the repository. A reference is made once and looked at by a maintainer before it is kept; a test never writes one, and a change of one is a change of the pull request that a maintainer looks at, as any expected value (`AGENTS.md`). The AccessKit tree of each is read in the same tests |
| The window | As 12.10: the view `Panel` and the operator window driven through the `Host` of a session on `Memory`, what they show read from the AccessKit tree; `web-smoke` opens the view on the page |
| 60 frames/s (scenario 6) | By hand, on the reference machine, before a tag |

## 14. Several loops

The contract is in the
[spec](language-spec-v0.md) (6.2 the `until` of a `for`, 6.3 the carry trap, 6.5 `events`, 8 the statement of
determinism, 8.1 `atomic` and the waits, 8.3 queues, notifiers and deadlocks, 14.5 and A.5), [cli.md](cli.md) (5 and
6.4, `--replay`), [commands.md](commands.md) (7, 8 and 9.10) and [visual-notation.md](visual-notation.md) (4.1 and 5.3);
the scenarios are [acceptance-0.7.0.md](acceptance-0.7.0.md).

A wait for another loop is a task asleep in the scheduler, never a thread that
blocks. The order of spec 8 then stays a fact of the code, as it is for the locks of `atomic` (10.4), and the runtime
still builds for WASM.

### 14.1 Crates and layers

| Layer | Crate | For several loops |
|---|---|---|
| L0 | `types` | `Ty::Notifier` beside `Ty::Queue`; the family of a channel for `check::places` and `diagram`; the primitives `queue.*` and `notifier.*` and their signatures, generic in `T` |
| L1, L2 | `graph`, `format` | `Rhs::Events`, its arms (a source, a name bound, a body) and its canonical form; the `until` of a `For`; the contextual word `timeout` |
| L3 | `check` | The signatures of A.5 and their type argument; the arms of `events` (R-23, `LC4011`) and their types (R-7); `LC4009`, `LC4010`, `LC4107`, `LC4108`; `LC4004` for an `until` of a `for parallel`; a queue and a notifier out of the resources of `LC4102` |
| L4 | `ir` | `NodeKind::For` with an `until`; `NodeKind::Events`, its sources resolved (an element of the frame, an element parameter, a notifier value) and its regions |
| L4 | `edit` | `StructureKind::Events` and its head (`surround.rs`), its arms by their source, `structure.add_until`, `node.set_types` |
| L5 | `runtime` | The waits on a queue, a notifier and an `events` in `Machine` (14.2); the queue of events of each structure; the fault of a deadlock; the `until` of a `for` in `end_for_iteration` |
| L1 | `trace` | The `arm` of an `events` and `dropped`; the reader keeps the `set` events (#520), which `--replay` reads |
| L6 | `engine` | `replay` of `run.start`; `queues`, `events` and `waits` of the report; `structure.add_until`, `node.set_types`; the setting `appearance.channel_color` |
| L7 | `diagram`, `editor` | The wires of a channel; the `events` frame with its tabs and its mark; the `until` of a `for`; the routing of a wire that leaves one loop for another (#461) |
| L8 | `ide` | The type of `queue.new` and `notifier.new` asked at the drop; "Surround with ▸ `events`"; the `until` gesture |

`libs/queue` and `libs/notifier` hold the files of the blocks of the primitives (spec A.5), as
`libs/string` does; `cargo xtask libs` keeps its boundary.

### 14.2 Waits in the scheduler

The model is the lock of an `atomic` function (10.4, `run/machine/locks.rs`): a task that cannot go on is not ready and
not asleep, but waiting in a table, and what frees it makes it ready at the time of the run, in the global order.

- **A queue** is an entry of a table of the run, by the number of its handle: its capacity, its values (a ring of
  `Value`), whether it is closed, and two lists of waiters, the readers and the writers, each in the order they started
  to wait and in the global order among those of one time (the `Waiter` of the locks, `(Pos, seq)`). `queue.enqueue` on
  a queue with room, or with a reader waiting, gives the value at once and makes that reader ready; on a full queue the
  task waits. `queue.close` makes every waiter ready with `queue.closed`, the readers once the values are gone. A
  primitive that changes another task cannot be an `Outcome` of `Host` alone (`primitives/mod.rs`): these are
  operations of the `Machine`, as taking a lock is.
- **How full a queue is**, for whoever watches the run (`run.queues`, commands.md 6.4), is in a store of its own beside that of
  the panel (13.3), `runtime::run::QueueStore`, which `engine` gives each run and keeps until the next one: each queue open,
  where it was made, its capacity, and an atomic that the run writes after each change of its values. The lock of the store is
  taken as a queue is made or closed and by a reader, which copies at most 1,000 queues, so that a queue that is used costs no
  lock and the run never waits for a window that is slow or gone. `ide::queue_depths` calls it once per frame while the panel
  `Run` shows a run with an open queue, and every 0.25 s otherwise.
- **A notifier** is an entry of the same kind: its value, a counter of its sends, and the tasks
  that wait on it. Each `notifier.wait` keeps the count it saw in its frame, by its node, the iteration of a `for parallel`
  around it and the notifier it saw it on, so that a node in a loop remembers it from one iteration to the next, two
  calls of one function each have their own, and a wire that brings another notifier starts again from `initial:`. `notifier.send`
  makes ready every waiter whose count is behind.
- **An `events`** registers its sources when its frame starts: for each element, the frame that owns it (an element
  parameter is that of the caller, `Frame.passed`), so that `apply` (`--set`, `run.set_element`, the window) pushes an
  event onto the queue of each structure that names it, and `ui.set`, which goes through `put_element` with `SetBy::
  Program`, pushes none. The queue of a structure is bounded (64, spec 6.5); past it the oldest is dropped, counted for
  the report and written to the trace. A notifier source is not queued: the structure compares its count, as a
  `notifier.wait` does, and the oldest of what waits, by time then order of arrival, is taken. The run of the structure
  takes one event, or waits with the timeout of its `timeout` arm as a sleeper.
- **A timeout** is a sleeper of a heap of its own, which comes after every node ready at its time, so that a value
  put at that time is there for the call that waited until then (spec 8.3): the task waits in the table and among the
  timeouts at once; the first of the two that comes takes it out of the other, so that it never runs twice. An entry
  that a timeout ended stays in its table until such entries are half of it, so that timeouts cost no more than waits.
- **A deadlock** is found where `waits_for_nothing` finds the locks today (`LC8004`): in deterministic mode, no task
  ready, no sleeper, no work on the pool and no setting still to come, while tasks wait. When a wait on a queue, a
  notifier or an `events` is among them, it is the program's: the fault `LC8010`, whose report lists each wait from the
  tables (`waits`, commands.md 7). Waits on locks alone stay a bug of the runtime (`LC8004`). In real time nothing is a
  fault; an abort lists the same `waits`.
- **An abort or a fault** empties the tables with the run, after the waits have ended (spec 8.2), as for the locks.
- **Memory.** A value in a queue, the value of a notifier and an event kept count in the memory of the run (`LC8005`),
  as the panel does, so that a producer that never waits on a large queue still reaches the limit as a fault.
- **Three notes for `ref<T>`** (spec 8.1, to come): the tables share one shape, a resource that tasks wait for in
  order, which the access structure of Q-19 will reuse as a lock of its own; the list of `waits` covers every kind of
  wait, so a deadlock of `ref<T>` is reported by the same code; and the property "can wait" that `check` computes for
  `LC4010` (14.3) is the one its rule of nested access will need.

### 14.3 `check`

- **The signatures** of `queue.*` and `notifier.*` are those of primitives, generic in `T` (spec 3.5): a type argument
  fixes `T`, and `queue.new` without one takes it from what its line binds, or gives `LC3019`.
- **`LC4010`** needs to know whether a function can wait: a property of each function written in LabCraft, true when
  its body holds a waiting primitive or an `events`, or calls a function that
  can wait, computed to a fixed point over the calls of every function whose body is resolved, across libraries (those
  of the folder for `check`, every library a run loads), so that a cycle of calls ends; a call through a reference adds
  nothing (spec 8.1). The walk goes back over the calls breadth first from the functions that wait, so each function
  keeps a shortest way to a wait, which gives the chain of the message and the wait of `related` without walking it
  again (`check/src/declare/body/waits.rs`).
- **`LC4107`**, the carry trap: in the body of a loop, the values that depend on the current value of a carry
  without going through the value given to its `next`, found by one walk of the dataflow of the body; an `until` among
  them gives the warning, once per carry.
- **`LC4108`**: per function, each `queue.new` and what continues its value (a new name, a carry, what a structure
  gives, as 8.1 follows a resource), the `queue.dequeue` without `timeout:` that read it, and the `queue.close` or the
  calls of functions written in LabCraft that receive it.
- **`LC4009` and `LC4011`** come from the walk of the structures (`open_branching`), which knows the loop it is in.

### 14.4 The diagram

`places::family` gives a queue and a notifier the family of a channel, not that of a resource; `diagram` draws their
wires and terminals (visual notation 4.1). The frame of an `events` is that of a `match` with its own head: no
selector, a terminal per notifier source and one for the duration of the timeout, tabs from the sources. The `until`
of a `for` reuses that of a `loop`. A wire of a channel goes from the loop that makes it to the loops that use it,
across their edges as an outer value does: when two loops stand side by side, the routing of #461 keeps it out of the
way of the other wires.

### 14.5 Tests

| What | How |
|---|---|
| Queues, notifiers, deadlocks (scenarios 5 and 7) | Run cases of `tests/acceptance/runs/` and cases of `tests/acceptance/type-errors/`, their `expected.json` worked out by the oracle agent from the documents alone; unit tests of the tables of the `Machine` (the order of the waiters, a timeout against a wake at the same time, a close while tasks wait); a WASM build of the runtime with its tests (D-22) |
| `events` (scenario 4) | Run cases driven by `--set` at given times, a `ui.set` that wakes nothing, each mode of a `button`, the bound and what it drops; type-error cases for `LC4009` and `LC4011` |
| `for … until` (scenario 6) | Run cases and type-error cases; the round trip of `format` |
| The three loops (scenarios 1 and 3) | The run cases of `examples/soak_bench/`, on its simulation file and on one whose supply stops answering |
| Replay (scenario 8) | The run of scenario 1 with its trace, and a run in real time on the real clock, driven by `run.set_element` as the window drives it; each trace replayed with `--replay` and `replay` of `run.start` in deterministic mode: the same outputs, the same arms, the same commands to the supply, the same file |
| Drawing and editing (scenario 9) | The snapshots of `diagram` for the wires of a channel, an `events` and the `until` of a `for`, looked at by a maintainer before they are kept; unit tests of `structure.surround` with `events`, `structure.add_arm` on an `events`, `structure.add_until` and `node.set_types`, undo byte for byte |
| Fuzz | A target that drives `queue.*` and `notifier.*` with random operations, times and closes, against a model written in the test: no panic, no value lost or given twice, no wait left when the model has none; the fuzz of `edit` runs the commands of 9.10, 8 hours before a tag |

## 15. Drawing with the mouse

The contract is in
[diagram-editing.md](diagram-editing.md) (2.7), the [spec](language-spec-v0.md) (11 and 14.6),
[commands.md](commands.md) (9.11), [ide.md](ide.md) (3 and 4) and [cli.md](cli.md) (`LC5025`); the scenarios are
[acceptance-0.8.0.md](acceptance-0.8.0.md).

### 15.1 Crates and layers

| Layer | Crate | For drawing with the mouse |
|---|---|---|
| L0 | `types` | `LC5025` |
| L1, L2 | `graph`, `format` | The `size` of a `node` entry and the open wire of `layout`, read, kept and written in canonical form |
| L3 | `check` | `LC5025`; `LC5004`, `LC5005`, `LC5006` and `LC5007` on the two new forms; the fields of a struct that fit a type, asked by `edit` and by the window; the uses of a type and of its members |
| L4 | `edit` | `structure.surround` with a hole, a place and a size; a path as `from`; `wire.leave`, `node.resize`, `node.set_unit`, the `type.*` commands; the open wire that follows a rename, a delete and a change of frame |
| L5 | `diagram` | The frame that two corners give, for the preview; the shapes of the constants; the open wire; the stub past the pill of a field; no terminal for a structure that gives nothing; the branches of a wire that a right-click at a point can take away (`WireOf::branches_at`) |
| L6 | `engine` | The commands of 9.11 and their settings |
| L7 | `editor` | The wire by clicks, the tool of two points, the click, the drag and the corner of a constant, the list of fields; the menu of the branches of a wire |
| L8 | `ide` | The list of quick insertion, the group `Structures` of `Palette`, the list of the arms of an `events`, the view `Type`; `wire.disconnect` of the branch chosen |

### 15.2 What to hold

- **One state for the wire being drawn.** A drag, clicks and the keyboard (`W`, notation 2.6) are three ways into one
  gesture: one state, one verdict (`ports::wiring`), one end. A second path would drift from the first.
- **What the preview shows is what is written.** The frame previewed by the tool of two points, its nodes lit and its
  growth come from `diagram`, which sizes every frame (`surrounding.rs`, on the geometry of `place.rs`);
  `structure.surround` is given the place and the size previewed, and a test holds the two together. The command judges
  them again on the drawing of its text (`settle.rs` of `edit`). `editor` computes neither.
- **The shape of a constant is in `diagram`**, for every constant and every drawing. `editor` asks which shape is under
  the pointer, and acts on the answer. So do the branches of a wire: which readers run along the point right-clicked,
  each branch as `wire.disconnect` names it and its reader as the menu names it come from `diagram` (#758); `editor`
  builds the menu of the answer.
- **The hints.** A change of a row of the table of gestures (notation 2.6) changes `hints.rs` with it: a test
  ties them.
- **The uses of a type** come from the resolution of `check`, never from a search in the text.

### 15.4 Adding a node and a structure

- **The tool of two points** is `Canvas::draw_structure` (`editor/src/framing.rs`): it takes a `NewStructure`, the head of
  the structure for its preview and what it reads in place of its hole, and keeps the pointer, Enter and Escape until its
  second corner, or Escape, or until another field takes the keyboard; behind a dialog it hears neither key (ide.md 2). Nothing else of the canvas reads them meanwhile. `labcraft_diagram::surrounding` gives the nodes,
  the place and the size, worked out again only when a corner changes place on the grid; `previewed` gives the band and
  the tabs. `Intent::Structure` is `structure.surround`. From its first corner, it is a gesture for the lock of 12.5. A
  structure dragged from `Palette` is the same preview, at the default size, its payload the `StructureKind`: the canvas
  it comes over makes the `NewStructure`, whose names leave those of its own drawing.
- **The list** is `ide/src/insert.rs`, its lines worked out from the catalog, the search and what is unfolded; the blocks
  of its rows are those of the grid of `Palette`, asked in the same batches. `ide/src/structures.rs` says which structures
  take a wire, what they read, and the arms of a type, from the variants that `functions.list` gives and with the names
  that `edit` gives them (`labcraft_edit::match_arms`). An output without a name is previewed under the name that `edit`
  gives to that output (`labcraft_edit::of_function_output`), from the call in the title of its node
  (`Canvas::title_of_value`).
- **The first wire of a `match`**: `Canvas::first_wire_of` says that an input is the hole of a `match` whose only arm is
  `_`, and the window adds the commands of its arms to the batch of the wire, whichever gesture draws it.
- **The right edge of an arm** is that of its structure: `parts::out_edge` lights it while a wire is drawn from a value of
  the arm, and `parts::edge_drop` says what a drop there makes; both ask `parts::goes_out` which body gives the value. `edge_drop` gives the height of the output too,
  from `diagram::right_edge` and by the rules of the left edge (`entering::room`, `edge::nearest_free_within`), and `Wiring::exit` holds where
  its square shows, which the wire ends on.
- **The right edge of a structure** under a wire drawn back from an input is `editor/asking.rs`: `Wiring::asks`, as `Wiring::entry` on the left.
  Whether an output of the structure can go to the input is `diagram::exits`, asked once per wire: it judges an output that is not there yet by
  the rules of `diagram::wiring`. `Intent::AskOutput` is a `commands.batch`, the part with `?`, then `wire.connect`.
- **The left edge of a structure** under a wire drawn back from an input inside it is `editor/inward.rs`, the other side of `Wiring::asks`, from
  `diagram::inlets`, asked once per wire. `Intent::AskInput` is a `commands.batch`: `constant.add` of `?`, `wire.enter`, `wire.connect`.
- **The edge of the function** under a wire is `editor/function_edge.rs`, the third side of `Wiring::asks`: `signature::made_by_wire`, asked once per
  wire, says what the terminal becomes or why not, and `edge::height_on_the_function` gives the height, by the rules of a slide. `Wiring::find_making`
  leaves the wire to the edge of a structure that is nearer. `Intent::MakeTerminal`, which the context menu asks too, without a height, is a
  `commands.batch`: `signature.add`, `wire.connect`, and with a height `terminal.move`.
- **A hole with a name** (`b = ?`) as the end of a wire is an output port that holds a hole (`Holds::Hole`). `diagram/holes.rs` finds what reads it, once per
  wire, and judges the wire on each reader by the rules of `diagram::wiring`; `Wiring::holes` gives the canvas the input that each hole stands for.
  `edit/fill.rs` writes the wire.
- **The left edge of a structure** under a wire is `editor/entering.rs`: `Wiring::entry` holds the height that the pointer
  gives, on the grid and clear of the other squares, and `Entry::does` what a drop does there with Alt up or down, which the
  painting, the drop and the click all ask. Whether the value can come in, and what stands on that edge, is `diagram::entrances`, asked once per wire, as
  `wire.enter` judges it. `Port::unread` tells the canvas that Delete removes a notch, by the name that the drawing gives its wire
  (`BranchOf`).

### 15.5 The uses of a function, a type or an element, and the commands of a type

- **The uses of a type and of its members** are `check/src/uses.rs`: one walk of each file that the check read, which
  asks `Resolved` what each path means. `Checked::places_of_member` gives every place that names a member, by the ids of
  the file, and `Checked::uses_of_type` the nodes, up to a bound, named as `command_names` of `diagram` names them (a test
  of `engine` holds the two together). Pass 4 types nothing of a generic function, nor what a cycle holds: there,
  `check/src/uses/values.rs` takes the type of a value from the signature and from the line that binds it. It reports
  nothing, and what it cannot tell is `unresolved`. The value of a type that has an error, or that holds a type with one,
  has no type (pass 2): `Checked::knows_members_of` says when, and `Checked::fault_of_type` in which file.
- **The uses of a function and of an element** come from the same walk (`Checked::uses_of_function`, `Checked::uses_of_element`).
  `engine/src/edits/uses.rs` answers `project.uses` and `type.uses` with them, written once (`written`).
- **The words of a file** are `check/src/uses/words.rs`: `Checked::words` goes through a file in the order of its text and gives each
  name, constant, pattern and comment (`Said`) that its caller wants, with what holds it as a use is held. `engine/src/edits/search.rs`
  answers `project.search` with them: `Sought` compares, and the clock of the session says when to stop. A shipped library is searched in a check
  of its own, kept for the next letter (`Session::checked_shipped`).
- **The commands of a type** are `edit/src/members.rs`. `type.rename_member` asks `Judge::places_of_member`, reads each
  file that has some, and renames there: the same text gives the same ids, and a place that is not there is `file.stale`.
  `File::members_mut` (`graph/src/paths.rs`) goes through the paths and the fields, those of the panel included.

### 15.6 The arms of an `events`

- **What an arm can wait on** is in `editor/src/sources.rs`, from the drawing: `Nameable` of `diagram` says which elements an
  `events` can wait on (R-23) and which are a press, `seen_but` which notifiers its frame sees, without those that
  `Index::depend_on` says depend on it. `arms_offered` gives the arms as
  `structure.add_arm` takes them; `with_value` binds the value, for a structure drawn from a wire (15.4) too, under a name that
  `signature::names_taken` leaves, the one rule of the names that a gesture gives.
- **The list** is opened by `Intent::ListArms` and drawn by `ide/src/arms.rs`. Its frame, its rows and its keys are those of quick
  insertion, in `ide/src/list.rs`, which both use. "Type it…" goes back to the canvas (`Canvas::type_arm`).
- **"With its value"** is `Intent::SetPatterns`: `structure.set_patterns` leaves the holes, as it does for any pattern. No
  command changed. The arm `_` of a `handle` has it too (#828): `BodyDrawn::handle` says the arm is one, and
  `sources::toggled_other` binds its error under `other`; the tab, and the menu, name it by `other_tab` of `diagram`.

### 15.7 A field of a struct

- **The fields of a struct** are `Checked::fields_of` (`check/src/fields.rs`), three levels down, cut at a bound, and say
  whether they are all there: `edit` asks them of its judge (`Judge::fields_of`) only for a path, and reads a path that a
  cut list does not hold as a field all the same; the drawing of the window (`ViewState::fields`, never an export) lists
  them through `Builder::fields`, bounded in number and in length, typed, in `Drawing::fields`.
- **A path as `from`** is `field_path` of `edit/src/wire.rs`: the wire starts at the value and writes the path; `check` judges
  the type, as for any wire. A struct refused where a field would fit is tried again with its fields, on a copy of the text
  before the command, to name the fields that fit in its message: only the check of the text knows what the input takes.
  Eight at most, the likest first: `FieldShape::bounds`, the bounds that the check finds holding the type of each field,
  against the bound that the refusal describes (`Bound::described`).
- **Whether a field goes there, and fits** is `takes_field` and `fields_for` of `diagram`, which judge each field as `wiring`
  judges a value (`refusal_of`); `field_wiring` judges a wire from a field. The editor asks them (`editor/src/paths.rs`),
  once when a wire starts (`Wiring::field_fits`), and computes neither.
- **The stub** is drawn by `wire_groups` of `diagram`, from the field that `graph` puts on the pill (`PillField`): the wire
  stops at the pill of a field of another family, and a wire of that family goes on to the terminal. `FieldStub` says where a
  wire is cut, for the drawing and for the preview of a drag, among several pills too. Pills before an input are kept on it
  (`Port::pills`), each with its field, its value, its wire and what it gives of the input (`PillOf`): a click on one opens the
  list, and the wire picked ends at `y.i.1` for the end of a range, though the input and its wires are named `y.i`, from which
  the entries of `layout` are made. A pill before the right edge of a frame has no input (`PillField::reader`). What a pill
  shows is `Wire::way`, all that the reader, the lines that give a second name and the node that gives an output of the
  function converted put between the value where the wire starts and its end.
- **The place of the pills of one terminal** is worked out once for the room that they take and for where they are drawn:
  `beside` of `diagram/src/size.rs`, on the left and the right of a block, before the edge of a structure (`pills_before`) and
  before the right edge of a frame (`right_pills`), and `stack_pills` above and below a block. Each goes through the pills of a
  terminal once, however many wires reach it.
- **The list** is opened by `Intent::ListFields` and drawn by `ide/src/field_list.rs`, on the frame of `ide/src/list.rs`; the
  field chosen is the `Intent::Wire` it holds, from the path.
