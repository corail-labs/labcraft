<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/logo-dark.svg">
    <img src="docs/images/logo-light.svg" width="321" height="72" alt="LabCraft">
  </picture>
</h1>

<p align="center">
  <strong>A graphical dataflow programming language and IDE, built in pure Rust.</strong><br />
  Designed from the start to be written, run and fixed by people and AI agents alike. Open and cross-platform.
</p>

<p align="center">
  <a href="docs/language-spec-v0.md">Specification</a> ·
  <a href="docs/visual-notation.md">Visual notation</a> ·
  <a href="examples/">Examples</a> ·
  <a href="#try-it">Try it</a> ·
  <a href="CONTRIBUTING.md">Contributing</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/ide-dark.png">
    <img width="900" alt="The IDE of LabCraft 0.7.0 with soak_bench, the soak test of examples/soak_bench as three loops, after a run on the simulated supply. In front, the operator window: the supply, the voltage, the current limit, the period, a Stop button, the log file, a chart of the current rising from 0.40 to 0.56 A, the current and a lit Over limit LED. Behind, the diagram: the loop of the acquisition reads its set point from a notifier, drawn as a dashed wire, and the queue of the measures crosses it as a double wire; the values of the run are on the wires" src="docs/images/ide-light.png">
  </picture>
</p>

**Status (2026-12-23): release 0.8.0, drawing with the mouse, is out (tag `v0.8.0`, with an installer for Windows
and archives on the [releases page](https://github.com/corail-labs/labcraft/releases)): you draw a whole program with
the mouse in the IDE (`labcraft`) or in the browser (`labcraft-web`), without opening its text, and its front panel
beside it, with buttons, values, graphs and Stop;
an operator runs the test from that panel alone, in the operator window. The acquisition, the panel and the log of a
test can each run in a loop of their own, joined by queues and notifiers, and a run in real time replays on the
simulator. An AI agent attached to the window edits the
same program and its panel in one history, and reads and sets the panel during a run. The program runs against
simulated instruments or real devices over TCP and serial ports, the same program either way; an agent reaches real
hardware only after you have said yes. `labcraft-cli` reads, checks, writes and runs programs (`fmt`, `check`, `run`,
`exec`), and an agent drives it over MCP (`labcraft-cli mcp`).**
The language and its text format are described (spec v0), with example programs. M0, the first milestone in Rust,
was tagged `v0.3.0-m0`, 0.4.0, the editor, `v0.4.0`, 0.5.0, the first real bench, `v0.5.0`, 0.6.0, the bench has
its panel, `v0.6.0`, 0.7.0, several loops, `v0.7.0`, and 0.8.0, drawing with the mouse, `v0.8.0`. The themes and the releases are described in [docs/roadmap.md](docs/roadmap.md): the next release,
0.9.0, is about the structure of the IDE.

## One program, two views

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/read_voltage-dark.svg">
    <img width="720" alt="Diagram of read_voltage: visa.open, scpi.query_f64 and visa.close in a row on a red error wire, the VISA session as a blue wire, the raw reading converted to volts" src="docs/images/read_voltage-light.svg">
  </picture>
</p>

The error wire (red) orders the actions and carries the error: if the measurement fails, the
nodes after it pass the error on without acting, except `visa.close`, which still closes the session
(blue). Values carry their physical unit (`[V]`).

The diagram is drawn from a text file, which is the format itself,
[examples/read_voltage.lcf](examples/read_voltage.lcf):

```text
labcraft 1

use core
use scpi
use visa

/// Reads the DC voltage of a multimeter.
fn read_voltage(resource: string, err: error = none) -> (voltage: f64[V], err: error) {
    dmm, e1 = visa.open(resource, timeout: 2 s, err: err)
    dmm2, raw, e2 = scpi.query_f64(dmm, "MEAS:VOLT:DC?", err: e1)
    #close: e3 = visa.close(dmm2, err: e2)
    voltage = core.with_unit(raw, [V])
    err = e3
}
```

The diagram is drawn from this file by `labcraft-cli diagram --svg`, following the
[visual notation](docs/visual-notation.md); the editor draws it the same way, and you edit either one.

## An AI agent at work

An agent (Claude Code) on `labcraft-cli mcp` writes a new function from a request: it reads the
guide and the functions it can call, writes `check_power`, which `check` accepts, and runs it against a simulated
power supply. The desktop viewer, open on the folder beside it, draws each file as it is written, and the values of
the run appear on the wires. Then a change of the function, redrawn and run again (46 seconds):

https://github.com/user-attachments/assets/38106f7d-c1aa-41ad-a4d6-761a483cec2e

In five sessions of five, an agent wrote, checked, ran and fixed a test program on its own
([acceptance-m0.md](docs/acceptance-m0.md), scenario 1). Since 0.4.0, an agent attached to the open window edits
the same program as you, in one history, under the policy you choose: Ctrl+Z undoes its steps as well as yours.

## Try it

**From a release.** Each [release](https://github.com/corail-labs/labcraft/releases) has an archive for Windows,
Linux and macOS with `labcraft-cli`, the IDE `labcraft`, the examples and the simulated instruments of `visa` in
`sim/`. On Windows, the MSI installs them, and a double click on a `.lcf` file opens it in LabCraft. In a terminal,
in the folder of the archive (on Windows, in PowerShell; after the MSI, in any folder, without `./`):

```sh
./labcraft-cli check examples
./labcraft-cli run --sim sim/dmm-230V.toml --arg resource=SIM::DMM0 examples check_voltage
./labcraft examples
```

The run writes its trace in `examples/.labcraft/runs/`, and the window shows its values on the wires of
`check_voltage`: open it, change it in the diagram and run it again. The binaries are not signed yet: the note of
each release says how to open them on Windows and macOS. The release also has the web page, the same window in the
browser, `labcraft-web-<version>.zip`, a folder to serve with any static server.

**From the sources.** The Rust command line checks the examples, that they are in canonical form, and runs one
against a simulated multimeter (Rust 1.95 or later):

```sh
cargo run -p labcraft-cli -- check examples
cargo run -p labcraft-cli -- fmt --check examples
cargo run -p labcraft-cli -- run --sim libs/visa/sim/dmm-230V.toml --arg resource=SIM::DMM0 examples check_voltage
cargo run --release -p labcraft -- examples
```

`check` reports errors with their line and node; `run` executes a function against a simulated
instrument and prints its outputs (here `Verdict.Pass`, 230.071217 V). The reports and diagnostic codes are
described in [docs/cli.md](docs/cli.md), the IDE in its section 8.

To let an AI agent write, check and run programs on its own, give it the MCP server of the command line on a
folder of its own, here in Claude Code, with the `labcraft-cli` of a release or one built from the sources
(`cargo build --release -p labcraft-cli`, in `target/release/`):

```sh
claude mcp add labcraft -- <path>/labcraft-cli mcp --project <folder>
```

Open the same folder in `labcraft` first: the server attaches to the window, and the agent edits the program you see,
in one history with yours. *Help > Connect an AI agent* (or `labcraft-cli mcp setup`) writes this configuration for
the MCP clients it finds.

The server is described in [docs/mcp.md](docs/mcp.md), and the skills an agent can install with it in
[skills/README.md](skills/README.md).

## Documents

**The language**

| Document | Content |
|---|---|
| [docs/language-spec-v0.md](docs/language-spec-v0.md) | Language and file format, v0 (first draft): types and units, dataflow, errors, structures, grammar, open questions |
| [docs/visual-notation.md](docs/visual-notation.md) | How a diagram is drawn: nodes, terminals, wire families, structures (first draft) |
| [docs/cli.md](docs/cli.md) | The command line: `fmt` and `check`, their reports and diagnostic codes (implemented for M0a), `run` and `mcp` (implemented for M0b), `diagram` and the viewer (M0v), the IDE, `exec` and `mcp setup` (0.4.0), real endpoints and `--allow-hardware` (0.5.0), the codes of the panel, `LC5020` to `LC5024` (0.6.0), those of several loops and `--replay` (0.7.0), the open wire, `LC5025` (0.8.0) |
| [docs/commands.md](docs/commands.md) | The commands of LabCraft: how they are named, called and described, the catalog of M0b, the editing commands (0.4.0), values in JSON, the report and the trace of a run (implemented for M0b; real endpoints in the report for 0.5.0), the panel: `run.panel`, `run.set_element` and `panel.*` (0.6.0), several loops: `node.set_types`, `structure.add_until` and `replay` (0.7.0), drawing with the mouse: `wire.leave`, `node.resize`, `node.set_unit`, `structure.inline_carry`, `structure.set_carry_type` and `type.*` (0.8.0) |
| [docs/ide.md](docs/ide.md) | The window of the IDE of M1: panels, tabs and views, command palette, planned workspaces, the agent attached, detached windows (implemented for 0.4.0), the view `Panel` and the operator window (0.6.0), the view `Type` (0.8.0) |
| [docs/mcp.md](docs/mcp.md) | The MCP server: tools, results and errors, what the agent is told, bounds, what it may reach (implemented for M0b, attached to the window for 0.4.0, real hardware for 0.5.0, `run_panel` for 0.6.0) |
| [docs/io.md](docs/io.md) | Real I/O of M4 (release 0.5.0): endpoints, what a run reaches with and without `--sim`, the consent of the human, files, simulated raw devices (implemented for 0.5.0) |
| [skills/](skills/README.md) | Skills for agents: writing, debugging and testing a program, which the MCP server serves through `guide_read` |
| [libs/visa/README.md](libs/visa/README.md) | The `visa` library: its functions, its sessions, and what it guarantees on them (atomic calls, one command at a time, release after an abort); written in LabCraft over `net` and `serial` for 0.5.0, real instruments over TCP and serial |
| [libs/visa/simulation.md](libs/visa/simulation.md) | Simulated instruments of `visa`: the format of simulation files, how an instrument answers, the files shipped in `libs/visa/sim/` (implemented for M0b, extended for 0.5.0) |
| [libs/net](libs/net/README.md), [libs/serial](libs/serial/README.md), [libs/file](libs/file/README.md), [libs/console](libs/console/README.md) | TCP and UDP, serial ports, files and the console: the libraries of real I/O, with their simulated devices (implemented for 0.5.0) |
| [examples/](examples/) | Example programs (`.lcf` functions, `.lct` types), from a multimeter check to a test station state machine, `modbus_tcp`, a protocol written in LabCraft on `net` and `bytes`, `first_bench`, the bench of 0.5.0, `soak`, a soak test run from its front panel (0.6.0), and `soak_bench`, the same test as three loops (0.7.0) |
| [docs/glossary.md](docs/glossary.md) | Terms used across the documents |

**The project**

| Document | Content |
|---|---|
| [docs/vision.md](docs/vision.md) | Why LabCraft, for whom, principles, differentiators, non-goals |
| [docs/roadmap.md](docs/roadmap.md) | Where the project stands, its themes from a first vertical slice in Rust (M0), its releases, planned code layout |
| [docs/outline.md](docs/outline.md) | Outline of the themes after M1 (M4, M3, M2, M5), what M1 must not block, and what must be decided before the themes beyond M5; not a specification |
| [docs/acceptance-m0.md](docs/acceptance-m0.md) | The scenarios that say when each part of M0 is done (M0a, M0b, M0v), and what they need written first |
| [docs/acceptance-m1.md](docs/acceptance-m1.md) | The scenarios that M1, the diagram editor, passes for 0.4.0 |
| [docs/acceptance-0.5.0.md](docs/acceptance-0.5.0.md) | The scenarios that release 0.5.0, the first real bench, passes, and what they gave on a real bench |
| [docs/acceptance-0.6.0.md](docs/acceptance-0.6.0.md) | The scenarios that release 0.6.0, the bench has its panel, passes, and what they gave on a real bench |
| [docs/acceptance-0.7.0.md](docs/acceptance-0.7.0.md) | The scenarios that release 0.7.0, several loops, passes, and what they gave on a real bench |
| [docs/acceptance-0.8.0.md](docs/acceptance-0.8.0.md) | The scenarios that release 0.8.0, drawing with the mouse, passes, and what got in the way |
| [docs/architecture.md](docs/architecture.md) | How the Rust code is arranged, and the order of work: M0a, M0b, M0v, M1, the panel of 0.6.0, the loops of 0.7.0 and drawing with the mouse of 0.8.0 (implemented) |
| [docs/ir.md](docs/ir.md) | The dataflow IR that a checked program is lowered to and the runtime runs: regions, one node per line, origins, invariants (implemented for M0b) |
| [docs/decisions.md](docs/decisions.md) | The project decisions: options, recommendation, status |
| [docs/alternatives.md](docs/alternatives.md) | Existing products and what they teach us |
| [docs/inspirations.md](docs/inspirations.md) | Ideas to borrow (languages, compilers, tools, UX) |
| [docs/craft-ecosystem.md](docs/craft-ecosystem.md) | The Craft apps (storytold, SolidCraft) and what LabCraft takes from them |

**Tools and material**

| Folder | Content |
|---|---|
| [tools/visa-expected](tools/visa-expected/) | The expected values of the tests of `labcraft-visa`, worked out from `libs/visa/simulation.md` alone; run by hand (Python, standard library only) |
| [design/](design/) | The board of the visual notation, drawn by hand, the component library of the notation and the sheets of the editing states ([FigCraft](https://github.com/storytold/figcraft) files) |
| [docs/rfc/](docs/rfc/) | Small programs discussed in the RFCs |

## Contributing

The language is not frozen: feedback from users of LabVIEW and other test and measurement tools is
what matters most right now. See [CONTRIBUTING.md](CONTRIBUTING.md).

You don't need to know Rust to fix an issue: [CONTRIBUTING.md](CONTRIBUTING.md#contribute-with-a-coding-agent) has
a prompt to paste into any coding agent, which takes you from an open issue to a pull request.

## License

Your choice of [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE). LabCraft is an independent
project, not affiliated with NI; see [NOTICE](NOTICE).

LabCraft is a clean-room design: it is built from public documentation, general knowledge and the feedback of its
users, never from another product's files, code or tools, and the CI refuses a file of such a product
(`cargo xtask clean-room`).
