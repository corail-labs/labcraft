# 0.6.0 acceptance scenarios: the panel

*Last updated: 2026-12-07. Status: the scenarios pass for 0.6.0 (tag `v0.6.0`): those by hand on Windows, in a
release build of `main` at `7b4304c`, on 2026-12-07 (scenario 3 again with the fix of #611); those in CI on every pull
request. The fixes merged after that build (#618, #619, #621, #623) are checked by their own tests, not played again by
hand. What got in the way is written under each scenario.*

Release 0.6.0, the bench has its panel ([roadmap](roadmap.md), "Releases"), is the slice of the theme M3 that an operator
uses: an operator starts a test from a front panel, with buttons, values, graphs and Stop, and the developer draws that
panel with the mouse in the IDE. These scenarios say when that is true; the rest of M3 stays in the theme. Each gives its
setup, what is expected, and how it is verified. The contract is in the spec (sections 8.2, 10, 10.1, 11.5 and 14.6),
[ide.md](ide.md) (3 and 9), [commands.md](commands.md) (9.9), [visual-notation.md](visual-notation.md) (3.1) and
[architecture.md](architecture.md) (13).

Values marked *proposed* are starting points, to adjust when the scenarios are automated.

## Common conditions

- **The conditions of M0 and M1 hold** ([acceptance-m0.md](acceptance-m0.md), [acceptance-m1.md](acceptance-m1.md)):
  never a crash, deterministic runs by default, the expected values of a test worked out by hand, by the documents or
  by another tool, never by the program under test, every edit a command of `engine`, the file is the truth.
- **The example.** `examples/soak/` holds a soak test of a programmable power supply: the top-level function sets a
  voltage, then calls `soak`, which measures the current in a loop and stops when the operator presses Stop. Its panel
  has, at least, a `numeric` control for the voltage, a `button` Stop, a `chart` and a `numeric` indicator of the
  current, a `led` for the limit and an `error` indicator. `soak` takes `stop: element bool`,
  `current: element f64[A]` and `trend: element f64[A]`, wired by the caller to its Stop, its `numeric` and its `chart`
  (spec 10.1): the Stop says its type, `bool` (spec 10, rule 2), and the `numeric` and the `chart` say none of their
  own, so the parameters give it. `soak` also takes `voltage: element f64[V]`, the control that it reads live (point 3
  of scenario 1), and `over_limit: element bool`, the `led`, which it sets during the run. A simulation file of the
  supply goes with it.
- **The operator window** is the window of the run of ide.md 9: the panel alone, `Run` and `Abort`, no editing. It
  opens by `View ▸ Operator window` (`view.operator_window`), or with the project when its setting
  `panel.operator_window` names the function.
- **Automated** in the tests of the workspace and the `fuzz` workflow, except what a person plays and what only a
  reference machine or a real instrument gives: scenarios 1, 2, 3 and the measure of scenario 6, done by hand before
  the tag. The snapshots of scenario 8 run in CI; their reference images are looked at by the owner once, and again
  when they change.
- **WASM** (D-22): `panel`, `types::panel` and the `panel.*` commands pass their tests in a `wasm32-unknown-unknown`
  build.

## Scenario 1: an operator runs the soak test

**Setup.** The IDE on the desktop, `examples/soak/` open, its simulation file chosen in the `Run` panel. The owner
plays an operator: the operator window is opened, and nothing else is touched.

**Expected.**

1. The window shows the panel as the developer placed it, at its size; no diagram, and no click selects or moves an
   element.
2. The voltage is set in its control before the run. `Run` starts the run, in real time, though the top-level
   function reads Stop only through `soak`. The current shows in the
   `numeric` and draws in the `chart` while the loop runs, at the rate of the loop, no value older than one frame of the
   window.
3. A change of the voltage control during the run is read by the program at its next `ui.get`.
4. Stop ends the loop of `soak`: the run ends `ok`, not `aborted`; the outputs are those of the last iteration; an
   `always` node closes the session.
5. A second run starts from the same window; the `chart` is cleared when it starts, not before.
6. `Abort` during a run ends it `aborted`, as `run.abort` does.

**Verified** by hand, by the owner, before the tag.

**Result (2026-12-07).** Points 1 to 6 passed, in a release build of `main` before the fixes below. In the way: a number
typed alone into the voltage control lost its unit, so `5 V` had to be typed (#610, fixed before the tag by #621: a
number typed alone takes the unit the control shows); the `Run` panel of the main window does not scroll when its
content is taller than it (#609, after 0.6.0).

## Scenario 2: the same test on a real supply

**Setup.** As scenario 1, with the bench power supply of 0.5.0 on its serial line
([acceptance-0.5.0.md](acceptance-0.5.0.md)), chosen by `Real hardware` in the `Run` panel.

**Expected.** Points 1 to 6 of scenario 1 hold on the real supply. The bar of the operator window names Real hardware.
The run started from the operator window asks no question: it is a run started by the user ([io.md](io.md) 9).

**Verified** by hand, by the owner, before the tag.

**Result (2026-12-07).** Passed on the bench power supply of 0.5.0, on another serial port than the one the example
names: points 1 to 6, the bar named Real hardware, and no question was asked. In the way: the VISA name typed into the
`Supply` control of the operator window was replaced by its default when `Run` was pressed, so the run went to the port
of the default (#613, fixed before the tag by #623: what is typed before `Run` is what the run gets); the trial went on
with the default changed in the view `Panel`. A value in a `numeric` or a `text_box` can only be replaced, not edited,
as ide.md 3 says (#614, after 0.6.0).

## Scenario 3: the panel drawn by hand

**Setup.** `examples/soak/` with the `panel` section and the `element` entries of `layout` removed from the
top-level function, its `ui.get` and `ui.set` nodes kept. The owner draws the panel back, with the mouse and the keys,
in the view `Panel`, without opening the view `Text`.

**Expected.**

1. Every element comes from the `Palette` by a drag, and is placed, resized, renamed and given its arguments (the
   `history:` of the `chart`, the `mode:` of the `button`, the `label:` of each) through gestures and the inspector.
2. A rename of an element renames the `ui.get` and `ui.set` nodes that name it, and the arguments that pass it to
   `soak`, in the same step.
3. The file passes `labcraft-cli check` with no error, and the operator window shows what the view `Panel` showed.
4. One undo history holds the steps of the panel and of the diagram, in the order they were made.

**Verified** by hand, by the owner, before the tag, as scenario 1 of M1.

**Result (2026-12-07).** First blocked: the view `Panel` of the function, which did not draw while its `ui.get` nodes
named elements that were gone (`LC2010`), stayed on `Drawing…`, and the `Palette` did not list the kinds (#611, fixed
before the tag by #619: the view `Panel` shows the panel of a function that does not draw). Played again with the fix,
points 1 to 4 passed; the `Palette` lists the kinds once the panel has the focus. The diagram stays undrawn until the
missing elements are back.

## Scenario 4: the modes of a button

**Setup.** Run cases of `tests/acceptance/runs/`, one per mode (`latched`, `held`, `released`), each a loop that
reads the `button` at a fixed period, driven by `--set` at given times of the clock of the run; and type-error cases of
`tests/acceptance/type-errors/`.

**Expected.**

1. `latched` (the default, the behaviour of M0): a press is read `true` once, at the first `ui.get` after it, then
   `false`. `--set stop=false` stays refused with `LC8108`.
2. `held`: `ui.get` reads `true` from `--set stop=true@T1` to `--set stop=false@T2`, and `false` outside.
3. `released`: with `--set stop=true@T1 --set stop=false@T2`, the reads before `T2` see `false`, and the first read
   after `T2` sees `true`, once.
4. A `mode:` that is not one of the three words, or on another kind, is refused by `check` with `LC5022`; an element
   in a direction that its kind does not take, with `LC5020`; an argument that the kind does not take gives the warning
   `LC5021`.

**Verified** in CI. The `expected.json` of each case is worked out by the oracle agent from the documents alone.

## Scenario 5: an element passed to a subfunction

**Setup.** Run and type-error cases of `tests/acceptance/`, and `examples/soak/`.

**Expected.**

1. A subfunction that takes `stop: element bool` reads the `button` of its caller by `ui.get(stop)`; a press seen in
   the subfunction ends its loop, and the caller does not see it again.
2. A subfunction that takes `trend: element f64[A]` writes the `chart` of its caller by `ui.set(trend, …)`; the
   values are those that the element of the caller shows. The `chart` has no `default:` and the caller never writes
   it: it takes its type from the parameter.
3. A subfunction passes an element parameter on to a function it calls, and the element is still that of the first
   caller.
4. `check` refuses the argument of an element parameter that is the name of a value, a literal or a field (`LC5023`),
   a name that is neither an element nor a value (`LC2010`), an element that says a type other than that of the
   parameter, units included (`LC5024`), and an element parameter in an `extern` function or in a function referenced
   as a value (`LC5023`): each with its code, at the argument or the parameter. A default or `...` on an element
   parameter does not parse.
5. Run directly, a function with an element parameter runs, and `--set` sets the parameter as an element of its own.

**Verified** in CI; the expected values by the oracle agent.

## Scenario 6: the panel holds the rate

**Setup.** A program whose loop does `ui.set` of a `numeric` and of a `chart` with no wait, for 10 s, with its panel
shown in the IDE, `Record values` off then on. By hand, `soak_test` of the example with `period` at 0 s, stopped after
10 s, runs in real time on the reference machine and checks point 1 alone; points 2 to 5 are checked by the CI on a
program of their own.

**Expected.**

1. The IDE keeps 60 frames per second (the measure of M1, scenario 6) on the reference machine.
2. `run.panel` called every 16 ms gives each element at most once per call, with the last value set, and the points
   the `chart` added, at most its `history:`; the memory of the run does not grow with the number of `ui.set`.
3. When the run ends, each element shows the last value set, within one frame.
4. With `Record values` on, the trace keeps every `set`.
5. An answer of `run.panel` names each element by its path, with the frame of its call and the time of the clock of the
   run, and reads back the same after a round trip through its JSON.

**Verified** in CI for points 2 to 5 (the run and the commands, headless); point 1 by hand, on the reference machine,
before the tag.

**Result (2026-12-07).** Point 1 passed on the reference machine (an integrated Intel Iris Xe GPU, Vulkan, release
build): `soak_test` with `period` at 0 s, its panel shown, in real time, then Stop; 60.0 frames per second, a frame of
16.7 ms at the median and 17.5 ms at the 95th percentile, 8 frames late out of 6,415 in 106.9 s (0.12 %).

## Scenario 7: an agent and an operator on the same panel

**Setup.** The IDE with an agent attached (M1, step 8), `examples/soak/` running on its simulation file, its panel shown.

**Expected.**

1. The agent reads the values of the panel during the run by `run.panel`, and sets a control by `run.set_element`; the
   window shows the value set.
2. A click of the operator and a `run.set_element` of the agent are the same for the run: the same refusals, the same
   event of the trace.
3. The agent edits the panel outside the run by the `panel.*` commands, under its policy; the owner undoes its step
   with Ctrl+Z.

**Verified** in CI as commands; what the window shows, by hand.

**Result (2026-12-07).** By hand, with an agent attached by `labcraft-cli mcp`: it read `run.panel` during the run and
set the voltage to 8 V by `run.set_element`, which the window showed; Stop ended the run `ok`; outside the run, its
`panel.move` of the `led` was undone by Ctrl+Z of the owner. Found: `run.set_element` on the indicator `current` was
accepted, where a click is refused (point 2; #612, fixed before the tag by #618: `--set`, `run.start` and
`run.set_element` refuse an `indicator` with `LC8108`).

## Scenario 8: every element can be reached, and looks the same

**Setup.** One panel with each of the nine kinds, as control and as indicator where the kind is both.

**Expected.**

1. Each element has an AccessKit role from its kind and the name of its label; Tab reaches every control in the order of
   their places; Space presses a `button` and flips a `switch`; the arrows change a `numeric` and a `dropdown`.
2. A snapshot of each kind, in the light and the dark theme, at rest and with a value, matches its reference image.

**Verified** in CI, under Linux (`egui_kittest`); the reference images are looked at by the owner when they are first
made and when they change.

**Result (2026-12-07).** The owner looked at the 92 reference images (23 subjects, light and dark, at rest and with a
value) side by side: nothing to change.

## Scenario 9: the panel without the trace, and on the web

**Setup.** `examples/soak/` with `Record values` off, then the web page.

**Expected.**

1. With `Record values` off, the panel is live: its values come from the run, not from the trace; a `chart` keeps its
   history until the next run.
2. The web page shows the view `Panel` and edits the panel; it has no run that lasts yet (M10, #599), so it shows no value of a run.

**Verified** in CI (`web-smoke` for point 2).

## Not covered by these scenarios

The kinds `table` and `tabs`, the containers of the panel (spec 11.5), the change of a property by the program, and
the kinds of a library (`lib.kind`) stay in the theme M3, after 0.6.0. The panels of the calls of a run come with the
debugger (M5). `function.extract` of a selection that holds `ui` nodes has its own issue. The `panel.*` commands join the
fuzz of `edit` (M1, scenario 4), and a `panel` and a `layout` with elements round-trip byte for byte (M1, scenario 3).
Before the tag, the job `long` of the workflow `fuzz` ran the target `edit`, with the `panel.*` commands, for 150 minutes
on 4 workers on `main` at `0f03d95`, 10.1 worker-hours ([fuzz/README.md](../fuzz/README.md) asks for 8 hours): no crash, no timeout, no
out-of-memory.

## Summary

| Scenario | In CI | By hand, before the tag |
|---|---|---|
| 1. An operator runs the test | | The owner, on the simulation: passed |
| 2. A real supply | | The owner, on the supply of 0.5.0: passed |
| 3. Drawn by hand | | The owner draws the panel of `soak`: passed, after #619 |
| 4. Modes of a button | All: run and type-error cases | |
| 5. An element to a subfunction | All: run and type-error cases | |
| 6. The rate | Points 2 to 5 | 60 frames/s: passed |
| 7. Agent and operator | As commands | What the window shows: passed, after #618 |
| 8. Reached, and the same | All: snapshots under Linux | Reference images, by eye: nothing to change |
| 9. Without the trace, on the web | All: `web-smoke` | |
