# Roadmap

This page says where the project stands, what the themes and the releases are, and how the Rust code is organized. It is
the one place that says so: the other documents say what is true, and link here.

## Where we are

Release 0.9.0 is the last one published. A program is drawn with the mouse in the window or in the browser, with its front
panel beside it; it runs on simulated instruments or on real devices over TCP and serial ports, in one loop or in several
that talk to each other; an agent writes, checks, runs and fixes programs over MCP, alone or attached to the window.

The window keeps its places and explains itself: each view has its area, F1 gives the help of what is selected, and a
right click the commands of what it is on. What is decided and not built is marked *(planned)* in [ide.md](ide.md) and
[diagram-editing.md](diagram-editing.md).

**Next is 0.10.0, libraries** (themes M2 and Libraries): a user makes a library, and uses it in another project.

The language and its file format are not frozen: their open questions are Q-1 to Q-31 of
[language-spec-v0.md](language-spec-v0.md) (section 15), those of the notation N-1 to N-15 of
[visual-notation.md](visual-notation.md). Feedback on the language matters most at this stage: see
[CONTRIBUTING.md](../CONTRIBUTING.md).

## Themes and releases

The roadmap has two kinds of entries:

- a **theme** is an area of LabCraft that keeps growing: M1 the editor, M4 real I/O, M3 the panel… The numbers stay
  the names of the themes, which the documents and the issues already use; older documents call them milestones. A theme has no end: what is not needed now stays in it, often as an issue for a contributor;
- a **release** is what a user can do once it ships: a number `0.x.0` (the tag `v0.x.0`, the milestone on GitHub and the
  note of [releases/](releases/)), an **exit criterion** said in what the user does, and a slice of one theme or of
  several. A fix is `0.x.1`. The tags before `v0.4.0` carry the name of a theme (`v0.3.0-m0`); the next ones do not.

An issue has the label of its theme; it gets the milestone of a release only when it is planned in it. The issues with
a theme and no release are the backlog.

A library shipped with LabCraft (in `libs/`) belongs to the theme that gives it its capability: `visa`, `scpi`, `net`,
`serial`, `file` and `bytes` to M4, which brings real I/O; one that needs no new capability
(`math`, `stats`, `csv`, `log`…) to the theme Libraries. A package (D-25), distributed by the package manager and not
shipped with LabCraft, has no theme and no release here: until the package manager of M11, its idea is an issue labelled
`package`, and what it needs from LabCraft (calling C, publishing a package) is an issue of the theme concerned.

**Former names.** M0a (read, check, write), M0b (run, agents) and M0v (the viewer) are the three parts of M0, the first
milestone, which built the theme Core ([acceptance-m0.md](acceptance-m0.md)); M1r is release 0.4.0; M2a and M2b are the
theme M2; M7, native compilation, is part of M6. Dated texts, such as the staging of a decision in
[decisions.md](decisions.md), keep the names of their date.

### Themes

| # | Theme | Content |
|---|---|---|
| — | Core | Reading, checking, writing, running and drawing a program: the parser, `fmt`, `check`, the interpreter and its scheduler, the trace, `diagram`, the command line and the MCP server |
| M1 | Diagram editor | Editing on the canvas: placement, wiring, selection, undo, quick insertion of a node by name; tidying a wire, a selection or a whole function again, and a wire routed by hand (`via`); the agent and the human edit the same program, through the MCP server attached to the IDE, which takes the folders an agent may read and write as the other Craft apps do (RFC-0015, [craft-ecosystem.md](craft-ecosystem.md)). Target: 60 frames/s while editing 1,000 nodes |
| M4 | Real I/O | ([io.md](io.md)) Two transports in pure Rust, TCP and serial, under the `visa` library and as raw bytes (`net`, `serial`) for the devices without VISA; the `file` library (text and bytes); consent for every real resource; bitwise operations, integer division and the `bytes` library, so that a protocol is written in LabCraft, with Modbus TCP as the example; more of the `scpi` library. The other transports of D-17 (VXI-11, HiSLIP, USBTMC, GPIB through an adapter), the binding to an installed VISA and the other buses come after, each a library of its own |
| M3 | Panel | Controls and indicators, graphs, live update, properties |
| M2 | Full language v1 | Communication: queues and notifiers, the `events` structure, leaving a `for` early (Q-22), all three built; `ref<T>` and its access structure (Q-19), to come. Types and libraries, to come: generic functions, with units (Q-12), `map<K, V>` and `set<T>` (Q-28), shared constants (Q-29), manifests of user libraries and their dependencies |
| M5 | Debugger | Probes, breakpoints, single-stepping, execution animation, value history |
| M6 | Build and targets | What the program becomes and where it runs: a standalone executable (the interpreter shipped with the program), a C ABI DLL, a .NET facade; native compilation by Cranelift, with equivalence tests with the interpreter, when speed needs it, and for the 64-bit embedded Linux targets of D-24; those and the other targets of D-24 come after v1 (horizon 2) |
| M8 | Inbound interop | Calling C DLLs, .NET, Python (`extern` functions) |
| M9 | Plugins | WASM, manifest, permissions |
| M10 | Web | Simulation in the browser, where the IDE edits already |
| M11 | Packages | Manifest, locking, install from git, then registry (D-25) |
| — | Libraries | The libraries shipped with LabCraft that need no new capability of the runtime: computing, analysis, files read into a type, logging, tests (`math`, `stats`, `signal`, `fit`, `csv`, `json`, `log`, `test`…); many wait for the generics and the units in the signatures of M2 |
| — | Distribution | An installer for Windows, signed from the first release after its certificate arrives (#255); an archive or a package for Linux; the macOS archives built and tried by the CI, signed and notarized later (an issue open to contributors). Until the first signed installer, the archives of a release are not signed for the platforms, and a later release is planned to add a signed provenance to their checksums |
| — | Tooling | What the project is built and checked with: the CI, `xtask`, the fuzzing, the hooks for agents, the welcome of contributors |
| — | IDE layout | What the IDEs its users know have, in the window (#445, [ide.md](ide.md) 2 to 9). Built: the areas and the bars of icons, the menus, Back and Forward, the help, the context menus, every function in its window (#472), the menu of a tab, the grid of `Palette`, real detached windows (#185); later, breadcrumbs, Ctrl+P, Ctrl+Tab, the filter of `Project`, `Git` and the third view of `Palette` |

LabCraft is for more than SCPI benches: a serial or network device with a protocol of its own, a supervision, a control
system, a Raspberry Pi. What is still to come of M2, M3 and M5, and what must be decided early for the themes after them,
is outlined in [outline.md](outline.md).

### Releases

**Published**, each with its note in [releases/](releases/):

| Release | What a user does with it | Scenarios |
|---|---|---|
| 0.4.0, the editor | Installs LabCraft from the installer on Windows or from the archive elsewhere, opens an example, changes it in the diagram and runs it on the simulator | [acceptance-m1.md](acceptance-m1.md) |
| 0.5.0, the first real bench | Draws a program that talks to a real device over TCP and to another over a serial port; the same program runs on a `--sim` file without changing a line; an attached agent touches the hardware only after the human has said yes | [acceptance-0.5.0.md](acceptance-0.5.0.md) |
| 0.6.0, the bench has its panel | Draws a front panel with the mouse, from which an operator starts a test, with buttons, values, graphs and Stop | [acceptance-0.6.0.md](acceptance-0.6.0.md) |
| 0.7.0, several loops | Writes acquisition, HMI and log in loops that talk to each other, whose Stop ends them all without losing a measure | [acceptance-0.7.0.md](acceptance-0.7.0.md) |
| 0.8.0, drawing with the mouse | Builds `examples/soak_bench` with the mouse, without opening the view `Text`, and runs it on the simulator | [acceptance-0.8.0.md](acceptance-0.8.0.md) |
| 0.9.0, the structure of the IDE | Opens an example and runs it, in a window whose places never change and that explains itself | [acceptance-0.9.0.md](acceptance-0.9.0.md) |

**To come.** A release is cut in detail when its documents are written; the later ones are one line each, proposed, and
their order and numbers may change.

| Release | Exit criterion | Slice |
|---|---|---|
| 0.10.0, libraries | A user makes a library, with its manifest and its private functions, and uses it in another project ([acceptance-0.10.0.md](acceptance-0.10.0.md)) | M2: user libraries; Libraries: `csv` (#636) |
| 0.11.0, the build | Written with its documents | — |
| Later, the debugger | See the program run and stop it where one wants, the human as well as the agent | M5 |

What a release does not need stays in its theme: for M4, USB and USBTMC, the other buses and transports, Modbus RTU
([io.md](io.md), section 11).

**Horizon 2, after v1:** real-time embedded Linux targets (D-24), controller mode and fieldbuses
(D-26), with timed loops and cyclic tasks (spec 6.4), libraries generated from the Craft apps, LabCraft
as a plugin of a Craft app (D-27), variables shared between programs (D-04). The package manifest
(D-25) is designed with the user libraries of M2 (the libraries shipped with LabCraft declare
their categories, `always` functions, resources and dependencies already), even if the registry
comes later.

## M0 acceptance scenarios

What the theme Core holds to, detailed in [acceptance-m0.md](acceptance-m0.md).

1. An agent is given: "Read the voltage of a multimeter over SCPI, check that it is between 220
   and 240 V, return PASS or FAIL." It produces a valid program, runs it against the simulated
   multimeter, and gets PASS. The simulated voltage is changed to 250 V, and it gets FAIL.
2. A program with a type error is rejected with a message that names the node and the wire at
   fault, readable by an agent.
3. Two independent branches run in parallel: their order does not change the result, an error in one
   does not stop the other, a Stop switch ends both loops cleanly, and an abort leaves no session
   open except those it reports as leaked.
4. A hostile file (truncated, absurd values, deep nesting) never crashes the tool.
5. The same program, saved again, produces a byte-for-byte identical file.
6. The viewer draws every example following the notation, the same way every time, and redraws
   within a fraction of a second when an agent rewrites the file.

## Layers of the Rust code

As in the Craft apps: a crate depends only on strictly lower layers, checked by
`cargo xtask layers`. Nothing below L7 depends on egui.

| Layer | Crates | Role |
|---|---|---|
| L0 | `types` | Types, values, physical units, diagnostics |
| L1 | `graph` | Semantic model of the program, separate layout |
| L1 | `trace` | The trace of a run and the JSON form of values: events, a bounded writer and reader (commands.md 5, 8) |
| L2 | `format` | Reading and writing the format, migrations |
| L3 | `check` | Name resolution, signatures (those of the primitives too), type and connection checking |
| L4 | `ir` | Dataflow IR, analyses, linear IR |
| L4 | `edit` | The editing operations on the text of a file: text in, text out ([architecture](architecture.md), 12.3) |
| L5 | `runtime` | Scheduler, interpreter, values, probes and breakpoints; the native primitives of the language (`core`, `string`, `array`, `errors`, `time`, `ui`, `bytes`) |
| L5 | `diagram` | Automatic placement, wire routing and the visual notation as shapes, headless, with SVG export; run values come in as plain data |
| L5 | `interop` | C ABI, .NET, Python |
| L6 | `engine` | Session, command registry, undo, journal, crash reports |
| L6 | native crates of libraries | The bodies of `extern rust` functions, beside their library: `libs/visa`, `examples/results_log` ([architecture](architecture.md), section 10) |
| L7 | `editor`, `panel`, `mcp`, `codegen` | Reusable egui diagram canvas that a Craft app can embed (D-27); the front panel, drawn through a display list and edited ([architecture](architecture.md), 13.4); MCP server; Cranelift and building executables and DLLs |
| L8 | `ide` | The window of the IDE, once for the desktop and the web (panels, inspector, later the debugger), on the canvas of `editor` |
| kit | `kit-i18n`, `kit-text`, `kit-text-egui`, `kit-shell` | The pieces of the window that are not about LabCraft, for other IDEs: they depend on no crate of LabCraft ([ide.md](ide.md), 11) |
| apps | `labcraft`, `labcraft-cli`, `labcraft-web` | Desktop, CLI, browser |

### Libraries shipped with LabCraft (`libs/`)

`visa`, `scpi` and later instrument drivers are not part of the language (spec, section 1): they
are libraries, shipped with LabCraft in `libs/`, apart from the crates of the tool. Each is an
ordinary library folder, with its `labcraft.toml` and `.lcf` files, plus a Rust crate when it has
native functions. A native function is declared in a `.lcf` file with `extern rust` (spec 4.1):
the signature is LabCraft, read by `check` and the drawing; the body is the crate,
registered with the runtime. The rule, checked by `cargo xtask`: **no crate of `crates/` depends
on `libs/`**; only the apps and the test harness link them. The boundary that packages (M11) will use is tried that way.
When the registry exists, these libraries can be published as packages.

| Library | Content |
|---|---|
| `libs/visa` | Its functions, written in LabCraft over `net` and `serial`, and its manifest, with `visa.close` marked `always` ([libs/visa](../libs/visa/README.md)); its sub-library `visa.sim`, whose native body is the simulator of `SIM::` resources ([libs/visa/simulation.md](../libs/visa/simulation.md)), with the instrument definitions, in `libs/visa/sim/` |
| `libs/net`, `libs/serial`, `libs/file`, `libs/console` | TCP and UDP, serial ports, files and the console, with native bodies ([io.md](io.md)) |
| `libs/scpi` | Written in LabCraft over `visa`: `query_f64`, `check_errors`… The first library shipped in the language itself, and the model for driver authors |
| `libs/csv` | Written in LabCraft over `file`: `start`, `append_row`, `read`, `row` ([libs/csv](../libs/csv/README.md)) |
| `libs/core` | No library: a file per primitive of `core`, which gives its block, `terminals`, `icon` and, but for `core.call`, `outline { template primitive }` (spec A.1). `use core` names the primitives; `check` embeds these files for the drawing (`labcraft_check::primitive_blocks`), and says nothing of them as they are, or changed only in what `fmt` undoes |
| `libs/string`, `libs/errors` | No library: a file per primitive of `string` and `errors` of spec A.2, which gives its ordinary block, `terminals` and `icon` (spec A.2); embedded and known as those of `libs/core` |
| `libs/queue`, `libs/notifier` | No library: a file per primitive of `queue` and `notifier` of spec A.5, as those of `libs/string` |
| `libs/array`, `libs/time`, `libs/bytes` | No library: a file per primitive of `array`, `time` and `bytes` of spec A.2, as those of `libs/string` |
| `libs/ui` | No library: a file for `ui.get` and one for `ui.set`, as those of `libs/string`, and a file more of each for every kind of element, which gives its icon (spec A.2) |

The primitives of the language (`core`, `string`, `array`, `errors`, `time`, `ui`, `bytes`) stay native in
`runtime`: they are the standard library.

## Repository layout

Modeled on SolidCraft and GridCraft; folders appear with the themes that need them:

```text
LabCraft/
├── AGENTS.md            instructions for agents (rules, session start)
├── CLAUDE.md            points to AGENTS.md
├── README.md
├── CONTRIBUTING.md
├── ATTRIBUTION.md       every asset and adapted code
├── NOTICE               trademarks cited (NI, LabVIEW…) only to describe compatibility
├── LICENSE-MIT, LICENSE-APACHE
├── Cargo.toml           workspace, edition 2024, resolver 3, shared lints
├── crates/              the layers above
├── apps/                labcraft, labcraft-cli, labcraft-web
├── kit/                 pieces of the window for any IDE: kit-i18n, kit-text, kit-text-egui, kit-shell
├── libs/                libraries shipped with LabCraft: visa, scpi; embedded, the crate that embeds them
├── i18n/                the translations of the window, a file for each language
├── docs/                language, notation, architecture, MCP, commands
├── examples/            example programs, in the text format
├── skills/              skills for agents (write, debug, test a program)
├── tests/               acceptance corpora and their harness, backend equivalence tests
├── fuzz/                cargo fuzz targets, on a pinned nightly, outside the workspace
├── relay/               the service that `Send` of a report calls, apart from LabCraft
├── xtask/               ci, layers, libs boundary, assets, wasm, command catalog
└── tools/               independent Python calculations of expected values (oracles)
```
