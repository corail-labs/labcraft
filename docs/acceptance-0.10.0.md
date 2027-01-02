# 0.10.0 acceptance scenarios: libraries

*Status: written before the code; none is verified yet.*

Release 0.10.0, libraries ([roadmap](roadmap.md), "Releases"), is a slice of the themes M2 and Libraries: a user makes
a library, keeps some of its functions private, and uses it in another project. These scenarios say when that is true.
Each gives what is expected, its setup when it needs one, and how it is verified. The contract is in the
[spec](language-spec-v0.md) (4, 4.2 to 4.4), [cli.md](cli.md) (3 and 5), [commands.md](commands.md) (9.12) and
[ide.md](ide.md) (3 and 4), where it is marked *(planned)* until it is built.

Values marked *proposed* are starting points, to adjust when the scenarios are automated.

## Common conditions

- **The conditions of the releases before hold** ([M0](acceptance-m0.md), [M1](acceptance-m1.md),
  [0.6.0](acceptance-0.6.0.md), [0.7.0](acceptance-0.7.0.md), [0.8.0](acceptance-0.8.0.md),
  [0.9.0](acceptance-0.9.0.md)): never a crash, every edit a command of `engine`, the file is the truth, each gesture
  one step of undo, byte for byte.
- **The two projects.** `bench_a` holds `check_charger`, `quick_look`, `read_volts`, `to_volts` and `within` at its
  root; `read_volts` calls `to_volts`, `check_charger` calls `read_volts` and `within`, `quick_look` calls `to_volts`.
  `bench_b`, beside it, holds `check_supply`. Both run on the simulator.
- **A program that a release before ran without a warning still runs**, but in the cases of scenario 9, point 4.
- **Automated** in the tests of the workspace, except what a person plays: scenario 1, and the look.

## Scenario 1: a library, from one project to another

This is the exit criterion of the release.

**Setup.** `bench_a` and `bench_b` as above, a release build, no text editor. The person knows how to draw a function,
and has never made a library in LabCraft.

**Expected.** Without the view `Text` and without help:

1. they make the library `meas` in `bench_a`, move `read_volts`, `to_volts` and `within` into it, and `check_charger`
   still runs;
2. they give it a description, and make `to_volts` private;
3. in `bench_b`, they add `meas`, draw `check_supply` with `read_volts` and `within`, and run it: it gives PASS;
4. they correct `read_volts` in `bench_a`, and `bench_b` has the correction;
5. they copy `meas` into `bench_b`, and `bench_b`, moved alone to another folder, still runs.

What stopped them is written here, and each item is an issue.

**Verified** by hand, before the tag.

## Scenario 2: a library is made

**Expected.**

1. `New library…`, `meas`, Enter: the folder `meas` holds a `labcraft.toml` with its name and `version = "0.1.0"`, and
   nothing else; its page is open; `check` gives 0 errors and 0 warnings on the project.
2. A name that is taken, that is `visa`, or that no folder can have is said under the field as it is typed, and Enter
   writes nothing.
3. Ctrl+Z removes the folder.
4. Each field of the page changes its own key: the comments, the order and the other keys of the manifest are kept
   byte for byte.
5. `Name` changed to `volts`: the folder, the manifest, every `use` and every call in `bench_a` follow, in one step.
6. A manifest changed by another program shows on the page. One that does not read opens on `Text`, with why.

**Verified** in CI by tests of the engine and headless tests of the window; the look of the page by hand, light and
dark.

## Scenario 3: functions move to a library

**Expected.**

1. `Move to ▸ meas` on `within`: `check_charger` calls `meas.within`, with `use meas`; its layout has not moved; the
   project checks, and the run gives what it gave before.
2. On `read_volts` alone, nothing is written: the dialog names `to_volts` and offers `Move both`, which moves both in
   one step.
3. Moved back to the root, the files are what they were before the first move, byte for byte.
4. A move that would make two libraries use each other is refused, with what makes the cycle; so is that of
   `read_volts` alone out of `meas` while `to_volts`, which stays, is private.
5. A file whose value is named `meas` is refused before anything is written, with its name.

**Verified** in CI by tests of the engine and of the window; the expected texts are written by hand.

## Scenario 4: private

**Setup.** `meas` holds the three functions, and `to_volts` is in its list `private`.

**Expected.**

1. `read_volts` calls `to_volts`: no diagnostic.
2. `quick_look`, at the root, gets `LC2027` on its call, and its run is refused; `check_charger` runs. The same from a
   sub-library `meas.raw`, for a reference passed as a value, and for a private type written in a signature.
3. `Make to_volts public in meas` clears it, one step.
4. A public function that takes or gives a private type has `LC2028`; a name of the list that is nothing has `LC0111`.
5. `to_volts` renamed or deleted, the list follows, in the same step.
6. `Palette` and quick insertion do not give `to_volts` for a function outside `meas`, and give it for one of `meas`.
   `functions.list` gives it with `"private": true` in `bench_a`, and leaves it out in a project that links `meas`.

**Verified** in CI: 1, 2 and 4 by cases of `tests/acceptance/type-errors/`, and the run refused by one of `runs/`,
each `expected.json` worked out from the documents alone; the others by tests of the engine and of the window.

## Scenario 5: a library knows its own name

**Setup.** `meas` has a sub-library `raw`, and `read_volts` writes `use meas.raw`.

**Expected.** `labcraft-cli check` gives 0 errors:

1. on `meas` alone, also when its folder is named `meas-main`;
2. on `bench_a`, which holds it, also when it is in `libs/meas`;
3. on `bench_b`, which adds it.

And `use raw` in its place gives `LC2004` in the three, with the fix `meas.raw`.

**Verified** in CI by tests of `labcraft-cli check`.

## Scenario 6: a library of another folder

**Expected.**

1. `Add library…` in `bench_b`, on `bench_a/meas`: the dialog shows its version, its description and its two public
   functions, and proposes the link. `Add meas` writes `meas = { path = "../bench_a/meas" }` and nothing else, with
   `/` on Windows too.
2. `check_supply` calls `meas.read_volts`, checks and runs. `labcraft-cli check bench_b` gives the same, with no
   option.
3. No command of `bench_b` writes in `bench_a/meas`; its functions open read only.
4. `Edit the original in its window` opens `bench_a`, which a session opened before, on the page of `meas`. A
   correction made there is in `bench_b` at its next `check`, which the window makes by itself, and Ctrl+Z in
   `bench_b` does not undo it.
5. `within` renamed there: `check_supply` has an error that names `within`, `meas`, its version and its path.
6. Closed, `meas` changed, opened again: `bench_b` says once that `meas` changed. Opened again with no change, it says
   nothing.
7. The dialog says before the click, and writes nothing: a folder that holds no library; a second `meas`; a library
   named `visa`; one that calls a library `dsp` that nobody has. From another drive, only the copy can be chosen.
8. A library that uses a third one, `dsp`, by its own `dependencies`, works in `bench_b`; `use dsp` in `bench_b`
   itself is `LC2004`.
9. An agent that calls `library.add` gets `agent.not_allowed`.

**Verified** in CI by tests of the engine and headless tests of the window, on temporary folders; another drive by
hand, on Windows.

## Scenario 7: the copy

**Expected.**

1. `Copy into the project`: `meas` is a folder of `bench_b`, its entry is gone, and so is the manifest of `bench_b`
   when it held nothing else; `check_supply` is unchanged byte for byte, and the run gives the same. The same files
   result from a copy chosen in the dialog.
2. The copy can be edited; its page says where it comes from and which version it was; the original has not changed.
3. A copy takes along `dsp`, which `meas` uses from a third folder. When another linked library uses `dsp` too, it is
   refused, and the two can be copied in one step.
4. Ctrl+Z gives back the link, and removes the copy whole.

**Verified** in CI by tests of the engine.

## Scenario 8: the library is not there

**Setup.** `bench_b` linked to `meas`, moved alone to another folder.

**Expected.**

1. One error, `LC0109`, on the line of the manifest, with the path written and where it leads. `check_supply` has none
   of its own, and its run is refused; a function of `bench_b` that does not use `meas` runs.
2. `Choose its folder…` writes the new path, and every diagram is as before. A folder that holds another library is
   refused.
3. In the web viewer, the message says that the page cannot read outside the project, and what to do.

**Verified** in CI by a case of `tests/acceptance/type-errors/` and one of `runs/`, tests of the engine and
`web-smoke`.

## Scenario 9: manifests of before and of after

**Expected.**

1. The shipped libraries and every example give no diagnostic of a manifest.
2. An entry named `visa` in `dependencies` replaces the shipped library, with `LC0112`. `lisence = "MIT"` and
   `version = "1.2"` are warnings, `LC0110`; `license`, `authors`, `repository`, `labcraft`, `[build]` and `[tool.x]`
   give nothing.
3. `dsp = { git = "https://…" }` is `LC0108` and says that it needs a newer LabCraft. An absolute path, `\` and
   `//server` are `LC0108`.
4. What changes for a program of before, said in the notes of the release: a list `dependencies = ["visa"]` is a
   warning; an entry that is not a table, `visa = "0.1.0"`, was not read and is an error, `LC0108`; a folder opened
   alone whose manifest gives a `name` writes the whole name of its sub-libraries; and when that `name` is the one of
   a shipped library, `use visa` in the folder finds the folder itself, `LC2021`, and no longer the shipped library; a
   key `private`, which was not read, is applied: a call from outside of a name of its list is an error, `LC2027`, and
   so is a value that is not a list of names, `LC0105`.
5. The fuzzing of the manifest finds no crash.

**Verified** in CI by tests of `check`; the fuzzing before the tag.

## Not covered by these scenarios

A library downloaded from a git address or a registry, versions that are compared, a lock file; a program exported
with its libraries; bringing two copies together; generic functions; a tutorial inside a library. `csv` (#636) has its
own scenarios, in its issue.

## Summary

| Scenario | In CI | By hand, before the tag |
|---|---|---|
| 1 from one project to another | — | a person |
| 2 a library is made | engine, window | look |
| 3 functions move | engine, window | look |
| 4 private | corpus, engine, window | — |
| 5 its own name | `check` | — |
| 6 another folder | engine, window | another drive, Windows |
| 7 the copy | engine | — |
| 8 not there | corpus, engine, web | — |
| 9 before and after | `check` | fuzzing |
