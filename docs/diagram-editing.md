# Editing a diagram

What the hand, the mouse and the keyboard do on the canvas, and what the editor draws meanwhile. This page is
sections 2.4 to 2.7 of the [visual notation](visual-notation.md), under the same numbers: "notation 2.6", in another
document or in the code, is here. The other sections, the principles (section 1) and the questions N-1, N-2… (section 9)
are there.

### 2.4 Editing by hand

What the editor does with the placement.
One rule governs it: **what the diagram shows, the file keeps** (spec 11). Closing and reopening a function draws the
same diagram, so the editor never shows a state that the `layout` section cannot write; only a gesture in progress
(a wire being drawn, a field being typed in) escapes it. How each state is drawn (marks, handles, the wire being
drawn) is in 2.5, and the keys and the gestures in detail in 2.6. Where two
behaviours are defensible, the other one is a setting of the user or of the project, and the default is the one
below. What a gesture moves or places in a frame snaps to one grid of 8, counted from the origin of that frame (spec
11), inner frames too: the grid on which the placement puts the main chain and the columns ([2.2](visual-notation.md)), so that a segment dragged to the height of a terminal
is level with it.

- **Fixed and free nodes.** Moving a node fixes it, on that grid: its `node … at` entry is written, and that node
  alone; a node that the file puts off the grid comes back to it. Nodes moved together keep their distances: the
  first lands on the grid and the others go as far, so that a node off the grid stays off it in a group. The
  others stay automatic and move as little as they can around it; their place still depends on the file alone ([2.1](visual-notation.md)),
  so the fixed nodes are what keeps the drawing stable. While nodes are dragged, the wires of the frame where they
  stand take the routes that the drop gives them, routed around the drawing as it is: those that touch them, and the
  others whose route the drop changes though their nodes stay, so that nothing changes shape at the drop (#707); at the drop, the wires keep those routes, unless a node or a terminal placed
  automatically moves round them, or a frame grows across (architecture 12.4, #363). Setting: "fix every node at the first move". A node that an
  agent adds without a position is placed near its neighbours, without moving the others, and stays free until
  someone moves it.
- **A fixed node shows it.** A pin icon (`pin` of Lucide, ISC, the family of the icons of the window, attributed with the other assets) in `ink.muted` (2.5), and on hover: "Position fixed
  (`node x at (…)` in `layout`). Right-click › Arrange". Setting: "mark the fixed nodes", on by
  default. Removing the fixed position deletes the entry; the node goes back to the automatic placement.
- **Arrange** (Shift+Alt+F, 2.6): on the selection, a branch or the whole function, it removes
  the entries of what it arranges, `via` points, terminals and `frame size` included for the whole function, and the
  automatic placement places it again around the fixed nodes outside the selection. One step of undo.
- **The frame of the function** is resized by its right edge, its bottom edge or its corner, never by its top or left
  edge, which would move the origin and rewrite every `node` line (spec 11): `frame size (w, h)`. It never hides a
  node: below the size of its content, it stops. A node moved within 24 of an edge, or the end of an open wire within 24 of the left one, grows the frame on that side,
  up and to the left as well, the 24 of the left edge counted from the terminals inside it when it has some, 8 further, with negative coordinates; it grows only then, so a node can come that close to the edge, nearer than the
  margins that the automatic placement keeps ([2.1](visual-notation.md)). On the left and on the right, it leaves room for the
  names of its terminals and for their wires. The terminals keep their height when the frame grows: nothing else
  moves.
- **A structure** is moved by its header and its left edge (`node.move`), and resized by its right edge, its bottom
  edge or its corner, as the frame of the function is: `frame ys size (w, h)` (spec 11), by whole steps of the grid of
  8; below the size of its content, it stops. Its edges take the pointer 6 units inside its box, wider than its
  outline; inside that, its body is canvas. On a structure whose header or edge is under the pointer, or selected, a
  grip of two columns of three dots shows at the start of its band and a corner of three short diagonals at its
  bottom right, in `ink.muted`, and the edge under the pointer is lit in `select.stroke` (for the header, its band
  alone, not its tabs); the pointer says what a
  press takes (a hand to move, an arrow to resize). The corner of the frame of the function shows when its edge is
  under the pointer. Arrange on a structure removes its size.
- **Moving nodes into another frame.** A drag of nodes released with the pointer over another frame (the frame around,
  an arm, a loop body, a structure beside) moves them into it, at the drop, fixed there, the first on the grid of that
  frame and the others as far, in one step of undo (`node.reframe`, [commands.md](commands.md) 6.7). The frame is the deepest one under the pointer: the body of a loop, the arm a `match` or a
  `handle` shows, the frame of the function outside every structure. The header and the edges of a structure belong
  to the frame around it. What crosses the edge follows the rules of a wire: a value that the nodes read and that
  their new frame sees is passed in (spec 6), and nothing is written for it; a value that leaves an arm, theirs or
  one they read, becomes an output of each structure it leaves, that arm yielding it and the others a hole, as a wire
  out of an arm does; a value that leaves a loop keeps its type, since what reads it took that type before the move, a
  generic input or one that reads a field of it too: it goes out by a `last` or, for an `error`, by a carry (2.5), and
  Alt held at the drop takes the other one. Only a new wire drawn out of a loop asks its input which one it takes
  (2.5). The nodes keep their labels and their values their names, but a value that leaves a structure: it keeps its name
  outside and takes a suffix inside (N-14), as surrounding does (2.6). Refused, as a wire is: a move that closes a
  cycle (`wire.cycle`), a value that a name of the new frame would hide (R-3) or an order wire that would cross an edge
  (R-17) (`wire.out_of_scope`), a value named as an output of the function dropped into its body, which would give
  that output (R-2), and, for now, a selection that holds a structure; a frame of a structure that no
  command names (neither a name nor a label, commands.md 9.2) takes no node until it has a label. Shift held at the
  drop keeps the nodes in their frame, which grows as above.
  Setting: "drag between frames", `move` by default; `stay` swaps the two, a plain drag keeping the nodes in their
  frame and Shift and a drag moving them.
- **A fixed size shows it**, as a fixed node shows its pin: the corner of a frame whose size `layout` fixes, that of a
  structure or of the function, stays drawn, in `ink.muted`, and on hover: "Size fixed (`frame ys size (…)` in
  `layout`). Right-click › Remove the fixed size". Under the same setting, "mark the fixed nodes". Removing the fixed size, in the context menu of the structure or of the edge of the frame of the
  function, deletes the entry (`frame.resize` with no size): the size is automatic again, and the position stays.
- **A square slides along its edge** by a drag: that of an input or an output of the function, that of an outer value on the left edge of a
  structure, a notch ([5](visual-notation.md)), and that of an output on its right edge. `terminal.move` at the drop, one step of undo, writes its entry alone:
  `input x at y` or `output z at y` for the function, `input total.k at y` or `output total.low at y` for a structure (spec 11). It stays on its edge, on the
  grid of 8 of the frame, at least 24 from the others of that edge, and its order among them can change; pressed and released at its height, it stays there,
  off the grid too. During the drag, the square, its name, its wires and what stands outside of the function for an input are drawn where the drop puts
  them. No wire starts from a square: a wire starts from the terminal beside it (2.6). "Remove the fixed position", in its context menu, gives it back to the placement.
- **A wire dropped on the edge of the function** makes an input or an output of it there (2.6, "A terminal made by a wire"), by the same rules: on the
  grid of 8, at the free place nearest the drop, at least 24 from the others of that edge. Its height is written, as that of a square that slid.
- **The squares of the function** slide by their name too, and by what stands outside for them (their default, or the `?` of an input that has none).
  One moved up or down past the frame grows it at the drop, without pushing anything. It has the pin of a fixed node, outside, beside its square or beside its
  default, which says its entry on hover; Arrange puts it back too. The terminals of its edge without an entry keep their
  order and their automatic heights, each moved down past a terminal that comes within 24 of it. An element parameter has no square
  ([2](visual-notation.md)): it moves by its name, and a mark across the edge shows where it goes.
- **The square of an outer value** slides on a loop and with the arms in tabs (the placement chooses its height with the arms unfolded, spec 11), whether or not
  something inside reads the value, under the header and the tabs and above the bottom.
  It has no pin, which would stand on its wire: its tooltip says its entry. "Remove the fixed position" is greyed on a notch that nothing inside reads, which
  its entry alone keeps (2.6, "An outer value brought in").
- **The square of an output** of a structure, a `collect`, a `last` or what the arms yield, slides between the same bounds, whether or not something outside reads it.
  The error on the bottom line of a `match`, a `handle` or an `events` does not slide, and the status bar says "The error stays on the bottom
  line": the error chain is one straight line through every structure. A carry and a clause do not slide either, and the status bar says so.
- **An input of the function with a default** is made required by "Make required", in the menu of its terminal beside
  "Default…" (2.6), whatever the type of its default, a text included: `signature.set_default` with no default, one
  step of undo. The entry is greyed on an input without a default (#792).
- **The terminals of a block** are the choice of the author of the function called, not of the caller (spec 11.2):
  Alt+drag on a terminal of a node in compact view moves it onto another place of its block, or onto another side (a
  plain drag draws a wire, 2.6). The drop writes the line of the `terminals` section in the file of the function
  called, so every call to it changes, which a note says during the drag; it is one step of undo. Alt held when the
  drag starts moves the terminal; the setting "replace only with Alt" reads Alt when a wire is dropped, so the two
  never meet. The Alt that starts a branch (below) is not read at its drop while it stays down: let go and pressed
  again, it is. The free places
  light up while dragging. A function that the project does not hold (a library shipped with LabCraft or found with
  `--lib-path`) refuses the drop, and says why. "Reset the terminals of this block" removes the section. In the view
  `Block` of the function ([ide.md](ide.md) 3), a plain drag moves a terminal of its own block, and a drag of an edge
  changes its size.
- **A wire to an input already wired** replaces the old one, visibly: the old wire retracts. Setting: "replace only with
  Alt".
- **A wire of the wrong type** is refused by default, and the reason is shown where it is dropped. Setting: "accept
  it": the file then holds it, `check` gives `LC3001` and the wire is drawn broken (2.5).
- **Moving a wire.** A drag on a segment moves it across, on the grid of 8, the segments on each side following, and
  with it what the wire has on the same line before and after it, where it comes back from a `via` point (#960); it
  writes `wire a -> b via (…)`; Alt and a drag on a wire start a branch instead.
  Setting: "drag on a wire", `route` by default; `branch` swaps the two, a plain drag starting the branch and Alt and a
  drag moving the segment. A wire whose segment cannot move (the last vertical into a terminal on the top or the bottom
  edge, a value that no `wire` entry names) starts a branch instead. The Alt that
  starts a branch, held to the drop, changes neither the passage out of a loop (2.5) nor the replacement of an input
  ("replace only with Alt"); let go and pressed again during the drag, it does. A
  segment that leaves a terminal gets a jog 16 from it, so that the wire still leaves the terminal in its direction.
  The wire dropped goes where it was dragged: where the routing would take the other corner between two
  `via` points ([2.2](visual-notation.md)), the corner of the wire dragged is written too (#834). The way out of an output on the left or the
  top edge of its block, out of its side, over the block to its right edge (spec 11.2), is not written: the routing
  takes it by itself (#852). A segment that several wires of the value
  share moves for all of them: the wire dragged gets the route, and each other one that ran along the segment becomes its
  branch, its junction where it left it, in one step. Setting: "Shift+Alt in place of Alt", for a desktop that keeps Alt and a drag to move
  windows: it holds for the drag with the modifier, whichever of the two it is. "Arrange this wire" (its context menu,
  the inspector) removes its entry. The `via` points stay where they are when a node moves (to confirm with use); a
  junction follows its trunk (2.5).
- **A branch from a wire** is a wire from the same value: it starts at a junction where the wire was grabbed, and
  that junction follows the trunk. No syntax is added: the first `via` point of a branch that lies on a wire of the
  same value is its junction, a rule of the editor. Its tolerance, and what a junction does when an automatic trunk
  moves, are in 2.5.
- **A right-click on the empty canvas** opens the list of quick insertion (2.6). Setting: "right-click on the empty canvas",
  `menu` for a menu first (2.6, "The context menus"). The selection goes, as with a click there.
- **The name of a value bound to an output.** A value bound to an output of the function carries the name of that
  output (`voltage = core.with_unit(…)`, R-2); otherwise, the name that inserting its node would have given it (the
  name of the output of its function, numbered when taken, N-14). Unwiring it from the output renames it, and its
  readers follow; wiring it back folds it again, and the text comes back byte for byte; each is one gesture, one
  step of undo. Exceptions: a value already bound to another output (the second is written `b = a`), and an output
  that is also an input (`err`, R-2) when the value has other readers, which would then read the input. Wiring
  another node to an output bound by name renames the old one and folds the new one. So renaming a node to the name
  of an output is refused: the wire gives that name, otherwise the text would bind the output with no wire drawn. A
  file written by hand (`err = e3`) stays as it is: these are rules of the gestures, not of the language.

### 2.5 Editing states

How the editor draws what is selected, what a gesture is doing and what `check` says. Two kinds of state:

- **States of the editor** (the selection, a hover, a gesture in progress) are never written to the file and never drawn
  in an export. The pin of a fixed node shows an entry of the file, but it is drawn only by the editor, under its setting
  (2.4).
- **States of the file** (a hole, a wire that does not check, a diagnostic, an input left to its default) come from the
  text: every drawing shows them, the viewer and `diagram --svg` included.

The text and the drawing show the same thing: what is selected or named by a diagnostic is drawn on the canvas and
highlighted in the code, the line tinted with the color of the state (`select.stroke`, `mark.invalid`, `mark.warning`).
Nothing is greyed out during a gesture, and nothing moves: a mark stays inside the grid of 8 and never grows a node (N-6).

**Selection and hover.**

- **A node selected**: an outline in `select.stroke`, 3 outside its body; its line is highlighted in the code.
  `select.stroke` is the color of what the user points at, selects or is placing (a hover, a ghost, a junction being
  drawn); `node.active` stays the node that runs ([6](visual-notation.md)).
- **A wire selected**: a click on a segment of one branch alone selects that branch, up to its junction, and the line that
  reads it (the line that gives the value, for a branch to an output or to what a body gives its structure); a click on that
  branch once it is selected alone selects the whole value, every branch of it, the line that gives it and the lines that read
  it, and one more click the branch again. A click on a segment that several branches share, on a junction, or on a wire of one
  branch selects the whole value at once. A branch is what a command can take away alone, as "Remove this branch" does (2.6): a
  click on one that no command names (into the body of a structure that reads a value from outside, to the notifier of an
  arm) selects the whole value too. Only what is selected has the halo, and Delete removes that and nothing more, but for such a
  branch, which stays. The tooltip gives its exact type ([4.1](visual-notation.md)) and who reads it, and the Inspector
  shows the value, whichever of its branches is selected.
- **A terminal hovered**: a tooltip with its name, its exact type and what it
  holds (its wire, its constant, its default value).
- **What a click would take lights up**: while the pointer is over it, in `select.stroke`, thinner than a selection. One
  thing at a time, the one that a click there takes (2.6), whatever the zoom: a ring around a terminal, an outline
  around a node, around the square of a value on the edge of a structure or of the function or around the box of a constant, a line 3 wide along a wire, under the names and the nodes. The ring keeps a radius of 5 on
  the screen and the lines a width of 1.5, so that they show at a small zoom. On the edge of the function, with no key held, the ring is where a drag
  draws a wire, and the outline of the square where it slides, on the name of the terminal too. On a branch of a wire, that branch alone lights;
  once it is selected alone, the whole value does, since the next click takes it. It is the same during a run.
  - What names an element selected on the panel beside lights in the same way ([3.1](visual-notation.md)), all of it at once: a tag by its
    box, or by its node at a zoom that draws none, and an arm of an `events` by its tab, or by its frame when it has none. What does not
    show, in an arm that is hidden, lights nothing.
  - Nothing lights where the click selects nothing: a tab, a `+`, the pill of a field, the iteration selector of a loop. Nor with
    a button pressed, during a gesture, or while nodes glide.
  - With the modifier of a branch held (Alt, 2.6), the wire that the branch would leave lights, even beside a terminal.
  - The tooltip is that of what is lit. The one of a terminal comes at once, the others after the usual delay. Three keep their own
    all the same: a terminal that no command names, over the node or the wire that lights, the pin of a fixed terminal (2.4), and the
    disc of an error, over what it is on.
  - While a context menu is open, what it acts on stays lit, wherever the pointer goes.

**Drawing a wire.** Nothing is written during the gesture (2.4).

- **In progress**: dragged from a terminal, the wire follows the pointer in the style of its family ([4.1](visual-notation.md)); the inputs
  that would take it get the ring of a hover, a wired one too, since a drop there replaces its wire (2.4) unless "replace
  only with Alt" is on and Alt is up.
- **Snapped**: near an input that takes it, the wire snaps to it on a square route, through the middle, as the wires of
  a drag in a large function (architecture 12.4): nothing moves during the gesture, and its route comes with the drop,
  where the nodes placed automatically may move round it. Releasing it is one `wire.connect`
  ([commands.md](commands.md), 9.4), one step of undo.
- **Out of the view**: near an edge of the canvas, the pointer scrolls the view, to end the wire on a terminal that did not
  show (2.6, "Scrolling at an edge").
- **Refused**: over an input that `wire.connect` would refuse, the wire turns to `mark.invalid`, dashed, and the reason
  sits where it would be dropped: the message of the refusal (`wire.type_mismatch`, `wire.cycle`, `wire.out_of_scope`,
  or `wire.occupied` when Alt is needed to replace). Releasing it writes nothing. With the setting "accept it" (2.4), a
  wire of the wrong type is written and drawn broken.
- **Out of a loop**: a wire from a value inside a loop to an input outside it is not refused; it takes the value out
  through each loop that it leaves (`wire.connect` with `through`). The type of the
  input chooses: an array of the value's type, a `collect`; the value's type, a `last`, its value at the last
  iteration (spec 6.2), which needs no initial value; neither (a generic input, a value with no type yet), a `last`
  for a `loop` and a `collect` for a `for`. Through several loops, the type chooses for all only when it is the
  value's type (`last`s) or that type with one level of array per loop (`collect`s); otherwise each loop takes its
  own default. Alt held at the drop takes the other one for each loop. **An `error`** that a loop would give as a
  `last` is a carry instead, `carry e2 = none` and `next e2 = e`, so that a `loop` stops on it (spec 6.3, Q-7); Alt
  takes a `last`, and a `for parallel`, which has no carry (spec 6.2), a `last` too. The snapped wire shows beside the
  pointer the sign of what it will make (`⇥` for a `last`, `≡` for a `collect`, `↻`, [5.1](visual-notation.md)). With the setting "replace only with Alt", Alt on an
  occupied input both replaces and takes the other one. Otherwise the gesture makes no carry: "Add carry…" (2.6, "The
  parts of a structure") does. These are defaults: Alt, the commands of the parts and the text change them.
- **Into a structure**: over the left edge of a structure that its value can enter, the edge lights, and the square of the
  notch shows where the drop would put it (2.6, "An outer value brought in"). For an array on a `for`, the square has the
  chevrons of a clause and says "Each element. Alt: the whole array"; with Alt, it is full and says "The whole array". A value
  that cannot enter is refused as over an input.
- **Out of a structure**: over the right edge of the structure that holds its value, the edge lights, and the square of the output shows
  where the drop would put it (2.6, "The parts of a structure"), the wire ending on it. In a loop, the square has the pile of a `collect`
  and says "≡ collect. Alt: ⇥ last value"; with Alt, it has the arrow of a `last` and says "⇥ last value". For what an arm yields, it is
  full and says "New output". Where the placement chooses the height, no square shows: with the arms unfolded, and for the error of the
  bottom line, which says "New output, on the bottom line".
- **Back to a structure**: a wire drawn back from an input, over the right edge of a structure whose outputs that input sees, asks it an
  output (2.6, "An output asked from outside"). The edge lights, and the square to come shows as "Out of a structure" shows it, the wire
  ending outside of it. In a loop, the type of the input chooses as in "Out of a loop": "≡ collect. Alt: ⇥ last value" for an array, "⇥ last
  value" for a single value, which an array does not fit, the default of the loop when the type says nothing, and "↻ carry. Alt: ⇥ last
  value" for an `error`. Where Alt is also what replaces, it leaves the `last` of a single value, as the other one does not fit. A structure that holds the input, or that reads what it feeds, refuses the wire as an input does.
- **Back out of a structure**: a wire drawn back from an input, over the left edge of a structure that holds that input, brings a value in
  there (2.6, "A value asked from inside"). The edge lights, and the square to come is full, the wire ending inside of it; it says "New input".
  Between two edges, as those of a narrow structure, the nearer one answers.
- **To the edge of the function**: a wire drawn back from an input of a node or of a structure, over the left edge of the function, or one from an
  output, over its right edge, makes an input or an output of the function there (2.6, "A terminal made by a wire"). The edge lights, and the square
  to come is full, the wire ending inside of it; it says "New input" or "New output". What makes none is refused as over an input, with the reason. A
  terminal or a square under the pointer takes the wire first, and of this edge and that of a structure near it, the nearer one answers.
- **On a hole with a name**: a wire from an output takes the pill of `b = ?` as an input, from anywhere on it, and its notch on the edge
  of a structure; the wire ends on the left of the pill, where a ring shows that the hole takes the value. It is refused as over an input when
  one of those that read the hole refuses it.

**What `check` says.** A mark sits on what the diagnostic names (the hole, the wire, the node); each has its tooltip,
the message of the diagnostic (or, for a required input that a call leaves out, the one below), and its line in the
list of diagnostics. The shape of a mark doubles its color (principle
[2](visual-notation.md)).

- **A hole** `?` (spec 5.1, `LC2101`): a pill with `?` in it, its outline dashed in `mark.invalid`, where a constant
  would sit, as the text writes it. A required input that the call leaves out (`LC2101` too, [commands.md](commands.md),
  9.1) is drawn the same, since for the user who draws it is the same state: a value must reach it and nothing does.
  Each such pill has its tooltip, "required input, not wired", even where `check`
  gives one `LC2101` for the call and the list shows that one. It is neither the glyph of `select` nor a hollow
  terminal, which would read as an output left unwired. On the edge of a structure it stands left of the terminal that
  waits, what a `match` or a `handle` looks at included, and beside the name of an `until` or of a `collect`.
  A constant written there has its box in the same place (#741).
- **A name that is not known** (`LC2001` to `LC2011`): the name in a pill dashed as that of a hole, where a known one would
  stand ([3.4](visual-notation.md)). It is edited as a constant, wired as an input that holds one, and Delete takes it away. An
  argument that the function does not have has nothing to edit and takes no wire: Enter and a double-click say so in the status bar.
  Its tooltip is the message alone, without the type of its terminal.
- **A broken wire** (`LC3001`, written with "accept it"): in `mark.invalid`, stopped short of the terminal as a unit
  error is ([4.2](visual-notation.md)), with the disc of an error on it. An export draws it whole, as [4.2](visual-notation.md) says.
- **A diagnostic on a node**: a mark on the top-right corner of its body, a disc of 14 in `mark.invalid` with a `!` in `badge.text`
  for an error, a triangle of 16 in `mark.warning` with a white `!` for a warning (`LC4101`, an `err` wired nowhere).
  The top-left corner is the pin's. The disc stands higher, or further right, where it would cover a terminal, the label or the name of
  the node. On the canvas, it is never smaller than 10 points of the screen *(proposed)*, so that it is seen at any zoom.
  Its tooltip has a line for each error of the node, in the order of `Problems`: three at most, then how many more there are. That of a tab
  has those of the errors that it leads to.
- **An error in an arm in tabs** ([5.2](visual-notation.md)), at any depth: the disc is on the tab of that arm too, whichever arm is shown. On a
  selector, it is on the title while an arm that is not shown holds an error, and in the list on the line of each arm that holds one.
- **A node just added** nearly always has empty inputs: its disc, and the one that it would give a tab, wait until the user leaves the node,
  by selecting something else or adding another node. Its `?` are there at once. Only the canvas waits: an export has every disc.

**Inserting, fixing, branching.**

- **The bottom edge of a variadic call or an array** (2.6): under the pointer, a band of 4 across it in
  `select.stroke` and the resize cursor. While it moves, the block is outlined where it goes, the holes it adds are
  drawn dashed in `select.stroke` where they will sit, and the terminals of the values it removes are ringed in
  `mark.invalid`, dashed; beside the pointer, what the drop does ("Add 2 holes", "Remove a hole and `e2` with its
  wire"), which is also the label of its step of undo, shown in the status bar once done. Nothing asks: Ctrl+Z puts it
  back (#419).

- **The ghost of an insertion**: a function taken from the palette follows the pointer as its block, translucent and
  outlined dashed in `select.stroke`, centred under the pointer and its corner on the grid of 8 of the frame under it;
  the node falls where the ghost is, fixed there (`node.add` with `at`), over a wire too. Until the IDE has the block,
  the ghost is a dashed box with the name of the function. It has the form the node will have once dropped: compact, or
  standard when the IDE preference shows every node in standard view ([3](visual-notation.md)). Over a wire it can take, that wire is drawn
  in `select.stroke`, the two terminals the insertion uses, the input that receives the wire and the output that carries
  it on, are each ringed in `select.stroke`, a thin solid line close around the terminal, and the required inputs it
  leaves unwired are holes ([4](visual-notation.md)), the pill `?` dashed in `select.stroke` where the block puts a constant of that input;
  releasing it there inserts the node into the wire (`node.add` with `into`, one step of undo). With the setting
  "inserting into a wire" on (2.6), over the wire of the notifier of an arm of an `events`, which no node goes into
  ([commands.md](commands.md), 9.2), nothing is lit or ringed, whatever the function: releasing it there asks
  `node.add` with `into` that wire, which refuses it, so the node is not inserted and the status bar says why, as for
  any drop that the command refuses; a queue or a notifier asks for no type there. Its name is in its tooltip, or under the block when it has no icon.
- **A frame that would take a drag** (2.4, "Moving nodes into another frame"): while nodes dragged have the pointer
  over a frame other than their own, its outline is drawn in `select.stroke`, 3 outside it and down to the band of its structure, which it leaves
  free ([5](visual-notation.md)), and the nodes are previewed where the drop puts them. A frame that refuses them is outlined in `mark.invalid`, dashed, and the reason sits beside
  the pointer, as for a refused wire; releasing there writes nothing, the nodes go back, and the status bar says why.
  The sign of a loop's passage (`⇥`, `≡`, `↻`) shows beside the pointer when a value would leave a loop.
- **A fixed node** (2.4): the pin (`pin` of Lucide) in `ink.muted`, 16 across, on the top-left corner of its body;
  its tooltip names the `node … at` entry it comes from. Its size is judged at the real scale, in the editor.
- **A junction** (2.4): the drag that starts a branch (Alt and a drag, or a plain drag with the setting "drag on a
  wire" on `branch`, 2.6) grabs a wire within 4 of it; the junction goes to the nearest point of
  the grid of 8 on that wire, drawn in `select.stroke` while the branch is drawn, then in the color of the wire. It
  follows its trunk: when the trunk moves, the junction keeps its distance from the start of its segment, cut to the
  length of the segment. If the trunk no longer has that segment (the route of an automatic trunk changed its bends),
  the first `via` point of the branch is dropped, in the same step of undo as the move, and the junction becomes
  automatic again; a later `via` point then never becomes the junction, even if it lies on the trunk. A junction that
  still lies on its trunk, on a part of it that did not move, stays where it is.
  When the drawing after the command has no wire of that name (the command removed the trunk, or renamed its reader),
  the other wires of the same value in the same frame decide: if one goes through
  the point, the point stays; if some remain but none goes through it, the point is dropped, as for a trunk that moved;
  if none remains, the branch is alone and keeps its whole route. This holds after every editing command, the move of
  an agent too. Dropped on an input of its frame, a branch goes down from a
  junction on a horizontal to the height of the input, or 16 across from one on a vertical, then down:
  one `wire.connect` and one `wire.route`, one step. To an input of another frame or an output of the function, its
  junction is automatic.

**An input left to its default.** An optional input of a node that nothing wires shows a dot of 5 in `ink.muted`, its
center 12 to the left of its terminal in compact view, within the place where a pill would sit; in standard view, inside
the block, where a constant would sit after the name ([3.1](visual-notation.md)). There is a value, and the tooltip and the inspector say
which (principle [7](visual-notation.md)). A dot is not a pill: it never takes the place of a constant, and never grows a node. At a glance an input is
wired, given a constant (a pill with its value), left to its default (a dot) or a hole (a dashed `?`). The inputs of the
function keep their value beside them, outside of the frame ([2](visual-notation.md)): there the default is part of the signature being drawn. An empty pill was
set aside: too close to a constant at a glance, and heavy on a wide node.

### 2.6 Gestures and keys

What the hand and the keyboard do in the editor; where 2.7 differs, 2.7 holds. Every gesture ends in a command of [commands.md](commands.md), section 9, the same that an agent calls; a gesture
in progress writes nothing (2.4).

- **The keys are the user's.** Each binding below is a default. The user changes it in their settings, never in
  those of the project: keys belong to the hands, not to the program (`craft-keymap`, `craft-settings`). On macOS,
  Cmd stands for Ctrl and Option for Alt, except in the key of "Format file" (below). A binding that clashes with
  another, or with a key that the system keeps, is named in the settings and in the command palette, never dropped in
  silence.
- **Nothing is hidden.** Every gesture has an entry in a menu (the context menu, or the menu of the window), and the
  entry shows its key. The **command palette** (Ctrl+Shift+P; F1 shows the help,
  [ide.md](ide.md) 4) lists every command of the IDE, with its key, searched as quick insertion searches.
- **A gesture that does more than asked can be turned off**, each one apart: autopatch, inserting into a wire,
  replacing on a drop (2.4). A gesture keeps its meaning from one version to the next; a change of meaning is a new
  binding, never the old one reused.
- **The focus decides.** A text field (a name, a constant, a template, the `Text` panel) keeps its keys: Ctrl+Z,
  Ctrl+C, Delete and the arrows act in the field ([commands.md](commands.md), 9.1). While it types, off macOS, a press
  with the left Alt held that runs a command of the keymap runs it, and its text is dropped; AltGr (the right Alt)
  types, and so does Option on macOS: this is why "Format file", Shift+Alt+F in the `Text` panel, is Cmd+Option+L there.
  Where nothing types, AltGr on Windows is Ctrl+Alt: with the canvas in focus, AltGr+B shows or folds the right area.
  The keys below act when the canvas has the focus.

**What a press takes on a node.** A terminal, and the free end of an open wire, takes what is within 6 points of the screen of its centre, 5 units at
the least. Below
`zoom.names` (75 %, [7](visual-notation.md)), inside the body of a node, it is taken by its dot alone: the rest of the body
takes the node, so that a click selects it and a drag moves it. Below `zoom.coarse` (40 %), where the node is a plain
rectangle that draws no dot, all of the rectangle takes the node. Outside the body, a terminal keeps its reach at every
zoom, so that a wire can start and end there, and a wire under way ends on a terminal from inside the body too. What lights
up before the click, the tooltip, the hint of the status bar, the drag, the double-click and the right click follow the
same rule. It is that of a node: a structure keeps the reach of its terminals, since what its frames hold is not the
structure.

**With the pointer.**

| Gesture | On | Does |
|---|---|---|
| Click | a terminal | Selects it, and nothing else; a click on a terminal already selected, by a click or by the keys, starts a wire, from an output or back from an input (2.7, "A wire by clicks"). A double-click is the two clicks, where it opens no constant, list or name (below). While a wire is under way, one click is enough: on a terminal that takes it, it ends it as a drop does, one on a terminal that refuses it says why and the wire goes on, one on the terminal it starts from or Escape gives it up, and a drag gives it up too. A terminal of a node or of a structure takes the focus, so that Delete empties it, giving up the wire under way; one of the frame of the function is selected, by its dot or its name. Backspace takes the last bend away. The setting "click on a terminal" says it: `select_then_wire`, the default; `wire`, where the first click selects it and starts the wire; `select`, where a click only selects it (#741). The `?` of a hole stands for its terminal, for a click, a drag and a drop (#741). So does the notch where a value enters a structure ([5](visual-notation.md), "Outer values") for that value, to start a wire and to end one, for an arm that does not read it yet too; the selector of a `match` or a `handle` that serves as the notch of its value takes none. A notch is selected alone, with the ring of a terminal: neither the structure nor the wire under it is. Delete removes it when nothing inside reads it ("An outer value brought in", below), and has nothing to remove there otherwise; on `wire`, the click selects what is under it, and Delete only gives up the wire that it starts. Alt+drag and Ctrl+drag there act on the wire, as elsewhere on it |
| Click | a square on the edge of a structure or of the function ([5](visual-notation.md)) | Selects it, alone, whatever the setting "click on a terminal" says: Delete removes the carry, the clause, the `collect` or the `last` that it is ("Removing a part", below). A terminal starts past the edge of its square, on its side. No wire starts from a square: a second click on it does nothing more, and a drag slides it, when it slides (below). That of an input or an output of the function selects that input or that output, as its name does; Delete does not remove it (below). On the square of a range with a hole and no wire, `0..?`, the part past the edge is its `?`, which a press takes as that of an input: a wire starts and ends there, and it fills the hole, the other bound staying. While a wire is under way, a click on it ends the wire on the terminal that takes it, and so does a drop |
| Click | the default of an input of the function, or the `?` in grey of one that has none ([2](visual-notation.md)): its box, its line and its terminal outside | Selects that input, whatever the setting "click on a terminal" says; no wire starts there, and one that ends there reaches the input. With Shift or Ctrl, adds the input to the selection, or removes it |
| Click | the empty canvas, a wire started by a click or by W | A bend, on the grid of 8 of the frame under it: a `via` of the wire in that frame (2.7). On a node or a wire, nothing, and the status bar says why; on the tabs of a structure, the arm, so that an input of another arm can be reached; on an edge that takes the wire, what a drop there does |
| Double-click | the empty canvas, a wire started by a click or by W | From an output, leaves the wire open there, its bends kept, the first click of the two adding none: `wire.leave` (2.7, "An open wire"). Outside the frame of its value it is refused, the status bar says why, and the wire goes on. From an input, opens the list of what gives its value, the bends kept |
| Click | the end of an open wire | Selects it, as a click on its line does; a click on it once selected takes it up again, its bends kept, as a wire by clicks: a terminal that takes it wires it, `wire.disconnect` of `value -> ?`, `wire.connect` and `wire.route` in one step; a double-click leaves it open elsewhere; Escape leaves it as it was; Delete removes it. While it is taken up, its drawing hides. The setting "click on a terminal" holds here too: on `wire` the first click takes it up, on `select` none does |
| Drag | the end of an open wire | Moves its end, its bends kept: `wire.disconnect` of `value -> ?`, then `wire.leave`; dropped on a terminal that takes it, wires it, as the click does; outside the frame of its value, it stays where it was, and the status bar says why |
| Click | an open wire | Selects it, its halo as a wire has it: Delete, or Delete in its context menu, removes it, `wire.disconnect` of `value -> ?` at its end. The canvas holds this selection, as a terminal in focus: `view.select` names no open wire |
| Alt+click | a wire | Starts a branch from the nearest point of the grid on it, as Alt+drag does, then goes on as a wire by clicks (2.7) |
| Click | the pill of a field ([3.3](visual-notation.md)) before an input of a node or of a structure | Opens the list of the fields of its value that fit its input, the field it reads chosen: the one picked replaces it, `wire.connect` with `replace`, its route kept when the input reads that value by its name, one step; on the pill of a bound of a range, that bound alone; where it opens none, says why (2.7, "A field of a struct") |
| Click | a node, a wire, a constant | Selects it, as 2.5 draws it; a wire selects its whole value, but on a branch of its own (below). A click on the box of an inline constant selects nothing: it gives its terminal the focus, as the keys do (below), and Delete removes the constant, Enter opens its field; a double-click edits it (2.7) |
| Click | a branch of a wire, on a segment that no other branch shares | Selects that branch alone, up to its junction; a click on it once it is selected alone selects the whole value (2.5). Delete then removes the one branch, `wire.disconnect` of its reader, or every branch, in one step |
| Shift+click, Ctrl+click | a node, a wire | Adds it to the selection, or removes it: on a branch of its own, that branch, and on a segment that several share, the whole value |
| Drag | the empty canvas | Selects the nodes that the rectangle touches. Setting: "drag on the empty canvas pans", Shift+drag then selects |
| Middle drag, wheel, two fingers | anywhere | Pans; Shift+wheel pans sideways; Ctrl+wheel or a pinch zooms around the pointer, as the viewer does. The wheel over an enlarged array whose elements do not all hold moves its lines first (2.7, "Size") |
| Drag | the thumb of a scroll bar | Pans along its axis, the thumb staying under the pointer (below, "Scroll bars") |
| Click | the track of a scroll bar, before or after its thumb | Pans by one page, the length of the view, toward the click, no further than the end of the bar |
| Drag | a node, or the selection | `node.move`, which fixes what it moves (2.4), by whole steps of the grid of 8, the node held landing on the grid of its frame and the others going as far: the preview shows them where the drop puts them. From a node of the selection, the nodes of the selection in its frame move, the others stay; from another node, that node, which the drag selects. Released with the pointer over another frame, `node.reframe`: the nodes go into it (2.4, "Moving nodes into another frame"), and Alt held at the drop takes the other passage out of a loop; Shift held at the drop keeps them in their frame. Escape during the drag puts them back. A named constant dragged alone to within 8 of the place it would have on its terminal goes back onto it (2.7, "Moving") |
| Drag | an output | Draws a wire to an input (2.5): `wire.connect`. Where a loop and its frame have each a terminal, one on each side of a square ([5](visual-notation.md)), as at the `↻` of a carry, the side of the frame where the pointer is chooses, for a drag and for clicks: inside, the value that the carry gives the body, or its `next`; outside, its first value, or the output of the loop. The first bend settles it, and a terminal or the edge of that frame keeps the wire that reaches it from inside (#741). On the left edge of the function, it is the `next`, which makes an input there ("A terminal made by a wire", below). Released on the empty canvas, it opens quick insertion, filtered (below). On `x` of a `core.unitless` that gives no unit yet, a wire whose type has one (`f64[V]`) writes it too (`[V]`), in the same step, however the wire is drawn: `wire.connect` does it, and never changes a unit already written (#833) |
| Drag | the box of an inline constant of a node | Moves it off its terminal (2.7, "Moving"): a named constant where it is dropped, on the grid of the frame under the pointer, named after the input it feeds: `constant.add` with `name` and `at`, then `wire.connect` with `replace`, in one `commands.batch`, one step. A press inside the box is on it, even where the reach of a terminal covers it at a small zoom. The frame must see the input, its own or one around it; dropped in another, nothing is written and the status bar says why. Within 8 of its place, nothing is written. The preview shows the box where the drop puts it, and Escape during the drag cancels it. The node moves by its body |
| Drag | the dot right of the box of an inline constant | Draws a wire from the constant to a second input of a node ([3.1](visual-notation.md), "Named constant"). Dropped on an input that sees the frame of the first, the constant becomes a named constant that feeds both inputs: `constant.add` where the box was, on the grid, named after the input it came from (N-14, numbered when taken), and two `wire.connect`, in one `commands.batch`, one step. The type is not judged before the drop, since a named constant takes its type at each terminal it reaches (spec 3.4): `wire.connect` judges it, and a refusal writes nothing and says why. An input outside the loop or the arm of the first refuses it, since the constant would give that structure an output (commands.md 6.7). The second input loses its wire or its constant, as with any wire dropped on it (2.4); dropped anywhere else, nothing is written. Escape during the drag cancels it. The dot shows while the pointer is over the box or the dot |
| Drag | the corner of a text or an array | Enlarges it by steps of 8, one line at least (2.7, "Size"): `node.resize` of a named constant; a constant written on a terminal becomes a named constant where it stands, in the same step (`constant.add`, `wire.connect`, `node.resize`, one `commands.batch`). The preview shows the box that the drop gives; Escape during the drag puts it back |
| Drag | the left edge of a text or an array | Changes its width, its right edge and its wire where they were (2.7, "Size"): `node.place` and `node.resize` of a named constant, in one `commands.batch`, one step; a constant written on a terminal becomes a named constant, as by its corner. The edge follows the pointer by the steps of 8 that keep the constant on the grid, 16 wide at the least. The preview and Escape as for the corner |
| Drag | an input | Draws a wire back to an output; from an input already wired, the new wire replaces the old one (2.4) |
| Ctrl+drag | a wired terminal | Takes the end of its wire to another terminal: `wire.disconnect` and `wire.connect` in one `commands.batch`, one step. On an input, its wire, dropped as any wire is (2.4), but it adds no output to a structure that gives nothing (refused, with why: a new wire does it); on an output, every wire of that value, whatever name its readers read it by, so that they read another output |
| Drag | a segment of a wire | `wire.route` (2.4); on an open wire, its end stays (2.7) |
| Alt+drag | a wire | Starts a branch at a junction (2.5). The setting "drag on a wire" on `branch` swaps this row and the one above. The modifier is a setting, Shift+Alt, for a desktop that keeps Alt+drag to move windows |
| Drag | the header or the left edge of a structure | `node.move`, as for a node |
| Drag | the right edge, the bottom edge or the corner of the frame, or of a structure | `frame.resize`, with `inside` for a structure (2.4). Escape during the drag puts it back |
| Drag | the bottom edge of a variadic call or of an array, in compact view | A value per place of 8 that the edge moves ([3.2](visual-notation.md)): down, a hole `?` each, after the last value (`input.add_value`); up, the values from the bottom, a hole or a wired value with its wire or its constant (`input.remove_value`, the last first). One `commands.batch`, one step. An array keeps one element (`[]` has no type of its own), a variadic parameter may keep none (spec 5.4). The preview is in 2.5; Escape during the drag puts it back. No other call takes this drag, nor a block that the `terminals` section of its function draws: they keep the size of their definition (N-6) (#419) |
| Drag | a square that slides (2.4): that of an input or an output of the function, its name and its default outside too, as for a click; that of an outer value or of an output on the edge of a structure | `terminal.move` of `input x`, `output y`, `input total.k` or `output total.low`, at the drop, on the grid of 8 and at least 24 from the others of that edge; its wires follow during the drag (2.4). Escape during the drag puts it back. Another square stays, and the status bar says why. From the terminal inside of the square of the function, a drag draws a wire, as from any terminal (above): from an input to an input of a node, from an output back to an output. A square of the function, its terminal and its name take the press before a structure near them (#380) |
| Alt+drag | a terminal of the function | The same move as by its square. The Alt is the one that moves a terminal of a block (2.4) |
| Drop | a wire from a terminal of a node or of a structure, on the left edge of the frame (from an input) or its right edge (from an output) | Makes an input or an output of the function, already wired, at the height of the drop ("A terminal made by a wire", below) |
| Alt+drag | a terminal of a block | `block.set_terminal` on the function called, to the place where it is dropped (2.4); the same setting as for a wire |
| Drag | a terminal, the right edge, the bottom edge or their corner, of the block in the view `Block` | `block.set_terminal`, or `block.set_size`, on the function shown ([ide.md](ide.md) 3). Escape during the drag puts it back |
| Double-click, or F2 | the name of a node, its label | A field in place: `value.rename` on Enter, nothing on Escape. F2 on a node with no name opens the field of its label above it (`node.set_label`), as "Label…" of its context menu does for any node |
| Double-click | the box of a constant, anywhere on it, a dot of a default, a hole, an input of a node that holds nothing, what the body of a structure gives it and the initial value of a carry included | What the shape of the constant says (2.7): a boolean changes, one step; an enumeration, an error category, `none` or a function reference opens the list of its values, the one picked written; a number or a text is edited in its box (2.7, "Editing in its box"): `input.set_constant` on Enter, with `replace`. A dot, a hole and an input that holds nothing do what their type says: the same list for what is picked, and for a boolean, whose dot does not say what would change, the list of `false` and `true`; a field for the rest, and for an input whose type `check` does not know yet. An empty field on Enter clears a constant that is not a text (`input.clear_constant`), and does nothing on a dot, a hole or an input that holds nothing; a text emptied, there too, is the text `""` (#778), and so is a text that holds nothing yet, on Enter with nothing typed (2.7). On a dot, the field opens with the default, all of it selected; on an input that holds nothing, empty, as "Constant…" opens it (below; #380); on the template of a `string.format`, `node.set_template` |
| Double-click | the box of a named constant ([3.1](visual-notation.md)) | What the shape of the constant says, as above, written by `constant.set`; a field in place for its value, all of it selected: `constant.set` on Enter. The type is not judged there, since a named constant takes its type at each terminal it reaches (spec 3.4): `check` reports a mismatch. An empty field writes nothing, but for a text, which it makes `""` (#778); Delete removes the node. A value too long for a field opens none, as for an inline constant: the view `Text` edits it. Its name is renamed by a double-click on the name, as for any value (#380) |
| Double-click | an element of an enlarged array | A field on that element alone: `input.set_constant` on its place (`k.1`) on Enter; empty, nothing, but for a text, `""` (#778). On the column of the places, on its left, the field of the whole array, as on the box of a named constant (2.7, "Size") |
| Click | the `+` under an enlarged array | The field of a new element, or its list for an enumeration or a boolean: `input.add_value`, then `input.set_constant` on it, one `commands.batch`, one step; empty, nothing, but for a text, `""` (#778) (2.7, "Size") |
| Double-click, or F2 | the name of a terminal of the frame | A field in place: `signature.rename` on Enter, which also renames the calls that name an input |
| Double-click, or F2 with nothing selected | the title of the frame of the function (`fn name`) | A field in place: `function.rename` on Enter, which renames its file and every call to it |
| Double-click | the default of an input of the function, or the `?` in grey of one that has none, which it gives one | What the shape of the constant says, as above, written by `signature.set_default`; a field in its box: `signature.set_default` on Enter; an empty field makes the input required, but for a text, which it makes `""` (#778); "Make required" in its menu makes any of them required (2.4, #792) |
| Double-click | the tag of an element passed to an element parameter ([3.1](visual-notation.md)), its hole, its terminal; the face of a `ui.get` or a `ui.set`, or the name of its element under it | The list of the elements that the function can name, under it: the elements of its panel, then its element parameters; those of the type of the parameter, units included, and of a kind that shows it, and those that say no type yet, which take it (spec 10, rule 4), come first, the others greyed with their kind and their type, so the list says why (`LC5024`). The arrows go through those offered, Enter or a click names it (`input.set_element`), Escape or a click elsewhere closes it. A `ui.get` or a `ui.set` offers every element: `check` judges it. "Element…" of the context menu of the node, on that input or on the node of `ui`, and Enter on its terminal in focus, open it too; "Remove the element" (Delete on its terminal) leaves the hole `?` (#525) |
| Double-click | the body of a call to a function of the project, of a library of `dependencies` or of one shipped with LabCraft | Opens that function in a tab that stays, or in its window when it has one; `Go to definition` (F12) of the context menu of the node does the same. A function of the project is one of the folder given or of one of its sub-libraries; one of `dependencies` or of a shipped library opens read only ([ide.md](ide.md) 3). A call to a primitive, or to a function of a library given by `--lib-path`, opens nothing, and its entry is greyed, with the reason |
| Double-click | the glyph of a `core.with_unit` or a `core.unitless`, anywhere on its block but its terminals | The list of the units (2.7), searched as "Type…" searches them: `node.set_unit` with the one picked, one step; Escape writes nothing. The same list opens when the node is inserted (#378), but on a `core.unitless` whose wire wrote its unit (2.7, #833), and by "Unit…" of the context menu of the node, in the place of "Type…" (#741) |
| Right-click | a node, a wire, a terminal | The context menu of what it is on ("The context menus", below). On a terminal of a node that holds nothing, "Make an input of the function" or "Make an output of the function": `signature.add` and `wire.connect` in one `commands.batch`, one step, the terminal named after it (N-14, numbered when the name is taken) and of its type; greyed when its type is not known. An input of a structure that takes "Constant…" (below) and holds nothing, a hole or a constant has "Make an input of the function" too, in the same step (#831): the input of the function is named after the value it stands for, a `yield`, a `collect` and a `last` after the output they give, a `next` and the initial value of a carry after that carry, an `until`, whose name is a reserved word, `stop`, numbered when taken; it has the type of the input, the type of its carry for the initial value of a carry, greyed when it is not known; the constant it held becomes its default, the wire replacing it, and the entry is greyed on a constant too long for a field, its reason on hover. On an input of a node, "Constant…" (Enter, except on a wired input, where Enter selects the wire): the field or the list of the double-click (below), by the input, the list for a boolean too, the field empty on an input that is wired or holds nothing, `input.set_constant` on Enter, which replaces its wire in the same step; and "Remove the constant" (Delete) on one that holds a constant, even one too long for a field, `input.clear_constant`. A `yield`, of the arm shown, an `until`, a `next`, a `collect`, a `last` and the initial value of a carry take them as an input of a node does (#741). Neither is offered on `after:`, on the template of a `string.format`, on an output of the function, which only a wire gives (2.4), or on what the header of a structure reads (what a `match` looks at, an `in`, a range, a `timeout`), which the double-click edits where it holds a constant or a hole. "Detach the constant", on a constant that the drag of its box takes off its terminal (above), so neither on the template of a `string.format` nor on a constant too long for a field, makes it a named constant as that drag does, in the frame of its node and with no `at`, so that the automatic placement puts it. "Attach to its input", on a named constant that is not a hole, writes its value on the input that reads it, and the node goes, as the drag back onto its terminal does (2.7, "Moving"), but whatever its name and its size: `input.set_constant` with `replace`, then `node.delete`, in one `commands.batch`, one step. It is greyed, its reason on hover, when several places read the constant, an `after:` or a line that gives it a new name among them, when nothing reads it, when what reads it, such as an output of the function, the header of a structure, an `after:`, an array written in a call or a line that gives it a new name, takes no constant from the canvas, on a constant too long for a field (#779), and when an open wire starts from the name of the constant ("A wire of `duration` is left open: remove it first"): the wire would go with the constant. A right-click on the pill of a constant, or on the terminal of an input outside the box of its node, opens the menu of that input. On a value of a variadic parameter or an element of an array but the only one, "Remove value" (Delete): `input.remove_value`, the values after it move up one place (#419). On a wire that several readers read, the branches of the segment right-clicked: on a segment of one branch alone, when the whole wire was selected already, "Remove this branch", `wire.disconnect` of its reader, one step; otherwise the click selects that branch, which `Delete` takes away; on a trunk that several branches share, or on a junction, an entry for each reader whose branch runs along it, "Remove the branch to `a`", the node alone when it reads the value once, its input when it reads it twice (`a.x`, `a.y`); more than five go in a submenu, "Remove a branch ▸"; none of these entries has a key, nor has "Arrange this wire". A wire of one reader has none, Delete takes it away; nor has a reader that `wire.disconnect` does not name, a node with no name or the notifier of an arm, which does not count as a second one (#758) |
| Right-click | the edge of the frame, a terminal of the frame | "Add input" and "Add output": a field in place on that edge for its name (`name`, or `name = default` for an input), then the list of types, searched as quick insertion searches, the types of the language first, then those of the project and its libraries, each named as the file writes it (`Mode` in a file of its library, `driver.Mode` in any other), those of the root only in a file of the root; a unit typed by its name gives the number of that unit (`mV` gives `f64[mV]`; `ohm`, `u` and `deg` spell `Ω`, `µ` and `°`), any named unit of spec 3.3 with its prefixes; what is typed and is no type of the list (`[f64[V]]`) is the last line, muted, under a separator, ``Write `[f64[V]]` as typed``, left out when only its case differs from a type of the list, by its whole name or its last part (`mode`, with `driver.Mode`); the type chosen is `signature.add`. With a default, the list opens on its type, chosen, which Enter takes: that of a literal where nothing is expected (spec 3.4), a number in a unit of time being a `duration` and an integer that an `i32` does not hold an `i64` (`0.5 A` gives `f64[A]`, `200 ms` `duration`, `3` `i32`, `true` `bool`), or the enumeration of a variant that the project knows (`Mode.Fast` gives `Mode`); a default that reads as no constant, or as a name of no value, is a text, written between quotes, and the list opens on `string` (`log = soak.log` writes `"soak.log"`), unless it opens like a number, a digit after a sign or none: a number mistyped, `0,5 A`, `1.` or `192.168.1.5`, stays as typed and `signature.add` refuses it, saying it is neither a number nor a text and how to write each; one in quotes stays as typed, and so does a literal of no one type, `[1, 2.5]` or a number in a unit that is none, for `check` to judge, the list opening as without a default (#827). `name: type` typed in full adds it at once. On a terminal of the frame, also "Rename", "Type…" (the same list, `signature.set_type`), "Default…" (an input), "Make required" (an input, greyed when it has no default: `signature.set_default` with no default, 2.4, #792) and "Remove the fixed position" of a terminal that `layout` places; "Add to the front panel", `panel.add` of an element with the name of the terminal, of the usual kind of its type (below), placed automatically: the diagram stays shown, and the status bar says what was added; and `Delete` in the common group (`signature.remove`) |
| Right-click | the empty canvas | The list of quick insertion (below), "Paste" at its bottom. Setting: "right-click on the empty canvas", `menu` opens a menu first (below). Either way the selection goes, as with a click there |
| Click | the `+` after the tabs of a structure | "Add arm…" (below): the field of its patterns, or for an `events` the list of the arms it can take: `structure.add_arm` |
| Click, twice, or drag | the canvas, with a structure chosen in the list or clicked in `Palette` | Draws the structure from corner to corner, around the nodes it touches: `structure.surround` with `at` and `size`. A double-click, or Enter, places it at its default size; Escape gives it up (2.7) |
| Drop | from the panel `Palette` ([ide.md](ide.md), 4) | `node.add` with `at`, where it is dropped; over a wire, into it (2.5). A structure, at its default size: `structure.surround` (2.7) |
| Drop | an element of the view `Panel` beside the diagram ([ide.md](ide.md), 3) | On an input of the same function that names an element, its terminal, its tag or its hole, or on the face of a `ui.get` or a `ui.set` or the name under it: names it there (`input.set_element`), as the list of a double-click does. During the drag, the inputs that take the element are marked in `select.stroke`; one of another type under the pointer is marked in `mark.invalid`, with the reason, and takes nothing. Dropped anywhere else on the diagram, or given up by Escape, it does nothing, and the element stays where it was on the panel (#575) |

**The hints.** The status bar names what the rows above do on what the pointer is over (a node, a wire, a terminal), and
with a modifier held, the rows of that modifier; its texts are the rows of this table, kept once in the editor
(`crates/editor/src/hints.rs`) and tied to it by a test, so a gesture added to the table has its hint. It says the
modifier and the drags as the settings give them ("drag on a wire", Shift+Alt). A row shows only where its target in
the table holds: `Ctrl+drag` for a wired terminal, `Alt+drag` for a terminal of a block or of the function, the edges of a structure for
their own drag. A square that slides keeps its rows with Alt, which changes nothing there. With part of a combined modifier held (Shift, when the modifier is Shift+Alt), the text shows the rows
that those keys start, and the cursor changes only when the keys held are exactly those of one drag. Setting: "hints in the status bar",
on by default ([ide.md](ide.md) 2, [commands.md](commands.md) 9.7; #357).

**Scroll bars.** A thin bar at the right edge of the canvas and one at its bottom, over the drawing, show where the view
is and how much lies outside it, as in a code editor (#383). A bar covers the drawing (its extent, every frame and wire,
and the banner of the values of a run, [6.1](visual-notation.md)) together with the view: its thumb is the share of that the view shows, at
its place along it, 24 points long at least. A view panned past the drawing lengthens the bar, which shortens back once
the view returns. A bar whose axis shows the whole drawing is hidden. The thumbs follow every pan and zoom, by a gesture
or by the IDE (`Fit`, a zoom of the status bar), and a drag of a thumb or a click on a track (above) moves the view
only: no command, no step of undo. Their colours come from the theme (`ink.muted`, faint for the track). Setting:
"scroll bars", `auto` by default: the bars show while the pointer is over the canvas or the view moves, and fade out a
second after; `always` keeps them whenever the drawing goes past the view.

**Scrolling at an edge.** During a gesture, the pointer near an edge of the canvas scrolls the view that way, both ways
near a corner, and stops as soon as it moves away (#941): while a wire is drawn, by a drag or by clicks, while nodes, a
segment of a wire or the box of a constant are dragged, while a frame, a text or an array is resized, while a structure
is drawn from its first corner (2.7), and while a rectangle selects. It starts at 32 points from the edge and goes faster
as the pointer comes closer, up to 1,200 points a second at the edge *(proposed)*, at any zoom. What the pointer holds
stays under it; what is already placed, a bend or a first corner, keeps its place on the diagram.

- An edge scrolls only once the pointer has been away from it during the gesture: a wire started from a terminal near an
  edge does not run away.
- A drag scrolls past the edge too, at the full speed. A wire by clicks and a structure scroll only while the pointer is
  over the canvas, so that the way to a menu moves nothing, and not during a click nor for the time of a double-click
  after it. A wire started with the keys, or that Tab took to a terminal, scrolls once the pointer moves.
- The view stops when the edge of the drawing reaches the middle of the canvas; the wheel has no such limit.
- It moves the view only: no command, no step of undo. Escape ends the gesture and leaves the view where it is. Reduced
  motion does not stop it: the user moves the view.

**The context menus.** A right click selects what it is on, unless that is selected already: what the menu
will act on is what the user sees selected. A terminal of the frame, whose menu acts on one, is selected alone. What it is on is what a click there would take: a wire that passes behind a
node leaves the node its menu. It opens on everything the canvas draws, a wire of one reader included. It stays open when
the diagram changes under it, while the terminal, the wire or the node it is on is still there. Every
menu has the same order, a line between the groups:

1. **what is proper to the thing**, below;
2. **the common group**, always at the same places: `Cut`, `Copy`, `Paste`, `Duplicate`, `Delete`, those that do not apply
   greyed. `Paste` puts the clipboard at the pointer;
3. **what leads elsewhere**: `Go to definition` (F12) on a call, the action of the same name in the view `Text`, greyed on
   a primitive; `Find every use` (Shift+F12) on a call, a primitive included ([ide.md](ide.md) 4); `Help` (F1), of the thing itself ([ide.md](ide.md) 4), its node on a terminal of a node.

An entry that belongs to another kind of thing is not there; one of this kind that cannot act now is greyed, its reason
on hover. Each entry shows its key when it has one. In a function of a shipped library, which is read only, what would
edit is greyed: `Copy`, `Go to definition`, `Find every use`, `Help`, `Unfold` and `Fold`, `Select all` and `Fit` act, and a right click on the empty
canvas opens its menu whatever the setting. Outside the canvas, a menu has of the common group only what exists
there ([ide.md](ide.md) 3 and 4).

| On | Its own group, in this order |
|---|---|
| a terminal of a node, its constant | `Add a node…` (Space); `Constant…` (Enter), or `Element…`; `Start a wire` (W); `Remove the constant`, `Remove value` or `Remove the element` (Delete); `Detach the constant`; `Take a field ▸`; `Make an input of the function` or `Make an output of the function`; on a terminal of a structure, what its part has ("The parts of a structure", below): `Make it a …`, `Type…`, `Remove …` |
| a square on the edge of a structure | what its part has ("The parts of a structure", below): `Make it a …`, `Type…`; for an outer value or an output that slides, `Remove the fixed position`; `Remove …` (Delete) |
| a wire | `Insert a node…` (Space), `Branch to a new node…`; `Arrange this wire`; `Take a field ▸`; `Remove this branch`, when the whole wire was selected already, or `Remove the branch to` each reader |
| a node | `Rename…` (F2), when it has a name; `Label…`, which shows F2 when it has none; `Unit…`, `Type…`, `Remove the types`; `Attach to its input`; `Unfold` or `Fold`, on a construction whose fields are all constants ([3.1](visual-notation.md)); `Arrange` (Shift+Alt+F), greyed when nothing of the node is fixed; `Remove the fixed size`, on a structure; `Reset the terminals of this block`; `Surround with ▸`; `Make a function…` |
| a structure, by its header, its edges or a tab | What it has first (`Add arm…`, `Edit patterns of …`, `With its value`, `Remove arm …`; `Add carry…`, `Add clause…`, `Add until`); `Continue on error`, `Parallel`; then as a node |
| several nodes | `Arrange`, `Surround with ▸`, `Make a function…`, and nothing that acts on one node alone |
| a terminal of the frame, its name or its default outside | `Add a node…`; `Rename…` (F2), `Type…`, `Default…`, `Make required`; `Add to the front panel`, greyed when its element is there already; `Take a field ▸`; `Remove the fixed position`; `Add input`, `Add output`. In the common group, `Delete` removes it from the signature, and shows no key, since the key Delete does not |
| the edge of the frame | `Add input`, `Add output`; `Remove the fixed size` |
| the empty canvas, on `menu` | `Add a node…` (Space), `Select all` (Ctrl+A), `Arrange`, `Fit` (Ctrl+0); only `Paste` of the common group |

- **On a terminal**, the common group would act on the node while the key Delete acts on the terminal: the menu has in its
  place one submenu, `Node`, with the name of the node (`Node scpi.query_f64 ▸`, `Node for ▸`), which holds the whole menu
  of the node, but `Go to definition` and `Find every use`, which are outside it. Its entries show no key, but F2: the others would act on the
  terminal, or on the whole function.
- **`Add to the front panel`** adds the usual element of the type of the terminal, whose kind the `Inspector` of the view
  `Panel` changes: for an input, `numeric` for a number, `text_box` for a text, `switch` for a boolean, `dropdown` for an
  enumeration whose variants hold no value; for an output, `numeric`, `text_box`, `led` for a boolean or an enumeration,
  `chart` for an array of numbers or a waveform, `graph` for a struct of arrays, `error` for an error. It is greyed for
  a type that no element of that direction shows, and when the panel has an element of that name.
- **`Add a node…`, `Insert a node…` and `Branch to a new node…`** open quick insertion (below) in place of the menu, already
  filtered; the node chosen is placed and wired in one step, as by a drop. Each is greyed when no node fits.
  - `Add a node…`, on a terminal: the nodes that take the value of an output, or give that of an input, in place of the wire
    or the constant that it holds. The node falls beside the terminal, as with Space on it; before an input that has a
    structure beside it, it is placed automatically. A notch stands for the value that enters there, and `after:`, which
    carries no value, does not have the entry.
  - `Insert a node…`, on a wire: the nodes that take its value and give one back of the same type. The node goes into the
    wire, to the reader nearest to the click, its middle where the click was, fixed there, as a function dropped from
    `Palette` (2.5). It is greyed on a wire that no node goes into ([commands.md](commands.md), 9.2): to the notifier of an arm of
    an `events`, to the `next` of a carry, to the edge of a structure that the value enters, to a `yield`, a `collect` or a
    `last` that its name does not tell apart. Space on such a wire says so in the status bar.
  - `Branch to a new node…`, on a wire: every node that takes its value, on a branch that starts where the click was, on the
    grid of 8. The node falls to the right of that point, under the wire.

**With the keyboard**, on the canvas.

| Key | Does |
|---|---|
| Space | Quick insertion (below) |
| Ctrl+Shift+P | The command palette |
| F1 | The help of what is selected, with the keyboard; again, the keyboard back on the canvas ([ide.md](ide.md) 4) |
| Delete, Backspace | Deletes the selection: `node.delete` for nodes, `wire.disconnect` for wires, `input.clear_constant` for a constant on its terminal, one step. On a terminal, it removes what the terminal holds (its wires, those of its value in the structures that it enters too, its constant; the element that the argument of an element parameter names, which leaves the hole `?`, `input.set_element`, #525); on a square on the edge of a loop, the part that it is (`structure.remove_part`), and on that of a value that passes as it is, or of a `collect` or a `last` whose output is `_`, nothing, and the status bar says why; on a value of a variadic parameter or an element of an array (but the only one) in focus, the value itself, with its wire or its constant (`input.remove_value`, #419); an input or an output of the function itself is removed only by `Delete` in its context menu (`signature.remove`) |
| Ctrl+C, Ctrl+X, Ctrl+V, Ctrl+D | Copy, cut, paste, duplicate (below) |
| Ctrl+Z; Ctrl+Y, Ctrl+Shift+Z | Undo; redo ([commands.md](commands.md), 9.1) |
| Ctrl+S | `Save`: every change is written as it is made, so it writes nothing, and the status bar says so for a few seconds *(proposed)*; a field in place that is open is entered first, as on Enter; in the view `Text`, it writes the text typed at once, without waiting for the pause ([ide.md](ide.md) 2) |
| Ctrl+A | Selects every node of the frame that holds the focus |
| Ctrl+0; Ctrl+1 | `Fit`: the whole function in the view, at 100 % at most; `Actual size`: 100 %, around the centre of the view; in the window that has focus, as the menu of the zoom of the status bar ([ide.md](ide.md) 2) |
| Shift+Alt+F | Arrange (2.4): the selection, or the whole function when nothing is selected, as Format Document in VS Code |
| F12 | `Go to definition`: opens the function that the call selected calls, or that of the terminal in focus, as a double-click on its body; the status bar says why when nothing opens |
| Shift+F12 | `Find every use`: lists in `Search` the uses of the function that the call selected calls, or of the function shown when nothing is selected ([ide.md](ide.md) 4) |
| Ctrl+F | `Find…`: a text in the function shown, the nodes and the terminals found marked; Enter and Shift+Enter go through them ([ide.md](ide.md) 3) |
| Shift+Alt+Left, Shift+Alt+Right | Adds to the selection what feeds it (upstream) or what it feeds (downstream), one level per press; with Ctrl too, every level. An exception to the rule above, so that Alt+Left and Alt+Right are Back and Forward, as in the IDEs its users know (#445) |
| Alt+Left, Alt+Right; on macOS, Ctrl+- and Ctrl+Shift+- | Back and Forward: to the function where the last jump started, with its selection, and to where Back left ([ide.md](ide.md) 3) |
| Ctrl+P | The palette of the project: functions, types and files; `>` commands, `@` nodes, `:` a line ([ide.md](ide.md) 5) *(planned)* |
| Ctrl+Tab, Ctrl+Shift+Tab | The tabs in the order of their use, Control on macOS too ([ide.md](ide.md) 3) *(planned)* |
| F8, Shift+F8 | `Next problem`, `Previous problem`: moves the focus to the next or the previous diagnostic of the function shown, on what it names (2.5), in the order of `Problems` and around its end; its node is selected, and brought into view when it is not ([ide.md](ide.md) 4) |
| Backspace, a wire started by a click or by W | Takes its last bend away, and nothing else (2.7) |
| Escape | Cancels the gesture in progress; otherwise goes up one level (a terminal to its node, a node inside a structure to that structure); otherwise clears the selection |
| Tab, the arrows, Enter, W, Ctrl+arrows | Moving around and wiring without a pointer (below) |

Shift+[ and Shift+] were set aside for upstream and downstream: on an AZERTY keyboard, `[` and `]` need AltGr.
In a browser, some of these keys (Ctrl+Shift+P in Firefox, Alt+Left and
Alt+Right for Back and Forward, Ctrl+P to print, Ctrl+Tab between the tabs of the browser, Ctrl+D for a bookmark,
Ctrl+1 for the first tab, Ctrl+S to save the page, Alt and a letter) belong to the browser, and the field of the top
bar is there for the palette, the arrows of the top bar for Back and Forward ([ide.md](ide.md) 3), the toolbar and the menu of the zoom for 100 %, `Download` for a copy of the
project.

**A field in place** writes on Enter, and on a click elsewhere: what was typed is never lost; Escape writes nothing.
A dialog that comes up over the field, as the question of an agent does by itself, does not write it: behind the
dialog, the field keeps its text, and once the dialog is closed, the field has the keyboard again, its cursor and its
selection as they were, unless a list opened in front of the dialog is in use: the list keeps the keyboard, and the field
is written. A click that opens a dialog, as on `Settings`, is a click elsewhere, and writes the field first. The command
palette opened over the field writes it too.
A command that refuses leaves the field open with its text, a border in `mark.invalid` and the message under it. Enter on a text unchanged writes nothing, but in a text that holds nothing yet (2.7). The field of a template shows it
between its quotes, which the IDE writes back, a `"` typed escaped; a label is unique among the labels (R-17), and may
bear the name of a value. While the command of a field is on its way, no other field opens.

**Quick insertion.** One catalog, the one of the panel `Palette`, opened where the work is:

- **a wire dropped on the empty canvas**: the list holds what takes the type of the wire; the node chosen falls where
  the wire was dropped, already wired, in one step (`node.add` and `wire.connect`, one `commands.batch`); a branch starts
  where its drag did;
- **Space on the empty canvas**: the whole list; the node falls under the pointer, or at the focus when the pointer is
  not on the canvas;
- **a right-click on the empty canvas**: the same, with "Paste" at its bottom, which pastes there;
- **Space with a node selected (autopatch)**: the node falls to the right of the one selected, without moving the
  others, in a frame that sees its value, and its first input that takes the first output of the selected node is wired
  to it. Setting: "autopatch from the keyboard", on by default; off, Space works as on the empty canvas;
- **Space with a wire selected**: the node goes into the wire (`node.add` with `into`), into a branch selected when only some
  are, its ghost shown where it will fall (2.5);
- **Space with a terminal in focus, or a notch selected**: as a wire drawn from it and dropped on the empty canvas, the node falling beside the
  terminal, in a frame that sees its value. With several nodes selected, Space works as on the empty canvas;
- **`Add a node…`, `Insert a node…` and `Branch to a new node…`**, in the menu of a terminal or of a wire ("The context menus",
  above).

The list holds the functions that the project can call (its own, its libraries', those of `core`), the struct types
and the variants that hold values (a construction), and a constant: text that reads as a constant (`240 V`,
`"MEAS?"`) puts "constant `240 V`" first (`constant.add`). The search is fuzzy, on the name and the name of the
library. It also finds ten functions of `core` by an operator and by words: `core.add` by `+`, "add" and "plus",
`core.sub` by `-`, "subtract" and "minus", `core.mul` by `*`, "multiply" and "times", `core.div` by `/` and "divide",
`core.lt` by `<` and "less than", `core.le` by `<=` and "less or equal", `core.gt` by `>` and "greater than", `core.ge` by
`>=` and "greater or equal", `core.eq` by `==` and "equal", `core.ne` by `!=` and "not equal". It also finds structures
and printing functions by familiar words from other languages (in `Palette` too): `match` by "if", "switch" and "case",
`loop` by "while" and "repeat", `for` by "foreach", `handle` by "try" and "catch", `string.format` by "printf" and
"sprintf", and `console.write_line` then `string.format` by "print"; typing the whole word puts what it names first,
behind a function of the project of that exact name. An operator typed alone puts
its function first; text that reads as a constant (`-5`) is still a constant.
The order is deterministic and works offline: first what takes the type (when a wire filters), among those first the ones whose first required input takes it, then what this user inserted most recently, then the alphabet.
The recent insertions are kept on the machine of the user; no model ranks the list and nothing asks the network. The filter is the predicate of `wire.connect`, so the list never offers what the drop would refuse.
What it shows at rest, its rows and its height are in 2.7. The arrows move in the list, Enter inserts, Escape closes. The node gets
its name at once (N-14), and the `use` it needs is added (`node.add`). A call of `queue.new` or `notifier.new`
asks next for its type, in the list of types of "Type…" (2.6), and is added with it (`queue.new<f64[A]>`);
Escape there adds it without, which `check` reports (`LC3019`) until "Type…" on the block gives one
(`node.set_types`, [commands.md](commands.md) 9.10). "Type…", in the context menu of a call to a generic function, opens
that list once for each of its type variables, in order, and writes them in one step; Escape on any of them writes
nothing. "Remove the types", in the same menu, writes none (`[]`), and is greyed on a call that writes none. An input whose type is a type variable that the call writes takes its constant as one of that type, the
initial value of a `notifier.new<bool>()` from the list of a boolean. The list also holds the structures, `match`, `handle`, `for`, `loop` and `events`: one chosen is drawn by its
two corners, on a hole or on the wire that the list was opened from (2.7).

**Surrounding with a structure.** "Surround with ▸ `match`, `handle`, `for`, `loop`, `events`", in the context menu of a
selection, the menu `Edit` and the command palette, puts the selected nodes, of one frame, in a new structure
(`structure.surround`, [commands.md](commands.md), 9.6), one step; nothing moves on the screen. A `match`, a `handle` and
a `for` need a value first: a list opens where the selection is, as quick insertion does, of the values that the frame
sees and that the kind takes (a boolean, an integer, a string or an enumeration for a `match`, an error for a `handle`,
an array for a `for`, which also takes a range typed as the text writes it, `0..n`), those that the selection reads
first, then in the order of the text. Enter surrounds, Escape cancels and writes nothing. The arms come complete
(`true` and `false`, each variant; `ok` and `_(other)` for a `handle`, its error bound to `other`, numbered when taken,
N-14), and the nodes go into the first. A `loop` surrounds at once. An `events` asks first for the source of its arm, typed as the text writes it (`stop`, `voltage(x)`,
`timeout 1 s`), in a field that lists the controls of the panel of the function (but that of an input or an output, R-23), its element
parameters, and the notifiers that the frame sees; the nodes go into that arm. The arrows choose a row, and Enter on it or a click writes its
name, bare, the field staying open for `(x)`; Enter with no row chosen surrounds. A `timeout` is typed.

**Making a function.** "Make a function…", in the context menu of a selection, the menu `Edit` and the command
palette, moves the selected nodes, of one frame, into a new function of the same folder, and puts a call to it in
their place (`function.extract`, [commands.md](commands.md), 9.8), one step over both files; the call stands where the
nodes were, and what reads their values outside still reads them. A field opens on the selection with the name
`new_function`, numbered when taken (N-14), selected: Enter makes the function, Escape writes nothing, and a name that
is taken or invalid keeps the field open with its reason. What the nodes read from outside becomes the inputs of the
function, what they give outside its outputs, named as the values; an error that enters and one that leaves become its
`err`. The entry is greyed, its tooltip saying why, for nodes of several frames; for a value that crosses with no known
type, or a node that reads a panel element or waits on one, the field says why and writes nothing.

**A terminal made by a wire.** A wire drawn back from an input, dropped on the left edge of the frame of the function, on no terminal, makes an input
of the function that gives that input its value; one from an output, dropped on the right edge, makes an output of the function that takes that value.
`signature.add`, `wire.connect`, then `terminal.move` to the height of the drop (2.4), in one `commands.batch`, one step of undo. By clicks, a click on
the edge does the same (2.7), and the bends are left out.

- **Its name and its type** are those that "Make an input of the function" and "Make an output of the function" give (the context menus, above).
- **From an input**, of a node or of a structure, wired or not: what it held is replaced, by the rules of a wire drawn back (2.4), "replace only with
  Alt" included. A constant that it held becomes the default of the new input. Of the range that a `for` walks, it is the start: `0..n` gives an input
  whose default is `0`, and `n` keeps its wire.
- **From an output**, read or not: what reads it keeps its wire, and follows the name that the value takes (2.4, "The name of a value bound to an
  output").
- **Refused**, with the reason during the drag: a terminal whose type is not known; a constant too long for a field, or that no input can have as its
  default (a name that `check` does not know, an array with a hole); and the value of a node inside a loop, which the right edge of the loop takes
  out first.
- **Nothing is made** from an `after:`, from a value that a structure gives its body, from a terminal of the function, by a branch, by a wire of a
  field, by an open wire, nor by Ctrl and a drag: a drop there is one on the empty canvas.

**The parts of a structure.** Each gesture is one step of undo ([commands.md](commands.md), 6.7). "Add arm…", "Add
carry…", "Add clause…", "Continue on error" and "Parallel" are also in the menu `Edit` and the command palette, on the one
structure selected:

- **An arm.** "Add arm…", in the context menu of a `match`, a `handle` or an `events`, or the `+` after its last tab (after the `›` of
  its selector when the tabs do not hold; the canvas draws it, an image does not; in the room that the row leaves for it
  inside the frame, [5.2](visual-notation.md)), opens a field in place, where the patterns are typed as the text writes them (`1, 3..=5`,
  `io.timeout(err)`). Enter writes `structure.add_arm`, Escape writes nothing. A double-click on a tab, or "Edit patterns of …" in
  the context menu of the structure, opens the same
  field on the patterns of that arm (the one right-clicked, else the one shown): `structure.set_patterns`. "Remove arm"
  in the same menu removes it with its nodes (`structure.remove_part`), greyed on the only arm left. "With its value",
  after "Edit patterns of …" in the menu of the arm `_` of a `handle`, is checked when the arm binds the error: it
  takes the error away, what read it left with a hole, or gives it back under `other`, numbered when taken (N-14), by
  `structure.set_patterns`, as for an arm of an `events` below (#828).
- **An arm of an `events`**. "Add arm…" and the `+` open a list under the `+`, or over it near the bottom, that of quick insertion: a search
  field, on the names of the sources, the lines under the titles `Controls`, `Element parameters`, `Notifiers` and `Time`, the arrows, Enter and Escape. A line is the
  arm it writes, with the kind of its control or its type: `gain(x)`, `stop` for a `button` (`stop(x)` when `held`), `quit(x)`, `timeout 1 s`; those
  that have an arm already are not there, nor what an arm cannot wait on: the control of an input or an output of the function (R-23), a
  notifier that depends on the structure. `x` is numbered when a value, an element, a library that the file imports (`a` for `use a.b`) or a type of its library
  (except an opaque type or an alias of one) has that name (N-14, R-1). One
  chosen is `structure.add_arm`, one step, and its tab is shown. "Type it…", at the bottom, opens the field above on what was searched, its cursor at the end, the source typed
  as the text writes it, over the list of the sources, chosen as when surrounding. A search that says more than a name, as `timeout 5 s`,
  chooses that line. "With its value", in the context menu, after
  "Edit patterns of …" and on the same arm, is checked when the arm has its value: it takes the value away, what read it left
  with a hole, or gives one back (`structure.set_patterns`). A `timeout` has no such entry.
- **A carry.** "Add carry…", in the context menu of a `loop` or a `for`, opens a field in place at its left edge,
  `name = initial` (`acc = 0 V`), or `name: type = ?` for a carry that starts from a hole: `structure.add_carry`. Its
  `next` is wired as any input. A `for parallel` takes none, and the entry is greyed (spec 6.2).
- **An outer value brought in** (#787). A wire from an output, or a branch, dropped on the left edge of a `loop`, a `for`, a
  `match`, a `handle` or an `events` brings its value in before anything there reads it: `wire.enter`, one step. The notch goes
  on the grid of 8 of the frame, at least 24 from the others of that edge, under the header and the tabs; its terminal inside is
  hollow, the program runs, and `check` gives a warning until a node reads the value (`LC5026`). A wire then starts from that
  terminal, or ends on it, as from any output. When the value enters there already under that name, nothing is written and its
  notch is selected. An array dropped on a `for` is a clause (below), and with Alt held at the drop it enters whole; the Alt that
  started a branch counts only once pressed again. A terminal or a square under the pointer takes the wire before the edge does.
  The bends that lie in the frame around the structure are kept. Delete on the square, on its terminals or on its wire outside
  removes a notch that nothing reads (`wire.disconnect`); one that is read stays. A notch that nothing reads takes its value as
  a node does: the node that gives the value can go into a function or a structure, which then gives the value, and the wire
  stays.
- **A value asked from inside.** A wire drawn back from an input inside a structure dropped on the left edge of that structure, on no terminal:
  a value enters there, already wired to the input, and outside a hole waits for it, `b = ?`, one step of undo. The height is that of the drop, by
  the rules of "An outer value brought in". The hole has the name of the input, numbered when taken (N-14), and the placement puts it in the
  frame around the structure. Its value enters whole, on a `for` too, and Alt makes nothing else. What the input held is
  replaced, by the rules of a wire drawn back (2.4). Of structures inside one another, the edge under the drop answers: the hole goes just outside
  of it, and the value goes on through those inside. The `collect`, the `last`, the `until` and the `yield` of a structure ask it in the same way;
  an `after:` asks nothing. By clicks, a click on the edge does the same (2.7), and the bends are left out.
- **A hole with a name filled.** A wire from an output dropped on the pill of `b = ?`, or on its notch on the edge of a structure: what read the
  hole reads that value, and the hole goes, one `wire.connect`. The notch keeps its height and the wires of the hole their routes; where
  the value has a notch already, there is one, at the height that the file gives the value, else that of the hole. The bends of the new wire are left out. A double-click on the pill gives it a
  constant instead, which keeps the name (`constant.set`).
- **An outer value made a carry** (#785). "Make it a carry", in the context menu of the notch where a value enters a
  `loop` or a `for` ([5](visual-notation.md), "Outer values"): `structure.add_carry` with the name of the value, which starts from it. What read
  the value in the body reads the carry, and the wire from outside goes to its initial value, its route kept. Its `next` is
  left to wire. A value that a line gives another name (`b = k`, spec 5.1) is carried under the name that the body
  reads. Disabled on a `for parallel`, and its tooltip says why (spec 6.2); for an `error` in a `loop` without
  `continue_on_error`, the tooltip says that the loop will stop on the first error (spec 6.3). The notch of a `match`, a `handle` or an `events` has no such
  entry.
- **The `until` of a `for`**. A wire of a `bool` from inside a `for` dropped on its inner right edge, in the
  corner above the error register where the `until` of a `loop` stands, 24 high, above the bottom of its frame when it
  has no error register: the `until` terminal appears under the pointer
  as the drag reaches it, as the insertion of a drop is marked, and the drop writes `structure.add_until` with that
  value. "Add until" in the context menu of a `for` writes it with a hole; "Remove until" takes it away
  (`structure.remove_part`). "Add until" is greyed on a `for parallel` (spec 6.2).
- **A clause.** "Add clause…", in the context menu of a `for`, opens the list of values of surrounding (above), its
  arrays, and a range typed as the text writes it: `structure.add_clause`, its name from the value (N-14). A wire of an
  array from outside dropped on the left edge of a `for` adds it at once; with Alt, the whole array enters ("An outer value
  brought in", above).
- **A `collect` or a `last`.** A wire from inside a loop dropped on its inner right edge: `structure.add_collect`, or
  `structure.add_last` with Alt held, the output at the height of the drop (`y`): on the grid of 8 of the frame, at least 24 from the
  others of that edge, a carry and the `until` among them, under the header and above the bottom. A drop beside the header, or too near
  another square, takes the nearest height that is free. A square, a terminal and the corner of the `until` take the wire before the edge
  does. A wire to an input outside the loop takes the value out too ("Out of a loop", in
  "Drawing a wire" above). A wire from the terminal inside of an outer value does the same.
- **An output of a `match`, a `handle` or an `events`.** A wire from a value of an arm, or from an outer value that enters there, dropped on the inner right edge of
  that arm, on no terminal, as a loop takes a `collect`: `structure.add_yield`, which adds the output, after the others,
  that arm yielding the value and the other arms a hole (#380), at the height of the drop, as a `collect`, with the arms in tabs, whichever is
  shown; unfolded, and for the error of the bottom line, the placement chooses. One that gives nothing
  (`_ = match …` without a `yield`) shows no terminal there, and takes it in the same way (2.7). The arm is the
  one shown in tabs, or, unfolded, the one whose edge it is; an arm has no box, so its edge is that of its structure. A
  wire from that output then takes it further.
- **An output asked from outside.** A wire drawn back from an input, or from an output of the function, dropped on the right edge of a
  structure, on no terminal: the structure gives that input a new output, already wired, with a hole inside that a wire fills later, one step
  of undo. A loop takes a `last ?` or a `collect ?`, as the type of the input says, and Alt takes the other one (2.5); a `match`, a `handle`
  or an `events`, a `yield ?` in each arm. The height is that of the drop, as from inside. The first `error` of the arms has none: it goes on
  the bottom line. For an `error`, a loop takes a carry from `none`, which has none either, and whose `next` is still to give, so that a `loop`
  stops on it (spec 6.3); a `for parallel`, which has no carry, takes a `last`. The output has the name of the output of the function that it gives; for another input, the
  name of that input, numbered when taken (N-14). What the input held is replaced, by the rules of a wire drawn back (2.4). The edge of a
  structure inside another that the input is not in takes nothing. An `after:` asks nothing. By clicks, a click on the edge does the same (2.7),
  and the bends are left out.
- **Removing a part.** "Remove carry `x`", "Remove clause `x`", "Remove collect `y`", "Remove last `y`", in the context menu of its
  terminal or of its square, a carry on either edge: `structure.remove_part`. Delete on the square does the same; on the
  terminal, it removes only what it holds (its wires, its constant). The only clause of a `for` stays, and its entry is greyed.
  An output of a `match`, a `handle` or an `events` has no such command: Delete on its square removes nothing, and the status bar says so.
- **Changing how a loop takes a value out.** The context menu of the terminal of a carry on the right edge, where its
  `next` comes, of a `collect` or of a `last` ([5.1](visual-notation.md)) offers the other two: "Make it a carry", "Make it a
  collect", "Make it a last" (`structure.set_passage`); that of a carry on the left edge, where its initial value enters,
  offers "Make it a notch" (below).
  The output keeps its wires. "Make it a collect" and "Make it a last" are disabled while the body reads the carry, and
  their tooltip says why; so is "Make it a carry" on a `for parallel` (spec 6.2). For an `error` in a `loop` without
  `continue_on_error`, the tooltip says that the loop no longer stops, or now stops, on the first error (spec 6.3).
- **A carry made a notch** (#808), the way back of "Make it a carry". "Make it a notch", in the context menu of the
  terminal of a carry on the left edge of its loop: `structure.inline_carry`, one step. What read the carry in the body
  reads its initial value, which enters the loop by a notch ([5](visual-notation.md), "Outer values"), the wire from outside keeping its route; a
  constant becomes a named constant before the loop (spec 5.1), as the carry was named or numbered (`s2`, N-14). The
  `next` goes, and what read the output of the loop outside is left unwired, or with a hole. Disabled, its tooltip saying
  why, for a carry that starts from a hole, for one that starts from a constant and writes its type, which a named
  constant cannot keep, and for one read where the body binds another value of the name of its initial value (R-3); for an `error` in a `loop` without `continue_on_error`, the tooltip says that the loop no longer
  stops on the first error (spec 6.3).
- **The type of a carry** (#829). "Type…", in the context menu of the terminal of a carry, on either edge of its
  loop, opens the list of types of "Add input" (the table above) on the type the carry has, chosen, which Enter keeps,
  with "No type" first when the carry writes a type:
  `structure.set_carry_type`, one step. The carry keeps its `next`, its readers and its output, with their wires; `check`
  says what no longer fits the new type (`LC3007`). A carry that starts from a hole or `[]` keeps a type, which nothing else
  gives it: its list has no "No type". "No type" is greyed, its tooltip saying why, when the initial value has another
  type than the one written, a constant by its own type (spec 3.4: `carry n: f64 = 100` would be an `i32`), a value
  wired by its type: the carry would take it without a word.
- **Options.** "Continue on error" for a `loop`, "Parallel" for a `for`, checked when on, in the context menu of the
  structure: `structure.set_option`. "Parallel" is disabled while the `for` has a carry, and its tooltip says why
  (spec 6.2).

**`string.format`** arrives with an empty template, `string.format("")`, and its template field already open. The
template has no terminal (spec 5.4): Enter writes it with `node.set_template` ([commands.md](commands.md), 9.4), which
gives each `{field}` typed its input and keeps the wires of the fields that stay, by name; until then nothing is
written. Escape leaves the empty template. Inserting the node is one step, writing the template another. A parameter
that takes only a literal, as the template does, never takes a wire: neither a drop, nor autopatch, nor `into`.

**Copy and paste.** The clipboard holds text: the selection as a function of the language, in canonical form (spec
5.2), which an agent, a text editor or a message can read.

```text
labcraft 1
use visa
fn clipboard() -> () {
    …
}
layout {
    …
}
```

- **Copy** (`fragment.copy`) writes the `use` that the selection needs, the lines of the selected nodes in the order of
  the text, what each of them holds (constants, the nodes inside a selected structure), and the wires between them. The
  `layout` section holds a `node … at` entry for each node that has a name (spec 11), and the `via` points of the wires
  between them, as drawn. The nodes of the selection and their wires are counted from the top-left corner of the
  selection; the nodes inside a selected structure keep the coordinates of its frame. An input wired from outside the
  selection is left out, or gets a hole where the text cannot leave it out ([commands.md](commands.md), 9.1). A value
  that a node outside reads is not an output of `clipboard`. The text is a file of the language, header included (spec
  14), and the editor puts it on the clipboard of the system as plain text.
- **Paste** (`fragment.paste`) puts the body of the text in the frame under the pointer, or in the frame of the focus.
  The nodes keep their places relative to one another, from the top-left corner of the selection at the pointer, and
  each one that has an entry is fixed: what the diagram showed, the file keeps (2.4); a node without a name has none,
  and is placed automatically. Of the `layout` section, only the `node` and `wire` entries come, and the `frame … size`,
  the notches and the outputs of a structure copied; the signature, the `frame size` of the function, the terminals, `panel` and `icon` do not. A name already taken in the function, a label or the name
  of an output of the function included, gets a suffix (N-14), and its readers in the fragment follow; so does a value, the clause,
  carry or pattern of a structure included, that has a name that R-1 refuses to it: that of a library that the file or the
  text pasted imports (`a` for `use a.b`), of a type of the library of the file or of an element. A constant whose
  name nobody chose takes the next number of that name (2.7, "Its name"). The result
  lists the names in `renamed`, and a name that the fragment reads without binding it is left out. A call to a
  library that the project lacks is pasted as written, and `check` says so. One step. Any text that holds a function
  can be pasted, and its body is what comes.
- **Cut** (Ctrl+X) is copy, then `node.delete`, one step. **Duplicate** (Ctrl+D) is copy, then paste 16 to the right
  and 16 below, one step, without touching the clipboard.
- Pasting with the wires from outside kept is left for later (a "paste with its sources").

**Without a pointer** (N-8, D-03). Everything above can be done from the keyboard, and a screen reader can read what
the canvas shows.

- **The focus is the selection.** Moving the focus selects what it reaches, as in a list. Tab and Shift+Tab go through
  a frame in the order of the text (spec 5.2): its input terminals, its nodes, then its output terminals. Tab after
  the last one leaves the canvas for the next panel, and Shift+Tab before the first one for the previous panel, so the
  canvas never traps the focus. The arrows go to the nearest node in their direction, or in the order of the text
  when two are as near. The canvas scrolls to keep the focus in view.
- **Levels.** Enter on a node that is not a structure goes to its terminals: Up and Down along a side, Left and Right
  from one side to the other. Enter on a structure goes into its frame, in the arm shown; its own terminals (its
  notches, its carries) are the terminals of that frame. Ctrl+Page Down and Ctrl+Page Up show the next or the previous
  arm of the structure that holds the focus, as a click on its tabs does. Escape goes back up one level.
- **Moving a terminal of a block.** Ctrl and an arrow on a terminal of a node in compact view, as on a node (below),
  moves it to the next free place in that direction, onto the next side past a corner: `block.set_terminal` on the
  function called, one step each, with the note of 2.4.
- **Moving a terminal of the frame.** Ctrl and Up or Down on a terminal of the frame of the function, selected alone,
  moves it along its edge to the next free place on the grid in that direction, by 8, or by 64 with Shift: the presses
  that follow one another are one run, one `terminal.move` and one step of undo, as for nodes (below). Left and Right do not take it off its edge.
- **What Enter does on a terminal** depends on what the terminal holds: a wire, Enter selects that wire (its whole
  value); a constant, a default or a hole, Enter opens its field or the list of its values, as a double-click does, the
  list for a boolean, which Enter does not change. On an input of a node that holds nothing, Enter opens the same field,
  empty, or the same list ("Constant…", 2.6). It does the same on the
  inputs of a structure that take a constant from the menu (2.6, #741).
- **Wiring.** W on a terminal, or on a notch selected, starts a wire. Tab and Shift+Tab go through the terminals that would take it, in the order
  of the text, each drawn with its ring and the wire snapped to it (2.5). The filter is the predicate of
  `wire.connect`. Enter wires it, replacing as a drop does (2.4), and Escape cancels. Space opens quick insertion,
  filtered, as a wire dropped on the empty canvas does; the node falls to the right of the start of the wire.
- **A route by hand** has no key: "Arrange this wire" gives a wire its automatic route back, and W on an
  output draws a branch, with an automatic junction.
- **Moving.** Ctrl and an arrow moves the selection by 8, one step of the grid, its first node onto the grid of its
  frame and the others as far (2.4); with
  Shift, by 64. The presses that
  follow one another on the same nodes are one run, one `node.move` and one step of undo, as a drag is
  ([commands.md](commands.md), 9.1): the nodes show where they go at each press, as in a drag, and the move is written
  when the run ends; another key, a click or a second without a press ends it. The nodes of the selection in the frame
  of the first one move, as a drag moves those of the frame of the node it holds.
- **AccessKit.** Each node, terminal of a node, terminal of the frame and structure is an element of the tree of
  AccessKit, with a role and a name made of what 2.5 draws and its tooltips say. A node reads as
  "verdict, `core.lt`, error LC3001", and a terminal as "input high of verdict, `f64[V]`, constant 240 V", "wired from
  limit", "default 1.0" or "required input, not wired". An input of the function with a default says it: "input voltage,
  `f64[V]`, default 12 V". Under the element of its terminal, the name of each terminal of the frame of the function and
  each box of a default or of an inline constant, or the `?` in its place, have their bounds, where a double-click finds
  them, at every zoom: groups with no name, which give a screen reader nothing to read, that a program finds by their automation id, `name` or `value`. A
  constant on a terminal of a structure that only its body sees (a `yield`, an `until`, a `next`) has no element yet.
  A wire is reached from its terminals. What the status bar says (an undo and its author, a refusal) is announced.

### 2.7 Drawing with the mouse

How a program is drawn with the mouse, without the view `Text`. Where this section differs from 2.4 to 2.6, [3.1 to
3.3, 5.2 and 5.3](visual-notation.md), this section holds. Every gesture ends in commands that an agent calls too
([commands.md](commands.md), 9.11), and is one step of undo.

| Gesture | On | Does |
|---|---|---|
| Click | a terminal | Selects it; once selected, starts a wire ("A wire by clicks"). Setting: "click on a terminal", `select_then_wire` by default; `wire` does both at the first click, `select` only selects, the end of an open wire too (#741) |
| Click | a constant | On an input, gives its terminal the focus: Delete removes it, Enter edits it; a double-click edits it ("Constants") |
| Drag | a constant | Moves the constant; a wire starts from its terminal |
| Drag | the corner of a text or of an array | Changes its size |
| Click, twice | the canvas, a structure chosen in the list | Draws the structure from corner to corner, around the nodes it touches |
| Click | the empty canvas, a wire started | Adds a bend |
| Double-click | the empty canvas, a wire started from an output | Leaves the wire open there |
| Right-click | the empty canvas | Opens the list of quick insertion |

A press that moves less than 4 points on the screen before its release is a click; more is a drag.

**One list to add a node.** Space, a right-click on the empty canvas and a wire dropped on it open the same list, at the
pointer:

- **At rest**, under the search field: `Structures`, one row of five buttons, `match`, `handle`, `for`, `loop` and
  `events`, each with its mark; `Recent`, the four functions inserted last; `Functions`, the libraries, folded, each
  with how many functions it has. A click on a library or Right unfolds it, Left folds it. Left and Right go along the row
  of buttons.
- **Once something is typed**, the titles go and the best answers come first, as 2.6 orders them, the structures among
  them by their name.
- **A row** shows the icon of the function, its name, its operator if it has one (2.6), its signature with the names
  alone, `err` left out, and its library; the whole signature, with its types, is on hover.
- **Its height** shows ten rows at least when the window holds them; with no room below the pointer, it opens upward.
- **From a wire**, the structures that take its value stay, the others are greyed: `handle` for an error; `match` for a
  boolean, an integer, a text or an enumeration; `for` for an array; `events` for a notifier. The functions that take it
  are listed under them, unfolded, as 2.6 orders them. A wire drawn back from an input, and one that the node goes into,
  keep no structure.
- **From a right-click**, the list has `Paste` at its bottom. Setting: "right-click on the empty canvas", `list` by
  default; `menu` opens a menu first, with `Add a node…` and `Paste` (2.6, "The context menus").

The panel `Palette` has the structures too, as a group on top, open ([ide.md](ide.md) 4).

**A structure in two points.** A structure chosen in the list, or by a click in `Palette`, is not placed: the pointer
becomes a cross with the mark of the structure, for one structure.

- **Two corners.** A click gives the first corner, a click the second; a press, a drag and a release do the same. Both
  land on the grid of 8. Escape gives the tool up and writes nothing.
- **What it surrounds.** The structure goes in the frame under its first corner. The nodes of that frame that the
  rectangle touches go in, as a selection rectangle takes them, a node half inside included: left out, it would lie
  under the edge. They are lit in `select.stroke` while the second corner moves, and the status bar counts them. They do
  not move, and what crosses the frame follows 2.6, "Surrounding with a structure". On the empty canvas, the structure
  is empty.
- **The preview is the frame itself**, its band and its tabs included. The frame goes past the corners where it must:
  upward when the nodes leave no room for its band and its tabs, sideways and downward for a node half inside. When the
  file changes while the tool is held, the names that it shows (`item2`, `other2`) are those that the new text leaves.
- **Its size** is written (`frame … size`, spec 11), since the user drew it; "Surround with" still writes none.
- **The default size.** A double-click, or Enter a second time after the choice in the list, places the structure at its
  default size, 160 × 96 or what its tabs need, its corner at the pointer. So does a drag from `Palette`, where it is
  released. It takes the nodes it touches in the same way.
- **Its entry is a hole** `?`, wired afterwards: no list of values opens first. `match` starts with the arm `other`,
  `handle` with `ok` and `other` (`_(other)`, 2.6), `loop` with the hole of its `until`, and `events` with `timeout 1 s`. "Surround with
  ▸" (2.6) keeps its list of values, since the selection already says what it reads. A structure chosen from a wire
  takes that wire in place of the hole, an output without a name getting one; a `match` has the arms of its type at once,
  and an `events` the arm of that notifier with its value, `level(x)`, in place of its `timeout`.
- **The arms come with the first wire.** The first wire on the hole of a `match` whose only arm is still `other` writes
  its arms: `true` and `false`, or each variant of an enumeration. The nodes of `other` stay in the first. It is the
  same step as the wire, whether the wire is drawn, brought there by Ctrl and a drag, or comes with a node inserted from
  the hole.
- **A refusal** is said at the second corner, in the middle of the status bar, as every refusal
  ([ide.md](ide.md)), and writes nothing: the refusals of `structure.surround` ([commands.md](commands.md), 9.6).

**Constants.** The shape of a constant says its type, and its color doubles it ([4.3](visual-notation.md)). It holds for every constant:
written on a terminal, named ([3.1](visual-notation.md)), the default of an input of the function, the first value of a register.

| Constant | Drawn as | A double-click |
|---|---|---|
| Boolean | a toggle, without text | changes it |
| Number, duration | a box rounded on its left, its unit in the color of its family | opens a field |
| Text | a box with a bar on its left | opens a field |
| Enumeration, error category, `none`, function reference | a box with a small arrow on its right | opens the list of its values |
| Array of constants | a box between brackets, its first elements, then how many it has (`0.1, 0.2, … 12`) | opens a field |
| Hole `?` | a box dashed in `mark.invalid` (2.5) | opens what its type says: the list for what is picked and for a boolean, else a field |
| A name that is not known | the same box, with the name in it ([3.4](visual-notation.md)) | opens what its type says, as for a hole; on an argument that the function does not have, nothing, and the status bar says so |

- **Its box** is 12 high, so that it clears the wires of the places next to its own, 8 above and 8 below. A
  line joins it to its terminal, always, however short. A text is cut at 12 cells, the others at 8; a number is whole in
  standard view and on a named constant, where nothing crowds it. With "Color wires by type" off and with
  `--one-ink` ([cli.md](cli.md), 7.2), the shapes stay and the color is the neutral ink, but for an error (a
  category, a `none` on an error input), which keeps `wire.error`, as its wire does.
- **What has none.** An input left to its default keeps its dot (2.5). A struct is a construction, whose fields have
  their constants.
- **Editing in its box.** A text, a number or a duration is edited in its box itself, written on a terminal, named, or
  the default of an input of the function, and so is the template of a `string.format`, a text (#793): the cursor and
  the selection are in the box, in its font, at the zoom of the canvas, all of its text selected at first. A text shows
  what is between its quotes, escapes kept, and the field writes the quotes back, a `"` that no `\` escapes then
  escaped; a number keeps its unit (`500 ms`). A path of Windows pasted in a text is that path (#1353): one pair of
  quotes around it goes and each `\` is written `\\`, unless all are doubled already. It is one when all that is
  pasted, spaces at its ends aside, is on one line, starts with a letter, `:` and one `\`, or with `\\`, a server, one
  `\` and a share, and holds no character that a name of a file cannot; `\\?\` may stand before the letter. Any other
  paste, and what is typed, stays as it is: `\n` is a line break; in a template, `{run}` in a path is still a field.
  One undo in the field takes the path back. While it is edited, the box shows its whole text and grows to the left,
  its right edge and its wire staying; once written, it is drawn by the rules above, cut again if it is too long.
  Enter, or a click elsewhere, writes; Escape writes nothing. In a box of several lines (below, "Size"), each `\n` is a
  line: Enter makes one, Ctrl+Enter writes. While it is edited, only a line break makes a line, each where the box
  draws it; once written, a line too long for the box goes on under itself, and the lines under it move down (#794). A
  refusal leaves the box in edition, its text kept, its outline in `mark.invalid` and the message under it. Emptied, a
  text writes the empty text `""`, anything else clears its constant; on a text that holds nothing yet, Enter with
  nothing typed writes `""` too, a click elsewhere nothing (#741). A hole is edited in its box; at a dot, a box appears
  where the constant will stand, left of the terminal. Where the text of the box would be under 10 points on the
  screen, below 100 % for its size of 10, the field opens over the box instead, with the same rules; an array keeps
  that field. A text stays a text: what is typed is its content, quotes included, and the Text view makes it another
  value (#778); emptied, a text default stays `""`, and "Make required", in the menu of its input, makes the input
  required (2.4, #792).
- **Moving.** A drag moves it, on the grid of 8. A constant written on a terminal becomes a named constant (spec 5.1)
  where it is dropped, named after the input it feeds (`duration`), or `constant` when that name says nothing, a name
  of one letter (`a` and `b` of `core`) or a value of a variadic parameter, numbered
  when taken (N-14); in a frame that sees its input, its own
  or one around it, and in no other. A named constant goes into another frame as a node does (2.4). Brought within 8 of
  the place it would have on its terminal, a named constant that the text names once, on that input, with no size and a name that nobody chose
  (below, "Its name") goes there while it is dragged, and the drop writes it on the terminal again: the text comes back
  as it was. When anything else names it, the drag only moves it: a second input, a line that gives it a second name, even
  one that nothing reads, an `after:`, by its name or its label, an array written in a call, or an open wire that starts from it. Dragged there, a constant with a name chosen, as `limit`, stays a named constant. The context menu does both without a drag (2.6): "Detach the constant", and "Attach to its input", which
  also takes a constant with a name chosen or a size. The comments of the constant go with its value, above the line that
  reads it; an input has no label, so that of the constant goes, and the status bar says so: "label `settling` removed".
- **Its name.** A name that nobody chose is not drawn beside it: that of an input it feeds, or `constant`, numbered or
  not, as this gesture gives it. It shows on hover, and on its wire as any name does ([4](visual-notation.md)). Any other name is drawn, as
  `limit` on an input `b`. The rule reads the text alone, so a file opened again draws the same. Setting: "show constant
  names", which draws all of them, off by default. Pasted where its name is taken, such a constant takes the next free
  name of the same base, `duration` then `duration2`, `constant9` then `constant10`. It is not drawn either, even before
  a wire leaves it, while a constant of that base feeds an input of that name in the function, or for `constant`; pasted
  alone elsewhere, its name shows until it feeds that input. A name that someone chose takes a suffix as any name does,
  and is drawn (2.6, "Paste", #741).
- **A wire to a second input** starts from the dot that the pointer makes appear on the right of the box, and makes a
  named constant (2.6).
- **Size.** A text or an array has a corner, shown on hover, when its terminal has the focus and, named, when it is
  selected, that a drag moves by steps of 8. A press on any of its strokes takes it, three of them, two in a box of one
  line, where the third would cover its last character. Its left edge, 4 wide, changes its width alone: the right edge
  stays, and with it the wire that leaves it; an array has it once enlarged. The pointer is a diagonal
  arrow on the corner, a horizontal one on the edge, which is lit. So enlarged, it
  reads whole, a line break drawn `↵`; when a text does not hold, its last line keeps what fits and ends with `…` in
  the muted ink (taking the place of a trailing `↵`, or `…` alone when only one cell fits). An array shows one element
  per line, with a scroll bar in the editor for what does not hold and a last line `…` in an export; 256 lines at most,
  however high the box, the last one `…` for an array (or ending with `…` for a text). That scroll bar, on
  the right inside the box, 3 wide, from 2 below its top to 12 above its bottom, clear of the corner, which a press
  takes first (to 2 above it in a box less than 48 high, the strokes over it), shows whenever
  elements do not hold, except in a box that already shows its 256 lines. It takes the place of the `…` and uses the ink
  of the bars of the canvas (2.6). The wheel over the box moves its lines as long as they can move, then
  pans the canvas, and with Shift or Ctrl still pans or zooms; a drag of its thumb or a click on its track moves them, as on
  the canvas: no command, no step of undo. Where they are is the window's, never in `layout`: a file opened again shows
  its first line on top. A double-click on an element half out of the box brings it in whole, and the `+` brings in the
  last line, then the new element once written. A double-click on the column of the places, on the left of the box, opens the
  field of the whole array, its elements past the 256th too, whether its lines scroll or not. One written on a terminal becomes a named constant in the same step. Its size
  is on its line of `layout`, `node command at (40, 32) size (200, 88)` (spec 11). In an array so shown, a double-click on an
  element opens a field on it alone (`input.set_constant` on its place, `k.1`), and a click on the `+` under the box, shown
  on hover and when it is selected, opens the field of a new element (`input.add_value` then `input.set_constant`, one
  step), the list of its values for an enumeration or a boolean, never typed; an empty field writes nothing, but for
  a text on Enter, `""`, so that the array keeps no hole and stays a constant. In a field of several lines, Enter makes a line, and Ctrl+Enter or a click
  elsewhere writes.
- **Delete** removes the constant whose terminal has the focus, which a click on its box gives it, or the named constant
  selected, its node. Escape closes the field.
- **What stays in its place.** The template of a `string.format` (spec 5.4), an error category (`category: io.timeout`)
  and a unit are text of the call, which no wire could bring: they are neither moved nor enlarged, and the refusal says
  so. An error category has no terminal: its box, whole, in the color of an error, stands left of the block on the first
  place of its left side that no terminal takes, its line to the edge, and in standard view after the name of the block.
  When arguments that `check` refuses take every place of that side, the block grows by one place for it (#883).
  A double-click on a template edits it in its box, on one line, as it is never enlarged ("Editing in its box"; #793).
  The default of an input of the function belongs to its signature: a double-click acts on it, and a drag moves its
  terminal, as in 2.6.
- **The unit of `core.with_unit` and `core.unitless`** (#378) is given where the glyph shows it: a double-click on
  the glyph opens a field with the list of the units (`V`, `mV`, `Ω`…), searched as "Type…" searches them (2.6), and
  the field is open when the node is inserted. Enter writes it (`node.set_unit`); Escape writes nothing, and a node just
  inserted stays without, a hole in its glyph. A `core.unitless` inserted from a wire whose type has a unit comes with
  that unit, which the wire writes (2.6), and the field does not open; the double-click and "Unit…" still change it
  (#833).

**A wire by clicks.** The drag of 2.6 stays; a click on a terminal already selected starts a wire too, from an output or
back from an input, and the inputs that would take it are lit as for a drag (2.5). The first click selects the terminal,
so that no wire starts unasked; the setting "click on a terminal" on `wire` starts it at the first (2.6, #741).

- **The view.** When it moves under a still pointer, by the wheel, a scroll bar, a zoom or an edge (2.6), the end of the wire
  stays under the pointer and the bends keep their places on the diagram. A wire that the keys lead (W, Tab) stays where they
  put it until the pointer itself moves.
- **Bends.** Each click on the empty canvas puts one on the grid of 8; Backspace takes the last one away. They are the
  `via` points of the wire, each in the entry of the frame where it was clicked (spec 11). A click on a node or a wire
  adds none, and the status bar says why. A bend is left out, and the status bar says how many, in a frame that the
  finished wire does not cross, past a loop that it leaves, in that loop too when it gave the output reached, and where
  the file cannot name the wire yet: a value of a variadic parameter, a part that an edge adds, a value that the
  structure also reads by a second name, the selector of a node that gives an output, a notifier or a duration that an
  `events` waits on and an arm reads; or a wire that would bear the name of another one: a `yield` of a value that
  another arm yields too or that is the selector, a `last` or a `collect` of a value that the loop gives already, a
  `next` of the value that its carry starts from.
- **The side.** From the `↻` of a carry, the side of the frame where the pointer is chooses between the value inside and
  the terminal outside, until the first bend (2.6, "Drag", an output); a wire that takes the value of a carry out of its
  loop from there has a bend inside first. While it starts inside, Delete gives it up and leaves the first value.
- **The end.** A click on a terminal ends the wire, and does what a drop there does: it replaces a wire (2.4), takes the
  value out of a loop, adds an output to an arm, reads Alt as a drop does. Over an input that refuses it, the click
  writes nothing, the reason shows (2.5) and the wire goes on. Nothing is written before the end. Escape gives the wire
  up and leaves the terminal selected; Delete gives it up and empties the terminal at once, as it
  does with the terminal only selected.
- **The list.** Space or a right-click, a wire started, opens the list of nodes, filtered; the node chosen is wired, the
  bends kept.
- **A double-click on an input** that holds nothing opens its field, or the list of its values, as in 2.6, and leaves no
  wire under way. On an output, or on an input that a wire feeds, it is the two clicks: the wire starts, whether or not
  the terminal was selected before.
- **A branch.** Alt and a click on a wire start one, as Alt and a drag do.
- **The first `after:` of a node** (#349). The order terminal of a node shows when the pointer is near the place where
  it stands (within 6 units in the body of the node, so that it does not show from the middle of a small one, and within
  9 points of the screen, 7.5 units at the least, around it), and on every node that can take it while a wire is drawn, in `ink.muted`, where an `after:` has it ([3.1](visual-notation.md), [3.2](visual-notation.md)). A wire ended
  there writes `after:` (`wire.connect` to `node.after`), whatever the type of its value.

**An open wire.** A double-click on the empty canvas, a wire started from an output, leaves the wire there, its bends
kept; the first click of the two adds none. "Leave the wire open", at the bottom of the list that a wire opens, does the
same.

- **It is written** in `layout`, since it changes nothing that the program computes:
  `wire value -> ? via (110, 56) (110, 96) at (220, 96)` (spec 11). It is an error, `LC5025`: the program does not run
  until it is wired or removed, as with a hole.
- **Drawn** in `mark.invalid`, dashed, with a hollow end, in every drawing, as the other states of the file (2.5). Its
  tooltip says "`value` goes nowhere yet". One whose first point lies on a wire of its value is a branch of it (2.4):
  drawn from that point, its junction, with a junction point in `mark.invalid`, and turning there as from the end of
  the wire that comes there, as its preview did; taken up again, it is a branch again (#853).
- **A click on its end** selects it, and a click there once it is selected takes it up again, its bends kept, its drawing
  hidden meanwhile; wired, the entry becomes that of the wire, in one step. Escape leaves it as it was. A drag of its end
  moves it, or wires it on a terminal that takes it. A click on its line selects it, and Delete removes it. The setting
  "click on a terminal" on `wire` takes it up at the first click on its end, on `select` at none. A drag on a segment of its line moves that segment as for another wire (2.4), its end staying:
  `wire.route` of `value -> ?` with `at`.
- **It stays in its frame.** Left outside the frame of its value, it is refused for now: a loop would have to choose
  between a `last` and a `collect` without knowing what reads it.
- **From an input**, the double-click opens the list of what gives that value: the input is a hole already, which the
  drawing shows.

**A structure that gives nothing.** A `match`, a `handle` or an `events` whose arms yield nothing shows nothing on its
right edge: no `_`, which read as an output to fill. While a wire from a value of an arm is drawn, the inner right edge
of that arm lights in `select.stroke`, with `New output`; the drop, or the click, adds the output
(`structure.add_yield`), that arm yielding the value and the others a hole, as 2.6 says. A `loop` or a `for` lights its
edge in the same way, with the sign of what it would make (`≡`, `⇥`, `↻`). Over that edge, the square to come shows (2.5).

**A field of a struct** (#276). A wire of a struct ended on an input that does not take it offers its fields that fit:

- one fits: it is taken at once; several: a short list, `.voltage  f64[V]`; none: the refusal of 2.5. "Show all", at the
  bottom of the list, shows the others, greyed, with the reason. The fields of a struct in a struct are listed in full
  (`.source.limit`), three levels down at most, and a path longer than 200 bytes is left out. With "accept
  it" on (2.5), the fields that fit come first: the struct is written with its mismatch only when none fits;
- a field goes to an input of a node or of a structure; `collect`, `last`, `until`, `yield`, `next`, an
  `after:`, an output of the function and a new output of a structure or of an arm take the value itself, and offer no
  field. The text may still write a path there (spec 5.1): its pill, which an `after:` does not show, opens no list, and a
  click on it selects the wire under it;
- it writes the path as the argument (`core.lt(volts, step.high)`), in one `wire.connect` from `step.high`. A click on
  the pill `.high` ([3.3](visual-notation.md)) opens the list again and changes the field, the route kept. When a line reads
  the field (`m = step.high`), the path takes the place of `m` where it was read, without its route, and the line stays; a
  click on the pill before the edge of a structure that `m` enters writes nothing, and says that a line outside reads the field;
  a click where the name of the value is given to another value (R-3) writes nothing either, and says why;
- where several wires reach one input, each field read has its own pill ([3.3](visual-notation.md)), with the list of the
  fields of its own value. The field picked on the pill of a bound of a range replaces that bound, `y.i` or `y.i.1`
  ([commands.md](commands.md) 9.2), and the other one stays as it is written. An element of an array written in a call or in
  a clause (`same([s.low, s.high])`) has no name for a command: a click on its pill writes nothing, and says so;
- past the pill, the wire takes the family and the color of the field, for a short stub up to its terminal; of several pills,
  past the one nearest the terminal. An image has the stub too;
- "Take a field ▸", in the context menu of a wire of a struct, of an output of a node that gives one and of an input of
  the function that is one, lists its fields as the list does; the field chosen starts a wire by clicks from it (above),
  judged by the type of the field, which a click on an input ends (2.6). On the right edge of the loop that holds the value,
  a click takes out that field, `collect v.low`; on that of an arm, which yields no field, it adds no output.

**The arms of an `events`.** The `+` after its tabs, and "Add arm…", open a list: the controls, the element parameters
and the notifiers that have no arm yet, then `timeout 1 s` when there is none, then "Type it…", which opens the field of
2.6. A control or a notifier comes with its value, `gain(x)`, its name numbered when taken; a `button` comes without,
`stop`, but a `held` one, whose value tells its press from its release (spec 6.5). The arm chosen is the one shown. "With its value", checked or not in the context menu of the tab, changes it (`structure.set_patterns`). "Add
arm…" of a `match` and of a `handle` opens the field of 2.6, not this list. The lines of this list, its search and
its keys are in 2.6, "An arm of an `events`".
