# The window of the IDE (M1)

*Step 6 of the specifications of M1, decided with the owner on 2026-11-15. What the window shows, where, and what the
agent attached to it sees and does. The canvas and its gestures are in [visual-notation.md](visual-notation.md)
(sections 2.4 to 2.6), the editing commands in [commands.md](commands.md) (section 9), the server in
[mcp.md](mcp.md). A value marked (proposed) is settled when the Rust of M1 is written, after it has been tried in
the window.*

The window follows the public conventions of desktop IDEs and of the Craft apps; it borrows no look, icon or text from
NI (D-23). Its pieces that another IDE can use are written for that from the start (section 11).

## 1. Principles

- **Everything is a command.** A menu entry, a key, a button of a panel, the command palette and the agent call
  the same commands ([commands.md](commands.md)); the window draws their state and adds nothing that only a click
  can do.
- **The layout is the user's.** Where the panels are, their size, what is folded, which views are detached: the
  settings of the user, never those of the project, never the history. A project opened on another computer opens
  in that user's layout.
- **One project, one session, one history**, however many windows show it (section 9).
- **Nothing hidden.** Every gesture has its entry in a menu with its key (notation 2.6), every panel its entry in
  `View`, every command its line in the command palette.
- **What is planned is visible.** The themes to come appear where they will be, greyed, marked Planned, each
  leading to its theme in the roadmap or its issue on GitHub, with no date promised (section 6).
- **Readable at a glance.** The diagram keeps its colours (notation 8): whatever draws the panels, the canvas takes
  its colours from the table of tokens of the notation.

## 2. The window

```text
┌─────────────────────────────────────────────────────────────────────────────────────────┐
│ logo  File Edit View Run Help  ↶ ↷ │ Edit Panel Debug Build │ project — search      │ agent ⚙ ? │
├───────────┬───────────────────────────────────────────────────────────────┬─────────────┤
│ Project   │ check_voltage × │ read_voltage ×        Diagram Text Block Panel │ Inspector   │
│ Palette   │                                                                 │             │
│           │                         canvas                                  │             │
│           ├───────────────────────────────────────────────────────────────┤             │
│           │ Problems │ Run                                                   │             │
├───────────┴───────────────────────────────────────────────────────────────┴─────────────┤
│ file · saved │ last step and its author                            │ color by type │ zoom │
└─────────────────────────────────────────────────────────────────────────────────────────┘
```

- **The top bar is the title bar**: the logo; a house that opens the start page; the menus `File`, `Edit`, `View`, `Run`, `Help`; undo and redo; the
  workspaces (section 6); in the middle, the name of the project and the field that opens the command palette
  (section 5); on the right, the state of the agent (section 8), the version (with the mark of a newer version,
  below), the settings, the help, the buttons of the
  interface (a sun or a moon that switches to the light or the dark theme, as in the other Craft apps, then the mode
  “Every function in its window” of section 9) and, where the desktop draws none, the buttons of the window. An empty part of the bar moves the window, a double click
  maximizes it. On macOS the menus are those of the system bar, and the bar leaves room for the buttons of the
  system; elsewhere they open from the bar, and the keys of the Craft runtime reach them as in the other Craft apps:
  F10 or Alt alone puts the focus on the bar, Alt and the access key of a menu opens it, F6 moves between the regions
  of the window (decision of the owner, 2026-12-02), Ctrl+F6 and Ctrl+Shift+F6 give the focus to the next or previous tool
  window of a window, or back to it (the Craft runtime). One description of the menus, as data, gives both (`craft-menu`). Who
  draws the frame: on Windows the IDE, as the other Craft apps and VS Code do (its buttons at the right end of the
  bar, its edges resize the window); on macOS the system, its title bar see-through over the top bar; elsewhere
  `craft-window` decides. `LABCRAFT_TITLEBAR=system` keeps the frame of the system, `=app` asks for the IDE's.
- **Left: what the user takes.** `Project` (the tree of the folder) and `Palette` (the functions to place), two tabs
  of one dock (until the activity bar, below).
- **Centre: the tabs of the functions**, each with its views (section 3).
- **Right: what is selected.** `Inspector` (section 4).
- **Bottom: what happens.** `Problems` and `Run`.
- **The status bar**: the file shown and whether it is written; the last step of the history and its author
  ([commands.md](commands.md) 9.1); in the `Text` view, the line and the column; on the right, before color by type, where a
  run of the function shown would go, as the `Run` panel chooses it (section 4): `Simulation`, `No simulation` or
  `Real hardware` ([io.md](io.md) 9), the last only when the run would reach it, in real time, and only it tinted (the
  warning color of the theme); while an operator window is open (section 9), which runs in real time whatever the toggle
  of the toolbar says, the segment says `Real hardware`, tinted, as soon as that bench is chosen and reached, even on the
  simulated clock, and its hover says both: the operator window runs in real time and reaches the real instruments,
  while a run of this window, on the simulated clock, reaches none; when the operator window closes, `No simulation`
  comes back on the simulated clock (#605); a click shows the `Run` panel, brought forward if another tab hides it. It
  says nothing until the simulation files of the project are known, and `Simulation file gone` when the file chosen is gone; color by type
  (notation 4.3); the zoom, which a click opens on its menu: `Fit` (Ctrl+0), then `100 %` (Ctrl+1), 50 % and 200 %,
  each around the centre of the view (notation 7), on the canvas of the window that has focus. Like Ctrl+wheel, they
  move the view only: no command of the program, no step of undo.
  `Save` (Ctrl+S, Cmd+S on macOS, and the command palette) writes no file and makes no step of undo: right after the
  file shown, the status bar answers `Already written: every change is, as you make it` *(proposed)*, for 4 seconds
  *(proposed)*. A field in place that is open (notation 2.6), on the diagram, on the panel, for a name in `Project` or
  in the view `Type`, is entered first, as Enter enters it, or Ctrl+Enter one of several lines, and the status bar
  answers once it is written. It does not answer while a field holds what is not in the files (a name refused, a text of
  the `Inspector` that its field has not written yet), nor while a new terminal waits for its type.
  In the view `Text`, a text typed that still waits for its pause ([commands.md](commands.md) 9.1) is written at once
  instead, as when the view loses the focus, and the status bar does not answer; a text that does not read keeps its
  banner. The web page has no `Save`: the browser takes Ctrl+S, and `Download` saves the project (section 12).
  With the pointer over a node, a wire or a terminal of the canvas, the status bar also names the gestures that act on
  it, as `drag: move a segment · Alt+drag: branch · click: select · Shift+click: add · Ctrl+click: add` over a wire. With a modifier held, it keeps the gestures of that
  modifier, and the cursor takes the shape of what a drag would do: a cross for a branch, a hand for the end of a wire.
  A row shows only where its target in the table of gestures holds: `Ctrl+drag` on a wired terminal, `Alt+drag` on a
  terminal of a block. It says the modifier and the drags as the settings have them: `Shift+Alt` when that is the modifier, the two drags
  on a wire swapped when "drag on a wire" says so (commands.md 9.7). It says nothing while a gesture is under way, or on a diagram that is read only. The
  setting "hints in the status bar" (`view.gesture_hints`, on by default) hides it, for the user who knows the
  gestures. Keyboard shortcuts are not named there: the command palette and the shortcuts window list them.

**The bars of icons** *(proposed)* (decisions of the owner, 2026-11-30, #445). The layout above gains what the IDEs its
users know have, without moving its areas:

```text
┌─────────────────────────────────────────────────────────────────────────────────────┐
│ top bar: … │ project — search │ ◧ ⬓ ◨ │ agent ⚙ ?                                   │
├───┬───────────┬───────────────────────────────────────────────────┬─────────────┬───┤
│ ▤ │ Project   │ check_voltage × │ read_voltage ×                  │ Inspector   │ ⓘ │
│ ▦ │           │ toolbar of the tab                                │             │ ◌ │
│ ⑂ │           │                                                   │             │ … │
│ ◌ │           │                    canvas                         │             │   │
│ … │           ├───────────────────────────────────────────────────┤             │   │
│ ▷ │           │ Problems │ Run                                    │             │   │
│ ! │           │                                                   │             │   │
├───┴───────────┴───────────────────────────────────────────────────┴─────────────┴───┤
│ file · saved │ last step and its author         │ Simulation │ color by type │ zoom │
└─────────────────────────────────────────────────────────────────────────────────────┘
```

In the drawing, on the left `▤` is `Project`, `▦` `Palette`, `⑂` `Git`, `▷` `Run` and `!` `Problems`; on the right `ⓘ`
is `Inspector`; `◌` marks a Planned entry, greyed (`Targets` on the left, `Agent` on the right).

- **An activity bar on the left**, a column of icons, in place of the tabs `Project` · `Palette` of the dock: `Project`,
  `Palette`, `Git`, then `Targets`, greyed and Planned (M6). `Targets` says where the program runs (D-24); it is a view
  of its own, not part of `Project`, since the same program runs on the simulator, on the hardware and on a target. The
  workspace `Build` (section 6) makes what the program becomes; both lead to M6. A click on an icon shows its view in
  the side bar, and the icon of the view shown is highlighted; a click on that icon folds the side bar. At the bottom of
  the bar, the panels of the bottom area: `Run`, and `Problems` with the number of errors on its icon; a click shows
  the panel, a click on the panel shown folds the bottom area. After the views, "…" and a right click on the bar open
  the list of the views, checked, to choose those the bar shows, and "Reset the bar"; a view hidden from the bar stays
  in `View`, with its key, and in the command palette. Each view can still be moved and docked elsewhere (`craft-ui`).
  Its header has a menu ⋮ of its own actions.
- **A bar of icons on the right**: `Inspector`, then `Agent`, greyed and Planned: a chat with the agent inside the
  window, over the Agent Client Protocol (ACP, section 13), its card linking to #445; today an agent attaches over MCP,
  "Connect an AI agent" (section 8). A click on the icon shown folds the right area, as on the left; "…" as on the
  left. The `Inspector` toggle of the toolbar of a tab (section 3) stays only in a detached window (section 9).
- **The top bar** gains two arrows, Back and Forward, before the field of the command palette (section 3), and three
  toggles after it: the left area, the bottom area and the right area, each folded or shown. Its colour is the
  background of the window, as the two bars of icons, with no line under it, at the edge of the bars or between their
  groups: only the panels stand out of the background. It is a token of the look, in each look and theme.
- **The status bar** gains on its right, before color by type, what a run of the function would use (as the `Run` panel
  chooses, section 4, on the clock of the toolbar, section 3): `Simulation`, `No simulation`, or `Real hardware`
  ([io.md](io.md) 9), the last only when the run would reach it, in real time, and only it tinted; a click shows the
  `Run` panel. Its middle shows the last step and its author, and gives way to the help on the
  modifiers (#357) while the pointer is over the canvas.
- **Dialogs**: their content scrolls, their buttons stay at the bottom, always in view (the piece is in `kit-shell`).

Each of these is a command, added to [commands.md](commands.md) 6.7 when it is built: the three toggles of the areas,
the views of the bars (`view.toggle_panel` gains `git`, then `targets` and `agent`), the choice of the views of a bar
and "Reset the bar"; the view of `Palette` is a setting of the user (9.7). `View > Reset layout` also brings back the
bars, their views and the areas shown.

Every panel can be moved, docked elsewhere, folded or closed (`craft-ui`, docking); `View > Reset layout` brings back
the layout above.

**The look of the window** (its bars, panels, tabs and widgets; not the canvas, whose colours are the notation's, 8):
colour tokens, radii, spacing and type that every widget reads, in a light and a dark theme. Two looks: **Studio**,
neutral graphite with an indigo accent, the default; **Lab**, blue slate with a teal accent, a setting of the user
(`View > Lab look`) *(proposed)*. They are only defaults: the user changes them.

**The `Settings` dialog**, opened by the gear of the top bar, `File > Settings` and the start page, is modal over the
window (decision of the owner, 2026-11-20). Under its title, two tabs choose the store it writes, `User` or `Project`
(greyed without a project open); under them, a field keeps the keys whose name or help holds what is typed. It shows the
keys of [commands.md](commands.md) 9.7 on one page, by group, with a **rail** of the groups on its left (`Appearance`,
`View`, `Editor`, `Run`, and `AI` and `Updates` on the desktop): a click scrolls the page to a group, the group in view is marked, and
one that the search leaves without a key is greyed. In a narrow window the rail is a strip above the page, and in a
narrower one each control goes under its title and help. Every key has the same **row**: its title with its line of help
under it, in a block of one width, then its control (a checkbox; a segmented control for a choice of up to three names,
a combo box for more); `Library colors` and the policies list theirs under the row. A key that the store shown holds has
a **marker**, a bar in the accent colour on the left of its row, and `Reset` beside its control, which takes it out of
that store; a key at its default shows neither. The bar says on hover where the value comes from, `User` or `Project`,
and in `User` that the project hides it. Beside its control, in `User` a key that the project holds says the project’s
value, which is in force (“Project: Stay”), and in `Project` a key that only the user holds says “From your settings”.
In `Project`, a key that a project may not hold is greyed, with “User only” on hover; in `User`, a key that only a project
holds (`Operator window`) is greyed, with “Project only”. `Library colors` lists the
libraries that the project can call (those of `Palette`), each with the colour the user picked, with `Reset`, or “From
the code” until they pick one. A change applies at once, by `settings.set`;
`Close` or Escape closes the dialog. The menu items that toggle a setting (`View > Dark theme`, `View > Drag on the empty
canvas pans`, `Run > Record values` and the others) write the same keys, in the store of the user; one whose key the project
holds shows the project's value, greyed, and the dialog changes it. The window opens at 1,280 × 800 at least *(proposed)*; under 1,000 pixels of width, the side
panels fold first.

**A newer version** *(proposed)* (decisions of the owner, 2026-12-11, #331). The desktop window says when a newer
release of LabCraft is out; it never updates by itself. `labcraft-cli` (scripts, the CI), the web page (it always serves
the latest) and the operator window (section 9: an operator sees their panel and nothing else) never ask.

- **When.** At start, then once a day while the window is open, in the background: the window never waits for the
  answer (architecture 12.7). A check that fails (no network, a timeout, GitHub's limit reached) says nothing, and the
  window asks again an hour later, or when GitHub says its limit ends.
- **What is sent.** One GET to the API of GitHub, the latest release of `corail-labs/labcraft`
  (`/repos/corail-labs/labcraft/releases/latest`), with nothing about the user, the machine or the project: its
  User-Agent is `LabCraft`, without the version, and the comparison is made in the window. It gives up after 20 s,
  the timeout of `craft-update` for a request to the API of GitHub.
- **Which release.** The one that GitHub gives as the latest: published, never a draft or a pre-release. It is newer
  when its version is greater as semver says: a build `-dev` whose version is above the last release sees nothing.
- **The mark.** A dot in the accent colour after the version in the top bar, which says on hover `LabCraft 0.8.0 is
  out`; nothing opens by itself, since a dialog at start would interrupt someone starting a test bench. A click opens
  the dialog `LabCraft 0.8.0 is out`: the version of the window, the first paragraph of the notes of the release, its
  summary (the rest is on the page), and `Open the release page` (the page in the browser), `Skip this version` and
  `Remind me later`; Escape closes it and leaves the mark. The main action of a dialog is the button filled with the
  accent, on the right of its row: here `Open the release page`, or `Install now` where it shows. `Skip this version` keeps that version in `updates.skipped` (commands.md 9.7): its
  mark does not come back, and that of a newer one does. `Remind me later` hides the mark until the next start or
  the next day's check.
- **`Help > Check for Updates`** (`ide.check_updates`) asks at once, even with `updates.check` off, and always
  answers in the same dialog: `Checking…`, then the newer release, shown even when it was skipped or put off (and no
  longer skipped), or `LabCraft 0.7.0 is up to date`, or why the check failed.
- **`Install now`** *(proposed)* (decisions of the owner, 2026-12-12, #331), on Windows, in the copy that the MSI
  installed, and only it: the one whose `labcraft.exe` the entry `App Paths\labcraft.exe` of `HKLM` names, which the
  MSI writes (architecture 8). A copy from the zip, and Linux and macOS, keep `Open the release page`, which updates
  by hand. Before anything else, the dialog says what the update stops and asks: a run going, the operator window
  open, a text typed and not written, the agents attached (whose MCP server, `labcraft-cli`, the installer replaces too);
  `Install and close LabCraft` goes on, `Cancel` keeps everything. The window
  then downloads `labcraft-windows-x64.msi` of that release, the name that does not change with the version, into
  the folder `labcraft-update` of the temporary folder, where the folders of other versions are taken out, with its
  progress and `Cancel`, and checks its SHA-256 against
  the line of `SHA256SUMS` of the same release (architecture 8) and its size against the release. A download that
  does not match, or a release with no such file or no such line, is deleted and said in the dialog, and the update
  stops: `Open the release page` remains. A download that matches starts
  `msiexec /i FILE /passive REBOOT=ReallySuppress /l*v LOG`, its log beside the MSI, which asks Windows for the rights
  of an administrator (the MSI is for every account of the computer) and shows its progress, and LabCraft closes, its runs stopped, without
  starting again: the user starts the new version. These are the only other requests the window makes: the GET of
  `SHA256SUMS` and that of the MSI, from the release, with the same User-Agent.
- **Turning it off.** The setting "check for updates" (`updates.check`, on by default) of the user only, since it is
  about the machine, not a rule of the team, and which an agent neither reads nor writes, as `updates.skipped`
  (commands.md 9.7; decision of the owner, 2026-12-12), stops the checks at start and each day; `Help > Check for Updates` still
  asks. On a machine without network or under a policy, `LABCRAFT_NO_UPDATE_CHECK` ([cli.md](cli.md) 8) stops every
  request, and `Help > Check for Updates` says that this computer does not check.

## 3. The tabs of a function

A tab shows one function, or one type (below). A double click on a call, on a file of `Project`, or `Open` in the command palette opens it.
A single click on a file opens it as a **preview**: its title in italics, replaced by the next preview, kept when the
user edits it or double-clicks its title. Preview tabs are a setting of the user, on by default.

**Closing tabs and moving between them** *(proposed)* (decisions of the owner, 2026-11-30 and 2026-12-01, #445):

- **The menu of a tab**, a right click on its title: Close (Ctrl+W), Close Others, Close to the Right, Close All. Each
  closes the tabs as Ctrl+W closes one; the tabs of the detached windows are not among them.
- **Ctrl+Tab** goes through the tabs in the order of their use, the last used first, the functions of the detached
  windows among them (section 9); it is Control on macOS too, where Cmd+Tab belongs to the system. While Ctrl is held,
  a list of them shows, each with its icon and its library; each Tab moves down it, Shift+Tab up, and releasing Ctrl
  opens the one chosen, bringing its window to the front when it has one; Ctrl+Shift+Tab opens the list at its bottom.
  Escape closes the list and changes nothing.
- **Breadcrumbs**, a line under the toolbar of each tab and of each detached window: the library, the function, then
  the structures and the arms that hold the node selected, down to that node, each part with its icon (the folder of
  `Project`, the icon of the function, the icon of the structure, the arm by its label as the selector of the
  structure shows it). A click on a part lists its neighbours: the libraries of the project, the functions of that
  library, the arms of that structure, the nodes of that frame; one chosen opens or is selected, as a click in
  `Project` or on the canvas does. With nothing selected, the line ends at the function; with several nodes or a wire,
  at the frame that holds them. The tab of a type has the library and the type.
- **Back and Forward** (Alt+Left, Alt+Right, and the arrows of the top bar, section 2) go through the jumps that took
  the user from a function to another, and the function and the selection where each started: a double click on a
  call, "Go to definition" (F12, section 7), a function chosen with Ctrl+P (section 5), a click in `Problems`, a
  function chosen from the list of a breadcrumb. A click on the title of a tab, Ctrl+Tab, or a node chosen in the same
  function, is not a jump. A jump back to a tab that was closed opens its function again; the history follows a
  rename, as the tabs do, and skips a function that no longer exists. It is kept for the session, never written. On
  the web, where the browser keeps these keys, the arrows of the top bar remain. On the canvas, these keys extended
  the selection upstream and downstream: that moves to Shift+Alt+Left and Shift+Alt+Right (notation 2.6).
- **Keys are shown for the platform**: ⇧⌘P on macOS, Ctrl+Shift+P elsewhere, in the menus, the command palette and
  the tooltips, from the one description of the keys (`craft-keymap`; notation 2.6, Cmd for Ctrl and Option for Alt).

Close is `view.close_function`, Close Others `view.close_others`, Close to the Right `view.close_to_the_right`, Close
All `view.close_all` ([commands.md](commands.md) 6.7). Back, Forward and the choice of a part of the breadcrumbs are
added to 6.7 as commands when they are built.

**The × of a tab** (#278): a tab of a function or of a type has a × that closes it, as Ctrl+W does; a middle click on
its title closes it too. A docked panel has none: `View` hides it. A panel in a floating window keeps one, as its
window does.

**The order of the tabs** is the order the user sees: a tab opened goes last, a preview takes the place of the
preview before it, and a tab dragged along the strip moves there (`view.move_tab`). With the tabs split in two groups,
the order reads the first group, then the second; a tab opened goes last of the group it opens in, and a tab keeps its
group when a command moves it. "To the right" and "the next tab" follow this order.

**The tab of a type** (#360) shows the `.lct` of one type, named after the type, in the view `Type` or the view `Text`:
no `Diagram`, no `Block`, no split. It opens as a function opens: from its line in `Project` (a single click as a
preview, a double click to keep it), from `labcraft FILE.lct` (cli.md 8), from "Go to definition" on a type (section 7),
from a problem of its file in `Problems`, and once "New type" has written it. It detaches into a window of its own and
docks back as the tab of a function does (section 9; decision of the owner, 2026-11-28), and follows `type.rename`. The
commands of the window name it by its `file` (`view.show_file`, commands.md 6.7). The form of a type (#277) is the view
`Type` of the same tab (below). The views a tab offers, with their icons, come from a registry of `kit-shell`, "kind of
file → its views" (section 11), which the IDE fills with the views the session gives each kind (`view.set_view` refuses
another): a `.lcf` has those of the table below, a `.lct` has `Text`, and from 0.8.0 `Type`, the default. A `.lct` that
does not read still opens, on its text and its errors, named after its file.

The **views** of a tab are the parts of its file, each its own way:

| View | Shows and edits | M1 |
|---|---|---|
| `Diagram` | The body of the function and its `layout` (the canvas, notation 2) | Yes, the default |
| `Text` | The whole file (section 7) | Yes |
| `Block` | What a caller sees: the `terminals`, `outline` and `icon` sections and the band (spec 11.1 to 11.4) | Yes: the block enlarged and at its real size, its terminals and its edges dragged, its outline, band, size and colours chosen beside it. Drawing the icon by hand comes later |
| `Panel` | The front panel of the function (D-06): its elements, their places and their values (below) | No: from 0.6.0 |

**Split** shows two views of one function side by side, each with its own scroll: `Text` and `Diagram`, `Text` and
`Block`, and from 0.6.0 `Panel` and `Diagram` or `Panel` and `Text`. A change in one is in the other as soon as the text reads (commands.md 9.1). `Text` with `Block` is how a
developer writes an icon or an outline in M1: the block redraws at real size and enlarged while they type, with the
warnings of `check` under the text. The line between the two views is dragged to give one more room than the other, and
a double-click on it gives back the halves (#627); each view keeps at least 160 pixels of width *(proposed)*, and a tab
too narrow for both gives each half. Where it stands is view state of the tab (`view.set_view` with `divider`), kept
with its split: a tab that leaves its split, for one view or another split, comes back to it at halves.

**The view `Block`** (decisions of the owner, 2026-11-20) shows the block of the function as a call to it from another
library draws it, each input unwired and a variadic parameter with one value: enlarged, at the largest whole zoom up to 8
that its room holds; under it, at its real size in the light theme and in the dark one, side by side; then the warnings of
`check` on the block (spec 11.1 to 11.4), of its file and of the manifest of its library. On the enlarged block, a drag on
a terminal moves it onto a free place of a side, as Alt+drag does on a call (notation 2.4), and a drag of the right edge,
the bottom edge or their corner changes `top`, `left` or both, a place at a time, and stops at the least size that holds
its terminals: every line of the section still applies, and the left and right sides hold the terminals that no line
places, which a smaller block would grow back to hold (spec 11.2). Escape during a drag puts it back. Beside it:

- the outline: the one of the mask of its library, or the ordinary block without one; the ordinary block under a mask
  that gives an outline (`template block`); the D (`template d`); the D of the primitives, Primitive (`template
  primitive`). An outline drawn by its points is shown, and changed in
  `Text`;
- the band: the mask's, `hidden`, `inside` or `above`; none for a function of the root library or of a library of
  primitives (spec 11.2);
- `top` and `left`, a field each, and "Auto", which removes the size;
- `color`, `fill` and `stroke`: a swatch that opens a picker, written when the picker closes; "None" removes the line,
  "Follow the mask" when the mask gives that colour;
- "Reset the block" (`block.reset`).

A value that the function does not write and the mask of its library gives is marked, with the name of the library.
Each change is one command of [commands.md](commands.md) 9.4, one step of undo: the view has no command of its own. A
function that the project does not hold, or an `extern`, is shown read only, with a line that says why.

**A function that no longer draws** (decisions of the owner, 2026-11-06 and 2026-11-24): when its file holds an error
that the drawing cannot get past (a value that nothing names, a name that a library takes…), the view `Diagram` keeps
its last drawing ([architecture.md](architecture.md), the window), dimmed and read only, as the diagram of a text that
does not parse ([commands.md](commands.md) 9.1): it is no longer the file, so what acts on it does not edit the function,
neither a gesture on the canvas nor a command of a menu, a key or the inspector on what it shows; a command that names the
file, typed in the command palette or sent by an agent, still edits it, as any file with errors ([commands.md](commands.md)
9.2). A band across the top of the canvas, over the
drawing, tinted with the colour of errors and a line of that colour under it, says "Not drawn since the last change",
then the code, the place and the message of the first error of the file; "Show in Problems", at its end, brings the panel
`Problems` forward. The band goes, and the drawing comes back, as soon as the function draws again. A change of
appearance (`appearance.block_fill`, `appearance.color_by_type`, the colours of the libraries, [commands.md](commands.md)
9.7) reaches the drawing kept: it is drawn again in it, from the folder as it was when the function last drew (decision
of the owner, 2026-11-25). A function that has
never drawn has no drawing to keep: its frame shows its name and lists its diagnostics instead.

**The view `Panel`** (0.6.0; decisions of the owner, 2026-11-28 and 2026-12-03) shows the front panel of the function:
each element of its `panel` section drawn by its kind (spec 10), with its label, at its place of `layout` or placed
automatically (spec 11.5), on a ground of its own, with no grid shown. The panel has the size of its elements; a view
larger than it shows it at its top-left corner, at that size, and a smaller one scrolls: nothing is scaled. The
containers that a window resized will rearrange (a grid, a stack, tabs) come after 0.6.0. A function that does not draw
still shows its panel, what its file declares now, even an empty one; the panel is not the drawing kept, so the view
and the `Inspector` edit it as usual, the field `default` of a control that shows an input giving the default of that
input in the file, and the `Palette` lists the kinds; an element added removes the error that named it (`LC2010`, a
`ui.get`, a `ui.set` or an element argument naming an element that the panel lacks), and the diagram comes back once the
function draws again. Only a function with no panel to show, whose file `check` cannot read, says "This function is not
drawn now: see Problems", as the diagram does, and a bug of the tool that leaves the view without its panel says "This
function has no panel to show now: see Problems", as the view `Block` does: never "Drawing…" for good (decision of the
owner, 2026-12-07, #611).

- **Outside a run, the view edits.** An element is dragged from the `Palette`, which in this view lists the kinds of
  spec 10, each as a control and as an indicator where the kind is both (`panel.add`, its name typed in place as the
  name of a node is); a kind that shows several types is written as it is, and `check` says `LC5010` until a `ui.set`,
  a `default:` or the element parameter it is passed to gives it its type, which a `ui.get` never does (spec 10; decision
  of the owner, 2026-12-05). A click selects an element, a drag
  moves it and fixes it on the grid of 8 (`panel.move`), its handles resize it (`panel.resize`), Delete removes the
  selection (`panel.delete`), and the keys of the selection and of the move are those of the canvas (notation 2.6). A
  drop, a move, a resize, a delete, a change of kind or "Remove the fixed position" also fixes the free elements exactly
  where they are, in the same step: nothing jumps but what the gesture moves (spec 11.5). The `Inspector` shows the element selected: its name (`panel.rename`),
  its kind among those that show its type and its direction (`panel.set_kind`): every kind of its direction when its
  type is not known (`LC5010`) or comes from its kind alone (spec 10), and its own kind even when that kind does not
  show its type (`LC5011`), so the field says what the file writes (decisions of the owner, 2026-12-05); its label and
  the arguments of its kind, each a field (`panel.set_argument`; `mode:` a list of the three words), its place and its size, with "Remove the
  fixed position" (`panel.free`). The field `default` of a control that shows an input is the default of that input,
  which it changes (`signature.set_default`): spec 10 refuses a `default:` there (`LC5012`). A starting value is its
  `default:`, or the default of its input in the signature:
  the file is the truth, and a value typed into a control outside a run is not kept. Each change is one command of
  [commands.md](commands.md) 9.9 and one step of the one history of the project, which holds the steps of the diagram
  too, in the order they were made: Ctrl+Z undoes the last, whichever view made it.
- **During a run, the view operates.** The elements show the values of the run as they come (`run.panel`, commands.md
  9.9), each at most once per frame of the window, the last value set; a `chart` keeps its history until the next run,
  which clears it when it starts. A control is operated as a user expects: a click on a `button` presses it (held, it
  is pressed until the pointer is released, for a `held` or a `released` button), a `switch` flips, a `numeric` or a
  `text_box` takes its value when it is entered (Enter, or the focus that leaves it): entering its field, by Tab or a
  click, selects the value shown, all of it (the text its `format:` writes when that is its value in decimal, otherwise
  its value as the language writes it, `5` for `101` shown with `b`, and nothing for a value cut by its report), so that
  what is typed takes its place, and a click in the field or ← and
  → place the caret to correct one character of it, the keys of a text field working there as elsewhere in the
  window (notation 2.6); a field left as it was sends nothing, Escape cancels what is typed, and a `numeric` left empty
  sends nothing (decision of the owner, 2026-12-07, #614);
  a number typed alone into a `numeric` whose type has a unit, `inf`, `-inf` and `nan` included, takes the unit the
  control shows, the one its `format:` names, else the one of its type, a `duration` in seconds, whether it shows a value
  yet or not (`5` in `numeric(default: 5 V, format: ".2 V")` is 5 V, and 5 mV with `format: ".2 mV"`; an integer shown at
  another scale takes it too, `5` in an `i32[mV]` with `format: ".1 V"` being 5 V, which the run refuses as it refuses
  `5 V` typed), a number typed with a unit is sent as typed, the run converting one of the same dimension (`500 mV` is
  0.5 V) and refusing one of another dimension, and a `numeric` whose type has no unit sends the number as typed
  (decisions of the owner, 2026-12-07, #610);
  a number and its unit typed into a control may leave out the space between them (`6V`, `500mV`), and the case of the
  symbol of the unit does not matter, its prefix being kept as typed: a name the language has wins (`6 S` siemens, `6 s`
  seconds, `2 MV` megavolts), another one is the one unit it spells, the case of its symbol aside (`6v` is 6 V,
  `500 mv` 500 mV, `6 HZ` 6 Hz), and one that spells two is refused with a message that names them (`pa`, `Pa` or `pA`);
  only a value typed into a control is read so, the language, `--set`, `--args` and `run.set_element` reading a unit as
  written (decision of the owner, 2026-12-07, #610);
  a `dropdown` opens its list under it on a click, Space or Enter, over the rest of the panel (or over it, where the
  window has more room there), and sends the variant clicked, or the one the arrows light when Enter or Space is pressed;
  Escape, a press elsewhere, or the focus that leaves it, closes the list and sends nothing, and a press on another
  control also operates it, as it would with no list open;
  Space or Enter on a `button` presses it as the pointer does; each is `run.set_element`, as an agent does it. An indicator is never edited. Editing waits for the end of the run, and the
  values stay shown after it, until the next run or a change of the file.
- **The panel is live without `Record values`**: the values come from the run, not from its trace, which only
  `Record values` writes. Only a run in real time can be operated while it goes ([commands.md](commands.md) 6.4): the
  clock is the toggle of the toolbar (section 3), which always wins (#578; decision of the owner, 2026-12-06, which
  replaces that of 2026-12-05 to run in real time a function that reads its panel live). On the simulated clock, a
  function that reads one of its elements live (`ui.get` of a control that is no input, or from 0.7.0 an arm of `events` that hears one) or passes one to an element
  parameter (spec 10.1) runs, and its controls cannot be operated while it goes: the hover of the toggle says so.
- **Only the panel of the function run**, the top-level function: a subfunction shows its own panel when its tab shows
  it, at rest; the panels of the calls of a run come with the debugger (M5).
- **Keys and accessibility.** Each element is an element of the AccessKit tree, with a role from its kind (a button, a
  switch, a spin button for a `numeric` control, a text field, a combo box for a `dropdown` control, which says whether
  its list is open, a label for an indicator, a status for a `led` and an `error`, which says the whole error as
  `string.format` writes it, an image for a `chart` or a `graph`, with the last value of a `chart` and how many curves
  and points a `graph` draws) and the name of its label. Tab goes through the controls in the order of their places, top to bottom then left to right;
  Space presses a `button` and flips a `switch`; ↑ and ↓
  change a `numeric` by its last digit shown while its field holds the value shown, ← and → placing the caret, and the
  arrows change a `dropdown` by a variant (one with no variant yet goes to the first
  with ↓ and to the last with ↑). In the view that edits, Tab goes through the
  elements and the arrows move the selection, as on the canvas.
- **On the web**, the view shows and edits the panel; the page has no run that lasts yet (M10, #599), so it shows no value of a run.

The view of each tab, and its split, are view state (spec 11): kept for the user, never in the file.

**The toolbar of a tab**, one thin line above its views, with a margin around its buttons while the canvas under it has
none: the views first, as a group of icons of which one is on (a
mode, the name of each on hover), and in that group two toggles of a split, `Text | Diagram` and `Panel | Diagram`
(#626), the second the icon of the first with a knob in its left half. The first is lit while the tab shows the text
beside another view, the second while it shows the panel beside the diagram, and the icons of the views are then unlit;
a click shows the split (`view.set_view` with `view: text` or `view: panel`, and `split: diagram`), a click on it lit
goes back to the diagram alone; then, apart, the run of the function: `Run` (F5), which runs it with `run.start` and
follows the run to its end, and `Abort` (Shift+F5), `run.abort`; one run at a time, as the session has (commands.md 4).
`Run` gives no arguments yet: it is greyed for a function with an input that has no default, its hover naming the
input (`LC8103`, cli.md 6.6), and for a function declared `extern`, which has no body to run (`LC8113`, cli.md 6.6). The `Run` panel says the run going, how it ended and its outputs. `Record values`, a toggle kept in the settings of the
user and off by default, makes a run write its trace (`trace: file`, commands.md 6.4), whose values show on the wires
(notation 6.1); off, a run writes none. `Real time`, a toggle with a clock and a short text that says its state
(`Real time` or `Simulated`), kept in the settings of the user (`run.real_time`) and on by default, is the clock of a
run of the window (#578; decisions of the owner, 2026-12-06): on, `run.start` has `mode: "real_time"`, and a wait lasts
as long as it says; off, the simulated clock, on which a wait costs nothing. It belongs to the run, its subfunctions
included, and nothing of it is written in the file; it is the command `ide.real_time`, and `Run > Real time` in the
menu. The window's own: `run.start` keeps `deterministic` as its default, for agents, the command line and the corpora,
which stay reproducible; the operator window runs in real time whatever it says (section 9). `Pause`, `Breakpoint`
and `Watch` follow, planned (M5, section 6).
Then the actions on the function shown: `Fit` in M1 step 1, then arranging, detaching (section 9) and the tools of
editing as their steps bring them. Then the `Inspector` toggle, the same in a tab and in a detached window (with the bars of icons, only in a detached
window, section 2, proposed): in a tab it
shows or hides the `Inspector` panel of the window of the project (`view.toggle_panel`), in a detached window its own
inspector (section 9). After a run that wrote no trace, the `Run` panel says so, and says that a trace still shown, with
the values on the wires, is of an earlier run. The zoom stays in the status bar. On the web, where runs cannot go (D-22), `Run` is
greyed and says why.

**The view `Type`** (0.8.0, #277; decisions of the owner, 2026-12-16) edits a `.lct` as a form, in the tab of the type,
beside `Text`. A type opens on it; the toggle `Type | Text` keeps its last choice for each file open. A `.lct` that does
not read opens on `Text`.

- **The head** shows `struct`, `enum` or `alias`, and the documentation of the type, a field (`type.set_doc`).
- **A struct** is a table, a line per field: `Name`, `Type`, `Unit`, `Used`. A click on a cell changes it: a field in
  place for the name (`type.rename_member`), the list of types of notation 2.6, "Type…", for the type and for the unit
  (`type.set_member`). "Add field" below the last line asks for a name, then a type (`type.add_member`).
- **An enumeration** has `Variant`, `Value`, the types of the values that the variant holds, and `Used`, with "Add
  variant".
- **An alias** is one picker of type (`type.set_alias`).
- **Order.** The grip at the head of a line drags it (`type.move_member`); Delete removes the line selected
  (`type.remove_member`). The context menu of a line has both, "Move up", "Move down" and "Remove", with their keys.
- **`Used`** counts the uses in the project (`type.uses`), and says `new` for a member that nothing uses yet. A click on
  it lists the nodes; a click on one opens its function and selects it.
- **A change that breaks uses** is done at once, without a dialog: the column said how many there are, the status bar says
  what broke ("Removed `low`: 2 uses are now unknown. Ctrl+Z puts it back."), `Problems` lists it, and undo puts it back.
  A rename breaks nothing, since every use follows.
- **A type of a shipped library** shows in the same view, read only.

## 4. The panels

- **`Project`**: the tree of the folder, the files of each library under it, each line with its icon (a folder, a
  file of code, a function with the icon of the view `Diagram`); a function that does not draw shows the number of
  its errors, its icon in the colour of its text. The tree hangs from a root line named after the folder of the
  project, with the icon of a folder and its whole path on hover (its name on the web, section 12), open by default,
  which holds the functions, the types and the folders of the project (#362). After it, outside it, a group line
  **Shipped libraries** *(proposed)*, closed by default, holds every shipped library, whether the project uses it or not,
  as `Palette` lists them: a line each (`core`, `visa`, `scpi`…), closed by default too, and in it its functions, then
  its types (`type Address`), each with its help on hover, its signature and its documentation, which `Inspector` shows too once its tab is
  open (decisions of the owner, 2026-12-11, #697). They are read only: a click opens the function or the type in its tab,
  as one of the project opens (`view.show_function`, `view.show_file`), read only with the line that says why (section
  3); the right click has only Open and Open in a window, each a command, and nothing that writes. A function of a
  primitive library (`core`, `string`…) has no file to open: its line gives its help on hover, and no click opens it. A file
  opened in a detached window says so. The types of a folder follow its functions, a line each
  (`type Step`), its file on hover. Right click: new function, new type, rename, delete, open in a window, each a
  command. "New function" opens a field in place in the tree, in the folder clicked, at the root of the project from
  the root line or the room under the tree; Enter writes the function (`function.create`) and opens it. "New
  type" opens a field for its name, then one of several lines for its definition (`struct { … }`, `enum { … }`, or a type
  of the language); Ctrl+Enter or "Create" writes it (`type.create`), and "Pick a type…" makes it an alias of a type of
  the list of notation 2.4. "Rename", or F2 on a line, opens a field in place on it: Enter renames the function or the
  type and its file (`function.rename`, `type.rename`), and a tab or a window that shows the function follows it
  (decisions of the owner, 2026-11-19). A click on a type opens it in its tab (section 3), as a function opens.
  *(proposed)* (decisions of the owner, 2026-11-30, #445): a filter field on top, as `Palette` has, keeps the lines
  whose name holds what is typed and the folders that hold one; the right click of a function gains "Run", which
  opens it and runs it as `Run` of its tab does (section 3), greyed when that one is (an input with no default, the
  web); a type has none.
- **`Palette`**: the functions the project can call, grouped by library, with a search field on top that searches as
  quick insertion does (notation 2.6), which filters both its views alike. A function dragged onto the canvas, from
  either view, is a node added there (`node.add`). Two views of the same functions, chosen in a menu … after the search
  field and kept for the user with the state of the window (decisions of the owner, 2026-11-30, #445, #541): **blocks
  and names**, the default, a grid of each function drawn as its call draws it (its outline, its icon, its band), about
  1.25 times its size on the canvas *(proposed)*, its name under it, grouped by library as the list is, the name
  without its library under the title of the group (`add` under `core`) and the call in a search (`core.add`), a box of
  the size of a block of a primitive until its block comes (decisions of the owner, 2026-12-06); a type, or a function
  that gives no block, is a neutral box with its name, for good (decision of the owner, 2026-12-07); and **list**, the
  lines of today. *(proposed)* (#445): a third, **blocks only**, the same grid, tighter, the name on hover. From 0.6.0, when the view that has the
  focus is `Panel`, the palette lists the kinds of the elements instead (section 3), as a grid in two groups, Controls
  then Indicators, each kind drawn as it is on the panel at its least size, its name under it, or as a list of their
  names, chosen in the menu … after its title and kept for the user (decisions of the owner, 2026-12-04 and 2026-12-05, #513).
  From 0.8.0, the structures are its first group, `Structures`, open: five tiles, `match`, `handle`, `for`, `loop` and
  `events`, each with its mark. A click on one takes it as a tool, whose two points draw it on the canvas; a drag places
  it at its default size (notation 2.7; decisions of the owner, 2026-12-16).
- **`Git`** *(proposed)* (decision of the owner, 2026-11-30, #445): the branch, the files changed and the commit, from
  the activity bar (section 2). Later, the diff of a function drawn: its two diagrams, what changed marked, which the
  text of a `.lcf` makes possible; its own issue when it comes. A folder that is not in a repository shows a line that
  says so; on the web, which holds the project in memory (section 12), the view is not there.
- **`Inspector`**: what the selection is (decision of the owner, 2026-11-14):
  - one node: its function, its signature, its documentation, the help of each parameter, its values of the last run,
    whether it is fixed, with "Remove the fixed position"; the name of the value it gives is a field, "Node"
    (`value.rename`), and the node stays selected by its new name; a node that gives several has a field for each, under
    the name of its output. The name of an output of the function is not edited there, since `signature.rename` changes
    it, nor is a label (decision of the owner, 2026-12-20, #741);
  - one wire: its type, its source and its destination, its value of the last run, its `via` line;
  - one terminal of the frame: its name, its type, its default, each a field (`signature.rename`,
    `signature.set_type`, `signature.set_default`), whether it is fixed and its height on its edge (`terminal.move`),
    with "Remove the fixed position" when it is, and "Remove" (`signature.remove`). An input has a field "Kind",
    Value or Element (spec 10.1): `signature.set_type` with `element T` or `T`, the type kept; an input with a default
    loses it in the same step, `signature.set_default` with `null` first in one `commands.batch`, since an element
    parameter has none; an element parameter shows no default, and the type chosen in the list keeps `element`
    (decisions of the owner, 2026-12-05, #525);
  - nothing: the function itself, with its signature, its documentation, its icon and its `frame size`; its
    documentation is a field (`function.set_doc`), and "Add input" and "Add output" under the signature take a name and,
    for an input, a default, then the type from the list of types of notation 2.4 (`signature.add`), which opens on the
    type of the default (notation 2.6); the type of a terminal is chosen from that list too (decisions of the owner,
    2026-11-19);
  - several: how many, and the actions they share.

  A field changed in the inspector calls the command of the same gesture, and is one step of the history.
- **`Problems`**: the diagnostics of the project, by file, error first; a click opens the function and selects the
  node, or the line in the `Text` view. A filter by severity, and one for the function shown.
- **`Run`**: the run of the function shown, its status, its report and its trace (the bar of the viewer of M0v, as a
  panel), and the choice of the bench alone (#578; the clock is the toggle of the toolbar, section 3): a simulation
  file of the project or of `<labcraft>/`, or, from 0.5.0, **Real hardware**, which runs without a simulation file.
  Until the user chooses, the first simulation file of the project, or Real hardware when it has none, so that a
  project with a simulated bench never reaches the hardware by surprise (decision of the owner, 2026-12-06). In real
  time, real names reach the hardware ([io.md](io.md) 3 and 9), and a tinted line says so; on the simulated clock,
  Real hardware is the pure computation of a run with no simulation file, a real name giving `io.needs_real_time`,
  and the panel says No simulation. Where the host has no native library (the web), the bench with no file is said No
  simulation. From 0.5.0 it has a tab `Console`, with the lines the run writes with
  `console.write_line`, as they come, each with its time; a new run of the function starts it again ([io.md](io.md) 5).

## 5. The command palette

Ctrl+Shift+P, or F1, or a click on the field of the top bar (notation 2.6). It lists every command of the IDE, by its
label, with its key, searched as quick insertion searches; Enter runs it, and a command that needs parameters opens
them in a small form. Typed as an id followed by a JSON object, `node.add {"call": "core.ge"}`, it runs that command
with those parameters, and a badge says whether the object is valid before Enter. The commands that the user cannot
run now are listed, greyed, with the reason; the planned entries (section 6) are listed too.

**Ctrl+P** *(proposed)* (decisions of the owner, 2026-11-30 and 2026-12-01, #445) opens the same field, as one
palette whose first character chooses what it lists, as in VS Code. Ctrl+Shift+P, F1 and a click on the field of the
top bar open it with `>` typed, so that they still list the commands:

| Typed first | Lists | Enter |
|---|---|---|
| nothing | the functions and the types of the project and of its libraries, by their name or their file, the recent first | opens it in its tab, a jump (section 3) |
| `>` | the commands; `>` followed by an id and a JSON object runs that command, as this section says above | runs it, as this section says above |
| `@` | the nodes of the diagram shown, by their name, their label or the function they call | selects the node and brings it into view |
| `:` | a line of the `Text` view of the function shown, by its number | opens `Text` on that line |

Backspace over the first character goes back to the list of the project. Each list is searched as quick insertion
searches (notation 2.6).

## 6. Workspaces and what is planned

The **workspaces** of the top bar are the ways of working on the same project, history and selection; changing the
workspace changes the panels and the views offered, nothing else. They show as a group of buttons, as the views of a
tab: the current one on, the planned ones greyed, the hover of each says what it is; in a bar too narrow for them, a
selector with the list on a click. Each entry has a name, a state, one line on what
it does and, when it is planned, a link:

| Workspace | State in M1 | What it is |
|---|---|---|
| `Edit` | Current | Draw, wire and run functions; text and block side by side |
| `Panel` | Available from 0.6.0 | The front panel: a tab opens in the view `Panel`, beside `Diagram` in a split; the `Palette` lists the kinds of the elements and the `Inspector` shows the element selected (section 3) |
| `Debug` | Planned (M5) | Probes, breakpoints, step by step on the diagram |
| `Build` | Planned (M6) | A standalone executable, a library with a C ABI, a .NET facade |

Planned entries are also where they will be: `Run > Build` (M6), `Pause`,
`Breakpoint` and `Watch` in the toolbar of a tab and the `Run` menu (M5), the icon drawn
by hand in `Block`, and, with the bars of icons *(proposed)*, `Targets` (M6) and `Agent` (#445, section 2). A planned entry can never be chosen: a click opens a short card that says what it will
be and links to its theme in the roadmap or its issue, in the browser. The entries are **data**, a list shipped with
the IDE (id, label, line, state, milestone: its theme, link), not code per entry; an entry becomes Available in the release that
ships it. `Run > Real hardware` became one in 0.5.0 ([io.md](io.md) 9): it chooses, as the `Run` panel does (section 4),
to run on real instruments and devices instead of the simulator, and a second time gives back the simulation file chosen
last (with none, Real hardware stays); they are resources that a program touches, not a
target: "target" is kept for `Build` and deployment.

## 7. The text of a function

The `Text` view (the `Text` panel of commands.md 9.1 and of notation 2.6) edits the file as the developer writes it; when the text is written, and what happens to a text that
does not read, is in [commands.md](commands.md) 9.1. In M1 it has: the colours of the tokens of the language, from the
lexer of LabCraft itself, so that it never disagrees with `check`; the diagnostics underlined, with their message on
hover and in `Problems`; completion of names (functions, values, types, keywords of the section it is in) in a popup,
opened by typing or by Ctrl+Space, taken with Enter or Tab; the name under the pointer at rest (the signature of a
function, the type of a value) on hover; "Go to definition" (F12, or Ctrl+click, Cmd+click on a Mac), to the line that binds a
value or to the tab of a function or of a type of the project; "Format file" (Shift+Alt+F,
Cmd+Shift+F on a Mac, `file.format`) once the text typed is written; one
cursor; the keys of a text field (notation 2.6). Between two checks, the diagnostics underlined follow what is typed,
and the error of a text that does not parse is underlined and in `Problems` too.
Multiple cursors, folding and search come later.

It is a component of its own (section 11): a core with no egui (the text, the selection, the undo of the field,
and two traits, one that colours a line and one, the language service, that gives diagnostics, completions, hover and
definitions, in the types of `lsp-types`), and a thin layer of egui that paints it. Another IDE gives it its own
lexer and its own language service. Not chosen: the editor of VS Code (Monaco) or CodeMirror over the canvas, which
would add a second renderer, with its own focus, keys, fonts and popups, a web view on the desktop, and the
same work again in each IDE; tree-sitter, which would need a second grammar of the language beside the parser.

## 8. The agent attached to the IDE

The channel is that of [mcp.md](mcp.md) 1: on `127.0.0.1` only, a token for each launch in a file only the user can
read, a file that gives the port, so that `labcraft-cli mcp` finds the open window. It is open while the window is; with
the switch of AI off it refuses every agent. With several projects open, each has its channel. `labcraft-cli mcp` attaches to the
window whose project is its project, `--project DIR` or the current folder (mcp.md 1); when no window shows that
project, it starts headless, as in M0b, so that an agent never writes into a project other than the one it was started
on (decision of the owner, 2026-11-15), unless the user says so in a window, as follows.

- **A client started elsewhere** (decisions of the owner, 2026-11-28). A client with a window of its own may start the
  server in a folder of its own, not where the user works. When `mcp` starts with no `--project` in a folder that no
  window shows while windows show other projects, each of those windows asks, over whatever the user is doing, as the
  first connection asks: "CLIENT started in FOLDER. Work on PROJECT instead?", with **Work here** and **Leave it in
  FOLDER**, and a box that keeps the answer. Its buttons call the command of the window `agents.answer_project`
  ([commands.md](commands.md) 6.7). The first Work here takes the agent: the server attaches to that window, which
  asks next for the policy of that client on PROJECT, unless one is kept, and the other windows take their question
  away. Leave it takes the question of that window away; when every window has left it, or none answered in 60 s
  *(proposed)* from the moment the server asked, the server stays headless on its folder, and a Work here given later
  takes nothing and keeps nothing. Meanwhile the agent waits: `initialize` is answered at once, and its first call of
  a tool waits for the answer, whose result says on which project it works ([mcp.md](mcp.md) 1 and 4). Kept, a Work here answers the next start of that client in that folder without asking, while a window shows
  PROJECT and none shows FOLDER (`ai.projects`, commands.md 9.7); a Leave it is never kept. With no window open, with
  `--project`, or from a window whose switch of AI is off, nothing is asked.

- **The first connection of a client asks** (the one exception to D-18, decided by the owner on 2026-11-15). The
  window names the client and the project, and offers three policies, by the `effects` of each command
  (commands.md 1): **Ask** (a command with no effect runs; one with `files` or `run` waits for the user's answer),
  **Edits** (`files` runs; `run` asks), **All** (`files` and `run` run, on the simulator). `history.undo` and
  `history.redo` count as `files`. A question waits 60 s *(proposed)*; with no answer, the command is
  `agent.not_allowed`, and so is a connection refused or not answered. No policy reaches a real instrument: from 0.5.0,
  a run of the agent that opens a real endpoint or a file outside the project waits, and the window asks, endpoint by
  endpoint or folder by folder, For this run, Until the window closes, or Refuse; refused or not answered in 60 s
  *(proposed)*, the open gets `io.not_allowed`, an error of the run, not of the command ([io.md](io.md) 4). Those answers
  are never kept. Its buttons call the command of the window `agents.answer_consent` ([commands.md](commands.md) 6.7). The answer about the policy is
  kept, if the user wants, for that client and that project, in the settings of the user, never of the project
  (`ai.policies`, commands.md 9.7), keyed by the name the client gives (`clientInfo.name`), so that it answers the
  next connection of that client to that project without asking. The window asks when the client gives its name
  (`initialize`, which is answered at once); a call that comes before the answer waits for it, as long as the agent
  waits, and a question unanswered in time goes and is a refusal. A call on a run that the server answers at once
  (`run.status`, `run.abort`, `run.set_element`) never waits for the user: it runs on the agent's own run, or under
  **All**; otherwise it is refused. Refused, or not allowed by its policy, a command of the agent is
  `agent.not_allowed` (commands.md 3).
- **Its policy is the user's.** The settings of AI and of the agents (the switch, each policy) are refused to an
  agent, whatever its policy (`agent.not_allowed`); `settings.set` of another key is an edit.
- **What it sees.** Everything a command reads, and the state of the window: the function shown in each window, the
  view of each tab, the selection (`view.get_state`), so that "this node" means something. It never changes what the user
  sees: it does not select, scroll, zoom or switch tabs, and the `view.*` commands that would are refused to it
  (mcp.md 2).
- **What the user sees of it.** The pill of the top bar: no agent, or which one is connected, and its policy, or that
  its edit waits for the end of the user's gesture; a click opens its menu, which disconnects it or changes its policy
  for this connection, and keeps that policy for that client and that project when the user asks (decision of the
  owner, 2026-11-21). The menu calls the commands of the window `agents.disconnect` and `agents.set_policy`
  ([commands.md](commands.md) 6.7), which the command palette and a key call as well, and an agent never. Its edits go into the one history, signed with its name (commands.md 9.1, 9.5); the nodes and
  wires it touched are highlighted for 2 s *(proposed)*: a node new, changed or moved, a wire new or whose waypoints
  moved; an edit in a function that is not shown puts a dot on its tab, until it is shown; a short notice says what
  it did, for 8 s *(proposed)*, with Show, which shows the function and highlights again what it touched there if a
  window showed it, and Undo, which undoes that step while it is the last one.
- **One switch for AI**, in the settings (`ai.enabled`, commands.md 9.7), on by default: off, the agents attached are
  disconnected, and the window takes every trace of AI out of it, the pill and the notices included. The window still
  answers on its channel, to refuse: a `labcraft-cli mcp` started on its project then stops and says why, rather than
  edit the project from a session of its own (decision of the owner, 2026-11-21). The policies kept, and the projects
  kept for a client started elsewhere, are listed under it, each with what removes it.
- **Connect an AI agent**, in `Help` and on the start page, writes the entry of the server in the configuration of
  the MCP clients found on the computer, changing nothing else in those files, as `labcraft-cli mcp setup` does with
  the `labcraft-cli` installed beside the IDE ([mcp.md](mcp.md) 9). A dialog then says, a line for each client, what
  it did, and that the clients written must be restarted. It writes only when the user asks, never at a launch
  (decision of the owner, 2026-11-22). With the switch of AI off, it is not there.
- **Its files.** An agent reads and writes only the project of its window, as `labcraft-cli mcp --project DIR`.

A chat panel inside the window, and a visible pointer of the agent, are left for later (section 13).

## 9. Windows

- **One project per window.** `Open folder` and `New project` from a window that shows a project open another window.
  The windows of one project share its session.
- **Detached windows** (decision of the owner, 2026-11-15). A tab of a function, or of a type (section 3), can be
  detached into a window of the system, and docked back; the window of a type has its text, and `Dock`. That window has the views of its function, its own canvas and its own inspector, for its
  own selection; the menus stay in the window of the project, which keeps `Project`, `Palette`, `Problems` and `Run`.
  Ctrl+Z, in any window of the project, undoes the last step of the project. A layout where the window of the
  project holds only the panels and every function has its own window is a layout like the others, kept by the user.
- **A real window of the system** (decisions of the owner, 2026-11-30 and 2026-12-03, #185 and #463). A detached window
  has its place in the taskbar, minimizes and maximizes as the other windows of the desktop do, and has a bar of its
  own: the mark of LabCraft, the name of its function or of its type in the middle, and, where the desktop draws none,
  the buttons of the window. An empty part of the bar moves the window and a double click acts as the desktop says, as
  on the top bar (section 2). The window, not the dock, draws it: no tab strip, no title row of the dock over it.
- **A detached window, in use** (decisions of the owner, 2026-11-16). It holds one function: a tab dropped on it is
  refused. Its toolbar has the views, `Fit`, `Dock`, and two toggles: its inspector, on the right and shown until the
  user hides it, and the palette of functions, on the left and hidden until the user shows it. A tab is detached by
  `Detach` in its toolbar or its menu, by the command palette, or by dragging it out of the window, and docked again by
  `Dock` or by `view.reset_layout` (on the web, by dragging it back too); closing the window closes the tab. A detached
  window opens where the last one was, at its size, maximized when it was, a second screen included. The window that
  has focus is the one the keys, the command palette and the commands that take the function shown act on (`Fit`, `Actual size`, a
  view, Ctrl+W, a trace opened by hand); Ctrl+Z still undoes the last step of the project. `Problems` and `Run` follow
  that window; the inspector of the window of the project stays on its function. Each window shows the values of the last run of its function.
- **Every function in its window**, a mode that detaches every tab, the new ones too, is planned (#472): shown in the
  top bar, beside the button of the theme, since it changes the interface and not one function, and in `View`, with its
  card. *(proposed)* (decisions of the owner, 2026-11-30, #445): a setting of the user, off by default, a key of
  [commands.md](commands.md) 9.7 added when it is built.
- **With several windows** *(proposed)* (decisions of the owner, 2026-11-30 and 2026-12-01, #445): the agent stays with
  the window of the project (sections 2 and 8); each window, the window of the project included, has its own inspector,
  for its own selection. The history of Back and Forward (section 3) is the project's, one for all its windows: a jump
  made in a detached window opens the function as a double click does, and Back brings the window it came from to the
  front, or the window of the project when that one is closed.
- **`Panel` beside `Diagram`** (decision of the owner, 2026-11-30, #445; 0.6.0): the front panel of a function
  and its diagram, side by side, are a split of its tab, as `Text` and `Diagram` are (section 3), in a tab or in
  a detached window. Two windows to edit one function come only if users ask for them again.
- **The operator window** (0.6.0; decisions of the owner, 2026-11-28 and 2026-12-03): the panel of a function for
  the one who runs a test, a window of the run and not of a tab, so the rule above, which is about editing, does not
  forbid it. `View ▸ Operator window` (`view.operator_window`) opens it for the function of the tab shown, and the
  setting of the project `panel.operator_window` opens it with the project ([commands.md](commands.md) 9.9). It is a
  real window of the system, as a detached one; its bar has the mark of LabCraft and the name of the function, then
  `Run` and `Abort`, and under it the panel alone, as the view `Panel` draws it, at its size or scrolled, with no
  diagram, no menu, no palette and no editing: a click never selects nor moves. Before a run, the operator sets the
  controls: those that are inputs give the arguments of the run (an input with no default must be set before `Run`
  is enabled; one that has no element on the panel keeps `Run` greyed, and the bar names it), the others their value at its start (`set` at 0 s, commands.md 6.4). What was typed into a field is the operator's whatever ended the typing: `Run` takes it even when the click on `Run` is what ends it, and the field shows it during and after the run (#613). Text typed and not entered yet counts as set for `Run`, so an input with no default needs no Enter; a text the run cannot read is refused when `Run` starts, as it is when entered with Enter. `Run` runs the function in real
  time, whatever the toggle of the toolbar says (#578: an operator faces the bench), on the bench the `Run` panel of
  the window of the project chooses (a simulation file, or Real hardware, which the bar names): a run started there is started by the user, and asks no question ([io.md](io.md) 9). The Stop of a test
  is an element of its panel, which the program reads to end cleanly (spec 8.2); `Abort` comes after it, apart, and is
  `run.abort`. The values, the controls and the keys are those of the view `Panel` during a run, and a value typed
  before a run is read as there: a number typed alone into a `numeric` takes the unit it shows, and a value that the run
  would refuse, a unit of another dimension, is kept as typed and refused at `Run` (section 3; decisions of the owner,
  2026-12-07, #610). One operator window
  per project; closing it closes no tab and stops no run. On the web, it is a floating panel, with `Run` greyed.
  The values the operator sets are the window's, never written to the file (decisions of the owner, 2026-12-05):
  before a run a `numeric`, a `text_box`, a `switch` or a `dropdown` is set, and a `button` is operated only while a run
  goes; `Run` gives `run.start` the values of the controls as the window shows them, `panel` (commands.md 6.4), and the
  session splits them: a control that is an input gives its argument, another one set away from its starting value is set
  at 0 s. A `button` that is an input gives it released, as it is at rest, and never greys `Run`. After the run each control keeps its last value, the operator's or the run's, so that `Run`
  again runs with the same settings; the indicators start again empty with each run. Its keys are `Run` and `Abort`
  alone; it has no palette. The session holds it (`view.operator_window`, `view.close_operator_window`, commands.md
  6.5): it opens again only by the setting of the project, which only a project holds, at the place where the user left it.
- On the web there is one window of the browser: a detached tab becomes a panel floating in it.

## 10. Start, new and open

- **The start page** opens when the IDE starts with no folder, and from the house of the top bar: the recent projects
  (12 at most, *(proposed)*, a project that is no longer there marked "not found", the check made off the window
  thread), `New project`, `Open folder`, the examples, and the settings, the keys and `Connect an AI agent`.
- **`New project`** asks for a folder, makes it with a function `main` (`main.lcf`, `fn main() -> () {}`), and opens
  it with `main` shown. The root of a project needs no manifest (spec 1).
- **`Open folder`** opens any folder of `.lcf` files: the project is the folder (mcp.md 1).
- **A file opened from the system** (a double click on a `.lcf` or a `.lct` in the Explorer of Windows, or
  `labcraft FILE`) opens the nearest folder above it that a session opened once (it holds `.labcraft/`), else its own
  folder, and shows it in a tab that stays; a window that shows that project already shows it, and comes to the front
  ([cli.md](cli.md) 8).
- **An example** opens as a copy, in a folder the user chooses, never the files shipped with LabCraft; on the web, in
  memory (section 12).

## 11. Pieces for other IDEs

LabCraft will not be the only IDE of its kind. The pieces of the window that are not about LabCraft are crates of
their own in this repository, which depend on no crate of LabCraft (a rule that `cargo xtask layers` gains with
them), with their own
documentation, MIT OR Apache-2.0; when they are stable, they are offered to `craft-libs`:

- the text component (section 7): `kit-text`, with no UI toolkit, and `kit-text-egui`, which paints it;
- the shell of the window, `kit-shell`: the top bar, the workspaces with their planned entries, the start page,
  the command palette and its JSON form, the inspector as a list of fields, the settings view (the tabs of the
  stores, the rail, the row and the marker, section 2), and the kinds of file that open in a tab
  with their views ("kind of file → its views", `kit_shell::kinds`), which the IDE fills (#364);
- the docking and the detached windows come from `craft-ui` and `craft-window`, the bar of a detached window from
  `kit-shell`; the keys from `craft-keymap` and the
  Craft runtime, the menus from `craft-menu`, the settings from `craft-settings`.

The canvas stays LabCraft's (`editor`), embeddable in another Craft app (D-27). Whether these pieces become a UI kit of
their own is decided when a second IDE starts.

## 12. The web

The same window, written once for the desktop and the browser, replaces the two panels of the viewer of M0v. In M1 the
web page edits a project held in memory (the examples, or a folder dropped on it), which `Download` saves as a zip;
it has no agent attached, and a detached tab floats in the page (9). The settings of the user are kept in the
`localStorage` of the page, those of the project in its `.labcraft/config.toml`, in memory and in the zip. `Download`
(`File`, on the web only) saves `NAME.zip`, `NAME` being the name of the folder: every file the page holds but the
journal (the program files, `.labcraft/config.toml` and `.labcraft/.gitignore`, `.labcraft/recovery/` when there) and
its empty folders. A folder dropped on the page or chosen is read for its program files and its
`.labcraft/config.toml`, 1 MiB at most: a larger or unreadable one is left out, and the page says so; its other files
are not in the zip. A folder of more entries than a zip holds (65,534 files and empty folders) is refused when it
opens, and the page points to the desktop app. A zip dropped with no program file beside it is refused, and the
page says to unzip it first: the page opens a folder, not a zip. Opening a folder of the computer to write it in place (the File System
Access API, which only Chromium has) is not in M1 ([architecture.md](architecture.md), 12.9).

Its start page holds the project in memory (decision of the owner, 2026-11-16): an example opens as it is, with no
copy and nothing written on a disk; `New project` makes `main` in memory; `Open folder` chooses a folder, or one is
dropped on the page; no project is recent. The page holds one project: another replaces it, and when the project
changed (a file written, or a step in its history) the page asks first, as it does before it is left or reloaded; a
project saved by `Download` counts as unchanged until it changes again. The address names the folder and the function
shown.

## 13. Left for later

- The containers of the panel (a grid and a stack that follow the size of the window, tabs, a frame around a group,
  spec 11.5), a property of an element changed by the program, the kinds of a library, a value typed into a control
  kept as its default, an element dragged from the panel to the diagram as its `ui.get` or `ui.set`: theme M3, after
  0.6.0.
- Drawing the icon by hand in `Block`, with a throwaway HTML prototype first.
- A chat with the agent inside the window, over ACP, in the view `Agent` of the bar of icons on the right (section 2),
  and a visible pointer of the agent that acts out its commands.
- Trusting a project before a run that touches the world (#444).
- A view `Hardware`, the instruments and the ports of the project (resources, not targets), decided with 0.5.0.
- Keymap profiles (VS Code, JetBrains), a local history of the saves, a list of the features with their state.
- Multiple cursors, folding and search in the text; a language server for the editors of others, built on the same
  language service.
- Named layouts, and a layout per workspace.
