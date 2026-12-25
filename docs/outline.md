# Outline of the themes to come — not a specification

This page outlines what is still to come of the themes M3, M2 and M5, and what must be decided early for the themes
beyond. It is not a specification and decides no rule of the language: each theme gets its specification when its work
starts, and what is built then shrinks here to one line and a link. "Beyond M5" gains a line at each decision that
touches a later theme. A theme has no end; which slice of it goes in which release, with its exit criterion, is in
[roadmap.md](roadmap.md) ("Releases").

A decision of [decisions.md](decisions.md) or a settled question of the spec is decided; everything else here is
*proposed*, and the specification of its theme settles it.

## 2. The themes

### M4: real I/O

Built: [io.md](io.md) and the pages of the libraries `net`, `serial`, `file` and `visa` (`libs/`). What is left for later is
in its section 11.

### M3: front panel

Built: spec 10, 10.1 and 11.5, [ide.md](ide.md) 3 and 9, [commands.md](commands.md) 9.9,
[architecture.md](architecture.md) 13.

**To come**

- **More elements**: `table`, `tabs` and the containers (a stack, a grid, a frame, whose words spec 11.5 reserves).
  Gauges and rich decorations: later; widgets made by a user: below and part 3.
- **A widget composed in LabCraft** (a group of elements reused under a name). Direction: the panel of a function used as
  a sub-panel, which keeps R-19 (spec 14.7);
  `run.panel` already names an element by a path, so that a part of a composed element has its own
  ([commands.md](commands.md) 9.9).
- **The look changed during the run**, by `ui.set` of a property (the colour of a `led`).

**Out.** Standalone executable with its front panel (M6), web HMI served by an executable (M10 or later), remote panel
(horizon 2).

**Risks.** The list of elements that grows; the front panel is a compatibility surface (a change of egui moves what an
operator sees): snapshots of the front panel for each element.

### M2: the full language

Built, the communication between loops: spec 6.2, 6.3, 6.5, 8.1 and 8.3, [commands.md](commands.md) 9.10,
[architecture.md](architecture.md) 14.

**Goal.** Write a real program with several loops (acquisition, HMI, log: a bench, a supervision, a control system), on
which the analysis libraries of the theme Libraries (`stats`, `signal`, `fit`) then build.

**To come: communication.** `ref<T>` and its access structure (Q-19, `check` refuses a nested access that it sees), and
request and reply (spec 8.3).

**To come: types and libraries** (the user libraries in release 0.10.0; the generics later, with the library `stats` that needs
them): user generics, with the units in the signatures (Q-12); `map<K, V>` and `set<T>` (Q-28);
shared constants (Q-29); manifests of the user libraries (D-25: dependencies; their `always` and `resources` are read already), with their page in
the IDE (at the head of the library in the tree: name, version, dependencies, and the text, to switch like `Diagram` and
`Text`), storage folders without namespace, private functions; the recommended entry (Q-31), with the
signatures.

**Out.** `timed loop` and `cyclic task` (horizon 2, D-24 and D-26), actors (a library in LabCraft, validated first on an
example by hand in M2), `config` (Q-15, in the theme Libraries, with the generics of M2).

**Needs.** From the specs: D-04's "typed shared variables" are `ref<T>` within a
program (M2); between programs, they wait for a tag engine, horizon 2 (D-04, staging). **From the rules of
editing** (commands.md 9.1 and 9.2): each new construct (the access to `ref<T>`) is written incomplete,
with a hole `?` at each place the text cannot omit, and each of its places has a name for the commands; otherwise the
editor cannot place it step by step. Its grammar (spec 14) says so from its spec.

**Risks.** The time the design of the language takes; deadlocks.

### M5: debugger

**Goal.** See the program run and stop it where one wants, the human as well as the agent.

**In**

- **Probes**: values on the wires during the run, history of a probe (the curve that a trace gives already). The trace is a file,
  written only when `Record values` is on (off by default, ide.md 3): M5 keeps the values **in memory** during the
  session, and the file when `Record values` is on (to compare two runs, give them to an agent, keep them after a crash,
  read them on the web).
- **Breakpoints** on a node or a wire, conditional; **pause and step** (next node, end of iteration, exit of the call);
  **animation** of the execution; open a call to see its values.
- Everything goes through commands (`debug.*`): the agent debugs by MCP like the human (D-18): the agent sets a probe or a
  breakpoint on what it names, the human on what they select, by the same commands (commands.md 9.2). **Their `effects`** (commands.md 1), which the policies of the attached agent read (ide.md 8):
  setting or removing a breakpoint or a probe has none (it is view state); pause, step and resume are `run`.
- Their place in the window is decided: the panel `Debug`, in the bottom area beside `Run` (ide.md 6). Until it is built,
  a planned panel stands there. Where `Pause`, `Toggle a breakpoint` and `Watch a value` go in the toolbar of a tab and the
  menu `Run` is decided with it.
- **Semantics**:
  - in deterministic mode, a pause stops the simulated clock: nothing changes, everything can be replayed;
  - in real time, a pause stops the diagram, not the world: the instruments stay in their state, a power supply stays
    on, and a banner says so; a wait resumes with the time it has left;
  - an Abort is allowed during a pause.
- The breakpoints and the probes live in the view state of the user, like the view of a tab (spec 11, ide.md 3): never in
  the `.lcf` nor in the settings (commands.md 9.1), as in VS Code. Do not call this state "workspace": the window
  has workspaces of another kind until they leave it (ide.md 6).
- They follow a node that is renamed, by a command or in the text, as its `layout` line does (spec 11).

**Out.** Editing during a pause (no hot reload), remote debug (horizon 2).

**Needs.** From the runtime: the thread of
the diagram already hands back control between two nodes (`Observer`): the pause fits there.

**Risks.** Low on the code side (the IR and the trace are made for it); the semantics of real time is the real question.

## 3. Beyond M5

No design of M6 and later, nor of the plugins: only what must be decided before them, and in which theme.

| What comes (target, host or capability) | What would block it | Where it is decided | Decisions |
|---|---|---|---|
| Standalone `.exe` with its front panel (M6) | A front panel drawn in the code of the IDE | M3: the rendering of the front panel in a separate crate, shared by the IDE and the executable | D-13, D-15 |
| Library: C ABI DLL, .NET facade (M6) | Types with no translation to C; an exported generic function | M2: an exported function has concrete types (units, enums, `error`, arrays have a C shape); a generic is exported by its instances; `map`, `ref`, `queue` do not cross the boundary | D-15 |
| LabCraft in **any Craft app** (SolidCraft, ArtCraft, VectorCraft, PhotoCraft, GridCraft…): a program as a WASM plugin of the app, the editor embedded in one of its panels, nodes generated from its command registry (horizon 2) | A runtime that imposes threads and a real clock; hard-wired I/O; an editor tied to the window of the IDE; a single plugin ABI assumed | M4: the transports behind `NativeLibrary`, a host can provide its own; the runtime stays free of imposed threads and clock (as a microcontroller needs, row below); WASM build held. M1: `editor` depends neither on `ide` nor on `engine`, a host takes `editor` and `engine` without the window. Each app has its ABI (VectorCraft and PhotoCraft: ABI v1 under wasmi; SolidCraft: WIT, in design): one adapter per app, no imposed ABI | D-16, D-22, D-27 |
| **LabCraft plugins** (M9): nodes, transports, widgets, value views provided by a WASM component, and a LabCraft program itself compiled as a component | A plugin that acts outside the commands; permissions invented apart; hard-coded extension points | M1: everything is a command, with its `effects` (commands.md 1); the policies of the attached agent (ide.md 8) are the model for the permissions of a plugin (`files`, `run`, real hardware of M4). M3: the widget kinds in a registry (row below). M4: the transports behind `NativeLibrary`. The same component model (WIT) as the Craft apps, so that a component serves both sides when the ABIs allow | D-16, D-27 |
| Runtime on a microcontroller, Cortex-M (after v1, D-24) | A scheduler or an interpreter that assumes threads, a real clock or loading from the text | M4 (blocking real-time I/O): threads of D-12 behind a trait, values and primitives separable from loading | D-12, D-24 |
| Binding to an installed VISA, C calls (M8) | — | A separate library, later in M4, its `unsafe` an exception that the repository would name (not decided); the rest of the `extern` in M8 (spec 4.1) | D-14, D-17 |
| New widgets by plugin (M9), made by a user of LabCraft | Element kinds hard-coded in a `match`; a kind that only Rust code can describe; widgets that draw straight with egui, which does not cross a WASM boundary; a front panel or a run that needs the widget | M3: kinds in a registry, qualified names `lib.kind` reserved for libraries and plugins; a kind declared as data, that `check`, the CLI and MCP read without running the widget; every widget, built-in ones included, drawn through the display list a plugin will have; a widget missing or failing drawn as a generic one, and the run goes on. What a kind declares, what the display list holds and how a missing widget is said: the specification of M3 | D-16 |
| Web HMI served by an executable (M10 or later), remote panel and debug (horizon 2) | A runtime → interface channel in shared memory, specific to the process of the IDE | M3: the channel carries serializable messages (like the trace), bounded in rate, that another process or a page can receive; M5: the debug already goes through commands, so through the control channel | D-13, D-18 |
| `timed loop`, `cyclic task` (horizon 2) | — | Out of M2 (spec 6.4) | D-24, D-26 |
| Tags shared between programs (horizon 2) | — | M2: `ref<T>` in a program; between programs, the tag engine (D-04, staging) | D-04 |

For all of them: the runtime depends neither on the IDE nor on egui (layers of `xtask layers`), which is true today.

The big features to come are visible in the IDE, at the place where they will be and marked Planned, each linking to its
theme in the roadmap or its issue (ide.md 6).
