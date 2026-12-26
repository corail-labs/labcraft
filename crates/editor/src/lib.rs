//! L7: the canvas that a Craft app embeds to show the drawings of `diagram` (`docs/architecture.md`, 11.4 and 12.6;
//! D-27). It depends on `diagram` and egui only: no engine, no file, no window.
//!
//! It paints, and decides nothing of the notation: every position, text and colour comes from the [`Drawing`]. What a
//! gesture asks for comes back in [`CanvasResponse`], as an [`Intent`] or a choice of the view, and the host makes it a
//! command (`view.select`, `view.set_state`). The selection is the host's ([`Shown::selection`]): the canvas finds it
//! on the drawing and paints it.
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable,
    clippy::indexing_slicing,
    clippy::string_slice
)]
#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::sync::Arc;

use egui::{Color32, PointerButton, Pos2, Rect, Response, Sense, Ui, Vec2};
use labcraft_diagram::style;
use labcraft_diagram::{Choice, Drawing, Leaving, Overlay, Reframing, Series, Shape, StructureKind, TabKind, Trace};

mod arrays;
mod blockdrag;
mod blockview;
mod clip;
mod edge;
mod fields;
mod fonts;
mod frames;
mod framing;
mod ghost;
mod hints;
pub mod insertion;
mod lifting;
pub(crate) mod moving;
mod naming;
mod open;
pub(crate) mod paint;
mod parts;
pub mod paths;
mod pins;
mod quick;
pub(crate) mod rerouting;
mod scroll;
pub(crate) mod select;
pub(crate) mod series;
mod signature;
mod sizing;
pub mod sources;
pub mod touched;
mod values;
pub(crate) mod view;
mod wire_menu;
pub(crate) mod wiring;

pub use blockview::{BlockIntent, BlockView, MAX_ENLARGED, enlarged_zoom, swatch};
pub use fields::{FieldKind, quoted, values_of};
pub use fonts::{FAMILY, HACK, family, has_family, install_fonts};
pub use frames::{InFrame, Seen};
pub use framing::{NewStructure, paint_structure_mark};
pub use ghost::{call_size, paint_call, primitive_size};
pub use hints::{ALT, CTRL};
pub use open::{Leave, OpenEnd};
pub use parts::PartAsked;
pub use quick::{Bends, Dragged, FrameBends, Quick, Source};
pub use select::{Selection, Step};
pub use signature::{default_is_cut, frame_default, frame_height, frame_terminal, fresh, own_name};
pub use touched::{HIGHLIGHT_SECONDS, Touched, touched};
pub use view::{GLIDE_SECONDS, MAX_ZOOM, MIN_ZOOM};

use moving::Moving;
use paint::{Over, Painted, Painter};
use rerouting::Rerouting;
use select::{Found, Hit, Index};
use sizing::{Grip, Resizing};
use view::{Glide, Grid, Viewport};
use wiring::{Retract, Rules, Wiring};

/// The colours of the theme tokens (notation 8): those of the style in force in `diagram`, light or dark.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Theme {
    #[default]
    Light,
    Dark,
}

impl Theme {
    /// The colour of a token; an unknown token is magenta, which a test of every drawing keeps from happening.
    pub fn color(self, token: &str) -> Color32 {
        let Some(rgb) = style::color(token, self == Theme::Dark) else { return Color32::from_rgb(255, 0, 255) };
        let [_, red, green, blue] = rgb.to_be_bytes();
        Color32::from_rgb(red, green, blue)
    }

    /// The colour of a token, or of a colour that a file writes (spec 11.2) in this theme.
    pub fn colour(self, colour: labcraft_diagram::Colour) -> Color32 {
        let Some(rgb) = colour.value(self == Theme::Dark) else { return Color32::from_rgb(255, 0, 255) };
        let [_, red, green, blue] = rgb.to_be_bytes();
        Color32::from_rgb(red, green, blue)
    }
}

/// What the host shows of a drawing without drawing it again (architecture 11.4, 12.6): the arm shown of each structure
/// in tabs, by the key of the structure, the first when it is not said or when the structure has fewer arms now; the
/// selection of the window; and how a drag on the empty canvas acts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    pub arms: HashMap<String, usize>,
    /// The selection of the window (`view.select`), as the host holds it.
    pub selection: Selection,
    /// The setting "drag on the empty canvas pans" (notation 2.6): a drag on the empty canvas pans, and Shift with it
    /// selects. Off by default: a drag selects with a rectangle.
    pub drag_pans: bool,
    /// The setting "mark the fixed nodes" (notation 2.4): a pin on each node that `layout` fixes. On in the IDE by
    /// default; the host says it.
    pub mark_fixed: bool,
    /// The setting "replace only with Alt" (notation 2.4): a wire dropped on an input that holds something replaces it
    /// only with Alt down. Off by default.
    pub replace_with_alt: bool,
    /// The setting "accept it" (notation 2.4): a wire of the wrong type is written, and `check` gives `LC3001`. Off by
    /// default.
    pub accept_mismatch: bool,
    /// The setting "drag on a wire" on `branch` (notation 2.6): a plain drag on a wire starts a branch, and the modifier
    /// with it moves its segment. Off by default: a plain drag moves the segment.
    pub branch_on_drag: bool,
    /// The modifier of a drag on a wire and on a terminal of a block (notation 2.6): Shift+Alt instead of Alt, for a
    /// desktop that keeps Alt and a drag to move windows. Off by default.
    pub route_with_shift_alt: bool,
    /// The setting "inserting into a wire" (notation 2.6): a function of the panel `Palette` dropped on a wire that it
    /// can take goes into it. On in the IDE by default; the host says it.
    pub into_wire: bool,
    /// The setting "drag between frames" on `stay` (notation 2.4): a plain drag of nodes released over another frame
    /// keeps them in their frame, and Shift with it moves them into it. Off by default: a plain drag moves them.
    pub stay_between_frames: bool,
    /// The setting "scroll bars" on `always` (notation 2.6): the scroll bars of the canvas show whenever the drawing
    /// goes past the view. Off by default (`auto`): they show while the pointer is over the canvas or the view moves.
    pub scroll_bars_always: bool,
    /// The setting "hints in the status bar" (notation 2.6, ide.md 2): the canvas works out what the gestures would do
    /// on what the pointer is over, and the cursor of a modifier held. On in the IDE by default; the host says it.
    pub gesture_hints: bool,
    /// The setting "right-click on the empty canvas" on `menu` (notation 2.7): a menu first, with "Add a node…" and
    /// "Paste". Off by default (`list`): the list of quick insertion.
    pub right_click_menu: bool,
    /// The setting "click on a terminal" (notation 2.7).
    pub click_terminal: ClickTerminal,
}

/// What a click on a terminal, a hole, a notch or the end of an open wire does: the setting "click on a terminal"
/// (notation 2.6; decision of the owner, 2026-12-20, #741).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ClickTerminal {
    /// The first click selects it, a click on it once selected starts a wire.
    #[default]
    SelectThenWire,
    /// A click selects it and starts a wire.
    Wire,
    /// A click only selects it.
    Select,
}

impl ClickTerminal {
    /// Whether a click there starts a wire, `selected` or not before it.
    fn wires(self, selected: bool) -> bool {
        match self {
            ClickTerminal::SelectThenWire => selected,
            ClickTerminal::Wire => true,
            ClickTerminal::Select => false,
        }
    }
}

impl Shown {
    pub fn arm_of(&self, structure: &str) -> usize {
        self.arms.get(structure).copied().unwrap_or(0)
    }
}

/// What the list of types of a carry says of "No type" (notation 2.6, #829): the carry loses its written type only when
/// that changes nothing (decision of the owner, 2026-12-22).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoType {
    /// Not in the list: the carry writes no type, or its initial value gives it none (a hole, `[]`).
    Absent,
    /// First in the list.
    Offered,
    /// First in the list, greyed, with the reason as its tooltip: the initial value has another type.
    Refused(String),
}

/// What a gesture asks for (architecture 12.6): the host makes it a command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Intent {
    /// `view.select`: this selection, the whole of it.
    Select(Selection),
    /// `node.move`: these nodes of one frame, as a command names them, by `[dx, dy]` in units (notation 2.4). The canvas
    /// shows them there until the next drawing, or until the host calls [`Canvas::cancel_move`].
    Move { nodes: Vec<String>, by: (i64, i64) },
    /// `node.reframe`: these nodes of one frame, as a command names them, into the frame `within`, the first at `at` in
    /// units of that frame (notation 2.4, "Moving nodes into another frame"). `through`: for each value that leaves a
    /// loop, by its name, how each loop it leaves takes it out, from the inside out (commands.md 6.7). The canvas shows
    /// them there until the next drawing, or until the host calls [`Canvas::cancel_move`].
    Reframe { nodes: Vec<String>, within: InFrame, at: (i64, i64), through: Vec<(String, Vec<&'static str>)> },
    /// `layout.arrange` on these nodes: "Remove the fixed position" (notation 2.4).
    Arrange(Selection),
    /// `wire.connect` from an output to an input, as a command names them (commands.md 9.2): a wire dropped, or wired
    /// with Enter (notation 2.6). `replace` when the input holds something that it replaces (notation 2.4).
    /// `routes`: `wire.route` after it in one `commands.batch`, each wire as `wire.route` names it and its points in units of
    /// its frame: a branch drawn from a wire, its junction first (notation 2.4), and the bends of a wire by clicks, one per
    /// frame that has some (notation 2.7). `branch`: a branch, whose step is "Branch Wire".
    /// `arm`: the arm of a `yield`, by its patterns (commands.md 9.2).
    /// `through`: how each loop that the wire leaves takes the value out (`carry`, `collect`), from the inside out, as
    /// `wire.connect` takes it; empty when it leaves none.
    Wire {
        from: String,
        to: String,
        arm: Option<String>,
        replace: bool,
        accept_mismatch: bool,
        routes: Vec<(String, Vec<(i64, i64)>)>,
        branch: bool,
        through: Vec<&'static str>,
        /// The open wire it was taken up from (notation 2.7, "An open wire"): `wire.disconnect` of `value -> ?` first, in
        /// the same step.
        open: Option<OpenEnd>,
    },
    /// A wire left open (notation 2.7): `wire.leave`; one moved, `wire.disconnect` of its old end first, in one step.
    Leave(Leave),
    /// Delete on an open wire (notation 2.7): `wire.disconnect` of `value -> ?` at its end.
    RemoveOpen(OpenEnd),
    /// "Remove this branch" in the menu of a wire (notation 2.6): `wire.disconnect` of that wire, with its arm.
    Disconnect(labcraft_types::WireName),
    /// A segment of an open wire moved by hand (notation 2.7): `wire.route` of `value -> ?` at its end, with these points
    /// in units of the frame of its value; its end stays.
    RouteOpen { open: OpenEnd, via: Vec<(i64, i64)> },
    /// `wire.route` for each of these wires, in one `commands.batch`: a segment moved by hand (notation 2.4).
    Route(Vec<(String, Vec<(i64, i64)>)>),
    /// `frame.resize`: the frame of the structure named, or of the function with none, to `[w, h]` in units from its
    /// origin, by its right edge, its bottom edge or its corner (notation 2.6, spec 11); with no size, "Remove the fixed
    /// size": its entry goes, and its size is automatic again (notation 2.4).
    Resize { structure: Option<String>, size: Option<(i64, i64)> },
    /// Ctrl and a drag took the end of a wire to another terminal (notation 2.6): these `wire.disconnect`, then these
    /// `wire.connect` (`from`, `to`, `replace`, `accept_mismatch`), in one `commands.batch`; each with the arm of a
    /// `yield` that it reaches.
    Rewire { disconnect: Vec<(String, Option<String>)>, connect: Vec<(String, String, bool, bool, Option<String>)> },
    /// Quick insertion (notation 2.6): a wire dropped on the empty canvas; the host opens the list where it says, and
    /// Space opens it too ([`Canvas::quick_insert`]).
    QuickInsert(Box<Quick>),
    /// A function of the panel `Palette` dropped on the canvas (notation 2.5): `node.add` with `at`, in units of the frame
    /// of the function, or `into` the wire it was dropped on.
    /// `within`: the frame under the drop, an arm or a loop body (commands.md 6.7).
    Drop { call: String, at: (i64, i64), within: InFrame, into: Option<String> },
    /// A structure drawn from corner to corner, or dropped from `Palette` (notation 2.7): `structure.surround` of `nodes`, or
    /// an empty one in the frame `within` when it touches none, at `at` and of `size`, in units of that frame. The canvas
    /// shows its frame until the next drawing, or until the host calls [`Canvas::cancel_move`].
    Structure { new: NewStructure, nodes: Vec<String>, within: InFrame, at: (i64, i64), size: (i64, i64) },
    /// "Paste" of the menu of the empty canvas (notation 2.7): `fragment.paste` at this point of the screen.
    Paste(Pos2),
    /// What the status bar says, and a screen reader announces (notation 2.6): why a drop wrote nothing.
    Say(String),
    /// The values of a variadic call or an array (notation 2.6), in one `commands.batch` labelled `label`: `add` holes
    /// after its last value (`input.add_value` with `to`, `e3.errs` or `k`), then each of `remove` removed, in that
    /// order (`input.remove_value`, `e3.errs.2`), the last first.
    Values { to: String, add: usize, remove: Vec<String>, label: String },
    /// "Surround with ▸" of the context menu of a node (notation 2.6): the host surrounds `nodes` (the node right-clicked,
    /// or the selection that holds it) with a structure of this kind (`match`, `handle`, `for`, `loop`), and first asks for
    /// its value where it needs one.
    Surround { kind: &'static str, nodes: Vec<String> },
    /// "Make a function…" of the context menu of a node (notation 2.6): the host opens the field of its name on `nodes`
    /// (the node right-clicked, or the selection that holds it), [`Canvas::edit_extract`].
    Extract { nodes: Vec<String> },
    /// A field in place written (notation 2.6): the host sends its command, and calls [`Canvas::close_field`] when it is
    /// done or [`Canvas::field_refused`] with the message of a refusal.
    Field { kind: FieldKind, text: String },
    /// A constant written without a field (notation 2.7): a boolean changed by a double-click, a value picked in the list
    /// of its values, a default taken away by "Make required" (notation 2.4). The host sends what [`Intent::Field`] sends
    /// for `kind`, and says a refusal.
    Write { kind: FieldKind, text: String },
    /// A double-click on a constant whose box has an arrow, or on an input that takes such a constant, "Constant…" and
    /// Enter on it (notation 2.7): the host opens, at `at` of the screen or else at the pointer, the list of the
    /// values of the type `ty`, as the drawing writes it (`Mode`, `error`, `fn(f64) -> f64`), or of the error categories
    /// when `category`; `current` is what it holds. What is picked is written as [`Intent::Write`] writes it.
    PickConstant { kind: FieldKind, ty: String, category: bool, current: String, at: Option<Pos2> },
    /// "Add arm…" of an `events`, or the `+` after its tabs (notation 2.7): the host opens under `beside`, or over it, the list
    /// of what its new arm can wait on, and sends `structure.add_arm` with the one chosen; "Type it…" is [`Canvas::type_arm`].
    ListArms { structure: String, offers: Vec<sources::Offer>, beside: Rect },
    /// A wire of a struct ended on an input where several of its fields fit, or a click on the pill of a field (notation
    /// 2.7, "A field of a struct"): the host opens, at the pointer, the list of the `offers` that fit, "Show all" at its
    /// bottom showing the others greyed with why, `current` chosen (the field that the pill shows; empty otherwise), and
    /// sends `wire`, an [`Intent::Wire`] from the value, from the field chosen ([`paths::with_field`]).
    ListFields { offers: Vec<labcraft_diagram::FieldFit>, wire: Box<Intent>, current: String },
    /// `structure.set_patterns` of the arm `arm`, by its patterns: "With its value" of the menu of an arm of an `events`
    /// (notation 2.7).
    SetPatterns { structure: String, arm: String, patterns: String },
    /// `structure.remove_part` (notation 2.6): an arm by its patterns, `carry x`, `in x` or `collect y`.
    RemovePart { structure: String, part: String },
    /// "Make it a carry" on the notch of `value` on a loop (notation 2.6): `structure.add_carry` with the name of the value,
    /// which starts from it.
    MakeCarry { structure: String, value: String },
    /// "Make it a notch" on the terminal of the carry `carry` on the left edge of a loop (notation 2.6, #808):
    /// `structure.inline_carry`, what read the carry reads its initial value.
    InlineCarry { structure: String, carry: String },
    /// "Type…" on the terminal of the carry `carry` of a loop, on either edge (notation 2.6, #829): the host opens the list
    /// of types, "No type" first as `no_type` says, on `now`, the type the carry has, chosen, and writes the one chosen
    /// with `structure.set_carry_type`.
    PickCarryType { structure: String, carry: String, no_type: NoType, now: Option<String> },
    /// `structure.set_passage` (notation 2.6): a part `carry x`, `collect y` or `last y` of a loop becomes a `to`, `carry`,
    /// `collect` or `last`, from the context menu of its terminal.
    SetPassage { structure: String, part: String, to: &'static str },
    /// `structure.set_option`: `continue_on_error` of a `loop`, `parallel` of a `for`.
    SetOption { structure: String, option: &'static str, on: bool },
    /// "Add clause…" of a `for`: the host opens the list of the values it can go over (notation 2.6); with `over`, a
    /// wire of an array dropped on its left edge, `structure.add_clause` at once.
    AddClause { structure: String, over: Option<String> },
    /// `structure.add_collect`, or `structure.add_last` with `last`: a wire from inside a loop dropped on its inner right
    /// edge, Alt held for a `last` (notation 2.6).
    AddCollect { structure: String, value: String, last: bool },
    /// `structure.add_yield`: a wire from a value of an arm of a `match` or a `handle` dropped on the inner right edge of
    /// that arm, which yields it (notation 2.6, #380). `arm`: its patterns as the text writes them.
    AddYield { structure: String, arm: String, value: String },
    /// `structure.add_until` of a `for` (notation 2.6, commands.md 9.10): "Add until" of its menu, with a hole; a wire of a
    /// `bool` dropped in the corner of its inner right edge, with `value`.
    AddUntil { structure: String, value: Option<String> },
    /// "Type…" of the menu of a call to a generic function (notation 2.6): the host opens the list of types once for each
    /// of its type `variables`, in order, then writes them with `node.set_types` of `node` (decision of the owner,
    /// 2026-12-09).
    PickTypes { node: String, variables: Vec<String> },
    /// A double-click on the glyph of a `core.with_unit` or a `core.unitless` (notation 2.7), or "Unit…" of its menu: the
    /// host opens the list of the units, searched as "Type…" searches them, and writes the one chosen with `node.set_unit`
    /// of `node`.
    PickUnit { node: String },
    /// `node.set_types` of `node`: "Remove the types" of the menu of a call that writes some, with none.
    SetTypes { node: String, types: Vec<String> },
    /// "Make an input of the function", "Make an output of the function" (notation 2.4): `signature.add` of `terminal`
    /// (`input gain`) of type `ty`, then `wire.connect` from `from` to `to`, of the arm `arm` of a `yield`, in one
    /// `commands.batch`. For an input of a structure that held a constant (notation 2.6, #831), `default` is that constant,
    /// written as the default of the new input, and the wire replaces it.
    MakeTerminal { terminal: String, ty: String, from: String, to: String, arm: Option<String>, default: Option<String> },
    /// A constant written on a terminal made a named constant (notation 2.7): `constant.add` of `value` named `name`, at
    /// `at` in units of the frame `within`, or where the automatic placement puts it ("Detach the constant" of the context
    /// menu, 2.6), then `wire.connect` from it to the input `first` that held it, which it replaces; for a wire from its
    /// dot dropped on a second input, one to `second` too, with `replace` and `accept_mismatch`; for its corner dragged,
    /// `node.resize` to `size`, in units. Each input by its name and the arm of a `yield` it is; in one `commands.batch`,
    /// one step.
    NamedConstant {
        value: String,
        name: String,
        at: Option<(i64, i64)>,
        within: InFrame,
        first: (String, Option<String>),
        second: Option<(String, Option<String>)>,
        size: Option<(i64, i64)>,
        replace: bool,
        accept_mismatch: bool,
    },
    /// A named constant brought back onto its terminal (notation 2.7, "Moving"), or "Attach to its input" of the context menu
    /// (2.6): `input.set_constant` of `value` on `to`, of the arm `arm` for a `yield`, which replaces its wire, then
    /// `node.delete` of `constant`; in one `commands.batch`.
    PutBack { constant: String, to: String, arm: Option<String>, value: String },
    /// The corner of a named constant that is a text or an array dragged (notation 2.7, "Size"): `node.resize` of
    /// `constant` to `size`, in units; by its left edge, after a `node.place` of it `at`, in one `commands.batch`.
    ResizeConstant { constant: String, size: (i64, i64), at: Option<(i64, i64)> },
    /// "Remove the constant" of the context menu of an input (notation 2.6): `input.clear_constant` of `to`, of the arm
    /// `arm` for a `yield`.
    ClearConstant { to: String, arm: Option<String> },
    /// `input.set_element` of `to` (spec 10.1, #525): the element chosen in the list of an input that names one, or none for
    /// "Remove the element" and Delete, which leave the hole `?`.
    SetElement { to: String, element: Option<String> },
    /// `signature.remove`: "Remove" of the menu of a terminal of the frame of the function.
    RemoveTerminal { terminal: String },
    /// `terminal.move`: a terminal of the frame of the function (`input x`) to the height `y`, in units from the origin of
    /// the frame (spec 11), by a drag along its edge or a run of Ctrl and an arrow (notation 2.4). The canvas shows it there
    /// until the next drawing, or until the host calls [`Canvas::cancel_move`].
    MoveTerminal { terminal: String, y: i64 },
    /// "Type…" of the menu of a terminal of the frame of the function: the host opens the list of types, and
    /// `signature.set_type` with the one chosen (decision of the owner, 2026-11-19).
    PickType { terminal: String },
    /// `block.set_terminal`: Alt and a drag moved a terminal of a block (`input x`) onto a place of a side of its block
    /// (notation 2.4), in the file of the function called.
    BlockTerminal { file: String, terminal: String, side: &'static str, place: u32 },
    /// `block.reset`: "Reset the terminals of this block" of the context menu of a node (notation 2.4).
    ResetBlock { file: String },
    /// A double click on the body of a call to a function of the project, or "Open" of the context menu of its node
    /// (notation 2.6): the host shows that function in a tab, not in preview, or in its window when it has one.
    Open { function: String },
}

/// A gesture in progress: the canvas's own state, which the host follows, for the gesture lock (architecture 12.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    /// A rectangle of selection is being drawn, or a structure from its first corner.
    Rectangle,
    /// Nodes are being moved, by a drag or by a run of presses of Ctrl and an arrow.
    Move,
    /// A wire is being drawn, by a drag or from the keyboard.
    Wire,
    /// A segment of a wire is being moved (notation 2.4).
    Route,
    /// A frame is being resized by its edge (notation 2.6).
    Resize,
}

/// What a frame of the canvas gives back to the host.
pub struct CanvasResponse {
    pub response: egui::Response,
    /// A tab clicked: the key of its structure and the rank of its arm, for `view.set_state`.
    pub tab: Option<(String, usize)>,
    /// An iteration chosen, by a selector or on the values of a wire pinned: the key of the loop and the iteration, from
    /// 0, for `view.set_state` (notation 6.1).
    pub iteration: Option<(String, u64)>,
    /// "Unfold" or "Fold" of the menu of a construction of constants: its key and whether it is unfolded, for
    /// `view.set_state` (notation 3.1).
    pub unfold: Option<(String, bool)>,
    /// The node under the pointer, by its index in [`Drawing::placed`].
    pub hovered: Option<usize>,
    /// What the gestures of this frame ask for, in their order.
    pub intents: Vec<Intent>,
    /// The gesture under way, if any.
    pub gesture: Option<Gesture>,
}

/// A drag of the primary button, from where it started.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Drag {
    /// A rectangle of selection, in units, adding to the selection or not.
    Rectangle { from: Pos2, to: Pos2, adding: bool },
    /// The setting "drag on the empty canvas pans" is on.
    Pan,
    /// From a node, a wire or a terminal: moving and wiring come with steps 2b and 3.
    Held,
}

/// The canvas: the drawing shown, its viewport, its caches, the glide.
pub struct Canvas {
    drawing: Option<Arc<Drawing>>,
    /// Changes with each drawing and each overlay, so that the caches know theirs.
    generation: u64,
    viewport: Viewport,
    grid: Grid,
    /// What the drawing names, for the selection.
    index: Index,
    glide: Option<Glide>,
    reduced_motion: bool,
    /// The scroll bars (notation 2.6).
    bars: scroll::Bars,
    /// Where the lines of each enlarged array that scrolls are (notation 2.7, "Size").
    arrays: arrays::Arrays,
    painter: Painter,
    /// The hint for what the pointer is over, for the status bar of the host (notation 2.6).
    hint: Option<String>,
    /// The hint of the last frame, to draw another when it changes.
    hinted: Option<String>,
    /// The list of the arms of a selector, open: its structure, by its index in [`Drawing::placed`], and the corner it
    /// opens from, in units, so that it follows a pan and a zoom (notation 5.2).
    list: Option<(usize, Pos2)>,
    /// The list of the elements that an input can name, open (notation 2.6, #525).
    naming: Option<naming::Naming>,
    /// The values of a run over the drawing, and whether they show (notation 6.1).
    values: Option<Values>,
    values_shown: bool,
    /// The trace of those values and the iterations chosen: the values of a wire over the iterations of its loop come
    /// from it, worked out when the wire is first hovered.
    run: Option<(Arc<Trace>, Choice)>,
    /// The series of each wire hovered or selected, by its group: none for a wire outside every loop.
    series: HashMap<usize, Option<Arc<Series>>>,
    /// The selection of the host found on the drawing, and the selection it was found for.
    found: Found,
    found_for: Option<Selection>,
    /// The selection asked for last, until the host's changes: what Shift, Ctrl or a rectangle adds to, so that a second
    /// click before the host answers keeps the first.
    asked_found: Option<Found>,
    /// The wire clicked last, by its group, and where, in units: its values stay pinned there while it is selected
    /// (notation 6.1; decisions of the owner, 2026-11-13).
    pinned: Option<(usize, Pos2)>,
    /// The drag under way.
    drag: Option<Drag>,
    /// A number being typed into the selector of a loop.
    typing: Option<Typing>,
    /// What the wheel turned over a selector and did not make a step yet, in points.
    wheel: f32,
    /// The iteration asked for last, until the values for it come: the next step goes from it, and the same is not asked
    /// twice.
    asked: Option<(String, u64)>,
    /// A move under way, or asked of the host and not drawn yet.
    moving: Option<Moving>,
    /// The fixed node that a right-click was on, for its menu (notation 2.4).
    context: Option<usize>,
    /// A wire being drawn, or asked of the host and not drawn yet.
    wiring: Option<Wiring>,
    /// The terminal that has the focus, by its index in [`Drawing::ports`]: Enter on a node goes to its terminals
    /// (notation 2.6).
    port_focus: Option<usize>,
    /// The terminal of a constant clicked, which takes the focus when the selection that the click emptied comes back
    /// from the host.
    focus_after: Option<usize>,
    /// The open wire selected by a click on its line, or on its end but with the setting "click on a terminal" on `wire`
    /// (decisions of the owner, 2026-12-17 and 2026-12-20): `view.select` names no open wire, so the canvas holds it, as a
    /// terminal in focus, and Delete removes it.
    open_focus: Option<open::Open>,
    /// The notch selected by a click (notation 2.6), by its index in [`Drawing::ports`]: no command names one, so the canvas
    /// holds it. Delete has nothing to remove there.
    notch_focus: Option<usize>,
    /// The open wire that a right-click was on, for its menu.
    open_context: Option<OpenEnd>,
    /// The settings that a drop reads, from the host ([`Shown`]).
    rules: Rules,
    /// The old wire that a new one replaces, retracting (notation 2.4): asked with the wire, started by the new drawing.
    retract: Option<Retract>,
    /// A segment of a wire being moved, or asked of the host and not drawn yet.
    rerouting: Option<rerouting::Rerouting>,
    /// Alt down since a branch started with it (notation 2.4, "Moving a wire"): its drop reads Alt only once Alt was let
    /// go and pressed again, so that the Alt that started it changes neither the passage nor the replacement.
    alt_held: bool,
    /// A frame resized by its edge (notation 2.6).
    resizing: Option<Resizing>,
    /// The bottom edge of a variadic call or an array dragged (notation 2.6).
    growing: Option<values::Growing>,
    /// A constant dragged by its box or its corner, or asked of the host and not drawn yet (notation 2.7).
    lifting: Option<lifting::Lifting>,
    /// A terminal of the frame of the function moved along its edge, or asked of the host and not drawn yet (notation 2.4).
    sliding: Option<edge::Sliding>,
    /// A terminal of a block moved by Alt and a drag (notation 2.4).
    block_drag: Option<blockdrag::BlockDrag>,
    /// The menu of the wire that a right-click was on: "Arrange this wire" (notation 2.4), "Remove this branch" (2.6).
    wire_context: Option<wire_menu::WireMenu>,
    /// The room of the last frame, on the screen: where quick insertion opens.
    rect: Rect,
    /// The field in place open (notation 2.6).
    field: Option<fields::Field>,
    /// A field closed: the canvas takes the keyboard back at its next frame.
    refocus: bool,
    /// The arm whose tab a right-click was on, by its rank, and the terminal it was on: the parts of a structure in its
    /// menu (notation 2.6).
    context_arm: Option<usize>,
    context_port: Option<usize>,
    /// The frame of the function right-clicked by its edge: its menu (notation 2.4), with "Remove the fixed size" when
    /// `layout` fixes its size.
    frame_context: bool,
    /// The terminal of the frame of the function right-clicked, by its index in [`Drawing::ports`], for its menu.
    terminal_context: Option<usize>,
    /// The empty canvas right-clicked, on the screen, when the setting opens a menu there (notation 2.7).
    empty_context: Option<Pos2>,
    /// A structure being drawn by its two corners, or asked of the host and not drawn yet (notation 2.7).
    framing: Option<framing::Framing>,
    /// Where the last right-click was, in units: where a field of its menu opens.
    context_at: Option<Pos2>,
    /// What the command palette asked of the canvas, for the next frame to give back.
    queued: Vec<Intent>,
    /// What an edit of an agent touched, highlighted for a moment (ide.md 8).
    highlight: Option<touched::Highlight>,
}

/// "Take a field ▸" (notation 2.7, "A field of a struct"), when the value has `fields`: the field chosen, from which a wire
/// by clicks starts.
fn take_a_field(ui: &mut egui::Ui, drawing: &Drawing, fields: &[labcraft_diagram::FieldOf]) -> Option<labcraft_diagram::FieldOf> {
    if fields.is_empty() {
        return None;
    }
    let mut taken = None;
    ui.menu_button("Take a field", |ui| {
        for field in fields {
            if ui.button(paths::shown(field, drawing)).clicked() {
                taken = Some(field.clone());
                ui.close();
            }
        }
    });
    taken
}

/// The readers of the branch that a click at `at` takes alone, within `reach`, both in units (notation 2.5).
fn branch_at(drawing: &Drawing, group: usize, at: Pos2, reach: f32) -> Option<std::collections::BTreeSet<usize>> {
    let hundredths = |unit: f32| (unit * 100.0).round() as i64;
    drawing.groups.get(group)?.wire.as_ref()?.branch_at((hundredths(at.x), hundredths(at.y)), hundredths(reach))
}

/// The wires of a value that the file routes (`via`), as `layout.arrange` names them in `wires`.
fn routed(drawing: &Drawing, group: usize) -> Vec<String> {
    let Some(wire) = drawing.groups.get(group).and_then(|group| group.wire.as_ref()) else { return Vec::new() };
    wire.entries.iter().zip(&wire.vias).filter(|(_, via)| **via).filter_map(|(entry, _)| entry.clone()).collect()
}

/// The number typed into the selector of a loop: the loop, its iterations, the text, the corner of the field in units.
struct Typing {
    key: String,
    count: u64,
    text: String,
    /// The iteration shown, from 1, which the empty field shows faintly.
    hint: String,
    at: Pos2,
    focused: bool,
}

/// The wheel turned this far over a selector makes one step *(proposed)*: a notch of a mouse.
const WHEEL_STEP: f32 = 40.0;
/// A wire is hit within this many units of its route *(proposed)*, or 5 points on the screen when that is more
/// (architecture 12.4).
const WIRE_REACH: f32 = 4.0;
/// How high the band of a structure is, in units (notation 5): what lights up when the pointer can take it, and where
/// its grip shows. Its tabs, under the band, are not lit.
fn band_height() -> f32 {
    style::frame_header() as f32 / 100.0
}

/// A `+` that adds something, in the editor only (notation 2.6, 2.7): outlined as a tab not shown, its mark muted.
fn paint_plus(painter: &egui::Painter, area: Rect, zoom: f32, theme: Theme) {
    painter.rect_stroke(area, 3.0 * zoom, egui::Stroke::new(1.0, theme.color("frame.divider")), egui::StrokeKind::Inside);
    let font = egui::FontId::proportional((area.height() * 0.7).max(6.0));
    painter.text(area.center(), egui::Align2::CENTER_CENTER, "+", font, theme.color("ink.muted"));
}

/// The corner of a frame or of a constant that resizes it (notation 2.6, 2.7): short diagonals inside the bottom-right
/// corner of `area`, on the screen, as many as its height holds ([`lifting::strokes`]).
fn paint_corner(painter: &egui::Painter, area: Rect, zoom: f32, color: Color32) {
    let (corner, stroke) = (area.max, egui::Stroke::new((zoom).clamp(0.75, 1.5), color));
    for reach in lifting::strokes(area.height() / zoom) {
        let reach = reach * zoom;
        let inset = lifting::INSET * zoom;
        painter.line_segment([corner + Vec2::new(-reach - inset, -inset), corner + Vec2::new(-inset, -reach - inset)], stroke);
    }
}

/// A plain drag that starts within this many units of a wire grabs it for a branch (notation 2.5), or 5 points on the
/// screen when that is more.
const BRANCH_REACH: f32 = 4.0;
/// The ghost of a function dragged from the panel `Palette` until the host has its block, in units *(proposed)*: the size
/// of a small block.
const GHOST: (f32, f32) = (96.0, 40.0);

/// The values of a run over a drawing, with the box of each of their parts, in units, to find what the viewport shows and
/// what the pointer is over.
struct Values {
    overlay: Arc<Overlay>,
    under: Vec<Rect>,
    banner: Rect,
    /// Nothing for a bubble that has no place: its value is read on hover of its wire.
    bubbles: Vec<Rect>,
    selectors: Vec<Rect>,
}

impl Values {
    fn of(overlay: Arc<Overlay>) -> Values {
        let under = overlay.under.iter().map(|layer| boxed(&layer.shapes).unwrap_or(Rect::NOTHING)).collect();
        let banner = boxed(&overlay.banner).unwrap_or(Rect::NOTHING);
        let bubbles = overlay.bubbles.iter().map(|bubble| boxed(&bubble.layer.shapes).unwrap_or(Rect::NOTHING)).collect();
        let selectors = overlay.selectors.iter().map(|selector| boxed(&selector.layer.shapes).unwrap_or(Rect::NOTHING)).collect();
        Values { overlay, under, banner, bubbles, selectors }
    }

    /// The selector shown under `unit`.
    fn selector_at(&self, unit: Pos2, visible: &dyn Fn(Option<usize>) -> bool) -> Option<&labcraft_diagram::Selector> {
        self.overlay
            .selectors
            .iter()
            .zip(&self.selectors)
            .find(|(selector, area)| visible(selector.layer.within) && area.contains(unit))
            .map(|(selector, _)| selector)
    }
}

/// The box of a shape, in units: that of `diagram`, the one box of a shape (architecture 12.4).
pub(crate) fn extent(shape: &Shape) -> Rect {
    let (left, top, right, bottom) = labcraft_diagram::extent(shape);
    Rect::from_min_max(Pos2::new(left as f32, top as f32) / 100.0, Pos2::new(right as f32, bottom as f32) / 100.0)
}

/// The box of shapes, in units; none for no shape.
fn boxed(shapes: &[Shape]) -> Option<Rect> {
    shapes.iter().map(extent).reduce(|a, b| a.union(b))
}

/// Whether two boxes share some area: boxes that only touch do not.
fn overlaps(a: &Rect, b: &Rect) -> bool {
    a.min.x < b.max.x && b.min.x < a.max.x && a.min.y < b.max.y && b.min.y < a.max.y
}

/// What a frame works with, read before the input and the painting.
struct Frame {
    rect: Rect,
    drawing: Arc<Drawing>,
    theme: Theme,
    ctx: egui::Context,
    now: f64,
    /// Whether each arm in tabs is shown, by its index in [`Drawing::arms`].
    arms: Vec<bool>,
    /// The values shown, while they show.
    values: Option<Arc<Overlay>>,
    /// Where each node stands from its place while nodes glide or move, by its index in [`Drawing::placed`].
    offsets: Option<Vec<Vec2>>,
    /// The offsets are those of a move, not of a glide: the wires of the preview show, and the selection.
    moving: bool,
    /// The setting "mark the fixed nodes" (notation 2.4).
    mark_fixed: bool,
    /// The groups that the viewport shows, in the order of drawing.
    groups: Vec<usize>,
    /// The point under the pointer, in units.
    at: Option<Pos2>,
    hovered: Option<usize>,
    wire_under: Option<usize>,
    /// The edge or the header of a frame under the pointer, and what a press there takes (notation 2.6).
    grip: Option<(sizing::Target, Grip)>,
    /// The block whose bottom edge under the pointer adds and removes values (notation 2.6).
    values_edge: Option<usize>,
    /// What the drawing covers, in units, with the banner of the values (notation 6.1): the extent of the scroll bars.
    bounds: Rect,
}

impl Frame {
    fn visible(&self, within: Option<usize>) -> bool {
        within.is_none_or(|arm| self.arms.get(arm).copied().unwrap_or(false))
    }

    /// [`tab_shown`], in this frame.
    fn tab_shown(&self, tab: &labcraft_diagram::Tab) -> bool {
        tab_shown(&self.drawing, &self.arms, tab)
    }

    fn offset_of(&self, placed: Option<usize>) -> Vec2 {
        match (&self.offsets, placed) {
            (Some(offsets), Some(placed)) => offsets.get(placed).copied().unwrap_or(Vec2::ZERO),
            _ => Vec2::ZERO,
        }
    }
}

/// What the input of a frame asks for and decides, which the painting reads.
#[derive(Default)]
struct Input {
    tab: Option<(String, usize)>,
    iteration: Option<(String, u64)>,
    unfold: Option<(String, bool)>,
    intents: Vec<Intent>,
    /// The hint under the pointer, its text, while nothing else says more.
    hint: Option<String>,
}

impl Default for Canvas {
    fn default() -> Self {
        Canvas::new()
    }
}

impl Canvas {
    pub fn new() -> Canvas {
        Canvas {
            drawing: None,
            generation: 0,
            viewport: Viewport::default(),
            grid: Grid::default(),
            index: Index::default(),
            glide: None,
            reduced_motion: false,
            bars: scroll::Bars::default(),
            arrays: arrays::Arrays::default(),
            list: None,
            naming: None,
            painter: Painter::default(),
            hint: None,
            hinted: None,
            values: None,
            values_shown: true,
            run: None,
            series: HashMap::new(),
            found: Found::default(),
            found_for: None,
            asked_found: None,
            pinned: None,
            drag: None,
            typing: None,
            wheel: 0.0,
            asked: None,
            moving: None,
            context: None,
            wiring: None,
            port_focus: None,
            focus_after: None,
            open_focus: None,
            notch_focus: None,
            open_context: None,
            rules: Rules::default(),
            retract: None,
            rerouting: None,
            alt_held: false,
            resizing: None,
            growing: None,
            lifting: None,
            sliding: None,
            block_drag: None,
            wire_context: None,
            rect: Rect::NOTHING,
            field: None,
            refocus: false,
            context_arm: None,
            context_port: None,
            empty_context: None,
            framing: None,
            frame_context: false,
            terminal_context: None,
            context_at: None,
            queued: Vec::new(),
            highlight: None,
        }
    }

    /// Highlights for a moment, from `now` on the clock of egui, what an edit of an agent touched (ide.md 8): found by
    /// their keys on the drawings that follow, until it is over.
    pub fn highlight(&mut self, touched: Touched, now: f64) {
        self.highlight = (!touched.is_empty()).then(|| touched::Highlight::new(touched, now));
        if let (Some(highlight), Some(drawing)) = (&mut self.highlight, &self.drawing) {
            highlight.find_on(drawing);
        }
    }

    /// What is highlighted now, if anything.
    pub fn highlighted(&self) -> Option<&Touched> {
        self.highlight.as_ref().map(|highlight| &highlight.touched)
    }

    /// The values of a run over the drawing shown (notation 6.1), made for it, with the trace they come from and the
    /// iterations chosen; none to show none. A new drawing comes without them: its values are those of its own trace.
    pub fn set_values(&mut self, overlay: Option<Arc<Overlay>>, run: Option<(Arc<Trace>, Choice)>) {
        self.values = overlay.map(Values::of);
        self.run = run;
        self.series.clear();
        self.asked = None;
        // Only what is painted of the values goes: an iteration that moves draws nothing again.
        self.painter.clear_values();
    }

    /// Hides the values of the run, or shows them again: a state of the view, which places nothing (notation 6.1).
    pub fn set_values_shown(&mut self, shown: bool) {
        self.values_shown = shown;
    }

    pub fn values_shown(&self) -> bool {
        self.values_shown
    }

    /// Shows another drawing, keeping the viewport (scenario 6, point 3). With `glide`, which the host asks for when the
    /// file of the function shown changed (notation 2.1), each node goes from its old place to its new one, found by
    /// its key, unless the system asks for reduced motion; not for another function. The selection, which the host
    /// names, is found again on it.
    pub fn set_drawing(&mut self, drawing: Arc<Drawing>, glide: bool) {
        // The nodes of a move asked for are where it put them: they do not glide there (architecture 12.4).
        // A move under way goes on over the new drawing, its nodes found again by their keys; one asked for ends.
        let (moved, going) = match self.moving.take() {
            Some(moving) if moving.state == moving::State::Asked => {
                (Some((moving.preview.carried.into_iter().collect::<Vec<usize>>(), moving.by)), None)
            }
            Some(moving) => (None, self.drawing.as_ref().and_then(|old| moving.again(old, &drawing))),
            None => (None, None),
        };
        // The viewport follows the whole drawing, when the same function is drawn again: what the file places above or
        // left of the frame (spec 11), and a placement that grows upward (#266), move it, not what the canvas shows.
        // The glide counts from the same shift.
        let (nodes, by) = moved.as_ref().map_or((&[][..], (0, 0)), |(nodes, by)| (nodes.as_slice(), (by.0 * 100, by.1 * 100)));
        let shift = self.drawing.as_ref().filter(|_| glide).map(|old| labcraft_diagram::shift_between(old, &drawing));
        self.glide = match (&self.drawing, shift) {
            (Some(old), Some(shift)) if !self.reduced_motion => Glide::after_move(old, &drawing, nodes, by, shift),
            _ => None,
        };
        if let Some((dx, dy)) = shift {
            self.viewport.origin += Vec2::new(dx as f32, dy as f32) / 100.0;
        }
        self.framing_again(&drawing, shift.map_or(Vec2::ZERO, |(dx, dy)| Vec2::new(dx as f32, dy as f32) / 100.0));
        self.context = None;
        self.wire_context = None;
        // A size asked for is in the new drawing; a resize under way ends, its frame drawn anew. So does a terminal moved,
        // and the values of a block.
        self.resizing = None;
        self.growing = None;
        self.lifting = None;
        self.sliding = match self.sliding.take() {
            Some(sliding) if sliding.state != edge::State::Asked => sliding.again(&drawing),
            _ => None,
        };
        // A route asked for is in the new drawing. A segment being moved goes on over the new drawing when its wire is
        // drawn there as it was; otherwise it ends.
        self.rerouting = match (self.rerouting.take(), &self.drawing) {
            (Some(rerouting), Some(old)) => rerouting.again(old, &drawing),
            _ => None,
        };
        // A wire asked for is in the new drawing, and the old wire it replaced retracts now. A wire under way goes on over
        // the new one, from its terminal found again by its name, and an open wire taken up with the open wire found again
        // by its value and its end; one that Ctrl took ends.
        self.wiring =
            self.wiring.take().filter(|wiring| wiring.state != wiring::State::Asked && wiring.taken == wiring::Taken::Nothing).and_then(|wiring| {
                let open = match &wiring.open {
                    Some(open) => Some(open::again(&drawing, open)?),
                    None => None,
                };
                let old = self.drawing.as_ref()?.ports.get(wiring.from)?;
                // A carry gives its name to its value in the loop and to the output of the loop: that of the same side, of
                // the same structure first. A value that a structure gives its body is that of no other one, and its body is
                // the one found again in the new drawing, as its index moves when a structure comes or goes before it.
                let body = wiring::body_again(self.drawing.as_ref()?, &drawing, old.body);
                let same = |port: &labcraft_diagram::Port| {
                    port.input == old.input
                        && port.name == old.name
                        && port.frame == old.frame
                        && port.notch == old.notch
                        && body.is_some_and(|body| port.body == body)
                };
                let key = |drawing: &Drawing, port: &labcraft_diagram::Port| {
                    port.placed.and_then(|placed| drawing.placed.get(placed)).map(|placed| placed.key.clone())
                };
                let node = key(self.drawing.as_ref()?, old);
                let from = (drawing.ports.iter().position(|port| same(port) && key(&drawing, port) == node))
                    .or_else(|| drawing.ports.iter().position(same).filter(|_| !old.frame || old.placed.is_none()))?;
                let mut again = Wiring::new(&drawing, from, wiring.at, wiring.state)?;
                again.over = None;
                again.pointer = wiring.pointer;
                // Its bends, in the frames that the new drawing still has (a structure found again by its name and arm).
                let old = self.drawing.as_ref()?;
                again.bends = wiring.bends.iter().filter_map(|bend| bend.again(old, &drawing)).collect();
                again.open = open;
                again.branch_again(&wiring, &drawing);
                // From a notch that is gone, it ends: it would go on from a terminal that took no click.
                again.start = match wiring.start {
                    Some(start) => Some(wiring::notch_again(old, &drawing, start)?),
                    None => None,
                };
                Some(again)
            });
        if let Some(retract) = &mut self.retract {
            retract.drawn = true;
        }
        if self.reduced_motion {
            self.retract = None;
        }
        self.open_focus = self.open_focus.take().and_then(|found| open::again(&drawing, &found));
        self.open_context = None;
        // As a terminal clicked, which is of no node selected.
        self.notch_focus = None;
        self.focus_after = None;
        // The terminal of the focus, found again by its name and its node.
        self.port_focus = self.port_focus.and_then(|at| {
            let old = self.drawing.as_ref()?.ports.get(at)?;
            let key = old.placed.and_then(|placed| self.drawing.as_ref()?.placed.get(placed)).map(|placed| placed.key.clone());
            // A notch and the terminal of the value it reads in the same structure differ by their side and their body, the
            // body being the one found again in the new drawing.
            let body = wiring::body_again(self.drawing.as_ref()?, &drawing, old.body);
            let same_node = |port: &&labcraft_diagram::Port| {
                port.input == old.input
                    && port.notch == old.notch
                    && body.is_some_and(|body| port.body == body)
                    && port.placed.and_then(|placed| drawing.placed.get(placed)).map(|placed| placed.key.clone()) == key
            };
            // By the name a command gives it, else by its name in its node.
            drawing
                .ports
                .iter()
                .position(|port| same_node(&port) && !old.name.is_empty() && port.name == old.name)
                .or_else(|| drawing.ports.iter().position(|port| same_node(&port) && port.caption == old.caption))
        });
        self.grid = Grid::of(&drawing);
        self.index = Index::of(&drawing);
        // A list open on the drawing before: its structure may be another one now.
        self.list = None;
        self.typing = None;
        self.found_for = None;
        self.asked_found = None;
        self.pinned = None;
        self.drag = None;
        self.generation = self.generation.wrapping_add(1);
        if let Some(highlight) = &mut self.highlight {
            highlight.find_on(&drawing);
        }
        self.drawing = Some(drawing);
        self.set_values(None, None);
        self.moving = going;
    }

    pub fn drawing(&self) -> Option<&Arc<Drawing>> {
        self.drawing.as_ref()
    }

    /// No glide: what the system asks for (`prefers-reduced-motion` in a browser), or a preference of the viewer.
    pub fn set_reduced_motion(&mut self, reduced: bool) {
        self.reduced_motion = reduced;
        if reduced {
            self.glide = None;
        }
    }

    /// The zoom, 1 for 100 %, and the point of the drawing at the top-left corner of the canvas, in units.
    pub fn viewport(&self) -> (f32, Vec2) {
        (self.viewport.zoom, self.viewport.origin)
    }

    pub fn set_viewport(&mut self, zoom: f32, origin: Vec2) {
        self.viewport.zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        self.viewport.origin = origin;
        self.viewport.fitted = true;
        self.viewport.asked = None;
    }

    /// As `set_viewport`, but a new zoom counts as moving, as a gesture's does: its shapes are tessellated at a step of
    /// it, and its texts laid out again once it has not changed for 120 ms (11.3). For a pan and a zoom that a host
    /// drives, as the motion that `labcraft` times (`LABCRAFT_FRAMES`).
    pub fn move_viewport(&mut self, zoom: f32, origin: Vec2) {
        let zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        self.viewport.zoom_moved |= zoom != self.viewport.zoom;
        self.set_viewport(zoom, origin);
    }

    /// The whole drawing in `size`, at 100 % at most (notation 7), at the next frame.
    pub fn fit(&mut self) {
        self.viewport.fitted = false;
        self.viewport.asked = None;
    }

    /// `zoom` (1 for 100 %) around the centre of the canvas, at the next frame (notation 7): the point at the centre stays
    /// there. A fit asked before it is done first.
    pub fn zoom_to(&mut self, zoom: f32) {
        self.viewport.asked = Some(zoom);
    }

    /// Whether a glide is under way.
    pub fn gliding(&self) -> bool {
        self.glide.is_some()
    }

    /// The move asked for failed: its nodes go back to their places.
    /// A move under way (a drag, a run of keys) is not the one that failed, and goes on.
    pub fn cancel_move(&mut self) {
        if self.moving.as_ref().is_some_and(|moving| moving.state == moving::State::Asked) {
            self.moving = None;
        }
        if self.resizing.as_ref().is_some_and(|resizing| resizing.state == sizing::State::Asked) {
            self.resizing = None;
        }
        if self.growing.as_ref().is_some_and(|growing| growing.state == sizing::State::Asked) {
            self.growing = None;
        }
        if self.lifting.as_ref().is_some_and(|lifting| lifting.state == sizing::State::Asked) {
            self.lifting = None;
        }
        if self.sliding.as_ref().is_some_and(|sliding| sliding.state == edge::State::Asked) {
            self.sliding = None;
        }
        self.end_framing_asked();
    }

    /// The rules of a wire dropped with `alt` down: the Alt that started a branch, still held, does not count.
    fn rules_with(&self, alt: bool) -> Rules {
        Rules { alt: alt && !self.alt_held, ..self.rules }
    }

    /// The wire asked for failed: it goes, and the old wire it would have replaced stays.
    pub fn cancel_wire(&mut self) {
        if self.wiring.as_ref().is_some_and(|wiring| wiring.state == wiring::State::Asked) {
            self.wiring = None;
        }
        if self.rerouting.as_ref().is_some_and(|rerouting| rerouting.state == rerouting::State::Asked) {
            self.rerouting = None;
        }
        self.retract = None;
    }

    /// W on the terminal that has the focus starts a wire from it (notation 2.6): Tab then goes through the terminals that
    /// would take it, Enter wires it, Escape cancels. Nothing without a terminal in focus.
    pub fn start_wire(&mut self, shown: &Shown) -> bool {
        let (Some(drawing), Some(from)) = (self.drawing.clone(), self.port_focus) else { return false };
        let Some(port) = drawing.ports.get(from) else { return false };
        let Some(mut wiring) = Wiring::new(&drawing, from, wiring::centre(port), wiring::State::Clicks) else { return false };
        let arms = arms_shown(&drawing, shown);
        let visible = |within: Option<usize>| within.is_none_or(|arm| arms.get(arm).copied().unwrap_or(false));
        wiring.over = wiring.takers(&drawing, rules_of(shown, false), &visible).first().copied();
        self.wiring = Some(wiring);
        true
    }

    /// Whether a wire started by a click or by W is under way (notation 2.7): Backspace takes its last bend away, Delete
    /// gives it up before it deletes.
    pub fn wiring_by_clicks(&self) -> bool {
        self.wiring.as_ref().is_some_and(|wiring| wiring.state == wiring::State::Clicks)
    }

    /// Backspace on a wire by clicks: its last bend goes (notation 2.7).
    pub fn take_bend_away(&mut self) {
        if let Some(wiring) = self.wiring.as_mut().filter(|wiring| wiring.state == wiring::State::Clicks) {
            wiring.bends.pop();
            wiring.bent = false;
        }
    }

    /// Delete on a wire by clicks: it is given up, and its terminal keeps the focus, so that Delete empties it as in 0.7.0
    /// (decision of the owner, 2026-12-17). Whether Delete goes on: not for a branch, which no terminal started.
    pub fn give_up_wire(&mut self) -> bool {
        let Some(wiring) = self.wiring.take_if(|wiring| wiring.state == wiring::State::Clicks) else { return true };
        // Taken up from an open wire: Delete removes that one (notation 2.7).
        if let Some(open) = wiring.open {
            self.port_focus = None;
            self.open_focus = Some(open);
            return true;
        }
        // Nor for a wire from a notch, which holds nothing to empty: the terminal of its value took no click.
        if wiring.branch.is_some() || wiring.start.is_some() {
            return false;
        }
        // Led inside a loop, it starts from the value of a carry, which holds nothing to empty: the first value, whose
        // terminal took the click, stays.
        if let (Some(drawing), Some(focus)) = (&self.drawing, self.port_focus)
            && focus != wiring.from
            && wiring::at_one_point(drawing, focus, wiring.from)
        {
            return false;
        }
        // The arrows may have moved the focus meanwhile: Delete empties the terminal that has it.
        self.port_focus = self.port_focus.or(Some(wiring.from));
        true
    }

    /// The open wire selected (notation 2.7), which Delete removes: `wire.disconnect` of `value -> ?` at its end.
    pub fn open_in_focus(&self) -> Option<OpenEnd> {
        self.open_focus.as_ref().map(|open| open.end.clone())
    }

    /// The terminal that has the focus, as a command names it, and whether it is an input.
    pub fn port_focus(&self) -> Option<(String, bool)> {
        let port = self.drawing.as_ref()?.ports.get(self.port_focus?)?;
        Some((port.name.clone(), port.input))
    }

    /// Ends a run of presses of Ctrl and an arrow now (notation 2.6: another key ends it): the move it asks for, if any.
    /// The host calls it before it runs a key of its own, so that the move comes before what the key does.
    pub fn end_run(&mut self) -> Option<Intent> {
        if let Some(sliding) = self.sliding.as_mut().filter(|sliding| matches!(sliding.state, edge::State::Keys { .. })) {
            if !sliding.changed() {
                self.sliding = None;
                return None;
            }
            sliding.state = edge::State::Asked;
            return Some(Intent::MoveTerminal { terminal: sliding.terminal.clone(), y: sliding.y });
        }
        let moving = self.moving.as_mut().filter(|moving| matches!(moving.state, moving::State::Keys { .. }))?;
        moving.state = moving::State::Asked;
        let (by, nodes) = (moving.by, moving.nodes.clone());
        let drawing = self.drawing.clone()?;
        self.move_intent(&drawing, &nodes, by)
    }

    /// Moves these nodes (by their index in [`Drawing::placed`]) by `by` in units, as a drag would, for a host that drives
    /// the canvas itself: the scripted drag of `LABCRAFT_FRAMES` (scenario 6 of M1). [`Canvas::drop_held`] ends it.
    pub fn hold_move(&mut self, nodes: &[usize], by: (i64, i64)) {
        let Some(drawing) = self.drawing.clone() else { return };
        let moving = match &mut self.moving {
            Some(moving) if moving.state == moving::State::Held && moving.moves(nodes) => moving,
            _ => self.moving.insert(Moving::new(&drawing, nodes.to_vec(), moving::State::Held)),
        };
        moving.set_by(&drawing, by);
    }

    /// Ends a move that the host holds: the move it asks for, as at the drop of a drag.
    pub fn drop_held(&mut self) -> Option<Intent> {
        let moving = self.moving.as_mut().filter(|moving| moving.state == moving::State::Held)?;
        moving.state = moving::State::Asked;
        let (by, nodes) = (moving.by, moving.nodes.clone());
        let drawing = self.drawing.clone()?;
        self.move_intent(&drawing, &nodes, by)
    }

    /// `node.move` for these nodes by `by`; none for a move by nothing, which leaves the nodes where they are.
    fn move_intent(&mut self, drawing: &Drawing, nodes: &[usize], by: (i64, i64)) -> Option<Intent> {
        let names = names_of(drawing, nodes);
        if by == (0, 0) || names.is_empty() {
            self.moving = None;
            return None;
        }
        Some(Intent::Move { nodes: names, by })
    }

    /// The selection that a key of notation 2.6 asks for (Ctrl+A, Alt+Left, Alt+Right…), from the selection of `shown`;
    /// none without a drawing. The host binds the keys (`craft-keymap`) and makes it `view.select`.
    pub fn step_selection(&self, step: Step, shown: &Shown) -> Option<Selection> {
        let drawing = self.drawing.as_ref()?;
        let arms = arms_shown(drawing, shown);
        let visible = |within: Option<usize>| within.is_none_or(|arm| arms.get(arm).copied().unwrap_or(false));
        let found = self.index.find(drawing, &shown.selection);
        Some(self.index.name(drawing, &select::step(drawing, &self.index, &found, step, &visible)))
    }

    /// Paints the drawing in all the room that `ui` gives, and reads the pointer and the keys (notation 2.6): a click or
    /// a rectangle selects, the middle button or the wheel pans, the wheel with Ctrl or a pinch zooms, a click on a tab
    /// shows its arm; with the focus, Tab, the arrows, Enter and Escape move the selection.
    pub fn show(&mut self, ui: &mut Ui, theme: Theme, shown: &Shown) -> CanvasResponse {
        // With the values its drawing was drawn with (notation 10).
        let style = self.drawing.as_ref().map(|drawing| drawing.style.clone()).unwrap_or_default();
        style::scope(&style, || self.show_in_style(ui, theme, shown))
    }

    fn show_in_style(&mut self, ui: &mut Ui, theme: Theme, shown: &Shown) -> CanvasResponse {
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        self.rect = rect;
        ui.painter_at(rect).rect_filled(rect, 0.0, theme.color("canvas.fill"));
        let Some(drawing) = self.drawing.clone() else {
            self.hint = None;
            return CanvasResponse { response, tab: None, iteration: None, unfold: None, hovered: None, intents: Vec::new(), gesture: None };
        };
        if self.found_for.as_ref() != Some(&shown.selection) {
            self.found = self.index.find(&drawing, &shown.selection);
            // The terminal in focus is one of the node selected: another selection takes it away.
            self.port_focus = self
                .port_focus
                .filter(|&at| drawing.ports.get(at).and_then(|port| port.placed).is_some_and(|placed| self.found.nodes.contains(&placed)));
            // The open wire selected goes with any other selection: a rectangle, Ctrl+A, a selection of an agent.
            if !self.found.is_empty() {
                self.open_focus = None;
                self.notch_focus = None;
            }
            // A constant clicked while something else was selected: its terminal, once nothing is.
            if let Some(port) = self.focus_after.take().filter(|_| self.found.is_empty()) {
                self.port_focus = Some(port);
            }
            self.painter.forget_wires();
            self.found_for = Some(shown.selection.clone());
            self.asked_found = None;
            // A wire that a command names is pinned while the host holds it; one that it cannot name, while nothing
            // else is selected.
            self.pinned = self.pinned.filter(|(group, _)| {
                let named = drawing.groups.get(*group).and_then(|found| found.wire.as_ref()).is_some_and(|wire| !wire.named.is_empty());
                if named { self.found.groups.contains(group) } else { self.found.is_empty() }
            });
        }
        self.rules = rules_of(shown, false);
        let mut input = Input::default();
        let frame = self.begin(ui, &response, (rect, theme), drawing, shown, &mut input);
        // A terminal or a notch that another arm hides is not selected any more: Delete would empty what does not show.
        let visible = |within: Option<usize>| frame.visible(within);
        let shows = |at: &usize| frame.drawing.ports.get(*at).is_some_and(|port| visible(port.within));
        self.port_focus = self.port_focus.filter(shows);
        self.notch_focus = self.notch_focus.filter(shows);
        // The keyboard comes back to the canvas when a field closes (notation 2.6).
        if std::mem::take(&mut self.refocus) {
            response.request_focus();
        }
        self.input(ui, &response, &frame, shown, &mut input);
        let response = self.paint(ui, response, &frame, theme, &input);
        self.paint_bars(ui, &frame, shown);
        self.show_hint(&frame, shown);
        self.describe(ui, &response, &frame);
        // Never the same iteration twice while its values are on their way.
        let iteration = input.iteration.filter(|asked| self.asked.as_ref() != Some(asked));
        if iteration.is_some() {
            self.asked.clone_from(&iteration);
        }
        let gesture = if matches!(self.drag, Some(Drag::Rectangle { .. })) || self.frames_from_a_corner() {
            Some(Gesture::Rectangle)
        } else if self.moving.as_ref().is_some_and(|moving| !matches!(moving.state, moving::State::Asked)) {
            Some(Gesture::Move)
        } else if self.wiring.as_ref().is_some_and(|wiring| wiring.state != wiring::State::Asked) {
            Some(Gesture::Wire)
        } else if self.rerouting.as_ref().is_some_and(|rerouting| rerouting.state == rerouting::State::Dragging) {
            Some(Gesture::Route)
        } else if self.resizing.as_ref().is_some_and(|resizing| resizing.state == sizing::State::Dragging)
            || self.growing.as_ref().is_some_and(|growing| growing.state == sizing::State::Dragging)
        {
            Some(Gesture::Resize)
        } else if self.sliding.as_ref().is_some_and(|sliding| sliding.state != edge::State::Asked) || self.block_drag.is_some() {
            Some(Gesture::Move)
        } else {
            self.lifting.as_ref().and_then(lifting::Lifting::gesture)
        };
        CanvasResponse { response, tab: input.tab, iteration, unfold: input.unfold, hovered: frame.hovered, intents: input.intents, gesture }
    }

    /// What the frame works with: the viewport moved by the pointer, the glide, what the viewport shows and what the
    /// pointer is over.
    fn begin(
        &mut self,
        ui: &Ui,
        response: &Response,
        (rect, theme): (Rect, Theme),
        drawing: Arc<Drawing>,
        shown: &Shown,
        input: &mut Input,
    ) -> Frame {
        let ctx = ui.ctx().clone();
        let now = ctx.input(|input| input.time);
        let values = self.values.as_ref().filter(|_| self.values_shown).map(|values| values.overlay.clone());
        let room = values.as_ref().map_or((0.0, 0.0), |values| (values.top as f32 / 100.0, values.width as f32 / 100.0));
        let arms = arms_shown(&drawing, shown);
        let visible_arm = |within: Option<usize>| within.is_none_or(|arm| arms.get(arm).copied().unwrap_or(false));
        // The selectors show with the values, from `zoom.coarse` on (notation 7).
        let selectors_shown = values.is_some() && self.viewport.zoom >= style::factor(style::coarse_zoom());
        let unit_of = |viewport: &Viewport, at: Pos2| (viewport.origin + (at - rect.min) / viewport.zoom).to_pos2();
        // The wheel over a selector steps its iterations, down forward, and does not scroll (decisions of the owner,
        // 2026-11-13). Not while nodes glide, when no selector shows.
        let under_wheel = response.hover_pos().filter(|_| selectors_shown && self.glide.is_none()).and_then(|at| {
            let selector = self.values.as_ref()?.selector_at(unit_of(&self.viewport, at), &visible_arm)?;
            Some((selector.key.clone(), self.shown_of(selector), selector.count))
        });
        match &under_wheel {
            Some((key, shown, count)) if ctx.input(|input| input.zoom_delta()) == 1.0 => {
                self.wheel += ctx.input(|input| input.smooth_scroll_delta.y);
                let steps = (self.wheel / WHEEL_STEP).trunc();
                self.wheel -= steps * WHEEL_STEP;
                let next = (i128::from(*shown) - steps as i128).clamp(0, i128::from(count.saturating_sub(1)));
                if steps != 0.0 && next != i128::from(*shown) {
                    input.iteration = u64::try_from(next).ok().map(|next| (key.clone(), next));
                }
            }
            _ => self.wheel = 0.0,
        }
        // The wheel over an enlarged array that scrolls moves its lines as far as they go, then pans; not sideways nor with
        // Ctrl, which pan and zoom (notation 2.7, "Size"; decision of the owner, 2026-12-17).
        self.arrays.revealed(&drawing);
        let (scroll, modifiers, zoom_delta) = ctx.input(|input| (input.smooth_scroll_delta, input.modifiers, input.zoom_delta()));
        let array_wheel = under_wheel.is_none()
            && self.glide.is_none()
            && self.field.is_none()
            && self.moving.is_none()
            && self.viewport.zoom >= style::factor(style::coarse_zoom())
            && scroll.y.abs() > scroll.x.abs()
            && !modifiers.shift
            && !modifiers.command
            && zoom_delta == 1.0
            && response.hover_pos().is_some_and(|at| {
                let shown = |placed: usize| self.grid.shown(placed, &visible_arm);
                self.arrays.wheel(&drawing, unit_of(&self.viewport, at), -scroll.y / self.viewport.zoom, &shown)
            });
        if array_wheel {
            ctx.request_repaint();
        }
        // The middle button pans, and the primary one when the setting says so (notation 2.6).
        let pan = response.dragged_by(PointerButton::Middle) || (response.dragged_by(PointerButton::Primary) && self.drag == Some(Drag::Pan));
        // The scroll bars first, over the canvas; the wheel pans over them too.
        let bounds = view::bounds(&drawing, room);
        let view = (self.viewport.zoom, &mut self.viewport.origin);
        let over_bar =
            self.viewport.fitted && self.bars.read_input(ui, response.id, rect, bounds, view, now, (shown.scroll_bars_always, self.reduced_motion));
        self.viewport.read_input(&ctx, response, rect, &drawing, room, under_wheel.is_some() || array_wheel, (pan, over_bar));
        // A frame when the zoom has settled, to lay its texts out again at the zoom itself.
        if let Some(left) = self.viewport.settles_in(now) {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
        }
        // A move asked for whose drawing does not come (the file no longer draws) gives its nodes back after a while.
        if let Some(asked) = self.moving.as_mut().filter(|moving| moving.state == moving::State::Asked) {
            let since = *asked.asked_at.get_or_insert(now);
            if now - since > moving::ASKED_SECONDS {
                self.moving = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(moving::ASKED_SECONDS));
            }
        }
        if let Some(asked) = self.rerouting.as_mut().filter(|rerouting| rerouting.state == rerouting::State::Asked) {
            let since = *asked.asked_at.get_or_insert(now);
            if now - since > wiring::ASKED_SECONDS {
                self.rerouting = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(wiring::ASKED_SECONDS));
            }
        }
        if let Some(asked) = self.wiring.as_mut().filter(|wiring| wiring.state == wiring::State::Asked) {
            let since = *asked.asked_at.get_or_insert(now);
            if now - since > wiring::ASKED_SECONDS {
                self.wiring = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(wiring::ASKED_SECONDS));
            }
        }
        // The retract of an old wire starts at the first frame of the new drawing.
        if let Some(retract) = self.retract.as_mut().filter(|retract| retract.drawn) {
            let since = *retract.since.get_or_insert(now);
            if now - since > wiring::RETRACT_SECONDS {
                self.retract = None;
            }
            ctx.request_repaint();
        }
        let moving = self.moving.is_some();
        if moving {
            self.glide = None;
        }
        let offsets = match &mut self.glide {
            _ if moving => self.moving.as_ref().map(|moving| moving.offsets(drawing.placed.len())),
            Some(glide) => {
                let done = glide.advance(now);
                ctx.request_repaint();
                if done {
                    self.glide = None;
                    None
                } else {
                    self.glide.as_ref().map(Glide::offsets)
                }
            }
            None => None,
        };
        let zoom = self.viewport.zoom;
        let seen = Rect::from_min_max(self.viewport.origin.to_pos2(), (self.viewport.origin + rect.size() / zoom).to_pos2());
        // While nodes glide, those whose way crosses the viewport too.
        let mut groups = self.grid.seen(seen);
        if offsets.is_some()
            && let Some(glide) = &self.glide
        {
            groups.extend(self.grid.gliding(glide.from(), seen));
            groups.sort_unstable();
            groups.dedup();
        }
        // What is under the pointer: a node, and a wire within its reach; no wire while nodes glide, as wires do not
        // show.
        let at = response.hover_pos().map(|at| unit_of(&self.viewport, at));
        // While a structure is drawn, nothing under the pointer is for it: no tooltip, no grip.
        let free = at.filter(|_| !self.draws_structure());
        let hovered = free.and_then(|unit| select::node_at(&drawing, &self.index, unit, &visible_arm));
        let reach = (5.0 / zoom).max(WIRE_REACH);
        let wire_under = free.filter(|_| offsets.is_none()).and_then(|unit| select::wire_at(&drawing, &groups, unit, reach, &visible_arm));
        // While nodes move, what moves shows wherever it started.
        if let Some(moving) = &self.moving {
            groups.extend(moving.preview.wires.iter().chain(&moving.preview.others).map(|(group, _)| *group));
            for &placed in &moving.preview.carried {
                groups.extend_from_slice(self.grid.groups_of(placed));
            }
            groups.extend(
                drawing
                    .groups
                    .iter()
                    .enumerate()
                    .filter(|(_, group)| group.wire.as_ref().is_some_and(|wire| moving.preview.bodies.contains(&wire.body)))
                    .map(|(index, _)| index),
            );
            groups.sort_unstable();
            groups.dedup();
        }
        let mark_fixed = shown.mark_fixed;
        let grip = free.filter(|_| offsets.is_none()).and_then(|unit| grip_under(&drawing, &self.index, &groups, unit, zoom, &visible_arm));
        let values_edge = free
            .filter(|_| offsets.is_none() && grip.is_none())
            .and_then(|unit| values_edge_under(&drawing, &self.index, &groups, unit, zoom, &visible_arm));
        Frame {
            rect,
            drawing,
            theme,
            ctx,
            now,
            arms,
            values,
            offsets,
            moving,
            mark_fixed,
            groups,
            at,
            hovered,
            wire_under,
            grip,
            values_edge,
            bounds,
        }
    }

    /// The input of a frame: the tabs, the selectors and their fields, the selection by the pointer and the keys.
    fn input(&mut self, ui: &mut Ui, response: &Response, frame: &Frame, shown: &Shown, input: &mut Input) {
        input.intents.append(&mut self.queued);
        let (ctx, drawing, rect) = (&frame.ctx, &frame.drawing, frame.rect);
        let zoom = self.viewport.zoom;
        let origin = self.viewport.origin;
        let to_screen = |unit: Vec2| rect.min + (unit - origin) * zoom;
        let unit_of = |at: Pos2| (origin + (at - rect.min) / zoom).to_pos2();
        let visible = |within: Option<usize>| frame.visible(within);
        let coarse = zoom < style::factor(style::coarse_zoom());
        let pointer = response.interact_pointer_pos().filter(|_| response.clicked());
        let clicked_unit = pointer.map(unit_of);
        self.end_run_when_due(frame, input);
        // While a structure is drawn by its corners, the pointer and the keys are its own (notation 2.7).
        if self.frame_structure(ui, response, frame, input) {
            self.show_field(frame, input);
            return;
        }
        self.fixed_menu(response, frame, shown, input);
        // A click on a tab shows its arm; on the title of a selector, opens the list of its arms. A double-click on a tab
        // opens the field of its patterns (notation 2.6).
        let mut opened = false;
        let double = response.interact_pointer_pos().filter(|_| response.double_clicked()).map(unit_of);
        let mut patterns = None;
        for found in &drawing.tabs {
            let structure_shown = drawing.arms.get(found.arm).is_some_and(|arm| visible(arm.within));
            let with_its_arm = found.when.is_none_or(|when| frame.arms.get(when).copied().unwrap_or(false));
            if !structure_shown || !with_its_arm {
                continue;
            }
            let unit = Rect::from_min_size(
                Pos2::new(found.x as f32 / 100.0, found.y as f32 / 100.0) + frame.offset_of(Some(found.structure)),
                Vec2::new(found.width as f32, found.height as f32) / 100.0,
            );
            if found.kind == TabKind::Tab
                && double.is_some_and(|at| unit.contains(at))
                && let Some(arm) = drawing.arms.get(found.arm)
                && let Some(node) = drawing.placed.get(found.structure)
                && let Some(body) = node.holds.get(arm.arm).and_then(|&body| drawing.bodies.get(body))
                && !node.name.is_empty()
            {
                patterns = Some((found.structure, FieldKind::Patterns { structure: node.name.clone(), arm: body.arm.clone() }, body.arm.clone()));
            }
            if clicked_unit.is_some_and(|at| unit.contains(at))
                && let Some(arm) = drawing.arms.get(found.arm)
            {
                if found.kind == TabKind::Name {
                    self.list = Some((found.structure, Pos2::new(unit.min.x, unit.max.y)));
                    opened = true;
                } else {
                    input.tab = Some((arm.structure.clone(), arm.arm));
                }
            }
        }
        // The list of the arms of a selector: one line per arm, the one shown selected; a choice, or a click elsewhere,
        // closes it.
        if let Some((structure, anchor)) = self.list {
            let corner = to_screen(anchor.to_vec2() + frame.offset_of(Some(structure)));
            let entries: Vec<(&str, usize, bool, bool)> = drawing
                .tabs
                .iter()
                .filter(|found| found.kind == TabKind::Name && found.structure == structure)
                .map(|found| (found.caption.as_str(), found.arm, frame.arms.get(found.arm).copied().unwrap_or(false), found.channel))
                .collect();
            let mut chosen = None;
            let area = egui::Area::new(egui::Id::unique("labcraft-arms-list")).order(egui::Order::Foreground).fixed_pos(corner).show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                        for &(caption, arm, is_shown, channel) in &entries {
                            // An arm that waits on a notifier in the colour of channels, as its tab (notation 5.3).
                            let text = egui::RichText::new(caption);
                            let text = if channel { text.color(frame.theme.color("wire.channel")) } else { text };
                            if ui.selectable_label(is_shown, text).clicked() {
                                chosen = Some(arm);
                            }
                        }
                    });
                });
            });
            if let Some(arm) = chosen.and_then(|arm| drawing.arms.get(arm)) {
                input.tab = Some((arm.structure.clone(), arm.arm));
                self.list = None;
            } else {
                let clicked_at = ctx.input(|input| input.pointer.any_click().then(|| input.pointer.interact_pos()).flatten());
                let elsewhere = clicked_at.is_some_and(|at| !area.response.rect.contains(at));
                if entries.is_empty() || (elsewhere && !opened) {
                    self.list = None;
                }
            }
        }
        // A double-click on an input that names an element, its tag or its hole, or on a `ui.get` or a `ui.set`, opens the
        // list of the elements (notation 2.6, #525).
        if let Some(unit) = double.filter(|_| !opened && patterns.is_none() && !self.field_open()) {
            let offset_of = |placed: usize| frame.offset_of(Some(placed));
            if let Some(found) = naming::input_at(drawing, unit, &offset_of, &visible) {
                let placed = drawing.element_inputs.get(found).map(|input| input.placed);
                self.open_naming(drawing, found, Some(unit - frame.offset_of(placed)));
                opened = self.naming.is_some();
            }
        }
        if let Some(naming) = &mut self.naming {
            match naming.show(ctx, drawing, to_screen(naming.at.to_vec2() + frame.offset_of(Some(naming.placed)))) {
                naming::Closed::Open => opened = true,
                naming::Closed::Cancelled => self.naming = None,
                naming::Closed::Picked(element) => {
                    input.intents.push(Intent::SetElement { to: naming.to.clone(), element: Some(element) });
                    self.naming = None;
                    opened = true;
                }
            }
        }
        // A click on a selector: a step back or forward, or the number, which opens a field to type one.
        let shown_values = self.values.as_ref().filter(|_| frame.values.is_some() && frame.offsets.is_none());
        let mut consumed = input.tab.is_some() || opened;
        let at_selector = clicked_unit.zip(shown_values.filter(|_| !coarse && !consumed)).and_then(|(unit, found)| {
            let selector = found.selector_at(unit, &visible)?;
            let shown = self.shown_of(selector);
            let inside = |(left, top, right, bottom): (i64, i64, i64, i64)| {
                Rect::from_min_max(Pos2::new(left as f32, top as f32) / 100.0, Pos2::new(right as f32, bottom as f32) / 100.0).contains(unit)
            };
            Some((selector.clone(), shown, inside(selector.back), inside(selector.forward)))
        });
        if let Some((selector, shown, back, forward)) = at_selector {
            consumed = true;
            if back {
                input.iteration = shown.checked_sub(1).map(|back| (selector.key.clone(), back));
            } else if forward {
                input.iteration = Some(shown + 1).filter(|next| *next < selector.count).map(|next| (selector.key.clone(), next));
            } else {
                let (left, _, _, bottom) = selector.number;
                let at = Pos2::new(left as f32, bottom as f32) / 100.0;
                let hint = (shown + 1).to_string();
                self.typing = Some(Typing { key: selector.key.clone(), count: selector.count, text: String::new(), hint, at, focused: false });
            }
        }
        if let Some((placed, kind, text)) = patterns {
            consumed |= self.edit_part(placed, kind, text);
        }
        // A click on the `+` after the tabs of a structure: "Add arm…" (notation 2.6).
        let tab_shown = |tab: &labcraft_diagram::Tab| frame.tab_shown(tab);
        let plus = clicked_unit.filter(|_| !consumed).and_then(|at| {
            parts::plus_tabs(drawing, &|placed| frame.offset_of(Some(placed)), &tab_shown).into_iter().find(|(_, area)| area.contains(at))
        });
        if let Some((placed, _)) = plus {
            input.intents.extend(self.add_arm(drawing, placed, &tab_shown));
            consumed = true;
        }
        // A double-click on what a field in place edits opens it (notation 2.6).
        if response.double_clicked()
            && !consumed
            && let Some(at) = response.interact_pointer_pos()
            && self.field_at(frame, unit_of(at), &mut input.intents)
        {
            consumed = true;
        }
        // A double-click on the body of a call to a function of the project opens that function (notation 2.6).
        if response.double_clicked()
            && !consumed
            && let Some(at) = response.interact_pointer_pos()
            && let Some(function) = self.call_body_at(frame, unit_of(at))
        {
            input.intents.push(Intent::Open { function });
            consumed = true;
        }
        // A double-click on the glyph of a `core.with_unit` or a `core.unitless` opens the list of the units (notation 2.7).
        if response.double_clicked()
            && !consumed
            && let Some(at) = response.interact_pointer_pos()
            && let Some(node) = self.unit_glyph_at(frame, unit_of(at))
        {
            input.intents.push(Intent::PickUnit { node });
            consumed = true;
        }
        // A double-click that opened a field or a list gives a wire by clicks up: its second click is on the same terminal
        // (notation 2.7).
        if consumed && response.double_clicked() && self.wiring_by_clicks() {
            self.wiring = None;
        }
        // A double-click on the empty canvas, a wire by clicks under way: from an output, the wire is left open there; from
        // an input, the list of what gives its value opens (notation 2.7, "An open wire").
        if response.double_clicked()
            && !consumed
            && self.wiring_by_clicks()
            && let Some(at) = response.interact_pointer_pos()
        {
            // On a terminal selected before, the first click of the two has started the wire: it goes on, since a double-click
            // is the two clicks that start one (decision of the owner, 2026-12-20).
            consumed = (shown.click_terminal == ClickTerminal::SelectThenWire && self.just_started(frame, unit_of(at)))
                || self.double_with_wire(frame, shown, at, input);
        }
        self.select_by_pointer(response, frame, shown, clicked_unit.filter(|_| !consumed), input);
        self.select_by_keys(ui, response, frame, input);
        // The number typed into a selector: Enter chooses that iteration, from 1 as the selector counts; Escape, or a click
        // elsewhere, closes the field.
        if let Some(typing) = &mut self.typing {
            let corner = to_screen(typing.at.to_vec2());
            let mut done = false;
            egui::Area::new(egui::Id::unique("labcraft-iteration-field")).order(egui::Order::Foreground).fixed_pos(corner).show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    let field = ui.add(egui::TextEdit::singleline(&mut typing.text).desired_width(64.0).hint_text(typing.hint.as_str()));
                    if !typing.focused {
                        field.request_focus();
                        typing.focused = true;
                    }
                    if field.lost_focus() {
                        if ui.input(|input| input.key_pressed(egui::Key::Enter))
                            && let Ok(number) = typing.text.trim().replace(',', "").parse::<u64>()
                        {
                            input.iteration = Some((typing.key.clone(), number.clamp(1, typing.count.max(1)) - 1));
                        }
                        done = true;
                    }
                });
            });
            if done {
                self.typing = None;
            }
        }
        self.show_field(frame, input);
        self.pinned_values(frame, input);
        let ghost_hint = self.palette_drop(response, frame, shown, input);
        // The tooltip of a terminal under the pointer: its name, its exact type, the default of an input that no argument
        // wires (notation 3.2, 4.1).
        input.hint = frame.at.filter(|_| self.wiring.is_none() || self.wiring_by_clicks()).and_then(|unit| {
            drawing.hints.iter().rev().filter(|hint| visible(hint.within)).find_map(|hint| {
                let corner = Pos2::new(hint.x as f32 / 100.0, hint.y as f32 / 100.0) + frame.offset_of(hint.placed);
                Rect::from_min_size(corner, Vec2::new(hint.width as f32, hint.height as f32) / 100.0).contains(unit).then(|| hint.text.clone())
            })
        });
        // The pin of a fixed node says the entry it comes from (notation 2.4, 2.5).
        if input.hint.is_none() && shown.mark_fixed && !coarse {
            input.hint = frame.at.and_then(|unit| pins::under(drawing, frame, &self.grid, unit)).map(|placed| pins::tooltip(drawing, placed));
        }
        if input.hint.is_none() && shown.mark_fixed && !coarse && frame.offsets.is_none() {
            input.hint = frame.at.and_then(|unit| pins::terminal_under(drawing, unit)).map(|port| pins::terminal_tooltip(drawing, port));
        }
        // And the corner of a frame of fixed size.
        if input.hint.is_none() && shown.mark_fixed && !coarse && frame.offsets.is_none() {
            let fixed = sizing::fixed(drawing, &|placed| self.grid.shown(placed, &|within| frame.visible(within)));
            input.hint = frame.at.and_then(|unit| sizing::corner_under(&fixed, unit)).map(|target| sizing::tooltip(drawing, target));
        }
        // While a function is dragged from the palette, the name of the one whose block has an icon.
        if ghost_hint.is_some() {
            input.hint = ghost_hint;
        }
    }

    /// A function dragged from the panel `Palette` (notation 2.5): its ghost follows the pointer, its block outlined dashed in
    /// `select.stroke`, on the grid; over a wire it can take, that wire shows in `select.stroke`, the terminals the insertion
    /// uses are ringed and the holes it leaves drawn, and the drop inserts the node into it; elsewhere the node falls where
    /// the ghost is. Over the notifier of an arm, nothing is lit and the drop is `node.add` into it, which the command
    /// refuses (commands.md 9.2, #683). Returns the tooltip the ghost asks for.
    fn palette_drop(&mut self, response: &Response, frame: &Frame, shown: &Shown, input: &mut Input) -> Option<String> {
        let dragged = egui::DragAndDrop::payload::<Dragged>(&frame.ctx)?;
        let rect = frame.rect;
        let pointer = frame.ctx.pointer_latest_pos().filter(|at| rect.contains(*at))?;
        let (zoom, origin) = (self.viewport.zoom, self.viewport.origin);
        let unit = (origin + (pointer - rect.min) / zoom).to_pos2();
        let reach = (5.0 / zoom).max(WIRE_REACH);
        let visible = |within: Option<usize>| frame.visible(within);
        let wire_under = select::wire_at(&frame.drawing, &frame.groups, unit, reach, &visible);
        let into = self.dragged_over(&dragged, unit, wire_under, shown.into_wire);
        // The frame under the pointer, where the ghost is drawn and the node falls: the block centred under the pointer,
        // its corner on the grid of that frame, so that a wire under the pointer runs through it.
        let (within, _, body) = self.frame_body(&frame.drawing, &visible, unit);
        let at = frames::snapped(&frame.drawing, body, unit - ghost::size(&dragged) / 2.0);
        if response.dnd_release_payload::<Dragged>().is_some() {
            let call = dragged.catalog.entries.get(dragged.entry).map(|entry| entry.call.clone()).unwrap_or_default();
            input.intents.push(Intent::Drop { call, at, within, into: into.map(|over| over.name) });
            return None;
        }
        let to_screen = |unit: Vec2| rect.min + (unit - origin) * zoom;
        let painter =
            frame.ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("labcraft-palette-ghost"))).with_clip_rect(rect);
        let stroke = egui::Stroke::new(2.0, frame.theme.color("select.stroke"));
        // The notifier of an arm takes no node: neither lit nor marked, the drop asks the command, which refuses it (#683).
        let group = into.filter(|over| !over.source).map(|over| over.group);
        if let Some(wire) = group.and_then(|group| frame.drawing.groups.get(group)).and_then(|group| group.wire.as_ref()) {
            for (_, path) in &wire.readers {
                let points: Vec<Pos2> = path.iter().map(|&(x, y)| to_screen(Vec2::new(x as f32, y as f32) / 100.0)).collect();
                painter.add(egui::Shape::line(points, stroke));
            }
        }
        // The ghost, its corner on the grid; `at` is in units of the frame found under the pointer, so its corner adds
        // back the origin of that frame's body.
        let corner = to_screen(
            Vec2::new(at.0 as f32, at.1 as f32)
                + frame.drawing.bodies.get(body).map_or(Vec2::ZERO, |body| Vec2::new(body.origin.0 as f32, body.origin.1 as f32) / 100.0),
        );
        let wanted = group.and_then(|group| insertion::Wanted::of_wire(&frame.drawing, group));
        ghost::paint(&painter, &frame.ctx, frame.theme, zoom, corner, &dragged, wanted.as_ref())
    }

    /// A run of presses of Ctrl and an arrow ends a second after the last press, or at a press of the pointer or of
    /// another key (notation 2.6): then it is the move it asks for.
    fn end_run_when_due(&mut self, frame: &Frame, input: &mut Input) {
        let last = match (self.moving.as_ref().map(|moving| moving.state), self.sliding.as_ref().map(|sliding| sliding.state)) {
            (Some(moving::State::Keys { last }), _) | (_, Some(edge::State::Keys { last })) => last,
            _ => return,
        };
        let other_key = frame.ctx.input(|input| {
            input.events.iter().any(|event| {
                matches!(event, egui::Event::Key { key, pressed: true, modifiers, .. } if !(is_arrow(*key) && modifiers.command && !modifiers.alt))
            })
        });
        let pressed = frame.ctx.input(|input| input.pointer.any_pressed());
        let left = moving::RUN_SECONDS - (frame.now - last);
        if other_key || pressed || left <= 0.0 {
            input.intents.extend(self.end_run());
        } else {
            frame.ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
        }
    }

    /// The function of the project that the node under `unit` calls, when `unit` is on its body: not on a terminal, whose
    /// field or tooltip is its own (notation 2.6).
    fn call_body_at(&self, frame: &Frame, unit: Pos2) -> Option<String> {
        let placed = frame.hovered?;
        let function = frame.drawing.placed.get(placed).map(|found| &found.opens).filter(|opens| !opens.is_empty())?;
        // The reach of a terminal as a press or a right-click finds it, at this zoom.
        let visible = |within: Option<usize>| frame.visible(within);
        let on_terminal = port_at(&frame.drawing, unit, (6.0 / self.viewport.zoom).max(5.0), &visible).is_some();
        (!on_terminal).then(|| function.clone())
    }

    /// The `core.with_unit` or `core.unitless` whose glyph, the body of its block, is at `unit`, by its name: not on one of
    /// its terminals, which have their own gestures.
    fn unit_glyph_at(&self, frame: &Frame, unit: Pos2) -> Option<String> {
        let placed = frame.drawing.placed.get(frame.hovered?).filter(|found| found.unit_glyph && !found.name.is_empty())?;
        let visible = |within: Option<usize>| frame.visible(within);
        let on_terminal = port_at(&frame.drawing, unit, (6.0 / self.viewport.zoom).max(5.0), &visible).is_some();
        (!on_terminal).then(|| placed.name.clone())
    }

    /// Opens the list of the elements on the input `found` of [`Drawing::element_inputs`] (#525): under `pointer`, in
    /// units without the glide of its node, else under its terminal, or under the node of a `ui.get` or a `ui.set`.
    fn open_naming(&mut self, drawing: &Drawing, found: usize, pointer: Option<Pos2>) {
        let Some(input) = drawing.element_inputs.get(found) else { return };
        let at = match (pointer, input.port.and_then(|port| drawing.ports.get(port))) {
            (Some(pointer), _) => pointer + Vec2::new(0.0, 8.0),
            (None, Some(port)) => wiring::centre(port) + Vec2::new(0.0, 8.0),
            (None, None) => select::node_rect(drawing, input.placed).map_or(Pos2::ZERO, |node| node.left_bottom()),
        };
        self.naming = naming::Naming::new(drawing, found, at);
    }

    /// A right-click on a fixed node opens its menu: "Remove the fixed position"; on a wire, its menu: "Arrange this wire"
    /// on one routed by hand (notation 2.4), "Take a field" (2.7), "Remove this branch" (2.6).
    fn fixed_menu(&mut self, response: &Response, frame: &Frame, shown: &Shown, input: &mut Input) {
        // A wire by clicks: the list of nodes, filtered, the bends kept (notation 2.7).
        if response.secondary_clicked() && self.wiring_by_clicks() {
            let pointer = response.interact_pointer_pos();
            if let Some(quick) = self.quick_insert(shown, false, pointer) {
                input.intents.push(Intent::QuickInsert(Box::new(quick)));
            }
            return;
        }
        if response.secondary_clicked() {
            let unit_of = |at: Pos2| (self.viewport.origin + (at - frame.rect.min) / self.viewport.zoom).to_pos2();
            let visible = |within: Option<usize>| frame.visible(within);
            let reach = (5.0 / self.viewport.zoom).max(WIRE_REACH);
            // An open wire has its menu: Delete (decision of the owner, 2026-12-17).
            let pointer = frame.ctx.input(|input| input.pointer.interact_pos()).map(unit_of);
            let port = pointer.and_then(|at| port_at(&frame.drawing, at, (6.0 / self.viewport.zoom).max(5.0), &visible));
            self.open_context = pointer.filter(|_| port.is_none()).and_then(|at| self.open_under(frame, at)).map(|(found, _)| found.end);
            // The notch of a value on a loop is a terminal, whose menu comes before that of its wire (notation 2.6).
            let notched = port.and_then(|port| parts::notch_of_a_loop(&frame.drawing, port, frame.hovered));
            // So is the terminal of a part of a structure, a carry, a clause, a `collect`, though its wire is routed by hand:
            // from here on, `notched` is the structure whose terminal has the menu.
            let notched = notched.or_else(|| port.and_then(|port| parts::structure_of_a_part(&frame.drawing, port)));
            // A wire routed by hand within reach has its menu, over a node too; so has a wire of a struct, off a node: "Take
            // a field" (notation 2.7); a branch to take away, only where a click would take the wire, not a terminal or a
            // node (notation 2.6); otherwise the node under the pointer.
            self.wire_context = pointer.filter(|_| notched.is_none()).and_then(|at| {
                let group = select::wire_at(&frame.drawing, &frame.groups, at, reach, &visible)?;
                let bare =
                    port.is_none() && matches!(select::hit(&frame.drawing, &self.index, &frame.groups, at, reach, &visible), Some(Hit::Wire(_)));
                let fields = frame.hovered.is_none()
                    && wiring::source_of_group(&frame.drawing, group).is_some_and(|source| !paths::of_value(&frame.drawing, source).is_empty());
                wire_menu::WireMenu::at(&frame.drawing, group, at, reach, bare, fields)
            });
            // The tab and the terminal under the pointer, for the parts of a structure (notation 2.6).
            let at = frame.ctx.input(|input| input.pointer.interact_pos()).map(unit_of);
            self.context_at = at;
            // The pill of an inline constant, or a hole, stands for its input, and an input of a node, outside its box,
            // for its node (notation 2.6, "Constant…"). Not while nodes glide, where the pills are drawn away from
            // their place in the drawing.
            let pill = at.filter(|_| frame.offsets.is_none()).and_then(|at| fields::box_under(&frame.drawing, at, &visible).map(|found| (found, at)));
            let inside = pill.filter(|((_, capsule), at)| capsule.contains(*at)).map(|((port, _), _)| port);
            // The terminal of a `yield`, a `next` or a `collect` lies under the output of its structure, which keeps the point
            // and its menu ("Take a field ▸", "Make an output of the function"): the input has its menu on its box.
            let target = inside.or(port).or(pill.map(|((port, _), _)| port));
            let found = target.and_then(|port| frame.drawing.ports.get(port));
            // The box of a constant on the edge of a body stands for its structure: that of a `next` is a node of the body.
            let on_edge_of = inside.and(found).filter(|found| found.frame).and_then(|found| found.placed);
            let input_of = found.filter(|found| !found.frame || fields::takes_constant(&frame.drawing, found)).and_then(|found| found.placed);
            self.context = notched.or(on_edge_of).or(frame.hovered).or(input_of).filter(|_| self.wire_context.is_none());
            self.terminal_context = port
                .filter(|_| self.wire_context.is_none() && self.context.is_none())
                .filter(|&port| frame.drawing.ports.get(port).and_then(signature::frame_terminal).is_some());
            // The edge of the frame of the function: its resize grip, or its left or right edge (notation 2.4).
            let on_edge = matches!(frame.grip, Some((None, _)))
                || at.is_some_and(|at| signature::function_edge(&frame.drawing, at, (6.0 / self.viewport.zoom).max(4.0)).is_some());
            self.frame_context = self.wire_context.is_none() && self.context.is_none() && self.terminal_context.is_none() && on_edge;
            self.context_arm = at.and_then(|at| {
                frame.drawing.tabs.iter().find_map(|tab| {
                    let corner = Pos2::new(tab.x as f32, tab.y as f32) / 100.0 + frame.offset_of(Some(tab.structure));
                    let area = Rect::from_min_size(corner, Vec2::new(tab.width as f32, tab.height as f32) / 100.0);
                    (tab.kind == TabKind::Tab && area.contains(at)).then(|| frame.drawing.arms.get(tab.arm).map(|arm| arm.arm)).flatten()
                })
            });
            self.context_port = port.filter(|_| notched.is_some()).or(target);
            // Nothing there: the list of quick insertion, or a menu first by the setting (notation 2.7).
            let held = self.open_context.is_some()
                || self.wire_context.is_some()
                || self.context.is_some()
                || self.terminal_context.is_some()
                || self.frame_context;
            let empty = at.filter(|_| !held && target.is_none() && self.context_arm.is_none() && frame.grip.is_none() && frame.offsets.is_none());
            let empty = empty.filter(|&at| select::hit(&frame.drawing, &self.index, &frame.groups, at, reach, &visible).is_none());
            self.empty_context = None;
            if let Some(at) = empty {
                if shown.right_click_menu {
                    self.empty_context = Some(self.screen_of(at));
                } else {
                    input.intents.push(Intent::QuickInsert(Box::new(self.quick_at(&frame.drawing, &visible, at, true))));
                }
            }
        }
        if let Some(end) = self.open_context.clone() {
            let mut asked = false;
            response.context_menu(|ui| {
                if ui.add(egui::Button::new("Delete").shortcut_text("Delete")).clicked() {
                    asked = true;
                    ui.close();
                }
            });
            if asked {
                input.intents.push(Intent::RemoveOpen(end));
                self.open_context = None;
            }
            return;
        }
        if let Some(at) = self.empty_context {
            let visible = |within: Option<usize>| frame.visible(within);
            let mut chosen = None;
            response.context_menu(|ui| {
                if ui.add(egui::Button::new("Add a node…").shortcut_text("Space")).clicked() {
                    chosen = Some(Intent::QuickInsert(Box::new(self.quick_at(&frame.drawing, &visible, self.unit_at(at), false))));
                    ui.close();
                }
                if ui.add(egui::Button::new("Paste").shortcut_text(format!("{CTRL}+V"))).clicked() {
                    chosen = Some(Intent::Paste(at));
                    ui.close();
                }
            });
            if let Some(chosen) = chosen {
                self.empty_context = None;
                input.intents.push(chosen);
            }
            return;
        }
        if let Some(menu) = self.wire_context.clone() {
            let source = wiring::source_of_group(&frame.drawing, menu.group);
            let fields = source.map_or(&[][..], |source| paths::of_value(&frame.drawing, source));
            let mut take = None;
            if let Some(chosen) = menu.show(response, |ui| take = take_a_field(ui, &frame.drawing, fields)) {
                input.intents.push(chosen);
                self.wire_context = None;
            }
            if let (Some(field), Some(source)) = (take, source) {
                self.take_field(&frame.drawing, source, field);
            }
            return;
        }
        if let Some(port) = self.terminal_context {
            self.terminal_menu(response, frame, port, input);
            return;
        }
        if self.frame_context {
            let sized = frame.drawing.bodies.first().is_some_and(|body| body.size.is_some());
            let (mut asked, mut adding) = (false, None);
            response.context_menu(|ui| {
                if ui.button("Add input").clicked() {
                    adding = Some(true);
                    ui.close();
                }
                if ui.button("Add output").clicked() {
                    adding = Some(false);
                    ui.close();
                }
                if sized && ui.button("Remove the fixed size").clicked() {
                    asked = true;
                    ui.close();
                }
            });
            if asked {
                input.intents.push(Intent::Resize { structure: None, size: None });
                self.frame_context = false;
            }
            if let Some(side) = adding {
                self.add_terminal(&frame.drawing, side);
                self.frame_context = false;
            }
            return;
        }
        let Some(placed) = self.context else { return };
        let (name, fixed) =
            frame.drawing.placed.get(placed).map(|found| (found.name.clone(), found.at.is_some() && !found.name.is_empty())).unwrap_or_default();
        let sized = frame.drawing.placed.get(placed).is_some_and(|found| found.size.is_some() && !found.name.is_empty());
        let mut unsize = false;
        // The block of a function of the project: its terminals can go back to their defaults (notation 2.4).
        let callee = frame.drawing.placed.get(placed).map(|found| found.callee.clone()).unwrap_or_default();
        let mut reset = false;
        let opens = frame.drawing.placed.get(placed).map(|found| found.opens.clone()).unwrap_or_default();
        let mut open = false;
        let folded = frame.drawing.placed.get(placed).and_then(|found| found.folded);
        let mut unfold = None;
        // The type arguments of a call (commands.md 9.10): "Type…" on a generic one, "Remove the types" on one that writes
        // some; a call that a command cannot name has neither. "Unit…" in place of "Type…" on a `core.with_unit` or a
        // `core.unitless`, whose unit is what one chooses, as by a double-click (decision of the owner, 2026-12-20, #741).
        let (generics, typed) = frame
            .drawing
            .placed
            .get(placed)
            .filter(|found| !found.name.is_empty())
            .map(|found| (found.generics.clone(), !found.types.is_empty()))
            .unwrap_or_default();
        let has_unit = frame.drawing.placed.get(placed).is_some_and(|found| found.unit_glyph && !found.name.is_empty());
        let (mut pick_types, mut pick_unit, mut untype) = (false, false, false);
        let (mut arrange, mut label, mut surround, mut extract) = (false, false, None, false);
        // The node right-clicked, or the selection when it holds that node.
        let around = if name.is_empty() || shown.selection.nodes.contains(&name) { shown.selection.nodes.clone() } else { vec![name.clone()] };
        let frames: std::collections::BTreeSet<usize> =
            frame.drawing.placed.iter().filter(|found| !found.name.is_empty() && around.contains(&found.name)).map(|found| found.body).collect();
        let shown_arm = |index: usize| frame.arms.get(index).copied().unwrap_or(false);
        let (context_arm, context_port) = (self.context_arm, self.context_port);
        let mut part = None;
        let mut make = false;
        let (mut constant, mut clear, mut moved) = (None, None, None);
        let mut remove_value = false;
        // The input that names an element there: the terminal right-clicked, or a `ui.get` or a `ui.set` (#525).
        let at_port = context_port
            .filter(|&port| frame.drawing.ports.get(port).is_some_and(|found| found.placed == Some(placed)))
            .and_then(|port| naming::of_port(&frame.drawing, port));
        let element_input = at_port.or_else(|| frame.drawing.element_inputs.iter().position(|found| found.placed == placed && found.port.is_none()));
        let clearable =
            element_input.and_then(|at| frame.drawing.element_inputs.get(at)).is_some_and(|found| naming::clearable(&frame.drawing, found));
        let (mut name_element, mut clear_element) = (false, false);
        // A value of a variadic parameter or an element of an array, right-clicked (notation 2.6).
        let value_port =
            context_port.filter(|&port| frame.drawing.ports.get(port).is_some_and(|found| found.placed == Some(placed) && found.removable));
        // An output of the node that gives a struct: "Take a field ▸" (notation 2.7).
        let struct_port = context_port.filter(|&port| frame.drawing.ports.get(port).is_some_and(|found| found.placed == Some(placed)));
        let fields = struct_port.map_or(&[][..], |port| paths::of_value(&frame.drawing, port));
        let mut take = None;
        response.context_menu(|ui| {
            if element_input.is_some() {
                // The keys work on a terminal in focus, not on a node of `ui`.
                let key = |key: &'static str| if at_port.is_some() { key } else { "" };
                if ui.add(egui::Button::new("Element…").shortcut_text(key("Enter"))).clicked() {
                    name_element = true;
                    ui.close();
                }
                if clearable && ui.add(egui::Button::new("Remove the element").shortcut_text(key("Delete"))).clicked() {
                    clear_element = true;
                    ui.close();
                }
            }
            if value_port.is_some() && ui.add(egui::Button::new("Remove value").shortcut_text("Delete")).clicked() {
                remove_value = true;
                ui.close();
            }
            if !opens.is_empty() && ui.button(format!("Open {opens}")).clicked() {
                open = true;
                ui.close();
            }
            if ui.button("Label…").clicked() {
                label = true;
                ui.close();
            }
            if fixed && ui.button("Remove the fixed position").clicked() {
                arrange = true;
                ui.close();
            }
            if sized && ui.button("Remove the fixed size").clicked() {
                unsize = true;
                ui.close();
            }
            if !callee.is_empty() && ui.button("Reset the terminals of this block").clicked() {
                reset = true;
                ui.close();
            }
            if has_unit && ui.button("Unit…").clicked() {
                pick_unit = true;
                ui.close();
            }
            if !has_unit && !generics.is_empty() && ui.button("Type…").clicked() {
                pick_types = true;
                ui.close();
            }
            if typed && ui.button("Remove the types").clicked() {
                untype = true;
                ui.close();
            }
            ui.menu_button("Surround with", |ui| {
                for kind in StructureKind::ALL.map(StructureKind::keyword) {
                    if ui.button(kind).clicked() {
                        surround = Some(kind);
                        ui.close();
                    }
                }
            });
            // Greyed for nodes of several frames (commands.md 9.8).
            let one_frame = frames.len() <= 1 && !around.is_empty();
            let button = ui.add_enabled(one_frame, egui::Button::new("Make a function…"));
            if button.on_disabled_hover_text("The nodes of a function are in one frame").clicked() {
                extract = true;
                ui.close();
            }
            take = take_a_field(ui, &frame.drawing, fields);
            // Built while the menu shows, not on each frame of the canvas.
            if let Some(parts) = parts::PartsMenu::of(&frame.drawing, placed, context_arm, context_port, &shown_arm) {
                part = parts.ui(ui);
            }
            // A terminal of the node that holds nothing (notation 2.4), an input of a structure that takes a constant (2.6).
            if let Some((port, (made, ty))) = context_port
                .filter(|&port| frame.drawing.ports.get(port).is_some_and(|found| found.placed == Some(placed)))
                .and_then(|port| signature::in_the_menu(&frame.drawing, port).map(|made| (port, made)))
            {
                let text = if made { "Make an input of the function" } else { "Make an output of the function" };
                let why = if signature::cut_constant(&frame.drawing, port) {
                    Some(fields::CUT_CONSTANT)
                } else {
                    ty.is_none().then_some("Its type is not known: add the terminal from the edge of the frame")
                };
                let button = ui.add_enabled(why.is_none(), egui::Button::new(text));
                let button = if let Some(why) = why { button.on_disabled_hover_text(why) } else { button };
                if button.clicked() {
                    make = true;
                    ui.close();
                }
            }
            // An input of the node that takes a constant (notation 2.6), with its key: Enter opens the field, unless the
            // input is wired, where Enter selects its wire.
            if let Some((port, found)) = context_port
                .and_then(|port| Some((port, frame.drawing.ports.get(port)?)))
                .filter(|(_, found)| found.placed == Some(placed) && fields::takes_constant(&frame.drawing, found))
            {
                if fields::opens_field(&frame.drawing, found) {
                    let mut button = egui::Button::new("Constant…");
                    if found.holds != labcraft_diagram::Holds::Wire {
                        button = button.shortcut_text("Enter");
                    }
                    if ui.add(button).clicked() {
                        constant = Some(port);
                        ui.close();
                    }
                }
                // Also on a constant too long for a field.
                // On a value of a variadic parameter or an element of an array, Delete removes the value itself.
                let key = if value_port.is_some() { "" } else { "Delete" };
                if matches!(found.holds, labcraft_diagram::Holds::Constant(_))
                    && ui.add(egui::Button::new("Remove the constant").shortcut_text(key)).clicked()
                {
                    clear = Some((found.name.clone(), fields::arm_of(found)));
                    ui.close();
                }
                if let Some(detached) = lifting::detached(&frame.drawing, port)
                    && ui.button("Detach the constant").clicked()
                {
                    moved = Some(detached);
                    ui.close();
                }
            }
            if let Some(attached) = lifting::attached(&frame.drawing, placed) {
                let why = attached.as_ref().err().cloned();
                let button = ui.add_enabled(why.is_none(), egui::Button::new("Attach to its input"));
                let button = if let Some(why) = why { button.on_disabled_hover_text(why) } else { button };
                if button.clicked() {
                    moved = attached.ok();
                    ui.close();
                }
            }
            // A construction of constants, folded or drawn as its block (notation 3.1).
            if let Some(folded) = folded
                && ui.button(if folded { "Unfold" } else { "Fold" }).clicked()
            {
                unfold = Some(folded);
                ui.close();
            }
        });
        if let (Some(field), Some(port)) = (take, struct_port) {
            self.take_field(&frame.drawing, port, field);
        }
        if let Some(found) = element_input.filter(|_| name_element || clear_element) {
            if clear_element && let Some(to) = frame.drawing.element_inputs.get(found).map(|found| found.to.clone()) {
                input.intents.push(Intent::SetElement { to, element: None });
            }
            if name_element {
                self.open_naming(&frame.drawing, found, None);
            }
            self.context = None;
        }
        if remove_value && let Some((name, label)) = value_port.and_then(|port| values::remove_one(&frame.drawing, port)) {
            input.intents.push(Intent::Values { to: String::new(), add: 0, remove: vec![name], label });
            self.context = None;
        }
        if make && let Some(intent) = context_port.and_then(|port| signature::make(&frame.drawing, port)) {
            input.intents.push(intent);
            self.context = None;
        }
        if let Some(port) = constant {
            self.edit_input(frame, port, &mut input.intents);
            self.context = None;
        }
        if let Some((to, arm)) = clear {
            input.intents.push(Intent::ClearConstant { to, arm });
            self.context = None;
        }
        if let Some(moved) = moved {
            input.intents.push(moved);
            self.context = None;
        }
        match part {
            Some(parts::Chosen::AddArm) => {
                input.intents.extend(self.add_arm(&frame.drawing, placed, &|tab| frame.tab_shown(tab)));
                self.context = None;
            }
            Some(parts::Chosen::Field(kind, text)) => {
                self.edit_part(placed, kind, text);
                self.context = None;
            }
            Some(parts::Chosen::Intent(intent)) => {
                input.intents.push(intent);
                self.context = None;
            }
            None => {}
        }
        if let Some(kind) = surround {
            input.intents.push(Intent::Surround { kind, nodes: around.clone() });
            self.context = None;
        }
        if extract {
            input.intents.push(Intent::Extract { nodes: around });
            self.context = None;
        }
        if unsize {
            input.intents.push(Intent::Resize { structure: Some(name.clone()), size: None });
            self.context = None;
        }
        if open {
            input.intents.push(Intent::Open { function: opens });
            self.context = None;
        }
        if reset {
            input.intents.push(Intent::ResetBlock { file: callee });
            self.context = None;
        }
        if let Some(unfold) = unfold {
            input.unfold = frame.drawing.placed.get(placed).map(|found| (found.key.clone(), unfold));
            self.context = None;
        }
        if pick_types {
            input.intents.push(Intent::PickTypes { node: name.clone(), variables: generics });
            self.context = None;
        }
        if pick_unit {
            input.intents.push(Intent::PickUnit { node: name.clone() });
            self.context = None;
        }
        if untype {
            input.intents.push(Intent::SetTypes { node: name.clone(), types: Vec::new() });
            self.context = None;
        }
        if arrange {
            input.intents.push(Intent::Arrange(Selection { nodes: vec![name], ..Selection::default() }));
            self.context = None;
        }
        if label {
            self.edit_label(placed);
            self.context = None;
        }
    }

    /// The menu of a terminal of the frame of the function (notation 2.4): "Rename", "Type…", "Default…" for an input,
    /// "Make required" for an input that has a default (#792), "Remove", and "Add input", "Add output".
    fn terminal_menu(&mut self, response: &Response, frame: &Frame, port: usize, input: &mut Input) {
        let Some(found) = frame.drawing.ports.get(port) else { return };
        let Some(terminal) = signature::frame_terminal(found) else { return };
        let is_input = !found.input;
        let fixed = found.fixed;
        let caption = found.caption.clone();
        let optional = is_input && !signature::default_at(&frame.drawing, port).is_empty();
        let mut chosen: Option<&'static str> = None;
        let fields = paths::of_value(&frame.drawing, port);
        let mut take = None;
        response.context_menu(|ui| {
            take = take_a_field(ui, &frame.drawing, fields);
            if fixed && ui.button("Remove the fixed position").clicked() {
                chosen = Some("unfix");
                ui.close();
            }
            let entries = [("rename", true), ("type", true), ("default", is_input), ("required", optional), ("remove", true)];
            for (entry, shown) in entries {
                let label = match entry {
                    "rename" => "Rename",
                    "type" => "Type…",
                    "default" => "Default…",
                    "required" => "Make required",
                    _ => "Remove",
                };
                if shown && ui.button(label).clicked() {
                    chosen = Some(entry);
                    ui.close();
                }
            }
            ui.separator();
            if ui.button("Add input").clicked() {
                chosen = Some("add input");
                ui.close();
            }
            if ui.button("Add output").clicked() {
                chosen = Some("add output");
                ui.close();
            }
        });
        if let Some(field) = take {
            self.take_field(&frame.drawing, port, field);
        }
        let Some(chosen) = chosen else { return };
        self.terminal_context = None;
        let at = signature::field_by(&frame.drawing, port);
        match chosen {
            "rename" => {
                self.edit_terminal(FieldKind::TerminalName { terminal }, caption, at);
            }
            "type" => input.intents.push(Intent::PickType { terminal }),
            "default" => {
                let default = signature::default_at(&frame.drawing, port);
                if signature::default_is_cut(&default) {
                    input.intents.push(Intent::Say(signature::CUT_DEFAULT.to_owned()));
                } else {
                    self.edit_default(&frame.drawing, port, FieldKind::TerminalDefault { terminal }, default, at);
                }
            }
            // Whatever the type of its default, a text too, which its field emptied makes `""` (#778, #792).
            "required" => input.intents.push(Intent::Write { kind: FieldKind::TerminalDefault { terminal }, text: String::new() }),
            "remove" => input.intents.push(Intent::RemoveTerminal { terminal }),
            "unfix" => input.intents.push(Intent::Arrange(Selection { terminals: vec![terminal], ..Selection::default() })),
            "add input" => self.add_terminal(&frame.drawing, true),
            _ => self.add_terminal(&frame.drawing, false),
        }
    }

    /// The field `field` of the value of `port` taken from a context menu (notation 2.7, "A field of a struct"): a wire by
    /// clicks from it, where the menu was opened; the menu closes.
    fn take_field(&mut self, drawing: &Drawing, port: usize, field: labcraft_diagram::FieldOf) {
        self.wiring = Wiring::field(drawing, port, field, self.context_at.unwrap_or_default());
        (self.context, self.wire_context, self.terminal_context) = (None, None, None);
    }

    /// "Add input", "Add output" (notation 2.4): the field of a new terminal, on its edge, where the menu was opened.
    fn add_terminal(&mut self, drawing: &Drawing, input: bool) {
        let y = self.context_at.map_or(0.0, |at| at.y);
        let at = signature::edge_field_at(drawing, input, y);
        self.edit_terminal(FieldKind::AddTerminal { input }, String::new(), at);
    }

    /// A click selects what it is on, Shift or Ctrl with it adds or takes out; a drag on the empty canvas draws a
    /// rectangle that selects the nodes it touches in its frame (notation 2.6).
    fn select_by_pointer(&mut self, response: &Response, frame: &Frame, shown: &Shown, clicked: Option<Pos2>, input: &mut Input) {
        let (ctx, drawing, rect) = (&frame.ctx, &frame.drawing, frame.rect);
        let (zoom, origin) = (self.viewport.zoom, self.viewport.origin);
        // Below it, the nodes are plain rectangles, without the scroll bars of their arrays (notation 7).
        let coarse = zoom < style::factor(style::coarse_zoom());
        let unit_of = |at: Pos2| (origin + (at - rect.min) / zoom).to_pos2();
        let visible = |within: Option<usize>| frame.visible(within);
        let modifiers = ctx.input(|input| input.modifiers);
        // A press takes the keys of the canvas, for those of notation 2.6.
        if response.clicked() || response.drag_started() {
            response.request_focus();
        }
        let reach = (5.0 / zoom).max(WIRE_REACH);
        self.alt_held &= modifiers.alt && self.wiring.is_some();
        let rules = self.rules_with(modifiers.alt);
        // A wire by clicks follows the pointer, and snaps to a terminal near it (notation 2.7); W and Tab lead it until the
        // pointer moves.
        if let Some(wiring) = self.wiring.as_mut().filter(|wiring| wiring.state == wiring::State::Clicks)
            && ctx.input(|input| input.pointer.delta() != Vec2::ZERO)
            && let Some(at) = response.hover_pos()
        {
            wiring.lead(drawing, unit_of(at), zoom, &visible);
            wiring.pointer = true;
        }
        // A drag gives a wire by clicks up: it is a gesture of its own.
        if response.drag_started_by(PointerButton::Primary) {
            self.notch_focus = None;
            if self.wiring_by_clicks() {
                self.wiring = None;
            }
        }
        // The thumb of an enlarged array held: its lines follow the pointer (notation 2.7, "Size").
        if self.arrays.holds() {
            if let Some(at) = response.interact_pointer_pos() {
                self.arrays.drag_to(drawing, unit_of(at).y);
                ctx.request_repaint();
            }
            if !response.dragged_by(PointerButton::Primary) {
                self.arrays.release();
                self.drag = None;
            }
            return;
        }
        if response.drag_started_by(PointerButton::Primary) && frame.offsets.is_none() {
            let from = ctx.input(|input| input.pointer.press_origin()).map(unit_of);
            // The corner of a text or an array enlarges it, its left edge changes its width, and the dot right of a
            // constant written on a terminal draws a wire to a second input, before the terminal near them and the node
            // they are on (notation 2.7).
            if let Some(from) = from {
                let taken = match self.handle_at(frame, from, modifiers) {
                    Some(lifting::Handle::Size(pull, held, area)) => {
                        self.lifting = Some(lifting::Lifting::size_of(pull, held, area, from));
                        true
                    }
                    Some(lifting::Handle::Dot(port, area)) => {
                        self.wiring = Wiring::constant(drawing, port, area, from);
                        self.wiring.is_some()
                    }
                    None => false,
                };
                // The scroll bar of an enlarged array, over its box, but where the corner is: its thumb is taken, its track
                // moves the lines; not at the coarse zoom, which does not draw it.
                let shown_node = |placed: usize| self.grid.shown(placed, &visible);
                let taken = taken || (!coarse && self.arrays.press(drawing, from, &shown_node));
                if taken {
                    self.port_focus = None;
                    self.drag = Some(Drag::Held);
                    return;
                }
                // The text of a call that no wire could bring stays: the drag moves nothing, and says why (notation 2.7).
                let shown_node = |placed: usize| self.grid.shown(placed, &visible);
                if let Some(why) = lifting::stays_under(drawing, from, &visible, &shown_node).filter(|_| !modifiers.alt && !modifiers.command) {
                    input.intents.push(Intent::Say(why.to_owned()));
                    self.drag = Some(Drag::Held);
                    return;
                }
            }
            // A drag of the end of an open wire moves it, or wires it on a terminal that takes it (notation 2.7; decision of
            // the owner, 2026-12-17). A terminal there goes first.
            if let Some(from) = from.filter(|_| !modifiers.alt && !modifiers.command)
                && port_at(drawing, from, (6.0 / zoom).max(5.0), &visible).is_none()
                && let Some((found, true)) = open::find(drawing, &frame.groups, from, (open_end_reach(zoom), 0.0), &visible)
                && let Some(taken) = Wiring::open(drawing, &found, from, wiring::State::Dragging)
            {
                self.wiring = Some(taken);
                self.port_focus = None;
                self.open_focus = None;
                self.drag = Some(Drag::Held);
                return;
            }
            // A drag from a terminal draws a wire; Ctrl with it takes the end of its wire (notation 2.6). Alt with it moves
            // a terminal of a block, or one of the frame of the function along its edge (notation 2.4).
            // The box of a constant written on a terminal goes off it (notation 2.7, "Moving"); the node moves by its body.
            // A press inside the box is on it, whatever terminal the reach of a small zoom finds; just around it, the
            // terminal goes first.
            let pill = from.filter(|_| !modifiers.alt && !modifiers.command).and_then(|from| fields::pill_under(drawing, from, &visible));
            let inside = pill.filter(|(_, capsule)| from.is_some_and(|from| capsule.contains(from)));
            let port = from.filter(|_| inside.is_none()).and_then(|from| port_at(drawing, from, (6.0 / zoom).max(5.0), &visible));
            // The same setting as for a wire (notation 2.6): Shift and Alt when Alt alone is the desktop's.
            let moves_terminal = modifiers.alt && (modifiers.shift || !shown.route_with_shift_alt);
            // A terminal of the frame of the function moves along its edge by its name, the pill of its default, or Alt on
            // its dot; a plain drag on its dot draws a wire, as on any terminal (notation 2.6, #380). It goes before a
            // structure near it.
            let of_the_function = |port: usize| drawing.ports.get(port).is_some_and(|found| found.frame && found.placed.is_none());
            // Its name first: at a small zoom, the reach of its dot covers the name beside it; not a dot of a node there, nor
            // with Ctrl, which takes the end of a wire.
            let slides = from.and_then(|from| {
                let free = inside.is_none() && !modifiers.command && port.is_none_or(of_the_function);
                let by_label = free.then(|| signature::terminal_by_label(drawing, from)).flatten();
                match (by_label, port) {
                    (Some(port), _) => Some((from, port)),
                    (None, Some(port)) if of_the_function(port) => moves_terminal.then_some((from, port)),
                    _ => None,
                }
            });
            if let Some((from, slides)) = slides {
                self.sliding = edge::Sliding::new(drawing, slides, edge::State::Dragging, from.y);
                self.port_focus = None;
                self.drag = Some(Drag::Held);
                return;
            }
            if let (Some(from), Some(port)) = (from, port) {
                if moves_terminal {
                    match blockdrag::BlockDrag::new(drawing, port, from) {
                        Ok(moving) => self.block_drag = Some(moving),
                        Err(why) if !why.is_empty() => input.intents.push(Intent::Say(why)),
                        Err(_) => {}
                    }
                    self.port_focus = None;
                    self.drag = Some(Drag::Held);
                    return;
                }
                self.wiring =
                    if modifiers.command { Wiring::taking(drawing, port, from) } else { Wiring::new(drawing, port, from, wiring::State::Dragging) };
                if self.wiring.is_some() {
                    self.port_focus = None;
                    self.drag = Some(Drag::Held);
                }
            } else if let (Some(from), Some((port, _))) = (from, pill) {
                self.lifting = lifting::Lifting::lift(drawing, port, from);
                if self.lifting.is_some() {
                    self.port_focus = None;
                    self.drag = Some(Drag::Held);
                }
            }
        }
        // A drag on the right edge, the bottom edge or the corner of a structure or of the frame of the function resizes it
        // (notation 2.6).
        if response.drag_started_by(PointerButton::Primary)
            && frame.offsets.is_none()
            && self.wiring.is_none()
            && self.drag.is_none()
            && let Some(from) = ctx.input(|input| input.pointer.press_origin()).map(unit_of)
            && let Some((target, grip)) = grip_under(drawing, &self.index, &frame.groups, from, zoom, &visible)
            && let Some(resizing) = Resizing::new(drawing, target, grip, from)
        {
            self.resizing = Some(resizing);
            self.port_focus = None;
            self.drag = Some(Drag::Held);
        }
        // A drag on the bottom edge of a variadic call or an array adds or removes its values (notation 2.6).
        if response.drag_started_by(PointerButton::Primary)
            && frame.offsets.is_none()
            && self.wiring.is_none()
            && self.drag.is_none()
            && let Some(from) = ctx.input(|input| input.pointer.press_origin()).map(unit_of)
            && let Some(placed) = values_edge_under(drawing, &self.index, &frame.groups, from, zoom, &visible)
            && let Some(growing) = values::Growing::new(drawing, placed, from)
        {
            self.growing = Some(growing);
            self.port_focus = None;
            self.drag = Some(Drag::Held);
        }
        if let Some(growing) = self.growing.as_mut().filter(|growing| growing.state == sizing::State::Dragging) {
            if let Some(at) = response.interact_pointer_pos() {
                growing.set_at(unit_of(at));
                ctx.request_repaint();
            }
            if response.drag_stopped_by(PointerButton::Primary) {
                if growing.changed() {
                    let (to, add, remove) = growing.commands(drawing);
                    let label = growing.said(drawing);
                    growing.state = sizing::State::Asked;
                    input.intents.push(Intent::Values { to, add, remove, label });
                } else {
                    self.growing = None;
                }
                self.drag = None;
            }
            return;
        }
        if self.lifting.as_ref().is_some_and(|lifting| lifting.state == sizing::State::Dragging) {
            if let Some(at) = response.interact_pointer_pos() {
                let pointer = unit_of(at);
                let (_, _, body) = self.frame_body(drawing, &visible, pointer);
                if let Some(lifting) = self.lifting.as_mut() {
                    lifting.set_at(drawing, pointer, body);
                }
                ctx.request_repaint();
            }
            if response.drag_stopped_by(PointerButton::Primary) {
                match self.lifting.as_ref().map(|lifting| lifting.intent(drawing)) {
                    Some(Ok(Some(intent))) => {
                        if let Some(lifting) = self.lifting.as_mut() {
                            lifting.state = sizing::State::Asked;
                        }
                        input.intents.push(intent);
                    }
                    // Refused: the box goes back, and the status bar says why (notation 2.5).
                    Some(Err(why)) => {
                        self.lifting = None;
                        input.intents.push(Intent::Say(why));
                    }
                    _ => self.lifting = None,
                }
                self.drag = None;
            }
            return;
        }
        if let Some(sliding) = self.sliding.as_mut().filter(|sliding| sliding.state == edge::State::Dragging) {
            if let Some(at) = response.interact_pointer_pos() {
                sliding.set_at(unit_of(at).y);
                ctx.request_repaint();
            }
            if response.drag_stopped_by(PointerButton::Primary) {
                if sliding.changed() {
                    sliding.state = edge::State::Asked;
                    input.intents.push(Intent::MoveTerminal { terminal: sliding.terminal.clone(), y: sliding.y });
                } else {
                    self.sliding = None;
                }
                self.drag = None;
            }
            return;
        }
        if let Some(moving) = self.block_drag.as_mut() {
            if let Some(at) = response.interact_pointer_pos() {
                moving.set_at(drawing, unit_of(at));
                ctx.request_repaint();
            }
            if response.drag_stopped_by(PointerButton::Primary) {
                if moving.changed() {
                    let (side, place) = moving.to;
                    input.intents.push(Intent::BlockTerminal {
                        file: moving.file.clone(),
                        terminal: moving.terminal.clone(),
                        side: side.word(),
                        place,
                    });
                }
                self.block_drag = None;
                self.drag = None;
            }
            return;
        }
        if let Some(resizing) = self.resizing.as_mut().filter(|resizing| resizing.state == sizing::State::Dragging) {
            if let Some(at) = response.interact_pointer_pos() {
                resizing.set_at(unit_of(at));
                ctx.request_repaint();
            }
            if response.drag_stopped_by(PointerButton::Primary) {
                let structure = match resizing.target {
                    None => Some(None),
                    Some(placed) => drawing.placed.get(placed).map(|found| found.name.clone()).filter(|name| !name.is_empty()).map(Some),
                };
                match structure.filter(|_| resizing.changed()) {
                    Some(structure) => {
                        resizing.state = sizing::State::Asked;
                        input.intents.push(Intent::Resize { structure, size: Some(resizing.size) });
                    }
                    None => self.resizing = None,
                }
                self.drag = None;
            }
            return;
        }
        // A drag on the line of an open wire moves its segment, as for another wire, its end staying (notation 2.7;
        // decision of the owner, 2026-12-17).
        if response.drag_started_by(PointerButton::Primary)
            && frame.offsets.is_none()
            && self.wiring.is_none()
            && self.drag.is_none()
            && let Some(from) = ctx.input(|input| input.pointer.press_origin()).map(unit_of)
            && let Some((found, false)) = self.open_under(frame, from)
        {
            self.rerouting = Rerouting::grab_open(drawing, found.group, from, reach);
            self.port_focus = None;
            self.drag = Some(Drag::Held);
        }
        // A plain drag from a notch on the edge of a structure draws a wire from the value that enters there, rather than
        // moving the segment that ends there (notation 2.6, #741).
        if response.drag_started_by(PointerButton::Primary)
            && frame.offsets.is_none()
            && self.wiring.is_none()
            && self.drag.is_none()
            && !modifiers.command
            && !modifiers.alt
            && let Some(from) = ctx.input(|input| input.pointer.press_origin()).map(unit_of)
            && let Some(started) = self.wire_from_a_notch(frame, from, wiring::State::Dragging)
        {
            self.wiring = Some(started);
            self.port_focus = None;
            self.drag = Some(Drag::Held);
        }
        // A drag on a wire moves its segment (`wire.route`); with the modifier of the setting, a branch starts at a
        // junction on it. The setting "drag on a wire" on `branch` swaps the two (notation 2.6).
        if response.drag_started_by(PointerButton::Primary)
            && frame.offsets.is_none()
            && self.wiring.is_none()
            && self.drag.is_none()
            && let Some(from) = ctx.input(|input| input.pointer.press_origin()).map(unit_of)
            && let Some(Hit::Wire(group)) = select::hit(drawing, &self.index, &frame.groups, from, reach, &visible)
        {
            let modified = modifiers.alt && (modifiers.shift || !shown.route_with_shift_alt);
            if modified == shown.branch_on_drag {
                self.rerouting = Rerouting::grab(drawing, group, from, reach);
            }
            // A wire whose segment cannot move starts a branch instead.
            if self.rerouting.is_none() {
                self.wiring = Wiring::branch(drawing, group, from, (5.0 / zoom).max(BRANCH_REACH));
                self.alt_held = modifiers.alt && self.wiring.is_some();
            }
            if self.rerouting.is_some() || self.wiring.is_some() {
                self.port_focus = None;
                self.drag = Some(Drag::Held);
            }
        }
        if let Some(rerouting) = self.rerouting.as_mut().filter(|rerouting| rerouting.state == rerouting::State::Dragging) {
            if let Some(at) = response.interact_pointer_pos() {
                rerouting.set_at(drawing, unit_of(at));
                ctx.request_repaint();
            }
            if response.drag_stopped_by(PointerButton::Primary) {
                let routes: Vec<(String, Vec<(i64, i64)>)> = rerouting.routes(drawing).into_iter().map(|(name, _, via)| (name, via)).collect();
                if routes.is_empty() {
                    self.rerouting = None;
                } else {
                    rerouting.state = rerouting::State::Asked;
                    let intent = match &rerouting.open {
                        Some(open) => routes.into_iter().next().map(|(_, via)| Intent::RouteOpen { open: open.clone(), via }),
                        None => Some(Intent::Route(routes)),
                    };
                    input.intents.extend(intent);
                }
                self.drag = None;
            }
            return;
        }
        if let Some(wiring) = self.wiring.as_mut().filter(|wiring| wiring.state == wiring::State::Dragging)
            && let Some(at) = response.interact_pointer_pos()
        {
            wiring.lead(drawing, unit_of(at), zoom, &visible);
            ctx.request_repaint();
        }
        if response.drag_stopped_by(PointerButton::Primary) && self.wiring.as_ref().is_some_and(|wiring| wiring.state == wiring::State::Dragging) {
            self.drop_wire(drawing, rules, input, &visible);
            self.drag = None;
            return;
        }
        if self.wiring.as_ref().is_some_and(|wiring| wiring.state == wiring::State::Dragging) {
            return;
        }
        if response.drag_started_by(PointerButton::Primary) {
            let from = ctx.input(|input| input.pointer.press_origin()).map(unit_of);
            let hit = from.and_then(|from| select::hit(drawing, &self.index, &frame.groups, from, reach, &visible));
            // A drag on a node moves it, or the selection that holds it in its frame (notation 2.6).
            if let (Some(from), Some(Hit::Node(placed))) = (from, hit)
                && frame.offsets.is_none()
                && drawing.placed.get(placed).is_some_and(|found| !found.name.is_empty())
            {
                let mut nodes = self.grabbed(drawing, placed, input);
                // The node held leads the move: it lands on the grid of its frame (notation 2.4).
                if let Some(front) = nodes.iter().position(|&node| node == placed).and_then(|at| nodes.get_mut(..=at)) {
                    front.rotate_right(1);
                }
                self.moving = Some(Moving::new(drawing, nodes, moving::State::Dragging { from }));
            }
            self.drag = match (from, hit) {
                (Some(_), Some(_)) => Some(Drag::Held),
                // On the empty canvas: with the setting, a drag pans and Shift with it selects, only Ctrl then adding.
                (Some(_), None) if shown.drag_pans && !modifiers.shift => Some(Drag::Pan),
                (Some(from), None) if frame.offsets.is_none() => {
                    Some(Drag::Rectangle { from, to: from, adding: modifiers.command || (modifiers.shift && !shown.drag_pans) })
                }
                _ => None,
            };
        }
        if let Some(Drag::Rectangle { to, .. }) = &mut self.drag
            && let Some(at) = response.interact_pointer_pos()
        {
            *to = unit_of(at);
        }
        if let Some(moving) = &mut self.moving
            && let moving::State::Dragging { from } = moving.state
            && let Some(at) = response.interact_pointer_pos()
        {
            // Over another frame, the drop moves the nodes into it; Shift keeps them in theirs, and the setting swaps the
            // two (notation 2.4).
            let pointer = unit_of(at);
            // A named constant brought within a step of the place it would have on its terminal goes there (notation
            // 2.7, "Moving").
            let moved = pointer - from;
            if !moving.try_home(drawing, moved, &visible) {
                let entering = if modifiers.shift == shown.stay_between_frames {
                    frames::entered(drawing, &self.index, &moving.nodes, pointer, &visible)
                } else {
                    None
                };
                moving.enter(drawing, entering, pointer);
                moving.set_by(drawing, moving::snapped(moved));
            }
            ctx.request_repaint();
        }
        if response.drag_stopped_by(PointerButton::Primary)
            && let Some(moving) = self.moving.as_mut().filter(|moving| matches!(moving.state, moving::State::Dragging { .. }))
        {
            // Where the first node lands in the frame it enters, before the frame is let go.
            let at = moving.landed(drawing);
            match (moving.put_back(drawing), moving.entering.take()) {
                (Some(put_back), _) => {
                    moving.state = moving::State::Asked;
                    input.intents.push(put_back);
                }
                (None, Some(entering)) => match entering.verdict {
                    Reframing::Takes { leaving } => {
                        moving.state = moving::State::Asked;
                        let nodes = names_of(drawing, &moving.nodes);
                        let through = leaving_through(drawing, &leaving, modifiers.alt);
                        input.intents.push(Intent::Reframe { nodes, within: entering.frame, at, through });
                    }
                    // Refused: the nodes go back, and the status bar says why (notation 2.5).
                    Reframing::Refused(refusal) => {
                        self.moving = None;
                        input.intents.push(Intent::Say(refusal.message));
                    }
                },
                (None, None) => {
                    moving.state = moving::State::Asked;
                    let (nodes, by) = (moving.nodes.clone(), moving.by);
                    let asked = self.move_intent(drawing, &nodes, by);
                    input.intents.extend(asked);
                }
            }
        }
        if response.drag_stopped_by(PointerButton::Primary) {
            if let Some(Drag::Rectangle { from, to, adding }) = self.drag.take() {
                let mut found = if adding { self.asked_found.clone().unwrap_or_else(|| self.found.clone()) } else { Found::default() };
                found.nodes.extend(select::rectangle(drawing, &self.index, from, to, &visible));
                if !adding {
                    self.pinned = None;
                    self.port_focus = None;
                }
                input.intents.push(Intent::Select(self.index.name(drawing, &found)));
                self.ask(found);
            }
            self.drag = None;
        }
        let Some(at) = clicked else { return };
        let adding = modifiers.shift || modifiers.command;
        // A wire by clicks takes the click: a bend, its end, or nothing, and why (notation 2.7).
        if self.wiring_by_clicks() {
            // On the end of the open wire that it took up once selected, it gives it up, as on the terminal of another wire.
            if self.open_focus.is_some() && self.just_started(frame, at) {
                self.wiring = None;
                return;
            }
            self.click_with_wire(frame, at, rules, input);
            return;
        }
        // Another click forgets the focus that the last one was to give, and the open wire or the notch selected.
        self.focus_after = None;
        let open_before = self.open_focus.take();
        let notch_before = self.notch_focus.take();
        // Alt and a click on a wire start a branch, as Alt and a drag do (notation 2.7).
        if modifiers.alt
            && (modifiers.shift || !shown.route_with_shift_alt)
            && frame.offsets.is_none()
            && let Some(Hit::Wire(group)) = select::hit(drawing, &self.index, &frame.groups, at, reach, &visible)
            && let Some(mut branch) = Wiring::branch(drawing, group, at, (5.0 / zoom).max(BRANCH_REACH))
        {
            branch.state = wiring::State::Clicks;
            self.wiring = Some(branch);
            return;
        }
        let shown_node = |placed: usize| self.grid.shown(placed, &visible);
        // A click on the track of an enlarged array that scrolls moves its lines a box toward it, and selects nothing.
        if frame.offsets.is_none() && !coarse && self.arrays.press(drawing, at, &shown_node) {
            ctx.request_repaint();
            return;
        }
        // The `+` under an enlarged array opens the field of a new element (notation 2.7, "Size").
        // Not over what the canvas draws there: a node, a wire, a terminal under the `+` takes the click.
        if !adding
            && frame.offsets.is_none()
            && let Some((placed, _)) = lifting::plus_under(drawing, at, &shown_node)
            && select::hit(drawing, &self.index, &frame.groups, at, reach, &visible).is_none_or(|hit| hit == Hit::Node(placed))
        {
            self.open_add_element(drawing, placed, &mut input.intents);
            return;
        }
        // A click on the box of an inline constant gives its terminal the focus, as the keys do: Delete removes it, Enter
        // opens its field; a double-click edits it (notation 2.6, 2.7; decisions of the owner, 2026-12-17).
        if !adding
            && frame.offsets.is_none()
            && let Some((port, _)) = fields::constant_under(drawing, at, &visible)
        {
            self.focus_terminal(port, input);
            return;
        }
        // A click on the pill of a field opens the list of the fields again: the one chosen replaces it, the route kept
        // (notation 2.7, "A field of a struct").
        if !adding
            && frame.offsets.is_none()
            && let Some(port) = paths::pill_under(drawing, at, &visible)
        {
            match paths::of_pill(drawing, port) {
                Ok(intent) => input.intents.push(intent),
                Err(why) => input.intents.push(Intent::Say(why)),
            }
            return;
        }
        // A click on the end of an open wire takes it up again, its bends kept, or selects it, as on a terminal; on its line, it
        // selects it (notation 2.7; decisions of the owner, 2026-12-17 and 2026-12-20). A terminal there goes first.
        if !adding
            && frame.offsets.is_none()
            && terminal_near(drawing, at, zoom, &visible).is_none()
            && let Some((found, end)) = self.open_under(frame, at)
        {
            let again = open_before.as_ref().is_some_and(|before| before.end == found.end);
            match (end && shown.click_terminal.wires(again)).then(|| Wiring::open(drawing, &found, at, wiring::State::Clicks)).flatten() {
                // Given up, it is selected as it was.
                Some(taken) => {
                    (self.wiring, self.open_focus) = (Some(taken), open_before.filter(|_| shown.click_terminal == ClickTerminal::SelectThenWire))
                }
                None => self.focus_open(found, input),
            }
            return;
        }
        // A click on a terminal selects it, and a click on it once selected starts a wire, from an output or back from an
        // input; the setting "click on a terminal" says whether the first does both, or none does (notation 2.6, 2.7; decision
        // of the owner, 2026-12-20). A terminal of a node takes the focus, as the box of its constant gives it, so that Delete
        // empties it; one of the frame of the function is selected, by its dot or its name.
        // On `wire`, a terminal inside a structure and a notch start the wire and leave the selection to what is under them.
        let alone = shown.click_terminal != ClickTerminal::Wire;
        let terminal = terminal_near(drawing, at, zoom, &visible).filter(|_| !adding && frame.offsets.is_none());
        let mut of_the_function = None;
        if let Some((port, found)) = terminal.and_then(|port| Some((port, drawing.ports.get(port)?))) {
            if shown.click_terminal.wires(self.terminal_selected(drawing, port)) {
                self.wiring = Wiring::new(drawing, port, at, wiring::State::Clicks);
            }
            if found.placed.is_some() && (alone || (self.wiring.is_some() && !found.frame)) {
                self.focus_terminal(port, input);
                return;
            }
            of_the_function = signature::frame_terminal(found).filter(|_| alone).and_then(|name| self.index.terminal(&name));
        } else if !adding
            && frame.offsets.is_none()
            && let Some((_, notch)) = self.notch_under(frame, at)
        {
            // A notch stands for the value that enters there. It is selected alone, so that Delete takes neither the structure
            // nor the wire under it.
            if shown.click_terminal.wires(is_port(drawing, notch_before, notch)) {
                self.wiring = self.wire_from_a_notch(frame, at, wiring::State::Clicks);
            }
            if alone {
                self.port_focus = None;
                self.notch_focus = drawing.ports.iter().position(|port| std::ptr::eq(port, notch));
                self.unselect(input);
                return;
            }
        }
        self.port_focus = None;
        let hit = of_the_function.or_else(|| select::hit(drawing, &self.index, &frame.groups, at, reach, &visible));
        let base = self.asked_found.clone().unwrap_or_else(|| self.found.clone());
        let branch = match hit {
            Some(Hit::Wire(group)) => branch_at(drawing, group, at, reach),
            _ => None,
        };
        let found = select::click(drawing, &base, hit, branch, adding);
        self.pinned = match hit {
            Some(Hit::Wire(group)) if select::holds(&found, Hit::Wire(group)) => Some((group, at)),
            _ if adding => self.pinned.filter(|(group, _)| found.groups.contains(group)),
            _ => None,
        };
        input.intents.push(Intent::Select(self.index.name(drawing, &found)));
        self.ask(found);
    }

    /// The selection asked of the host, held until it shows one.
    fn ask(&mut self, found: Found) {
        self.painter.forget_wires();
        self.asked_found = Some(found);
    }

    /// A wire from the notch under `at` (notation 2.6), shown from there.
    fn wire_from_a_notch(&self, frame: &Frame, at: Pos2, state: wiring::State) -> Option<Wiring> {
        let (value, notch) = self.notch_under(frame, at)?;
        Wiring::new(&frame.drawing, value, at, state).map(|wiring| Wiring { start: Some(wiring::centre(notch)), ..wiring })
    }

    /// The notch under `at` and the terminal of its value; none on a terminal, or on a node beside the structure, which the
    /// reach of a small zoom covers.
    fn notch_under<'f>(&self, frame: &'f Frame, at: Pos2) -> Option<(usize, &'f labcraft_diagram::Port)> {
        let (drawing, zoom) = (&frame.drawing, self.viewport.zoom);
        let visible = |within: Option<usize>| frame.visible(within);
        if terminal_near(drawing, at, zoom, &visible).is_some() {
            return None;
        }
        let found = wiring::notch_near(drawing, at, (6.0 / zoom).max(5.0), &visible)?;
        let hit = select::hit(drawing, &self.index, &frame.groups, at, (5.0 / zoom).max(WIRE_REACH), &visible);
        (!matches!(hit, Some(Hit::Node(node)) if found.1.placed != Some(node))).then_some(found)
    }

    /// The open wire under `at` as a press takes it (notation 2.7): its end as a terminal, before a node it lies on; its
    /// line as another wire, after a node (2.6).
    fn open_under(&self, frame: &Frame, at: Pos2) -> Option<(open::Open, bool)> {
        let (drawing, zoom) = (&frame.drawing, self.viewport.zoom);
        let visible = |within: Option<usize>| frame.visible(within);
        let reach = (5.0 / zoom).max(WIRE_REACH);
        let found = open::find(drawing, &frame.groups, at, (open_end_reach(zoom), reach), &visible)?;
        let on_node = matches!(select::hit(drawing, &self.index, &frame.groups, at, reach, &visible), Some(Hit::Node(_)));
        (found.1 || !on_node).then_some(found)
    }

    /// The open wire `found` is selected (notation 2.7): what was selected goes, as for a terminal in focus.
    fn focus_open(&mut self, found: open::Open, input: &mut Input) {
        self.port_focus = None;
        self.open_focus = Some(found);
        self.unselect(input);
    }

    /// Nothing that the host holds is selected: what was goes.
    fn unselect(&mut self, input: &mut Input) {
        self.pinned = None;
        if !self.asked_found.as_ref().unwrap_or(&self.found).is_empty() {
            input.intents.push(Intent::Select(Selection::default()));
            self.ask(Found::default());
        }
    }

    /// Whether the terminal `port` is selected alone (notation 2.6): in focus, by a click or by the keys; of the frame of the
    /// function, held by the selection. The two terminals at one point of a structure count as one: they show one ring.
    fn terminal_selected(&self, drawing: &Drawing, port: usize) -> bool {
        self.port_focus.is_some_and(|focus| wiring::at_one_point(drawing, focus, port)) || self.selected_frame_terminal(drawing) == Some(port)
    }

    /// The terminal `port` of a node takes the focus, as the keys give it: what was selected, or asked for, goes, and the
    /// focus stays once the host has the new selection.
    fn focus_terminal(&mut self, port: usize, input: &mut Input) {
        self.port_focus = Some(port);
        // The answer of the host to an empty selection, asked for here or by the click before, takes the focus away.
        let pending = !self.found.is_empty() || self.asked_found.as_ref().is_some_and(|asked| !asked.is_empty());
        self.focus_after = pending.then_some(port);
        self.unselect(input);
    }

    /// Whether `at` is where the wire by clicks starts: on its notch, or on its terminal or the one that faces it.
    fn on_start(&self, frame: &Frame, at: Pos2) -> bool {
        let (drawing, zoom) = (&frame.drawing, self.viewport.zoom);
        let Some(wiring) = &self.wiring else { return false };
        match wiring.start {
            Some(notch) => notch.distance(at) <= (6.0 / zoom).max(5.0),
            None => {
                terminal_near(drawing, at, zoom, &|within| frame.visible(within)).is_some_and(|near| wiring::at_one_point(drawing, near, wiring.from))
            }
        }
    }

    /// Whether `at` is where the click before started the wire by clicks: where it starts, or the end of the open wire that it
    /// took up.
    fn just_started(&self, frame: &Frame, at: Pos2) -> bool {
        let Some(wiring) = self.wiring.as_ref().filter(|wiring| !wiring.bent) else { return false };
        match &wiring.open {
            Some(open) => open::end_on_canvas(&frame.drawing, open).distance(at) <= open_end_reach(self.viewport.zoom),
            None => self.on_start(frame, at),
        }
    }

    /// A click while a wire by clicks is under way (notation 2.7): on the terminal it starts from, it gives the wire up; on
    /// a terminal that takes it, it ends it as a drop does; on one that refuses it, it says why and the wire goes on; on an
    /// edge that takes it (a `collect`, an output of an arm, an input or an output of the function), as a drop there; on the
    /// empty canvas, a bend on the grid of 8 of the frame under it; on a node or a wire, nothing, and why (decision of the
    /// owner, 2026-12-17).
    fn click_with_wire(&mut self, frame: &Frame, at: Pos2, rules: Rules, input: &mut Input) {
        let (drawing, zoom) = (&frame.drawing, self.viewport.zoom);
        let visible = |within: Option<usize>| frame.visible(within);
        let Some(plain) = self.wiring.as_ref().map(|wiring| wiring.branch.is_none()) else { return };
        if plain && self.on_start(frame, at) {
            self.wiring = None;
            return;
        }
        // A node, a wire, or a terminal that is no end of this wire.
        let on_something = select::hit(drawing, &self.index, &frame.groups, at, (5.0 / zoom).max(WIRE_REACH), &visible).is_some()
            || terminal_near(drawing, at, zoom, &visible).is_some();
        let (_, via, body) = self.frame_body(drawing, &visible, at);
        let Some(wiring) = self.wiring.as_mut() else { return };
        wiring.lead(drawing, at, zoom, &visible);
        let from = wiring.from;
        wiring.bent = false;
        if let Some(over) = wiring.over {
            match wiring.drop_on(drawing, over, rules) {
                Some(wiring::Drop::Refused(refusal)) => input.intents.push(Intent::Say(refusal.message)),
                Some(wiring::Drop::Wire { .. } | wiring::Drop::Field { .. }) => self.drop_wire(drawing, rules, input, &visible),
                None => {}
            }
            return;
        }
        // An edge that takes it: what `drop_wire` does there (the edges of a structure, its `until`, the frame of the function).
        let reach = (6.0 / zoom).max(4.0);
        // An open wire taken up ends on a terminal: the part that an edge adds has a name that the command gives.
        let on_edge = wiring.taken == wiring::Taken::Nothing
            && plain
            && wiring.open.is_none()
            && (drawing.ports.get(from).is_some_and(|port| parts::edge_drop(drawing, port, at, reach, rules.alt, &visible).is_some())
                || signature::makeable(drawing, from).is_some_and(|(side, _)| signature::function_edge(drawing, at, reach) == Some(side)));
        if on_edge {
            // A part that the edge adds has a name that the command gives: no route names the wire yet.
            let left_out = wiring.bends.len();
            self.drop_wire(drawing, rules, input, &visible);
            if left_out > 0 {
                input.intents.push(Intent::Say(bends_left_out(left_out)));
            }
        } else if on_something {
            input.intents.push(Intent::Say("A bend goes on the empty canvas: a click on a terminal ends the wire".to_owned()));
        } else {
            wiring.bend(drawing, body, via);
            wiring.bent = true;
        }
    }

    /// A double-click at `screen` on the empty canvas, a wire by clicks under way (notation 2.7, "An open wire"): from an
    /// output, the wire is left open there, its bends kept, the first click of the two adding none; outside the frame of
    /// its value it is refused, and the wire goes on. From an input, the list of what gives its value opens, the bends kept.
    /// Whether it took the double-click: not over a node, a wire or a terminal.
    fn double_with_wire(&mut self, frame: &Frame, shown: &Shown, screen: Pos2, input: &mut Input) -> bool {
        let (drawing, zoom) = (&frame.drawing, self.viewport.zoom);
        let visible = |within: Option<usize>| frame.visible(within);
        let at = (self.viewport.origin + (screen - frame.rect.min) / zoom).to_pos2();
        let reach = (5.0 / zoom).max(WIRE_REACH);
        if select::hit(drawing, &self.index, &frame.groups, at, reach, &visible).is_some() || terminal_near(drawing, at, zoom, &visible).is_some() {
            return false;
        }
        let (_, via, body) = self.frame_body(drawing, &visible, at);
        let Some(wiring) = self.wiring.as_mut() else { return false };
        if wiring.bent {
            wiring.bends.pop();
            wiring.bent = false;
        }
        wiring.at = at;
        if drawing.ports.get(wiring.from).is_some_and(|port| port.input) {
            if let Some(quick) = self.quick_insert(shown, false, Some(screen)) {
                input.intents.push(Intent::QuickInsert(Box::new(quick)));
            }
            return true;
        }
        match wiring.leave(drawing, body, via) {
            // Left where it was: nothing to write.
            Ok((leave, _)) if leave.moved.as_ref().is_some_and(|moved| moved.at == leave.at) => self.wiring = None,
            Ok((leave, left_out)) => {
                if left_out > 0 {
                    input.intents.push(Intent::Say(bends_left_out(left_out)));
                }
                input.intents.push(Intent::Leave(leave));
                wiring.state = wiring::State::Asked;
            }
            Err(reason) => input.intents.push(Intent::Say(reason)),
        }
        true
    }

    /// The drop of the wire being drawn: on a terminal that takes it, the wire; on one that refuses it, nothing, and why;
    /// on the empty canvas, quick insertion (notation 2.6).
    fn drop_wire(&mut self, drawing: &Drawing, rules: Rules, input: &mut Input, visible: &dyn Fn(Option<usize>) -> bool) {
        let Some(mut wiring) = self.wiring.take() else { return };
        // The end of an open wire dropped where no terminal takes it moves there, its bends kept (notation 2.7); outside the
        // frame of its value, it stays, and the status bar says why.
        if wiring.over.is_none() && wiring.open.is_some() {
            let reach = (5.0 / self.viewport.zoom).max(WIRE_REACH);
            let all: Vec<usize> = (0..drawing.groups.len()).collect();
            if select::hit(drawing, &self.index, &all, wiring.at, reach, visible).is_some() {
                input.intents.push(Intent::Say("An open wire ends on the empty canvas, or on a terminal that takes it".to_owned()));
                return;
            }
            let (_, via, body) = self.frame_body(drawing, visible, wiring.at);
            match wiring.leave(drawing, body, via) {
                Ok((leave, _)) if leave.moved.as_ref().is_some_and(|moved| moved.at == leave.at) => {}
                Ok((leave, _)) => {
                    input.intents.push(Intent::Leave(leave));
                    wiring.state = wiring::State::Asked;
                    self.wiring = Some(wiring);
                }
                Err(reason) => input.intents.push(Intent::Say(reason)),
            }
            return;
        }
        let Some(over) = wiring.over else {
            // On the edge of a loop: a `collect` (a `last` with Alt), or a clause of a `for` (notation 2.6).
            let reach = (6.0 / self.viewport.zoom).max(4.0);
            // From a terminal of a node that holds nothing, on the edge of the frame of the function of its side: an input
            // or an output of the function (notation 2.4).
            if wiring.taken == wiring::Taken::Nothing
                && wiring.branch.is_none()
                && let Some((input_side, _)) = signature::makeable(drawing, wiring.from)
                && signature::function_edge(drawing, wiring.at, reach) == Some(input_side)
            {
                match signature::make(drawing, wiring.from) {
                    Some(intent) => input.intents.push(intent),
                    None => input.intents.push(Intent::Say("Its type is not known: add the terminal from the edge of the frame".to_owned())),
                }
                return;
            }
            if wiring.taken == wiring::Taken::Nothing
                && wiring.branch.is_none()
                && let Some(port) = drawing.ports.get(wiring.from)
                && let Some(intent) = parts::edge_drop(drawing, port, wiring.at, reach, rules.alt, visible)
            {
                input.intents.push(intent);
                return;
            }
            // Ctrl and a drag keeps the value of the wire: it adds no part to a structure, and says why.
            if matches!(wiring.taken, wiring::Taken::Input(_))
                && let Some(port) = drawing.ports.get(wiring.from)
                && let Some(Intent::AddYield { .. }) = parts::edge_drop(drawing, port, wiring.at, reach, rules.alt, visible)
            {
                input.intents.push(Intent::Say("Ctrl and a drag does not add an output to a structure: draw a new wire from the value".to_owned()));
                return;
            }
            // Ctrl and a drag that ends nowhere leaves the wire as it was.
            if wiring.taken == wiring::Taken::Nothing
                && let Some(port) = drawing.ports.get(wiring.from)
                && let Some(wanted) = insertion::Wanted::of_port(drawing, wiring.from)
            {
                let replace = port.input && matches!(port.holds, labcraft_diagram::Holds::Wire | labcraft_diagram::Holds::Constant(_));
                let arm = fields::arm_of(port);
                let source = Source::Terminal { name: port.name.clone(), arm, wanted, replace };
                let (_, at, body) = self.frame_body(drawing, visible, wiring.at);
                let leave = wiring.leave(drawing, body, at).ok().map(|(leave, _)| leave);
                input.intents.push(Intent::QuickInsert(Box::new(Quick { source, leave, ..self.quick_at(drawing, visible, wiring.at, false) })));
            }
            return;
        };
        match wiring.drop_on(drawing, over, rules) {
            Some(wiring::Drop::Wire { replace, accept_mismatch, through }) => {
                // Bends in a frame that the wire does not cross, or past a loop it leaves, are left out, and said (decision of
                // the owner, 2026-12-17).
                let left_out = wiring.routes(drawing, over, &through).1;
                let Some(intent) = wiring.intent(drawing, over, replace, accept_mismatch, through) else { return };
                if left_out > 0 {
                    input.intents.push(Intent::Say(bends_left_out(left_out)));
                }
                // The old wire retracts, visibly (notation 2.4).
                let target = if drawing.ports.get(over).is_some_and(|port| port.input) { Some(over) } else { Some(wiring.from) };
                self.retract = target.filter(|_| replace && !self.reduced_motion).and_then(|target| {
                    drawing.ports.get(target).filter(|port| port.holds == labcraft_diagram::Holds::Wire)?;
                    Retract::of(drawing, target)
                });
                input.intents.push(intent);
                wiring.state = wiring::State::Asked;
                self.wiring = Some(wiring);
            }
            // A field of the struct: the one that fits written at once, its route as for the value; several, the list
            // (notation 2.7, "A field of a struct").
            Some(wiring::Drop::Field { replace, offers }) => {
                let Some(intent) = wiring.intent(drawing, over, replace, false, Vec::new()) else { return };
                let mut fitting = offers.iter().filter(|offer| offer.fits());
                if let (Some(only), None) = (fitting.next(), fitting.next()) {
                    input.intents.push(paths::with_field(intent, &only.path));
                    wiring.state = wiring::State::Asked;
                    self.wiring = Some(wiring);
                    return;
                }
                input.intents.push(Intent::ListFields { offers: offers.to_vec(), wire: Box::new(intent), current: String::new() });
            }
            Some(wiring::Drop::Refused(refusal)) => input.intents.push(Intent::Say(refusal.message)),
            None => {}
        }
    }

    /// The nodes that a drag from `placed` moves: the selection in the frame of `placed` when it holds it, otherwise
    /// `placed` alone, which the drag selects (decision of the owner, 2026-11-17).
    fn grabbed(&mut self, drawing: &Drawing, placed: usize, input: &mut Input) -> Vec<usize> {
        let base = self.asked_found.clone().unwrap_or_else(|| self.found.clone());
        let body = drawing.placed.get(placed).map(|found| found.body);
        // A node that no command names cannot be moved: it is left where it is.
        if base.nodes.contains(&placed) {
            return base
                .nodes
                .iter()
                .copied()
                .filter(|&at| drawing.placed.get(at).is_some_and(|found| Some(found.body) == body && !found.name.is_empty()))
                .collect();
        }
        let found = Found::one(Hit::Node(placed));
        self.pinned = None;
        input.intents.push(Intent::Select(self.index.name(drawing, &found)));
        self.ask(found);
        vec![placed]
    }

    /// Ctrl and an arrow moves the selection by a step of the grid, by 64 with Shift; the presses that follow one another
    /// on the same nodes are one move (notation 2.6). The nodes are those of the selection in the frame of the first.
    fn nudge(&mut self, drawing: &Drawing, step: (i64, i64), now: f64, input: &mut Input) {
        if self.moving.as_ref().is_some_and(|moving| moving.state == moving::State::Asked) {
            return;
        }
        let base = self.asked_found.clone().unwrap_or_else(|| self.found.clone());
        let movable: Vec<usize> =
            base.nodes.iter().copied().filter(|&at| drawing.placed.get(at).is_some_and(|found| !found.name.is_empty())).collect();
        let Some(body) = movable.first().and_then(|&first| drawing.placed.get(first)).map(|found| found.body) else { return };
        let nodes: Vec<usize> = movable.into_iter().filter(|&at| drawing.placed.get(at).is_some_and(|found| found.body == body)).collect();
        // A run on other nodes ends first, with its move.
        if self.moving.as_ref().is_some_and(|moving| !moving.moves(&nodes)) {
            input.intents.extend(self.end_run());
            return;
        }
        let moving = match &mut self.moving {
            Some(moving) if moving.moves(&nodes) => moving,
            _ => self.moving.insert(Moving::new(drawing, nodes, moving::State::Keys { last: now })),
        };
        moving.state = moving::State::Keys { last: now };
        let by = (moving.by.0 + step.0, moving.by.1 + step.1);
        moving.set_by(drawing, by);
    }

    /// The terminal of the frame of the function that the selection holds alone, by its port.
    fn selected_frame_terminal(&self, drawing: &Drawing) -> Option<usize> {
        let base = self.asked_found.as_ref().unwrap_or(&self.found);
        if !base.nodes.is_empty() || !base.groups.is_empty() || base.terminals.len() != 1 {
            return None;
        }
        let name = base.terminals.first().and_then(|&hint| drawing.hints.get(hint)).and_then(|hint| hint.selects.clone())?;
        drawing.ports.iter().position(|port| signature::frame_terminal(port).as_deref() == Some(name.as_str()))
    }

    /// Ctrl and Up or Down on a terminal of the frame of the function: to the next free place that way, the presses that
    /// follow one another one move (notation 2.4, 2.6).
    fn slide(&mut self, drawing: &Drawing, port: usize, by: i64, now: f64, input: &mut Input) {
        if self.sliding.as_ref().is_some_and(|sliding| sliding.state == edge::State::Asked) {
            return;
        }
        if self.sliding.as_ref().is_some_and(|sliding| sliding.port != port) {
            input.intents.extend(self.end_run());
            self.sliding = None;
        }
        let sliding = match &mut self.sliding {
            Some(sliding) => sliding,
            None => match edge::Sliding::new(drawing, port, edge::State::Keys { last: now }, 0.0) {
                Some(sliding) => self.sliding.insert(sliding),
                None => return,
            },
        };
        sliding.state = edge::State::Keys { last: now };
        sliding.step(by);
    }

    /// With the focus: Tab and Shift+Tab, the arrows, Enter and Escape move the selection, which is the focus (notation
    /// 2.6). Tab past the last one, or Shift+Tab before the first, leaves the canvas.
    fn select_by_keys(&mut self, ui: &mut Ui, response: &Response, frame: &Frame, input: &mut Input) {
        if !response.has_focus() || self.typing.is_some() {
            return;
        }
        let id = response.id;
        ui.memory_mut(|memory| {
            memory.set_focus_lock_filter(id, egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true });
        });
        let drawing = frame.drawing.clone();
        let drawing = &drawing;
        let visible = |within: Option<usize>| frame.visible(within);
        let asked = input.intents.len();
        self.keys_of_focus(ui, frame, input, &visible);
        // The canvas scrolls to keep the focus in view (notation 2.6).
        if input.intents.len() > asked
            && let Some(Intent::Select(selection)) = input.intents.last()
            && let Some(area) = select::focus_rect(drawing, &self.index.find(drawing, selection))
        {
            let zoom = self.viewport.zoom;
            let seen = Rect::from_min_size(self.viewport.origin.to_pos2(), frame.rect.size() / zoom);
            if !seen.contains_rect(area) {
                self.viewport.origin = (area.center() - seen.size() / 2.0).to_vec2();
            }
        }
    }

    /// The keys of the focus, each a selection asked for.
    fn keys_of_focus(&mut self, ui: &mut Ui, frame: &Frame, input: &mut Input, visible: &dyn Fn(Option<usize>) -> bool) {
        let drawing = &frame.drawing;
        if self.wiring_keys(ui, input, drawing, visible) || self.port_keys(ui, frame, input) {
            return;
        }
        // Exactly these modifiers: Alt or Shift with an arrow is a key of the host (Alt+Left, notation 2.6).
        let pressed = |key: egui::Key, modifiers: egui::Modifiers| {
            ui.input_mut(|input| {
                let at = input.events.iter().position(|event| {
                    matches!(event, egui::Event::Key { key: found, pressed: true, modifiers: with, .. } if *found == key && *with == modifiers)
                });
                at.map(|at| input.events.remove(at)).is_some()
            })
        };
        // What the canvas holds selected, which the host does not know.
        if (self.notch_focus.is_some() || self.open_focus.is_some()) && self.drag.is_none() && pressed(egui::Key::Escape, egui::Modifiers::NONE) {
            (self.notch_focus, self.open_focus) = (None, None);
            return;
        }
        if pressed(egui::Key::Escape, egui::Modifiers::NONE) {
            // A gesture first, then a list open, then up one level, then nothing.
            if self.wiring.as_ref().is_some_and(|wiring| wiring.state == wiring::State::Dragging) {
                self.wiring = None;
                self.drag = Some(Drag::Held);
            } else if self.rerouting.as_ref().is_some_and(|rerouting| rerouting.state == rerouting::State::Dragging) {
                self.rerouting = None;
                self.drag = Some(Drag::Held);
            } else if self.moving.as_ref().is_some_and(|moving| matches!(moving.state, moving::State::Dragging { .. })) {
                self.moving = None;
                self.drag = Some(Drag::Held);
            } else if self.resizing.as_ref().is_some_and(|resizing| resizing.state == sizing::State::Dragging) {
                self.resizing = None;
                self.drag = Some(Drag::Held);
            } else if self.growing.as_ref().is_some_and(|growing| growing.state == sizing::State::Dragging) {
                self.growing = None;
                self.drag = Some(Drag::Held);
            } else if self.lifting.as_ref().is_some_and(|lifting| lifting.state == sizing::State::Dragging) {
                self.lifting = None;
                self.drag = Some(Drag::Held);
            } else if self.sliding.as_ref().is_some_and(|sliding| sliding.state == edge::State::Dragging) {
                self.sliding = None;
                self.drag = Some(Drag::Held);
            } else if self.block_drag.is_some() {
                self.block_drag = None;
                self.drag = Some(Drag::Held);
            } else if matches!(self.drag, Some(Drag::Rectangle { .. })) {
                self.drag = Some(Drag::Held);
            } else if self.list.is_some() {
                self.list = None;
            } else {
                self.pinned = None;
                input.intents.push(Intent::Select(self.index.name(drawing, &select::up(drawing, &self.index, &self.found))));
            }
            return;
        }
        let tab = if pressed(egui::Key::Tab, egui::Modifiers::NONE) {
            Some(true)
        } else if pressed(egui::Key::Tab, egui::Modifiers::SHIFT) {
            Some(false)
        } else {
            None
        };
        if let Some(forward) = tab {
            // Tab leaves the terminals for the next node (notation 2.6).
            self.port_focus = None;
            match select::tab(drawing, &self.index, &self.found, forward, &visible) {
                Some(found) => input.intents.push(Intent::Select(self.index.name(drawing, &found))),
                None => {
                    let direction = if forward { egui::FocusDirection::Next } else { egui::FocusDirection::Previous };
                    ui.memory_mut(|memory| memory.move_focus(direction));
                }
            }
            return;
        }
        // Ctrl and an arrow, Shift with them for 64: Ctrl is the command key of macOS too.
        let moves = [(egui::Key::ArrowLeft, (-1, 0)), (egui::Key::ArrowRight, (1, 0)), (egui::Key::ArrowUp, (0, -1)), (egui::Key::ArrowDown, (0, 1))];
        for (key, (dx, dy)) in moves {
            let found = ui.input_mut(|input| {
                let at = input.events.iter().position(|event| {
                    matches!(event, egui::Event::Key { key: found, pressed: true, modifiers, .. } if *found == key && modifiers.command && !modifiers.alt)
                });
                at.and_then(|at| match input.events.remove(at) {
                    egui::Event::Key { modifiers, .. } => Some(modifiers.shift),
                    _ => None,
                })
            });
            if let Some(big) = found {
                let size = if big { 64 } else { moving::GRID as i64 };
                let now = ui.input(|input| input.time);
                // A terminal of the frame of the function selected alone moves along its edge (notation 2.4).
                if let Some(port) = self.selected_frame_terminal(drawing) {
                    if dy != 0 {
                        self.slide(drawing, port, dy * size, now, input);
                    }
                    return;
                }
                self.nudge(drawing, (dx * size, dy * size), now, input);
                return;
            }
        }
        let arrows = [
            (egui::Key::ArrowLeft, Vec2::new(-1.0, 0.0)),
            (egui::Key::ArrowRight, Vec2::X),
            (egui::Key::ArrowUp, Vec2::new(0.0, -1.0)),
            (egui::Key::ArrowDown, Vec2::Y),
        ];
        for (key, direction) in arrows {
            if pressed(key, egui::Modifiers::NONE) {
                if let Some(found) = select::arrow(drawing, &self.index, &self.found, direction, &visible) {
                    input.intents.push(Intent::Select(self.index.name(drawing, &found)));
                }
                return;
            }
        }
        if pressed(egui::Key::Enter, egui::Modifiers::NONE) {
            if let Some(found) = select::enter(drawing, &self.index, &self.found, &visible) {
                input.intents.push(Intent::Select(self.index.name(drawing, &found)));
            } else if let (Some(&placed), 1) = (self.found.nodes.first(), self.found.nodes.len()) {
                // A node that is not a structure: its terminals, the inputs first (notation 2.6).
                self.port_focus = node_ports(drawing, placed).first().copied();
            }
        }
    }

    /// The keys of a wire drawn from the keyboard (notation 2.6): Tab and Shift+Tab go through the terminals that would
    /// take it, Enter wires it, Escape cancels, Space opens quick insertion. Whether a key was used.
    fn wiring_keys(&mut self, ui: &mut Ui, input: &mut Input, drawing: &Drawing, visible: &dyn Fn(Option<usize>) -> bool) -> bool {
        if !self.wiring.as_ref().is_some_and(|wiring| wiring.state == wiring::State::Clicks) {
            return false;
        }
        let alt = ui.input(|input| input.modifiers.alt);
        let rules = Rules { alt, ..self.rules };
        let take = |key: egui::Key, shift: bool| {
            ui.input_mut(|input| {
                let at = input.events.iter().position(|event| {
                    matches!(event, egui::Event::Key { key: found, pressed: true, modifiers, .. } if *found == key && modifiers.shift == shift && !modifiers.command)
                });
                at.map(|at| input.events.remove(at)).is_some()
            })
        };
        if take(egui::Key::Escape, false) {
            self.wiring = None;
            return true;
        }
        // Enter on a terminal just clicked, a wire started with no bend and no terminal under it: what Enter does on a
        // terminal in focus (notation 2.6), the wire given up.
        let enter = ui.input(|input| {
            input.events.iter().any(|event| matches!(event, egui::Event::Key { key: egui::Key::Enter, pressed: true, modifiers, .. } if !modifiers.shift && !modifiers.command))
        });
        if enter && self.wiring.as_ref().is_some_and(|wiring| wiring.over.is_none() && wiring.bends.is_empty() && wiring.branch.is_none()) {
            self.wiring = None;
            return false;
        }
        if take(egui::Key::Enter, false) {
            if self.wiring.as_ref().is_some_and(|wiring| wiring.over.is_none()) {
                input.intents.push(Intent::Say("No terminal takes this wire".to_owned()));
            } else {
                self.drop_wire(drawing, rules, input, visible);
            }
            return true;
        }
        let forward = if take(egui::Key::Tab, false) {
            Some(true)
        } else if take(egui::Key::Tab, true) {
            Some(false)
        } else {
            None
        };
        if let (Some(forward), Some(wiring)) = (forward, self.wiring.as_mut()) {
            let takers = wiring.takers(drawing, rules, visible);
            let at = wiring.over.and_then(|over| takers.iter().position(|&found| found == over));
            let next = match (at, forward) {
                (Some(at), true) => takers.get(at + 1).or_else(|| takers.first()),
                (Some(at), false) => at.checked_sub(1).and_then(|before| takers.get(before)).or_else(|| takers.last()),
                (None, true) => takers.first(),
                (None, false) => takers.last(),
            };
            (wiring.over, wiring.notch) = (next.copied(), None);
            if let Some(port) = wiring.over.and_then(|over| drawing.ports.get(over)) {
                wiring.at = wiring::centre(port);
            }
            return true;
        }
        false
    }

    /// The keys of a terminal in focus (notation 2.6): Up and Down along its side, Left and Right to the other side,
    /// Enter on a wired one selects its wire, Escape goes back to its node. Whether a key was used.
    fn port_keys(&mut self, ui: &mut Ui, frame: &Frame, input: &mut Input) -> bool {
        let drawing = &frame.drawing;
        let Some(focus) = self.port_focus else { return false };
        let Some(port) = drawing.ports.get(focus) else {
            self.port_focus = None;
            return false;
        };
        let pressed = |key: egui::Key| {
            ui.input_mut(|input| {
                let at = input.events.iter().position(
                    |event| matches!(event, egui::Event::Key { key: found, pressed: true, modifiers, .. } if *found == key && modifiers.is_none()),
                );
                at.map(|at| input.events.remove(at)).is_some()
            })
        };
        if pressed(egui::Key::Escape) {
            self.port_focus = None;
            return true;
        }
        if let Some(found) = naming::of_port(drawing, focus).filter(|_| pressed(egui::Key::Enter)) {
            // An input that names an element: the list of the elements (#525).
            self.open_naming(drawing, found, None);
            return true;
        }
        if pressed(egui::Key::Enter) {
            let wired = port.holds == labcraft_diagram::Holds::Wire || !port.input;
            match (wired, port.group) {
                (true, Some(group)) => {
                    let found = select::Found::one(Hit::Wire(group));
                    self.port_focus = None;
                    input.intents.push(Intent::Select(self.index.name(drawing, &found)));
                }
                // A constant, a default, a hole or nothing: the field of the input (notation 2.6).
                _ if self.edit_input(frame, focus, &mut input.intents) => self.port_focus = None,
                // A field waits for its answer: it keeps the keys.
                _ if self.field_open() => {}
                _ if fields::takes_constant(drawing, port) && matches!(port.holds, labcraft_diagram::Holds::Constant(_)) => {
                    input.intents.push(Intent::Say(fields::CUT_CONSTANT.to_owned()));
                }
                _ => input.intents.push(Intent::Say("This terminal takes no constant".to_owned())),
            }
            return true;
        }
        // A terminal inside a structure is on no side of its block: the arrows go from what is selected.
        let Some(placed) = port.placed.filter(|_| !port.frame) else { return false };
        let ports = node_ports(drawing, placed);
        let side: Vec<usize> = ports.iter().copied().filter(|&at| drawing.ports.get(at).is_some_and(|found| found.input == port.input)).collect();
        let other: Vec<usize> = ports.iter().copied().filter(|&at| drawing.ports.get(at).is_some_and(|found| found.input != port.input)).collect();
        let at = side.iter().position(|&found| found == focus).unwrap_or(0);
        let next = if pressed(egui::Key::ArrowDown) {
            side.get(at + 1).copied()
        } else if pressed(egui::Key::ArrowUp) {
            at.checked_sub(1).and_then(|before| side.get(before)).copied()
        } else if pressed(egui::Key::ArrowLeft) || pressed(egui::Key::ArrowRight) {
            // The nearest in height on the other side.
            other.iter().copied().min_by_key(|&found| drawing.ports.get(found).map_or(i64::MAX, |found| (found.y - port.y).abs()))
        } else {
            return false;
        };
        if let Some(next) = next {
            self.port_focus = Some(next);
        }
        true
    }

    /// The values of the wire clicked last, over the iterations of its loop, pinned where it was clicked while it is
    /// selected and that place is in sight (notation 6.1).
    fn pinned_values(&mut self, frame: &Frame, input: &mut Input) {
        let Some((group, unit)) = self.pinned else { return };
        let coarse = self.viewport.zoom < style::factor(style::coarse_zoom());
        let seen = Rect::from_min_max(self.viewport.origin.to_pos2(), (self.viewport.origin + frame.rect.size() / self.viewport.zoom).to_pos2());
        let readable = frame.values.is_some() && !coarse && frame.offsets.is_none();
        let in_sight = frame.drawing.groups.get(group).is_some_and(|found| frame.visible(found.within)) && seen.contains(unit);
        if !readable || !in_sight {
            return;
        }
        let Some(title) = self.named(frame, group) else { return };
        let series = self.series_of(frame, group);
        let corner = frame.rect.min + (unit.to_vec2() - self.viewport.origin) * self.viewport.zoom + Vec2::new(12.0, 12.0);
        let theme = frame.theme;
        egui::Area::new(egui::Id::unique("labcraft-pinned-values")).order(egui::Order::Foreground).fixed_pos(corner).show(&frame.ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| match &series {
                Some(series) => {
                    let wire_token = series::wire_token(&frame.drawing, group);
                    if let Some(chosen) = series::show(ui, &title, series, theme, wire_token, true) {
                        input.iteration = Some((series.key.clone(), chosen));
                    }
                }
                None => {
                    ui.label(&title);
                }
            });
        });
    }

    /// The series of a wire over the iterations of its loop, worked out once.
    fn series_of(&mut self, frame: &Frame, group: usize) -> Option<Arc<Series>> {
        let (trace, choice) = self.run.as_ref()?;
        let drawing = &frame.drawing;
        self.series.entry(group).or_insert_with(|| labcraft_diagram::series(drawing, trace, choice, group).map(Arc::new)).clone()
    }

    /// The name of a wire, its exact type and, while the values show, the value of the run.
    fn named(&self, frame: &Frame, group: usize) -> Option<String> {
        let wire = frame.drawing.groups.get(group)?.wire.as_ref()?;
        let value = labcraft_types::cut_text(&wire.value);
        let named = if wire.ty.is_empty() { value.into_owned() } else { format!("{value}: {}", wire.ty) };
        let coarse = self.viewport.zoom < style::factor(style::coarse_zoom());
        let run = self
            .values
            .as_ref()
            .filter(|_| frame.values.is_some() && !coarse && frame.offsets.is_none())
            .and_then(|values| values.overlay.wires.get(&group))
            .map(|valued| valued.title.clone());
        Some(match run {
            Some(run) => format!("{named}\n{run}"),
            None => named,
        })
    }

    /// The painting of a frame, which decides nothing: the drawing, the values, the selection and the gesture under
    /// way, then the tooltips.
    fn paint(&mut self, ui: &Ui, response: Response, frame: &Frame, theme: Theme, input: &Input) -> Response {
        let (ctx, drawing, rect) = (&frame.ctx, &frame.drawing, frame.rect);
        let painter = ui.painter_at(rect);
        let zoom = self.viewport.zoom;
        let origin = self.viewport.origin;
        let to_screen = |unit: Vec2| rect.min + (unit - origin) * zoom;
        let seen = Rect::from_min_max(origin.to_pos2(), (origin + rect.size() / zoom).to_pos2());
        let visible = |within: Option<usize>| frame.visible(within);
        // The texts wait for the fonts of the notation: a host that never installed them, or set its fonts again.
        let texts = has_family(ctx);
        if !texts {
            install_fonts(ctx);
            ctx.request_repaint();
        }
        let step = self.viewport.step(frame.now);
        let key = paint::Key { generation: self.generation, theme, step: step.to_bits(), pixels: ctx.pixels_per_point().to_bits() };
        self.painter.begin(ctx, key);
        let coarse = zoom < style::factor(style::coarse_zoom());
        let put = |painted: &Painted, offset: Vec2| painted.paint(&painter, to_screen(offset), zoom / step, zoom, texts);
        // The title of the function, then each group in the order of drawing, then the tabs, then the marks.
        if let Some(painted) = self.painter.loose(ctx, drawing, theme, step) {
            put(&painted, Vec2::ZERO);
        }
        // An open wire taken up hides while it is drawn (decision of the owner, 2026-12-17).
        let taken_up = self.wiring.as_ref().and_then(|wiring| wiring.open.as_ref()).map(|open| open.group);
        for &index in &frame.groups {
            let Some(group) = drawing.groups.get(index) else { continue };
            if !visible(group.within) || taken_up == Some(index) {
                continue;
            }
            let mut offset = frame.offset_of(group.placed);
            if let Some(wire) = &group.wire
                && frame.offsets.is_some()
            {
                // The new wires show at the end of the glide.
                let Some(moving) = self.moving.as_mut().filter(|_| frame.moving) else { continue };
                // A wire that the drag draws otherwise, to a node moved or in its body: its preview (architecture 12.4,
                // #707); one inside a structure moved: with it.
                if let Some(shapes) = moving.rerouted(index) {
                    let painted = match moving.painted.get(&index) {
                        Some(painted) => painted.clone(),
                        None => Arc::new(Painted::of(ctx, drawing, shapes, theme, step)),
                    };
                    moving.painted.insert(index, painted.clone());
                    put(&painted, Vec2::ZERO);
                    continue;
                }
                offset = moving.body_offset(wire.body);
            }
            let placed = group.placed.and_then(|placed| drawing.placed.get(placed));
            if coarse
                && group.arm.is_none()
                && let Some(placed) = placed.filter(|placed| placed.holds.is_empty())
            {
                // A node as a plain rectangle (notation 7).
                let corner = to_screen(offset + Vec2::new(placed.x as f32, placed.y as f32) / 100.0);
                let size = Vec2::new(placed.width as f32, placed.height as f32) / 100.0 * zoom;
                painter.add(paint::coarse_rect(Rect::from_min_size(corner, size), placed.coarse, theme, zoom));
                continue;
            }
            if let Some(painted) = self.painter.group(ctx, drawing, index, theme, step) {
                put(&painted, offset);
            }
            // The lines of an enlarged array that scrolls, cut to its box, and its scroll bar (notation 2.7, "Size").
            if let Some((node_index, node)) = group.placed.zip(placed).filter(|_| group.is_node())
                && let Some(scroll) = arrays::scroll_of(node)
            {
                let up = self.arrays.offset(node);
                let screen = |area: labcraft_diagram::Area| {
                    let area = fields::units(area).translate(offset);
                    Rect::from_min_max(to_screen(area.min.to_vec2()), to_screen(area.max.to_vec2()))
                };
                let clipped = painter.with_clip_rect(screen(scroll.area).intersect(painter.clip_rect()));
                let corner = to_screen(offset - Vec2::new(0.0, up as f32 / 100.0));
                for line in scroll.shown(up) {
                    if let Some(painted) = self.painter.row(ctx, drawing, node_index, line, theme, step) {
                        painted.paint(&clipped, corner, zoom / step, zoom, texts);
                    }
                }
                // Always shown, as the setting `always` shows those of the canvas (decision of the owner, 2026-12-17).
                scroll::paint_bar(&painter, (screen(scroll.track()), screen(scroll.thumb(up))), self.arrays.held(node), 1.0, theme);
            }
        }
        // The pin of each fixed node shown (notation 2.4, 2.5), at the real scale.
        if frame.mark_fixed && !coarse {
            for &index in &frame.groups {
                let Some(placed) = drawing.groups.get(index).filter(|group| group.is_node() && visible(group.within)).and_then(|group| group.placed)
                else {
                    continue;
                };
                if let Some(area) = pins::area(drawing, placed, frame.offset_of(Some(placed))) {
                    pins::paint(&painter, Rect::from_min_max(to_screen(area.min.to_vec2()), to_screen(area.max.to_vec2())), theme, zoom);
                }
            }
            // The corner of each frame of fixed size, as the pin of a fixed node (notation 2.4), and the pin of each fixed
            // terminal of the frame of the function; not while nodes move.
            if frame.offsets.is_none() {
                for port in 0..drawing.ports.len() {
                    if let Some(area) = pins::terminal_area(drawing, port) {
                        pins::paint(&painter, Rect::from_min_max(to_screen(area.min.to_vec2()), to_screen(area.max.to_vec2())), theme, zoom);
                    }
                }
                for (_, area) in sizing::fixed(drawing, &|placed| self.grid.shown(placed, &visible)) {
                    let area = Rect::from_min_max(to_screen(area.min.to_vec2()), to_screen(area.max.to_vec2()));
                    paint_corner(&painter, area, zoom, theme.color("ink.muted"));
                }
            }
        }
        for (index, found) in drawing.tabs.iter().enumerate() {
            let structure_shown = drawing.arms.get(found.arm).is_some_and(|arm| visible(arm.within));
            // A part of a selector shows with the arm it stands for.
            let with_its_arm = found.when.is_none_or(|when| frame.arms.get(when).copied().unwrap_or(false));
            if !structure_shown || !with_its_arm {
                continue;
            }
            let offset = frame.offset_of(Some(found.structure));
            let unit = Rect::from_min_size(
                Pos2::new(found.x as f32 / 100.0, found.y as f32 / 100.0) + offset,
                Vec2::new(found.width as f32, found.height as f32) / 100.0,
            );
            if !unit.intersects(seen) {
                continue;
            }
            let is_shown = frame.arms.get(found.arm).copied().unwrap_or(false);
            if let Some(painted) = self.painter.tab(ctx, drawing, index, is_shown, theme, step) {
                put(&painted, offset);
            }
        }
        // The `+` after the tabs, in the editor only (notation 2.6): outlined as a tab not shown, its mark muted.
        if !coarse {
            let tab_shown = |tab: &labcraft_diagram::Tab| frame.tab_shown(tab);
            for (_, unit) in parts::plus_tabs(drawing, &|placed| frame.offset_of(Some(placed)), &tab_shown) {
                if !unit.intersects(seen) {
                    continue;
                }
                paint_plus(&painter, Rect::from_min_max(to_screen(unit.min.to_vec2()), to_screen(unit.max.to_vec2())), zoom, theme);
            }
        }
        // The values of the run, but while nodes glide (notation 6.1): the veils, hatching, outlines and counters under the
        // marks, the banner and the bubbles over everything; the bubbles from `zoom.values` on, and on hover down to
        // `zoom.coarse` (notation 7).
        let shown_values = self.values.as_ref().filter(|_| frame.values.is_some() && frame.offsets.is_none());
        // A counter that a selector stands in for, when the header has room for only one.
        let replaced: Vec<usize> = shown_values
            .filter(|_| !coarse)
            .map(|found| {
                found.overlay.selectors.iter().filter(|selector| visible(selector.layer.within)).filter_map(|selector| selector.replaces).collect()
            })
            .unwrap_or_default();
        if let Some(Values { overlay, under, .. }) = shown_values {
            for (index, layer) in overlay.under.iter().enumerate() {
                if visible(layer.within)
                    && !replaced.contains(&index)
                    && under.get(index).is_some_and(|area| area.intersects(seen))
                    && let Some(painted) = self.painter.over(ctx, drawing, overlay, Over::Under(index), theme, step)
                {
                    put(&painted, Vec2::ZERO);
                }
            }
        }
        // The selection (notation 2.5): the halo of each wire, the outline of each node, a ring around each terminal.
        let selected_nodes: Vec<usize> = self.found.nodes.iter().copied().filter(|&placed| self.grid.shown(placed, &visible)).collect();
        if frame.offsets.is_none() {
            let mut wires: Vec<usize> = self.found.groups.iter().copied().collect();
            wires.extend(self.pinned.map(|(group, _)| group).filter(|group| !wires.contains(group)));
            // Not while it is taken up: its drawing hides.
            let open = self.open_focus.as_ref().filter(|_| self.wiring.as_ref().is_none_or(|wiring| wiring.open.is_none()));
            wires.extend(open.map(|open| open.group).filter(|group| !wires.contains(group)));
            for group in wires {
                if drawing.groups.get(group).is_some_and(|found| visible(found.within)) {
                    // A wire just clicked is lit before the host answers: along what was asked.
                    let found = self.asked_found.as_ref().filter(|asked| asked.groups.contains(&group)).unwrap_or(&self.found);
                    let halo = || labcraft_diagram::selected_wire(drawing, group, found.branches.get(&group));
                    let painted = self.painter.made(ctx, drawing, Over::SelectedWire(group), theme, step, halo);
                    put(&painted, Vec2::ZERO);
                }
            }
            for &placed in &selected_nodes {
                let painted =
                    self.painter.made(ctx, drawing, Over::SelectedNode(placed), theme, step, || labcraft_diagram::selected_node(drawing, placed));
                put(&painted, Vec2::ZERO);
            }
            let ring = egui::Stroke::new((style::mark_width() as f32 / 100.0 * zoom).max(1.0), theme.color("select.stroke"));
            for hint in self.found.terminals.iter().filter_map(|&at| drawing.hints.get(at)) {
                let centre = Vec2::new((hint.x + hint.width / 2) as f32, (hint.y + hint.height / 2) as f32) / 100.0;
                painter.circle_stroke(to_screen(centre), hint.width.min(hint.height) as f32 / 200.0 * zoom, ring);
            }
            // The mark of an open wire taken up hides with it: it draws that wire again (`LC5025`).
            let taken_up_shapes = taken_up.and_then(|group| drawing.groups.get(group)).map(|group| group.shapes.as_slice());
            for index in 0..drawing.marks.len() {
                if drawing.marks.get(index).is_some_and(|mark| Some(mark.shapes.as_slice()) == taken_up_shapes) {
                    continue;
                }
                if let Some(painted) = self.painter.mark(ctx, drawing, index, theme, step) {
                    put(&painted, Vec2::ZERO);
                }
            }
        } else if frame.moving {
            // The nodes selected go with the move.
            for &placed in &selected_nodes {
                let painted =
                    self.painter.made(ctx, drawing, Over::SelectedNode(placed), theme, step, || labcraft_diagram::selected_node(drawing, placed));
                put(&painted, frame.offset_of(Some(placed)));
            }
        }
        // `zoom.values` may be set below `zoom.coarse`, under which no value shows (notation 7).
        let bubbles_drawn = !coarse && zoom >= style::factor(style::values_zoom());
        // The bubbles that a value at an input covers, by their index: neither drawn nor read on hover.
        let mut hidden = std::collections::BTreeSet::new();
        if let Some(Values { overlay, banner, bubbles, selectors, .. }) = shown_values {
            if banner.intersects(seen)
                && let Some(painted) = self.painter.over(ctx, drawing, overlay, Over::Banner, theme, step)
            {
                put(&painted, Vec2::ZERO);
            }
            for (index, selector) in overlay.selectors.iter().enumerate() {
                if !coarse
                    && visible(selector.layer.within)
                    && selectors.get(index).is_some_and(|area| area.intersects(seen))
                    && let Some(painted) = self.painter.over(ctx, drawing, overlay, Over::Selector(index), theme, step)
                {
                    put(&painted, Vec2::ZERO);
                }
            }
            // The values at the inputs of the node hovered and of the node selected alone: the bubble of the same wire
            // that one covers gives the same value and is not drawn (notation 6.1; decision of the owner, 2026-11-13).
            let alone = match selected_nodes.as_slice() {
                [only] => Some(*only),
                _ => None,
            };
            let nodes: std::collections::BTreeSet<usize> =
                if coarse { std::collections::BTreeSet::new() } else { [frame.hovered, alone].into_iter().flatten().collect() };
            for &placed in &nodes {
                let boxes = self.painter.input_boxes(placed, || {
                    labcraft_diagram::input_boxes(drawing, overlay, placed)
                        .into_iter()
                        .map(|(group, (left, top, right, bottom))| {
                            let area = Rect::from_min_max(Pos2::new(left as f32, top as f32) / 100.0, Pos2::new(right as f32, bottom as f32) / 100.0);
                            (group, area)
                        })
                        .collect()
                });
                for (index, (bubble, area)) in overlay.bubbles.iter().zip(bubbles).enumerate() {
                    if boxes.iter().any(|(group, input)| bubble.group == Some(*group) && overlaps(input, area)) {
                        hidden.insert(index);
                    }
                }
            }
            for (index, bubble) in overlay.bubbles.iter().enumerate() {
                if bubbles_drawn
                    && visible(bubble.layer.within)
                    && !hidden.contains(&index)
                    && bubbles.get(index).is_some_and(|area| area.intersects(seen))
                    && let Some(painted) = self.painter.over(ctx, drawing, overlay, Over::Bubble(index), theme, step)
                {
                    put(&painted, Vec2::ZERO);
                }
            }
            // The values at the inputs, over everything (notation 6.1).
            for placed in nodes {
                let painted =
                    self.painter.made(ctx, drawing, Over::Inputs(placed), theme, step, || labcraft_diagram::inputs_of(drawing, overlay, placed));
                put(&painted, Vec2::ZERO);
            }
        }
        // What an edit of an agent touched, over the selection (ide.md 8).
        if let Some(highlight) = &self.highlight {
            match highlight.strength(frame.now, self.reduced_motion) {
                Some(strength) => {
                    let offset_of = |placed: usize| frame.offset_of(Some(placed));
                    let gliding: Option<&dyn Fn(usize) -> Vec2> = frame.offsets.is_some().then_some(&offset_of);
                    highlight.paint(&painter, drawing, theme.color("select.stroke").gamma_multiply(strength), zoom, gliding, &to_screen);
                    ctx.request_repaint_after(highlight.next_change(frame.now, gliding.is_some(), self.reduced_motion));
                }
                None => self.highlight = None,
            }
        }
        if frame.offsets.is_none() {
            self.paint_grips(&painter, frame, &selected_nodes, theme, &to_screen);
        }
        self.paint_framing(&painter, frame, theme, step, &to_screen);
        self.paint_wiring(&painter, frame, theme, &to_screen);
        self.paint_constants(&painter, frame, theme, &to_screen, &selected_nodes);
        self.paint_entering(&painter, frame, theme, &to_screen);
        // The rectangle of selection under way, in `select.stroke`.
        if let Some(Drag::Rectangle { from, to, .. }) = self.drag {
            let area = Rect::from_two_pos(to_screen(from.to_vec2()), to_screen(to.to_vec2()));
            let stroke = theme.color("select.stroke");
            painter.rect(area, 0.0, stroke.gamma_multiply(0.12), egui::Stroke::new(1.0, stroke), egui::StrokeKind::Inside);
            ctx.request_repaint();
        }
        // The tooltip under the pointer: a bubble, its value whole (notation 6.1); a terminal (input); else the node, the
        // full name of what it calls (notation 3.2); else a wire, its name, its exact type, its value, and its values
        // over the iterations of its loop.
        let readable = self.values.as_ref().filter(|_| !coarse && frame.values.is_some() && frame.offsets.is_none());
        let bubble = || {
            let (unit, readable) = (frame.at?, readable?);
            readable.overlay.bubbles.iter().zip(&readable.bubbles).enumerate().rev().find_map(|(index, (bubble, area))| {
                (bubbles_drawn && !hidden.contains(&index) && visible(bubble.layer.within) && area.contains(unit)).then(|| bubble.title.clone())
            })
        };
        let title = || {
            frame
                .hovered
                .and_then(|placed| self.grid.group_of(placed))
                .and_then(|group| drawing.groups.get(group))
                .map(|group| group.title.clone())
                .filter(|title| !title.is_empty())
        };
        let text = bubble().or_else(|| input.hint.clone()).or_else(title);
        let pinned = self.pinned.filter(|_| readable.is_some()).map(|(group, _)| group);
        match (text, frame.wire_under) {
            (Some(text), _) => response.on_hover_text_at_pointer(text),
            // The values pinned already show those of the wire selected.
            (None, Some(group)) if pinned == Some(group) => response,
            (None, Some(group)) => {
                let series = if readable.is_some() { self.series_of(frame, group) } else { None };
                match (self.named(frame, group), series) {
                    (Some(title), Some(series)) => response.on_hover_ui_at_pointer(|ui| {
                        let wire_token = series::wire_token(&frame.drawing, group);
                        series::show(ui, &title, &series, theme, wire_token, false);
                    }),
                    (Some(title), None) => response.on_hover_text_at_pointer(title),
                    (None, _) => response,
                }
            }
            (None, None) => response,
        }
    }

    /// What the pointer is over, as a press would take it, in the order of the press (`select_by_pointer`): the corner and the
    /// dot of a constant, a terminal of the frame by its name, a terminal, the box of a constant, a grip of an edge, the bottom edge of a variadic, then what
    /// a click selects: a wire, a node. What a terminal is, wired, of a block, of the frame, is asked of the modules
    /// that the press asks.
    fn hint_over(&self, frame: &Frame, held: egui::Modifiers) -> Option<hints::Over> {
        let (drawing, at) = (&frame.drawing, frame.at.filter(|_| frame.offsets.is_none())?);
        let zoom = self.viewport.zoom;
        let visible = |within: Option<usize>| frame.visible(within);
        // The corner and the dot of a constant first, as the press takes them (notation 2.7).
        match self.handle_at(frame, at, held) {
            Some(lifting::Handle::Size(lifting::Pull::Corner, ..)) => return Some(hints::Over::of(hints::Target::Corner)),
            Some(lifting::Handle::Size(lifting::Pull::Left, ..)) => return Some(hints::Over::of(hints::Target::LeftEdge)),
            Some(lifting::Handle::Dot(..)) => return Some(hints::Over::of(hints::Target::Dot)),
            None => {}
        }
        let pill = (!held.alt && !held.command).then(|| fields::pill_under(drawing, at, &visible)).flatten();
        let inside = pill.filter(|(_, capsule)| capsule.contains(at));
        let port = inside.is_none().then(|| port_at(drawing, at, (6.0 / zoom).max(5.0), &visible)).flatten();
        let of_the_function = |port: usize| drawing.ports.get(port).is_some_and(|found| found.frame && found.placed.is_none());
        let by_label = inside.is_none() && !held.command && port.is_none_or(of_the_function);
        if by_label && let Some(port) = signature::terminal_by_label(drawing, at) {
            let named = signature::terminal_by_name(drawing, at).is_some();
            let target = if named { hints::Target::Name } else { hints::Target::Default };
            return Some(hints::Over { selected: self.terminal_selected(drawing, port), ..hints::Over::of(target) });
        }
        // The pill of a field, as a click takes it (notation 2.7).
        if pill.is_none()
            && !held.alt
            && !held.command
            && let Some(port) = paths::pill_under(drawing, at, &visible)
        {
            return (!paths::on_an_edge(drawing, port)).then(|| hints::Over::of(hints::Target::FieldPill));
        }
        // An open wire, by its end or its line, as the press takes it (notation 2.7).
        if port.is_none()
            && pill.is_none()
            && let Some((open, end)) = self.open_under(frame, at)
        {
            let selected = self.open_focus.as_ref().is_some_and(|held| held.end == open.end);
            return Some(hints::Over { selected, ..hints::Over::of(if end { hints::Target::OpenEnd } else { hints::Target::OpenWire }) });
        }
        if let Some((index, found)) = port.and_then(|port| drawing.ports.get(port).map(|found| (port, found))) {
            let target = if found.input { hints::Target::Input } else { hints::Target::Output };
            return Some(hints::Over {
                target,
                wired: Wiring::taking(drawing, index, at).is_some(),
                block: blockdrag::BlockDrag::new(drawing, index, at).is_ok(),
                frame: found.frame && found.placed.is_none(),
                named: false,
                branch: false,
                selected: self.terminal_selected(drawing, index),
            });
        }
        if pill.is_some() {
            return Some(hints::Over::of(hints::Target::Pill));
        }
        // A notch, as the press takes it: the value that enters there.
        if !held.alt
            && !held.command
            && let Some((_, notch)) = self.notch_under(frame, at)
        {
            let selected = is_port(drawing, self.notch_focus, notch);
            return Some(hints::Over { selected, ..hints::Over::of(hints::Target::Output) });
        }
        if let Some((_, grip)) = frame.grip {
            return Some(hints::Over::of(if grip == Grip::Move { hints::Target::Header } else { hints::Target::Resize }));
        }
        if frame.values_edge.is_some() {
            return Some(hints::Over::of(hints::Target::Values));
        }
        let reach = (5.0 / zoom).max(WIRE_REACH);
        match select::hit(drawing, &self.index, &frame.groups, at, reach, &visible)? {
            Hit::Wire(group) => {
                let branch = branch_at(drawing, group, at, reach);
                let (is_branch, selected) = (branch.is_some(), branch.is_some_and(|readers| self.found == Found::branch(group, readers)));
                Some(hints::Over { branch: is_branch, selected, ..hints::Over::of(hints::Target::Wire) })
            }
            // The press moves a node only when it has a name (`select_by_pointer`).
            Hit::Node(placed) => Some(hints::Over {
                named: drawing.placed.get(placed).is_some_and(|found| !found.name.is_empty()),
                ..hints::Over::of(hints::Target::Node)
            }),
            Hit::Terminal(_) => None,
        }
    }

    /// The hint of the status bar for what the pointer is over, and the cursor of the keys held (notation 2.6): none
    /// while a gesture is under way or nodes glide, or when the setting hides it.
    fn show_hint(&mut self, frame: &Frame, shown: &Shown) {
        let busy = self.busy();
        let held = frame.ctx.input(|input| input.modifiers);
        let found = (shown.gesture_hints && !busy).then(|| self.hint_over(frame, held)).flatten().and_then(|over| hints::hint(over, held, shown));
        if let Some(cursor) = found.as_ref().and_then(|found| found.cursor).filter(|_| frame.grip.is_none()) {
            frame.ctx.set_cursor_icon(cursor);
        }
        // What the tool of two points asks next shows whatever the setting says: it is no hint (notation 2.7).
        let text = self.framing_said().or(found.map(|found| found.text));
        // A change of the hint draws another frame, where the host reads it.
        if text != self.hinted {
            self.hinted.clone_from(&text);
            frame.ctx.request_repaint();
        }
        self.hint = text;
    }

    /// The hint of the status bar for what the pointer was over in the last frame that drew the canvas: the gestures that
    /// would act on it, or those of the keys held (notation 2.6). None when nothing is under the pointer, a gesture is
    /// under way, the diagram is read only, or the setting `view.gesture_hints` is off.
    pub fn hint(&self) -> Option<&str> {
        self.hint.as_deref()
    }

    /// The host has read the hint: a frame that does not draw the canvas leaves none (a view that is not the diagram).
    pub fn clear_hint(&mut self) {
        self.hint = None;
    }

    /// Paints the scroll bars over the canvas (notation 2.6).
    fn paint_bars(&mut self, ui: &Ui, frame: &Frame, shown: &Shown) {
        let view = (self.viewport.zoom, self.viewport.origin);
        let modes = (shown.scroll_bars_always, self.reduced_motion);
        self.bars.paint(&ui.painter_at(frame.rect), frame.rect, frame.bounds, view, frame.now, modes, frame.theme);
    }

    /// The bottom edge of a variadic call or an array dragged (notation 2.6): the block where it goes, outlined in
    /// `select.stroke`, the holes the drop adds, dashed, and the terminals of what it removes ringed in `mark.invalid`,
    /// dashed, with what the drop does beside the pointer.
    fn paint_growing(&self, painter: &egui::Painter, frame: &Frame, growing: &values::Growing, theme: Theme, to_screen: &dyn Fn(Vec2) -> Pos2) {
        let (drawing, zoom) = (&frame.drawing, self.viewport.zoom);
        let select = theme.color("select.stroke");
        let invalid = theme.color("mark.invalid");
        let area = growing.area();
        let shown = Rect::from_min_max(to_screen(area.min.to_vec2()), to_screen(area.max.to_vec2()));
        painter.rect(
            shown,
            style::radius() as f32 / 100.0 * zoom,
            select.gamma_multiply(0.06),
            egui::Stroke::new(1.5, select),
            egui::StrokeKind::Inside,
        );
        let dashed = |centre: Pos2, radius: f32, colour: Color32| {
            let points: Vec<Pos2> = (0..=24)
                .map(|step| {
                    let angle = step as f32 / 24.0 * std::f32::consts::TAU;
                    centre + Vec2::new(angle.cos(), angle.sin()) * radius
                })
                .collect();
            painter.extend(egui::Shape::dashed_line(&points, egui::Stroke::new(1.5, colour), 2.5 * zoom, 2.0 * zoom));
        };
        // The holes where the block will draw them (notation 2.5).
        let hundredths = |value: f32| (value * 100.0).round() as i64;
        let holes: Vec<Shape> =
            growing.holes(drawing).into_iter().flat_map(|at| labcraft_diagram::hole_to_come(hundredths(at.x), hundredths(at.y))).collect();
        Painted::of(&frame.ctx, drawing, &holes, theme, zoom).paint(painter, to_screen(Vec2::ZERO), 1.0, zoom, true);
        for &port in growing.removed() {
            if let Some(found) = drawing.ports.get(port) {
                dashed(to_screen(wiring::centre(found).to_vec2()), 6.0 * zoom, invalid);
            }
        }
        if let Some(at) = frame.at {
            let colour = if growing.removed().is_empty() { select } else { invalid };
            painter.text(
                to_screen(at.to_vec2()) + Vec2::new(14.0, 10.0),
                egui::Align2::LEFT_TOP,
                growing.said(drawing),
                egui::FontId::proportional(12.0),
                colour,
            );
        }
        frame.ctx.set_cursor_icon(egui::CursorIcon::ResizeVertical);
    }

    /// Where a frame is taken (notation 2.6, decision of the owner, 2026-11-18): on a structure hovered by its header or its
    /// edges, or selected, a grip at the start of its header and a corner at the bottom right; the edge under the
    /// pointer lit, 6 units wide. The box where a resize goes, while it goes.
    fn paint_grips(&self, painter: &egui::Painter, frame: &Frame, selected: &[usize], theme: Theme, to_screen: &dyn Fn(Vec2) -> Pos2) {
        let (drawing, zoom) = (&frame.drawing, self.viewport.zoom);
        let screen = |area: Rect| Rect::from_min_max(to_screen(area.min.to_vec2()), to_screen(area.max.to_vec2()));
        let select = theme.color("select.stroke");
        let muted = theme.color("ink.muted");
        // A terminal of a block moved by Alt and a drag: the free places of its block lit, the one it goes to ringed, and a
        // note that every call changes (notation 2.4).
        if let Some(moving) = &self.block_drag {
            for place in moving.free(drawing) {
                if let Some(at) = blockdrag::place_at(drawing, moving.placed, place) {
                    painter.circle_filled(to_screen(at.to_vec2()), (2.0 * zoom).max(2.0), select.gamma_multiply(0.35));
                }
            }
            if let Some(at) = blockdrag::place_at(drawing, moving.placed, moving.to) {
                painter.circle(to_screen(at.to_vec2()), (4.0 * zoom).max(4.0), select.gamma_multiply(0.25), egui::Stroke::new(1.5, select));
            }
            let at = to_screen(moving.at.to_vec2()) + Vec2::new(12.0, 12.0);
            painter.text(at, egui::Align2::LEFT_TOP, &moving.note, egui::FontId::proportional(12.0), muted);
            frame.ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        // Where a terminal of the frame goes, while it moves: a mark across its edge, its place on the grid.
        if let Some(sliding) = &self.sliding {
            let at = to_screen(sliding.at().to_vec2());
            let reach = 8.0 * zoom;
            painter.line_segment([at - Vec2::new(reach, 0.0), at + Vec2::new(reach, 0.0)], egui::Stroke::new(2.0, select));
            painter.circle(at, (3.0 * zoom).max(3.0), select.gamma_multiply(0.25), egui::Stroke::new(1.5, select));
            if sliding.state == edge::State::Dragging {
                frame.ctx.set_cursor_icon(egui::CursorIcon::ResizeVertical);
            }
        }
        if let Some(growing) = &self.growing {
            self.paint_growing(painter, frame, growing, theme, to_screen);
            return;
        }
        if let Some(resizing) = &self.resizing {
            let area = screen(resizing.area());
            painter.rect(
                area,
                style::radius() as f32 / 100.0 * zoom,
                select.gamma_multiply(0.06),
                egui::Stroke::new(1.5, select),
                egui::StrokeKind::Inside,
            );
            frame.ctx.set_cursor_icon(resizing.grip.cursor(true));
            return;
        }
        let hovered = frame.grip.and_then(|(target, _)| target);
        let mut shown: Vec<usize> =
            selected.iter().copied().filter(|&placed| drawing.placed.get(placed).is_some_and(|found| !found.holds.is_empty())).collect();
        shown.extend(hovered.filter(|placed| !shown.contains(placed)));
        let dot = (0.8 * zoom).max(0.75);
        for placed in shown {
            let Some(area) = select::node_rect(drawing, placed) else { continue };
            // Two columns of three dots, in the header before its mark.
            let middle = area.min.y + band_height() / 2.0;
            for column in [2.5, 5.5] {
                for row in [-3.0, 0.0, 3.0] {
                    painter.circle_filled(to_screen(Vec2::new(area.min.x + column, middle + row)), dot, muted);
                }
            }
            paint_corner(painter, screen(area), zoom, muted);
        }
        if let Some(area) = frame.values_edge.filter(|_| self.drag.is_none()).and_then(|placed| select::node_rect(drawing, placed)) {
            let band = Rect::from_min_max(Pos2::new(area.min.x, area.max.y - 2.0), Pos2::new(area.max.x, area.max.y + 2.0));
            painter.rect_filled(screen(band), 0.0, select.gamma_multiply(0.35));
            frame.ctx.set_cursor_icon(egui::CursorIcon::ResizeVertical);
            return;
        }
        let Some((target, grip)) = frame.grip.filter(|_| self.drag.is_none()) else { return };
        let area = match target {
            Some(placed) => select::node_rect(drawing, placed),
            None => select::body_rect(drawing, 0),
        };
        let Some(area) = area else { return };
        let lit = select.gamma_multiply(0.18);
        let band = sizing::EDGE_BAND;
        let right = Rect::from_min_max(Pos2::new(area.max.x - band, area.min.y), area.max);
        let bottom = Rect::from_min_max(Pos2::new(area.min.x, area.max.y - band), area.max);
        match grip {
            Grip::Move => {
                let left = Rect::from_min_max(area.min, Pos2::new(area.min.x + band, area.max.y));
                let header = target.map_or(0.0, |_| band_height()).max(sizing::EDGE_BAND);
                let top = Rect::from_min_max(area.min, Pos2::new(area.max.x, area.min.y + header));
                painter.rect_filled(screen(left), 0.0, lit);
                painter.rect_filled(screen(top), 0.0, lit);
            }
            Grip::Right => {
                painter.rect_filled(screen(right), 0.0, lit);
            }
            Grip::Bottom => {
                painter.rect_filled(screen(bottom), 0.0, lit);
            }
            Grip::Corner => {
                painter.rect_filled(screen(right), 0.0, lit);
                painter.rect_filled(screen(bottom), 0.0, lit);
            }
        }
        if target.is_none() {
            paint_corner(painter, screen(area), zoom, muted);
        }
        frame.ctx.set_cursor_icon(grip.cursor(false));
    }

    /// What a constant offers and what is done to it (notation 2.7): a box dragged off its terminal, where the drop
    /// puts it, in `mark.invalid` with the reason where it refuses, and there until the new drawing comes once it is
    /// asked for; a corner dragged, the box it gives. Otherwise, under the pointer, the left edge of a text or an
    /// array, the dot right of a box written on a terminal, where a wire to a second input starts, and the corner of a
    /// text or an array, on the one whose terminal has the focus and on a named constant selected too.
    fn paint_constants(&self, painter: &egui::Painter, frame: &Frame, theme: Theme, to_screen: &dyn Fn(Vec2) -> Pos2, selected: &[usize]) {
        let (drawing, zoom) = (&frame.drawing, self.viewport.zoom);
        let screen = |area: Rect| Rect::from_min_max(to_screen(area.min.to_vec2()), to_screen(area.max.to_vec2()));
        let select = theme.color("select.stroke");
        let shown = |lifting: &&lifting::Lifting| lifting.state == sizing::State::Dragging || matches!(lifting.held, lifting::Held::Lift { .. });
        if let Some(lifting) = self.lifting.as_ref().filter(shown) {
            match lifting.held {
                lifting::Held::Lift { port } => {
                    let Some(landing) = &lifting.landing else { return };
                    let ink = if landing.refused.is_some() { theme.color("mark.invalid") } else { select };
                    let area = screen(landing.area);
                    let stroke = egui::Stroke::new((1.5 * zoom).clamp(1.0, 2.0), ink);
                    painter.rect(area, area.height() / 2.0, theme.color("pill.fill"), stroke, egui::StrokeKind::Inside);
                    if let Some(input) = drawing.ports.get(port) {
                        painter.line_segment([area.right_center(), to_screen(wiring::centre(input).to_vec2())], stroke);
                        let font = egui::FontId::monospace((area.height() * 0.6).max(6.0));
                        // Its text, as far as the box holds it.
                        let inside = painter.with_clip_rect(area.intersect(painter.clip_rect()));
                        inside.text(
                            area.left_center() + Vec2::new(4.0 * zoom, 0.0),
                            egui::Align2::LEFT_CENTER,
                            &input.literal,
                            font,
                            theme.color("pill.text"),
                        );
                    }
                    if let Some(why) = landing.refused {
                        paint_note(painter, theme, to_screen(lifting.at.to_vec2()) + Vec2::new(12.0, 12.0), why.to_owned(), ink);
                    }
                }
                lifting::Held::Inline { .. } | lifting::Held::Named { .. } => {
                    let area = screen(lifting.enlarged(drawing));
                    painter.rect_stroke(area, 2.0 * zoom, egui::Stroke::new((1.5 * zoom).clamp(1.0, 2.0), select), egui::StrokeKind::Inside);
                    if lifting.pull == lifting::Pull::Corner {
                        paint_corner(painter, area, zoom, select);
                    }
                    frame.ctx.set_cursor_icon(lifting.pull.cursor());
                }
            }
            return;
        }
        if frame.offsets.is_some() || self.busy() {
            return;
        }
        let visible = |within: Option<usize>| frame.visible(within);
        let muted = theme.color("ink.muted");
        // The corner and the left edge say by the pointer what a drag does there, the edge lit as that of a frame is.
        let held = frame.ctx.input(|input| input.modifiers);
        let handle = frame.at.and_then(|at| self.handle_at(frame, at, egui::Modifiers::NONE));
        if let Some(lifting::Handle::Size(pull, _, area)) = handle.filter(|_| !held.alt && !held.command) {
            if pull == lifting::Pull::Left {
                let band = Rect::from_min_max(area.min, Pos2::new(area.min.x + lifting::EDGE.min(area.width() / 4.0), area.max.y));
                painter.rect_filled(screen(band), 0.0, select.gamma_multiply(0.35));
            }
            frame.ctx.set_cursor_icon(pull.cursor());
        }
        let hovered = frame.at.and_then(|at| {
            fields::pill_under(drawing, at, &visible).or(match handle {
                Some(lifting::Handle::Dot(port, area)) => Some((port, area)),
                _ => None,
            })
        });
        if let Some((_, area)) = hovered {
            painter.circle_filled(to_screen(lifting::dot_of(area).to_vec2()), lifting::DOT * zoom, select);
        }
        let ports = [hovered.map(|(port, _)| port), self.port_focus].into_iter().flatten();
        for port in ports {
            if let Some(found) = drawing.ports.get(port).filter(|found| found.enlarges && visible(found.within))
                && let Some(area) = found.constant.map(fields::units)
            {
                paint_corner(painter, screen(area), zoom, muted);
            }
        }
        let over_plus = frame.at.and_then(|at| lifting::plus_under(drawing, at, &|placed| self.grid.shown(placed, &visible)));
        for placed in frame.hovered.into_iter().chain(selected.iter().copied()).chain(over_plus.map(|(placed, _)| placed)) {
            let Some(found) = drawing.placed.get(placed) else { continue };
            if let Some(area) = found.constant.map(fields::units).filter(|_| found.box_size.is_some()) {
                paint_corner(painter, screen(area), zoom, muted);
            }
            // The `+` of an enlarged array, as the `+` after the tabs.
            if let Some(array) = &found.array {
                paint_plus(painter, screen(fields::units(array.plus)), zoom, theme);
            }
        }
    }

    /// The corner or the dot of a constant under `at`, in units, as a press takes them (notation 2.7); none with Alt or Ctrl
    /// held, which a terminal takes.
    fn handle_at(&self, frame: &Frame, at: Pos2, held: egui::Modifiers) -> Option<lifting::Handle> {
        if held.alt || held.command {
            return None;
        }
        let visible = |within: Option<usize>| frame.visible(within);
        let shown = |placed: usize| self.grid.shown(placed, &visible);
        lifting::handle_under(&frame.drawing, at, lifting::REACH / self.viewport.zoom, &visible, &shown)
    }

    /// Whether a gesture is under way, or nodes glide.
    fn busy(&self) -> bool {
        self.drag.is_some()
            || self.moving.is_some()
            || self.wiring.is_some()
            || self.rerouting.is_some()
            || self.resizing.is_some()
            || self.growing.is_some()
            || self.lifting.is_some()
            || self.sliding.is_some()
            || self.block_drag.is_some()
            || self.framing.is_some()
    }

    /// The wire being drawn (notation 2.5): a ring on each terminal that would take it, the wire in the style of its
    /// family, snapped to the terminal it would reach on a square route, or dashed in `mark.invalid` over one that refuses
    /// it, with the reason where it would be dropped; the terminal that has the focus, and an old wire retracting.
    fn paint_wiring(&self, painter: &egui::Painter, frame: &Frame, theme: Theme, to_screen: &dyn Fn(Vec2) -> Pos2) {
        let (drawing, zoom) = (&frame.drawing, self.viewport.zoom);
        let screen = |at: Pos2| to_screen(at.to_vec2());
        let select = theme.color("select.stroke");
        let ring = egui::Stroke::new((style::mark_width() as f32 / 100.0 * zoom).max(1.0), select);
        if let Some(retract) = &self.retract
            && let Some(since) = retract.since
        {
            let part = retract.part(((frame.now - since) / wiring::RETRACT_SECONDS) as f32);
            let stroke = egui::Stroke::new((retract.width * zoom).max(1.0), theme.color(retract.token));
            painter.add(egui::Shape::line(part.into_iter().map(screen).collect(), stroke));
            frame.ctx.request_repaint();
        }
        let focus = self.port_focus.or(self.notch_focus).and_then(|focus| drawing.ports.get(focus));
        if let Some(focus) = focus.filter(|_| self.wiring.is_none()) {
            painter.circle_stroke(screen(wiring::centre(focus)), 6.0 * zoom, ring);
        }
        if let Some(rerouting) = &self.rerouting {
            // The route it will have, in the colour of what is being placed; the old one stays until the drawing comes.
            let stroke = egui::Stroke::new((2.0 * zoom).max(1.5), select);
            for (_, path, _) in rerouting.routes(drawing) {
                painter.add(egui::Shape::line(path.into_iter().map(|point| screen(wiring::unit(point))).collect(), stroke));
            }
            if rerouting.state == rerouting::State::Dragging {
                frame.ctx.request_repaint();
            }
        }
        // The `after:` that a node does not have yet shows on hover of the node (notation 2.7).
        let muted = egui::Stroke::new((1.5 * zoom).max(1.0), theme.color("ink.muted"));
        if self.wiring.is_none()
            && let Some(hovered) = frame.hovered
            && let Some(port) = drawing.latent_order_of(hovered).and_then(|at| drawing.ports.get(at))
        {
            paint_latent_order(painter, drawing, port, zoom, muted, &screen);
        }
        let Some(wiring) = &self.wiring else { return };
        let rules = self.rules_with(frame.ctx.input(|input| input.modifiers.alt));
        let visible = |within: Option<usize>| frame.visible(within);
        for at in wiring.takers(drawing, rules, &visible) {
            if let Some(port) = drawing.ports.get(at) {
                // On every node that can take it while a wire is drawn.
                if port.latent {
                    paint_latent_order(painter, drawing, port, zoom, muted, &screen);
                }
                painter.circle_stroke(screen(wiring::centre(port)), 5.0 * zoom, ring);
            }
        }
        // The inner right edge of the frame that holds the value: what a drop there would make (notation 2.7).
        if wiring.state != wiring::State::Asked
            && wiring.taken == wiring::Taken::Nothing
            && wiring.branch.is_none()
            && let Some(edge) = drawing.ports.get(wiring.from).and_then(|source| parts::out_edge(drawing, source, rules.alt, &visible))
        {
            let near = wiring.over.is_none() && edge.holds(wiring.at, (6.0 / zoom).max(4.0));
            let ink = if near { select } else { select.gamma_multiply(0.7) };
            let (top, bottom) = (screen(Pos2::new(edge.x, edge.top)), screen(Pos2::new(edge.x, edge.bottom)));
            painter.line_segment([top, bottom], egui::Stroke::new((3.0 * zoom).max(2.0), ink));
            let galley = painter.layout_no_wrap(edge.makes, egui::FontId::proportional((11.0 * zoom).clamp(9.0, 16.0)), ink);
            let middle = screen(wiring.at).y.clamp(top.y, bottom.y);
            let height = galley.size().y;
            // Over the wire, which comes in at its height.
            let corner = Pos2::new(top.x - galley.size().x - 8.0, (middle - height - 8.0).clamp(top.y, (bottom.y - height).max(top.y)));
            painter.rect_filled(Rect::from_min_size(corner, galley.size()).expand(3.0), 3.0, theme.color("canvas.fill").gamma_multiply(0.85));
            painter.galley(corner, galley, ink);
        }
        let dropped = wiring.over.and_then(|over| wiring.drop_on(drawing, over, rules));
        // Out of loops, the mark of what each makes, beside the pointer (notation 2.6).
        let passing = match &dropped {
            Some(wiring::Drop::Wire { through, .. }) if !through.is_empty() => Some(wiring::passage_marks(through)),
            _ => None,
        };
        // The field that the wire carries, or the fields of its struct that the input under it takes (notation 2.7).
        let carried = match (&dropped, &wiring.field) {
            (Some(wiring::Drop::Field { offers, .. }), _) => {
                Some(offers.iter().filter(|offer| offer.fits()).map(|offer| format!(".{}", offer.path)).collect::<Vec<_>>().join("  "))
            }
            (_, Some(field)) => Some(format!(".{}", field.path)),
            _ => None,
        };
        let refused = match dropped {
            Some(wiring::Drop::Refused(refusal)) => Some(refusal),
            _ => None,
        };
        let carried = carried.filter(|_| refused.is_none());
        let Some(start) = drawing.ports.get(wiring.from) else { return };
        let width = (start.style.width as f32 / 100.0 * zoom).max(1.5);
        for path in wiring.paths(drawing) {
            let points: Vec<Pos2> = path.into_iter().map(screen).collect();
            if refused.is_some() {
                let stroke = egui::Stroke::new(width, theme.color("mark.invalid"));
                painter.extend(egui::Shape::dashed_line(&points, stroke, 6.0 * zoom, 4.0 * zoom));
            } else {
                painter.add(egui::Shape::line(points, egui::Stroke::new(width, theme.color(start.style.token))));
            }
        }
        if let Some(refusal) = refused {
            paint_note(painter, theme, screen(wiring::reason_at(wiring.at)), refusal.message, theme.color("mark.invalid"));
        }
        if let Some(marks) = passing {
            paint_note(painter, theme, screen(wiring::reason_at(wiring.at)), marks, theme.color(start.style.token));
        } else if let Some(fields) = carried {
            paint_note(
                painter,
                theme,
                screen(wiring::reason_at(wiring.at)),
                labcraft_types::cut_text(&fields).into_owned(),
                theme.color(start.style.token),
            );
        }
        // In the corner of a `for` that takes its `until`, the terminal shows under the pointer, as an insertion is marked
        // (notation 2.6, "The `until` of a `for`").
        if wiring.over.is_none()
            && wiring.taken == wiring::Taken::Nothing
            && wiring.branch.is_none()
            && let Some((_, corner)) = parts::until_corner(drawing, start, wiring.at, (6.0 / zoom).max(4.0), &visible)
        {
            // The `until` is a `bool`: a diamond, as its terminal (notation 2.4).
            let half = style::terminal() as f32 / 200.0 * zoom;
            let centre = screen(Pos2::new(corner.x, wiring.at.y));
            let points =
                vec![centre - Vec2::new(0.0, half), centre + Vec2::new(half, 0.0), centre + Vec2::new(0.0, half), centre - Vec2::new(half, 0.0)];
            painter.add(egui::Shape::convex_polygon(points, select, egui::Stroke::NONE));
            paint_note(painter, theme, screen(wiring::reason_at(wiring.at)), "until".to_owned(), select);
        }
        if wiring.state == wiring::State::Dragging {
            frame.ctx.request_repaint();
        }
    }

    /// The frame that nodes dragged would enter (notation 2.5): outlined in `select.stroke`, 3 outside it, with the marks
    /// of the passages out of loops beside the pointer; one that refuses them, dashed in `mark.invalid`, with the reason
    /// beside the pointer.
    fn paint_entering(&self, painter: &egui::Painter, frame: &Frame, theme: Theme, to_screen: &dyn Fn(Vec2) -> Pos2) {
        let Some(moving) = self.moving.as_ref().filter(|moving| matches!(moving.state, moving::State::Dragging { .. })) else { return };
        let Some(entering) = &moving.entering else { return };
        let Some(area) = select::body_rect(&frame.drawing, entering.body) else { return };
        let zoom = self.viewport.zoom;
        let width = (style::mark_width() as f32 / 100.0 * zoom).max(1.0);
        // It stops at the band of its structure, which it leaves free (notation 5), with its line under it.
        let drawing = &frame.drawing;
        let band = drawing.bodies.get(entering.body).and_then(|body| body.owner).and_then(|owner| drawing.placed.get(owner));
        let band = band.map(|placed| (placed.y + style::frame_header()) as f32 / 100.0).filter(|&band| band > area.min.y);
        let area = Rect::from_min_max(to_screen(area.min.to_vec2()), to_screen(area.max.to_vec2())).expand(3.0 * zoom);
        let area = match band {
            Some(band) => Rect::from_min_max(Pos2::new(area.min.x, to_screen(Vec2::new(0.0, band)).y + width), area.max),
            None => area,
        };
        let (ink, text) = match &entering.verdict {
            Reframing::Takes { leaving } => {
                painter.rect_stroke(area, 0.0, egui::Stroke::new(width, theme.color("select.stroke")), egui::StrokeKind::Outside);
                let alt = frame.ctx.input(|input| input.modifiers.alt);
                let marks: Vec<String> = leaving_through(&frame.drawing, leaving, alt)
                    .into_iter()
                    .map(|(value, through)| format!("{value}: {}", wiring::passage_marks(&through)))
                    .collect();
                (theme.color("select.stroke"), marks.join("\n"))
            }
            Reframing::Refused(refusal) => {
                let ink = theme.color("mark.invalid");
                let corners = [area.left_top(), area.right_top(), area.right_bottom(), area.left_bottom(), area.left_top()];
                painter.extend(egui::Shape::dashed_line(&corners, egui::Stroke::new(width, ink), 6.0 * zoom, 4.0 * zoom));
                (ink, refusal.message.clone())
            }
        };
        if !text.is_empty() {
            paint_note(painter, theme, to_screen(wiring::reason_at(entering.pointer).to_vec2()), text, ink);
        }
    }

    /// The canvas in the tree of AccessKit (notation 2.6): a list of what can be selected, each node and terminal of the
    /// frame of the function an element with its name, selected or not. Built only while a reader of the tree asks.
    /// The elements are in the units of the drawing, under a container that carries the viewport as its transform, so
    /// that a pan or a zoom changes that container alone: the adapter of the platform compares the tree it is given with
    /// the one it holds, and thousands of elements moved at each frame of a motion cost it most of the frame (#651). The
    /// list itself keeps the points of the window, as what else hangs under it does (a menu opened on the canvas).
    fn describe(&self, ui: &mut Ui, response: &Response, frame: &Frame) {
        let drawing = &frame.drawing;
        let label = format!("Diagram of {}", drawing.function);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ListBox, true, label.clone()));
        let active = frame.ctx.accesskit_node_builder(response.id, |_| ()).is_some();
        if !active {
            return;
        }
        let (zoom, origin, rect) = (self.viewport.zoom, self.viewport.origin, frame.rect);
        let screen =
            |area: Rect| Rect::from_min_max(rect.min + (area.min.to_vec2() - origin) * zoom, rect.min + (area.max.to_vec2() - origin) * zoom);
        let bounds =
            |area: Rect| egui::accesskit::Rect { x0: area.min.x.into(), y0: area.min.y.into(), x1: area.max.x.into(), y1: area.max.y.into() };
        // From the units of the drawing to the points of the window, as `screen`; the container's own bounds are in its
        // space too: the part of the drawing that the canvas shows. A container is no element: the adapters leave it out.
        let (to_window, seen) = (rect.min.to_vec2() - origin * zoom, Rect::from_min_size(origin.to_pos2(), rect.size() / zoom));
        let elements = ui.new_child(egui::UiBuilder::new().id_salt("elements").max_rect(rect).accessibility_parent(response.id)).unique_id();
        frame.ctx.accesskit_node_builder(elements, |node| {
            let scale = f64::from(zoom);
            node.set_role(egui::accesskit::Role::GenericContainer);
            node.set_transform(egui::accesskit::Affine::new([scale, 0.0, 0.0, scale, to_window.x.into(), to_window.y.into()]));
            node.set_bounds(bounds(seen));
        });
        let mut element = |salt: (&str, usize), area: Rect, name: String, selected: bool| {
            let child = ui.new_child(egui::UiBuilder::new().id_salt(salt).max_rect(screen(area)).accessibility_parent(elements));
            frame.ctx.accesskit_node_builder(child.unique_id(), |node| {
                node.set_role(egui::accesskit::Role::ListBoxOption);
                node.set_label(name);
                node.set_selected(selected);
                node.set_bounds(bounds(area));
            });
        };
        for (at, hint) in drawing.hints.iter().enumerate() {
            let Some(name) = &hint.selects else { continue };
            let ty = hint.text.lines().next().and_then(|line| line.split_once(": ")).map(|(_, ty)| format!(", {ty}")).unwrap_or_default();
            let area = Rect::from_min_size(Pos2::new(hint.x as f32, hint.y as f32) / 100.0, Vec2::new(hint.width as f32, hint.height as f32) / 100.0);
            element(("terminal", at), area, format!("{name}{ty}"), self.found.terminals.contains(&at));
        }
        for (at, placed) in drawing.placed.iter().enumerate() {
            if !self.grid.shown(at, &|within| frame.visible(within)) {
                continue;
            }
            let Some(area) = select::node_rect(drawing, at) else { continue };
            let title = self.grid.group_of(at).and_then(|group| drawing.groups.get(group)).map(|group| group.title.as_str()).unwrap_or_default();
            let name = match (placed.name.as_str(), title) {
                ("", title) => title.to_owned(),
                (name, "") => name.to_owned(),
                (name, title) => format!("{name}, {title}"),
            };
            element(("node", at), area, name, self.found.nodes.contains(&at));
        }
        // The terminals of the nodes shown: "input high of verdict, f64[V], constant 240 V" (notation 2.6).
        for (at, port) in drawing.real_ports().iter().enumerate() {
            let Some(placed) = port.placed.filter(|&placed| !port.frame && self.grid.shown(placed, &|within| frame.visible(within))) else {
                continue;
            };
            let node = drawing.placed.get(placed).map(|node| node.name.as_str()).filter(|name| !name.is_empty()).unwrap_or("its node");
            element(
                ("port", at),
                Rect::from_center_size(wiring::centre(port), Vec2::splat(8.0)),
                describe_port(drawing, port, node),
                self.port_focus == Some(at),
            );
        }
    }

    /// The iteration a selector shows, or the one asked for last when its values have not come yet.
    fn shown_of(&self, selector: &labcraft_diagram::Selector) -> u64 {
        match &self.asked {
            Some((key, asked)) if *key == selector.key => *asked,
            _ => selector.shown,
        }
    }
}

/// How a screen reader names a terminal of a node (notation 2.6): its side, its name, its node, its type and what it
/// holds.
fn describe_port(drawing: &Drawing, port: &labcraft_diagram::Port, node: &str) -> String {
    use labcraft_diagram::Holds;
    let side = if port.input { "input" } else { "output" };
    let mut name = if port.caption.is_empty() { format!("{side} of {node}") } else { format!("{side} {} of {node}", port.caption) };
    if let Some(ty) = port.ty.and_then(|ty| drawing.types.get(ty)) {
        name.push_str(", ");
        name.push_str(ty);
    }
    let holds = match &port.holds {
        Holds::Wire if port.input => format!("wired from {}", port.value),
        Holds::Constant(constant) => format!("constant {constant}"),
        Holds::Default(default) => format!("default {default}"),
        Holds::Hole | Holds::Missing => "required input, not wired".to_owned(),
        Holds::Wire | Holds::Nothing => String::new(),
    };
    if !holds.is_empty() {
        name.push_str(", ");
        name.push_str(&holds);
    }
    name
}

/// The settings of `shown` that a drop reads, with Alt.
fn rules_of(shown: &Shown, alt: bool) -> Rules {
    Rules { replace_with_alt: shown.replace_with_alt, accept_mismatch: shown.accept_mismatch, alt }
}

/// The edge or the header of a frame under `at`, in units, at `zoom` (notation 2.6): none where a press takes a terminal or
/// a wire instead, so that the pointer shows what the press does.
fn grip_under(
    drawing: &Drawing,
    index: &Index,
    groups: &[usize],
    at: Pos2,
    zoom: f32,
    visible: &dyn Fn(Option<usize>) -> bool,
) -> Option<(sizing::Target, Grip)> {
    if port_at(drawing, at, (6.0 / zoom).max(5.0), visible).is_some()
        || select::wire_at(drawing, groups, at, (5.0 / zoom).max(WIRE_REACH), visible).is_some()
    {
        return None;
    }
    sizing::grip_at(drawing, index, at, (6.0 / zoom).max(4.0), visible)
}

/// The block whose bottom edge is under `at`, when no terminal and no wire is (notation 2.6).
fn values_edge_under(
    drawing: &Drawing,
    index: &Index,
    groups: &[usize],
    at: Pos2,
    zoom: f32,
    visible: &dyn Fn(Option<usize>) -> bool,
) -> Option<usize> {
    // The edge first, through the index: the scans of the terminals and the wires only near one. Their reach stops short
    // of the edge, so that the last value, a place above it, never hides it when zoomed out.
    let placed = values::edge_at(drawing, index, at, visible)?;
    let clear =
        port_at(drawing, at, 5.0, visible).is_none() && select::wire_at(drawing, groups, at, (5.0 / zoom).clamp(WIRE_REACH, 5.0), visible).is_none();
    clear.then_some(placed)
}

/// The `after:` that a node does not have yet, where it would stand (notation 2.7): a hollow chevron in `ink.muted`, as the
/// drawing draws one (notation 4.1), pointing down into the block on its top edge, right on its left side.
fn paint_latent_order(
    painter: &egui::Painter,
    drawing: &Drawing,
    port: &labcraft_diagram::Port,
    zoom: f32,
    stroke: egui::Stroke,
    screen: &dyn Fn(Pos2) -> Pos2,
) {
    let centre = screen(wiring::centre(port));
    // What the view does not show is not drawn: a wire lights one on each node that can take it.
    if !painter.clip_rect().contains(centre) {
        return;
    }
    let half = labcraft_diagram::style::terminal() as f32 / 200.0 * zoom;
    let on_top = port.placed.and_then(|placed| drawing.placed.get(placed)).is_some_and(|node| node.y == port.y);
    let points = if on_top {
        vec![centre + Vec2::new(-half, -half), centre + Vec2::new(0.0, half), centre + Vec2::new(half, -half)]
    } else {
        vec![centre + Vec2::new(-half, -half), centre + Vec2::new(half, 0.0), centre + Vec2::new(-half, half)]
    };
    painter.add(egui::Shape::line(points, stroke));
}

/// What the status bar says of bends that a wire cannot keep (decision of the owner, 2026-12-17).
pub(crate) fn bends_left_out(count: usize) -> String {
    let bends = if count == 1 { "1 bend".to_owned() } else { format!("{count} bends") };
    format!("{bends} left out: the file cannot keep them where the wire goes")
}

/// How near the free end of an open wire a press takes it, in units: as near as a terminal (notation 2.7).
fn open_end_reach(zoom: f32) -> f32 {
    (6.0 / zoom).max(5.0)
}

/// Whether `at`, an index in [`Drawing::ports`], is that of `port`, one of them.
fn is_port(drawing: &Drawing, at: Option<usize>, port: &labcraft_diagram::Port) -> bool {
    at.and_then(|at| drawing.ports.get(at)).is_some_and(|found| std::ptr::eq(found, port))
}

/// The terminal under a click at `at`: its dot, or for a terminal of the frame of the function, its name too.
fn terminal_near(drawing: &Drawing, at: Pos2, zoom: f32, visible: &dyn Fn(Option<usize>) -> bool) -> Option<usize> {
    port_at(drawing, at, (6.0 / zoom).max(5.0), visible).or_else(|| signature::terminal_by_name(drawing, at))
}

/// The terminal nearest `at` within `reach` units, shown, that a command wires.
fn port_at(drawing: &Drawing, at: Pos2, reach: f32, visible: &dyn Fn(Option<usize>) -> bool) -> Option<usize> {
    drawing
        .real_ports()
        .iter()
        .enumerate()
        .filter(|(_, port)| !port.name.is_empty() && visible(port.within))
        .map(|(index, port)| (index, wiring::distance(port, at)))
        .filter(|(_, distance)| *distance <= reach)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(index, _)| index)
}

/// The terminals of a node, its inputs then its outputs, each side from the top, by their index in [`Drawing::ports`].
fn node_ports(drawing: &Drawing, placed: usize) -> Vec<usize> {
    let mut ports: Vec<usize> =
        (0..drawing.real_ports().len()).filter(|&at| drawing.ports.get(at).is_some_and(|port| port.placed == Some(placed) && !port.frame)).collect();
    ports.sort_by_key(|&at| drawing.ports.get(at).map_or((true, 0), |port| (!port.input, port.y)));
    ports
}

/// An arrow key.
fn is_arrow(key: egui::Key) -> bool {
    matches!(key, egui::Key::ArrowLeft | egui::Key::ArrowRight | egui::Key::ArrowUp | egui::Key::ArrowDown)
}

/// Whether a tab shows, `arms` saying which arms do: its structure is shown, and a part of a selector with the arm it stands
/// for.
fn tab_shown(drawing: &Drawing, arms: &[bool], tab: &labcraft_diagram::Tab) -> bool {
    let visible = |arm: Option<usize>| arm.is_none_or(|arm| arms.get(arm).copied().unwrap_or(false));
    drawing.arms.get(tab.arm).is_some_and(|arm| visible(arm.within)) && visible(tab.when)
}

pub(crate) fn arms_shown(drawing: &Drawing, shown: &Shown) -> Vec<bool> {
    let counts: HashMap<&str, usize> = drawing.arms.iter().fold(HashMap::new(), |mut counts, arm| {
        *counts.entry(arm.structure.as_str()).or_insert(0) += 1;
        counts
    });
    let mut result: Vec<bool> = Vec::with_capacity(drawing.arms.len());
    for arm in &drawing.arms {
        let count = counts.get(arm.structure.as_str()).copied().unwrap_or(1);
        let chosen = shown.arm_of(&arm.structure);
        let chosen = if chosen < count { chosen } else { 0 };
        // An arm comes after the arm that holds its structure.
        let around = arm.within.is_none_or(|within| result.get(within).copied().unwrap_or(false));
        result.push(around && arm.arm == chosen);
    }
    result
}

/// A note beside the pointer, its top-left corner at `corner` on the screen: the reason of a refusal, or the passages out
/// of loops, in `ink` on the canvas (notation 2.5).
fn paint_note(painter: &egui::Painter, theme: Theme, corner: Pos2, text: String, ink: egui::Color32) {
    let galley = painter.layout(text, egui::FontId::proportional(13.0), ink, 360.0);
    let area = Rect::from_min_size(corner, galley.size()).expand(4.0);
    painter.rect(area, 3.0, theme.color("canvas.fill"), egui::Stroke::new(1.0, ink), egui::StrokeKind::Inside);
    painter.galley(corner, galley, ink);
}

/// The names of these nodes, by their index in [`Drawing::placed`], as a command names them: those that have one.
fn names_of(drawing: &Drawing, nodes: &[usize]) -> Vec<String> {
    nodes.iter().filter_map(|&at| drawing.placed.get(at)).map(|placed| placed.name.clone()).filter(|name| !name.is_empty()).collect()
}

/// `through` of `node.reframe`: for each value that leaves loops, the passages that the type of what reads it chooses, Alt
/// the other ones (notation 2.5, "Out of a loop").
fn leaving_through(drawing: &Drawing, leaving: &[Leaving], alt: bool) -> Vec<(String, Vec<&'static str>)> {
    leaving
        .iter()
        .filter_map(|value| {
            let (source, reader) = (drawing.ports.get(value.source)?, drawing.ports.get(value.reader)?);
            Some((value.value.clone(), wiring::passages(drawing, source, reader, &value.exits, alt)))
        })
        .collect()
}

#[cfg(test)]
mod tests;
