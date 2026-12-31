# 0.9.0 acceptance scenarios: the structure of the IDE

*Status: scenarios 2 to 11 pass for 0.9.0: in CI on every pull request and, for what is verified by hand, on Windows.
Scenario 1 was played on 2026-12-29 with one person, on a build of `main` before the release: point 1 in part, and points 2 and 3
not. What came out of it is under the scenario.*

Release 0.9.0, the structure of the IDE ([roadmap](roadmap.md), "Releases"), is a slice of the themes M1 and IDE layout: a
window whose places never change, that someone new finds their way in. These scenarios say when that is true. Each gives
what is expected, its setup when it needs one, and how it is verified. The contract is in [ide.md](ide.md) (2 to 6, 9 and
10) and [diagram-editing.md](diagram-editing.md) (2.5 and 2.6), where it is marked *(planned)* until it is built.

Values marked *proposed* are starting points, to adjust when the scenarios are automated.

## Common conditions

- **The conditions of the releases before hold** ([M0](acceptance-m0.md), [M1](acceptance-m1.md),
  [0.6.0](acceptance-0.6.0.md), [0.7.0](acceptance-0.7.0.md), [0.8.0](acceptance-0.8.0.md)): never a crash, every edit a
  command of `engine`, the file is the truth, each gesture one step of undo.
- **Everything is a command**: what a click of these scenarios does, the command palette does too.
- **On the desktop and on the web**, except what a scenario says of one alone.
- **Automated** in the tests of the workspace, except what a person plays: scenario 1, the look, and what needs real
  windows of the system or a second screen.

## Scenario 1: someone new finds their way

This is the exit criterion of the release.

**Setup.** A person who has never seen LabCraft, on Windows, with the release installed and the start page open. Someone
watches and says nothing.

**Expected.** Without help:

1. they open an example and run it, and say what it gave;
2. they show `Project`, `Palette`, `Inspector`, `Problems`, `Run` and the help, and get back a panel that they have
   folded;
3. they say what `Build`, `Debug` and `Agent` are, and that these are not there yet.

What stopped them is written here, and each item is an issue.

**Verified** by hand, before the tag, with a person who has tried none of the versions before.

**Result (2026-12-29).** One person, a software engineer who had never used a graphical language, on Windows, on a build of `main`
before the release.

- **Point 1, in part.** They opened an example from the start page without help. It showed the values of an earlier run, and
  whether they ran it themselves was not noted. In a new project, they then drew a program that reads a file, keeps some of its
  lines and writes another file, and ran it, in about half an hour, with a few questions answered.
- **Point 2, no.** They found the help late, and did not notice `Palette` nor the front panel; `Inspector` was opened for them.
- **Point 3** was not asked.

What stopped them, corrected before the release: a path of Windows pasted in a text (#1353), an error that a run lost (#1354), `Run`
lit while the program has an error (#1357), errors hard to see on the diagram (#1360), the help of a carry and of a type (#1355),
of `string.format` (#1189), and a structure not found by the word of another language (#1356). That `Palette` and the front panel go
unnoticed has no issue: one person is too few to say, and the next trial looks at it.

## Scenario 2: the areas and the bars

**Expected.**

1. A click on each icon of the two bars shows its view; a second click folds the area; a third shows it again at the
   width it had. The three toggles of the top bar and Ctrl+B, Ctrl+J, Ctrl+Alt+B do the same on the three areas, and
   Ctrl+Shift+E and Ctrl+Shift+M show `Project` and `Problems`.
2. A view dragged to another area stays there, also after a restart, and so does an area folded. No drag makes a view
   float or puts it in the centre.
3. A tab of a function dropped on an area goes back to its place; dragged out of the window, it has a window.
4. With the last tab closed, the centre is still there, empty; a function opened next opens in it, at its full width
   (#891). The same holds when the last tab is detached.
5. “…” hides `Palette` from its bar: `View` still shows it. `Reset the bar` brings the icon back.
6. `Reset panels`, from any arrangement of 1 to 5, gives the layout of [ide.md](ide.md) 2.
7. A layout kept by 0.8.0, with panels moved, split and floating, opens in the new areas: no view lost, none twice.
8. At 900 × 700, the areas are folded and the search is an icon; `Project` called back opens beside the canvas, and
   `Inspector` called next folds it. At 1,400 again, the areas shown before are back.

**Verified** in CI by headless tests of the window; the look by hand, light and dark.

## Scenario 3: every command has a place

**Expected.**

1. Each command of the window is in a menu, in the settings, or in a list of those that only the command palette has.
2. It has one name everywhere, with a capital on its first word alone, and each menu entry shows its key when it has one.
3. No entry of a menu, a toolbar or the command palette is greyed because it is planned, and the top bar has no choice
   `Edit`, `Panel`, `Debug`, `Build`.

**Verified** in CI by a test that goes through the commands and the menus.

## Scenario 4: the context menus

**Setup.** `examples/` open, `check_voltage` in its diagram, `editor.right_click` on `menu`.

**Expected.**

1. The menu has the entries and the order of [diagram-editing.md](diagram-editing.md) 2.6. On a node, a structure, several
   nodes, a wire and a terminal of the frame, `Cut`, `Copy`, `Paste`, `Duplicate` and `Delete` are at the same places,
   greyed when they do not apply; on a terminal of a node, the submenu `Node` holds them; on the empty canvas, `Paste`
   alone can be chosen.
2. A right click on a node outside the selection selects it; on one of three nodes selected, it keeps the three, and
   `Delete` deletes the three in one step.
3. On an input of `scpi.query_f64` that holds a constant, `Remove the constant` empties it, and `Node scpi.query_f64 ▸`,
   then `Delete`, deletes the node.
4. On a terminal, `Add a node…` lists only nodes that take its value, or give it; the one chosen is there and wired after
   one step. On a wire, `Insert a node…` puts the node in the wire, and `Branch to a new node…` on a branch of it.
5. A wire of one reader opens a menu.
6. In `Project`, `Delete` on a function deletes its file without a question; the status bar says so, and Ctrl+Z puts it
   back byte for byte.
7. `Copy` on a line of `Problems` and on a line of `Console` puts its text on the clipboard.

**Verified** in CI by headless tests of the window.

## Scenario 5: what the click will take

**Expected.**

1. With the pointer still, exactly one thing is lit: the terminal, node, wire or constant that a press there selects.
2. The ring of a terminal shows at 25 % as well as at 100 %.
3. The name and the type of a terminal show at once.
4. While a context menu is open, its target stays lit, wherever the pointer goes.

**Verified** in CI by headless tests, which compare what is lit with what a press takes; the look by hand.

## Scenario 6: the help

**Expected.**

1. F1 with a node selected shows the help under the `Inspector`: the node drawn, a wire and a name at each terminal, the
   documentation of its function, its inputs and its outputs.
2. The `Inspector` no longer shows what the help says.
3. F1 on a diagnostic of `Problems` says what its code means and what to do.
4. A description written in the field `Description` of an input of a function is in its file, before that input, with
   `///`; the help of a call to the function shows it; undo takes it away.
5. Without a network, the help is the same.
6. The panel keeps its height from one selection to the next, and folded, it stays folded until F1 or a click.

**Verified** in CI by tests of `check`, `fmt` and `edit` and headless tests of the window; the look by hand.

## Scenario 7: the messages

**Expected.**

1. A wire dropped where nothing takes it says why in the middle of the status bar, for a few seconds, in the window where
   it was drawn; then the gestures under the pointer come back, or the last step.
2. A run that fails says so there; a click shows `Run`.
3. With a settings file that does not read, `Problems` has a line LabCraft at its top, with `Open the file`; the badge is
   orange, and red once the program has an error too.
4. The canvas never moves because of a message.

**Verified** in CI by headless tests of the window.

## Scenario 8: Back and Forward

**Setup.** `examples/` open, `station` in its diagram, one of its nodes selected.

**Expected.**

1. A double click on a call opens its function; Alt+Left comes back to `station`, the same node selected; Alt+Right goes
   to the function again. The arrows of the top bar and the menu `Go` do the same.
2. It works with a function whose tab was closed, one renamed, and one in a window of its own; one deleted is skipped.
3. On the canvas, Shift+Alt+Left and Shift+Alt+Right extend the selection upstream and downstream by one level.

**Verified** in CI by headless tests of the window.

## Scenario 9: every function in its window

**Setup.** A release build on Windows with two screens; `examples/` open with three tabs.

**Expected.**

1. The button of the top bar makes three windows, and the window of the project a narrow column with `Project`; `Problems`
   comes at its bottom when it is asked for.
2. A function opened from `Project` has its window; `Project` marks it. A click on it brings its window to the front, the
   keyboard still in `Project`, and a double click gives it the keyboard. A click on a function with no window opens none. `← examples` brings the window of the project to the front.
3. `Dock` is greyed in each of them, and says why; so is `Dock all windows`, in the menu `View`.
4. The mode turned off, every window is a tab again, the window of the project has its width and its centre back, and the next
   function opens in a tab.
5. A screen unplugged, its windows are on the other one, each within reach.
6. On the web, the entry is greyed and says why.

**Verified** in CI by headless tests of the window for 1 to 4 and 6; with real windows, two screens and an unplugged one,
by hand, on Windows.

## Scenario 10: the examples run

**Expected.**

1. The start page has one link for the examples, with the seven named under it, and opens them on `projectile`. In that
   copy, F5 runs each of the seven, once shown, to its end, or until its Stop for `soak_bench`, with nothing typed or
   chosen before; so it does when the copy is opened again.
2. The copy is in `LabCraft`, in the documents of the user, in the folder of the version. Changed, closed and opened
   again from the start page, it has its changes.
3. With a recent project, the recent projects come first.
4. The three help pages open.

**Verified** in CI by runs of the seven examples and headless tests of the start page, on a temporary folder; the pages by
hand.

## Scenario 11: what is planned

**Expected.** `Build`, `Debug` and `Agent` open at their places from `View`; `Build` and `Agent` from their icons too,
and `Build` from `Run`; each says what it will do, what can be done today, with commands that work, and opens its issue. None gives a date or a
milestone. With AI off in the settings, `Agent` is nowhere.

**Verified** in CI by headless tests of the window; the look by hand.

## Not covered by these scenarios

Breadcrumbs, Ctrl+P, Ctrl+Tab, the filter of `Project`, `Git`, the third view of `Palette`, named layouts; the features
that `Build`, `Debug` and `Agent` announce; user libraries (0.10.0).

## Summary

| Scenario | In CI | By hand, before the tag |
|---|---|---|
| 1 someone new | — | a new person |
| 2 the areas and the bars | window | look |
| 3 every command has a place | window | — |
| 4 the context menus | window | — |
| 5 what the click will take | window | look |
| 6 the help | `check`, `fmt`, `edit`, window | look |
| 7 the messages | window | — |
| 8 Back and Forward | window | — |
| 9 every function in its window | window | two screens, Windows |
| 10 the examples | runs, start page | the help pages |
| 11 what is planned | window | look |
