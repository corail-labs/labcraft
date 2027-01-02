# The window of the IDE

*What the window shows, where, and what the
agent attached to it sees and does. The canvas is in [visual-notation.md](visual-notation.md),
its gestures in [diagram-editing.md](diagram-editing.md) (sections 2.4 to 2.6), the editing commands in [commands.md](commands.md) (section 9), the server in
[mcp.md](mcp.md). A value marked (proposed) is settled after it has been tried in
the window. What is marked (planned) is decided and not built yet: the page says how it will be, beside what the window
does today, and the change that builds it takes the mark away. [roadmap.md](roadmap.md) says which release brings it.*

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
- **One name for one thing**. A command has one name, in the menus, the command palette, the hover of its icon and
  the context menus, with a capital on its first word alone (`Close others`); a longer sentence goes in its hover. In a submenu whose title says the rest, the name is shorter: `match…` in `Surround with ▸`, `Surround with match…`
  in the command palette. `Delete` takes the thing itself away; `Remove …` takes something off it, and says what (`Remove the constant`).
  Two icons say more than a name: that of the theme says the one a click gives (`Light theme`), and `Undo` says what it undoes.
- **What is planned is visible.** A big feature to come has a real panel at its place, marked Planned, which says what it
  will do and what can be done today, and leads to its issue on GitHub, with no date promised (section 6).
- **Readable at a glance.** The diagram keeps its colours (notation 8): whatever draws the panels, the canvas takes
  its colours from the table of tokens of the notation.

## 2. The window

```text
┌─────────────────────────────────────────────────────────────────────────────────────────┐
│ logo ⌂ File Edit View Go Run Help ↶ ↷ │       project — search       │ agent │◧ ⬓ ◨│ ⧉ ☼ ⚙ │
├───┬───────────┬───────────────────────────────────────────────────────┬─────────────┬───┤
│ ▤ │ Project ⋮ │ check_voltage × │ read_voltage ×                      │ Inspector ⋮ │ ⓘ │
│ ▦ │           │ toolbar of the tab                                    │             │ ☺ │
│ ⌕ │           │                                                       │             │ … │
│ ⬡ │           │                       canvas                          │             │   │
│ … │           │                                                       │             │   │
│   │           ├───────────────────────────────────────────────────────┤             │   │
│ ▷ │           │ Problems │ Run │ Console │ Debug                      │             │   │
│ ! │           │                                                       │             │   │
├───┴───────────┴───────────────────────────────────────────────────────┴─────────────┴───┤
│ file · saved │   a refusal, the gestures or the last step  │ Simulation │ colors │ zoom │
└─────────────────────────────────────────────────────────────────────────────────────────┘
```

In the drawing, `▤` is the icon of `Project`, `▦` of `Palette`, `⌕` of `Search`, `⬡` of `Build`, `▷` of `Run`, `!` of `Problems`, `ⓘ` of `Inspector` and `☺` of `Agent`;
`◧ ⬓ ◨` fold the three areas, and `⧉` is “Every function in its window” (section 9).

- **The top bar is the title bar**, 36 points high (32 for a bar that has a title alone: that of a detached window, and of the window
  as narrow as a column, section 9): the logo; a house that opens the start page; the menus `File`, `Edit`, `View`, `Go`, `Run`, `Help`; undo and redo;
  the arrows of Back and Forward (section 3); in the middle, the name of the folder of the project, in the field that opens the command palette
  (section 5), whose hover adds the whole path; on the right, the state of the agent (section 8), the version (then the button of a newer version,
  below), the button `Report a bug` (below), the settings, the buttons of the
  interface (three toggles that show or fold the left, the bottom and the right area, a sun or a moon that switches to
  the light or the dark theme, as in the other Craft apps, then the mode “Every function in its window” of section 9) and, where the desktop draws none, the buttons of the window. An empty part of the bar moves the window, a double click
  maximizes it. On macOS the menus are those of the system bar, and the bar leaves room for the buttons of the
  system; elsewhere they open from the bar, and the keys of the Craft runtime reach them as in the other Craft apps:
  F10 or Alt alone puts the focus on the bar, Alt and the access key of a menu opens it, Escape closes the menu open and nothing else,
  a submenu first, F6 moves between the regions
  of the window, Ctrl+F6 and Ctrl+Shift+F6 give the focus to the next or previous tool
  window of a window, or back to it (the Craft runtime). One description of the menus, as data, gives both (`craft-menu`). Who
  draws the frame: on Windows the IDE, as the other Craft apps and VS Code do (its buttons at the right end of the
  bar, its edges resize the window); on macOS the system, its title bar see-through over the top bar; elsewhere
  `craft-window` decides. `LABCRAFT_TITLEBAR=system` keeps the frame of the system, `=app` asks for the IDE's.
- **Left: what the user takes.** `Project` (the tree of the folder), `Palette` (the functions to place), `Search` (a text
  in the project, or the uses of a function, section 4), and `Build`, which is to come (section 6), one shown at a time.
- **Centre: the tabs of the functions**, each with its views (section 3).
- **Right: what is selected.** `Inspector` (section 4), and `Agent`, which is to come.
- **Bottom: what happens.** `Problems`, `Run`, `Console`, and `Debug`, which is to come, four tabs.
- **At the two sides, the bars of icons** (below), an icon for each view.
- **The status bar**: on the left, the file shown and whether it is written; in the middle, one thing at a time: a
  message ("The messages", below), the gestures under the pointer, or the last step of the history that is not undone and its author
  ([commands.md](commands.md) 9.1); on the right, in the `Text` view, the line and the column (`Line 21, column 13`); then, before color by type, where a
  run of the function shown would go, as the `Run` panel chooses it (section 4): `Simulation`, `No simulation` or
  `Real hardware` ([io.md](io.md) 9), the last only when the run would reach it, in real time, and only it tinted (the
  warning color of the theme); while an operator window is open (section 9), which runs in real time whatever the toggle
  of the toolbar says, the segment says `Real hardware`, tinted, as soon as that bench is chosen and reached, even on the
  simulated clock, and its hover says both: the operator window runs in real time and reaches the real instruments,
  while a run of this window, on the simulated clock, reaches none; when the operator window closes, `No simulation`
  comes back on the simulated clock (#605); a click shows the `Run` panel, brought forward if another tab hides it. It
  says nothing until the simulation files of the project are known, and `Simulation file gone` when the file chosen is gone; color by type
  (notation 4.3); the zoom, which a click opens on its menu: 400 %, 200 %, `100 %` (Ctrl+1), 50 %, 25 % and
  10 %, each beside its mark on a vertical slider at the left, then `Fit` (Ctrl+0). The slider goes from 5 % at the bottom to 400 %
  at the top, each doubling the same length; a drag zooms at once, as Up and Down do when it has the keyboard, and leaves the
  menu open, which a click on an entry closes. A drag sticks to 100 % close to its mark, and to no other. Each zooms around the centre of the view (notation 7), on the canvas of the
  window that has focus. Like Ctrl+wheel, they move the view only: no command of the program, no step of undo.
  The middle takes the room that the two sides leave, in the centre of the bar where it can: a text too long for it is
  cut, on one line, and its hover gives the whole of it; a refusal with no room for its text keeps its orange mark.
  `Save` (Ctrl+S, Cmd+S on macOS, and the command palette) writes no file and makes no step of undo: the middle of the
  status bar answers `Already written: every change is, as you make it` *(proposed)*, for 4 seconds *(proposed)*. A field in place that is open (notation 2.6), on the diagram, on the panel, for a name in `Project` or
  in the view `Type`, is entered first, as Enter enters it, or Ctrl+Enter one of several lines, and the status bar
  answers once it is written. It does not answer while a field holds what is not in the files (a name refused, a text of
  the `Inspector` that its field has not written yet), nor while a new terminal or a new alias waits for its type.
  In the view `Text`, a text typed that still waits for its pause ([commands.md](commands.md) 9.1) is written at once
  instead, as when the view loses the focus, and the status bar does not answer; a text that does not read keeps its
  banner. The web page has no `Save`: the browser takes Ctrl+S, and `Download` saves the project (section 12).
  With the pointer over a node, a wire or a terminal of the canvas, the middle of the status bar names the gestures that act on
  it, as `drag: move a segment · Alt+drag: branch · click: select · Shift+click: add · Ctrl+click: add` over a wire. With a modifier held, it keeps the gestures of that
  modifier, and the cursor takes the shape of what a drag would do: a cross for a branch, a hand for the end of a wire.
  A row shows only where its target in the table of gestures holds: `Ctrl+drag` on a wired terminal, `Alt+drag` on a
  terminal of a block or of the function. It says the modifier and the drags as the settings have them: `Shift+Alt` when that is the modifier, the two drags
  on a wire swapped when "drag on a wire" says so (commands.md 9.7). It says nothing while a gesture is under way, or on a diagram that is read only. The
  setting "hints in the status bar" (`view.gesture_hints`, on by default) hides it, for the user who knows the
  gestures. Keyboard shortcuts are not named there: the command palette and the shortcuts window list them.

**Exporting a diagram.** `File > Export the diagram…`, also in the command palette, writes the function shown in a PNG or an SVG file
(`diagram.export`, [commands.md](commands.md) 6.5): the whole function, whatever the zoom, with
no selection and no pin, and the settings of the canvas (color by type, the standard view and the rest of `appearance`). A dialog asks for the format, PNG the first time, and
the theme, light the first time, each the last one chosen after that, for `Every arm`, on each time it opens, without which each
`match`, `handle` and `events` has its tabs and the arm that the canvas shows, and for `Values of the last run`, on when the canvas shows them and greyed when it does not; then the
dialog of the system asks for the file, `<function>.png` or `<function>.svg`. With the values, the header of each loop says which iteration they are of, as `28/31`, the last one
too ([visual-notation.md](visual-notation.md) 6.1). The PNG is drawn from the SVG with Hack alone, so that it reads the same on every computer, and a
character that Hack lacks shows as a missing glyph. It has 2 pixels for a unit; past 16,384 pixels on a side or 64 million in all, the scale goes
down, and the status bar says so. The session writes the file, and the status bar says where it is, or why it could not be written. The entry is greyed, with its reason, when no function is shown, when the function does not draw
now, since its last drawing is not the file, and on the web page, which writes no file.

**The areas.** Each view is always at the place where the user left it (`craft-ui`, docking).

- **Three areas and the centre.** The left, the bottom and the right area hold the views, `Project`, `Palette`, `Search`,
  `Build`, `Inspector`, `Agent`, `Problems`, `Run`, `Console` and `Debug`; the centre holds the tabs of the functions and of the types, and the start page when
  the house opens it. A view can be dragged by its icon, its header or its tab from one area to another, and stays there;
  it never floats, never splits an area and never goes to the centre. Only a function or a type has a window of its own
  (section 9). An area that its last view leaves goes; a view dropped on the bar that serves the area, or `Move to ▸` in
  the menu of a view (`view.move_panel`), brings one back to it, at the size that the area had.
- **A thin line in the accent colour says where the keys go**: it is under the header of the view that has the keyboard,
  or under the tabs of the centre and of the bottom area.
- **The left and the right area show one view**, under a header: its name, and a menu ⋮ of its own actions, which a right
  click opens too: `Move to ▸` and `Fold`, after those of the view (section 4). The bottom area keeps its tabs, whose menu has
  `Move to ▸` and `Fold`. The actions that one click does have an icon in the header, before `+` and ⋮, while the pointer is on
  the panel or the panel has the keyboard. Their room is kept, so that nothing moves when they appear: a long name is cut before it.
- **An area folds**, and keeps its views, its size and the view it showed, for the next start too. In `View`, a view that
  the user does not see is shown, in front of the others, and its area unfolds; a view on the screen folds its area
  (`view.toggle_panel`). The toggles of the top bar do it for an area, whatever it shows (`view.toggle_area`); that of an
  area with no view is greyed, and its hover says how to bring one.
- **The centre** may be split in two groups of tabs, side by side or one above the other (section 3). It stays when its
  last tab closes or is detached, empty, and says how to open a function, with `New function…`, the command palette and the
  start page under it. A tab of a function released on an area goes back to its place: to give it a window, the user
  drags it out of the window, or releases it anywhere with Ctrl held, which works on the web too, or presses `Open in a window`.
  The empty part of a strip of tabs moves nothing.

`View > Appearance > Reset panels` brings back the layout above: the views, the areas and their sizes, none folded, every icon on its
bar, and every detached tab among the others. A layout kept by LabCraft 0.8 is converted when the window opens: each view goes to its area, a
floating one included; one that was hidden stands behind the others, and an area whose views were all hidden is folded. A view that a kept layout
does not know, since a later LabCraft brought it, is the last of its area, which opens folded when it held no other. An older
LabCraft that does not know a view of the layout kept opens on its own default layout; the other settings stay.

**The bars of icons.** One click shows a view and another folds it, as in the IDEs that the users of LabCraft know.

- **The bar on the left** has at its top the views of the left area, `Project`, `Palette`, `Search` and `Build`; at its
  bottom, those of the bottom area, `Run` and `Problems`. **The bar on the right** has those of the right area, `Inspector` and
  `Agent`. A click on an icon
  shows its view, and the icon of a view shown is highlighted; a click on that icon folds the area. A view moved to
  another area takes its icon to the place that serves it: the bar on the right for the right area, the top of the bar on
  the left for the left one, its bottom for the bottom one. A view may also be dropped on a bar, its area folded or empty:
  the upper half of the bar on the left is the left area's, its lower half the bottom one's. A bar stays, even with no
  icon. In a low window, the icons come closer, then get smaller, down to 24 points, so that those of the bottom do not go over those of the top. `Console` and `Debug` have no icon while they are in the bottom area, where their tabs are always beside that of `Run`;
  moved to the left or to the right, each has one as the others. The help has no icon: it is under the
  `Inspector`, and goes where it goes.
- **The badge of `Problems`** counts the errors of the project and the problems of LabCraft itself (section 4), and none
  shows when there is none. It is red, and orange when LabCraft alone has a problem.
- **Choosing the icons.** After the views of a bar, “…”, and a right click on the bar, open the list of its views,
  checked, to choose those that keep their icon (`view.toggle_icon`), and `Reset the bar`, which gives every icon back and
  moves nothing (`view.reset_bar`). A view taken off the bar stays in `View`, with its key, and in the command palette:
  shown from there, it has its icon, and in the bottom area its tab, as long as it is on the screen. The icon of
  `Git` (section 4) *(planned)* comes with it.
- **The colour** of the top bar, of the two bars and of the status bar is the background of the window, with no line under it nor at the edge
  of the bars: only the panels stand out of the background, by their colour, with no line around them and 6 points of the
  background between two of them. It is a token of the look, in each look and theme.
- **A narrow window.** Under 1,000 pixels of width, the areas fold and the field of the command palette becomes an icon.
  An area called back opens beside the canvas, never over it, one at a time: showing another folds the first. Wider
  again, the window shows the areas that were shown before, whatever was called back.
- **A top bar with no room for all of it** never covers itself. The field becomes an icon, then these leave
  one after the other: the version, the name of the IDE, `⧉` where it is greyed, Back and Forward, undo and redo, the three toggles, the agent, the house. Each has
  another way: a menu, a key or the command palette. The button of a newer version and that of a report never leave. With it, the version, then the name of the IDE leave
  and `Update to 0.10.0` becomes `Update` before the field becomes an icon, so that the name of the project stays; after the three
  toggles, `Update` becomes its icon alone. The logo, the menus, the search, the theme, the settings and the
  buttons of the window stay, with some empty bar to move the window.
- **Dialogs.** While a dialog is in front of a window, no key of the window runs a command, but Ctrl+Shift+P,
  which opens the command palette over the dialog, and Shift+F5 (`Abort`), which ends the run: the question of an agent
  comes up by itself, and the run may drive a real instrument. The palette in front gives the window its keys back, but F1.
  Behind a dialog, the palette runs no row and no form. A list open over the window (quick insertion, the types and
  the units, the arms to add, the fields, the values, the sources, the elements, the uses of a member of a type, the
  menu of the agents, the list of a `dropdown`) and the picker of a colour of the block take no key and no click while
  a dialog or the palette is in front of them: they stay open as they were, but the field of a search has the keyboard
  again only on a click, and the list of a `dropdown` then takes clicks alone. A dialog that comes up over a field
  writes nothing and sends nothing: a field in place of the canvas ([diagram-editing.md](diagram-editing.md) 2.6), a
  control of the view `Panel` during a run, the name of an element there, a field of the `Inspector`, of `Project` or
  of a type, and a size of a block. The field keeps its text, and once the dialog is closed it has the keyboard again,
  its cursor and its selection as they were: what ends its edit with no dialog then ends it. Another window that takes
  the focus ends no edit of these fields either: a text half typed stays there, not written. An edit of an agent waits
  meanwhile for a field in place of the canvas, the name of an element on the panel, a field of the `Inspector` or of
  `Project`, and a size of a block, as it does while this window has the focus ([commands.md](commands.md) 9.1); the
  fields of a type and the controls of the view `Panel` make no agent wait. The documentation of a type half typed is
  written when its tab closes or goes to another window, when its form is shown again after another tab, a file that did
  not read or changes of `Text` not written yet, and when LabCraft closes on the desktop, if the file still holds the
  one that the user started from. If not, it is not written, and the status bar of a window that stays says so. A list
  opened in front of the dialog, and in use when the dialog is closed, keeps the keyboard, and the edit of the field
  ends as on a click elsewhere; a field in place of the canvas, or that of a name in `Project` or on the panel, when
  what it wrote is then refused, has the keyboard once the list is closed; the canvas has it then when its field in place is closed too. Out of the canvas, a text left as it was takes the value that an agent writes meanwhile, one
  that the user changed stays, and a field goes away with what it names or describes. A size typed or a colour picked
  for the block goes away with its view: it is dropped, not written, once another view or another function is shown in
  its place; a click of the user that shows one is a click elsewhere, and writes it first. Meanwhile, `Save`, with the
  palette in front, enters the fields that it always enters. A click that opens a dialog is a click elsewhere too, and
  writes the field first. A structure held as the tool ([diagram-editing.md](diagram-editing.md) 2.7) stays held, but
  Tab to a button of the dialog gives it up; Enter places it once the dialog is closed. A field of a dialog has the keys
  of a text field, Ctrl+Z included. A detached window of the system (section 9) keeps its keys.
  *(planned)* The content of a dialog scrolls, and its buttons stay at the bottom, always in view (the piece is in
  `kit-shell`).

**The menus**. `View` keeps what the user turns on and off while working; what is set once is in `Settings`
(below), and every command stays in the command palette.

```text
View
  Command palette…
  ─────────
  Appearance ▸   Left area, Bottom area, Right area │ Dark theme │ Every function in its window, Dock all windows │ Reset panels
  Editor ▸       Diagram, Text, Block, Panel │ Text beside the diagram, Panel beside the diagram
  Canvas ▸       Values on the wires, Color wires by type, Standard view everywhere │ Fit, Actual size
  ─────────
  Project, Palette, Search, Inspector, Help
  ─────────
  Run, Console, Problems
  ─────────
  Build, Debug, Agent
  ─────────
  Operator window
```

- `Help` shows the help under the `Inspector`, which shows with it, or folds it (section 4). `Build`, `Debug` and `Agent` are the panels of section 6; with AI off
  (section 8), there is no `Agent`.
- `Editor ▸` lists the views of the tab shown: `Type` and `Text` for a type.
- **An entry with a state** shows it with a mark: an area shown, a view on the screen, the view of the tab, a setting that
  is on. An area with no view is greyed.
- **`Go`**, between `View` and `Run`: `Back` and `Forward` (section 3), and `Go to definition` (F12), of the call selected on the canvas (notation 2.6) or of the name
  at the cursor of the view `Text` (section 7), of the one that had the keyboard last when the tab shows both; then `Find every use` (Shift+F12), listed in `Search` (section 4);
  then `Next problem` (F8) and `Previous problem` (Shift+F8), of the function shown (section 4, `Problems`).
- **`Edit`** groups what is not for everything: `Select ▸` (`Select all`, and upstream and downstream), `Surround with ▸`
  (the five structures) and `Structure ▸` (`Add arm…`, `Add carry…`, `Add clause…`, `Continue on error`, `Parallel`). `Find…` (section 3) comes before `Format file`.
- **`Run`** has `Run` and `Abort`, what a run does (`Record values`, `Real time`), the traces, `Real hardware`, and `Build`,
  which shows the panel `Build` (section 6) and never folds it.
- **`Help`** has the three help pages of the start page first (section 10), which open in the browser, then
  `Help for this panel` (F1, section 4), then `Report a bug…` ("A report", below).

**The keys of the window**, those of VS Code, defaults that the user changes as any other
([diagram-editing.md](diagram-editing.md) 2.6):

| Key | Does |
|---|---|
| Ctrl+B | Shows or folds the left area |
| Ctrl+J | Shows or folds the bottom area |
| Ctrl+Alt+B | Shows or folds the right area |
| Ctrl+Shift+E | Shows `Project` |
| Ctrl+Shift+M | Shows `Problems` |
| Ctrl+F | `Find…`: a text in the function shown, on its diagram or in its text (section 3) |
| Ctrl+Shift+F | Shows `Search` (section 4) and gives its field the keyboard, with what it holds selected |
| F1 | Shows the help of what is selected, or of what the pointer is on in a panel, with the keyboard, or gives the keyboard back (section 4) |

On the web, a key that the browser keeps for itself leaves the icon, the toggle and the menu: Ctrl+F there is the search of the browser.

Where the window shows a key, each of its keys has its own cap (`Ctrl` + `Shift` + `P`): in the field of the command
palette, the status bar, the hovers and the panels. The menus and the context menus keep it as a text.

**The messages.** A message never moves the canvas and never pops up over it.

- **The middle of the status bar** says one thing at a time, the first of: why a command or a gesture has just been
  refused, with an orange mark, or, with none, a tip on the gesture just made, or the step that an undo made in a window has
  just undone and its author (`Undone: Delete nodes · user`); the gestures that act on what is under the
  pointer (the hints, above); the last step of the history that is not undone and its author, none when nothing is left to undo. A message stays 8 seconds, and as long as the
  pointer is over it. A new one takes its place, and so does the next gesture done or undone: what was refused is past.
  A refusal also goes as soon as the user runs another command of the window that works, or goes to another function; a
  message that says a result, such as the end of a run or a file written, keeps its time.
  With detached windows (section 9), a message shows only in the window where the gesture was made, or in that of the
  project once that window is closed or minimized; the last step shows in each. What LabCraft does outside the project (open
  another one, or a file of the computer) and cannot do is said in the window of the project.
- **A run that fails** (an error, a fault, a run refused) says so there too, and in the panel `Run`; a click on the
  message shows the panel, on the function of that run. Its 8 seconds start when the user next moves the pointer or presses a key in that window, since
  they may be away. The window where the run was started says it, and that of
  the project for the operator window. A run that ends well says so in the same way (`Run projectile: Ended in 9 ms`, with no
  mark) when the user does not see its end in the panel `Run`: its area is folded or shows `Console`, another
  function is shown by then, or the run was started in a detached window. One that ends well and lost an error (section 4) always says it, with the orange mark and the
  first of them (`Run main: Ended in 4 ms, but text lost an error: file.not_found: …`), and a click goes to the node that lost it. A run that is aborted says nothing there, nor does one that ends well and lost nothing while the operator window that started it is open, which has it beside its `Run`. A click in a detached window also brings the window of the project, which
  has the panel, to the front; so does `Show in Problems` (section 3).
- **A problem of LabCraft that lasts** is a line at the top of `Problems`, under the name LabCraft, with what it can
  offer, until it is solved: the settings of the user that cannot be read or written, and a file of `--style` that is
  refused or whose colours lack contrast (`Open the file`, in the editor of the system); a text that did not read and was
  kept (`Show the text`, on the view `Text` that offers it back); a folder that cannot be watched, or no agent that can
  attach while AI is on; the settings of the project that do not read (`Open the file` on the desktop); the `config.toml` of
  the window that LabCraft will not write, with the reason (a folder that cannot be written, a file of a later version), while
  the window is open. The settings of the user and of the project are read again when the user comes back to LabCraft
  ([commands.md](commands.md) 9.7). With no project open, the start page says what is wrong with the settings and with that file.
- **What the window lost with its `config.toml`** is said once, when it opens: the new name of a file that does not read as
  TOML, which is moved aside, or the values that went back to their defaults. The start page says it, or the middle of the
  status bar once the project that the window opens on is there.
- **The readers of the screen** announce a message and the last step of the history, once each, and not the gestures
  under the pointer. With several windows, the one that has the focus when a step is made announces it.
- What speaks of one view stays on that view: the band over its canvas (section 3), the line of a
  function that is read only. So do the questions of an agent and the notice of its edits (section 8).

Each of these is a command of [commands.md](commands.md) 6.7, and so is the help (`view.toggle_help`).

**The look of the window** (its bars, panels, tabs and widgets; not the canvas, whose colours are the notation's, 8):
colour tokens, radii, spacing and type that every widget reads, in a light and a dark theme. Three looks: **Studio**,
neutral graphite with an indigo accent, the default; **Lab**, blue slate with a teal accent; **LabCraft**, warm graphite
with the yellow of the mark as its accent, a dark gold in the light theme, where yellow is only a ground. The look is a
setting of the user: `Look`, in the dialog `Settings`, or `Lab look` and `LabCraft look` in the command palette, each of
which turns its look on, and off gives `Studio` back. They are only defaults: the user changes them.
One theme paints the whole window, the parts that the Craft runtime draws included (the top bar, the menus, the
tips, the tabs and the dock): it takes these colours, so the row of a menu under the pointer and the title of the open
menu are lit as what is selected. The menus of the top bar have the colour of the other menus; the menu of a tab or of a
panel has that of the panels. Each tab, in the centre and in the bottom area, is on a plate, apart from the others; that of
the tab shown has the colour of what is selected and an edge in the accent colour. The text has a contrast of at least 4.5:1 on
the background and on the panels, in each look and theme. The close button of the window keeps the red of the system under the pointer.

**The language of the window.** English or French, by the setting `Language`: `Auto`, the default, takes that of the system when the window
speaks it, else English. A change applies at once, in every window, and a language is listed by its own name. What is code stays as it is in every language: the names
of the project, the keywords, the ids of the commands and the codes; so do the messages of the diagnostics and what a command answers, in English, but for what stops the move of a function to a library and what a new library cannot be named. French keeps
the words of the language in English (`node`, `wire`, `loop`, `carry`) and translates the words that every software has (`file`, `value`, `search`).

**The `Settings` dialog**, opened by the gear of the top bar, `File > Settings` and the start page, is modal over the
window; while every function has its window, it has one too (section 9). Under its title, two tabs choose the store it writes, `User` or `Project`
(greyed without a project open); under them, a field keeps the keys whose name, help or id holds what is typed, in the language of the window or in English, accents aside. It shows the
keys of [commands.md](commands.md) 9.7 on one page, by group, with a **rail** of the groups on its left (`Appearance`,
`View`, `Editor`, `Run`, `Panel`, and `AI` and `Updates` on the desktop): a click scrolls the page to a group, the group in view is marked, and
one that the search leaves without a key is greyed. In a narrow window the rail is a strip above the page, and in a
narrower one each control goes under its title and help. Every key has the same **row**: its title with its line of help
under it, in a block of one width, then its control (a checkbox; a segmented control for a choice of up to three names,
on several lines when they do not fit on one; a combo box for more); `Library colors` and the policies list theirs under the row. The keys that few people change
come last in their group, under a heading `Advanced`: in `Appearance`, `Whole pixels`. A key that the store shown holds has
a **marker**, a bar in the accent colour on the left of its row, and `Reset` beside its control, which takes it out of
that store; a key at its default shows neither. The bar says on hover where the value comes from, `User` or `Project`,
and in `User` that the project hides it. Beside its control, in `User` a key that the project holds says the project’s
value, which is in force (“Project: Stay”), and in `Project` a key that only the user holds says “From your settings”. A key that the user did not set and that follows
the system (`Reduced motion`, and `Theme` on the web page) says “From the system”.
In `Project`, a key that a project may not hold is greyed, with “User only” on hover; in `User`, a key that only a project
holds (`Operator window`) is greyed, with “Project only”. `Library colors` lists the
libraries that the project can call (those of `Palette`), each with the colour the user picked, with `Reset`, or “From
the code” until they pick one. A change applies at once, by `settings.set`.

`Reset all…`, at the left end of the last row, takes out every key that the store shown holds, whatever the search, the colours
of the libraries included. A question comes first, since `Undo` does not bring a setting back: how many settings go and from
which store, with `Cancel` and `Reset`; Escape closes it alone. What the user allowed the agents (their policies and their
projects) stays: each has its `Remove`; when `AI agents` was off, the question says that it is on again. The question opens with the
keyboard on `Cancel`, and `Close` has it after `Reset`. The button is greyed, with the reason on hover, when that store holds
nothing else.

A write that is refused (a `config.toml` that cannot be written) is said above the last row of the dialog, as in the status bar,
which the dialog may hide. In `User`, so is a `settings.toml` that cannot be read or written, as in `Problems`, until it can: what
is changed meanwhile holds in the window alone.

`Close`, the cross at the right of the title or Escape closes the dialog, and what had the keyboard as it opened has it again. The search has the keyboard as the dialog opens, and Enter leaves it there. Tab
stops once on each control: on a segmented control it stops on the name in force, and an arrow goes to the next name and
takes it. After `Reset`, or once the list of a combo box is closed, the keyboard is on the control of that setting. A screen reader hears a group of radio buttons with the name of the setting. The menu items that toggle a setting (`View > Appearance > Dark theme`,
`View > Canvas > Values on the wires`, `Run > Record values` and the others) write the same keys, in the store of the user; one whose key the project
holds shows the project's value, greyed, and the dialog changes it. `View` keeps four of them, `Values on the
wires`, `Color wires by type`, `Standard view everywhere` and `Dark theme`; the others are in this dialog and in the
command palette. The window opens at 1,400 × 860 and is never
smaller than 640 × 400; while every function has its own window (section 9), it may be 280 wide.

**The layout of dialogs and panels.** `Settings` follows these rules; *(planned)* the other dialogs and the panels follow them too.

- **Spaces**, in points: 4 between a title and its help, 6 between two rows of a group (12 when each has its help under its title), 12 between two groups, 16 between the
  content of a dialog and its buttons, and 16 inside its edges (8 above the line of its title and at the right of its cross, which have room of their own); 8 inside a panel of text or of fields.
- **Text**: 16 for the title of a dialog, 15 for that of a group, 13.5 for the rest, and 11.5 in grey for a help.
- **A dialog** has its title, a sentence at most under it, its content, which scrolls alone, and its row of buttons, always in
  view. It is 480 wide for a question or a small form, 720 for a page with a rail and 920 for two columns, less in a narrow
  window, and keeps its width in all its states. A cross at the right end of the line of its title and Escape do what `Cancel` or `Close` does.
  It opens at the centre of its window, and a drag of the line of its title moves it, never out of the window. `Settings` in a window of its
  own (section 9) is that window: it opens at the centre of the screen, and the drag moves it anywhere.
- **Its buttons**: the main one, the only one filled, is at the right end, with `Cancel` on its left; any other is at the left end.
  `Close` alone is an ordinary button at the right end. Each is named by a verb that says what happens, never `OK`. Enter in a field of one line does the
  main action, but in `Report a bug`. The question whether an agent may connect, act or reach a device has no filled button, and Enter does not answer it.
- **A form** has its labels all on the left, in a column of one width, or all above their fields. A choice is a segmented control up to three
  short names, a list for more. What is of no use now is greyed, with the reason on hover. An error is under its field.
- **A panel** has the header of every panel, then its search, over its whole width. Empty, it says what is missing and what to do.
- **Room**: a name, a path or a title is cut with `…`, whole on hover; a button, an error or a question never is. No width is
  that of an English word: a text 30 % longer fits.
- **Keyboard**: everything is reached in the order it is read, what has the keyboard shows it, and each control has a name that
  starts with the label beside it.

**A newer version** (#331). The desktop window says when a newer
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
- **The button.** `Update to 0.8.0`, filled with the accent, after the version in the top bar; in a narrow window, or where the bar has no
  room for its words, it is shorter and says them on hover. Nothing opens by itself, since a dialog at start would interrupt someone starting a test bench. A click opens
  the dialog `LabCraft 0.8.0 is out`: the version of the window, the first paragraph of the notes of the release, its
  summary (the rest is on the page), and `Open the release page` (the page in the browser), `Skip this version` and
  `Remind me later`; Escape closes it and leaves the button. The main action of a dialog is the button filled with the
  accent, on the right of its row: here `Open the release page`, or `Install now` where it shows. `Skip this version` keeps that version in `updates.skipped` (commands.md 9.7): its
  button does not come back, and that of a newer one does. `Remind me later` hides the button until the next start or
  the next day's check. *(planned)* With no newer version, a click on the version opens `About LabCraft`.
- **`Help > Check for updates`** (`ide.check_updates`) asks at once, even with `updates.check` off, and always
  answers in the same dialog: `Checking…`, then the newer release, shown even when it was skipped or put off (and no
  longer skipped), or `LabCraft 0.7.0 is up to date`, or why the check failed.
- **`Install now`** (#331), on Windows, in the copy that the MSI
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
  stops. The dialog of an update that stopped has, once the newer release is known, `Open the release page`, and `Try again` when this copy can install that
  release, which asks as before and downloads what is missing. A download that matches starts
  `msiexec /i FILE /passive REBOOT=ReallySuppress /l*v LOG`, its log beside the MSI, which asks Windows for the rights
  of an administrator (the MSI is for every account of the computer) and shows its progress, and LabCraft closes, its runs stopped.
  The SHA-256 is checked again as the installer starts, and from then until it ends no other program can write, rename or
  delete the file, only read it. A file that changed since its download is not run: the dialog says so, and the window stays open.
  **LabCraft opens again** once the installer has ended, on the same project, with the tabs and the windows that `Reopen tabs and
  windows` gives back: the new version, or the one that was there when the installer was cancelled, which the window says, or failed, which the
  dialog says with the folder of the log. A copy of `labcraft.exe` beside the MSI starts the installer, waits for it and opens the
  installed program, with the rights of the user and never those of the installer; the update to another version takes it out. Where that copy cannot be written or started (a policy of the computer), the installer runs all the same and LabCraft does not open again. It opens nothing when a window shows
  the project already, nor when the installer takes more than 30 minutes or the window that closes more than one *(proposed)*. When a file in use waits for the computer to
  restart, the window says so. A window that runs as an administrator
  would give its rights to that copy: it starts none, does not open again, and the dialog says so before it goes on. The only other requests the window makes are the GET of
  `SHA256SUMS` and that of the MSI, from the release, with the same User-Agent, and the report that the user sends ("A report", below).
- **Turning it off.** The setting "check for updates" (`updates.check`, on by default) of the user only, since it is
  about the machine, not a rule of the team, and which an agent neither reads nor writes, as `updates.skipped`
  (commands.md 9.7), stops the checks at start and each day; `Help > Check for updates` still
  asks. On a machine without network or under a policy, `LABCRAFT_NO_UPDATE_CHECK` ([cli.md](cli.md) 8) stops every
  request for a newer version, and `Help > Check for updates` says that this computer does not check.

**A report** (#698). `Report a bug` tells the project what does not work, an idea or a question. LabCraft sends nothing by
itself: a report leaves by the hand of the user, who sees all of it first. The operator window has none.

- **Where it opens.** The button `Report a bug` of the top bar, a square bubble with a mark, after the version; `Help > Report a bug…`
  (`ide.report_bug`) and the command palette; `Report a bug…` in the menu of a line of `Problems` (section 6); a click on a
  message of the status bar that refuses something for a bug of LabCraft, which its hover tells. It is in the window of the project, which comes to the front. The start page has the first two.
- **What it asks.** `Bug`, `Idea` or `Question`, a title, a description, and how to answer the user, which may stay empty.
  The title holds 200 characters. When some of what is typed or pasted does not fit, a line under the title says so.
  It goes away when the title is shortened. After a picture is taken from the keyboard, Tab goes from its box to `Take again`.
  The description starts with the last error, when there is one and nothing is typed: a bug of LabCraft in `Problems`
  (`LC0099`), else what the status bar refused in the last 60 seconds *(proposed)*. Opened from a line of `Problems` or from a
  message, the form has that one, after what is typed already. What is typed stays when the form closes and when LabCraft
  starts again, until `Clear`, which also unticks the boxes below; an error that the user wrote nothing about goes. With no title and no
  description, the form opens on `Bug`.
- **What can go with it**, each a box that is never ticked when the form opens, with what it can give away under it: a picture of
  the window, taken without the form, which its hover shows larger; the text of the function shown, or of the file of the problem that
  the user reports from `Problems`, as it is written; the last lines of the journal
  ([commands.md](commands.md) 6.8 gives their limits).
- **`Exactly what is sent`** shows the text as it leaves, beside the form or under it in a narrow window: the title, the
  description, the version of LabCraft, the operating system, how to answer, then what is ticked. The folder of the user is written `~` in it. The
  names of the project, the addresses of the instruments and the constants are not hidden: the user reads them there. In place of the picture it has its size;
  nothing is hidden in the picture itself.
- **`Send`**, the main button, sends the report to the maintainers of LabCraft, in a private repository of the project: no account, no
  e-mail, no browser. It waits for a title, and for a description of a `Bug`. What leaves is the text of `Exactly what is sent`, and the picture when it is ticked: one POST over HTTPS to the
  relay of the project ([relay/](../relay/README.md)), whose User-Agent is `LabCraft`, without the version. The window does not wait for the answer, and the form may close
  meanwhile: the status bar then says what it came to, for 8 seconds from the next move of the user, as the end of a run; a click on a report that did not arrive opens
  its form again, as it left, with what was ticked. The form says that the report arrived, and empties itself; or why it did not, and
  keeps what it holds, `Try again` in the place of `Send`. It gives up after 90 s *(proposed)*: with no answer, it says that the report may not
  have arrived; so may one on its way when LabCraft quits, whose text stays. A picture of more than 2 MiB as a PNG *(proposed)* is refused before it leaves. Only a click sends: neither
  a command nor an agent can. On a computer under a policy, `LABCRAFT_NO_SEND` ([cli.md](cli.md) 8) takes `Send` away, and the form says so.
- **`Open GitHub Issue`**, the main button where there is no `Send`, opens in the browser the page of a new issue of `corail-labs/labcraft`, filled with
  the report; GitHub publishes it once the user submits it there, signed in. It waits for what `Send` waits for. The page gets the text in its address, which GitHub sees when it opens. A report too long for an address is
  put on the clipboard, and the form says to paste it. For a `Bug`, the page is a form: the version and the operating system go in `Version`, and
  the description, how to answer, the file and the journal in `What happened`. `More` stays empty, for the picture: GitHub loses a
  picture pasted in a field that the address filled. An `Idea` or a `Question` is one text, where a line says where to paste the picture.
  The picture is never in the address: it is put on the clipboard, to paste in the issue, and
  `Copy picture` puts it there again.
- **`Copy report`** puts the same text on the clipboard, for another way than these.

## 3. The tabs of a function

A tab shows one function, one type or one library (below). A double click on a call, on a file of `Project`, or `Open` in the command palette opens it.
A single click on a file opens it as a **preview**: its title says so, `station ◇`, replaced by the next preview, kept when the
user edits it or double-clicks its title. The sign goes when the preview is kept, and a tab that an agent edited keeps its `●`
after it (`station ◇ ●`). Preview tabs are a setting of the user, on by default. There is none while every
function has its window (section 9).

**Closing tabs and moving between them** (#445):

- **The menu of a tab**, a right click on its title: Close the tab (Ctrl+W), Close others, Close to the right, Close all, then
  `Find every use` (section 4) of its function or its type, which that of a library does not have. Each of the first four
  closes the tabs as Ctrl+W closes one; the tabs of the detached windows are not among them. *(planned)* The menu is
  `Close`, `Close others`, `Close to the right`, `Close all`, then, apart, `Open in a window`
  (`view.detach`).
- **Ctrl+Tab** (planned) goes through the tabs in the order of their use, the last used first, the functions of the detached
  windows among them (section 9); it is Control on macOS too, where Cmd+Tab belongs to the system. While Ctrl is held,
  a list of them shows, each with its icon and its library; each Tab moves down it, Shift+Tab up, and releasing Ctrl
  opens the one chosen, bringing its window to the front when it has one; Ctrl+Shift+Tab opens the list at its bottom.
  Escape closes the list and changes nothing.
- **Breadcrumbs** (planned), a line under the toolbar of each tab and of each detached window: the library, the function, then
  the structures and the arms that hold the node selected, down to that node, each part with its icon (the folder of
  `Project`, the icon of the function, the icon of the structure, the arm by its label as the selector of the
  structure shows it). A click on a part lists its neighbours: the libraries of the project, the functions of that
  library, the arms of that structure, the nodes of that frame; one chosen opens or is selected, as a click in
  `Project` or on the canvas does. With nothing selected, the line ends at the function; with several nodes or a wire,
  at the frame that holds them. The tab of a type has the library and the type.
- **Back and Forward** go through the jumps that took the user from a function or a type to another, each with what was
  selected where it started. Back is Alt+Left and Forward Alt+Right, Ctrl+- and Ctrl+Shift+- on macOS, in every view and in
  a field; the arrows of the top bar, the menu `Go` and the two buttons of the side of a mouse do the same. A browser keeps
  Alt+Left, Alt+Right and these buttons for itself: there, the arrows and the menu do it.
  - **A jump** is what opens another function or another type because the user asked for it: a double click on a call,
    `Go to definition` (section 7), a click in `Problems`, in `Search` or on the message of a run, a double click, Enter, `Run` or
    `Open in a window` on a line of `Project`, a new function or a new type, the command palette, `Show` on the notice of an
    agent, `labcraft FILE` while the project is open, but not the file that the project opens on; and *(planned)* Ctrl+P
    (section 5) and the list of a breadcrumb. A click on the title of a tab, Ctrl+Tab, or a node chosen in the same function,
    is not a jump. A single click in `Project` counts once the user keeps what it shows, or goes on from it. Back from there goes
    to where they were before it, even after several previews in a row.
  - **Back** shows the function or the type where the last jump started, with the selection it had, less what is gone or
    has another name. A tab still open is as the user left it, and its diagram moves only when nothing of the selection is
    seen. A tab that was closed opens again, on the views it had. Never the tab already shown: after a click on the title of
    another tab, Back goes to where the last jump started, and Forward to the tab left.
  - **Forward** goes to where Back left. A new jump leaves it nowhere to go.
  - The history follows a rename, as the tabs do. A function that no longer exists is passed over, and is found again once its
    deletion is undone. It has the last 100 places each way *(proposed)*, is kept for the session, and is never written.
  - With nowhere to go, the arrow and the entry are greyed, and the hover of the arrow says why; else it names where it goes.
  - What an agent shows is no jump, and an agent does not go back or forward (section 8).
  - A field in place that is open when the user goes enters its text, as on a click elsewhere (notation 2.6).
- **`Find…`** (Ctrl+F, `ide.find`, the menu `Edit`) opens a field at the top right of the view, which finds a text in the function shown.
  It holds the text, `Match case` and `Whole word`, off at first, where the user is (`2 of 5`), the arrows to the previous and the next
  result, and a cross. The search is made as the text is typed, a moment after the last letter, and goes to a first result at once.
  - **On the diagram**, it looks where `Search` does (section 4), in this function alone, with every kind. Each node and each terminal
    found, counted once, has a yellow halo, a structure its outline alone; the current one is selected. The canvas moves only when that one
    is not seen, or is under the field, and the arm that hides it is shown. The nodes of an arm that is hidden are counted, and have their halo once it shows.
  - **In the view `Text`**, of a function or of a type, it looks in the text as it is typed, whatever it is: every place counts, a read as
    well as a name given. Each is marked in yellow, but the current one, which is selected. The text starts under the field while it is open.
  - **Enter** goes to the next result and Shift+Enter to the previous one, round again after the last; in a text, from the cursor. Escape closes the field: the view
    has the keyboard again, and what was found last stays selected.
  - After a change, the search is made again, and moves nothing. A file that does not read is not searched, and the field says so.
  - There is one field: asked in another view or another tab, it goes there with its text and its options. In a window of its own (section 9),
    a function has it too. The views `Panel`, `Block` and `Type` have none; the status bar says so.
- **Keys are shown for the platform**: ⇧⌘P on macOS, Ctrl+Shift+P elsewhere, in the menus, the command palette and
  the tooltips, from the one description of the keys (`craft-keymap`; notation 2.6, Cmd for Ctrl and Option for Alt).

Close the tab is `view.close_function`, Close others `view.close_others`, Close to the right `view.close_to_the_right`, Close
all `view.close_all` ([commands.md](commands.md) 6.7). Back is `view.back` and Forward `view.forward`. The choice of a
part of the breadcrumbs is added to 6.7 as a command when it is built.

**The × of a tab** (#278): a tab of a function or of a type has a × that closes it, as Ctrl+W does; a middle click on
its title closes it too. So does that of the start page, which Ctrl+W closes while it is in front. A view of an area
has none: `View` folds its area (section 2).

**The order of the tabs** is the order the user sees: a tab opened goes last, a preview takes the place of the
preview before it, and a tab dragged along the strip moves there (`view.move_tab`). With the tabs split in two groups,
the order reads the first group, then the second; a tab opened goes last of the group it opens in, and a tab keeps its
group when a command moves it. "To the right" and "the next tab" follow this order.

**A project opened again** has what it had open when it was last shown: its tabs, in their order, each with its view and
its split, the tab shown, its detached windows, each with its palette and its inspector (section 9), and, for each canvas, the zoom that was chosen for it, by the
wheel with Ctrl, a pinch, a menu, a key or `view.zoom`: a canvas that nobody zoomed keeps none, and opens as a function does (notation 7) at
the size it then has. It is a setting of the user, `view.restore_tabs` ([commands.md](commands.md) 9.7), on by default.
The desktop app keeps them with the settings of the user, as they change, for each of the recent projects (section 10):
nothing is written in the project. A preview is not kept: when it was the tab shown, the one after it is shown, else the
one before it. A function or a type that is no longer there is left out, with no message; with none left, or the setting
off, the project opens on its first function. The file of `labcraft FILE` opens in front of what comes back. The tabs
come back in one group: a centre split in two is not kept. The web page reopens nothing.

**The tab of a type** (#360) shows the `.lct` of one type, named after the type, in the view `Type` or the view `Text`:
no `Diagram`, no `Block`, no split. It opens as a function opens: from its line in `Project` (a single click as a
preview, a double click to keep it), from `labcraft FILE.lct` (cli.md 8), from "Go to definition" on a type (section 7),
from a problem of its file in `Problems`, and once "New type" has written it. It detaches into a window of its own and
docks back as the tab of a function does (section 9), and follows `type.rename`. The
commands of the window name it by its `file` (`view.show_file`, commands.md 6.7). The form of a type (#277) is the view
`Type` of the same tab (below). The views a tab offers, with their icons, come from a registry of `kit-shell`, "kind of
file → its views" (section 11), which the IDE fills with the views the session gives each kind (`view.set_view` refuses
another): a `.lcf` has those of the table below, a `.lct` has `Text` and `Type`, the default. A `.lct` that
does not read still opens, on its text and its errors, named after its file.

The **views** of a tab are the parts of its file, each its own way:

| View | Shows and edits | Built |
|---|---|---|
| `Diagram` | The body of the function and its `layout` (the canvas, notation 2) | Yes, the default |
| `Text` | The whole file (section 7) | Yes |
| `Block` | What a caller sees: the `terminals`, `outline` and `icon` sections and the band (spec 11.1 to 11.4) | Yes: the block enlarged and at its real size, its terminals and its edges dragged, its outline, band, size and colours chosen beside it. Drawing the icon by hand comes later |
| `Panel` | The front panel of the function (D-06): its elements, their places and their values (below) | Yes |

**Split** shows two views of one function side by side, each with its own scroll: `Text` and `Diagram`, `Text` and
`Block`, and `Panel` and `Diagram` or `Panel` and `Text`. A change in one is in the other as soon as the text reads (commands.md 9.1). `Text` with `Block` is how a
developer writes an icon or an outline: the block redraws at real size and enlarged while they type, with the
warnings of `check` under the text. The line between the two views is dragged to give one more room than the other, and
a double-click on it gives back the halves (#627); each view keeps at least 160 pixels of width, and a tab
too narrow for both gives each half. Where it stands is view state of the tab (`view.set_view` with `divider`), kept
with its split: a tab that leaves its split, for one view or another split, comes back to it at halves.

**The view `Block`** shows the block of the function as a call to it from another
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
- `top` and `left`, a field each, where Escape writes nothing, and "Auto", which removes the size;
- `color`, `fill` and `stroke`: a swatch that opens a picker, written when the picker closes; "None" removes the line,
  "Follow the mask" when the mask gives that colour;
- "Reset the block" (`block.reset`).

A value that the function does not write and the mask of its library gives is marked, with the name of the library.
Each change is one command of [commands.md](commands.md) 9.4, one step of undo: the view has no command of its own. A
function that the project does not hold, or an `extern`, is shown read only, with a line that says why.

**A function that no longer draws**: when its file holds an error
that the drawing cannot get past (a value defined twice, a name that a library takes…), the view `Diagram` keeps
its last drawing ([architecture.md](architecture.md), the window), dimmed and read only, as the diagram of a text that
does not parse ([commands.md](commands.md) 9.1): it is no longer the file, so what acts on it does not edit the function,
neither a gesture on the canvas nor a command of a menu, a key or the inspector on what it shows. The kind, the type and the
default of an input are in its signature, not in the drawing, so the `Inspector` still edits them, and shows those of the
file (#1377), but only of the input selected before: while the drawing is kept, no other can be selected on it. A command
that names the file, typed in the command palette or sent by an agent, still edits it, as any file with errors
([commands.md](commands.md) 9.2). A band across the top of the canvas, over the
drawing, tinted with the colour of errors and a line of that colour under it, says "Not drawn since the last change",
then the message of the error that stops the drawing, its code and its place, the first of them in the order of
`Problems`: an error that is drawn, as a hole is, is not named while another one stops it. A text too long for the band is
cut at its end, and is whole on hover. At the end of the band are the ways out (#1377): "Undo" (`history.undo`), greyed when there is no
step to undo, which takes back the last step of the project; the button that finishes a change of kind, when an input has one to finish
(below); and "Show in Problems", which brings the panel
`Problems` forward. On a canvas narrower than 900 points they have a second row of their own *(proposed)*. The band goes, and the drawing comes back, as soon as the function draws again. A change of
appearance (`appearance.block_fill`, `appearance.color_by_type`, the colours of the libraries, [commands.md](commands.md)
9.7) reaches the drawing kept: it is drawn again in it, from the folder as it was when the function last drew. A function that has
never drawn has no drawing to keep: its frame shows its name and lists its diagnostics instead. A name that nothing has does not stop
the drawing: it is drawn as the text writes it (notation 3.4), and the function is edited as any other (#1381). Nor does a name private
to another library (`LC2027`), which is drawn as what it names (#1435).

**An input that changes its kind** while the body reads it: the function draws, each reader with its mark, and the same band is over the
canvas, which stays live under it. It says "`reading` is an element, and is read as a value", or "`reading` is a value, and is read with
ui.get", and has the same ways out, with the button that finishes the change, one step (`signature.update_readers`,
[commands.md](commands.md) 6.7): "Read it with ui.get" for an input made an element, "Read it without ui.get" for one made a value. The
change of kind does not do it by itself: a value is fixed when the call starts, while a `ui.get` reads the element when it runs, so where
it stands is a choice of the developer. The band goes once the body reads the input as what it is.

**The view `Panel`** shows the front panel of the function:
each element of its `panel` section drawn by its kind (spec 10), with its label, at its place of `layout` or placed
automatically (spec 11.5), on a ground of its own, with no grid shown. The panel has the size of its elements; a view
larger than it shows it at its top-left corner, at that size, and a smaller one scrolls: nothing is scaled. The
containers that a window resized will rearrange (a grid, a stack, tabs) come later. A function that does not draw
still shows its panel, what its file declares now, even an empty one; the panel is not the drawing kept, so the view
and the `Inspector` edit it as usual, the field `default` of a control that shows an input giving the default of that
input in the file, and the `Palette` lists the kinds; an element added removes the error that named it (`LC2010`, a
`ui.get`, a `ui.set` or an element argument naming an element that the panel lacks), and the diagram shows its name as a known one. Only a function with no panel to show, whose file `check` cannot read, says "This function is not
drawn now: see Problems", as the diagram does, and a bug of the tool that leaves the view without its panel says "This
function has no panel to show now: see Problems", as the view `Block` does: never "Drawing…" for good (#611).

- **Outside a run, the view edits.** An element is dragged from the `Palette`, which in this view lists the kinds of
  spec 10, each as a control and as an indicator where the kind is both (`panel.add`, its name typed in place as the
  name of a node is); a kind that shows several types is written as it is, and `check` says `LC5010` until a `ui.set`,
  a `default:` or the element parameter it is passed to gives it its type, which a `ui.get` never does (spec 10). A click selects an element, a drag
  moves it and fixes it on the grid of 8 (`panel.move`), its handles resize it (`panel.resize`), Delete removes the
  selection (`panel.delete`), and the keys of the selection and of the move are those of the canvas (notation 2.6). With
  the diagram beside the panel, the drag of an element goes on over it: dropped on an input that names an element, or on a
  `ui.get` or a `ui.set`, it names the one grabbed there (`input.set_element`), and anywhere on the diagram it leaves the
  panel as it was (#575). A
  right click on an element has `Rename…` (F2), `Make an input of the function` on a control or `Make an output of the
  function` on an indicator, and `Remove the fixed position`, then `Delete`, then `Find every use` (section 4).
  It selects the element first, unless
  it is selected already: on one of several selected, `Delete` and `Remove the fixed position` act on them all, in one step, and
  the other entries are greyed. `Remove the fixed position` is greyed when they are all placed automatically. The empty panel has no menu,
  and neither has a panel that cannot be edited now, during a run for instance. An element made an input or an output shows a new terminal
  of its name and its type (spec 10), the last before `err` (`signature.add`), in one step; the status bar says it, and the nodes
  that name the element stay. The `default:` of a control becomes the default of the input, and a control without one gives a
  required input; an output has no default, so the `default:` of an indicator goes. When the type of the element is not known
  (`LC5010`), the list of types opens, with those that its kind shows, and Escape writes nothing. The entry is greyed when the function has
  that input or that output already, and when an arm of an `events` names the element, which would then be no source (R-23). A
  drop, a move, a resize, a delete, a change of kind or of position (`Automatic`, `Fixed`) also fixes the free elements exactly
  where they are, in the same step: nothing jumps but what the gesture moves (spec 11.5). The `Inspector` shows the element selected: its name (`panel.rename`),
  its kind among those that show its type and its direction (`panel.set_kind`): every kind of its direction when its
  type is not known (`LC5010`) or comes from its kind alone (spec 10), and its own kind even when that kind does not
  show its type (`LC5011`), so the field says what the file writes; its label and
  the arguments of its kind, each a field (`panel.set_argument`; `mode:` a list of the three words), its place and its size, and its
  position, `Automatic` (`panel.free`) or `Fixed` (section 4); "Diagram" says what its hover says. The field `default` of a control that shows an input is the default of that input,
  which it changes (`signature.set_default`): spec 10 refuses a `default:` there (`LC5012`). A starting value is its
  `default:`, or the default of its input in the signature:
  the file is the truth, and a value typed into a control outside a run is not kept. Each change is one command of
  [commands.md](commands.md) 9.9 and one step of the one history of the project, which holds the steps of the diagram
  too, in the order they were made: Ctrl+Z undoes the last, whichever view made it.
- **What each element is to the function** (spec 10) shows while the view edits, not during a run nor in the operator window. A control
  that shows an input has that input beside its left edge, outside it, as the frame of the diagram draws it: its square with its terminal
  (notation 5, and 4.3 in the mode of color by type). An indicator that shows an output has it beside its right edge; a live element has
  none. An input that nothing reads is drawn filled here and hollow on the frame. The mark stands at the middle of the field that holds
  the value, a tall one too. It covers neither another mark nor another element: where there is less room it is smaller, so that it is no
  nearer to a neighbour than to its own element, and two marks that face each other share the room between them. Under a third of its
  size, as where two elements touch or two marks face each other 8 apart, it is not drawn. The hover says
  ``Shows the input `gain` ``, ``Shows the output `total` `` or `Live: read and written by the diagram`.
- **With the diagram beside**, outside a run, an element selected lights what names it there, and what is selected there lights the
  elements that it names, in an outline thinner than that of a selection (notation 3.1). What is lit is not selected: Delete and the
  `Inspector` act on what was clicked.
- **During a run, the view operates.** The elements show the values of the run as they come (`run.panel`, commands.md
  9.9), each at most once per frame of the window, the last value set; a `chart` keeps its history until the next run,
  which clears it when it starts. A control is operated as a user expects: a click on a `button` presses it (held, it
  is pressed until the pointer is released, for a `held` or a `released` button), a `switch` flips, a `numeric` or a
  `text_box` takes its value when it is entered (Enter, or the focus that leaves it, but for a dialog, section 2): entering its field, by Tab or a
  click, selects the value shown, all of it (the text its `format:` writes when that is its value in decimal, otherwise
  its value as the language writes it, `5` for `101` shown with `b`, and nothing for a value cut by its report), so that
  what is typed takes its place, and a click in the field or ← and
  → place the caret to correct one character of it, the keys of a text field working there as elsewhere in the
  window (notation 2.6); a field left as it was sends nothing, Escape cancels what is typed, and a `numeric` left empty
  sends nothing (#614);
  a number typed alone into a `numeric` whose type has a unit, `inf`, `-inf` and `nan` included, takes the unit the
  control shows, the one its `format:` names, else the one of its type, a `duration` in seconds, whether it shows a value
  yet or not (`5` in `numeric(default: 5 V, format: ".2 V")` is 5 V, and 5 mV with `format: ".2 mV"`; an integer shown at
  another scale takes it too, `5` in an `i32[mV]` with `format: ".1 V"` being 5 V, which the run refuses as it refuses
  `5 V` typed), a number typed with a unit is sent as typed, the run converting one of the same dimension (`500 mV` is
  0.5 V) and refusing one of another dimension, and a `numeric` whose type has no unit sends the number as typed
  (#610);
  a number and its unit typed into a control may leave out the space between them (`6V`, `500mV`), and the case of the
  symbol of the unit does not matter, its prefix being kept as typed: a name the language has wins (`6 S` siemens, `6 s`
  seconds, `2 MV` megavolts), another one is the one unit it spells, the case of its symbol aside (`6v` is 6 V,
  `500 mv` 500 mV, `6 HZ` 6 Hz), and one that spells two is refused with a message that names them (`pa`, `Pa` or `pA`);
  only a value typed into a control is read so, the language, `--set`, `--args` and `run.set_element` reading a unit as
  written (#610);
  a `dropdown` opens its list under it on a click, Space or Enter, over the rest of the panel (or over it, where the
  window has more room there), and sends the variant clicked, or the one the arrows light when Enter or Space is
  pressed; Escape, a press elsewhere, or the focus that leaves it, but for a dialog, closes the list and sends
  nothing, and a press on another control also operates it, as it would with no list open;
  Space or Enter on a `button` presses it as the pointer does; each is `run.set_element`, as an agent does it. An indicator is never edited. Editing waits for the end of the run, and the
  values stay shown after it, in the operator window too, until the next run or a change of the file of the function; a
  change of another file of the project leaves them.
- **The panel is live without `Record values`**: the values come from the run, not from its trace, which only
  `Record values` writes. Only a run in real time can be operated while it goes ([commands.md](commands.md) 6.4): the
  clock is the toggle of the toolbar (section 3), which always wins (#578). On the simulated clock, a
  function that reads one of its elements live (`ui.get` of a control that is no input, or an arm of `events` that hears one) or passes one to an element
  parameter (spec 10.1) runs, and its controls cannot be operated while it goes: the hover of the toggle says so.
- **Only the panel of the function run**, the top-level function: a subfunction shows its own panel when its tab shows
  it, at rest; the panels of the calls of a run come with the debugger (M5).
- **Keys and accessibility.** Each element is an element of the AccessKit tree, with a role from its kind (a button, a
  switch, a spin button for a `numeric` control, a text field, a combo box for a `dropdown` control, which says whether
  its list is open, a label for an indicator, a status for a `led` and an `error`, which says the whole error as
  `string.format` writes it, an image for a `chart` or a `graph`, with the last value of a `chart` and how many curves
  and points a `graph` draws) and the name of its label, followed, where the view edits, by what its hover says. Tab goes through the controls in the order of their places, top to bottom then left to right;
  Space presses a `button` and flips a `switch`; ↑ and ↓
  change a `numeric` by its last digit shown while its field holds the value shown, ← and → placing the caret, and the
  arrows change a `dropdown` by a variant (one with no variant yet goes to the first
  with ↓ and to the last with ↑). In the view that edits, Tab goes through the
  elements and the arrows move the selection, as on the canvas.
- **On the web**, the view shows and edits the panel; the page has no run that lasts yet (M10, #599), so it shows no value of a run.

The view of each tab, and its split, are view state (spec 11): kept for the user, never in the file.

**The toolbar of a tab**, one thin line above its views, with a margin around its buttons while the canvas under it has
none: the views first, as a group of icons of which one is on (a
mode, the name of each on hover), and in that group two toggles of a split, `Text beside the diagram` and `Panel beside the diagram`
(#626), the second the icon of the first with a knob in its left half. The first is lit while the tab shows the text
beside another view, the second while it shows the panel beside the diagram, and the icons of the views are then unlit;
a click shows the split (`view.set_view` with `view: text` or `view: panel`, and `split: diagram`), a click on it lit
goes back to the diagram alone; then, apart, the run of the function: `Run` (F5), which runs it with `run.start` and
follows the run to its end, and `Abort` (Shift+F5), `run.abort`; one run at a time, as the session has (commands.md 4).
`Run` gives no arguments yet: it is greyed for a function with an input that has no default, its hover naming the
input (`LC8103`, cli.md 6.6), for a function declared `extern`, which has no body to run (`LC8113`, cli.md 6.6), and for a function of a
shipped library, whose hover says to run a function of the project that calls it; the menu `Run` and the command palette grey it with the
same reason, and F5 says it in the status bar. For a function that has an error, in its file or in what a run of it reaches, for which `run.start` would
refuse it (commands.md 7), `Run` is grey with a dot in `mark.invalid`, and still takes a click: it starts nothing and leads to the error (#1357). Its
hover says the first one with its node: "Run: the required input `b` of `core.add` is not wired". The click shows the function that has the error and selects its node, as a click on its line in
`Problems` does (section 4), brings `Problems` in front of the others of its area with that line lit (an area that is folded stays folded), and the status bar says the error, in its colour. From a detached window, the window of the project comes to the front when the error is in a function that it shows. When a file that does not read is at fault and is not known, `Run` says that something it uses has an error, and `Problems` comes in front. F5, the menu `Run`, the
command palette, `Run` of a line of `Project` and that of the operator window do the same; in the menu and the palette, the entry stays lit, and its hover says the error. An error that
the run would not reach greys nothing, and `Run` is lit again once the check finds no error. An error in the body of a function of a folder of `--lib-path` greys nothing either: the run finds it, and is
refused then. The `Run` panel says the run going, how it ended and its outputs. Between the two, once the run ended and
until its outcome is there, it says that the run is finishing: with `Record values`, the session reads the trace first
(`Finishing: reading the trace…`). The bar of the operator window says the same. `Record values`, a toggle kept in the settings of the
user and off by default, makes a run write its trace (`trace: file`, commands.md 6.4), whose values show on the wires
(notation 6.1); off, a run writes none. `Real time`, a toggle with a clock and a short text that says its state
(`Real time` or `Simulated`), kept in the settings of the user (`run.real_time`) and on by default, is the clock of a
run of the window (#578): on, `run.start` has `mode: "real_time"`, and a wait lasts
as long as it says; off, the simulated clock, on which a wait costs nothing. While a run in real time goes, LabCraft
asks the system not to go to sleep because it is idle. The screen may still turn off and lock, except on KDE, and
closing the lid or choosing `Sleep` still puts the computer to sleep, as can GNOME when it is idle and Windows on battery
(cli.md 6.1). `Real time` belongs to the run, its subfunctions
included, and nothing of it is written in the file; it is the command `ide.real_time`, and `Run > Real time` in the
menu. The window's own: `run.start` keeps `deterministic` as its default, for agents, the command line and the corpora,
which stay reproducible; the operator window runs in real time whatever it says (section 9).
Then the actions on the function shown: `Fit` and `100 %` (`Actual size`), then detaching (section 9); between them, in every view, an icon opens
the operator window (section 9). It is greyed for a function of a shipped library, at which no run starts, and for one without a panel. To arrange has no button: Shift+Alt+F, the menu `Edit` and the context menus
of the canvas do it. In a detached window, the toggles of its own palette and inspector follow (section 9); the window of
the project has them on its bars of icons (section 2). After a run that wrote no trace, the `Run` panel says so, and says that a trace still shown, with
the values on the wires, is of an earlier run. The other zooms are in the status bar. On the web, where running a program is
planned (#599), `Run` is greyed and says why. A toolbar with no room for all its buttons keeps
the first ones, and the others are in a menu `…` at its end (`More buttons`), in their order: each has its name, `Actual size` for `100 %`, its key, a box checked when it is
on, and the reason on hover when it is greyed; `Run` that an error stops is lit there, and leads to it. In a very narrow tab, the last views are there too, and
the menu scrolls when the window is too low for it. The view under the toolbar is as wide as the tab (#1300).

**The view `Type`** (#277) edits a `.lct` as a form, in the tab of the type,
beside `Text`. A type opens on it; the toggle `Type | Text` keeps its last choice for each file open. A `.lct` that does
not read opens on `Text`.

- **The head** shows `struct`, `enum` or `alias`, and the documentation of the type, a field (`type.set_doc`), where
  Escape writes nothing.
- **A struct** is a table, a line per field: `Name`, `Type`, `Unit`, `Used`. A click on a cell changes it: a field in
  place for the name (`type.rename_member`), the list of types of notation 2.6, "Type…", for the type and for the unit
  (`type.set_member`). "Add field" below the last line asks for a name, then a type (`type.add_member`).
- **An enumeration** has `Variant`, `Value`, the types of the values that the variant holds, and `Used`, with "Add
  variant".
- **An alias** is one picker of type (`type.set_alias`).
- **Order.** The grip at the head of a line drags it (`type.move_member`); Delete removes the line selected
  (`type.remove_member`). The context menu of a line, on any of its cells, has `Move up`, `Move down`, `Rename…` (F2) and `Delete`,
  with their keys; that of a type held by a variant has `Remove the value`.
- **The keyboard.** A line clicked has it, and the keys act on it while it does. A type opened by Enter or a double click in `Project`
  gives it to the line selected, else to the first one; an alias, a type with no member and a type that is read only leave it
  to the toggle of the view. After Enter or Escape in a field, or in a list that the line opened, it is back on the line. A screen reader
  names the line (`Field low`, `Variant Pass`).
- **`Used`** counts the uses in the project (`type.uses`), and says `new` for a member that nothing uses yet. A click on
  it lists the nodes; a click on one opens its function and selects it.
- **A change that breaks uses** is done at once, without a dialog: the column said how many there are, the status bar says
  what broke ("Removed `low`: 2 uses are now unknown. Ctrl+Z puts it back."), `Problems` lists it, and undo puts it back.
  A rename breaks nothing, since every use follows.
- **A type of a shipped library**, or of one of `dependencies`, shows in the same view, read only.

**The page of a library.** A library of the project opens in a tab, as a function does, named by the library, with two views, `Page` and
`Text`, the text of its manifest `labcraft.toml`. A click on its line in `Project` folds it, as that of any folder; a double click, Enter or
`Open`, in the menu of its line, opens the page. A library without a manifest has its page too: the first field written makes one.

- **The head**: `Name`, `Description`, `Version`, `Licence`, and `Blocks`, the band and the colour of its mask. Each
  field is written when it is left, one step of undo, and changes its own key alone (`library.set_manifest`, `library.set_mask`);
  Escape gives back what the manifest says, and a field emptied takes its key out.
  A text typed when its tab closes or is hidden is written too. When the manifest got another value in that key since the user began to type, that one stays, and the status bar says
  what is not written. `Name` renames the library (`library.rename`), and the
  tab follows; a name that is refused stays in the field, which keeps the keyboard, with why under it. The root of a
  project has no page; a library opened alone has one, from its root line, where `Name` leaves the folder as it is.
- **`Functions`**, then `Types`: each with its block, as the other libraries see it, its name, the first line of its documentation and the box
  `Private` (`library.set_private`). A click on the name opens it. Under a private one that something outside names, in red, who does and the
  number of errors, three at most *(proposed)*, then how many more `Problems` has. `New function…`, beside the title, opens the field of a new
  function in `Project`, in the folder of the library. Only the lines that show are drawn.
- **`Text`** is read only: `Open the file` opens it in the editor of the system, but on the web, and the page follows when it is saved.
- **`Inspector`** says its folder, the libraries that it calls, those of the primitives apart, from where (this project, a linked library and its folder, LabCraft), and who calls it.
- **A copy** says `Copied from ../bench_a/meas, version 1.2.0`.
- A manifest that does not read opens on `Text`, with why. One that stops reading while its tab is open keeps its view, as a type
  does: `Page` says why, and offers the text.
- **A library of `dependencies`** has its page read only: its fields and its box `Private` are texts, `New function…` is not there, and
  under its name are the path of its folder and `Edit the original in its window`. Its blocks are drawn as the project draws them. One that is
  not found has its page too, which says where it is looked for, with `Choose its folder…` and `Remove the link`; so has one that the
  project cannot use for another reason, a folder of the project that has its name for example, which says why, with `Remove the link`.

## 4. The panels

- **`Project`**: the tree of the folder, the files of each library under it, each line with its icon (a folder, a
  file of code, a function with the icon of the view `Diagram`); a function that does not draw shows the number of
  its errors, its icon in the colour of its text. The tree hangs from a root line named after the folder of the
  project, with the icon of a folder and its whole path on hover (its name on the web, section 12), open by default,
  which holds the functions, the types and the folders of the project (#362). After it, outside it, a group line
  **Shipped libraries**, closed by default, holds every shipped library, whether the project uses it or not,
  as `Palette` lists them: a line each (`core`, `visa`, `scpi`…), closed by default too, and in it its functions, then
  its types (`type Address`), each with its help on hover, its signature and its documentation, which `Inspector` shows too once its tab is
  open (#697). They are read only: a click opens the function or the type in its tab,
  as one of the project opens (`view.show_function`, `view.show_file`), read only with the line that says why (section
  3); the right click has only Open, Open in a window (or `Dock`) and `Find every use`, each a command, and nothing that writes. A function of a
  primitive library (`core`, `string`…) has no file to open: its line gives its help on hover, and no click opens it. The types of a folder follow its functions, a line each
  (`type Step`), its file on hover. Its right click
  has the commands of its file (more below). `New function…` opens a field in place in the tree, in the folder clicked, at the root of the project from
  the root line, the room under the tree or the command palette; Enter writes the function (`function.create`) and opens it. `New
  type ▸` has `Struct…`, `Enum…` and `Alias…` (`New struct type…`, `New enum type…` and `New type alias…` in the command palette, which
  write at the root): each opens the same field, for the name of the type. Enter writes `struct { value: f64 }` or
  `enum { Pass, Fail }` (`type.create`) and opens the type on its form, which changes its members (section 3); for an alias, it opens the list of
  types of notation 2.4, and the type chosen is written. A name that is taken, or that no type can have, is said under the field, as soon as it is entered. Escape, in
  the field or in the list, writes nothing. A click elsewhere enters a name as Enter does, but that of an alias, whose field stays open and waits for Enter. `Rename…`, or F2 on a line, opens a field in place on it: Enter, or a click elsewhere,
  renames the function or the type and its file (`function.rename`, `type.rename`), and a tab or a window that shows the
  function follows it. After Enter or Escape, the keyboard is back on the line.
  A click on a type opens it in its tab (section 3), as a function opens.

  The list is tight: a line has a height of 24, with no space before the next one, and it is lit over the width of the
  panel when it is what the window shows, or under the pointer. All that a line does, it does anywhere on it. A click on a
  line that holds others (a folder, the root line, `Shipped libraries` and each library) folds or unfolds it, and a thin
  chevron says whether it is open. A function of a folder has its own name alone (`read_dc_volts`), since the folder above
  it says the library; its whole name and its file are on hover. A name too long ends with “…”, and the number of errors
  after it stays.

  A line clicked has the keyboard, with a thin border, and the keys go on from it:

  | Key | What it does |
  |---|---|
  | Up, Down | the line before, the line after |
  | Page Up, Page Down | the same, by what the panel shows at once |
  | Home, End | the first line, the last one |
  | Right | unfolds a folder; on an open one, goes to the first line in it |
  | Left | folds an open folder; else goes to the folder that holds the line |
  | Enter | opens the function or the type, as a double click does; folds or unfolds a folder |
  | Space | a click |

  Only Enter and Space open a function; the list scrolls to the line that the other keys go to. After a click the keyboard
  stays on the line; after Enter or a double click it goes to the tab opened. A screen reader names each line, and says
  whether a folder is open.

  The panel does with the mouse all that a file needs:
  - the right click of a function has `Run` (F5), `Open in a window` (`Dock` for one that has a window of its own), `Rename…` (F2) and `Delete`, then `New function…` and
    `New type ▸` and `New library…`, then `Find every use` (Shift+F12) and `Help` (F1); that of a type has no `Run`; that of a function or a type of a shipped library has `Open`,
    `Open in a window`, `Find every use` and `Help`, and that of a primitive the last two. The line clicked takes the keyboard;
  - `Run` opens the function and runs it as `Run` of its tab does (section 3), greyed when that one is (an input with no
    default, the web), with the reason on hover; for an error of the program, it leads there. On the line of a function that has the keyboard, F5 runs that function; on any
    other line, the function shown;
  - `Delete`, or the key Delete on a line that has the keyboard, deletes the file (`file.delete`) without asking, since it is
    one step of undo: the status bar says `Deleted psu/set_voltage.lcf. Ctrl+Z puts it back`. The tab or the window that shows it
    closes, and undo gives back the file, not the tab. The keyboard goes to the next line of the project, or from the last one to the
    line before; the key held deletes one file. A function that runs is not deleted until its run ends, since its tab has `Abort`, nor
    is a file over the size limit (`LC0006`), which undo could not put back: the entry is greyed, with the reason on hover. A text
    typed that does not read yet stays in the recovery folder ([commands.md](commands.md) 9.1);
  - a `+` in the header of the panel, in the left or the right area, has `New function…`, `New type ▸` and `New library…`, in the folder of the
    line that has the keyboard or had it last, else at the root, then `Add library…`;
  - the header and its menu have `Show the current function` too, which opens the folders above the function or the type of the tab
    shown, gives the keyboard to its line and scrolls to it (`view.show_in_project`), greyed when no tab is shown, with the reason on
    hover; and `Collapse all`, which folds every folder under the root line (`view.collapse_project`). The command palette has both,
    and shows the panel;
  - a function or a type open in a window of its own has a mark at the end of its line, the icon of a window. A click takes
    the line and leaves that window where it is; a double click, or Enter, brings it to the front (section 9). While
    every function has its window, a click brings it to the front too, and the keyboard stays on the line, unless the setting
    `view.click_raises_window` is off; a click on what has no window only takes the line.

  *(planned)* A filter field on top, as `Palette` has, keeps the lines whose name holds what is typed and the folders that hold one
  (#445).

- **`Palette`**: the functions the project can call, grouped by library, with a search field on top that searches as
  quick insertion does (notation 2.6), which filters both its views alike. A function dragged onto the canvas, from
  either view, is a node added there (`node.add`). Two views of the same functions, chosen in a menu … after the search
  field and kept for the user with the state of the window (#445, #541): **blocks
  and names**, the default, a grid of each function drawn as its call draws it (its outline, its icon, its band), about
  1.25 times its size on the canvas, its name under it, grouped by library as the list is, the name
  without its library under the title of the group (`add` under `core`) and the call in a search (`core.add`), a box of
  the size of a block of a primitive until its block comes; a type, or a function
  that gives no block, is a neutral box with its name, for good; and **list**, a line
  each, with the operator of a function that has one (notation 2.6).
  *(proposed)* (#445): a third, **blocks only**, the same grid, tighter, the name on hover. When the view that has the focus is `Panel`, the palette lists the kinds of the elements instead (section 3), as a grid in two groups, Controls
  then Indicators, each kind drawn as it is on the panel at its least size, its name under it, or as a list of their
  names, chosen in the menu … after its title and kept for the user (#513).
  A private function or type of a library of the project (spec 4.4) is there only while a function of its library is shown, since only
  the files directly in its folder can name it; so it is in every list that offers a name to a function: quick insertion, the
  values of a constant, the types, the completion of `Text`.
  The structures are the first group of the functions, `Structures`, open: five tiles, `match`, `handle`, `for`, `loop` and
  `events`, each with its mark. A click on one takes it as a tool, whose two points draw it on the canvas; a drag places
  it at its default size (notation 2.7). The group `Constants` follows it: four tiles, `number`, `text`,
  `true / false` and `array`; one dragged onto the canvas is a named constant there
  (`constant.add`), its field open, or the list of `true` and `false`. Escape keeps the constant with
  its first value *(proposed)*: `0.0`, `""`, `false` or `[0.0]`. The search finds the tiles by their name.
- **`Search`**: where the project says a text, from the field at its top, or every use of a function, of a type or of an
  element of a front panel, from `Find every use`. One list shows the last of the two that was asked.
  - **The field** looks for its text in the names, in the constants as the diagram shows them (`240 V`) and in the
    documentation and the comments ([commands.md](commands.md) 6.2, `project.search`). The search is made as the text is typed, a moment after the last
    letter, and the list keeps its lines until those of the new text come. Two toggles in the field: `Match case` and `Whole word`, off at first.
    Under it, what to look in: `Names`, `Constants` and `Documentation`, on at first, and `Libraries`, off at first: the shipped ones, but those of primitives (`core`), which have no diagram.
    Enter searches at once and goes to the first result, and the down arrow goes to the list. Each result has the icon of its kind, and what was
    found is marked in its text, whose start gives way when the panel is narrow.
  - **On the diagram**, while the view shows, the nodes and the terminals of the results listed have a yellow halo, a structure its outline alone, in every function shown, and the result
    clicked is selected too. The field of `Find…` (section 3), once it holds a text, marks its own in its function instead. Uses are not marked.
  - **A click on a result** is a click on a use, below. A result of the function itself, its name or a line of its
    documentation, shows the function with nothing selected; a line that describes an input or an output selects its terminal, and a comment
    the node under it. A value that an arm yields, or its pattern, selects the structure and shows that arm. A search that took too long stops, and the first line says so.
  - **`Find every use`** (Shift+F12, `ide.find_uses`) empties the field. It gives what the check resolves (`project.uses`), never a search in the text: not a function
    of the same name in another library, nor a name in a comment. A function passed by its name counts, and so do a type in a
    signature and an element named by `ui.get`, `ui.set` or an argument.
  - **Where it is asked.** The entry is in the menu of a right click: on a function or a type in `Project`, those of a shipped
    library and a primitive included, whose uses are those of the project; on a function or a type in `Palette`; on the title of a tab; on
    a node that calls a function; on the header of a type in the view `Type`; on an element in the view `Panel`. The key takes the
    line of `Project` that has the keyboard. Else it takes, as the menu `Go` and the command palette do, the element selected on the panel that has
    the keyboard; the call selected on the canvas; in the view `Text`, the function or the type at the cursor; else the function or the type
    that the tab shows. With something else selected on the canvas, or several elements on the panel, the status bar says why nothing is looked for.
  - **The list** starts with what is looked for, how many uses it has and in how many functions and types. Then a line for each
    function or type that has some, with their number, which folds; under it a line for each node, with the first line of its
    text and the number of that line. A type or an output of the signature, and what draws no node, have a line too. 1000 uses or results at most are
    listed, and the first line says when there are more. The files that do not read are listed at the end: their uses, or their results, are missing.
  - **A click on a use** shows its function in preview (section 3), selects the node alone and puts it in the middle of the
    canvas, once the arm that hides it is shown. A tab that shows the diagram, the panel or the text keeps its view, and `Text`
    goes to the line; one that shows neither what is selected nor the text goes to `Diagram`, or to `Panel` for an element. A double click, or Enter, keeps the
    tab and gives it the keyboard. The keys go through the list as through that of `Project`; it has the keyboard once the uses are found.
  - **After a change of the project**, the list stays as it was found, and says so, with `Search again`: it never moves
    under the pointer by itself. A click on a node with no name, which the list knows by its line, then shows its function
    alone, since another node can be on that line; the status bar says so.
  - Before any search, the panel says how to make one.
- **`Git`** *(proposed)* (#445): the branch, the files changed and the commit, its icon in
  the bar on the left (section 2). Later, the diff of a function drawn: its two diagrams, what changed marked, which the
  text of a `.lcf` makes possible; its own issue when it comes. A folder that is not in a repository shows a line that
  says so; on the web, which holds the project in memory (section 12), the view is not there.
- **`Inspector`**: what the selection is. A header says its name and, on the right, what it is: `node`, `wire`, `input of the
  function`, `control of the panel`, `function`… What it is comes first, with no title, then sections under a thin line, whose title folds them;
  the window keeps which are folded, by their title, whatever is selected, and at first none is. Every section has the
  same column of names, a row the height of a line of `Project`, and a field goes to the edge. Nothing is wider than the
  panel: a name or a value too long is cut, whole on hover, and a signature wraps in its box. By selection:
  - one node: its function and its line; `Last run`, its values of the last run; `Placement`, the choices below. The
    signature and the documentation of its function are in the help, below. The name of the value it gives is a field, "Name"
    (`value.rename`), and the node stays selected by its new name; a node that gives several has a field for each, under
    the name of its output. The name of an output of the function is not edited there, since `signature.rename` changes
    it, nor is a label (#741);
  - one wire: its type, its source and its destination; `Last run`, its value; `Placement`, its route, with "Arrange this
    wire" when it has a `via` line;
  - one terminal of the frame: its name, its type, its default, each a field (`signature.rename`,
    `signature.set_type`, `signature.set_default`), and it stays selected by its new name; `Description`; `Placement`, with its height on its edge
    (`terminal.move`); then "Remove this input" or "Remove this output" (`signature.remove`). `Description` says what the
    input or the output is, for whoever calls the function: the file writes it with `///` before that parameter or that
    output (`signature.set_doc`), and an empty text removes it. One with a line of more than 200 characters, which
    `functions.list` cuts, is shown there and edited in the view `Text`. An input has a field "Kind",
    Value or Element (spec 10.1): `signature.set_type` with `element T` or `T`, the type kept; an input with a default
    loses it in the same step, `signature.set_default` with `null` first in one `commands.batch`, since an element
    parameter has none; an element parameter shows no default, and the type chosen in the list keeps `element`
    (#525). What read the input reads it no more, so the diagram is kept until the button of its band, or an undo (section 3, #1377).
    "Panel" says which element shows an input or an output, or that none does;
  - nothing: the function itself, with its file, its problems and its signature; `Documentation`, a field
    (`function.set_doc`), with the same limit as a description; `Terminals`, each input and output with its type, a field
    as on the terminal selected (`signature.set_type`, which keeps `element`); `Drawing`, its `frame size` and its number of
    nodes. "Add input" and "Add output" under the terminals take a name and,
    for an input, a default, then the type from the list of types of notation 2.4 (`signature.add`), which opens on the
    type of the default (notation 2.6); the type of a terminal is chosen from that list too;
  - several: how many, and `Placement` of the nodes among them.

  What leaves the drawing is selected no more, whether it is deleted, undone or taken out of the file by another program: the `Inspector` then
  shows what is left of the selection, or the function.

  `Placement` has the position as a choice, `Automatic` or `Fixed`: `Fixed` fixes the thing where it is drawn (`node.place`,
  `terminal.move`, `panel.move`), and `Automatic` gives it back to the automatic placement, which can move it at once (`layout.arrange`).
  A place typed fixes it too. For several nodes, neither is lit when some are fixed and others not, and a click is for
  all, one step. The view of a node is a list, `Default`, `Standard` or `Compact` (`node.set_view`).

  A field changed in the inspector calls the command of the same gesture, and is one step of the history. A text or a
  number in which the user changes nothing calls none, even when an agent or another window changed that value
  meanwhile. A path of Windows pasted between quotes in a text of an element of the panel, its `label` or the `default` of a
  `text_box`, loses them (#1353), as in a constant ([diagram-editing.md](diagram-editing.md) 2.7). The default of an input
  is a value of the language: pasted there, with or without quotes, such a path is a text, `"C:\\data\\a.txt"`, whose
  quotes are not written again between those of a text.

  The `Inspector` shows and changes what is selected, and the help (next) explains it, so that nothing is there twice.
- **The help**: a panel under the `Inspector`, in the same area, folded or shown, whose height does not change with what it
  holds: a longer help scrolls. At first it is shown, on the lower 40 %. A drag of the line over it changes its height, a
  double click on that line gives the first height back, and a click on its title folds it or shows it; the window keeps both for
  the user, and `Reset panels` puts them back. It explains, and changes nothing.
  - **What it speaks of** follows the selection of the canvas, as the `Inspector`. With a terminal of a node selected, it
    stays on the node, except on the edge of a loop (below), and marks that terminal where it names it: on the block, and in the list, whose line comes into view. F1 makes it speak of what the user touched
    last, until the selection changes: what is under the pointer in a panel, when the pointer moved since the last key and the
    last click; else what the last click was on in a panel, when no key came since, or the line of `Project` or of `Problems`
    that has the keyboard; else the selection. So a
    pointer left over a panel takes nothing from who works with the keys. Over the `Inspector`, it is on what is selected.
    `Help` in a context menu is on what the menu is on.
  - **F1**, and `Help > Help for this panel`, show it and give it the keyboard: the arrows, Page Up, Page Down, Home and End
    scroll it. F1 again gives the keyboard back to where it was, and the help stays shown; with the pointer on another line or
    another panel meanwhile, it goes on to that one instead, and keeps the keyboard. In a text field, F1 shows the
    help and leaves the keyboard to the field; so it does in the view `Text`. In the window of a type, which has no
    `Inspector`, F1 brings the window of the project to the front with its help. `View > Help` shows it or folds it.

  It says:
  - of a node: the node drawn as on the canvas, a wire and a name at each of its terminals; the documentation of the
    function it calls; then its inputs and its outputs, each with its name, its type, its default and its description, and what a
    type variable of a terminal stands for (`T` of `core.and`: a bool or an integer without a unit; `A` of `core.div`: any number,
    or a `duration`). A
    node that makes a value of a type has the documentation of the type, with its fields or its variants;
  - of a structure, a wire, a constant or a terminal of the function: what it is and what can be done with it, a wire by what it
    carries;
  - of a square on the edge of a loop, or a terminal beside it: what crosses there, a carry, a `collect`, a `last` or the clause of a
    `for`. On any other square, it stays on the structure;
  - of a canvas with nothing selected: the first gestures (Space adds a node, a drag from a terminal draws a wire);
  - of a diagnostic: its message, what to do (its fixes, else a sentence for the family of its code), then what its code means, the
    first sentence of its line in [cli.md](cli.md) 5. F1 takes the line of `Problems` under the pointer, else the last one clicked;
  - of a line of `Project` or of `Palette`, and of a panel or a view: what it is, or what it is for. A function or a type has there
    the help of a node that calls it.

  A link at its end opens the page on the same subject, in the documents of LabCraft on GitHub as they were at the
  version that runs; the help of a function of the project has none. The text comes with LabCraft: without a network, the
  page behind the link alone is missing.
- **`Problems`**: the diagnostics of the project, a line for each file with its folder and the number of its problems, and under it a
  line for each problem, errors first: an icon in the colour of its severity, its code, its message, cut where the line ends, then
  its place in the file. The whole message is on hover. A click opens the function and selects the node; where the tab shows the text,
  the cursor goes to the place of the problem too, and a tab that shows the text alone stays on it. One on a file folds or unfolds
  it. The node comes into view when it is not, once the arm that hides it is shown; a tab that shows neither the diagram nor the
  text goes to `Diagram`. A problem that names no node, or whose function does not draw,
  only opens the function. **F8 and Shift+F8** (`Next problem`, `Previous problem`) go to the problem after the last one gone to, or before it,
  among those that the list has of the function shown, around its ends, as a click does, and give the function the keyboard.
  That problem is lit in the list, which scrolls to it. When it is solved, F8 goes to the one that takes its place. The keys go through the lines as in `Project`: the arrows, Home, End, Page Up and Page
  Down, and Enter, which does what a click does. A filter by severity, and one for the function shown. The problems of
  LabCraft itself come first (section 2, "The messages"), whatever the filters, and the header counts them. A
  right click on a line has `Help` (F1), `Report a bug…` (section 2, "A report"), and `Copy`, which copies its place, its code and its message on one line, as `labcraft-cli check` writes them
  ([cli.md](cli.md) 4.1); a text not written yet and a problem of LabCraft have no code: their file, if they have one, with the line of an error of the text, and their message.
- **`Run`**: the run of the function shown, its status, its report and its trace, and the choice of the bench alone (#578; the clock is the toggle of the toolbar, section 3):
  a simulation file of the project or of `<labcraft>/`, or **Real hardware**, which runs without a simulation file.
  Until the user chooses, the first simulation file of the project, or Real hardware when it has none, so that a
  project with a simulated bench never reaches the hardware by surprise; in a copy of the examples, each of the seven
  runs on its own (section 10). A bench chosen is that of every function. In real
  time, real names reach the hardware ([io.md](io.md) 3 and 9), and a tinted line says so; on the simulated clock,
  Real hardware is the pure computation of a run with no simulation file, a real name giving `io.needs_real_time`,
  and the panel says No simulation. Where the host has no native library (the web), the bench with no file is said No
  simulation. While a run goes, it says how full each of its queues is, in a line of its own (`Queue readings: 2 of 8`), at most
  100 of them (`run.queues`, [commands.md](commands.md) 6.4). `Values of the last run` is beside `Open a trace…`, and goes back from a trace opened to the values of the last run; it is
  greyed otherwise, since they are shown already, or no run wrote a trace. Under how the run ended, each error that it lost (spec 7.5) has a line
  in the colour of a warning, for the first 100: the node whose `err` output is wired nowhere, how many times, and the error
  (`text lost an error: file.not_found: …`), a node with no name by the function that it calls (`file.read_text lost an error: …`), and one of another function than the one that was run after that function (`half › volts lost an error: …`); a click goes to the node. When the user starts a run in the window (F5, the button, the menu, the command palette, `Run` of a line
  of `Project`), the panel comes in front of the others of its area, but not of `Console`, where the user reads the lines of the run; an area that is folded stays folded, and the status bar
  says how the run ended (section 2). A run of an agent, or of the operator window, leaves the panels as they are.
  A run that does not start for an error, `Run` greyed (section 3) or a run refused, is said in the colour of an error, with the node and the code last:
  "Not run: the required input `b` of `core.add` is not wired (LC2101)". A click on it goes there, `Run` staying in front. A line sets apart
  what is under it, of an earlier run: its outputs, after `Last run:`, and its trace. Of `Run` greyed, the panel says so once the user has tried it, until the error is gone.
- **`Console`**: the lines that the run of the function shown writes with `console.write_line`, as they come, each with its time; a new run of the
  function starts it again ([io.md](io.md) 5), and while it goes and has written nothing, the panel says so. A line wider than the panel is cut with `…`, and
  shows whole on hover. Its tab counts them, as `Console (2)`. A right click on a line has `Copy`, which copies the whole
  text that the program wrote at once, on several lines or not, without its time; a text that the report cuts ([commands.md](commands.md) 5) ends
  with `…`, in the row and in the copy. Moved to another area, it leaves
  `Run` in front where it was, and shows the lines while `Run` shows how the run ends.

**Libraries** (spec 4.2 to 4.4, [commands.md](commands.md) 9.12). In `Project`:

- **`New library…`**, in the `+`, in the menus of the tree and in the command palette, opens a field in place in the tree, as
  `New function…` does; Enter makes the library (`library.create`) and opens its page. No function is made in it, and it has its line
  while it is empty. A name that is taken, that is one of LabCraft or that no library can have is said under the field as it is typed, and
  Enter writes nothing then.
- The menu of a library has `Open` (Enter), which opens its page, and `Open in a window` (`Dock` for one that has a window of its own) first.
- A private function or type is in weak text, with a padlock after its name; what the padlock means is on hover, and said to a screen reader.
- **`Move to ▸`**, in the menu of a function or a type of the project, lists the libraries of the project, then its root, and ends with
  `New library…`. The one that holds it already is greyed. A choice moves the file and every call follows, in one step (`library.move`): no
  block moves on a diagram, and a tab or a window that shows the function goes on. The status bar says what moved and where, which
  key puts it back, and the names that were private and are public there. Its line, in its new place, has the keyboard.
  - `New library…` opens the field of a library at the root of the tree, and says under it what goes there: Enter makes the library and moves
    the function or the type into it, in one step too.
  - When something would stay behind that could no longer be called, or two libraries would use each other, nothing is written and a dialog
    says why, names what has to move too, and offers `Move both` (`Move all 3`), or `Cancel`. Past four names it gives the first three and how many
    others there are, over a list of all the files. What `Move both` sends is judged again: when the project has changed since, the dialog comes back with what
    it needs now. When no move of more files would do, there is no dialog: the status bar says why.
  - A name that the new library cannot have is refused under its field, where another can be typed. Any other refusal is in the status bar.

- **`Added libraries`**, a group between the project and `Shipped libraries`, there when the project has some, open at first: a line
  for each library of `dependencies`, with its version and `linked`, or in red `not found`, or `not linked` when the project cannot use it
  for another reason. Under it, its functions and its types, read
  only, as those of a shipped library, the private ones too, then its sub-libraries. Its menu: `Open` (Enter), `Open in a window`,
  `Edit the original in its window`, `Copy into the project`, `Choose another folder…`, `Remove the link`, `Help`. What needs the
  library is greyed for one that is not found or not linked, with why.
- **`Edit the original in its window`** opens the nearest folder above the library that a session opened once (it
  holds `.labcraft/`, as for a file opened from the system, section 10), with the page of the library shown; else the
  folder of the library, which shows its page when its manifest gives it a name. So a rename made there also reaches the project where the library was born. A window that shows that project
  already shows the page.
- **`Copy into the project`** says in the status bar
  `Copied meas into the project: it no longer follows ../bench_a/meas`, and which files it left out. When another library of
  `dependencies` uses one that would be copied with it, a dialog names it and offers `Copy both` (`Copy all 3`), or `Cancel`. Its tabs
  stay open, and so do they when undo gives the link back.
- **`Choose another folder…`** asks for the folder; one that holds another library is refused, and the status bar says why.
- **When a linked library changed** since the project was last open here, the status bar says once
  `meas changed since you last opened this project. Open its page`, until the user is there, and a click opens its page. One that only
  another library brings is named too, and has no page.

**The dialog `Add library`**. `Add library…`, in the `+` of `Project`, in the menu of the root line and in the command palette,
asks for the folder of a library, typed in its field or chosen by `Choose…`, then shows what is in it: blocks of its public functions, as many as a row holds, its name, its version, its
description, how many public functions it has and what it calls. Two choices follow, each with what it means:
`Link to the folder`, the default, and `Copy into the project`, which names the libraries that it brings. The button names the library: `Add meas`. Once it is added, its line in
`Project` has the keyboard.

What stops it is said in the dialog before the click (`library.look`), and the button is greyed: the folder holds no library; the name
is taken, and by which one; a library that it calls is missing, and its name. On another drive, `Link to the folder`
is greyed, with why, and the copy is chosen. A copy that another linked library needs too is greyed: the dialog
says to link this one first, then to copy them together by its menu. A folder typed is looked at once the keys stop for 0.4 s *(proposed)*, or on Enter; Enter adds
the library once it is known, and looks again at a folder that was refused. Nothing said of a folder stays for the next one: what the
session answers to an `Add` once the dialog is closed, or shows another folder, is said in the status bar.

On the web, the entry is greyed, with why: the page cannot read a folder outside the project, and no more can `Choose another folder…`
and `Edit the original in its window`. A folder dropped on the
page is read with its manifests `labcraft.toml`, which `Download` puts in the zip (section 12 names them beside the
program files).

In `Problems`:

- `LC2027` has `Make to_volts public in meas` under it when `meas` is a library of the project, one step of undo (`library.set_private`);
  none when it is linked. A click on a problem of the manifest of a library opens its text, unless it names a function.
- `LC0109`, in the manifest of the project, has under it
  `Ask whoever gave you this project for the folder meas, then choose it here.`, `Choose its folder…` (`library.set_folder`) and
  `Remove the link` (`library.unlink`), one under the other in a narrow panel. On the web, where its message says what to do, it has `Remove the link` alone.

## 5. The command palette

Ctrl+Shift+P, or a click on the field of the top bar (notation 2.6); in Firefox, which keeps Ctrl+Shift+P for itself, the field of the top bar opens it. It lists every command of the IDE, by its
name, with its key and, on hover, its sentence, the views, the areas and the views of a tab each by its own name, searched as quick insertion searches; Enter runs it, and a command that needs parameters opens
them in a small form. Typed as an id followed by a JSON object, `node.add {"call": "core.ge"}`, it runs that command
with those parameters, and a badge says whether the object is valid before Enter. The commands that the user cannot
run now are listed, greyed, with the reason.

**Ctrl+P** *(planned)* (#445) opens the same field, as one
palette whose first character chooses what it lists, as in VS Code. Ctrl+Shift+P and a click on the field of the
top bar open it with `>` typed, so that they still list the commands:

| Typed first | Lists | Enter |
|---|---|---|
| nothing | the functions and the types of the project and of its libraries, by their name or their file, the recent first | opens it in its tab, a jump (section 3) |
| `>` | the commands; `>` followed by an id and a JSON object runs that command, as this section says above | runs it, as this section says above |
| `@` | the nodes of the diagram shown, by their name, their label or the function they call | selects the node and brings it into view |
| `:` | a line of the `Text` view of the function shown, by its number | opens `Text` on that line |

Backspace over the first character goes back to the list of the project. Each list is searched as quick insertion
searches (notation 2.6).

## 6. What is planned

**What is planned has a panel.** Three features to come have their place in the window, a real panel that opens, moves and
folds as the others do:

| Panel | Where | What it will do | What can be done today |
|---|---|---|---|
| `Build` | The left area, its icon in the bar on the left | Make a program that starts without LabCraft; keep a list of targets, each saying where the program runs (D-24, #932) | Open the operator window (section 9) |
| `Debug` | The bottom area, a tab beside `Run`, since one debugs with the diagram in view; no icon there (section 2) | Stop a run at a node, then go on step by step; watch a value while the program runs (#933) | Show the values on the wires; show the values of the last run |
| `Agent` | The right area, its icon in the bar on the right | Talk with an AI agent in the window; see what it changes on the diagram, and undo it (#788) | Connect an AI agent over MCP (section 8) |

Each has the same parts: its name and the word Planned; "What it will do", two sentences; "Today", the commands that do a
part of it already, as buttons; "Follow it on GitHub", its issue in the browser; and a sketch, said to be a sketch and not
the real panel, which takes no click and no key. It gives no date, no milestone and no code name. `View`, and
`Run > Build`, open them as any panel. In a wide area the sketch is beside the text, and in a low one, as the bottom area is by
default, "Today" is beside "What it will do", so that its buttons show without scrolling. Nothing else is announced in the window: no entry of a menu, a toolbar or the
command palette is greyed because it is planned.

A button has the name, the key and the sentence of its command, and acts on the function that the menus act on (section 9). One that turns something on and off shows its state; one
that cannot run now is greyed, and its hover says why. In `Agent`, "Today" names the agents that work on the project, with
a button that opens their menu (section 8); on the web, which connects none, it says to connect one from the desktop app.
With AI off, `Agent` is nowhere, and its command says why.

The panels are **data**, a list shipped with the IDE (name, sentences, commands of today, link, sketch), not code per panel;
when the feature ships, its real panel takes the same place.

The window has no modes: the front panel is a view of the tab (section 3), with the kinds of the elements in the `Palette`
and the element selected in the `Inspector`.

`Run > Real hardware` ([io.md](io.md) 9) chooses, as the `Run` panel does (section 4),
to run on real instruments and devices instead of the simulator, and a second time gives back the simulation file chosen
last, or the one by default when none was chosen (with none, Real hardware stays); they are resources that a program touches, not a
target: "target" is kept for `Build` and deployment.

## 7. The text of a function

The `Text` view (the `Text` panel of commands.md 9.1 and of notation 2.6) edits the file as the developer writes it; when the text is written, and what happens to a text that
does not read, is in [commands.md](commands.md) 9.1. It has: the colours of the tokens of the language, from the
lexer of LabCraft itself, so that it never disagrees with `check`; the diagnostics underlined, with their message on
hover and in `Problems`; completion of names (functions, values, types, keywords of the section it is in) in a popup,
opened by typing or by Ctrl+Space, taken with Enter or Tab; the name under the pointer at rest (the signature of a
function, the type of a value) on hover; "Go to definition" (F12, or Ctrl+click, Cmd+click on a Mac), to the line that binds a
value or to the tab of a function or of a type of the project; "Find every use" (Shift+F12) of the function or of the type at the cursor, listed in
`Search` (section 4); "Find…" (Ctrl+F), a text in it (section 3); "Format file" (Shift+Alt+F,
Cmd+Option+L on a Mac, `file.format`) once the text typed is written; one
cursor; the keys of a text field (notation 2.6). Between two checks, the diagnostics underlined follow what is typed,
and the error of a text that does not parse is underlined and in `Problems` too.
A right click has `Cut`, `Copy`, `Paste` and `Select all`, then `Go to definition`, then `Format file`, each as its key does it. It
puts the cursor where it is, unless it is on the selection, which it keeps. In a text that is read only, `Cut`, `Paste` and `Format
file` are greyed and say why.
Multiple cursors and folding come later.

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
project, it starts headless, so that an agent never writes into a project other than the one it was started
on, unless the user says so in a window, as follows.

- **A client started elsewhere**. A client with a window of its own may start the
  server in a folder of its own, not where the user works. When `mcp` starts with no `--project` in a folder that no
  window shows while windows show other projects, each of those windows asks, over whatever the user is doing, as the
  first connection asks: "CLIENT started in FOLDER. Work on PROJECT instead?", with **Work here** and **Leave it in
  FOLDER**, and a box that keeps the answer. Its buttons call the command of the window `agents.answer_project`
  ([commands.md](commands.md) 6.7). The first Work here takes the agent: the server attaches to that window, which
  asks next for the policy of that client on PROJECT, unless one is kept, and the other windows take their question
  away. Leave it takes the question of that window away; when every window has left it, or none answered in 60 s
  from the moment the server asked, the server stays headless on its folder, and a Work here given later
  takes nothing and keeps nothing. Meanwhile the agent waits: `initialize` is answered at once, and its first call of
  a tool waits for the answer, whose result says on which project it works ([mcp.md](mcp.md) 1 and 4). Kept, a Work here answers the next start of that client in that folder without asking, while a window shows
  PROJECT and none shows FOLDER (`ai.projects`, commands.md 9.7); a Leave it is never kept. With no window open, with
  `--project`, or from a window whose switch of AI is off, nothing is asked.

- **The first connection of a client asks** (the one exception to D-18). The
  window names the client and the project, and offers three policies, by the `effects` of each command
  (commands.md 1): **Ask** (a command with no effect runs; one with `files` or `run` waits for the user's answer),
  **Edits** (`files` runs; `run` asks), **All** (`files` and `run` run, on the simulator). `history.undo` and
  `history.redo` count as `files`. A question waits 60 s; with no answer, the command is
  `agent.not_allowed`, and so is a connection refused or not answered. No policy reaches a real instrument:
  a run of the agent that opens a real endpoint or a file outside the project waits, and the window asks, endpoint by
  endpoint or folder by folder, For this run, Until the window closes, or Refuse; refused or not answered in 60 s,
  the open gets `io.not_allowed`, an error of the run, not of the command ([io.md](io.md) 4). Those answers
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
  for this connection, and keeps that policy for that client and that project when the user asks. The menu calls the commands of the window `agents.disconnect` and `agents.set_policy`
  ([commands.md](commands.md) 6.7), which the command palette and a key call as well, and an agent never. Its edits go into the one history, signed with its name (commands.md 9.1, 9.5); the nodes and
  wires it touched are highlighted for 2 s: a node new, changed or moved, a wire new or whose waypoints
  moved; an edit in a function that is not shown puts a dot on its tab, until it is shown; a short notice says what
  it did, for 8 s, with Show, which shows the function and highlights again what it touched there if a
  window showed it, and Undo, which undoes that step while it is the last one.
- **One switch for AI**, in the settings (`ai.enabled`, commands.md 9.7), on by default: off, the agents attached are
  disconnected, and the window takes every trace of AI out of it, the pill and the notices included, and
  the panel `Agent`, its icon and its entry in `View`. The window still
  answers on its channel, to refuse: a `labcraft-cli mcp` started on its project then stops and says why, rather than
  edit the project from a session of its own. The policies kept, and the projects
  kept for a client started elsewhere, are listed under it, each with what removes it.
- **Connect an AI agent**, in `Help`, on the start page and in the panel `Agent` (section 6), writes the entry of the server in the configuration of
  the MCP clients found on the computer, changing nothing else in those files, as `labcraft-cli mcp setup` does with
  the `labcraft-cli` installed beside the IDE ([mcp.md](mcp.md) 9). A dialog then says, a line for each client, what
  it did, and that the clients written must be restarted. It writes only when the user asks, never at a launch.
  With the switch of AI off, it is not there.
- **Its files.** An agent reads and writes only the project of its window, as `labcraft-cli mcp --project DIR`.

A chat with the agent inside the window, in the panel `Agent`, and a visible pointer of the agent, are left for later
(section 13).

## 9. Windows

- **One project per window.** `Open folder` and `New project` from a window that shows a project open another window.
  The windows of one project share its session.
- **Detached windows**. A tab of a function, or of a type (section 3), can be
  detached into a window of the system, and docked back; the window of a type has its text, and `Dock`. That window has the views of its function, its own canvas and its own inspector, for its
  own selection; the menus stay in the window of the project, which keeps `Project`, `Palette`, `Problems` and `Run`.
  Ctrl+Z, in any window of the project, undoes the last step of the project.
- **A real window of the system** (#185 and #463). A detached window
  has its place in the taskbar, minimizes and maximizes as the other windows of the desktop do, and has a bar of its
  own: the mark of LabCraft, a button back to the window of the project, the name of its function or of its type in the
  middle, and, where the desktop draws none, the buttons of the window. An empty part of the bar moves the window and a double click acts as the desktop says, as
  on the top bar (section 2). The window, not the dock, draws it: no tab strip, no title row of the dock over it.
- **A detached window, in use**. It holds one function: a tab dropped on it is
  refused. Its toolbar has the views, `Fit`, `Dock`, and two toggles: the palette of functions, on the left and hidden until
  the user shows it, and its inspector, on the right and shown until the user hides it. Each window has its own: a toggle,
  its command and F1 change the window that has focus alone, and a new window opens with the last choice made in any of them. A tab is detached by
  `Open in a window` in its toolbar or its menu, by the command palette, or by dragging it out of the window, and docked again by
  `Dock`, in its toolbar or in the menu of its line in `Project`, all of them by `View > Appearance > Dock all windows` or by `view.reset_layout` (on the web, by dragging it back too); closing the window closes the tab. A detached
  window opens where the last one was, at its size, maximized when it was, a second screen included; when a window is there
  already, it opens a little lower and to the right of it, not maximized. The window that
  has focus is the one the keys, the command palette and the commands that take the function shown act on (`Fit`, `Actual size`, a
  view, Ctrl+W, a trace opened by hand); Ctrl+Z still undoes the last step of the project. `Problems` and `Run` follow
  that window, and stay on its function when a click in it leads to them, until the user presses anywhere else in the
  window of the project, starts a run, or goes back to a detached window; the inspector of the window of the project stays on its function. Each window shows the values of the last run of its function.
- **With their project** (section 3), the detached windows come back where they were, at their size, maximized when they
  were, each with its palette and its inspector, and in front of the window of the project; one whose screen is no longer there comes to a screen that is,
  whole, and the project keeps its place on the screen that is gone until the user moves it or changes its size. None takes the keyboard, which goes to the tab shown; while every function has its window, the last one takes it.
- **The status bar of a detached window** of the system has the middle of that of the window of the project (section 2,
  "The messages"), so that a refusal is said where the user works; then, on its right, the line and the column of the cursor
  in the view `Text`, and the zoom of its canvas, with its menu. The file, where a run would go and the colours by type stay in the
  status bar of the window of the project, for the function of the window that has focus. On the web, a detached tab floats
  in the page and has no status bar: that of the page speaks for it.
- **Around a detached window**. It has no bar of icons: its two toggles, `Palette` and `Inspector`, in the order of
  the sides that they show, are enough. At the left of its own bar, `← bench`, the name of the project, brings the window of
  the project to the front. `Project` marks the functions that have a window (section 4). There is no menu `Window`.
  Its help is under its inspector, and F1 in it shows both.
  While every function has its window, F1 in the window of the project, which has no `Inspector`, shows the help
  in the window of the function used last, which comes to the front; with none open, the status bar says so.
- **A screen unplugged**. On Windows, the system brings the windows that were on it to a screen that is there, and puts
  them back when that screen returns; LabCraft adds nothing to it.
- **Every function in its window** (#472): a mode for those who work on several screens, or like a window for
  each thing.
  - It is a setting of the user, `view.functions_in_windows` ([commands.md](commands.md) 9.7), off by default; its button
    is in the top bar, since it changes the interface and not one function, and its entry in `View > Appearance`.
  - **On**, every tab becomes a window, and so does each function or type opened after. There is no preview (section 3): a
    single click in `Project` on what has no window only takes its line, and a double click, or Enter, opens it in its window, with
    the keyboard. A single click on what has its window brings it to the front and leaves the keyboard in `Project` (a moment later
    when it is over the line, for the second click of a double click), unless the setting `view.click_raises_window` is off. A
    function that an agent shows has its window too, which does not take the keyboard. A project opened with the mode on shows
    in their windows what it had open (section 3), or its first function when there is nothing to reopen.
  - **The column.** With no tab left, the window of the project has no centre and no `Inspector`: it becomes a narrow column,
    the bar of icons on its left, with `Project` or the view chosen; `Run` and `Problems` are at its bottom, folded until they
    are asked for, at the height that the user gives them; its top does not fold. The menus and the keys that take the function
    shown (`Run`, Ctrl+W, a trace opened by hand) act there on the function where the user worked last. A view of the right area is with those of the left one there. The
    column stays while the mode is on, even with no window open. `Agent` is among its icons (section 6).
  - **Its place and its size.** The window keeps its place and its height, and is 340 wide the first time, 280 at least;
    maximized, it goes to the left edge of its screen, over the whole height. The width of the column and that of the whole
    window are kept, each as the user left it. The rule of a narrow window (section 2) does not hold for the column, whatever
    its width.
  - **Its top** has rows: the name of the project, whose hover gives the whole path, the button `Report a bug` and the buttons of the window; the menus,
    those that have no room under a `…`, with undo and redo; the field of the command palette, Back and Forward before it, and the buttons of the
    interface. The button of a newer version, as long as the row allows, and an agent attached, when there are, have a row under them. The house and the
    three toggles of the areas are not there. Its status bar says how many windows are open, then, where it has the room and no message needs
    it, the file of the function where the user works, and where a run of it would go.
  - **`Settings`** (section 2) opens in a window of the system of its own, since the column has no room for it: 720 wide inside its edges, at the
    centre of the screen of the window of the project, and less high on a low screen. It keeps its size, has round corners where Windows rounds those of the others, and has the line of its title, with
    the cross alone, in place of a bar (on macOS the buttons of the system take the place of the cross, and a desktop that draws the frames of its windows draws
    this one); a drag of that line moves it anywhere, another screen included. While it is
    open, the window of the project takes no click and no key, as behind any dialog, and a click in it brings `Settings`
    to the front; the windows of the functions stay in use. In its window, the key of `Abort` is the only one of the window of the project that acts. Asked for again, from any window, it comes to the
    front. `Close`, the cross, Escape or the system closes it, and the window that had the keyboard as it opened has it again.
    Turned on from `Settings`, the mode moves it to its window at once, with its search; turned off from there, it leaves it in its window until it is closed.
  - **`Dock`** is greyed in these windows, with the reason on hover: a function is a tab again when the mode is off. The start
    page, opened by `File > Start page`, gives the window of the project its width back until a function is opened.
  - **Off again**, every window is a tab, the function where the user works shown, and the window of the project takes back its
    width and its centre. Turned on once more, the windows open in cascade, not where each one was. While the mode is on,
    `Reset panels` resets the bars and the areas, and leaves the windows.
  - On the web, which has one window of the browser, and on a desktop that does not say where windows are (Wayland), the
    entry and the button are greyed and say so, and the setting changes nothing.
- **Back and Forward** (section 3) have one history, that of the project, for all its windows: a jump
  made in a detached window opens the function as a double click does, and Back brings the window it came from to the
  front, or opens the function in the window of the project when that one is closed.
- **With several windows** *(planned)* (#445): the agent stays with
  the window of the project (sections 2 and 8); each window, the window of the project included, has its own inspector,
  for its own selection.
- **`Panel` beside `Diagram`** (#445): the front panel of a function
  and its diagram, side by side, are a split of its tab, as `Text` and `Diagram` are (section 3), in a tab or in
  a detached window. Two windows to edit one function come only if users ask for them again.
- **The operator window**: the panel of a function for
  the one who runs a test, a window of the run and not of a tab, so the rule above, which is about editing, does not
  forbid it. `View > Operator window` (`view.operator_window`) opens it for the function of the tab shown, and the
  setting of the project `panel.operator_window` opens it with the project ([commands.md](commands.md) 9.9). It is a
  real window of the system, as a detached one; its bar has the mark of LabCraft and the name of the function, then
  `Run` and `Abort`, and under it the panel alone, as the view `Panel` draws it, at its size or scrolled, with no
  diagram, no menu, no palette and no editing: a click never selects nor moves. Before a run, the operator sets the
  controls: those that are inputs give the arguments of the run (an input with no default must be set before `Run`
  is enabled; one that has no element on the panel keeps `Run` greyed, and the bar names it), the others their value at its start (`set` at 0 s, commands.md 6.4). What was typed into a field is the operator's whatever ended the typing: `Run` takes it even when the click on `Run` is what ends it, and the field shows it during and after the run (#613). Text typed and not entered yet counts as set for `Run`, so an input with no default needs no Enter; a text the run cannot read is refused when `Run` starts, as it is when entered with Enter. The bar says why a value was refused, by the field, by `Run` or by the run that goes, until the operator changes a value or a run starts; the window of the project does not say it. `Run` runs the function in real
  time, whatever the toggle of the toolbar says (#578: an operator faces the bench), on the bench the `Run` panel of
  the window of the project chooses (a simulation file, or Real hardware, which the bar names): a run started there is started by the user, and asks no question ([io.md](io.md) 9). The Stop of a test
  is an element of its panel, which the program reads to end cleanly (spec 8.2); `Abort` comes after it, apart, and is
  `run.abort`. The values, the controls and the keys are those of the view `Panel` during a run, and a value typed
  before a run is read as there: a number typed alone into a `numeric` takes the unit it shows, and a value that the run
  would refuse, a unit of another dimension, is kept as typed and refused at `Run` (section 3, #610). One operator window
  per project; closing it closes no tab and stops no run. On the web, it is a floating panel, with `Run` greyed.
  The values the operator sets are the window's, never written to the file; a rename of the function keeps them, and
  leaves the window where it is; a value follows its control through a rename, its undo and its redo, and a
  control that takes a name left free starts with its own value:
  before a run a `numeric`, a `text_box`, a `switch` or a `dropdown` is set, and a `button` is operated only while a run
  goes; `Run` gives `run.start` the values of the controls as the window shows them, `panel` (commands.md 6.4), and the
  session splits them: a control that is an input gives its argument, another one set away from its starting value is set
  at 0 s. A `button` that is an input gives it released, as it is at rest, and never greys `Run`. After the run each control keeps its last value, the operator's or the run's, so that `Run`
  again runs with the same settings; the indicators start again empty with each run. Its keys are `Run` and `Abort`
  alone; it has no palette. The session holds it (`view.operator_window`, `view.close_operator_window`, commands.md
  6.5): it opens again only by the setting of the project, which only a project holds, at the place where the user left it.
- On the web there is one window of the browser: a detached tab becomes a panel floating in it.

## 10. Start, new and open

- **The start page** opens when the IDE starts with no folder, and from the house of the top bar. It is for someone who has
  never seen LabCraft:
  - on its left, the version, `New project…` and `Open folder…`, `Open a zip…` on the web (section 12), then, small, `Connect an AI agent…` and `Settings…`;
  - the recent projects first, when there are any: 12 at most, a project that is no longer there marked "not found", the
    check made off the window thread;
  - `Learn`: three help pages, each one screen long, which open in the browser: *Install and run an example*,
    *Draw your first program*, *Give it a panel and run it*. They are the files of `docs/help/`, read on GitHub as they were
    at the tag of the version, so that they say what this LabCraft does; a development version opens those of `main`;
  - `Examples`: the list under their link, by level, each with one sentence: **First steps**, with no instrument
    (`projectile`); **One instrument**, simulated (`read_voltage`, `check_voltage`); **A whole bench**, simulated
    (`two_benches`, `soak_bench`, `run_station`); **Real devices** (`first_bench`), which runs on its simulated ones too.
    The programs of the RFCs come last, a link.

  In a narrow room, such as the centre between two wide areas, its right goes under its left: nothing is cut.
- **`New project`** asks for a folder, makes it with a function `main` (`main.lcf`, `fn main() -> () {}`), and opens
  it with `main` shown. The root of a project needs no manifest (spec 1). `labcraft-cli new` makes the same project
  from a terminal ([cli.md](cli.md), section 11).
- **`Open folder`** opens any folder of `.lcf` files: the project is the folder (mcp.md 1).
- **A file opened from the system** (a double click on a `.lcf` or a `.lct` in the Explorer of Windows, or
  `labcraft FILE`) opens the nearest folder above it that a session opened once (it holds `.labcraft/`), else its own
  folder, and shows it in a tab that stays; a window that shows that project already shows it, and comes to the front
  ([cli.md](cli.md) 8). The `labcraft.toml` of a library opens the project above its folder, on the page of the library.
- **The seven examples** (`projectile`, `read_voltage`, `check_voltage`, `two_benches`, `soak_bench`, `run_station` and
  `first_bench`) are one project, the folder `examples/`, so one link, `The examples`, opens them all, on the first; the
  start page names the seven under it, as text. `The programs of the RFCs` is a second link.
- **Each of the seven runs with F5**: nothing to type, nothing to choose first. In a copy of the examples, however it is
  opened (the start page, the recent projects, a window of its own), the window knows the simulation file of each, and
  its runs go on it until the user chooses a bench in `Run` (section 4); when the file is gone, the window says so. A file
  of the copy, `.labcraft/examples`, says that it is one, in the zip of `Download` too: without it, the project is like
  any other. The web runs none ([architecture.md](architecture.md) 12.9).
- **The examples** open as a copy, never the files shipped with LabCraft; on the web, in memory (section 12). The copy
  holds the simulation files of the folder too. No folder is asked: the copy goes into `LabCraft` in the documents of the
  user, in a folder that names the version (`examples 0.9.0`, and `rfc 0.9.0` for the programs of the RFCs), and the
  status bar says where. Opened again, the same copy opens, with what the user changed in it: it is never written over.
  Renamed or deleted while no LabCraft has it
  open, the next opening makes a new one. A window that shows the copy already comes to the front. Another version makes a folder of its own; a development version
  has one too (`examples 0.9.0-dev`), kept while its examples change. Where the copy cannot be made there (no folder of
  documents, one that cannot be written, a folder of that name that is no copy), the window says why and asks for a folder.
  LabCraft closed in the middle of a copy leaves a folder `….unfinished-…` beside it, which can be deleted.

## 11. Pieces for other IDEs

LabCraft will not be the only IDE of its kind. The pieces of the window that are not about LabCraft are crates of
their own in this repository, which depend on no crate of LabCraft (a rule that `cargo xtask layers` gains with
them), with their own
documentation, MIT OR Apache-2.0; when they are stable, they are offered to `craft-libs`:

- the texts in the language of the window: `kit-i18n`, with no UI toolkit;
- the text component (section 7): `kit-text`, with no UI toolkit, and `kit-text-egui`, which paints it;
- the shell of the window, `kit-shell`: the top bar, the bars of icons, the toolbar of a tab, the header of a view, the line of a list or of a
  tree, the caps of the keys, the panel of a feature to come (section 6), a panel at the foot of another and the text to
  read in it (the help, section 4), the start page,
  the command palette and its JSON form, the inspector as a list of fields, what a text field keeps behind a dialog
  (section 2), the settings view (the tabs of the
  stores, the rail, the row and the marker, section 2), and the kinds of file that open in a tab
  with their views ("kind of file → its views", `kit_shell::kinds`), which the IDE fills (#364);
- the docking and the detached windows come from `craft-ui` and `craft-window`, the bar of a detached window from
  `kit-shell`; the keys from `craft-keymap` and the
  Craft runtime, the menus from `craft-menu`, the settings from `craft-settings`.

The canvas stays LabCraft's (`editor`), embeddable in another Craft app (D-27). Whether these pieces become a UI kit of
their own is decided when a second IDE starts.

## 12. The web

The web page is the same window, written once for the desktop and the browser. The
web page edits a project held in memory (the examples, or a folder or a zip dropped on it), which `Download` saves as a zip;
it has no agent attached, and a detached tab floats in the page (9). The settings of the user are kept in the
`localStorage` of the page, those of the project in its `.labcraft/config.toml`, in memory and in the zip. `Download`
(`File`, on the web only) saves `NAME.zip`, `NAME` being the name of the folder: every file the page holds but the
journal (the program files, the simulation files of an example, `.labcraft/config.toml` and `.labcraft/.gitignore`, `.labcraft/recovery/` when there) and
its empty folders. It still does once the session of the project stopped twice (`LC0099`), when no other command runs. A folder dropped on the page or chosen is read for its program files and its
`.labcraft/config.toml`, 1 MiB at most: a larger or unreadable one is left out, and the page says so; its other files
are not in the zip. A folder of more entries than a zip holds (65,534 files and empty folders) is refused when it
opens, and the page points to the desktop app. A zip dropped alone, or chosen with `Open a zip…` (`File` and the start
page, on the web only), opens as the folder it holds, read as a folder is: what `Download` saved opens again, but the simulation files of an
example. When all its entries are in one folder, the project is that folder, under its name; else the project has the
name of the zip. A zip that `Download` saved says so in its comment, `LabCraft project`, and one with an entry for its
root, `./`, holds the project too: each keeps its one folder. In a path, `\` counts as `/`, as Windows PowerShell 5.1
writes it. The folder `__MACOSX` that macOS adds does not count. The page refuses a zip of more than 128 MiB, a zip64, one that
is encrypted or damaged, one with an entry neither stored nor deflated, or with a path that leaves the folder or is
there twice; it says why, and the project open stays. A zip is unpacked away from the window, which never waits for it,
and given up after 10 s *(proposed)*. A zip in a folder, or among other files, none of them a program, is refused
too. Opening a folder of the computer to write it in place (the File System
Access API, which only Chromium has) is not built ([architecture.md](architecture.md), 12.9).

Its start page has `Learn` too (section 10): the first page says how to install LabCraft, and the second that the web page runs
no program. It holds the project in memory: an example opens as it is, with no copy and nothing written on a disk; `New project` makes `main` in memory; `Open folder` chooses a folder and `Open a zip` a zip, or one is
dropped on the page; no project is recent. The page holds one project: another replaces it, and when the project
changed (a file written, or a step in its history) the page asks first, as it does before it is left or reloaded; a
project saved by `Download` counts as unchanged until it changes again. A report (section 2) names the web page in place of an operating system, and has no `Send`. The page asks too while a text typed, in a
field or in a view `Text`, is not written yet. The address names the folder and the function shown.

## 13. Left for later

- The containers of the panel (a grid and a stack that follow the size of the window, tabs, a frame around a group,
  spec 11.5), a property of an element changed by the program, the kinds of a library, a value typed into a control
  kept as its default, an element dragged from the panel to the diagram as its `ui.get` or `ui.set`: theme M3.
- Drawing the icon by hand in `Block`, with a throwaway HTML prototype first.
- A chat with the agent inside the window, over the Agent Client Protocol (ACP), in the panel `Agent` (section 6, #788),
  and a visible pointer of the agent that acts out its commands.
- Trusting a project before a run that touches the world (#444).
- A view `Hardware`, the instruments and the ports of the project (resources, not targets).
- Keymap profiles (VS Code, JetBrains), a local history of the saves, a list of the features with their state.
- Multiple cursors and folding in the text; a language server for the editors of others, built on the same
  language service.
- Named layouts.
