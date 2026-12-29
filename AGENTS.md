# LabCraft — instructions for coding agents

LabCraft is an AI-native graphical dataflow language and IDE, aiming to do at least what LabVIEW
does, in pure Rust, open and cross-platform. It follows the conventions of the Craft apps
(storytold, SolidCraft); see `docs/craft-ecosystem.md`.

This file is for any coding agent that works on this repository (Codex, Claude Code, Cursor, Copilot, Gemini or
another), for a contributor or for a maintainer. The guide for people is [CONTRIBUTING.md](CONTRIBUTING.md).

`docs/roadmap.md` says where the project stands and what comes next.

## Documents

`README.md` lists the documents. The ones you will need most:

- `docs/decisions.md`: decisions D-01 to D-28. **All are retained**: a pull request never changes one. To question
  one, open an issue.
- `docs/language-spec-v0.md`: language and file format spec, grammar in section 14, open questions in section 15.
- `docs/architecture.md`: how the code is arranged, and the contract a change of code meets.
- `docs/roadmap.md`: where the project stands, themes, releases, layers and repository layout.

Read the sections your task needs, not whole documents: most are large. For a task, start here and skip the rest:

| Task | Read |
|---|---|
| The syntax or the canonical form | spec 5.2, 14 and the section of the construct; architecture 3 and 4 |
| A rule or a diagnostic of `check` | spec: the section of the rule; `docs/cli.md` 4 and 5; architecture 5, and 14.3 for loops and waits |
| Running a program | spec 7 and 8; `docs/cli.md` 6; architecture 10.3 to 10.7, and 14.2 for queues, notifiers and `events` |
| A library with native functions, real I/O | `docs/io.md`; the README of the library in `libs/`; architecture 10.6 |
| An editing command | `docs/commands.md` 6.7, 9.1 to 9.3, and the part of 9 on its subject; architecture 12.3 and 12.5 |
| The drawing of a diagram | `docs/visual-notation.md` 2.1 to 2.3, 3 to 6 and 8; architecture 11.3 and 12.4 |
| A gesture or a key on the canvas | `docs/diagram-editing.md` (2.4 to 2.7); architecture 11.4, 12.6 and 15 |
| The window, its panels and its views | `docs/ide.md`: the section of the area; architecture 12.7 |
| The front panel | spec 10, 10.1 and 11.5; `docs/ide.md` 3 and 9; `docs/commands.md` 9.9; architecture 13 |
| The MCP server | `docs/mcp.md`; architecture 10.9 and 12.8 |
| The CI, `xtask`, a release | architecture 7 and 8 |

A page of `docs/` says what is true today, by subject; git and `docs/releases/` keep the history. Documents are in
English (D-21).

## Non-negotiables (D-23)

- **No use of LabVIEW to design LabCraft.** The NI licence (January 2025, section B) forbids
  reverse engineering and any attempt to discover non-literal aspects (structure, file formats,
  ideas, algorithms), publishing performance data, and using LabVIEW scripting to build a
  graphical editor. So: never run, script, inspect or screenshot LabVIEW for this project; never
  open, read, search for or list LabVIEW files: `.vi`, `.ctl`, `.lvproj`, `.lvlib`, `.vit`, `.ctt`, `.llb`,
  `.lvclass`; never publish LabVIEW benchmarks. Design from public documentation, general domain knowledge and user
  feedback.
- **The CI holds it too:** `cargo xtask clean-room`, in `cargo xtask lint`, fails when the repository tracks a file with
  one of these extensions, in any case, and the job `lint` runs on every pull request. `.ignore` keeps them out of a
  search with ripgrep; a tool that does not read `.ignore` will still find them, so never search for them.
- **Real projects**: never record details of real or client projects anywhere in this repository;
  examples stay generic.
- **No GPL/LGPL/AGPL code**: never copy it, and don't read that of a project that does what LabCraft does or will do (for
  example OpenPLC, Beremiz, Snap7). One exception: the code of a system that LabCraft talks to and does not replace (a
  desktop such as GNOME, a service of the system) may be read to learn how it behaves, when its documentation does not say
  it. Say in the issue or the pull request what you read, and write from the behaviour, not from that code.
  `cargo xtask licences` refuses such a dependency; code you read or copy, no check can see: the template of a pull
  request asks you to say so.
- No NI icons, help text, screenshots or examples; NI names only to describe compatibility.

## A change, from the issue to the pull request

1. **Start from an open issue.** A pull request without a linked issue, or that does what the issue puts out of
   scope, is closed without review; a fix of a few lines of prose (a typo, a broken link) is the only exception.
   A maintainer's pull request is exempt, and links its issue when there is one. Claim the issue first, as [CONTRIBUTING.md](CONTRIBUTING.md) says, and check that nobody else holds it.
2. **Read the issue against the documents.** An issue can be wrong. When it contradicts the spec or another
   document, say so in a comment on the issue and wait: don't follow it to the letter.
3. **Do what the issue asks, and no more.** Ask the person you work for before you change a behaviour that the issue
   does not name, or a rule of the language, the file format or a command.
4. **Prove it.** Run `cargo xtask ci` (`cargo xtask setup` installs what it needs, except Node.js), and give in the pull
   request the commands you ran and their output, or a picture for a change that shows: the template asks for each. When `ci`
   does not fit your machine (too little memory or time), run at least `cargo xtask lint`, which builds the whole
   workspace with clippy, and the tests of the crates you changed, all in one command: `cargo test -p CRATE_A -p CRATE_B`.
   One command for each crate would compile many of the same dependencies again. Say in the pull request what you did
   not run. A branch that changes only prose may run `cargo xtask ci --changed`: it asks
   `.github/scripts/code-changed.sh`, and when the branch changes only prose it runs the lint of the documents alone
   and says what it skipped.
5. **Commit or push only when the person you work for asks.** Never push to `main`, which is protected: one branch
   per topic, then a pull request that fills the template (`.github/pull_request_template.md`): with `gh pr create`,
   give `--body-file` a copy of it, its headings kept, `What a user sees` filled in (one sentence, or `Nothing.`) and
   every box answered: a box you cannot tick stays empty, with the reason beside it. A body written without the template misses the lines on D-23 and the licences, and the pull
   request waits for them. The `checks` workflow must be green.
6. **A maintainer merges**, by squash, with `gh pr merge --squash --match-head-commit HEAD_SHA` on the head whose
   checks are green; never with `--admin`, never through `gh api`. GitHub requires only the job `checks`, but a red
   `fuzz`, a red job `windows` or `windows-stack`, a red `release` (which runs on a pull request that changes it, `packaging/` or a note of
   `docs/releases/`) or a red `pr-body` (the description lacks a box of the checklist of the template, leaves the
   box of D-23 or of the licences unticked, or leaves `What a user sees` empty; it runs again when the description is
   edited) stops the merge unless a maintainer decides otherwise for that pull request.

The subject line is short, in English: it becomes the commit on `main`. A `Co-Authored-By:` trailer for an agent is
accepted, not required: no rule of this repository requires it, as house rule 15 of the Craft repos asks, but unlike
that rule it does not forbid it. Contributions are licensed MIT OR Apache-2.0, inbound = outbound, no DCO or CLA
(D-19).

## When you change the spec or the examples

- **A page says what is true today.** Change the section of the subject: a release adds no section with its name. No date,
  no "decision of the owner", no "implemented for 0.x.0"; what is planned is said as planned, and `(proposed)` marks only
  what is still open. `cargo xtask docs`, in `cargo xtask lint`, refuses a date, "Last updated" and "decision of the
  owner" in `docs/*.md`, but in `decisions.md` and `acceptance-*.md`; a date that is data goes in a `code` span.
- `cargo xtask ci` (or `cargo xtask test`) checks them, in Rust: every complete code block of the spec and of
  the `.md` files of `skills/` must read and be in canonical form (spec 5.2: order of lines and layout of the
  text), `crates/format/tests/doc_blocks.rs`; `examples/`, `docs/rfc/`, `docs/help/` and each library of `libs/` must check
  (`apps/labcraft-cli/tests/check.rs` finds a new library by itself) and be in canonical form
  (`apps/labcraft-cli/tests/fmt.rs`, `crates/format/tests/round_trip.rs`); the
  corpora must be sound (`apps/labcraft-cli/tests/corpora.rs`). Code blocks containing `…` are illustrative
  fragments and are skipped. A grammar the spec gives before the parser reads it goes in
  `AHEAD_OF_THE_PARSER` of `doc_blocks.rs` and of `round_trip.rs`; the first fails when such a block starts to read:
  remove the entry from both.
  The grammar exists once: spec section 14 (EBNF).
- An expected value in a test or a corpus never comes from the output of the program under test: work
  it out by hand or with another tool, and say how. For a case of `tests/acceptance/`, its `expected.json` is
  worked out from the documents alone, by a person or a separate agent session that never sees the code, the output
  of the program or your values. When the program disagrees with it, don't edit its `expected.json`: the program or
  the documents are wrong, and a question of the documents goes to a maintainer, on the issue.
- The corpus of runs of `tests/acceptance/runs/` and the Rust `labcraft-cli run` are the reference for running a
  program; the corpora of `tests/acceptance/` and the Rust `labcraft-cli check` are the reference for `check`, and
  the spec decides where they differ.
- The figures of `docs/images/` are drawn by `labcraft-cli diagram --svg --theme light --out DIR FOLDER FUNCTION`
  (and `--theme dark`), which writes `DIR/FUNCTION.svg`, saved as `FUNCTION-light.svg` and `FUNCTION-dark.svg`;
  rerender them when a file changes.
- `.lcf` and `.lct` files use LF line endings (`.gitattributes`).

## Rust code

`cargo xtask ci` must pass: formatting, layers, licences, the `libs/` boundary, the diagnostic codes
against `docs/cli.md`, the commands against `docs/commands.md`, marks of history in `docs/`, LabVIEW files, clippy,
tests, WASM.
It needs the `wasm32-unknown-unknown` target and `wasm-bindgen-test-runner`: `cargo xtask setup` installs what is
missing, except Node.js, and says each command before it runs it. On Windows, a folder of the path of the repository
whose name starts with `x` or `u` breaks the WASM tests; `setup` says so.
The web viewer is built by `cargo xtask web` (Trunk 0.21.14) and tried by `cargo xtask web-smoke` (Chrome or Chromium),
which the job `web` of `checks` runs; neither is part of `ci`.

`fuzz/` is outside the workspace, with its own `Cargo.lock`, and the workflow `fuzz` runs it on a pinned
nightly, under Linux: `fuzz/README.md` says how to run it, and what to do when it finds something.

The Craft rules apply (see `docs/craft-ecosystem.md`): never crash (no `unwrap`, `expect`, `panic!` or
`unsafe` in production code), everything is a command, layered crates, never break the WASM build,
every asset attributed. `docs/architecture.md` says how the code is arranged.

Three mistakes that reviews keep finding:

- A new item never goes between a doc comment, or the attributes under it, and the item it documents.
- What a lower crate already computes (the text of a value, a diagnostic, a rule) is asked of it, not computed again
  higher up: two places drift apart.
- The window never waits for its session: it sends a command and takes the reply on a later frame, when it comes
  (`docs/architecture.md`, 12.7).

## Working economically

- Be concise. Prefer one good document change over many small exchanges.
