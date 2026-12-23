# 0.8.0 acceptance scenarios: drawing with the mouse

*Last updated: 2026-12-23. Status: the scenarios pass for 0.8.0 (tag `v0.8.0`): scenario 1 by hand on Windows, by the
owner, on 2026-12-22 and 2026-12-23; the look of scenarios 2, 4, 8 and 10 by the owner, on 2026-12-23; the others in CI
on every pull request. What got in the way is written under scenario 1.*

Release 0.8.0, drawing with the mouse ([roadmap](roadmap.md), "Releases"), is a slice of the theme M1: a user who draws
builds a real program without opening its text. These scenarios say when that is true. Each gives its setup, what is
expected, and how it is verified. The contract is in the visual notation ([2.7](visual-notation.md)), the spec (section
11 and grammar 14.6), [commands.md](commands.md) (9.11), [ide.md](ide.md) (3 and 4), [cli.md](cli.md) (`LC5025`) and
[architecture.md](architecture.md) (15).

Values marked *proposed* are starting points, to adjust when the scenarios are automated.

## Common conditions

- **The conditions of the releases before hold** ([M0](acceptance-m0.md), [M1](acceptance-m1.md),
  [0.6.0](acceptance-0.6.0.md), [0.7.0](acceptance-0.7.0.md)): never a crash, every edit a command of `engine`, the file
  is the truth, the text in canonical form after each gesture.
- **Undo.** Each gesture is one step: undo gives the file back byte for byte, and redo the same file again.
- **Nothing is typed that is syntax.** A name, a number, a text, a template or a unit is typed in a field; a word or a
  sign of the language is chosen in a list or given by a gesture, the unit of `core.with_unit` and a first `after:` among
  them. The fields of "Add carry…" and of "Add arm…" of a `match` and a `handle`
  are the exception, left for a later release.
- **Automated** in the tests of the workspace, except what a person plays: scenario 1 and the look of the drawings,
  done by hand before the tag.

## Scenario 1: `soak_bench` is built with the mouse

This is the exit criterion of the release.

**Setup.** An empty project in a release build on Windows, the panel and the file of simulation of
`examples/soak_bench/` at hand. The view `Text` is never opened.

**Expected.**

1. The function, its signature, its panel, its three loops, its `events`, its `handle`s and its constants are drawn
   with the gestures of the notation.
2. The result checks without an error, and its run on `supply.toml` gives the outputs and the log of scenario 1 of
   0.7.0.
3. What got in the way is written here, and each item is an issue.

**Verified** by hand, by the owner, before the tag.

**Result (2026-12-22 and 2026-12-23).** Passed, by the owner, on Windows: `soak_bench` built in an empty project with the
mouse, without the view `Text`; the fields of "Add carry…" and "Add arm…" took typed syntax, as the common conditions
allow. The function checks with 0 errors and 0 warnings, and `fmt --check` leaves it unchanged. Its run
`--sim supply.toml --set stop=true@12.1s` gives the status, the outputs, the resources, the commands the instrument
received, the queues, the panel and the diagnostics of the run case `soak-bench-stop-ends-the-three-loops` of
`tests/acceptance/runs`, and a log of 61 lines; its run on `supply_hang.toml`, without Stop, ends by itself at 7 s with
`io.timeout`, as the example does.

In the way, and corrected before the tag:

- "Remove carry", "Make it a collect" and "Make it a last" were missing from the menu of the terminal of a carry (#802),
  and a wire did not start from a carry (#804);
- Enter did not write the empty text in an input that holds nothing (#803);
- the `?` of a hole and the notch of an outer value did not take a wire (#805);
- a new wire took the bends of another, written for the wire beside it (#806);
- the input of a `handle` and an outer error read in an arm entered at the same point (#807);
- Ctrl+C, Ctrl+X, Ctrl+V and the rows of `Edit` did nothing on the diagram (#814);
- the first click on a terminal both selected it and started a wire (#815);
- a constant on an input of a structure, the unit of `core.unitless` from its menu, a rename in the `Inspector` and the
  name of a pasted constant (#817);
- "Add input" did not take the type of its default, and a text default needed its quotes (#827);
- the last arm of a `handle` was not named, and had no "With its value" (#828);
- the type of a carry could not be changed (#829);
- in tabs, the entry of an outer value stood in front of a value another arm binds (#830);
- an input of the function could not be made from the initial value of a carry (#831);
- the unit of `core.unitless` was not taken from the wire on its input (#833);
- the preview of a wire turned its corner where the drawn wire did not (#834);
- a moved node changed the routes of wires far from it (#826).

In the way, and left open: quick insertion offers nothing for a wire of a generic type, such as `queue<f64[A]>` (#879);
a wire that goes back a little to the left goes round a whole structure (#880); Arrange of one node can put it left of an
output it reads (#881); a long wire that crosses no node can keep a large detour (#840).

## Scenario 2: one list adds everything

**Expected.**

1. Space, a right-click on the empty canvas and a wire dropped there open the same list, at the pointer; at rest it
   shows the five structures, the recent functions, then the libraries folded, and ten rows at least in a window of
   1280 × 800 *(proposed)*, opening upward near the bottom.
2. `wri` puts `visa.write`, `file.write_text` and the others that match, each with its signature without types.
3. A wire of an error leaves `handle` alone among the structures, an array `for`, a boolean `match`, a notifier
   `events`.
4. The setting `editor.right_click` on `menu` opens a menu first.

**Verified** in CI by headless tests of the window; the look by hand.

## Scenario 3: a structure is drawn around nodes

**Setup.** `gained = core.mul(raw, 2.0)`, `value = core.add(gained, offset)`, `high = core.gt(value, 5.0)`, their nodes
placed.

**Expected.**

1. `match` chosen, then two corners around the first two nodes: `value = match ? { _ => { … yield value2 } }`, its
   `node … at` and `frame … size` in `layout`; the two nodes are where they were on the screen, `high` still reads
   `value`, and `check` gives only the `LC2101` of the hole.
2. A corner in the middle of a node takes it, the frame grown to hold it; corners too close above the nodes give a frame
   that goes up for its band and its tabs.
3. On the empty canvas, each of the five structures is placed empty: `LC2101` alone for four of them, and nothing for
   `events`, which starts with `timeout 1 s`.
4. A wire of a boolean on the hole gives the arms `true` and `false`, the nodes in `true`; of an enumeration, one arm per
   variant; in one step.
5. Around nodes that cannot go in (a label waited for outside, R-17; a value that would close a cycle), nothing is
   written and the band of messages says why.

**Verified** in CI by tests of `edit` and of the window.

## Scenario 4: constants

**Expected.**

1. Each type of constant has its shape, in both themes, with the colors by type on and off, and in an SVG; every one has
   a line to its terminal.
2. A double-click changes a boolean, opens the field of a number, the list of an enumeration. A click gives its terminal the focus, and Delete removes it.
3. `time.wait(200 ms)`: the constant dragged away gives `duration = 200 ms`, `time.wait(duration)` and a `node` entry;
   brought back, the first text, byte for byte.
4. `"CONF:VOLT:DC 10, 0.001\nSAMP:COUN 25"` enlarged reads whole, its `size` in `layout`; the file closed and opened
   draws the same.
5. The template of a `string.format` does not move, and the refusal says why.
6. `with_unit` inserted, `V` chosen: `core.with_unit(raw, [V])`, in one step, and no `LC2101` on its unit
   (#378).

**Verified** in CI by tests of `diagram`, `edit` and the window, with snapshots looked at by the owner once.

## Scenario 5: a wire by clicks, and one left open

**Expected.**

1. A click on an output selects it, and writes nothing. A second one there, two on the canvas, one on an input: one
   `wire.connect` and its `via`, in one step; Backspace takes a bend away; Escape writes nothing. From an input back to an
   output, the same wire.
2. A click on an input that refuses the value writes nothing, says why, and the wire goes on.
3. A double-click on the canvas leaves the wire open: `wire value -> ? via … at …`, `LC5025`, a run refused; `fmt`
   keeps it, and the file opened again draws it.
4. Two clicks on its end, the first selecting it, then one on an input: the wire, with its bends, and no `?` left in `layout`.
5. The value renamed, its open wire follows; its node deleted, the entry goes.
6. A wire ended on the order terminal of a node that had none gives `after: e10` (#349).
7. `labcraft-cli check` gives `LC5025` on a file written by hand, worked out from the spec by the oracle agent.

**Verified** in CI by tests of `format`, `check`, `edit` and the window, and a case of
`tests/acceptance/type-errors/`.

## Scenario 6: a structure that gives nothing

**Expected.** A `match`, a `handle` and an `events` whose arms yield nothing show no terminal on their right edge, in the
window and in an SVG. A wire from a value of an arm, ended on the right edge, gives the output, a hole in each other
arm.

**Verified** in CI by snapshots and tests of the window.

## Scenario 7: a field of a struct

**Expected.**

1. A wire of `step` on an input of `f64[V]` offers `.voltage`, `.low` and `.high` and no other field; one chosen writes
   `step.high` as the argument. When one field alone fits, it is written with no list.
2. `wire.connect` with `from: "step.high"` writes the same text.
3. A click on the pill changes the field and keeps the route.
4. Past the pill, the wire has the pattern and the color of the field.

**Verified** in CI by tests of `edit`, `diagram` and the window.

## Scenario 8: a type is edited without its text

**Setup.** A project with `Step`, a struct, and `Verdict`, an enumeration, used by two functions.

**Expected.**

1. The `.lct` opens on the view `Type`. A field is added, its type and its unit chosen in lists, moved, renamed; a
   variant is added: one command and one step each.
2. Renaming a field rewrites its uses in both functions, in that step, and `check` gives no new error.
3. Removing a field that is used is done at once; the status bar counts the uses now unknown, and Ctrl+Z puts everything
   back, byte for byte.
4. `Used` counts the uses of each member, and a click on it lists the nodes.

**Verified** in CI by tests of `edit` and of the window; the look by hand.

## Scenario 9: the arms of an `events`

**Expected.** `+` lists the controls and the notifiers without an arm, and `timeout 1 s`. A numeric control gives
`gain(x)`, a button `stop`; "With its value" turns `voltage(v)` into `voltage`, and what read `v` gets a hole. Nothing is
typed.

**Verified** in CI by tests of the window.

## Scenario 10: the blocks of the shipped libraries

**Expected.** Every function of `array`, `time`, `file`, `console`, `net` and `serial` has its icon and its color, light
and dark; `core.with_unit` and `core.unitless` read apart at 100 %.

**Verified** in CI by the files themselves (`check`, `fmt`) and snapshots; the look by hand, by the owner.

## Scenario 11: an agent does the same

**Expected.** Each text of scenarios 3 to 9 is obtained by the commands of [commands.md](commands.md) 9.11 alone,
through `labcraft-cli exec`, with no window.

**Verified** in CI by tests of `engine`; the fuzz of `edit` runs the new commands.

## The long fuzz runs

On 2026-12-23, on `4a4ac37`, the last commit with code before the release, the ten targets of the workflow `fuzz` ran on
four workers. Nine ran for 150 minutes, about 10 worker-hours each, with no crash: `edit`, `read`, `round_trip`,
`check`, `simulation`, `run`, `mcp`, `trace` and `channels`. `diagram` stopped after 86 minutes on a rule of routing: in
a call with an unknown named argument, which `check` refuses, a wire crosses a pill or a band. It is a known problem of
this release (#883), and the target was not run again.

## Not covered by these scenarios

A carry and a pattern of a `match` or a `handle` added without typing syntax; the automatic placement beside nodes placed
by hand; an open wire that leaves its frame; the blocks of `bytes`; user libraries (0.10.0) and generics (M2).

## Summary

| Scenario | In CI | By hand, before the tag |
|---|---|---|
| 1 `soak_bench` with the mouse | — | the owner |
| 2 one list | window | look |
| 3 a structure around nodes | `edit`, window | — |
| 4 constants | `diagram`, `edit`, window | snapshots, once |
| 5 a wire by clicks, an open wire | `format`, `check`, `edit`, window | — |
| 6 a structure that gives nothing | snapshots, window | — |
| 7 a field of a struct | `edit`, `diagram`, window | — |
| 8 the view `Type` | `edit`, window | look |
| 9 the arms of an `events` | window | — |
| 10 the blocks | files, snapshots | look |
| 11 an agent | `engine`, fuzz | — |
