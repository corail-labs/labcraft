# Acceptance corpora

Files for the [M0 acceptance scenarios](../../docs/acceptance-m0.md), and what the tool must report on
them, in the terms of [docs/cli.md](../../docs/cli.md). `tests/harness` runs them against the Rust crates,
natively and in WASM: the families Truncation and Nesting, through `read`, the stored cases, through `format`
and `check`, and the corpus of scenario 2. `apps/labcraft-cli/tests/fmt.rs` and `check.rs` run what needs
files through the program: the stored cases, the families Size and Library, and Truncation and Nesting again.
[`hostile-later.txt`](hostile-later.txt) lists the stored cases whose codes no crate gives yet: none today.
`apps/labcraft-cli/tests/corpora.rs` checks that the corpora themselves are sound: one case for each
code of `S2`, the spans, the codes defined in `docs/cli.md`, the bytes of the hostile files.

An `expected.json` is worked out from the documents, never taken from the output of the program: the agent
[`labcraft-oracle`](../../.claude/agents/labcraft-oracle.md) does it from the case folder alone ([AGENTS.md](../../AGENTS.md)).

## `type-errors/`: scenario 2

One folder per case, one error in each. The cases of `LC5020`, `LC5021` and `LC5022` are those of scenario 4 of
[acceptance-0.6.0.md](../../docs/acceptance-0.6.0.md), the kinds of the panel: `LC5021` is a warning, whose case has that
one diagnostic and the status `ok`. Those of `LC2010`, `LC5023` and `LC5024` are those of scenario 5, the element
parameters, several for `LC5023`, one for each way of getting it wrong. That of `queue-new-without-a-type` (`LC3019`) is of
scenario 5 of [acceptance-0.7.0.md](../../docs/acceptance-0.7.0.md), the queues; those of `LC4004` and `LC4107` are those of
scenario 6, a `for` that stops early: `LC4107` is a warning, with a case in a `for` and one in a `loop`. That of
`LC5025`, a wire left open, is of scenario 5 of [acceptance-0.8.0.md](../../docs/acceptance-0.8.0.md). That of `LC5026`,
a notch that nothing reads, and that of `LC5006`, an output placed that is a carry, are warnings. That of `LC0109`, a library that is not there, is of scenario 8 of
[acceptance-0.10.0.md](../../docs/acceptance-0.10.0.md); those of `LC2027`, `LC2028` and `LC0111`, what a library keeps
private, are of its scenario 4: `LC2028` and `LC0111` are warnings, and `LC2027` has a case for each place the name is
written from. From inside the folder, `labcraft-cli check --json .` must
give `expected.json`:

- `schema`, `status`, `summary.errors` and `summary.warnings` are compared; the other counts are not;
- each diagnostic is compared field by field, except the text of `message` and `fixes`;
- `fix_mentions` is not a field of the report: some fix of the diagnostic must mention that text, or each of a list of texts;
- `related` is compared by `file` and `span`.

Every program is in canonical form and has exactly one diagnostic, so a second one is a failure
("one error, one diagnostic"). Each code marked `S2` in `docs/cli.md` has one case. `apps/labcraft-cli/tests/check.rs`
runs them, through the program, and `tests/harness` with no command line, natively and in WASM.

[`agent/scenario-2.sh`](agent/scenario-2.sh) plays the agent half of scenario 2 on these cases, by hand: it needs Claude Code
and is not part of the `checks` workflow.

## `runs/`: the corpus of runs

The reference of `run` ([architecture](../../docs/architecture.md), section 10.11), scenarios 1, 3 and 4, and the queues,
notifiers and deadlocks of scenarios 5 and 7 of [acceptance-0.7.0.md](../../docs/acceptance-0.7.0.md). One folder
per case:

- `run.json` gives the parameters of `run.start` ([commands.md](../../docs/commands.md), section 6.4), as `run.start`
  takes them: its paths (`folder`, `sim`) from the root of the project, which is the repository (decision of the owner,
  2026-11-10): `examples` for the examples, `tests/acceptance/runs/<case>` for the programs of a case, and
  `<labcraft>/visa/sim/two-dmm.toml` for a simulation file shipped with `visa`;
- `expected.json` gives the parts of `labcraft-run/1` (commands.md, section 7) that the case asserts, and `how`, which
  says how its values were found. An object compares the keys it gives, an array every element in order, so an output
  given by its name alone is not compared; numbers compare as numbers. A number of a run in real time, which depends on
  the machine, is given as a range, `{"at_least": 1000, "below": 1500}`.
- `expected.json` may also give `run_panel`: the answer of `run.panel` (commands.md, section 6.4) once the run has ended,
  read with no parameter, which compares as a part of the report. WASM, whose run to its end keeps no run to read, skips
  it.

**A run in real time** (`"mode": "real_time"`, decision of the owner, 2026-11-11) asserts what does not depend on the
speed of the machine: the status, the outputs, the resources, the commands and answers of each instrument in order but
not their times, and `clock.real_ms` within a range. The lower bound is a fact (a wait waits at least its time); the upper
one is given three tries, and only it: everything else must hold on each run. WASM, which has no threads, skips these
cases; the scheduler in real time is tested without the real clock in `crates/runtime` and `tests/harness`.

The values of noisy quantities are exact: [`noise.py`](runs/noise.py), written from
[simulation.md](../../libs/visa/simulation.md), sections 3 and 4, alone, gives the answers of an instrument and the means
that `two_benches` makes (`python tests/acceptance/runs/noise.py 1 230 0.05 10`).

`tests/harness` gives every `run.json` to `run.start` unchanged, on a session of `engine` whose root is the repository
held in memory: natively through the command, with the real clock for a case in real time, in WASM, which has no
threads, through `engine::run_to_end`, the same judging, run and report. It reads back the trace that the run wrote to `.labcraft/runs/`, and checks that each line reads
and that its last says the status of the report. A case whose function writes with `file` (0.7.0, `examples/soak_bench/`)
is left out of it: `file` writes on the real file system, which the repository in memory is not, and WASM has none.
`apps/labcraft-cli/tests/run.rs` runs such a case natively instead, on a copy of its folder, through the command and
`run.start`, with the same checks of its report and its trace. Only Rust runs the corpus: the Python proof of concept, which also ran it, was retired after M0 (2026-11-15).

[`agent/scenario-1.sh`](agent/scenario-1.sh) plays scenario 1 itself, by hand: five Claude Code sessions, each in an
empty folder with the MCP server and the skills, then [`agent/scenario-1.py`](agent/scenario-1.py) checks what each left
with the CLI. It needs Claude Code and is not part of the `checks` workflow.

## `hostile/`: scenario 4

One folder per case; these files are stored byte for byte (`.gitattributes`). `expected.json` gives,
for `labcraft-cli check .` and for `labcraft-cli fmt .` on a copy of the folder, the exit code and the
exact set of codes reported. `changes` says whether `fmt` rewrites a file. Whatever the file, the
process ends normally: never a panic, an abort, a stack overflow or memory exhaustion.

These families are too large or cannot be stored, so the test harness generates them:

| Family | Cases | Expected |
|---|---|---|
| Truncation | Every prefix, byte by byte, of every file of `examples/` and `libs/` | Exit 0 or 1; `fmt` leaves a file it cannot parse unchanged |
| Size | A file of 100 MB, one just over the limit, a line of 10 MB | `LC0006` when over the limit; the line reads under `--max-file-size` 16 MiB |
| Size | A function of 300,000 nodes under the limit, written without indentation, a library of 100,000 files | Ends normally; `fmt` gives `LC6003`, since its canonical form is over the limit |
| Size | Files built to cost the most just under the limit, the stored cases, the family Nesting | Within the bounds of scenario 4, measured by `cargo xtask bounds` |
| Size | A library of 100,001 files | `LC0010` |
| Size | Short lines nested deep, whose canonical form is over the limit | `LC6003` |
| Nesting | 100,000 nested `match`, `loop` or `handle`, parentheses in a unit, nested array types | `LC0007` |
| Library | A path that does not exist, an unreadable file | `LC0001` |
| Library | A folder with nothing to check | `LC0002` |
| Library | A symbolic link loop, next to a clean file | `LC0009`, exit 0 |

The families Instruments and Arguments of scenario 4 are in the corpus of runs (`runs/`) since M0b, and MCP in the tests of
`crates/mcp` and `apps/labcraft-cli`; the family Traces, since M0v, in the tests of the harness
(`tests/harness/src/runs.rs`), on the traces of the corpus of runs.
