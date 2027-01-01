//! The block of the function drawn, as its callers see it, for the view `Block` (ide.md 3): drawn alone, with what its
//! sections write and what the mask of its library gives (spec 11.2 to 11.4), so that the view says where each value
//! comes from and sends the commands of the block (commands.md 9.4). One more field of the drawing, no command of its
//! own (decision of the owner, 2026-11-19).

use labcraft_check::{Checked, CheckedFile, Meaning, PrimitiveLibrary};
use labcraft_format::block::{Colours, least_sizes};
use labcraft_graph::{BandPlace, BlockSide, Decl, Outline, OutlineKind, Rgb, TerminalsKind};
use labcraft_types::{Interner, Name};

use crate::block::Block;
use crate::graph::{Builder, Kind};
use crate::shape::{Drawing, Paint, Shape};
use crate::{DiagramLimits, PLACE_PITCH, ViewState, extent, shift};

/// The block of a function, alone.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct OwnBlock {
    /// One node, the block, a margin of one place around what it draws: [`Drawing::placed`] holds it alone.
    pub drawing: Drawing,
    /// Its library as a band names it; empty for the root library, whose functions have no band.
    pub library: String,
    /// Why the commands of the block cannot change it, as the view says it; empty when they can.
    pub fixed: String,
    /// The manifest of its library as reports show it, where `check` says what its mask breaks (spec 11.3).
    pub manifest: String,
    /// The places of its top side and of its left side, as it is drawn (spec 11.2).
    pub top: u32,
    pub left: u32,
    /// The smallest `top` and `left` that keep every line of its section applying: where a drag of an edge stops.
    pub least: (u32, u32),
    /// What the sections of its file write.
    pub written: BlockFields,
    /// What the `[mask]` of its library gives (spec 11.3); never a size.
    pub mask: BlockFields,
}

/// The fields of a block that a section or a mask writes, each `None` when it does not.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct BlockFields {
    pub top: Option<u32>,
    pub left: Option<u32>,
    /// `hidden`, `inside` or `above`.
    pub band: Option<String>,
    /// `#RRGGBB`.
    pub color: Option<String>,
    pub fill: Option<String>,
    pub stroke: Option<String>,
    pub outline: Option<OutlineChoice>,
}

/// What an outline is, for the list of the view (spec 11.4).
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum OutlineChoice {
    /// `template d` or `template block`, by its name as written.
    Template(String),
    /// A body and its pieces, written by hand: the view `Text` changes it.
    Path,
}

/// `#RRGGBB`, in capitals, as notation 8 writes a colour.
fn hex(rgb: Rgb) -> String {
    crate::style::written(rgb.value())
}

/// A colour `#RRGGBB` as a file writes it (spec 11.2), read as `check` reads it: its red, green and blue.
pub fn written_rgb(text: &str) -> Option<[u8; 3]> {
    Rgb::parse(text).map(|rgb| rgb.0)
}

fn outline_choice(outline: &Outline, names: &Interner) -> OutlineChoice {
    match outline.items.as_slice() {
        [item] => match item.kind {
            OutlineKind::Template(name) => OutlineChoice::Template(labcraft_types::cut_text(names.resolve(name)).into_owned()),
            _ => OutlineChoice::Path,
        },
        _ => OutlineChoice::Path,
    }
}

/// The block of the function of `file`, alone; none for a type, a function that `check` does not declare, or one with more
/// terminals than [`crate::draw`] draws (`LC7002`). Drawn in the reader's `appearance`, as the canvas draws its calls.
pub(crate) fn of(
    checked: &Checked,
    file: &CheckedFile,
    names: &Interner,
    appearance: &crate::Appearance,
    limits: &DiagramLimits,
) -> Option<OwnBlock> {
    let (name, id, external) = match &file.file.decl {
        Decl::Function(function) => (function.name, function.id, false),
        Decl::Extern(external) => (external.name, external.id, true),
        Decl::Type(_) => return None,
    };
    let library = checked.libraries.get(file.library as usize)?;
    let declared = library.functions.get(&name)?;
    let terminals = (declared.params.len() + declared.outputs.len()) as u64;
    if terminals > limits.max_nodes.saturating_mul(5) {
        return None;
    }
    let graph = Builder::new(checked, file, names).appearing(appearance).own_block(name, id);
    let view = ViewState { appearance: appearance.clone(), ..ViewState::default() };
    let drawing = drawn_alone(&graph, names, &view, checked)?;
    let placed = drawing.placed.first()?;
    let places = |length: i64| u32::try_from(length / PLACE_PITCH - 1).unwrap_or(0);
    let (top_places, left_places) = (places(placed.width), places(placed.height));
    let inputs: Vec<Name> = declared.params.iter().map(|param| param.name).collect();
    let outputs: Vec<Name> = declared.outputs.iter().map(|output| output.name).collect();
    let section = file.file.terminals.as_ref();
    let read = section.map(|section| labcraft_format::block::read(section, &inputs, &outputs, names).0).unwrap_or_default();
    let sized = |side: BlockSide| {
        section
            .is_some_and(|section| section.items.iter().any(|item| matches!(item.kind, TerminalsKind::Size { side: written, .. } if written == side)))
    };
    let written = BlockFields {
        top: sized(BlockSide::Top).then_some(read.top_places),
        left: if sized(BlockSide::Left) { read.left_places } else { None },
        ..fields(read.band, read.colours, file.file.outline.as_ref(), names)
    };
    let mask = &library.mask;
    let mask = fields(mask.band_place, mask.colours, mask.outline.as_ref().map(|outline| &outline.outline), names);
    let (top_least, left_least) = section.map_or((1, 0), |section| least_sizes(section, &inputs, &outputs, names));
    let least = (top_least, left_least.max(needed_left(&graph, top_places)));
    let fixed = if !library.checked {
        "A function shipped with LabCraft or found with --lib-path keeps its own block".to_owned()
    } else if external {
        "The commands of the block do not change an `extern` function yet: its sections are written in its file".to_owned()
    } else {
        String::new()
    };
    let band = graph.nodes.first().and_then(|node| match &node.kind {
        Kind::Call { library, .. } => library.clone(),
        _ => None,
    });
    let folder = file.shown.rsplit_once('/').map_or("", |(folder, _)| folder);
    let manifest = labcraft_check::manifest::shown(folder);
    Some(OwnBlock { drawing, library: band.unwrap_or_default(), fixed, manifest, top: top_places, left: left_places, least, written, mask })
}

/// A graph of one node drawn alone: no frame around it, no values, a margin of one place around what it draws; none when
/// it draws nothing.
fn drawn_alone(graph: &crate::graph::Graph<'_>, names: &Interner, view: &ViewState, checked: &Checked) -> Option<Drawing> {
    let mut drawing = crate::drawing(graph, names, view, Some(&checked.types));
    // The frame around it is not the block's.
    drawing.loose.clear();
    drawing.bodies.clear();
    drawing.routing.clear();
    drawing.warnings.clear();
    // Nor values: a call that no run reaches.
    drawing.trace = crate::values::TracePlan::default();
    let (mut left, mut top, mut right, mut bottom) = (i64::MAX, i64::MAX, i64::MIN, i64::MIN);
    for shape in drawing.groups.iter().flat_map(|group| group.shapes.iter()) {
        let (x0, y0, x1, y1) = extent(shape);
        (left, top, right, bottom) = (left.min(x0), top.min(y0), right.max(x1), bottom.max(y1));
    }
    if left > right {
        return None;
    }
    shift(&mut drawing, PLACE_PITCH - left, PLACE_PITCH - top);
    drawing.width = right - left + 2 * PLACE_PITCH;
    drawing.height = bottom - top + 2 * PLACE_PITCH;
    Some(drawing)
}

/// The corners, the top left one then the bottom right one, of what a call drawn alone draws: without the margin of one place that
/// [`drawn_alone`] leaves around it.
pub fn drawn_area(alone: &Drawing) -> [(i64, i64); 2] {
    [(PLACE_PITCH, PLACE_PITCH), (alone.width - PLACE_PITCH, alone.height - PLACE_PITCH)]
}

/// One call drawn alone for the ghost of a function dragged from the palette (notation 2.5), and what going into a wire
/// changes of it: what `functions.block` gives (commands.md 6.1).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CallBlock {
    /// The call alone, as it falls on the empty canvas: [`Drawing::placed`] holds it alone.
    pub drawing: Drawing,
    /// For each parameter of its signature, in order, its terminal by its index in [`Drawing::ports`], in this drawing and
    /// in each of `into`; none for a parameter that no wire reaches (a unit, a kind).
    pub inputs: Vec<Option<usize>>,
    /// For each output, in order, its terminal.
    pub outputs: Vec<usize>,
    /// For each parameter, the call once a wire goes into it (`node.add` with `into`); none for a parameter that cannot
    /// take the wire: a variadic one, one that takes only a literal.
    pub into: Vec<Option<Insertion>>,
}

/// A call once a wire goes into one of its inputs: the required inputs it leaves unwired are holes (notation 2.5, 4).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Insertion {
    /// The call, its holes apart.
    pub drawing: Drawing,
    /// The holes, each the pill `?` where a constant of its input would sit, as the block places one (3.2), its outline
    /// dashed in `select.stroke` and its `?` too, in the coordinates of `drawing`.
    pub holes: Vec<Shape>,
}

/// The token of the holes that an insertion leaves (notation 2.5), in place of that of a hole of the file.
const INSERTED_TOKEN: &str = "select.stroke";

/// The holes of `drawing`, taken out of it, dashed in [`INSERTED_TOKEN`]. They are the constants `?` of the inputs that
/// [`call`] gives, the only `?` of a call alone: each a box that holds such a `?`, and the line to its terminal.
fn take_holes(drawing: &mut Drawing) -> Vec<Shape> {
    let is_mark = |shape: &Shape| match shape {
        Shape::Text { runs, .. } => matches!(runs.as_slice(), [run] if run.token == crate::size::HOLE_TOKEN),
        Shape::Poly { paint, .. } => paint.stroke_token() == Some(crate::size::HOLE_TOKEN),
        _ => false,
    };
    let mut holes = Vec::new();
    for group in &mut drawing.groups {
        let marks: Vec<(i64, i64)> = group
            .shapes
            .iter()
            .filter_map(|shape| match shape {
                Shape::Text { x, y, .. } if is_mark(shape) => Some((*x, *y)),
                _ => None,
            })
            .collect();
        if marks.is_empty() {
            continue;
        }
        let is_pill = |shape: &Shape| match shape {
            Shape::Rect { x, y, width, height, paint, .. } => {
                paint.fill_token() == Some("pill.fill")
                    && marks.iter().any(|&(tx, ty)| (*x..=*x + *width).contains(&tx) && (*y..=*y + *height).contains(&ty))
            }
            _ => false,
        };
        let (taken, kept): (Vec<Shape>, Vec<Shape>) =
            std::mem::take(&mut group.shapes).into_iter().partition(|shape| is_mark(shape) || is_pill(shape));
        group.shapes = kept;
        holes.extend(taken.into_iter().map(inserted));
    }
    holes
}

/// A shape of a hole of the file, as one that an insertion leaves: in [`INSERTED_TOKEN`].
fn inserted(shape: Shape) -> Shape {
    match shape {
        Shape::Rect { x, y, width, height, radius, paint } => {
            Shape::Rect { x, y, width, height, radius, paint: Paint::both("pill.fill", INSERTED_TOKEN, paint.width).dashed() }
        }
        Shape::Text { x, y, size, width, mut runs, detail, ground } => {
            runs.iter_mut().for_each(|run| run.token = INSERTED_TOKEN);
            Shape::Text { x, y, size, width, runs, detail, ground }
        }
        Shape::Poly { points, closed, paint } => Shape::Poly { points, closed, paint: Paint::stroke(INSERTED_TOKEN, paint.width) },
        other => other,
    }
}

/// A hole that a gesture would leave on an input of the left side whose terminal is at `(x, y)`, in hundredths, as the
/// block will draw it (notation 2.5): its box, its `?` and the line to its terminal.
pub fn hole_to_come(x: i64, y: i64) -> Vec<Shape> {
    crate::place::OutsideConstant::hole().shapes(x, y).into_iter().map(inserted).collect()
}

/// The function or the primitive of a call drawn alone, as a call names it, and whether it is drawn as another library than that of
/// its file draws it: with the band of its library.
#[derive(Clone, Copy, Debug)]
pub struct Called<'a> {
    pub name: &'a str,
    pub outside: bool,
}

impl<'a> From<&'a str> for Called<'a> {
    fn from(name: &'a str) -> Self {
        Called { name, outside: false }
    }
}

/// One call of `call`, a function of the check or a primitive named as `node.add` names it (`core.add`, `visa.write`,
/// `settle`; a name alone is one of the library of `file`, as in its text, or else one of the root), alone, as a function of `file` draws it once added, in `view` (the view of a node, the reader's
/// appearance): the ghost of a function dragged from the palette (notation 2.5). None for a name that is neither, a type,
/// or a call with more terminals than [`crate::draw`] draws (`LC7002`). `into`: the call once a wire goes into each of
/// its inputs too, one drawing per input, which only the ghost needs; without it, [`CallBlock::into`] is empty.
pub(crate) fn call(
    checked: &Checked,
    file: &CheckedFile,
    names: &Interner,
    Called { name: call, outside }: Called<'_>,
    view: &ViewState,
    limits: &DiagramLimits,
    into: bool,
) -> Option<CallBlock> {
    let statement = match &file.file.decl {
        Decl::Function(function) => function.id,
        Decl::Extern(external) => external.id,
        Decl::Type(ty) => ty.id,
    };
    let (library, short) = call.rsplit_once('.').unwrap_or(("", call));
    // A primitive is not always written in the files checked: its name is interned for this drawing alone.
    let mut names = names.clone();
    let name = names.intern(short);
    let callee = match PrimitiveLibrary::from_name(library).filter(|primitive| !checked.replaces_in(file.library, *primitive)) {
        Some(primitive) => Meaning::Primitive { library: primitive, name },
        None if library.is_empty() && checked.libraries.get(file.library as usize).is_some_and(|own| own.functions.contains_key(&name)) => {
            Meaning::Function { library: file.library, name }
        }
        None => Meaning::Function { library: checked.library_from(file.library, library)?.0, name },
    };
    let (mut graph, wires, params) =
        Builder::new(checked, file, &names).appearing(&view.appearance).seen_from_outside(outside).call_alone(callee, statement)?;
    let terminals = graph.nodes.first().map_or(0, |node| (node.inputs.len() + node.outputs.len()) as u64);
    if terminals > limits.max_nodes.saturating_mul(5) {
        return None;
    }
    let drawing = drawn_alone(&graph, &names, view, checked)?;
    // The terminals of the node, in the order of its inputs, then of its outputs.
    let of_node = |input: bool| {
        drawing.ports.iter().enumerate().filter(move |(_, port)| port.placed == Some(0) && port.input == input && !port.order).map(|(at, _)| at)
    };
    let mut inputs = vec![None; params];
    for (&param, port) in wires.iter().zip(of_node(true)) {
        if let Some(slot) = inputs.get_mut(param) {
            *slot = Some(port);
        }
    }
    let outputs = of_node(false).collect();
    if !into {
        return Some(CallBlock { drawing, inputs, outputs, into: Vec::new() });
    }
    // An input that a wire can reach: no constant (the template of `string.format` has its empty one), not a value of a
    // variadic parameter, not one that takes only a literal. One that has no default either is `Holds::Missing` once the
    // node is added: a hole.
    let takes = |terminal: &crate::graph::Terminal| {
        terminal.constant.is_none() && terminal.place.is_none() && !matches!(terminal.expects, crate::graph::Expects::Never(_))
    };
    let inputs_of = graph.nodes.first().map(|node| node.inputs.clone()).unwrap_or_default();
    let mut into = vec![None; params];
    for (wired, &param) in wires.iter().enumerate() {
        if !inputs_of.get(wired).is_some_and(takes) {
            continue;
        }
        // The other inputs that nothing reaches hold `?`, which the block places as it places a constant (3.2).
        if let Some(node) = graph.nodes.first_mut() {
            for (at, (terminal, before)) in node.inputs.iter_mut().zip(&inputs_of).enumerate() {
                let hole = at != wired && takes(before) && before.seldom().default.is_none();
                terminal.constant = if hole { Some(Box::new(crate::constant::Constant::hole())) } else { before.constant.clone() };
            }
        }
        if let (Some(mut drawing), Some(slot)) = (drawn_alone(&graph, &names, view, checked), into.get_mut(param)) {
            let holes = take_holes(&mut drawing);
            *slot = Some(Insertion { drawing, holes });
        }
    }
    Some(CallBlock { drawing, inputs, outputs, into })
}

/// The places that the left and right sides need for the terminals that no line places: a block grows down to hold
/// them (spec 11.2), so a smaller `left` would draw the same block.
fn needed_left(graph: &crate::graph::Graph<'_>, top: u32) -> u32 {
    let Some(node) = graph.nodes.first() else { return 0 };
    let block = match &node.kind {
        Kind::Call { block: Some(block), .. } => Block { left: Some(0), ..(**block).clone() },
        _ => {
            let optional = node.inputs.iter().filter(|input| input.seldom().default.is_some()).map(|input| input.name.clone()).collect();
            Block {
                left: Some(0),
                ..Block::of(&labcraft_format::block::Section { top_places: top, ..Default::default() }, &Interner::new(), optional)
            }
        }
    };
    crate::block::places(&block, node).left
}

/// The band, the colours and the outline that a section and an outline section, or a mask, write.
fn fields(band: Option<BandPlace>, colours: Colours, outline: Option<&Outline>, names: &Interner) -> BlockFields {
    BlockFields {
        band: band.map(|place| place.word().to_owned()),
        color: colours.color.map(hex),
        fill: colours.fill.map(hex),
        stroke: colours.stroke.map(hex),
        outline: outline.map(|outline| outline_choice(outline, names)),
        ..BlockFields::default()
    }
}
