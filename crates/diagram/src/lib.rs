//! L5: the drawing of a function as the visual notation says (`docs/visual-notation.md`; `docs/architecture.md`,
//! 11.3), computed once for the canvas and the SVG alike. It reads what `check` resolved and never resolves again.
//! Headless: no egui here.
//!
//! So far, the first three steps of 11.3: the graph of the function with its wires, the size of each node, compact or
//! standard, and placement, with the SVG of the frames and the nodes. The wires are drawn once they are routed (step 4
//! of M0v).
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

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use labcraft_check::{Checked, PrimitiveLibrary};
use labcraft_types::text::{ShownText, cut_middle};
use labcraft_types::{Code, Diagnostic, Interner, WireName};

mod block;
mod colour;
mod constant;
mod crossing;
mod detour;
mod elements;
mod given;
mod graph;
mod holes;
mod marks;
mod names;
mod own;
pub mod panel;
mod place;
mod ports;
mod preview;
mod reframing;
mod route;
mod routing;
mod shape;
mod shift;
mod short;
mod size;
pub mod style;
mod surrounding;
mod svg;
pub mod theme;
pub mod values;
mod written;

pub use block::PITCH as PLACE_PITCH;
pub use constant::{LINE, NODE_HEIGHT, below_corner, first_baseline};
pub use crossing::{CLAUSE_SIGN, COLLECT_SIGN, LAST_SIGN, terminal_at as crossing_terminal_at};
pub use elements::ElementPlace;
pub use graph::{ARRAY, StructureKind};
pub use holes::{Filled, Inlet, filled_as, inlets};
pub use labcraft_check::{PathSegment, path_segments};
pub use labcraft_format::NAMELESS;
pub use labcraft_graph::{BlockSide, MAX_PLACES, Rgb};
pub use labcraft_trace::Trace;
pub use marks::{DISC, Disc, DiscOn, MAX_LINES, mark, undrawn};
pub use own::{BlockFields, CallBlock, Called, Insertion, OutlineChoice, OwnBlock, drawn_area, hole_to_come, written_rgb};
pub use ports::{
    Entrance, Exit, FieldFit, Notched, Refusal, Verdict, Wants, arm_around, beside_a_notch, carry_of, carry_started, constant_wiring, entrances,
    exits, field_wiring, fields_for, goes_on_the_bottom_line, occupied, passage_refusal, refusal_of, refusal_of_an_array, right_edge,
    stays_on_the_bottom_line, takes_field, takes_heights, type_asked, value_of, wants, wiring,
};
pub use preview::{PREVIEW_WORK, Preview, preview, preview_slide, square};
pub use reframing::{Leaving, Reframing, reframing};
pub use route::{PillsBefore, Walls, leaving, on_segment, outside_pills, pills_before, prefix_to, simplify, simplify_keeping, through_points, turns};
pub use routing::Routing;
pub use shape::{
    Area, ArmOf, ArrayBox, ArrayScroll, BEAD, BodyDrawn, BranchOf, CHEVRON_STROKE, COARSE_NODE, CategoryBox, Colour, Corner, Detail, DraggedElement,
    Drawing, ElementBox, ElementInput, FieldOf, FieldPill, Ground, Group, Hint, Holds, Home, IconDrawing, IconDrawn, IconItem, IconShape, InBox,
    Mark, Nameable, OpenPoints, Opening, Paint, Pattern, PillOf, Placed, Port, Run, Shape, Tab, TabKind, Taken, TerminalsOf, Token, WaitOutside,
    WireOf, WireStyle, beads, chevrons, corners,
};
pub use shift::shift_between;
pub use surrounding::{FIRST_EVENT, Head, OTHER, Surrounding, other_of, other_tab, previewed, short_of, surrounding};
pub use svg::{FONT_FAMILY, SCHEMA, Theme, svg, svg_of_values, svg_with};
pub use values::{
    Choice, Judged, Overlay, Sample, Selector, Series, Valued, expected, input_boxes, inputs_of, loops_inside, selected_node, selected_wire, series,
    values, values_in_picture, wire_lines,
};

use crossing::Crossing;
use graph::{Base, Builder, Graph, Kind};
use size::{Sizer, Text};

/// What placement depends on, of the view (notation 2.1): the preference of the IDE that shows every node in standard
/// view (notation 3), and the view state that the file does not hold, which a viewer changes (commands.md 6.5,
/// `view.set_state`).
///
/// The default is the view state of an exported image (cli.md 7.1): constructions as their block, every arm unfolded but with
/// `--arms tabs`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ViewState {
    pub standard_everywhere: bool,
    /// A construction whose fields are all constants drawn folded, as a small node (notation 3.1): the default of the
    /// viewer, never of an export.
    pub fold_constructions: bool,
    /// The arms of each `match` and `handle` in tabs, one shown at a time (notation 5.2): the default of the viewer,
    /// never of an export. Which arm shows is not placement: what paints chooses it, by [`Drawing::arms_shown`].
    pub tabs: bool,
    /// The structures and the constructions drawn unfolded all the same, by the key that follows them ([`Placed::key`]).
    pub unfolded: BTreeSet<String>,
    /// The constructions shown with a hole before, which stay their block once it is filled (notation 3.1), by their key.
    /// Apart from `unfolded`: a structure that takes the name of one is in its tabs.
    pub kept_open: BTreeSet<String>,
    /// The nodes drawn in standard view besides those that their file puts in it, by their key.
    pub standard: BTreeSet<String>,
    /// How the reader asks for the blocks to be painted: the window's, never an export's.
    pub appearance: Appearance,
    /// `view.constant_names`: the name of every named constant beside it, those that a gesture gave included (notation
    /// 2.7). The window's, never an export's.
    pub constant_names: bool,
    /// An enlarged array whose elements do not all hold scrolls (notation 2.7, "Size"): its box draws none of its lines,
    /// which [`ArrayScroll`] gives the window. The window's, never an export's, whose box ends in a last line `…`.
    pub scrolling: bool,
    /// The fields of the structs that the wires carry, in [`Drawing::fields`], for the gestures on a field (notation 2.7,
    /// "A field of a struct"): the window's, never an export's, which has no gesture.
    pub fields: bool,
}

/// What the settings of the reader change of the colours of the blocks (commands.md 9.7).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Appearance {
    /// `appearance.block_fill` is `neutral`: every block in the neutral tokens, whatever its file writes (spec 11.2).
    pub neutral_blocks: bool,
    /// `appearance.library_colors`: the `color` of the blocks of a library, by its name, in place of that of its mask
    /// (spec 11.3); a function's own `color` stays.
    pub library_colors: BTreeMap<String, labcraft_graph::Rgb>,
    /// `appearance.color_by_type`: the data wires, their terminals and their names in the colour of their family
    /// (notation 4.3). Without it, one ink: `--one-ink` of `labcraft-cli diagram` (cli.md 7.2), and the snapshots.
    pub by_type: bool,
    /// `appearance.channel_color`: the colour of the wires of a queue or a notifier in place of `wire.channel` of the
    /// theme (commands.md 9.10). Never in what `labcraft-cli diagram` draws, which reads no setting.
    pub channel_color: Option<labcraft_graph::Rgb>,
}

/// `--max-diagram-nodes` (`docs/cli.md`, 7.6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiagramLimits {
    pub max_nodes: u64,
}

impl DiagramLimits {
    /// The default; above it, the bounds of scenario 4 are not promised.
    pub const DEFAULT_NODES: u64 = 20_000;
    /// The most that `--max-diagram-nodes` takes *(proposed)*.
    pub const MAX_NODES: u64 = 100_000;
}

impl Default for DiagramLimits {
    fn default() -> Self {
        DiagramLimits { max_nodes: Self::DEFAULT_NODES }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[expect(clippy::large_enum_variant, reason = "one per function drawn, and most are drawings")]
pub enum Drawn {
    Drawing(Drawing),
    /// `LC7002`, or a file that declares no function.
    NotDrawn(Vec<Diagnostic>),
}

/// The drawing of the function of `checked.files[file]`.
pub fn draw(checked: &Checked, file: usize, names: &Interner, view: &ViewState, limits: &DiagramLimits) -> Drawn {
    let Some(checked_file) = checked.files.get(file) else { return Drawn::NotDrawn(Vec::new()) };
    if let labcraft_graph::Decl::Extern(external) = &checked_file.file.decl {
        // A native function has a frame and no body.
        let builder = Builder::new(checked, checked_file, names);
        let graph = builder.empty(external.name, &external.signature);
        let mut drawn = drawing(&graph, names, view, None);
        drawn.trace.types = builder.value_types(&graph);
        // Nothing of it can be edited, so nothing of it is selected or wired (commands.md 9.2).
        drawn.hints.iter_mut().for_each(|hint| hint.selects = None);
        drawn.ports.clear();
        return Drawn::Drawing(drawn);
    }
    let Some(function) = graph::function_of(checked_file) else { return Drawn::NotDrawn(Vec::new()) };
    let orders = graph::orders_of(checked_file, function, names);
    let too_large = |message: String| Drawn::NotDrawn(vec![Diagnostic::new(Code::Lc7002, message, checked_file.shown.clone())]);
    let nodes = graph::count_nodes(function, &orders, &checked_file.resolved);
    if nodes > limits.max_nodes {
        return too_large(format!("the function is too large to draw: {nodes} nodes, for at most {} (--max-diagram-nodes)", limits.max_nodes));
    }
    let max_terminals = limits.max_nodes.saturating_mul(5);
    let mut builder = Builder::new(checked, checked_file, names).appearing(&view.appearance);
    if view.fold_constructions {
        builder = builder.folding(view);
    }
    match builder.graph(function, &orders, max_terminals) {
        Ok(mut graph) => {
            for node in &mut graph.nodes {
                node.standard |= view.standard.contains(&node.stable);
            }
            // Only the window offers the fields of a struct (notation 2.7): an export lists none.
            if view.fields {
                graph.fields = builder.fields(&graph);
            }
            let mut drawn = drawing(&graph, names, view, Some(&checked.types));
            drawn.trace.types = builder.value_types(&graph);
            elements::fill(checked, checked_file, function, &graph, names, &mut drawn);
            drawn.imported = checked_file.file.uses.iter().map(|used| names.resolve(used.path.first).to_owned()).collect();
            let library = checked.libraries.get(checked_file.library as usize);
            drawn.refused_types = library.map(|library| library.refused_types(names)).unwrap_or_default();
            drawn.unshown_names = unshown_names(&drawn, graph::bound_names(function, &orders, names));
            for warning in &mut drawn.warnings {
                warning.file.clone_from(&checked_file.shown);
            }
            Drawn::Drawing(drawn)
        }
        Err(graph::TooLarge(counts)) => too_large(format!(
            "the function is too large to draw: more than {max_terminals} terminals, counted on its first {} nodes, for at most five \
             times {} (--max-diagram-nodes)",
            counts.nodes, limits.max_nodes
        )),
    }
}

/// The names of `bound` that no port and no node of the drawing has.
fn unshown_names(drawing: &Drawing, bound: Vec<&str>) -> BTreeSet<String> {
    let on_ports = drawing.ports.iter().map(|port| port.value.as_str());
    let shown: HashSet<&str> = on_ports.chain(drawing.placed.iter().map(|node| node.name.trim_start_matches('#'))).collect();
    bound.into_iter().filter(|name| !shown.contains(name)).map(str::to_owned).collect()
}

/// The block of the function of `checked.files[file]`, alone, as its callers see it, for the view `Block` (ide.md 3): what
/// a session puts in [`Drawing::block`] of the function that a window shows, in the reader's `appearance`. Never computed
/// by [`draw`], which the CLI and the exports call: they never show it.
pub fn own_block(checked: &Checked, file: usize, names: &Interner, appearance: &Appearance, limits: &DiagramLimits) -> Option<OwnBlock> {
    own::of(checked, checked.files.get(file)?, names, appearance, limits)
}

/// One call of `call` alone (`core.add`, `visa.write`, `settle`, as `node.add` names it), as the function of
/// `checked.files[file]` draws it once added, in `view`: the block that `functions.block` gives for the ghost of a
/// function dragged from the palette (notation 2.5, commands.md 6.1). None for a name that is no function nor primitive.
pub fn call_block<'a>(
    checked: &Checked,
    file: usize,
    names: &Interner,
    call: impl Into<Called<'a>>,
    view: &ViewState,
    limits: &DiagramLimits,
) -> Option<CallBlock> {
    own::call(checked, checked.files.get(file)?, names, call.into(), view, limits, true)
}

/// The drawing of [`call_block`] alone, without the call once a wire goes into each input, which costs a drawing per
/// input: what a cell of the grid of the palette shows (ide.md 4).
pub fn call_drawing<'a>(
    checked: &Checked,
    file: usize,
    names: &Interner,
    call: impl Into<Called<'a>>,
    view: &ViewState,
    limits: &DiagramLimits,
) -> Option<Drawing> {
    own::call(checked, checked.files.get(file)?, names, call.into(), view, limits, false).map(|block| block.drawing)
}

/// A data wire between two nodes of one body, by where its reader reads it: where the figure of stability puts a
/// neutral node (notation 2.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DataWire {
    /// The path that reads the value.
    pub read: labcraft_graph::Id,
    /// The line of the reader.
    pub statement: labcraft_graph::Id,
}

/// The data wires between two nodes of one body of the function of `checked.files[file]`; none for a function that
/// `LC7002` refuses.
pub fn data_wires(checked: &Checked, file: usize, names: &Interner, limits: &DiagramLimits) -> Vec<DataWire> {
    let Some(checked_file) = checked.files.get(file) else { return Vec::new() };
    let Some(function) = graph::function_of(checked_file) else { return Vec::new() };
    let orders = graph::orders_of(checked_file, function, names);
    if graph::count_nodes(function, &orders, &checked_file.resolved) > limits.max_nodes {
        return Vec::new();
    }
    let mut builder = Builder::new(checked, checked_file, names);
    let Ok(graph) = builder.graph(function, &orders, limits.max_nodes.saturating_mul(5)) else { return Vec::new() };
    let data =
        |family: graph::Family| family.dimensions > 0 || matches!(family.base, Base::Number | Base::Bool | Base::Text | Base::Enum | Base::Struct);
    graph
        .bodies
        .iter()
        .flat_map(|body| body.wires.iter())
        .filter_map(|wire| match (wire.from, wire.to, wire.read) {
            (graph::End::Node { .. }, graph::End::Node { node, .. }, Some(read)) if data(wire.family) => {
                Some(DataWire { read, statement: graph.nodes.get(node)?.statement })
            }
            _ => None,
        })
        .collect()
}

/// The nodes that `LC7002` counts of the function of `checked.files[file]`, for the report of `diagram` (cli.md 7.5).
pub fn count_nodes(checked: &Checked, file: usize, names: &Interner) -> Option<u64> {
    let checked_file = checked.files.get(file)?;
    let function = graph::function_of(checked_file)?;
    Some(graph::count_nodes(function, &graph::orders_of(checked_file, function, names), &checked_file.resolved))
}

/// The band of each node (notation 3.2): the text that the mask of its library gives (spec 11.3), else the last segment
/// of its library, cut to the width of its block; the full path when two libraries of the drawing would read the same
/// at that width; cut in the middle when they still do. A width is that of a compact block or of an oblong, whose label
/// is cut: few widths, each worked out once.
fn bands(graph: &Graph<'_>) -> Vec<Option<ShownText>> {
    let library_of = |kind: &Kind<'_>| match kind {
        Kind::Call { library, glyph: None, .. } | Kind::Construction { library, .. } | Kind::Variant { library, .. } => library.clone(),
        _ => None,
    };
    let libraries: Vec<Option<String>> = graph.nodes.iter().map(|node| library_of(&node.kind)).collect();
    let mut distinct: Vec<&String> = libraries.iter().flatten().collect();
    distinct.sort();
    distinct.dedup();
    let cells: Vec<u64> = graph
        .nodes
        .iter()
        .zip(&libraries)
        .map(
            |(node, library)| {
                if library.is_some() { crate::size::band_cells(crate::size::band_room(node), crate::size::band_insets(node)) } else { 0 }
            },
        )
        .collect();
    let mut at: BTreeMap<u64, BTreeMap<&String, String>> = BTreeMap::new();
    for (library, &cells) in libraries.iter().zip(&cells) {
        if library.is_some() && !at.contains_key(&cells) {
            at.insert(cells, bands_at(&distinct, &graph.band_texts, cells));
        }
    }
    libraries
        .iter()
        .zip(&cells)
        .map(|(library, cells)| library.as_ref().and_then(|library| at.get(cells)?.get(library)).map(|text| ShownText::plain(text)))
        .collect()
}

/// The band of each library at `cells` (notation 3.2), `texts` those that masks give.
fn bands_at<'a>(distinct: &[&'a String], texts: &HashMap<String, String>, cells: u64) -> BTreeMap<&'a String, String> {
    let short = |library: &String| {
        let text = texts.get(library).map_or_else(|| library.rsplit('.').next().unwrap_or(library), String::as_str);
        labcraft_types::text::cut(text, cells).into_owned()
    };
    let mut drawn: BTreeMap<&String, String> = distinct.iter().map(|&library| (library, short(library))).collect();
    for pass in 0..2 {
        let mut readers: BTreeMap<String, Vec<&String>> = BTreeMap::new();
        for (library, text) in &drawn {
            readers.entry(text.clone()).or_default().push(library);
        }
        for same in readers.values().filter(|libraries| libraries.len() > 1) {
            for &library in same {
                let text = if pass == 0 { labcraft_types::text::cut(library, cells).into_owned() } else { cut_middle(library, cells).into_owned() };
                drawn.insert(library, text);
            }
        }
    }
    drawn
}

/// What the tooltip of a node says (notation 3.2), cut at 200 code points (cli.md 7.2).
fn title(kind: &Kind<'_>) -> String {
    let text = match kind {
        Kind::Call { qualified, .. } => qualified.clone(),
        Kind::Construction { ty, library } => library.as_ref().map_or_else(|| ty.clone(), |library| format!("{library}.{ty}")),
        Kind::Variant { ty, variant, library } => match library {
            Some(library) => format!("{library}.{ty}.{variant}"),
            None => format!("{ty}.{variant}"),
        },
        Kind::Ui { operation, element, .. } => format!("ui.{operation} {element}"),
        Kind::Constant { name, value, .. } => format!("{name} = {}", value.text),
        Kind::Structure(structure) => structure.header.clone(),
    };
    labcraft_types::cut_text(&text).into_owned()
}

/// The drawing of a graph: each node in its view, placed (notation 2.1), inside the frames of its bodies. In parts, as
/// what a change recomputes cuts it (architecture 12.4): the sizes of the nodes, their placement, the routes and the
/// shapes, then the extent of the whole and its margin.
fn drawing(graph: &Graph<'_>, names: &Interner, view: &ViewState, types: Option<&labcraft_types::TypeTable>) -> Drawing {
    size::by_type(view.appearance.by_type, || drawing_in_mode(graph, names, view, types))
}

/// [`drawing`], with the mode of color by type in force (notation 4.3).
fn drawing_in_mode(graph: &Graph<'_>, names: &Interner, view: &ViewState, types: Option<&labcraft_types::TypeTable>) -> Drawing {
    let by_type = view.appearance.by_type;
    let style = colour::with_channel(style::current(), view.appearance.channel_color.map(labcraft_graph::Rgb::value));
    let mut drawing = Drawing { function: graph.function.clone(), style, by_type, ..Drawing::default() };
    let mut sized = sizes(graph, names, view, &mut drawing.icons, &mut drawing.outlines);
    let titles = titles(graph, view);
    let mut placement = place::place(graph, &mut sized, &titles, (style::margin(), style::margin()));
    // What the free corners of the wires of each body go round, kept for a body of any size.
    let walls: Vec<Vec<Area>> = placement.routings.iter().map(Routing::wall_areas).collect();
    // And the ways round their blocks that the wires of outputs off their default side take.
    let leaves: Vec<Vec<Vec<(i64, i64)>>> = placement.routings.iter().map(Routing::heads).collect();
    // What the routes of each body were made from, for the preview of a drag, but in a body too large for the preview to
    // route again (`PREVIEW_WORK`), which keeps nothing.
    drawing.routing = std::mem::take(&mut placement.routings)
        .into_iter()
        .map(|routing| if routing.work() <= PREVIEW_WORK { routing } else { Routing::default() })
        .collect();
    drawing.warnings = overlapping(graph, &sized, &placement);
    // Taken out of the placement: freed once drawn, before the ports (#744).
    let routes = std::mem::take(&mut placement.routes);
    let owners = shapes(graph, &titles, (&placement, routes), sized, types, &mut drawing);
    extent_and_margin(&placement, &mut drawing);
    for ((body, walls), leaves) in drawing.bodies.iter_mut().zip(walls).zip(leaves) {
        body.walls = walls;
        body.leaves = leaves;
    }
    for (body, owner) in drawing.bodies.iter_mut().zip(owners) {
        body.arm = owner.arm;
        (body.owner, body.looping, body.each, body.parallel) = (owner.owner, owner.looping, owner.each, owner.parallel);
        (body.continue_on_error, body.events, body.handle) = (owner.continue_on_error, owner.events, owner.handle);
    }
    for (&body, names) in &graph.undrawn_names {
        if let Some(body) = drawing.bodies.get_mut(body) {
            body.undrawn_names.clone_from(names);
        }
    }
    drawing
}

/// The size of each node in its view (notation 3), the icons it shows added to `icons_drawn`, each once.
fn sizes(
    graph: &Graph<'_>,
    names: &Interner,
    view: &ViewState,
    icons_drawn: &mut Vec<IconDrawing>,
    outlines_drawn: &mut Vec<Vec<(i64, i64)>>,
) -> Vec<size::Sized> {
    let mut sizer = Sizer::new(view.standard_everywhere);
    sizer.neutral_blocks = view.appearance.neutral_blocks;
    sizer.constant_names = view.constant_names;
    sizer.scrolling = view.scrolling;
    let bands = bands(graph);
    // Each icon once in the drawing, however many calls show it, whole or split.
    let mut icons: HashMap<(*const labcraft_graph::Icon, Token, bool), Option<size::BlockIcon>> = HashMap::new();
    let sized: Vec<size::Sized> = graph
        .nodes
        .iter()
        .enumerate()
        .map(|(index, node)| {
            // The icon of the function, or of the glyph of a primitive (spec A.1), in the ink of the block (notation 8).
            let (found, split, block) = match &node.kind {
                _ if view.standard_everywhere || node.standard => (None, false, None),
                Kind::Call { glyph, icon, block, short, primitive, .. } => {
                    // `queue.new` and `notifier.new` that write their type: the type under their icon, split (notation 3.2).
                    let (found, split) = match (glyph, icon, primitive) {
                        (Some(graph::Glyph::Unit(_)), _, Some(library @ (PrimitiveLibrary::Queue | PrimitiveLibrary::Notifier))) => {
                            (labcraft_check::primitive_blocks::icon(*library, short), true)
                        }
                        (Some(graph::Glyph::Unit(_)), _, _) => (None, false),
                        (_, Some(icon), _) => (Some((*icon, names)), false),
                        (_, None, Some(library)) => (labcraft_check::primitive_blocks::icon(*library, short), false),
                        (_, None, None) => (None, false),
                    };
                    (found, split, block.as_ref())
                }
                // The icon of the kind of its element, or that of a front panel (notation 3.2).
                Kind::Ui { operation, shown_by, block, .. } => {
                    (labcraft_check::primitive_blocks::ui_icon(operation, *shown_by), false, block.as_ref())
                }
                _ => (None, false, None),
            };
            let ink = block.map_or("node.title", |block| colour::Inks::of(&block.colours).ink);
            let icon = found.and_then(|(icon, names)| {
                *icons.entry((std::ptr::from_ref(icon), ink, split)).or_insert_with(|| {
                    let mut shown = |icon: &labcraft_graph::Icon| {
                        let drawn = size::Sizer::icon(icon, names, ink);
                        let grid = drawn.grid;
                        icons_drawn.push(drawn);
                        (icons_drawn.len() - 1, grid)
                    };
                    if !split {
                        return Some(size::BlockIcon::Whole(shown(icon)));
                    }
                    // An icon that does not split leaves the type in the centre, as the unit of `with_unit`.
                    let (rest, corner, rise) = size::split_quarter(icon, names)?;
                    let rest = shown(&rest);
                    Some(size::BlockIcon::Split { rest, raised: (shown(&corner).0, rise) })
                })
            });
            sizer.size(node, bands.get(index).and_then(Option::as_ref), icon)
        })
        .collect();
    // Each outline once, however many calls show it.
    *outlines_drawn = sizer.take_outlines();
    sized
}

/// The shapes of the drawing, each node where `placement` puts it, with the routes of the wires of each body: the frame
/// of the function, the wires, the nodes, the frames of the structures and what they hold, the hints and the tabs. Gives
/// the owners of the bodies.
fn shapes(
    graph: &Graph<'_>,
    titles: &place::Titles,
    (placement, routes): (&place::Placement, Vec<Vec<route::Routed>>),
    sized: Vec<size::Sized>,
    types: Option<&labcraft_types::TypeTable>,
    drawing: &mut Drawing,
) -> Vec<ports::Owner> {
    // The arms in tabs, outermost first, and the innermost arm in tabs that holds each body.
    let mut inside: Vec<Option<usize>> = vec![None; graph.bodies.len()];
    // The rank of each body among the arms of its structure.
    let mut rank: Vec<usize> = vec![0; graph.bodies.len()];
    for node in &graph.nodes {
        for (arm, &body) in node.bodies.iter().enumerate() {
            if let Some(slot) = rank.get_mut(body) {
                *slot = arm;
            }
        }
    }
    for (index, body) in graph.bodies.iter().enumerate() {
        let Some(owner) = body.owner else { continue };
        let Some(found) = graph.nodes.get(owner) else { continue };
        let around = inside.get(found.body).copied().flatten();
        let held = if titles.tabs.contains(&owner) {
            let arm = rank.get(index).copied().unwrap_or(0);
            drawing.arms.push(ArmOf { structure: found.stable.clone(), arm, within: around, yields: body.yields });
            Some(drawing.arms.len() - 1)
        } else {
            around
        };
        if let Some(slot) = inside.get_mut(index) {
            *slot = held;
        }
    }
    let within = |body: usize| inside.get(body).copied().flatten();
    // Where each node is in `drawing.placed`, which takes the nodes placed in their order; and what a trace needs.
    let mut count = 0;
    let placed_of: Vec<Option<usize>> = (0..graph.nodes.len())
        .map(|index| {
            placement.nodes.get(index).and_then(Option::as_ref).map(|_| {
                count += 1;
                count - 1
            })
        })
        .collect();
    let index_of = |node: usize| placed_of.get(node).copied().flatten();
    let outside = graph.waits_outside.iter();
    drawing.waits_outside = outside
        .filter_map(|(waiter, waited, label)| Some(WaitOutside { waiter: index_of(*waiter)?, waited: index_of(*waited)?, label: label.clone() }))
        .collect();
    let (plan, sources) = values::plan(graph, placement, &placed_of);
    drawing.trace = plan;
    let command_names = command_names(graph);
    let function_outputs = function_output_names(graph);
    let twice = Twice { yields: yields_named_twice(graph, &command_names, &function_outputs), gathers: gathers_named_twice(graph) };
    // The function's frame, then each node, a structure with its frame before what it holds.
    if let (Some(body), Some(frame)) = (graph.bodies.first(), placement.frames.first()) {
        drawing.loose = frame_shapes(
            frame,
            &Text::new(&function_title(&body.caption), crate::size::any_text(), crate::size::large()),
            None,
            None,
            ("frame.stroke", "frame.band"),
        );
    }
    // Where each node of a body is in `drawing.placed`, for the preview of a drag.
    for (body, of) in graph.bodies.iter().enumerate() {
        if let Some(routing) = drawing.routing.get_mut(body) {
            for (standing, &node) in routing.nodes.iter_mut().zip(&of.nodes) {
                standing.placed = placed_of.get(node).copied().flatten();
            }
        }
    }
    // The wires of each body, drawn over its frame and under its nodes; the pill of each field that an input reads, by its wire.
    let mut field_pills: PillsPlaced = HashMap::new();
    let mut wires: Vec<Vec<GroupOfWires>> = (0..graph.bodies.len())
        .map(|body| {
            let (mut groups, placed) = wire_groups(graph, body, (placement, &routes), &sized, &sources, (&command_names, &function_outputs), &twice);
            field_pills.extend(placed);
            for (group, hint) in open_wires(graph, body, placement) {
                let owner = graph.bodies.get(body).and_then(|of| of.owner).and_then(|owner| placed_of.get(owner).copied().flatten());
                drawing.hints.push(Hint { placed: owner, within: within(body), ..hint });
                groups.push((group, Vec::new()));
            }
            groups.iter_mut().for_each(|(group, _)| group.within = within(body));
            groups
        })
        .collect();
    drop((routes, sources));
    let shared = in_tabs_at(graph, titles, placement, &sized);
    // The terminals of the frame of a body and their names, over its wires.
    let edges = |body: usize, placed: Option<usize>, hints: &mut Vec<Hint>| -> Option<Group> {
        let (Some(of), Some(frame)) = (graph.bodies.get(body), placement.frames.get(body)) else { return None };
        hints.extend(frame_hints(graph, body, frame, &shared, placed, within(body)));
        let arm = is_arm(graph, of).then(|| of.pattern.clone());
        let (shapes, terminals) = frame_terminals(of, frame, arm);
        (!shapes.is_empty()).then(|| Group {
            node: String::new(),
            title: String::new(),
            shapes,
            arm: None,
            wire: None,
            placed,
            within: within(body),
            terminals: Some(terminals),
        })
    };
    let mut group_of = HashMap::new();
    if let Some(first) = wires.first_mut() {
        append_wires(drawing, 0, std::mem::take(first), &mut group_of);
    }
    drawing.groups.extend(edges(0, None, &mut drawing.hints));
    // The conversions on the wires into nodes, by the input they reach, for its tooltip (notation 4.2): once for all.
    let into_nodes = (0..graph.bodies.len()).flat_map(|body| conversions_into(graph, body));
    let conversions: HashMap<graph::End, Vec<&str>> = into_nodes.filter(|(to, _)| matches!(to, graph::End::Node { .. })).collect();
    // Where the terminals of each node are, for the ports.
    let terminals: Vec<Option<ports::NodeTerminals>> = graph
        .nodes
        .iter()
        .zip(&sized)
        .enumerate()
        .map(|(index, (node, sized))| {
            let at = placement.nodes.get(index).and_then(Option::as_ref)?;
            let moved = |&(dx, dy): &(i64, i64)| (at.x + dx, at.y + dy);
            let constant = |(input, &(dx, dy)): (usize, &(i64, i64))| match &node.kind {
                Kind::Structure(structure) => {
                    place::outside_constant(graph, node, structure, input).map(|constant| constant.area(at.x + dx, at.y + dy))
                }
                _ => sized.constants.get(input).copied().flatten().map(|(x, y, width, height)| (at.x + x, at.y + y, width, height)),
            };
            Some(ports::NodeTerminals {
                inputs: sized.inputs.iter().map(moved).collect(),
                outputs: sized.outputs.iter().map(moved).collect(),
                order: sized.order.as_ref().map(moved),
                latent_order: sized.latent_order.as_ref().map(moved),
                waits_on: sized.waits_on.map(|(x, y, width, height)| (at.x + x, at.y + y, width, height)),
                constants: sized.inputs.iter().enumerate().map(constant).collect(),
            })
        })
        .collect();
    let mut homes = ports::Homes::new();
    for (index, (node, sized)) in graph.nodes.iter().zip(sized).enumerate() {
        let Some(Some(at)) = placement.nodes.get(index) else { continue };
        let rows: Vec<Vec<Shape>> = sized.rows.into_iter().map(|row| row.into_iter().map(|shape| moved(shape, at.x, at.y)).collect()).collect();
        let scrolls = !rows.is_empty();
        let mut shapes: Vec<Shape> = sized.shapes.into_iter().map(|shape| moved(shape, at.x, at.y)).collect();
        let mut arms = Vec::new();
        let mut tabs = Vec::new();
        // What the frame of a structure grows upward stands above its block (`Sized::over`): its box, its label.
        let over = sized.over;
        let mut squares = crossing::Drawn::default();
        let around = frame_fill(placement.frames.get(node.body).map_or(0, |frame| frame.depth));
        if let Kind::Structure(structure) = &node.kind {
            // The frame, then the wires in the margins of a `match`.
            let margins = std::mem::take(&mut shapes);
            let in_tabs = titles.tabs.contains(&index);
            (shapes, arms, tabs, squares) = structure_shapes(
                graph,
                node,
                structure,
                placement,
                (at, over),
                ((sized.width, sized.height), &sized.inputs, &sized.outputs),
                in_tabs,
            );
            on_ground(&mut shapes, around);
            shapes.extend(margins);
            shapes.extend(sized_label(node, &place::NodeAt { y: at.y - over, ..*at }));
            // In tabs, each arm draws its own margins.
            for ((_, arm), margins) in arms.iter_mut().zip(sized.arms) {
                arm.extend(margins.into_iter().map(|shape| moved(shape, at.x, at.y)));
            }
        } else {
            on_ground(&mut shapes, around);
        }
        let (width, height) = (sized.width, sized.height + over);
        let type_args = match &node.kind {
            Kind::Call { types, .. } | Kind::Ui { types, .. } => Some(types),
            _ => None,
        };
        let unit_glyph =
            matches!(&node.kind, Kind::Call { primitive: Some(PrimitiveLibrary::Core), short, .. } if short == "with_unit" || short == "unitless");
        let on_node = |(x, y, width, height): Area| (at.x + x, at.y + y, width, height);
        drawing.placed.push(Placed {
            key: node.stable.clone(),
            folded: node.folded,
            has_a_hole: node.has_a_hole,
            x: at.x,
            y: at.y - over,
            width,
            height,
            column: at.column,
            rank: at.rank,
            body: node.body,
            holds: node.bodies.clone(),
            name: command_names.get(index).cloned().flatten().unwrap_or_default(),
            label: node.label.clone().unwrap_or_default(),
            label_box: sized.label.map(on_node),
            name_box: sized.name.map(on_node),
            element_box: sized.caption.map(on_node),
            line: node.line,
            at: node.at,
            view: match node.view {
                Some(labcraft_graph::View::Standard) => "standard".to_owned(),
                Some(labcraft_graph::View::Compact) => "compact".to_owned(),
                None => String::new(),
            },
            over,
            back: sized.back,
            least: sized.least,
            size: node.size,
            callee: match &node.kind {
                Kind::Call { glyph: None, file: Some(file), .. } if !node.standard => file.clone(),
                _ => String::new(),
            },
            opens: match &node.kind {
                Kind::Call { glyph: None, opens, .. } => opens.clone(),
                _ => String::new(),
            },
            what: match &node.kind {
                Kind::Call { qualified, .. } => qualified.clone(),
                Kind::Ui { operation, .. } => format!("ui.{operation}"),
                Kind::Construction { ty, .. } => ty.clone(),
                Kind::Variant { ty, variant, .. } => format!("{ty}.{variant}"),
                Kind::Constant { name, .. } => name.clone(),
                Kind::Structure(structure) => structure.kind.keyword().to_owned(),
            },
            calls: matches!(node.kind, Kind::Call { .. } | Kind::Ui { .. }),
            literal: match &node.kind {
                Kind::Constant { literal: Some(literal), .. } => literal.clone(),
                _ => String::new(),
            },
            constant: sized.value.map(on_node),
            in_box: match &node.kind {
                Kind::Constant { value, enlarged, .. } => constant::in_box(value, family_of(node), enlarged.is_some()),
                _ => None,
            },
            opening: match &node.kind {
                Kind::Constant { value, .. } => value.form.opening(),
                _ => Opening::Field,
            },
            box_size: match (&node.kind, sized.value) {
                (Kind::Constant { value, enlarged, .. }, Some((_, _, width, height))) if value.form.enlarges() => {
                    Some(enlarged.as_ref().map_or((width, height), |enlarged| enlarged.size))
                }
                _ => None,
            },
            array: match (&node.kind, sized.value, command_names.get(index).and_then(Option::as_deref)) {
                (
                    Kind::Constant {
                        enlarged: Some(constant::Enlarged { content: constant::Content::Array { first, count, literals, element_ty }, .. }),
                        ..
                    },
                    Some((x, y, width, height)),
                    Some(name),
                ) if !name.is_empty() => {
                    let area = (at.x + x, at.y + y, width, height);
                    let elements: Vec<_> = constant::element_areas(area, *count, scrolls)
                        .zip(literals.iter().zip(first))
                        .map(|(area, (literal, element))| ElementBox { area, literal: literal.clone(), opening: element.form.opening() })
                        .collect();
                    let plus = constant::plus_of(area);
                    // As wide as the place of the last element shown, as its lines draw it.
                    let places = (area.0, area.1, constant::places_width(elements.len()), height);
                    let scroll = scrolls.then_some(ArrayScroll { area, rows });
                    let in_box = constant::element_in_box(places.2, first.first(), family_of(node));
                    Some(ArrayBox { elements, count: *count, places, plus, element_ty: element_ty.clone(), in_box, scroll })
                }
                _ => {
                    // No name, which no command could scroll by: the lines that its box holds (never in practice).
                    if let Some((_, _, _, height)) = sized.value {
                        shapes.extend(rows.into_iter().take(constant::lines_in(height)).flatten());
                    }
                    None
                }
            },
            home: None,
            times_named: match &node.kind {
                Kind::Constant { times_named, .. } => *times_named,
                _ => 0,
            },
            open_wire: matches!(node.kind, Kind::Constant { open_wire: true, .. }),
            category: match (&node.kind, sized.category, command_names.get(index).and_then(Option::as_deref)) {
                (Kind::Call { category: Some((param, category)), .. }, Some((x, y, width, height)), Some(name)) if !name.is_empty() => {
                    let text = if category.form == crate::constant::Form::Hole { String::new() } else { category.text.clone() };
                    Some(CategoryBox { area: (at.x + x, at.y + y, width, height), text, to: format!("{name}.{param}") })
                }
                _ => None,
            },
            values: match (&node.per_value, command_names.get(index).and_then(Option::as_deref)) {
                // Not a block that the `terminals` section of a function draws, which can place its values anywhere; a
                // primitive (`string.concat`, `errors.merge`) takes them from its first place down, one each (A.2).
                (Some(per_value), Some(name))
                    if !node.standard && !name.is_empty() && !matches!(&node.kind, Kind::Call { block: Some(_), primitive: None, .. }) =>
                {
                    match per_value {
                        graph::PerValue::Array => name.to_owned(),
                        graph::PerValue::Param(param) => format!("{name}.{param}"),
                    }
                }
                _ => String::new(),
            },
            held: sized.held.iter().map(|(side, place)| (side.word().to_owned(), *place)).collect(),
            reach: sized.reach,
            above: sized.above,
            below: sized.below,
            generics: type_args.map(|types| types.variables.iter().map(|&name| name.to_owned()).collect()).unwrap_or_default(),
            types: type_args.map(|types| types.written.clone()).unwrap_or_default(),
            unit_glyph,
            unit_written: unit_glyph && matches!(&node.kind, Kind::Call { glyph: Some(graph::Glyph::Unit(_)), .. }),
            coarse: sized.coarse,
        });
        let placed = Some(drawing.placed.len() - 1);
        // A named constant that a drag could bring back onto its terminal: its box as it would be there (notation 2.7).
        if let Kind::Constant { value, literal: Some(_), unnamed: true, enlarged: None, reader: Some(reader), .. } = &node.kind {
            let boxed = constant::ConstantBox::of(value, family_of(node));
            homes.insert(*reader, (drawing.placed.len() - 1, (boxed.width, boxed.height)));
        }
        let half = style::terminal() / 2;
        let first_hint = drawing.hints.len();
        for (terminal, &(dx, dy)) in node.inputs.iter().zip(&sized.inputs).chain(node.outputs.iter().zip(&sized.outputs)) {
            // Of a square, up to the edge, where the area of the terminal inside starts (`frame_hints`).
            let half = if dx < 0 || dx > width { half.max(crossing::terminal_at()) } else { half };
            // Outside of a clause is the array or the range that the loop goes through, not the element of its name.
            let name = terminal.seldom().walks.as_deref().unwrap_or(&terminal.name);
            drawing.hints.push(hint_at((name, terminal), (at.x + dx, at.y + dy), half, placed, within(node.body)));
        }
        // The terminal inside of a value that no arm reads, which the arms in tabs share.
        if let Kind::Structure(structure) = &node.kind
            && titles.tabs.contains(&index)
        {
            for (terminal, &(dx, dy)) in structure.unread.iter().filter_map(|&input| node.inputs.get(input).zip(sized.inputs.get(input))) {
                let at = (at.x + dx + 2 * crossing::terminal_at(), at.y + dy);
                drawing.hints.push(hint_at((&terminal.name, terminal), at, crossing::terminal_at(), placed, within(node.body)));
            }
        }
        // The tooltip of an input says the whole conversion that the pill of its wire shows in part (notation 4.2).
        for terminal in 0..node.inputs.len().min(sized.inputs.len()) {
            if let Some(hint) = drawing.hints.get_mut(first_hint + terminal) {
                say_converted(&mut hint.text, conversions.get(&graph::End::Node { node: index, terminal }));
            }
        }
        drawing.groups.push(Group {
            node: node.key.clone(),
            title: title(&node.kind),
            shapes,
            arm: None,
            wire: None,
            placed,
            within: within(node.body),
            terminals: None,
        });
        for ((arm, shapes), &body) in arms.into_iter().zip(&node.bodies) {
            drawing.groups.push(Group {
                node: String::new(),
                title: String::new(),
                shapes,
                arm: Some(arm),
                wire: None,
                placed,
                within: within(body),
                terminals: None,
            });
        }
        // The squares of a `match`, over the wires of its margins.
        let (shapes, fine) = squares.listed();
        if !shapes.is_empty() {
            drawing.groups.push(Group {
                node: String::new(),
                title: String::new(),
                shapes,
                arm: None,
                wire: None,
                placed,
                within: within(node.body),
                terminals: Some(TerminalsOf { arm: None, fine, over_wires: Vec::new(), defaults: Vec::new() }),
            });
        }
        for found in tabs {
            let arm_of = |rank: usize| node.bodies.get(rank).and_then(|&body| within(body));
            let Some(arm) = arm_of(found.arm) else { continue };
            let when = match found.when {
                Some(rank) => match arm_of(rank) {
                    Some(when) => Some(when),
                    None => continue,
                },
                None => None,
            };
            let (x, y, width, height) = found.at;
            let (shown, other, kind, caption, channel) = (found.shown, found.other, found.kind, found.caption, found.channel);
            drawing.tabs.push(Tab { arm, structure: drawing.placed.len() - 1, x, y, width, height, shown, other, when, kind, caption, channel });
        }
        for &body in &node.bodies {
            if let Some(list) = wires.get_mut(body) {
                append_wires(drawing, body, std::mem::take(list), &mut group_of);
            }
            drawing.groups.extend(edges(body, placed, &mut drawing.hints));
        }
    }
    let context = ports::Context {
        graph,
        placement,
        terminals: &terminals,
        shared: &shared,
        tabs: &titles.tabs,
        placed_of: &placed_of,
        command_names: &command_names,
        function_outputs: &function_outputs,
        within: &within,
        types,
        field_pills: &field_pills,
        homes: &homes,
        group_of: &group_of,
    };
    ports::build(&context, drawing);
    ports::owners(graph, &placed_of)
}

/// A group of the wires of a value, with its wires in their order, the style of each, whether it is an order and the stub
/// of the field it reads.
type GroupOfWires = (Group, Vec<(usize, WireStyle, bool, Option<routing::FieldStub>)>);

/// The groups of the wires of a body after the others, each wire of each group noted in the routing of the body, with how
/// it is drawn, for the preview of a drag (architecture 12.4), and in `group_of`, for the ports, by its body and its index.
fn append_wires(drawing: &mut Drawing, body: usize, groups: Vec<GroupOfWires>, group_of: &mut HashMap<(usize, usize), usize>) {
    if let Some(routing) = drawing.routing.get_mut(body) {
        routing.drawn.resize(routing.ends.len(), None);
    }
    for (group, wires) in groups {
        let index = drawing.groups.len();
        drawing.groups.push(group);
        group_of.extend(wires.iter().map(|&(wire, ..)| ((body, wire), index)));
        let Some(routing) = drawing.routing.get_mut(body) else { continue };
        for (wire, style, order, stub) in wires {
            if let Some(slot) = routing.drawn.get_mut(wire) {
                *slot = Some(routing::WireDrawn { style, order, group: index, stub });
            }
        }
    }
}

/// The extent of the drawing: everything, and the margin around it; a node that the file places left of the frame or
/// above it moves the whole drawing (spec 11).
fn extent_and_margin(placement: &place::Placement, drawing: &mut Drawing) {
    // The extent: everything, and the margin around it (cli.md 7.2). The frame of the function counts, though it is not
    // drawn: the drawing keeps its place on the grid.
    let (mut right, mut bottom) = (0i64, 0i64);
    let (mut left, mut top) = (i64::MAX, i64::MAX);
    let function_frame = placement.frames.first().map(|frame| Shape::Rect {
        x: frame.x,
        y: frame.y,
        width: frame.width,
        height: frame.height,
        radius: 0,
        paint: Paint::stroke("frame.stroke", 0),
    });
    for shape in drawing.loose.iter().chain(function_frame.iter()).chain(drawing.groups.iter().flat_map(|group| group.shapes.iter())) {
        let (x0, y0, x1, y1) = extent(shape);
        (left, top, right, bottom) = (left.min(x0), top.min(y0), right.max(x1), bottom.max(y1));
    }
    if left == i64::MAX {
        (left, top) = (style::margin(), style::margin());
    }
    // A node that the file places left of the frame or above it moves the whole drawing; so do the squares and the defaults
    // outside of the frame (notation 2), by whole steps of the grid, so that the frame stays on it whatever their width.
    let (dx, dy) = (size::up((style::margin() - left).max(0)), (style::margin() - top).max(0));
    if dx > 0 || dy > 0 {
        shift(drawing, dx, dy);
    }
    drawing.bodies = placement
        .frames
        .iter()
        .map(|frame| BodyDrawn {
            axis: frame.axis.map(|axis| axis + dy),
            from_file: frame.from_file,
            frame: (frame.x + dx, frame.y + dy, frame.width, frame.height),
            header: frame.header,
            least: frame.least,
            size: frame.size,
            origin: (frame.origin.0 + dx, frame.origin.1 + dy),
            owner: None,
            looping: false,
            each: false,
            parallel: false,
            continue_on_error: false,
            events: false,
            handle: false,
            arm: String::new(),
            undrawn_names: BTreeMap::new(),
            walls: Vec::new(),
            leaves: Vec::new(),
        })
        .collect();
    drawing.width = right + dx + style::margin();
    drawing.height = bottom + dy + style::margin();
}

/// Moves everything that the drawing draws by `dx` and `dy`, in hundredths.
pub(crate) fn shift(drawing: &mut Drawing, dx: i64, dy: i64) {
    drawing.loose = std::mem::take(&mut drawing.loose).into_iter().map(|shape| moved(shape, dx, dy)).collect();
    for group in &mut drawing.groups {
        group.shapes = std::mem::take(&mut group.shapes).into_iter().map(|shape| moved(shape, dx, dy)).collect();
        for (_, points) in group.wire.iter_mut().flat_map(|wire| wire.readers.iter_mut()) {
            points.iter_mut().for_each(|point| *point = (point.0 + dx, point.1 + dy));
        }
    }
    let move_area = |(x, y, ..): &mut Area| (*x, *y) = (*x + dx, *y + dy);
    let move_box = |area: &mut Option<Area>| area.iter_mut().for_each(move_area);
    for placed in &mut drawing.placed {
        (placed.x, placed.y) = (placed.x + dx, placed.y + dy);
        move_box(&mut placed.constant);
        move_box(&mut placed.label_box);
        move_box(&mut placed.name_box);
        move_box(&mut placed.element_box);
        // The boxes that the editor reads, which `placed.constant` holds or stands beside.
        placed.category.iter_mut().for_each(|category| move_area(&mut category.area));
        placed.home.iter_mut().for_each(|home| move_area(&mut home.area));
        if let Some(array) = &mut placed.array {
            array.elements.iter_mut().for_each(|element| move_area(&mut element.area));
            move_area(&mut array.plus);
            move_area(&mut array.places);
            if let Some(scroll) = &mut array.scroll {
                move_area(&mut scroll.area);
                for row in &mut scroll.rows {
                    *row = std::mem::take(row).into_iter().map(|shape| moved(shape, dx, dy)).collect();
                }
            }
        }
    }
    for hint in &mut drawing.hints {
        (hint.x, hint.y) = (hint.x + dx, hint.y + dy);
    }
    for port in &mut drawing.ports {
        (port.x, port.y) = (port.x + dx, port.y + dy);
        move_box(&mut port.constant);
        move_box(&mut port.tag);
        move_box(&mut port.square);
        port.pills.iter_mut().for_each(|pill| move_area(&mut pill.area));
    }
    for anchor in &mut drawing.trace.anchors {
        *anchor = (anchor.0 + dx, anchor.1 + dy);
    }
    for node in &mut drawing.trace.nodes {
        if let values::PlanKind::Loop { counter, .. } = &mut node.kind {
            *counter = (counter.0 + dx, counter.1 + dy, counter.2 + dx);
        }
    }
    for tab in &mut drawing.tabs {
        (tab.x, tab.y) = (tab.x + dx, tab.y + dy);
        tab.shown = std::mem::take(&mut tab.shown).into_iter().map(|shape| moved(shape, dx, dy)).collect();
        tab.other = std::mem::take(&mut tab.other).into_iter().map(|shape| moved(shape, dx, dy)).collect();
    }
}

/// The label of a structure, above its frame (notation 3.1).
fn sized_label(node: &graph::Node<'_>, at: &place::NodeAt) -> Option<Shape> {
    let label = node.label.as_ref()?;
    let text = Text::new(&format!("{label}:"), crate::size::any_text(), crate::size::medium());
    Some(text.at(at.x, at.y - style::label_above() - size::line_height(crate::size::medium()) / 2, "ink.muted"))
}

/// The title of the frame of the function: its keyword, then its name, as the text writes it and as a structure shows its
/// keyword in its header (notation 2; decision of the owner, 2026-11-16).
fn function_title(name: &str) -> String {
    format!("fn {name}")
}

/// The widths that titles need: the name of the function, a header and its badge, the patterns of an arm, the tabs of a
/// structure in tabs; and which structures are in tabs.
fn titles(graph: &Graph<'_>, view: &ViewState) -> place::Titles {
    let mut titles = place::Titles { bodies: vec![0; graph.bodies.len()], structures: HashMap::new(), tabs: HashSet::new(), unread: HashMap::new() };
    if view.tabs {
        for (index, node) in graph.nodes.iter().enumerate() {
            if let Kind::Structure(structure) = &node.kind
                && matches!(structure.kind, StructureKind::Match | StructureKind::Handle | StructureKind::Events)
                && !view.unfolded.contains(&node.stable)
            {
                titles.tabs.insert(index);
            }
        }
    }
    let header_width = |structure: &graph::Structure| header_width(&structure.header, structure.badge, Family::of(structure));
    for (index, body) in graph.bodies.iter().enumerate() {
        let width = match body.owner.and_then(|owner| graph.nodes.get(owner)).map(|owner| &owner.kind) {
            // In tabs, an arm has no title: its tab names it.
            _ if body.owner.is_some_and(|owner| titles.tabs.contains(&owner)) => 0,
            None => 2 * style::label_start() + Text::new(&function_title(&body.caption), crate::size::any_text(), crate::size::large()).width,
            Some(Kind::Structure(structure)) if matches!(structure.kind, StructureKind::Loop | StructureKind::For) => header_width(structure),
            Some(_) => 2 * style::label_start() + Text::new(&body.caption, crate::size::any_text(), crate::size::medium()).width,
        };
        if let Some(slot) = titles.bodies.get_mut(index) {
            *slot = width;
        }
    }
    for (index, node) in graph.nodes.iter().enumerate() {
        if let Kind::Structure(structure) = &node.kind
            && matches!(structure.kind, StructureKind::Match | StructureKind::Handle | StructureKind::Events)
        {
            let mut width = header_width(structure);
            // The tabs widen the frame no more than a selector and the room of the `+` need: when they do not hold, it
            // stands for them (notation 5.2).
            if titles.tabs.contains(&index) {
                let captions: Vec<&str> = node.bodies.iter().filter_map(|&body| graph.bodies.get(body)).map(|body| body.caption.as_str()).collect();
                width = width.max(tabs_width(&captions));
            }
            titles.structures.insert(index, width);
            titles.unread.extend(place::unread_labels(node, structure).iter().map(|(_, label)| label.reach()).max().map(|reach| (index, reach)));
        }
    }
    titles
}

/// The width that the tabs of a structure need, with their margins and the room of the `+` after them: their row, or a
/// selector when it is wider; nothing without tabs.
fn tabs_width(captions: &[&str]) -> i64 {
    if captions.is_empty() {
        return 0;
    }
    let row: i64 = captions.iter().map(|caption| tab_width(caption) + style::tab_gap()).sum();
    2 * style::label_start() + (row - style::tab_gap()).min(selector_least()) + plus_room()
}

/// The room of the `+` that the canvas draws after the last tab, or the `›` of a selector (notation 2.7, 5.2): a gap,
/// and a square as high as a tab. The row leaves it free at its end, so that the `+` stays in the frame; an image does
/// not draw it, and keeps the same room.
pub fn plus_room() -> i64 {
    style::tab_gap() + style::tab_height()
}

/// The width that the title of a structure needs: its mark, its text and its badge, with their margins.
fn header_width(header: &str, badge: Option<&str>, family: Family) -> i64 {
    let header = Text::new(header, crate::size::any_text(), crate::size::large()).width;
    let badge =
        badge.map_or(0, |badge| style::grid() + Text::new(badge, crate::size::any_text(), crate::size::medium()).width + 2 * style::padding());
    2 * style::label_start() + mark_room(Some(family)) + header + badge
}

/// The least width of a selector, from the values of the notation: its two steps, as wide as a tab is high, a gap on
/// each side of its title, and a title that holds 13 cells, 6 of the arm and 7 of ` ▾ 1/5`, and its padding: with the
/// defaults 2 × 20 + 2 × 4 + 78.27 (13 × 1233 × 10 / 2048) + 2 × 4 = 134.27.
fn selector_least() -> i64 {
    let cells = labcraft_types::text::width(13, crate::size::medium()).unwrap_or(0);
    2 * style::tab_height() + 2 * style::tab_gap() + cells + 2 * style::padding()
}

/// The title of an arm, for its tab: whether it waits on a notifier, and whether it holds a name that `check` does not know.
#[derive(Clone, Copy, Default)]
struct Caption<'t> {
    text: &'t str,
    channel: bool,
    unknown: bool,
}

/// The tabs of a `match`, a `handle` or an `events` in tabs (notation 5.2), in the row under its header, from `x` at
/// `y`, in the width `room` less the room of the `+` ([`plus_room`]): a tab per arm when they hold; else a selector,
/// `‹ State.Init ▾ 1/5 ›`, its steps to the arm before and after, its title a list of the arms, each part shown with the
/// arm it stands for. The title of an arm that
/// waits on a notifier is in the colour of channels, shown or not (5.3).
fn tab_row(captions: &[Caption<'_>], (x, y): (i64, i64), room: i64, stroke: Token, fill: Token) -> Vec<TabShapes> {
    let room = room - plus_room();
    let height = style::tab_height();
    let middle = y + height / 2;
    const RADIUS: i64 = 300;
    let rect = |x: i64, width: i64, paint| Shape::Rect { x, y, width, height, radius: RADIUS, paint };
    // The tab of the arm shown is open at the bottom, onto the arm: its outline with its top corners rounded (a corner
    // by one point on its arc), down to the line under the row, which the fill of the frame hides between its sides.
    let open = |x: i64, width: i64| {
        let (r, c, outline) = (RADIUS, RADIUS * 29 / 100, style::outline());
        let points = vec![
            (x, y + height),
            (x, y + r),
            (x + c, y + c),
            (x + r, y),
            (x + width - r, y),
            (x + width - c, y + c),
            (x + width, y + r),
            (x + width, y + height),
        ];
        vec![
            Shape::Rect {
                x: x + outline,
                y: y + height - outline,
                width: width - 2 * outline,
                height: 2 * outline,
                radius: 0,
                paint: Paint::fill(fill),
            },
            Shape::Poly { points, closed: false, paint: Paint::stroke(stroke, outline) },
        ]
    };
    let row: i64 = captions.iter().map(|caption| tab_width(caption.text) + style::tab_gap()).sum::<i64>() - style::tab_gap();
    let ink = |channel: bool, otherwise: Token| if channel { "wire.channel" } else { otherwise };
    let mut tabs = Vec::new();
    if row <= room {
        let mut tab_x = x;
        for (rank, &Caption { text: caption, channel, unknown }) in captions.iter().enumerate() {
            let text = Text::new(caption, crate::size::any_text(), crate::size::medium());
            let width = tab_width(caption);
            let mut shown = open(tab_x, width);
            shown.extend(title_of(&text, tab_x + style::padding(), middle, unknown, ink(channel, "node.title")));
            let mut other = vec![rect(tab_x, width, Paint::stroke("frame.divider", style::outline()))];
            other.extend(title_of(&text, tab_x + style::padding(), middle, unknown, ink(channel, "ink.muted")));
            let caption = labcraft_types::cut_text(caption).into_owned();
            tabs.push(TabShapes { at: (tab_x, y, width, height), shown, other, arm: rank, when: None, kind: TabKind::Tab, caption, channel });
            tab_x += width + style::tab_gap();
        }
        return tabs;
    }
    let count = captions.len();
    let step = height;
    let name_x = x + step + style::tab_gap();
    let name_width = (room - 2 * (step + style::tab_gap())).max(step);
    let next_x = name_x + name_width + style::tab_gap();
    let glyph = |text: &str, at: i64| Text::new(text, 1, crate::size::medium()).centred(at + step / 2, middle, "node.title");
    for (rank, &Caption { text: caption, channel, unknown }) in captions.iter().enumerate() {
        // `▾ 2/9` after the title, which is cut to what is left.
        let count_text = format!(" \u{25BE} {}/{count}", rank + 1);
        let tail = Text::new(&count_text, crate::size::any_text(), crate::size::medium());
        let cell = labcraft_types::text::width(1, crate::size::medium()).unwrap_or(1).max(1);
        let cells = u64::try_from((name_width - 2 * style::padding() - tail.width).max(0) / cell).unwrap_or(0);
        let title = Text::new(caption, cells, crate::size::medium());
        let mut shown = vec![rect(name_x, name_width, Paint::both("tab.fill", stroke, style::outline()))];
        shown.extend(title_of(&title, name_x + style::padding(), middle, unknown, ink(channel, "node.title")));
        shown.push(tail.shown_from(name_x + style::padding() + title.width, middle, "ink.muted", shape::Detail::Title));
        let caption = labcraft_types::cut_text(caption).into_owned();
        tabs.push(TabShapes {
            at: (name_x, y, name_width, height),
            shown,
            other: Vec::new(),
            arm: rank,
            when: Some(rank),
            kind: TabKind::Name,
            caption: caption.clone(),
            channel,
        });
        // Its steps: to the arm before and after, round.
        for (target, at, text) in [((rank + count - 1) % count, x, "\u{2039}"), ((rank + 1) % count, next_x, "\u{203A}")] {
            let shapes = vec![rect(at, step, Paint::stroke("frame.divider", style::outline())), glyph(text, at)];
            let (caption, channel) = captions.get(target).map(|of| (labcraft_types::cut_text(of.text).into_owned(), of.channel)).unwrap_or_default();
            tabs.push(TabShapes {
                at: (at, y, step, height),
                shown: shapes.clone(),
                other: shapes,
                arm: target,
                when: Some(rank),
                kind: TabKind::Step,
                caption,
                channel,
            });
        }
    }
    tabs
}

/// The title of an arm from `x`, in `ink`, or as a name that `check` does not know (notation 3.4).
fn title_of(title: &Text, x: i64, middle: i64, unknown: bool, ink: Token) -> Vec<Shape> {
    if unknown { size::unknown_name(title, x, middle, shape::Detail::Title) } else { vec![title.shown_from(x, middle, ink, shape::Detail::Title)] }
}

/// The width of the tab of an arm.
fn tab_width(caption: &str) -> i64 {
    Text::new(caption, crate::size::any_text(), crate::size::medium()).width + 2 * style::padding()
}

/// An arm: its title, and its shapes.
type ArmShapes = (String, Vec<Shape>);

/// A tab or a part of a selector: where it is, its shapes shown and not, the rank of the arm it shows, the rank of the
/// arm while which it shows, its kind, the title of its arm and whether that arm waits on a notifier.
struct TabShapes {
    at: (i64, i64, i64, i64),
    shown: Vec<Shape>,
    other: Vec<Shape>,
    arm: usize,
    when: Option<usize>,
    kind: TabKind,
    caption: String,
    channel: bool,
}

/// A frame: its box, its title in its header, a badge. The frame of the function is a plain outline on the canvas (notation
/// 5, 8); a structure has its fill, a band under its header in `band`, and the edge of its family (notation 5).
fn frame_shapes(frame: &place::FrameAt, title: &Text, badge: Option<&str>, family: Option<Family>, (stroke, band): (Token, Token)) -> Vec<Shape> {
    let mut shapes = match family {
        None => vec![Shape::Rect {
            x: frame.x,
            y: frame.y,
            width: frame.width,
            height: frame.height,
            radius: style::radius(),
            paint: Paint::stroke(stroke, style::outline()),
        }],
        Some(family) => structure_edge(frame, family, stroke, band),
    };
    let (titled, start) = title_shapes(frame, title, family, stroke);
    shapes.extend(titled);
    if let Some(badge) = badge {
        let middle = frame.y + frame.header / 2;
        let text = Text::new(badge, crate::size::any_text(), crate::size::medium());
        let x = start + title.width + style::grid();
        shapes.push(Shape::Rect {
            x,
            y: middle - style::grid(),
            width: text.width + 2 * style::padding(),
            height: 2 * style::grid(),
            radius: 300,
            paint: Paint::fill("badge.fill"),
        });
        shapes.push(text.at(x + style::padding(), middle, "badge.text"));
    }
    shapes
}

/// The mark of a kind of structure where the kind is chosen (notation 2.7, the list and `Palette`), in a square of `side`
/// centred on the origin: that of its title, and for a loop, which has none there, the snake of its edge.
pub fn structure_mark(kind: StructureKind, side: i64) -> Vec<Shape> {
    let stroke = head_colours(kind).0;
    let family = Family::of_kind(kind);
    if family != Family::Loop {
        return family_mark(family, (0, 0), side, stroke);
    }
    // In thousandths of the side: round the box clockwise from its top, the head over its top-left corner.
    let at = |(x, y): (i64, i64)| (x * side / 1000, y * side / 1000);
    let edge = [(50, -380), (330, -380), (450, -260), (450, 260), (330, 380), (-330, 380), (-450, 260), (-450, -260), (-330, -380), (-250, -380)];
    vec![
        Shape::Poly { points: edge.into_iter().map(at).collect(), closed: false, paint: Paint::stroke(stroke, 150) },
        Shape::Poly { points: [(-270, -590), (-270, -170), (0, -380)].into_iter().map(at).collect(), closed: true, paint: Paint::fill(stroke) },
    ]
}

/// The edge and the band of a structure of `kind`: those of an error for a `handle` (notation 5.2).
fn head_colours(kind: StructureKind) -> (Token, Token) {
    if kind == StructureKind::Handle { ("wire.error", "frame.band.error") } else { ("frame.stroke", "frame.band") }
}

/// The band of a structure not made yet, with its title, the line under its tabs and its tabs, the first shown, in its box
/// `area`; `depth`: that of the frame it goes in, whose ground shows through.
fn head_shapes(head: &Head, (x, y, width, height): (i64, i64, i64, i64), depth: u32) -> Vec<Shape> {
    let (stroke, band) = head_colours(head.kind);
    let family = Family::of_kind(head.kind);
    let frame = place::FrameAt { x, y, width, height, header: style::frame_header(), depth, ..place::FrameAt::default() };
    let mut shapes = band_shapes(&frame, band);
    shapes.extend(title_shapes(&frame, &Text::new(&head.title, crate::size::any_text(), crate::size::large()), Some(family), stroke).0);
    if !head.tabs.is_empty() {
        let gap = (style::tab_row() - style::tab_height()).max(0);
        let top = y + style::frame_header() + gap;
        let line = top + style::tab_height();
        shapes.push(Shape::Poly {
            points: vec![(x, line), (x + width, line)],
            closed: false,
            paint: Paint::stroke("frame.divider", style::outline()),
        });
        let captions: Vec<Caption<'_>> = head.tabs.iter().map(|tab| Caption { text: tab, channel: head.channel, unknown: false }).collect();
        let tabs = tab_row(&captions, (x + style::label_start(), top), width - 2 * style::label_start(), stroke, frame_fill(depth));
        shapes.extend(tabs.into_iter().flat_map(|tab| match (tab.when, tab.arm) {
            (None | Some(0), 0) => tab.shown,
            (None, _) | (Some(0), _) => tab.other,
            _ => Vec::new(),
        }));
    }
    shapes
}

/// The band under the header of a frame, its top corners rounded as the frame's, its bottom straight; none without a header.
fn band_shapes(frame: &place::FrameAt, band: Token) -> Vec<Shape> {
    let (x, y, width) = (frame.x, frame.y, frame.width);
    let header = frame.header.min(frame.height);
    if header <= 0 {
        return Vec::new();
    }
    let half = header / 2;
    vec![
        Shape::Rect { x, y, width, height: header, radius: style::frame_radius(), paint: Paint::fill(band) },
        Shape::Rect { x, y: y + half, width, height: header - half, radius: 0, paint: Paint::fill(band) },
    ]
}

/// The mark of the family of a frame and its title, in its header, and where the title starts.
fn title_shapes(frame: &place::FrameAt, title: &Text, family: Option<Family>, stroke: Token) -> (Vec<Shape>, i64) {
    let middle = frame.y + frame.header / 2;
    let mut start = frame.x + style::label_start();
    let mut shapes = Vec::new();
    if let Some(family) = family {
        shapes.extend(family_mark(family, (start + style::frame_mark() / 2, middle), style::frame_mark(), stroke));
        start += mark_room(Some(family));
    }
    shapes.push(title.shown_from(start, middle, "node.title", shape::Detail::Title));
    (shapes, start)
}

/// The box of a structure (notation 5): its fill, a band under its header, and its edge: a line of `frame.choice_edge`
/// for a `match`, a `handle` or an `events`, the snake of a loop ([`snake`]).
fn structure_edge(frame: &place::FrameAt, family: Family, stroke: Token, band: Token) -> Vec<Shape> {
    let (x, y, width, height) = (frame.x, frame.y, frame.width, frame.height);
    let radius = style::frame_radius();
    let fill = frame_fill(frame.depth);
    let mut shapes = vec![Shape::Rect { x, y, width, height, radius, paint: Paint::fill(fill) }];
    shapes.extend(band_shapes(frame, band));
    if matches!(family, Family::Choice | Family::Wait) {
        shapes.push(Shape::Rect { x, y, width, height, radius, paint: Paint::stroke(stroke, style::choice_edge()) });
    } else {
        shapes.extend(snake(frame, stroke));
    }
    shapes
}

/// The edge of a loop (notation 5.1): a line of `frame.loop_edge` round its box, clockwise from its top, back over its
/// top-left corner to a head that points at where the line starts, a gap before it: the snake that bites its tail. The
/// head is 2.5 times as wide as the line and 2 times as long, 1.5 times its width after the corner, and the gap is its
/// width (10, 8, 6 and 4 for a line of 4). A rounded corner goes through three points of its arc, every 22.5 degrees.
fn snake(frame: &place::FrameAt, stroke: Token) -> Vec<Shape> {
    let (x, y, width, height) = (frame.x, frame.y, frame.width, frame.height);
    let edge = style::loop_edge();
    let r = style::frame_radius().min(width / 2).min(height / 2).max(0);
    let (head_width, head_long) = (edge * 5 / 2, edge * 2);
    let neck = x + r + edge * 3 / 2;
    let tip = neck + head_long;
    let tail = (tip + edge).min(x + width - r).max(tip);
    // A corner from the direction `from` to the direction `to`, both from its centre, by the cosine and the sine of
    // 22.5, 45 and 67.5 degrees, in thousandths.
    const ARC: [(i64, i64); 3] = [(924, 383), (707, 707), (383, 924)];
    let corner = |(cx, cy): (i64, i64), (fx, fy): (i64, i64), (tx, ty): (i64, i64)| {
        ARC.map(|(cos, sin)| (cx + r * (cos * fx + sin * tx) / 1000, cy + r * (cos * fy + sin * ty) / 1000))
    };
    let (right, bottom) = (x + width, y + height);
    let mut points = vec![(tail, y), (right - r, y)];
    points.extend(corner((right - r, y + r), (0, -1), (1, 0)));
    points.extend([(right, y + r), (right, bottom - r)]);
    points.extend(corner((right - r, bottom - r), (1, 0), (0, 1)));
    points.extend([(right - r, bottom), (x + r, bottom)]);
    points.extend(corner((x + r, bottom - r), (0, 1), (-1, 0)));
    points.extend([(x, bottom - r), (x, y + r)]);
    points.extend(corner((x + r, y + r), (-1, 0), (0, -1)));
    points.extend([(x + r, y), (neck, y)]);
    let head = vec![(tip, y), (neck, y + head_width / 2), (neck, y - head_width / 2)];
    vec![
        Shape::Poly { points, closed: false, paint: Paint::stroke(stroke, edge) },
        Shape::Poly { points: head, closed: true, paint: Paint::fill(stroke) },
    ]
}

/// The family of a structure, which its edge and a mark before its title show at every zoom (notation 5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Family {
    /// `loop`, `for`: no mark, its edge says it (the snake).
    Loop,
    /// `match`, `handle`: a stem that splits at a right angle, `-⊏`.
    Choice,
    /// `for parallel`: the snake, and two arrows, `⇉`, which tell it from a `for`.
    Parallel,
    /// `events`: the edge of a choice, and an hourglass, `⧗`, the structure that waits (notation 5.3).
    Wait,
}

impl Family {
    fn of(structure: &graph::Structure) -> Family {
        if structure.parallel { Family::Parallel } else { Family::of_kind(structure.kind) }
    }

    /// That of a new structure of `kind`, which is not parallel.
    fn of_kind(kind: StructureKind) -> Family {
        match kind {
            StructureKind::Match | StructureKind::Handle => Family::Choice,
            StructureKind::Events => Family::Wait,
            StructureKind::Loop | StructureKind::For => Family::Loop,
        }
    }
}

/// What the mark of a family takes before the title: its square and a gap, or nothing without a mark (the function,
/// a loop).
fn mark_room(family: Option<Family>) -> i64 {
    match family {
        None | Some(Family::Loop) => 0,
        Some(Family::Choice | Family::Parallel | Family::Wait) => style::frame_mark() + style::padding(),
    }
}

/// The mark of a family in a square of `side` centred on `(cx, cy)`, in the color of the frame (notation 5).
fn family_mark(family: Family, (cx, cy): (i64, i64), side: i64, stroke: Token) -> Vec<Shape> {
    // In thousandths of the side, from the middle of the square.
    let at = |x: i64, y: i64| (cx + x * side / 1000, cy + y * side / 1000);
    let line = |points: Vec<(i64, i64)>| Shape::Poly { points, closed: false, paint: Paint::stroke(stroke, 150) };
    match family {
        Family::Loop => Vec::new(),
        Family::Choice => vec![line(vec![at(-500, 0), at(-100, 0)]), line(vec![at(500, -400), at(-100, -400), at(-100, 400), at(500, 400)])],
        Family::Parallel => [-300, 300]
            .into_iter()
            .flat_map(|y| [line(vec![at(-500, y), at(400, y)]), line(vec![at(150, y - 250), at(400, y), at(150, y + 250)])])
            .collect(),
        // Two triangles point to point, closed by their bases: the hourglass.
        Family::Wait => vec![Shape::Poly {
            points: vec![at(-350, -450), at(350, -450), at(-350, 450), at(350, 450)],
            closed: true,
            paint: Paint::stroke(stroke, 150),
        }],
    }
}

/// Shapes of a list that follow one another: from one, up to another, by their ranks.
type Stretch = (usize, usize);

/// The terminals of the frame of a body on its edges, their names inside (notation 2, 5). They are drawn over the wires
/// of the body, which leave a terminal from its centre: the terminal covers the end of its wire, and the name with its
/// unit lies on a ground of the fill of the frame, from the terminal to where the wire was routed from, so that the
/// wire shows when the name does not (notation 7). The default of an input of the function stands outside, before its square (2).
/// Those of a loop and of the function are the squares on its edge (5), which come first, with
/// what [`TerminalsOf`] says of their shapes; `arm` is the title of the arm whose frame it is.
fn frame_terminals(body: &graph::BodyOf, frame: &place::FrameAt, arm: Option<String>) -> (Vec<Shape>, TerminalsOf) {
    let mut squares = crossing::Drawn::default();
    let mut shapes = Vec::new();
    let mut over_wires: Vec<Stretch> = Vec::new();
    let mut defaults: Vec<(String, Stretch)> = Vec::new();
    for (side, terminals, heights) in [(false, &body.left, &frame.left), (true, &body.right, &frame.right)] {
        let x = if side { frame.x + frame.width } else { frame.x };
        for (terminal, &at_height) in terminals.iter().zip(heights) {
            let y = frame.y + at_height;
            // An outer value crosses one edge, the frame's, and so does a `yield`: an arm has the name alone (notation 5.2).
            let crossing = Crossing::of(terminal);
            if let Some(crossing) = &crossing {
                squares.join(crossing.drawn((x, y), side));
            } else if !terminal.bare() {
                shapes.extend(edge_terminal(terminal, x, y));
            }
            if let Some((default, out)) = place::default_outside(terminal) {
                let boxed = shapes.len();
                shapes.extend(default.shapes(x - out, y));
                if !terminal.is_required() {
                    // Its line comes last.
                    defaults.push((terminal.terminal.name.clone(), (boxed, shapes.len() - 1)));
                }
            }
            let label = place::TerminalLabel::of(terminal);
            let at = label.at(side, x);
            let start = at.name;
            // From the terminal to the line of the constant, or to where the route starts; on the right, from where it ends.
            // It stops an outline short of the terminal, so that it never covers its outline. Without a terminal, only under
            // the name: the wire of the margin shows up to it.
            let reach = match &crossing {
                Some(crossing) => crossing.reach_inside() + style::outline(),
                None if terminal.bare() => (label.start - style::padding()).max(0),
                None => edge_reach(terminal, Some(side)) + style::outline(),
            };
            let (from, to) = match (side, &label.constant) {
                (false, Some(_)) => (x + reach, at.named + style::padding() / 2),
                (false, None) => (x + reach, at.named + style::padding()),
                (true, Some(_)) => (start - style::padding(), at.constant),
                (true, None) => (start - style::padding(), x - reach),
            };
            let named = shapes.len();
            shapes.extend(name_on_ground(&label, &at, y, (from, to), frame_fill(frame.depth)));
            over_wires.push((named, shapes.len()));
            if let Some(constant) = &label.constant {
                // On the right, its line goes to its terminal; on the left its name stands between them, and the line
                // goes from the name to the box.
                let ends = match side {
                    false => ((at.named + style::padding() / 2, y), (at.constant, y)),
                    true => {
                        let end = if terminal.bare() { 0 } else { crate::constant::lead_end(terminal.terminal.family) };
                        ((at.constant + constant.width, y), (x - crossing.as_ref().map_or(0, |_| crossing::terminal_at()) - end, y))
                    }
                };
                shapes.push(constant.lead(ends.0, ends.1));
                let boxed = shapes.len();
                shapes.extend(constant.shapes(at.constant, y));
                over_wires.push((boxed, shapes.len()));
            }
        }
    }
    on_ground(&mut shapes, frame_fill(frame.depth));
    let (mut all, fine) = squares.listed();
    // After the squares.
    for (from, to) in over_wires.iter_mut().chain(defaults.iter_mut().map(|(_, stretch)| stretch)) {
        (*from, *to) = (*from + all.len(), *to + all.len());
    }
    all.extend(shapes);
    (all, TerminalsOf { arm, fine, over_wires, defaults })
}

/// Where the outer values that an arm in tabs reads and what it yields are: at the terminals inside of the squares of its
/// structure, which every arm shares (notation 5.2), by body, on its right or not, and by terminal. An arm unfolded has its
/// own where its margin starts.
fn in_tabs_at(graph: &Graph<'_>, titles: &place::Titles, placement: &place::Placement, sized: &[size::Sized]) -> ports::Shared {
    let mut shared = ports::Shared::new();
    for &index in &titles.tabs {
        let (Some(node), Some(Some(at)), Some(sized)) = (graph.nodes.get(index), placement.nodes.get(index), sized.get(index)) else { continue };
        let Kind::Structure(structure) = &node.kind else { continue };
        let inside = 2 * crossing::terminal_at();
        for (input, &(x, y)) in sized.inputs.iter().enumerate().skip(structure.header_inputs()) {
            for &(arm, left) in structure.inputs_at.get(input).map_or(&[][..], Vec::as_slice) {
                if let Some(&body) = node.bodies.get(arm) {
                    shared.insert((body, false, left), (at.x + x + inside, at.y + y));
                }
            }
        }
        for &body in &node.bodies {
            let yields = graph.bodies.get(body).map_or(0, |body| body.right.len());
            for (output, &(x, y)) in sized.outputs.iter().enumerate().take(yields) {
                shared.insert((body, true, output), (at.x + x - inside, at.y + y));
            }
        }
    }
    shared
}

/// How far a terminal on the edge of a frame reaches from it (`edge_terminal`): inside the frame for a terminal on its left
/// (`right` false) or on its right, or either way with `None`. Measured on its shapes, so that the brackets of an array
/// (notation 4.1) are inside it.
fn edge_reach(terminal: &graph::FrameTerminal, right: Option<bool>) -> i64 {
    let reach = |(x0, _, x1, _): (i64, i64, i64, i64)| match right {
        Some(false) => x1,
        Some(true) => -x0,
        None => x1.max(-x0),
    };
    edge_terminal(terminal, 0, 0).iter().map(extent).map(reach).max().unwrap_or(0)
}

/// A terminal on the edge of a frame, in the shape of its family; what crosses the edge of a loop or of the function is a square ([`Crossing`]).
fn edge_terminal(terminal: &graph::FrameTerminal, x: i64, y: i64) -> Vec<Shape> {
    let family = terminal.terminal.family;
    match terminal.edge {
        // An element parameter: the mark of an element across the edge, which no wire leaves (notation 3.1).
        graph::Edge::Element => size::element_mark(family, x, y, style::terminal() * 12 / 10),
        _ => size::terminal(family, x, y, 100, false),
    }
}

/// The name of a terminal of a frame, with its unit, where `at` puts them at the height `y`, over a ground of `fill` from `from` to `to`.
fn name_on_ground(label: &place::TerminalLabel, at: &place::LabelAt, y: i64, (from, to): (i64, i64), fill: Token) -> impl Iterator<Item = Shape> {
    let height = size::line_height(crate::size::medium());
    let mut name = label.name.shown_from(at.name, y, "node.title", shape::Detail::Name);
    if let Shape::Text { ground, .. } = &mut name {
        *ground = Some(Ground { token: fill, x: from, y: y - height / 2, width: (to - from).max(0), height });
    }
    let unit = label.unit.as_ref().map(|unit| match label.unknown_type {
        true => size::unknown_name(unit, at.unit, y, shape::Detail::Name),
        false => vec![unit.shown_from(at.unit, y, "ink.muted", shape::Detail::Name)],
    });
    std::iter::once(name).chain(unit.into_iter().flatten())
}

/// The size of a block and where its inputs and outputs are.
type Terminals<'a> = ((i64, i64), &'a [(i64, i64)], &'a [(i64, i64)]);

/// A structure: its frame with its header, the terminals of its bodies; the selector, the notches and the outputs of a
/// `match` on its own edges, its arms unfolded, each apart, with its title, its tabs; and the squares on its edges.
fn structure_shapes(
    graph: &Graph<'_>,
    node: &graph::Node<'_>,
    structure: &graph::Structure,
    placement: &place::Placement,
    (at, over): (&place::NodeAt, i64),
    ((width, height), inputs, outputs): Terminals<'_>,
    in_tabs: bool,
) -> (Vec<Shape>, Vec<ArmShapes>, Vec<TabShapes>, crossing::Drawn) {
    let mut squares = crossing::Drawn::default();
    let title = Text::new(&structure.header, crate::size::any_text(), crate::size::large());
    let (stroke, band) = head_colours(structure.kind);
    match structure.kind {
        StructureKind::Loop | StructureKind::For => {
            let Some(frame) = node.bodies.first().and_then(|index| placement.frames.get(*index)) else {
                return (Vec::new(), Vec::new(), Vec::new(), squares);
            };
            let mut shapes = frame_shapes(frame, &title, structure.badge, Some(Family::of(structure)), (stroke, band));
            for (index, &(x, y)) in inputs.iter().enumerate() {
                if let Some(constant) = place::outside_constant(graph, node, structure, index) {
                    shapes.extend(constant.shapes(at.x + x, at.y + y));
                }
            }
            (shapes, Vec::new(), Vec::new(), squares)
        }
        StructureKind::Match | StructureKind::Handle | StructureKind::Events => {
            // Its arms have no box: they are at the level of its frame (notation 5.2).
            let depth = node.bodies.first().and_then(|index| placement.frames.get(*index)).map_or(1, |frame| frame.depth);
            // Its header stands as high as an arm that grows upward needs (`Sized::over`).
            let outer = place::FrameAt {
                x: at.x,
                y: at.y - over,
                width,
                height: height + over,
                header: style::frame_header(),
                depth,
                ..place::FrameAt::default()
            };
            let mut shapes = frame_shapes(&outer, &title, structure.badge, Some(Family::of(structure)), (stroke, band));
            // The selector, or the terminals of an `events`, with their pills, then the squares of the outer values that the
            // arms read and of the outputs that they give.
            for (index, (input, &(x, y))) in node.inputs.iter().zip(inputs).enumerate() {
                if let Some(crossing) = place::crossing_in(graph, node, structure, index) {
                    squares.join(crossing.drawn((at.x, at.y + y), false));
                } else {
                    shapes.extend(size::terminal(input.family, at.x + x, at.y + y, 100, false));
                }
                if let Some(constant) = place::outside_constant(graph, node, structure, index) {
                    shapes.extend(constant.shapes(at.x + x, at.y + y));
                }
            }
            // The name of a value that nothing reads, once for all the arms, on the fill of the frame: each could read it.
            let arms_at = node.bodies.first().and_then(|&body| placement.frames.get(body)).map_or(at.x, |frame| frame.x);
            for (input, label) in place::unread_labels(node, structure) {
                let Some(&(_, y)) = inputs.get(input) else { continue };
                let found = label.at(false, arms_at);
                let ends = (found.name - style::padding(), found.named + style::padding());
                shapes.extend(name_on_ground(&label, &found, at.y + y, ends, frame_fill(depth)));
            }
            for (output, &(_, y)) in node.outputs.iter().zip(outputs) {
                squares.join(Crossing::passing(output).drawn((at.x + width, at.y + y), true));
            }
            let mut arms = Vec::new();
            // A line across the frame: under the tabs, between two arms unfolded.
            // Inside the edge, which it does not cover.
            let inset = style::choice_edge() / 2;
            let divider = |y: i64| Shape::Poly {
                points: vec![(at.x + inset, y), (at.x + width - inset, y)],
                closed: false,
                paint: Paint::stroke("frame.divider", style::outline()),
            };
            let tabs = if in_tabs {
                let bodies = node.bodies.iter().filter_map(|&index| graph.bodies.get(index));
                let captions: Vec<Caption<'_>> =
                    bodies.map(|body| Caption { text: &body.caption, channel: body.channel, unknown: body.unknown }).collect();
                // At the bottom of their row: a gap under the band, of `tabs.row` less `tabs.height`, none when a tab is
                // higher than its row (each value is set alone, notation 10).
                let gap = (style::tab_row() - style::tab_height()).max(0);
                let row = (at.x + style::label_start(), at.y - over + style::frame_header() + gap);
                // A line across the frame under the tabs: the arm shown starts below it, and its tab opens onto it.
                shapes.push(divider(row.1 + style::tab_height()));
                tab_row(&captions, row, width - 2 * style::label_start(), stroke, frame_fill(depth))
            } else {
                Vec::new()
            };
            // One wall: an arm has no box, only its title where its box begins; unfolded, a line across the frame halfway
            // between two arms (notation 5.2).
            let mut above: Option<i64> = None;
            for &index in &node.bodies {
                let (Some(body), Some(frame)) = (graph.bodies.get(index), placement.frames.get(index)) else { continue };
                let mut arm_shapes = Vec::new();
                if !in_tabs {
                    if let Some(bottom) = above {
                        shapes.push(divider((bottom + frame.y) / 2));
                    }
                    above = Some(frame.y + frame.height);
                    let caption = Text::new(&body.caption, crate::size::any_text(), crate::size::medium());
                    let ink = if body.channel { "wire.channel" } else { "ink.muted" };
                    arm_shapes.extend(title_of(&caption, frame.x + style::label_start(), frame.y + frame.header / 2, body.unknown, ink));
                }
                arms.push((body.pattern.clone(), arm_shapes));
            }
            (shapes, arms, tabs, squares)
        }
    }
}

/// The box that a shape covers, in hundredths, `(left, top, right, bottom)`: the one box of a shape (architecture 12.4), by
/// which the canvas hits, culls and fits what it draws.
pub fn extent(shape: &Shape) -> (i64, i64, i64, i64) {
    match shape {
        Shape::Rect { x, y, width, height, .. } => (*x, *y, x + width, y + height),
        Shape::Circle { x, y, radius, .. } => (x - radius, y - radius, x + radius, y + radius),
        Shape::Poly { points, .. } => {
            points.iter().fold((i64::MAX, i64::MAX, i64::MIN, i64::MIN), |(a, b, c, d), &(x, y)| (a.min(x), b.min(y), c.max(x), d.max(y)))
        }
        Shape::Text { x, y, size, width, .. } => (*x, y - size::line_height(*size), x + width, *y),
        Shape::Icon { x, y, width, height, .. } => (*x, *y, x + width, y + height),
        Shape::Outline { x, y, extent: (left, top, right, bottom), .. } => (x + left, y + top, x + right, y + bottom),
        Shape::Wire { points, style } => {
            let half = style.width.max(600) / 2;
            let (a, b, c, d) =
                points.iter().fold((i64::MAX, i64::MAX, i64::MIN, i64::MIN), |(a, b, c, d), &(x, y)| (a.min(x), b.min(y), c.max(x), d.max(y)));
            (a - half, b - half, c + half, d + half)
        }
    }
}

/// A shape moved by `(dx, dy)`.
pub fn moved(shape: Shape, dx: i64, dy: i64) -> Shape {
    match shape {
        Shape::Rect { x, y, width, height, radius, paint } => Shape::Rect { x: x + dx, y: y + dy, width, height, radius, paint },
        Shape::Circle { x, y, radius, paint } => Shape::Circle { x: x + dx, y: y + dy, radius, paint },
        Shape::Poly { points, closed, paint } => Shape::Poly { points: points.into_iter().map(|(x, y)| (x + dx, y + dy)).collect(), closed, paint },
        Shape::Text { x, y, size, width, runs, detail, ground } => Shape::Text {
            x: x + dx,
            y: y + dy,
            size,
            width,
            runs,
            detail,
            ground: ground.map(|ground| Ground { x: ground.x + dx, y: ground.y + dy, ..ground }),
        },
        Shape::Icon { x, y, width, height, icon } => Shape::Icon { x: x + dx, y: y + dy, width, height, icon },
        Shape::Outline { x, y, outline, extent, paint } => Shape::Outline { x: x + dx, y: y + dy, outline, extent, paint },
        Shape::Wire { points, style } => Shape::Wire { points: points.into_iter().map(|(x, y)| (x + dx, y + dy)).collect(), style },
    }
}

/// The exact type of what a wire carries: that of the terminal it leaves.
fn source_type(graph: &Graph<'_>, of: &graph::BodyOf, from: &graph::End) -> String {
    match *from {
        graph::End::Node { node, terminal } => {
            graph.nodes.get(node).and_then(|node| node.outputs.get(terminal)).map(|terminal| terminal.ty_text.clone())
        }
        graph::End::Left(index) => of.left.get(index).map(|terminal| terminal.terminal.ty_text.clone()),
        _ => None,
    }
    .unwrap_or_default()
}

/// What the tooltip of a terminal says (notation 3.2, 4.1): `timeout: duration`, and `default: 2 s` on a second line for
/// an input that no argument wires; each part cut at 200 code points (cli.md 7.2).
fn hint_text(name: &str, terminal: &graph::Terminal) -> String {
    let mut text = labcraft_types::cut_text(name).into_owned();
    if !terminal.ty_text.is_empty() {
        text.push_str(": ");
        text.push_str(&terminal.ty_text);
    }
    if let Some(default) = &terminal.seldom().default {
        text.push_str("\ndefault: ");
        text.push_str(&labcraft_types::cut_text(default));
    }
    if terminal.seldom().unread {
        text.push_str("\nnothing inside reads it yet");
    }
    text
}

/// The family of the value of a node, that of its first output: for a named constant, the ink of its box.
fn family_of(node: &graph::Node<'_>) -> graph::Family {
    node.outputs.first().map_or(graph::Family { base: Base::Unknown, dimensions: 0 }, |output| output.family)
}

/// A tooltip around a terminal at (`x`, `y`), under the name given: at least 8 across, so that a small terminal is easy to reach.
fn hint_at((name, terminal): (&str, &graph::Terminal), (x, y): (i64, i64), half: i64, placed: Option<usize>, within: Option<usize>) -> Hint {
    let half = half.max(400);
    Hint { x: x - half, y: y - half, width: 2 * half, height: 2 * half, text: hint_text(name, terminal), placed, within, selects: None }
}

/// Each node as an editing command names it (commands.md 9.2), by its index in the graph: its label or the name of its
/// line, `#close`, `dmm`; else `@N`, the line where it starts, for a node with no name (`docs/cli.md`, 4.3) and for a name
/// that several lines have (two arms, or a line that draws no node, `d = w`), by which a command finds no node alone. None
/// when the file does not say its line.
fn command_names(graph: &Graph<'_>) -> Vec<Option<String>> {
    let name = |node: &graph::Node<'_>| if node.alone { Some(node.key.clone()) } else { (node.line > 0).then(|| format!("@{}", node.line)) };
    graph.nodes.iter().map(name).collect()
}

/// The conversions on the wires of `body` into each terminal, each one whole and once, in the order of the text (notation 4.2).
fn conversions_into<'g>(graph: &'g Graph<'_>, body: usize) -> HashMap<graph::End, Vec<&'g str>> {
    let mut found: HashMap<graph::End, Vec<&str>> = HashMap::new();
    for (index, wire) in graph.bodies.get(body).into_iter().flat_map(|of| &of.wires).enumerate() {
        if let Some(conversion) = graph.pills.get(&(body, index)).and_then(|pill| pill.conversion.as_deref()) {
            let into = found.entry(wire.to).or_default();
            if !into.contains(&conversion) {
                into.push(conversion);
            }
        }
    }
    found
}

/// Adds to the tooltip of a terminal the conversions of the values that reach it, a line each.
fn say_converted(tooltip: &mut String, conversions: Option<&Vec<&str>>) {
    for conversion in conversions.into_iter().flatten() {
        tooltip.push_str("\nconverted: ");
        tooltip.push_str(conversion);
    }
}

/// The tooltips of the terminals of the frame of a body: a terminal on the right that a converted value reaches (an output, a
/// `next`, a `yield`, a `collect`, a `last`) says the whole conversion, as an input of a node does (notation 4.2). Of a square, it
/// is that of the terminal inside; its area goes to the edge, where that of the terminal outside starts.
fn frame_hints(
    graph: &Graph<'_>,
    body: usize,
    frame: &place::FrameAt,
    shared: &ports::Shared,
    placed: Option<usize>,
    within: Option<usize>,
) -> Vec<Hint> {
    let mut hints = Vec::new();
    let Some(of) = graph.bodies.get(body) else { return hints };
    let converted = conversions_into(graph, body);
    for (side, terminals, heights) in [(false, &of.left, &frame.left), (true, &of.right, &frame.right)] {
        let x = if side { frame.x + frame.width } else { frame.x };
        for (index, (terminal, &height)) in terminals.iter().zip(heights).enumerate() {
            let shared = shared.get(&(body, side, index)).copied();
            // An arm unfolded has no notch of its own (notation 5.2): nothing there to hover.
            if terminal.bare() && terminal.edge == graph::Edge::Notch && shared.is_none() {
                continue;
            }
            let at = shared.unwrap_or_else(|| terminal.stands((x, frame.y + height), side));
            // Of a square, up to the edge, where the area of the terminal outside starts.
            let half = if shared.is_some() || terminal.crosses() { crossing::terminal_at() } else { edge_reach(terminal, Some(side)).max(700) };
            let mut hint = hint_at((&terminal.terminal.name, &terminal.terminal), at, half, placed, within);
            if side {
                say_converted(&mut hint.text, converted.get(&graph::End::Right(index)));
            }
            if terminal.is_required() {
                hint.text.push_str("\nno default: a call gives it");
            }
            // The part of a square of the function that is outside, where no terminal of a node says it.
            if body == 0 && terminal.crosses() {
                let x = if side { hint.x + hint.width } else { hint.x - hint.width };
                hints.push(Hint { x, ..hint.clone() });
            }
            // The terminals of the function, which `view.select` names; an input and an output of one name (R-2) apart.
            hint.selects = match terminal.edge {
                graph::Edge::Input | graph::Edge::Element if body == 0 => Some(format!("input {}", terminal.terminal.name)),
                graph::Edge::Output if body == 0 => Some(format!("output {}", terminal.terminal.name)),
                _ => None,
            };
            hints.push(hint);
        }
    }
    hints
}

/// Whether a body is an arm of a `match` or a `handle`, which has no box and no notch of its own (notation 5.2).
fn is_arm(graph: &Graph<'_>, of: &graph::BodyOf) -> bool {
    of.owner.and_then(|owner| graph.nodes.get(owner)).is_some_and(
        |owner| matches!(&owner.kind, Kind::Structure(structure) if matches!(structure.kind, StructureKind::Match | StructureKind::Handle | StructureKind::Events)),
    )
}

/// The branches of a net as drawn: one that leaves a terminal of the frame, `from_left`, or reaches one, `to_right` by
/// branch, goes on to its centre, under its name (`frame_terminals`); the frame goes from `frame.0` to `frame.1` across. The
/// route stops at the name, so that the name never moves a channel. `across`: by branch, how far the terminals are from the
/// edges where it starts and ends (`place::across`); at a structure, the wire stops at the terminal outside.
pub(crate) fn to_frame_terminals(
    frame: Option<(i64, i64)>,
    from_left: bool,
    to_right: &[bool],
    across: &[(i64, i64)],
    branches: &[Vec<(i64, i64)>],
) -> Vec<Vec<(i64, i64)>> {
    let Some((left, right)) = frame else { return branches.to_vec() };
    branches
        .iter()
        .enumerate()
        .map(|(at, branch)| {
            // The end of the route moves to the terminal when its segment is level, which it is when it leaves or reaches a
            // side; otherwise a segment is added. Nothing else is simplified: the waypoints of a `via` stay (spec 11).
            let mut points = branch.clone();
            let level = |a: Option<&(i64, i64)>, b: Option<&(i64, i64)>| matches!((a, b), (Some(a), Some(b)) if a.1 == b.1);
            let (start, stop) = across.get(at).copied().unwrap_or_default();
            if !from_left {
                // Not when it turns before: it goes on under the terminal.
                if let Some(&next) = points.get(1)
                    && let Some(first) = points.first_mut().filter(|first| first.1 == next.1 && first.0 + start < next.0)
                {
                    first.0 += start;
                }
            } else if let Some(&(_, y)) = points.first() {
                let left = left + start;
                if level(points.first(), points.get(1))
                    && let Some(first) = points.first_mut()
                {
                    *first = (left, y);
                } else {
                    points.insert(0, (left, y));
                }
            }
            if !to_right.get(at).copied().unwrap_or(false) {
                if let Some(&before) = points.len().checked_sub(2).and_then(|before| points.get(before))
                    && let Some(last) = points.last_mut().filter(|last| last.1 == before.1 && last.0 - stop > before.0)
                {
                    last.0 -= stop;
                }
            } else if let Some(&(_, y)) = points.last() {
                let right = right - stop;
                let last = points.len().saturating_sub(1);
                if last > 0
                    && level(points.get(last - 1), points.get(last))
                    && let Some(end) = points.last_mut()
                {
                    *end = (right, y);
                } else {
                    points.push((right, y));
                }
            }
            points
        })
        .collect()
}

/// The wires of a net as drawn, its branches as [`to_frame_terminals`] gives them and the style of each: the trunk once,
/// each branch from where it leaves those before it; then its junctions, in the colour of the first.
pub(crate) fn net_shapes(branches: &[Vec<(i64, i64)>], styles: &[WireStyle], junctions: &[(i64, i64)]) -> Vec<Shape> {
    let mut shapes: Vec<Shape> = styles
        .iter()
        .zip(route::parts(branches))
        .filter(|(_, points)| points.len() > 1)
        .map(|(&style, points)| Shape::Wire { points, style })
        .collect();
    if let Some(first) = styles.first() {
        shapes.extend(junctions.iter().map(|&(x, y)| Shape::Circle { x, y, radius: 300, paint: Paint::fill(first.token) }));
    }
    shapes
}

/// The fill of a frame at a depth of nesting (notation 8): the function has none, it is on the canvas.
pub(crate) fn frame_fill(depth: u32) -> Token {
    match depth.min(4) {
        0 => "canvas.fill",
        1 => "frame.fill.1",
        2 => "frame.fill.2",
        3 => "frame.fill.3",
        _ => "frame.fill.4",
    }
}

/// The wires of a body, one group per value: its branches, each from the source to one reader, the trunk drawn by each,
/// and its junction points (notation 2.2, 4); with each group, its wires in their order, the style of each and whether
/// it is an order.
fn wire_groups(
    graph: &Graph<'_>,
    body: usize,
    (placement, routes): (&place::Placement, &[Vec<route::Routed>]),
    sized: &[size::Sized],
    sources: &values::Sources,
    (names, function_outputs): (&[Option<String>], &HashSet<&str>),
    twice: &Twice,
) -> (Vec<GroupOfWires>, PillsPlaced) {
    let (Some(of), Some(routes)) = (graph.bodies.get(body), routes.get(body)) else { return (Vec::new(), HashMap::new()) };
    let core = frame_fill(placement.frames.get(body).map_or(0, |frame| frame.depth));
    // What a name must not cover: the nodes of the body, its wires, the pills.
    let mut obstacles = names::Obstacles::default();
    for &node in &of.nodes {
        let (Some(Some(at)), Some(found)) = (placement.nodes.get(node), sized.get(node)) else { continue };
        obstacles.rect(at.x - found.left, at.y - found.above, at.x + found.width + found.right, at.y + found.height + found.below);
        // And the block itself: the lanes of its bottom side run inside what the node reserves, under it (#254).
        obstacles.rect(at.x, at.y, at.x + found.width, at.y + found.height);
        // The terminals of the frames of a structure reach past its edges.
        for &inner in graph.nodes.get(node).map_or(&[][..], |found| &found.bodies[..]) {
            if let (Some(inner_of), Some(frame)) = (graph.bodies.get(inner), placement.frames.get(inner)) {
                frame_obstacles(inner_of, frame, false, &mut obstacles);
            }
        }
    }
    // The terminals of its own frame and their names inside.
    if let Some(frame) = placement.frames.get(body) {
        frame_obstacles(of, frame, true, &mut obstacles);
    }
    for routed in routes {
        for branch in &routed.branches {
            for pair in branch.windows(2) {
                if let (Some(&a), Some(&b)) = (pair.first(), pair.get(1)) {
                    obstacles.segment(a, b);
                }
            }
        }
    }
    for open in placement.opens.get(body).into_iter().flatten() {
        for pair in open.path.windows(2) {
            if let (Some(&a), Some(&b)) = (pair.first(), pair.get(1)) {
                obstacles.segment(a, b);
            }
        }
    }
    // The number of each `collect`, `last` and `yield` on the right, among those of its kind.
    let mut counted = (0usize, 0usize, 0usize);
    let ordinals: Vec<usize> = of
        .right
        .iter()
        .map(|terminal| match terminal.edge {
            graph::Edge::Collect => {
                counted.0 += 1;
                counted.0 - 1
            }
            graph::Edge::Yield => {
                counted.1 += 1;
                counted.1 - 1
            }
            graph::Edge::Last => {
                counted.2 += 1;
                counted.2 - 1
            }
            _ => 0,
        })
        .collect();
    // The pill of each wire, just before its reader, where the reader keeps it: past the pill of a neighbour when it
    // steps outward (notation 3.2).
    let mut pills: HashMap<usize, Vec<Shape>> = HashMap::new();
    // The pill of a field, and the family of the field where it is not that of its wire: past the pill, a stub of that
    // family up to the terminal (notation 2.7, "A field of a struct").
    let mut stubs: HashMap<usize, routing::FieldStub> = HashMap::new();
    let mut placed: PillsPlaced = HashMap::new();
    let places = pill_places(graph, body, sized);
    // The pills at each point where a wire ends, by their wire.
    let mut rows: HashMap<(i64, i64), BTreeMap<usize, Area>> = HashMap::new();
    for routed in routes {
        for (&wire, branch) in routed.wires.iter().zip(&routed.branches) {
            let (Some(pill), Some(&(reach, down)), Some(&end)) = (graph.pills.get(&(body, wire)), places.get(&wire), branch.last()) else {
                continue;
            };
            let text = Text::new(&pill.text, crate::size::label_line(), crate::size::medium());
            // Left of a terminal of the left side, on the wire, or right of one of the right side, on its last horizontal
            // (#680); on a terminal of the top or the bottom side, above or below the block, about the last vertical of the
            // wire, where a constant would be (#568).
            let (start, middle) = (end.0 - reach, end.1 + down);
            let area = (start, middle - style::pill_height() / 2, size::pill_width(&text), style::pill_height());
            obstacles.rect(area.0, area.1, area.0 + area.2, area.1 + area.3);
            rows.entry(end).or_default().insert(wire, area);
            if let Some(field) = &pill.field {
                if let Some(family) = field.family.filter(|&family| of.wires.get(wire).is_some_and(|wire| wire.family != family)) {
                    let past = Some(size::wire_style(family, core));
                    stubs.insert(wire, routing::FieldStub { pill: from_end(area, end), past, row: None, array: None });
                }
                if field.reader.is_some() {
                    placed.insert((body, wire), area);
                }
            }
            pills.entry(wire).or_default().extend(size::wire_pill(&text, start, middle, pill.conversion.is_some(), pill.unknown));
        }
    }
    // Where a wire ends at a point with the pill of another one, or with several, the first in the text nearest the point, it stops at the
    // outermost pill, and the piece between two pills is that of the wire that enters the inner one: so no wire is over the pill of another. Where
    // it is an element of an array written there, none is over the box of the array either: what enters it stops at its outer edge.
    let arrays = array_boxes(graph, body, sized);
    let past_them = past_pills(graph, body);
    let no_pills = BTreeMap::new();
    for routed in routes {
        for (&wire, branch) in routed.wires.iter().zip(&routed.branches) {
            // One that goes past the pills reaches the terminal itself.
            let Some(&end) = branch.last().filter(|_| !past_them.contains_key(&wire)) else { continue };
            let (row, array) = (rows.get(&end).unwrap_or(&no_pills), arrays.get(&wire).copied());
            let alone = row.len() == 1 && row.contains_key(&wire);
            if alone && array.is_none() {
                continue;
            }
            let Some(outermost) = row.last_key_value().map(|(_, &area)| from_end(area, end)).or(array) else { continue };
            // A wire without a pill (`v` of `[v, s.low]`) goes no further, nor does that of the outermost pill.
            let next = row.get(&wire).and_then(|_| row.range(wire + 1..).next()).map(|(_, &area)| from_end(area, end));
            let nearest = row.first_key_value().is_some_and(|(&first, _)| first == wire);
            let own = of.wires.get(wire).map(|wire| size::wire_style(wire.family, core));
            let past = stubs.get(&wire).map_or(own, |stub| stub.past).filter(|_| nearest);
            let pill = row.get(&wire).map_or(outermost, |&area| from_end(area, end));
            stubs.insert(wire, routing::FieldStub { pill, past, row: (!alone).then_some((outermost, next)), array });
        }
    }
    let groups = routes
        .iter()
        .filter_map(|routed| {
            // The wires of a net all leave one end. A value read as an order (`after:`) and as a value is led by its
            // wires of data, whichever reader comes first (notation 4.1, 4.3): they go before the orders, each kind in
            // its order, so that its paint, its junctions, its trunk, its name, its source and the place of its bubble
            // are those of the value, and an order is dotted only from where it leaves the trunk.
            let is_order = |wire: usize| of.wires.get(wire).is_none_or(|wire| wire.family.base == graph::Base::Order);
            let mut ranked: Vec<usize> = (0..routed.wires.len()).collect();
            ranked.sort_by_key(|&index| routed.wires.get(index).is_none_or(|&wire| is_order(wire)));
            let routed = &route::Routed {
                wires: ranked.iter().filter_map(|&index| routed.wires.get(index).copied()).collect(),
                branches: ranked.iter().filter_map(|&index| routed.branches.get(index).cloned()).collect(),
                right: ranked.iter().filter_map(|&index| routed.right.get(index).copied()).collect(),
                junctions: routed.junctions.clone(),
                via: routed.via,
            };
            let first = of.wires.get(*routed.wires.first()?)?;
            let style = size::wire_style(first.family, core);
            let styles: Vec<WireStyle> =
                routed.wires.iter().map(|&wire| of.wires.get(wire).map_or(style, |wire| size::wire_style(wire.family, core))).collect();
            let frame = placement.frames.get(body).map(|frame| (frame.x, frame.x + frame.width));
            let from_left = matches!(first.from, graph::End::Left(_));
            let to_right: Vec<bool> =
                routed.wires.iter().map(|&wire| of.wires.get(wire).is_some_and(|wire| matches!(wire.to, graph::End::Right(_)))).collect();
            let across: Vec<(i64, i64)> =
                routed.wires.iter().map(|&wire| of.wires.get(wire).map_or((0, 0), |wire| place::across(graph, of, sized, wire))).collect();
            let branches = to_frame_terminals(frame, from_left, &to_right, &across, &routed.branches);
            let wire_stubs: Vec<Option<routing::FieldStub>> = routed.wires.iter().map(|wire| stubs.get(wire).copied()).collect();
            let pills_cut: Vec<Option<routing::FieldStub>> =
                wire_stubs.iter().zip(&routed.branches).map(|(stub, branch)| Some(stub.as_ref()?.at(*branch.last()?))).collect();
            let mut shapes = stubbed_net_shapes(&branches, &styles, &routed.junctions, &pills_cut);
            for wire in &routed.wires {
                shapes.extend(pills.remove(wire).unwrap_or_default());
            }
            // The name of the first wire that does not read an output bound by a second name (`n = x`), else that of the first one.
            let namer = routed.wires.iter().filter_map(|&wire| of.wires.get(wire)).find(|wire| !wire.by_output).unwrap_or(first);
            let value = namer.name.split('.').next().unwrap_or_default().to_owned();
            // A wire that leaves a terminal of the frame already named the same has no name at its start, nor one that
            // leaves a constant node that shows its name (notation 2.7, 4, B1). Nor on the last segment of a branch that ends
            // at a terminal of the frame named the same, `next s` for `s`.
            let named_at_start = match first.from {
                graph::End::Left(index) => of.left.get(index).is_some_and(|terminal| terminal.terminal.name == value),
                graph::End::Node { node, .. } => {
                    graph.nodes.get(node).is_some_and(|node| matches!(node.kind, graph::Kind::Constant { unnamed: false, .. }))
                }
                _ => false,
            };
            let named_at_end: Vec<bool> = routed
                .wires
                .iter()
                .map(|&wire| match of.wires.get(wire).map(|wire| wire.to) {
                    Some(graph::End::Right(index)) => of.right.get(index).is_some_and(|terminal| {
                        let name = &terminal.terminal.name;
                        *name == value || (terminal.edge == graph::Edge::Register && name.strip_prefix("next ") == Some(value.as_str()))
                    }),
                    _ => false,
                })
                .collect();
            let token = size::name_token(first.family);
            shapes.extend(wire_names(&value, token, &routed.branches, (named_at_start, &named_at_end[..]), &mut obstacles));
            let from = terminal_form(graph, of, body, &first.from, true, &ordinals);
            let mut to: Vec<String> = routed
                .wires
                .iter()
                .filter_map(|&wire| of.wires.get(wire))
                .filter_map(|wire| terminal_form(graph, of, body, &wire.to, false, &ordinals))
                .collect();
            to.dedup();
            let wires_of = || routed.wires.iter().filter_map(|&wire| of.wires.get(wire));
            // Each wire as a command names it, by reader: the whole value (`named`) and each branch (`branches`).
            let by_reader: Vec<Option<WireName>> = routed
                .wires
                .iter()
                .map(|&wire| of.wires.get(wire).and_then(|wire| wire_name(graph, of, body, wire, names, function_outputs, twice)))
                .collect();
            let mut named: Vec<WireName> = by_reader.iter().flatten().cloned().collect();
            named.dedup();
            let stable = |end: &graph::End| stable_of(graph, end);
            let mut to_nodes: Vec<String> = wires_of().filter_map(|wire| stable(&wire.to)).collect();
            to_nodes.dedup();
            let readers = routed
                .wires
                .iter()
                .zip(&branches)
                .map(|(&wire, branch)| {
                    let form = of.wires.get(wire).and_then(|wire| terminal_form(graph, of, body, &wire.to, false, &ordinals));
                    (form, branch.clone())
                })
                .collect();
            let error = routed.wires.iter().filter_map(|&wire| of.wires.get(wire)).any(|wire| wire.family == graph::Family::ERROR);
            // A value that enters by a notch shows outside, where it starts (notation 6.1); an order carries none.
            let starts =
                !matches!(first.from, graph::End::Left(index) if of.left.get(index).is_some_and(|terminal| terminal.edge == graph::Edge::Notch));
            let source = (first.family != graph::Family::ORDER).then(|| sources.get(&(body, first.from)).copied()).flatten();
            let drawn =
                routed.wires.iter().zip(&styles).zip(&wire_stubs).map(|((&wire, &style), &stub)| (wire, style, is_order(wire), stub)).collect();
            // Each list grew to more than it holds: a function can have tens of thousands of wires (#744).
            shapes.shrink_to_fit();
            to.shrink_to_fit();
            named.shrink_to_fit();
            to_nodes.shrink_to_fit();
            let group = Group {
                node: String::new(),
                title: String::new(),
                shapes,
                arm: None,
                wire: Some(WireOf {
                    body,
                    error,
                    via: routed.via,
                    value,
                    from,
                    to,
                    readers,
                    ty: source_type(graph, of, &first.from),
                    conversions: routed
                        .wires
                        .iter()
                        .filter_map(|&wire| graph.pills.get(&(body, wire)).and_then(|pill| pill.conversion.clone()))
                        .collect(),
                    source,
                    starts,
                    named,
                    from_node: stable(&first.from),
                    to_nodes,
                    entries: routed
                        .wires
                        .iter()
                        .map(|&wire| of.wires.get(wire).and_then(|wire| entry_wire(graph, of, body, wire, names, function_outputs)))
                        .collect(),
                    vias: routed.wires.iter().map(|&wire| graph.vias.contains_key(&(body, wire))).collect(),
                    arm_sources: routed
                        .wires
                        .iter()
                        .map(|&wire| {
                            of.wires
                                .get(wire)
                                .filter(|wire| to_a_source(graph, wire))
                                .and_then(|wire| command_wire(graph, of, body, wire, names, function_outputs))
                        })
                        .collect(),
                    branches: branches_of(graph, of, body, (&routed.wires, &by_reader), names, function_outputs),
                    left_open: None,
                    open: None,
                }),
                placed: None,
                within: None,
                terminals: None,
            };
            Some((group, drawn))
        })
        .collect();
    (groups, placed)
}

/// Where the pill of each field on a wire into an input is drawn, by its body and its wire: before a reader, or before the edge of a structure
/// ([`graph::PillField::reader`]).
type PillsPlaced = HashMap<(usize, usize), Area>;

/// Where the pill of each wire of `body` stands, by wire: how far left of the end of the wire it starts, and how far below that end its middle
/// is, as the block that the wire reaches keeps it (notation 3.2), or the right edge of the frame ([`right_pills`]).
pub(crate) fn pill_places(graph: &Graph<'_>, body: usize, sized: &[size::Sized]) -> HashMap<usize, (i64, i64)> {
    let mut places: HashMap<usize, (i64, i64)> = right_pills(graph, body).into_iter().map(|(wire, reach)| (wire, (reach, 0))).collect();
    // How many pills of each input are before this one, in the order of the text.
    let mut ranks: HashMap<(usize, usize), usize> = HashMap::new();
    for (index, wire) in graph.bodies.get(body).into_iter().flat_map(|of| &of.wires).enumerate() {
        let graph::End::Node { node, terminal } = wire.to else { continue };
        let Some(pills) = sized.get(node).and_then(|found| found.reaches.get(terminal)) else { continue };
        if graph.pills.contains_key(&(body, index)) {
            let rank = ranks.entry((node, terminal)).or_default();
            places.extend(pills.get(*rank).map(|&stands| (index, stands)));
            *rank += 1;
        }
    }
    places
}

/// The box of the array written at the end of each wire of `body` that one of its elements reads, by wire, from the end of the route of the wire:
/// outside the block that the wire reaches (notation 3.2), or past the name of a terminal on the right edge of the frame. None where the block
/// shows the array in its row (3.1).
pub(crate) fn array_boxes(graph: &Graph<'_>, body: usize, sized: &[size::Sized]) -> HashMap<usize, Area> {
    let Some(of) = graph.bodies.get(body) else { return HashMap::new() };
    let box_at = |end: graph::End| match end {
        graph::End::Node { node, terminal } => {
            let (found, sized) = (graph.nodes.get(node)?, sized.get(node)?);
            let &(x, y) = sized.inputs.get(terminal)?;
            if let Kind::Structure(structure) = &found.kind {
                return Some(place::outside_constant(graph, found, structure, terminal)?.area(x, 0));
            }
            found.inputs.get(terminal)?.constant.as_ref()?;
            let (left, top, width, height) = sized.constants.get(terminal).copied().flatten()?;
            let in_its_row = left >= 0 && top >= 0 && left + width <= sized.width && top + height <= sized.height;
            (!in_its_row).then_some((left - x, top - y, width, height))
        }
        graph::End::Right(terminal) => {
            let label = place::TerminalLabel::of(of.right.get(terminal).filter(|found| found.terminal.constant.is_some())?);
            let boxed = label.constant.as_ref()?;
            Some(boxed.area(label.at(true, 0).constant - label.route_end(), 0))
        }
        _ => None,
    };
    // Each end once: an array can have thousands of elements.
    let mut found: HashMap<graph::End, Option<Area>> = HashMap::new();
    of.wires.iter().enumerate().filter_map(|(index, wire)| Some((index, (*found.entry(wire.to).or_insert_with(|| box_at(wire.to)))?))).collect()
}

/// Puts the wires among `shapes`, those that go on from the box of an array to its terminal, on `ground`, the fill of the frame that they are in.
pub(crate) fn on_ground(shapes: &mut [Shape], ground: Token) {
    for shape in shapes {
        if let Shape::Wire { style, .. } = shape {
            *style = WireStyle { ground, core: style.core.map(|_| ground), ..*style };
        }
    }
}

/// `area`, from the end `end` of a wire.
fn from_end((x, y, width, height): Area, end: (i64, i64)) -> Area {
    (x - end.0, y - end.1, width, height)
}

/// The wires of a net as drawn, as [`net_shapes`] draws them, each branch cut at the pills before its end as its stub says (`stubs`, by
/// branch, at their place: [`routing::FieldStub::at`]), then what goes on past them (notation 2.7, "A field of a struct"; 3.3). The drawing
/// and the preview of a drag both draw a net so.
pub(crate) fn stubbed_net_shapes(
    branches: &[Vec<(i64, i64)>],
    styles: &[WireStyle],
    junctions: &[(i64, i64)],
    stubs: &[Option<routing::FieldStub>],
) -> Vec<Shape> {
    // Only a net with a stub is cut.
    if stubs.iter().all(Option::is_none) {
        return net_shapes(branches, styles, junctions);
    }
    let mut cut = branches.to_vec();
    let mut past = Vec::new();
    for ((branch, stub), &style) in cut.iter_mut().zip(stubs).zip(styles) {
        let Some(stub) = stub else { continue };
        let tail = match stub.row {
            None => cut_at(branch, stub.pill),
            // From the next pill outward to its own, then on to the terminal.
            Some((outermost, next)) => cut_before(branch, outermost).zip(next).and_then(|(mut rest, next)| {
                let tail = cut_at(&mut rest, stub.pill);
                past.extend(cut_at(&mut rest, next).map(|points| Shape::Wire { points, style }));
                tail
            }),
        };
        past.extend(tail.zip(stub.past).map(|(mut points, style)| {
            if let Some(array) = stub.array {
                cut_before(&mut points, array);
            }
            Shape::Wire { points, style }
        }));
    }
    let mut shapes = net_shapes(&cut, styles, junctions);
    shapes.extend(past);
    shapes
}

/// As [`cut_at`], but where `branch` enters the box `area` as it comes from its start: it keeps what comes before the box, and the rest is
/// given back, from that edge to the end.
fn cut_before(branch: &mut Vec<(i64, i64)>, area: Area) -> Option<Vec<(i64, i64)>> {
    branch.reverse();
    let start = cut_at(branch, area);
    branch.reverse();
    let mut start = start?;
    start.reverse();
    Some(std::mem::replace(branch, start))
}

/// Cuts `branch` where, from its end, it first meets the box `area`: it keeps what comes before, up to that edge, and the
/// rest is given back, from that edge to the end. None when it does not meet the box, or ends in it. The segments are
/// across or down, as the routes are (notation 2.2).
fn cut_at(branch: &mut Vec<(i64, i64)>, (x, y, width, height): Area) -> Option<Vec<(i64, i64)>> {
    let inside = |(px, py): (i64, i64)| px >= x && px <= x + width && py >= y && py <= y + height;
    if branch.last().is_none_or(|&end| inside(end)) {
        return None;
    }
    for at in (1..branch.len()).rev() {
        let (Some(&a), Some(&b)) = (branch.get(at - 1), branch.get(at)) else { return None };
        // From `b` toward `a`, the first point in the box: its edge on the side of `b`.
        let enter = if a.1 == b.1 && (y..=y + height).contains(&b.1) {
            let (low, high) = (a.0.min(b.0), a.0.max(b.0));
            let edge = if b.0 > x + width { x + width } else { x };
            (low <= edge && edge <= high).then_some((edge, b.1))
        } else if a.0 == b.0 && (x..=x + width).contains(&b.0) {
            let (low, high) = (a.1.min(b.1), a.1.max(b.1));
            let edge = if b.1 > y + height { y + height } else { y };
            (low <= edge && edge <= high).then_some((b.0, edge))
        } else {
            None
        };
        if let Some(enter) = enter {
            let mut tail = vec![enter];
            tail.extend(branch.drain(at..));
            branch.push(enter);
            return Some(tail);
        }
    }
    None
}

/// The open wires of a body (notation 2.7): each dashed in `mark.invalid` up to its hollow end, whatever it carries, and
/// the tooltip of that end. A group of its own, after the wires of its value: it has no reader, so nothing selects it yet.
fn open_wires(graph: &Graph<'_>, body: usize, placement: &place::Placement) -> Vec<(Group, Hint)> {
    let (Some(of), Some(paths), Some(opens)) = (graph.bodies.get(body), placement.opens.get(body), graph.opens.get(&body)) else { return Vec::new() };
    let frame = placement.frames.get(body);
    let ground = frame_fill(frame.map_or(0, |frame| frame.depth));
    let edges = frame.map(|frame| (frame.x, frame.x + frame.width));
    let style = WireStyle { token: "mark.invalid", width: style::width_data(), pattern: shape::Pattern::Dashed, core: None, ticks: 0, ground };
    let half = style::terminal() / 2;
    opens
        .iter()
        .zip(paths)
        .filter_map(|(open, placed)| {
            let path = &placed.path;
            let &(x, y) = path.last()?;
            // A branch starts at its junction, its first waypoint, on a wire of its value (notation 2.4, #853): a junction
            // point there, as where a wire leaves the others.
            let junction = placed.trunk.last().copied();
            let origin = frame.map_or((0, 0), |frame| frame.origin);
            let trunk = placed.trunk.iter().map(|&(x, y)| (x - origin.0, y - origin.1)).collect();
            let from_left = matches!(open.from, graph::End::Left(_)) && junction.is_none();
            // The end of a structure is where its route starts, on its edge, under the terminal outside.
            let start = if from_left { of.across(&open.from) } else { 0 };
            let points = to_frame_terminals(edges, from_left, &[], &[(start, 0)], std::slice::from_ref(path)).pop()?;
            let mut shapes = vec![
                Shape::Wire { points, style },
                // Hollow: the fill of the frame hides the end of the dashes in it.
                Shape::Circle { x, y, radius: half, paint: Paint::both(ground, "mark.invalid", style::width_data()) },
            ];
            shapes.extend(junction.map(|(x, y)| Shape::Circle { x, y, radius: 300, paint: Paint::fill("mark.invalid") }));
            let wire = WireOf {
                body,
                error: false,
                via: !open.via.is_empty(),
                value: open.name.clone(),
                from: terminal_form(graph, of, body, &open.from, true, &[]),
                to: Vec::new(),
                readers: Vec::new(),
                ty: source_type(graph, of, &open.from),
                conversions: Vec::new(),
                source: None,
                starts: false,
                named: Vec::new(),
                from_node: None,
                to_nodes: Vec::new(),
                entries: Vec::new(),
                vias: Vec::new(),
                arm_sources: Vec::new(),
                branches: Vec::new(),
                left_open: Some(open.line),
                open: Some(OpenPoints { at: open.at, via: open.via.clone(), trunk }),
            };
            let group =
                Group { node: String::new(), title: String::new(), shapes, arm: None, wire: Some(wire), placed: None, within: None, terminals: None };
            let reach = half.max(400);
            let text = format!("`{}` goes nowhere yet", labcraft_types::cut_text(&open.name));
            let hint = Hint { x: x - reach, y: y - reach, width: 2 * reach, height: 2 * reach, text, placed: None, within: None, selects: None };
            Some((group, hint))
        })
        .collect()
}

/// `LC7005` for each node placed by the file that overlaps one before it, from the left then from the top (notation
/// 2.1), at its entry of the `layout` section, naming that one: the drawing keeps both where the file puts them. Then
/// `LC7006` for each node that it does not place and that one it places still covers, at the entry of that one.
fn overlapping(graph: &Graph<'_>, sized: &[size::Sized], placement: &place::Placement) -> Vec<Diagnostic> {
    place::overlaps(graph, sized, placement)
        .into_iter()
        .filter_map(|(first, second)| {
            let (Some(a), Some(b)) = (graph.nodes.get(first), graph.nodes.get(second)) else { return None };
            let message =
                format!("node `{}` overlaps node `{}`: the `layout` section places both, and the drawing keeps where it puts them", b.key, a.key);
            let mut diagnostic = Diagnostic::new(Code::Lc7005, message, String::new());
            if let Some(span) = b.placed_by.or(a.placed_by) {
                diagnostic = diagnostic.with_span(span);
            }
            diagnostic.function = Some(graph.function.clone());
            Some(diagnostic)
        })
        .chain(place::held_under(graph, sized, placement).into_iter().filter_map(|(over, under)| {
            let (Some(a), Some(b)) = (graph.nodes.get(over), graph.nodes.get(under)) else { return None };
            let message =
                format!("node `{}` covers node `{}`: the `layout` section places it, and `{}` cannot move out of its way", a.key, b.key, b.key);
            let mut diagnostic = Diagnostic::new(Code::Lc7006, message, String::new());
            if let Some(span) = a.placed_by {
                diagnostic = diagnostic.with_span(span);
            }
            diagnostic.function = Some(graph.function.clone());
            Some(diagnostic)
        }))
        .collect()
}

/// By wire: those of `body` without a pill into a terminal on the right edge of its frame where another wire has one, with that terminal and the
/// first wire of a pill there: a value bound twice, which `check` refuses, and converted once. They go into the terminal past the pills, which
/// are not theirs (notation 2.2). Not those of an array written there, which all stop before its box (3.3).
pub(crate) fn past_pills(graph: &Graph<'_>, body: usize) -> BTreeMap<usize, (usize, usize)> {
    let Some(of) = graph.bodies.get(body) else { return BTreeMap::new() };
    let mut first: HashMap<usize, usize> = HashMap::new();
    let mut without = Vec::new();
    for (index, wire) in of.wires.iter().enumerate() {
        let graph::End::Right(terminal) = wire.to else { continue };
        if of.right.get(terminal).is_none_or(|found| found.terminal.constant.is_some()) {
            continue;
        }
        if graph.pills.contains_key(&(body, index)) {
            first.entry(terminal).or_insert(index);
        } else {
            without.push((index, terminal));
        }
    }
    without.into_iter().filter_map(|(index, terminal)| Some((index, (terminal, *first.get(&terminal)?)))).collect()
}

/// How far left of its terminal the pill of each wire into the right edge of the frame of `body` starts, by wire. The pills of the wires into
/// one terminal (`yield [s.low, s.high]`) stand as those into one input do ([`size::beside`]), 8 further where another wire comes in past them.
pub(crate) fn right_pills(graph: &Graph<'_>, body: usize) -> BTreeMap<usize, i64> {
    let mut into: BTreeMap<usize, Vec<(usize, &graph::Pill)>> = BTreeMap::new();
    for (index, wire) in graph.bodies.get(body).into_iter().flat_map(|of| &of.wires).enumerate() {
        if let (graph::End::Right(terminal), Some(pill)) = (wire.to, graph.pills.get(&(body, index))) {
            into.entry(terminal).or_default().push((index, pill));
        }
    }
    let near = -style::terminal() / 2 - style::grid();
    let passed: HashSet<usize> = past_pills(graph, body).into_values().map(|(terminal, _)| terminal).collect();
    into.into_iter()
        .flat_map(|(terminal, pills)| {
            let near = if passed.contains(&terminal) { near - style::grid() } else { near };
            let sizes = pills.iter().map(|(_, pill)| size::pill_size(&pill.text));
            let starts = size::beside(&mut Vec::new(), 0, near, sizes, labcraft_graph::BlockSide::Left);
            pills.into_iter().zip(starts).map(|((wire, _), start)| (wire, -start))
        })
        .collect()
}

/// The terminals of a frame as obstacles to the names of wires: each terminal, which reaches past the edge, and, when
/// `named`, its name inside with its unit and pill (notation 4, 5).
fn frame_obstacles(of: &graph::BodyOf, frame: &place::FrameAt, named: bool, obstacles: &mut names::Obstacles) {
    // What a terminal on the edge takes on each side of it; a square reaches further, by its two terminals (notation 5).
    let around = style::terminal().max(1400) / 2;
    let height = size::line_height(crate::size::medium());
    for (side, terminals, heights) in [(false, &of.left, &frame.left), (true, &of.right, &frame.right)] {
        let x = if side { frame.x + frame.width } else { frame.x };
        for (terminal, &at) in terminals.iter().zip(heights) {
            let y = frame.y + at;
            let (outside, inside) = match Crossing::of(terminal) {
                Some(crossing) => (crossing.reach_outside(), crossing.reach_inside()),
                None => (around, around),
            };
            let (before, after) = if side { (inside, outside) } else { (outside, inside) };
            obstacles.rect(x - before, y - around, x + after, y + around);
            if named {
                let label = place::TerminalLabel::of(terminal);
                let start = label.at(side, x).name;
                obstacles.rect(start, y - height / 2, start + label.width(), y + height / 2);
            }
        }
    }
}

/// Above a wire, its name (notation 4): on its first horizontal segment, 3 units above it, when the whole name fits there
/// with 4 on each side and covers nothing, else on the next horizontal of that branch where it does; none at the start
/// when the wire leaves a terminal that shows the same name (`named_at_start`), and none on the last segment of a branch
/// that ends at one (`named_at_end`, by branch). And again halfway along a long horizontal of the wire, past the segment
/// that holds the first name, by the same rule.
fn wire_names(
    value: &str,
    token: shape::Token,
    branches: &[Vec<(i64, i64)>],
    (named_at_start, named_at_end): (bool, &[bool]),
    obstacles: &mut names::Obstacles,
) -> Vec<Shape> {
    let (above, side) = (style::name_above(), style::name_side());
    let text = Text::new(value, crate::size::any_text(), crate::size::medium());
    if text.width == 0 {
        return Vec::new();
    }
    let height = size::line_height(crate::size::medium());
    let across = |a: (i64, i64), b: (i64, i64)| (a.1 == b.1 && a.0 != b.0).then_some((a.0.min(b.0), a.0.max(b.0), a.1));
    // The segments of a branch that may hold its name: all but the last when its reader shows the same name.
    let open = |number: usize, branch: &[(i64, i64)]| {
        let shown = named_at_end.get(number).copied().unwrap_or(false);
        branch.len().saturating_sub(if shown { 2 } else { 1 })
    };
    let cap = labcraft_types::text::scale(u64::from(labcraft_types::text::CAP_HEIGHT), crate::size::medium()).unwrap_or(0);
    let mut shapes = Vec::new();
    // Writes the name on `[start, end]` at `y` when it fits there and covers nothing.
    let mut put = |start: i64, end: i64, y: i64, centred: bool, shapes: &mut Vec<Shape>| -> bool {
        if end - start < text.width {
            return false;
        }
        let x = if centred { start + (end - start - text.width) / 2 } else { start };
        let (top, bottom) = (y - above - height, y - above);
        if !obstacles.free(x, top, x + text.width, bottom) {
            return false;
        }
        obstacles.rect(x, top, x + text.width, bottom);
        // Its baseline 3 above the wire, its line above that, as the extent of a text counts it.
        shapes.push(text.at(x, bottom - (cap + 1) / 2, token));
        true
    };
    // The first name: the first horizontal of the first branch where it fits, the segment that holds it kept.
    let mut first = None;
    if !named_at_start && let Some(branch) = branches.first() {
        for (index, pair) in branch.windows(2).take(open(0, branch)).enumerate() {
            let (Some(&a), Some(&b)) = (pair.first(), pair.get(1)) else { continue };
            let Some((x0, x1, y)) = across(a, b) else { continue };
            if put(x0 + side, x1 - side, y, false, &mut shapes) {
                first = Some(index);
                break;
            }
        }
    }
    // The longest horizontal of the net past the first segment and past the first name, when it is long: three times
    // what the name needs.
    // The segments of the first branch up to the one of the first name: the other branches repeat them as their trunk.
    let past = first.unwrap_or(0);
    let before: HashSet<((i64, i64), (i64, i64))> = branches
        .first()
        .map(|branch| branch.windows(2).take(past + 1).filter_map(|pair| Some((*pair.first()?, *pair.get(1)?))).collect())
        .unwrap_or_default();
    let longest = branches
        .iter()
        .enumerate()
        .flat_map(|(number, branch)| {
            let before = &before;
            branch
                .windows(2)
                .take(open(number, branch))
                .skip(1)
                .filter_map(|pair| Some((*pair.first()?, *pair.get(1)?)))
                .filter(move |segment| !before.contains(segment))
                .filter_map(|(a, b)| across(a, b))
        })
        .max_by_key(|&(x0, x1, y)| (x1 - x0, -y, -x0));
    if let Some((x0, x1, y)) = longest
        && x1 - x0 >= 3 * (text.width + 2 * side)
    {
        put(x0 + side, x1 - side, y, true, &mut shapes);
    }
    shapes
}

/// The names of the outputs of the function, built once for the drawing (commands.md 9.2).
fn function_output_names<'g>(graph: &'g Graph<'_>) -> HashSet<&'g str> {
    graph
        .bodies
        .first()
        .map(|function| {
            function.right.iter().filter(|terminal| terminal.edge == graph::Edge::Output).map(|terminal| terminal.terminal.name.as_str()).collect()
        })
        .unwrap_or_default()
}

/// A wire as an editing command names it (commands.md 9.2): `value -> node.input`, `#label -> node.after` for an order,
/// `value -> output` for an output of the function, the node by its name of `command_names`, and the parts of a
/// structure (commands.md 9.2). None for what no command names: a value with no name (`_`), an outer value that crosses
/// the edge of a structure.
fn command_wire(
    graph: &Graph<'_>,
    of: &graph::BodyOf,
    body: usize,
    wire: &graph::Wire,
    names: &[Option<String>],
    function_outputs: &HashSet<&str>,
) -> Option<String> {
    let (value, end) = command_ends(graph, of, body, wire, names, function_outputs)?;
    Some(format!("{value} -> {end}"))
}

/// The two ends of [`command_wire`]: the value, and what reads it (`node.input`, `output`, a part of a structure).
fn command_ends<'a>(
    graph: &Graph<'_>,
    of: &graph::BodyOf,
    body: usize,
    wire: &'a graph::Wire,
    names: &[Option<String>],
    function_outputs: &HashSet<&str>,
) -> Option<(&'a str, String)> {
    let value = wire.name.split('.').next().filter(|value| !value.is_empty() && *value != "_" && !value.starts_with('@'))?;
    let end = match wire.to {
        graph::End::Node { node, terminal } => {
            let found = graph.nodes.get(node)?;
            let name = names.get(node)?.as_deref()?;
            // A structure: its selector by the node alone, a carry or an `in` by its name; an outer value that crosses its
            // edge is no wire that a command names.
            if let Kind::Structure(structure) = &found.kind {
                let output = function_outputs.contains(name);
                let end = structure.input_name(name, terminal, &found.inputs.get(terminal)?.name, output)?;
                return Some((value, end));
            }
            match found.inputs.get(terminal) {
                Some(input) if input.name.is_empty() => name.to_owned(),
                Some(input) => match input.place {
                    Some(place) => format!("{name}.{}.{place}", input.name),
                    None => format!("{name}.{}", input.name),
                },
                None => name.to_owned(),
            }
        }
        graph::End::Order(node) => format!("{}.after", names.get(node)?.as_deref()?),
        graph::End::Right(index) if body == 0 => {
            let terminal = of.right.get(index).filter(|terminal| terminal.edge == graph::Edge::Output)?;
            terminal.terminal.name.clone()
        }
        // What a body gives its structure: `n.next.x`, the `until` of `n`, a `collect`, a `last` or a `yield` by its output.
        graph::End::Right(index) => {
            let name = names.get(of.owner?)?.as_deref()?;
            let terminal = of.right.get(index)?;
            match terminal.edge {
                graph::Edge::Register => format!("{name}.next.{}", terminal.terminal.name.strip_prefix("next ")?),
                graph::Edge::Until => format!("{name}.until"),
                graph::Edge::Collect | graph::Edge::Last | graph::Edge::Yield => {
                    let output = &terminal.terminal.name;
                    let named = !output.is_empty() && output != "_" && !output.contains(['.', ' ', '[']);
                    named.then(|| output.clone())?
                }
                _ => return None,
            }
        }
        _ => return None,
    };
    Some((value, end))
}

/// The two ends of the wire to a notch that nothing reads, as `wire.disconnect` names it (commands.md 9.2): `k -> total.k`, by the name that
/// enters there, `k -> total.m` for `m = k`. None for another wire.
fn unread_ends<'a>(graph: &Graph<'_>, wire: &'a graph::Wire, names: &[Option<String>]) -> Option<(&'a str, String)> {
    let (input, graph::End::Node { node, .. }) = (unread_input(graph, wire)?, wire.to) else { return None };
    let value = wire.name.split('.').next().filter(|value| !value.is_empty() && !value.starts_with('@'))?;
    Some((value, format!("{}.{}", names.get(node)?.as_deref()?, entering(input))))
}

/// The input of a structure that a wire reaches, when it is a notch that nothing inside reads.
fn unread_input<'a>(graph: &'a Graph<'_>, wire: &graph::Wire) -> Option<&'a graph::Terminal> {
    let graph::End::Node { node, terminal } = wire.to else { return None };
    graph.nodes.get(node)?.inputs.get(terminal).filter(|input| input.seldom().unread)
}

/// The name by which an outer value enters a structure by its input `input`.
pub(crate) fn entering(input: &graph::Terminal) -> &str {
    input.seldom().enters_as.as_deref().unwrap_or(&input.name)
}

/// By reader, the branch that "Remove this branch" takes away (notation 2.6): its wire as `wire.disconnect` names it, and
/// its reader as the menu names it, the node alone when it reads the value once (decision of the owner, 2026-12-18).
fn branches_of(
    graph: &Graph<'_>,
    of: &graph::BodyOf,
    body: usize,
    (wires, by_reader): (&[usize], &[Option<WireName>]),
    names: &[Option<String>],
    function_outputs: &HashSet<&str>,
) -> Vec<Option<BranchOf>> {
    // The node that a wire reaches, by an input or by `after:`, unless it is a structure, whose parts the menu names.
    let node_of = |wire: &graph::Wire| match wire.to {
        graph::End::Node { node, .. } | graph::End::Order(node) => {
            graph.nodes.get(node).filter(|found| !matches!(found.kind, Kind::Structure(_))).map(|_| node)
        }
        _ => None,
    };
    let reached: Vec<Option<usize>> = wires.iter().map(|&wire| of.wires.get(wire).and_then(node_of)).collect();
    // How many wires of the value each node reads, counted once for all.
    let mut reads: HashMap<usize, usize> = HashMap::new();
    for &node in reached.iter().flatten() {
        *reads.entry(node).or_default() += 1;
    }
    wires
        .iter()
        .zip(by_reader)
        .zip(&reached)
        .map(|((&wire, name), &node)| {
            let found = of.wires.get(wire).filter(|wire| !to_a_source(graph, wire))?;
            let read = command_ends(graph, of, body, found, names, function_outputs);
            let unread = if read.is_some() { None } else { unread_input(graph, found).map(|input| entering(input).to_owned()) };
            let (_, end) = read.or_else(|| unread_ends(graph, found, names))?;
            let reader = match node.filter(|node| reads.get(node) == Some(&1)).and_then(|node| names.get(node)?.clone()) {
                Some(node) => node,
                None => end,
            };
            Some(BranchOf { wire: name.clone()?, reader, node: stable_of(graph, &found.to), unread })
        })
        .collect()
}

/// The node at an end of a wire, by [`Placed::key`]; none for a terminal of its body.
fn stable_of(graph: &Graph<'_>, end: &graph::End) -> Option<String> {
    match *end {
        graph::End::Node { node, .. } | graph::End::Order(node) => graph.nodes.get(node).map(|found| found.stable.clone()),
        _ => None,
    }
}

/// A wire as an editing command names it ([`command_wire`], [`unread_ends`]), with its arm when it is a `yield` that the name alone does
/// not tell apart.
fn wire_name(
    graph: &Graph<'_>,
    of: &graph::BodyOf,
    body: usize,
    wire: &graph::Wire,
    names: &[Option<String>],
    function_outputs: &HashSet<&str>,
    twice: &Twice,
) -> Option<WireName> {
    let (value, end) = command_ends(graph, of, body, wire, names, function_outputs).or_else(|| unread_ends(graph, wire, names))?;
    if let graph::End::Right(index) = wire.to
        && twice.gathers.contains(&(body, index))
    {
        let line = of.right.get(index).map(|terminal| terminal.line).filter(|line| *line > 0)?;
        return Some(WireName::new(format!("{value} -> @{line}")));
    }
    let name = format!("{value} -> {end}");
    Some(match is_yield(of, wire) && twice.yields.contains(&name) {
        true => WireName::in_arm(name, of.traced.clone()),
        false => WireName::new(name),
    })
}

/// The wires whose name alone does not tell them apart (commands.md 9.2).
struct Twice {
    /// The names of those into a `yield`, which its arm tells apart: [`yields_named_twice`].
    yields: HashSet<String>,
    /// The terminals of those into a `collect` or a `last`, which its line tells apart: [`gathers_named_twice`].
    gathers: HashSet<(usize, usize)>,
}

/// The `collect` and `last` terminals, by their body and their place on its right, whose wire has the name of another one: the same value
/// goes to a node of that name, or to the `yield`, the `collect` or the `last` that gives an output of that name. Those whose output has the
/// name of an output of the function too, which that name names.
fn gathers_named_twice(graph: &Graph<'_>) -> HashSet<(usize, usize)> {
    /// The nodes that a value enters under one name, and the gathers among them.
    type Entered = (HashSet<usize>, Vec<(usize, usize)>);
    let mut entered: HashMap<(&str, &str), Entered> = HashMap::new();
    for (body, of) in graph.bodies.iter().enumerate() {
        for wire in &of.wires {
            let value = wire.name.split('.').next().unwrap_or_default();
            match wire.to {
                graph::End::Node { node, terminal } => {
                    let Some(found) = graph.nodes.get(node) else { continue };
                    // An outer value that crosses the edge of a structure enters none of its inputs.
                    if !matches!(&found.kind, Kind::Structure(structure) if terminal >= structure.own_inputs) {
                        entered.entry((value, found.key.as_str())).or_default().0.insert(node);
                    }
                }
                graph::End::Right(index) => {
                    let (Some(owner), Some(terminal)) = (of.owner, of.right.get(index)) else { continue };
                    let gathers = matches!(terminal.edge, graph::Edge::Collect | graph::Edge::Last);
                    if gathers || terminal.edge == graph::Edge::Yield {
                        let entry = entered.entry((value, terminal.terminal.name.as_str())).or_default();
                        entry.0.insert(owner);
                        entry.1.extend(gathers.then_some((body, index)));
                    }
                }
                _ => {}
            }
        }
    }
    let outputs: HashSet<&str> = graph
        .bodies
        .first()
        .into_iter()
        .flat_map(|function| &function.right)
        .filter(|terminal| terminal.edge == graph::Edge::Output)
        .map(|terminal| terminal.terminal.name.as_str())
        .collect();
    let named_by_a_line = |((_, name), (nodes, gathers)): ((&str, &str), Entered)| {
        let gathers = if nodes.len() > 1 || outputs.contains(name) { gathers } else { Vec::new() };
        gathers.into_iter()
    };
    entered.into_iter().flat_map(named_by_a_line).collect()
}

/// Whether a wire goes to the `yield` of its arm.
fn is_yield(of: &graph::BodyOf, wire: &graph::Wire) -> bool {
    of.arm.is_some() && matches!(wire.to, graph::End::Right(index) if of.right.get(index).is_some_and(|terminal| terminal.edge == graph::Edge::Yield))
}

/// The names of the `yield` wires that the name alone does not tell apart: the same value to the same output of a
/// structure from two arms, or the value that the selector reads too (`x -> m`), which `view.select` tells apart by the
/// arm (commands.md 9.2).
fn yields_named_twice(graph: &Graph<'_>, names: &[Option<String>], function_outputs: &HashSet<&str>) -> HashSet<String> {
    // By name, the arms whose `yield` it names, and whether it names a wire that is no `yield`.
    let mut named: HashMap<String, (HashSet<usize>, bool)> = HashMap::new();
    for (body, of) in graph.bodies.iter().enumerate() {
        for wire in &of.wires {
            let Some(name) = command_wire(graph, of, body, wire, names, function_outputs) else { continue };
            if is_yield(of, wire) {
                named.entry(name).or_default().0.insert(body);
            } else {
                // The selector of a `match` or a `handle`, `x -> m.0`, is also `x -> m`, its input without a name.
                if let Some(alone) = name.strip_suffix(".0") {
                    named.entry(alone.to_owned()).or_default().1 = true;
                }
                named.entry(name).or_default().1 = true;
            }
        }
    }
    named.into_iter().filter(|(_, (arms, other))| !arms.is_empty() && (arms.len() > 1 || *other)).map(|(name, _)| name).collect()
}

/// Whether a wire goes to the notifier of an arm of an `events`, which a command names `h.source.quit` and an entry of
/// `layout` `h.quit` (spec 11).
fn to_a_source(graph: &Graph<'_>, wire: &graph::Wire) -> bool {
    match wire.to {
        graph::End::Node { node, terminal } => {
            graph.nodes.get(node).is_some_and(|found| matches!(&found.kind, Kind::Structure(structure) if structure.is_source(terminal)))
        }
        _ => false,
    }
}

/// A wire as `wire.route` and a `wire` entry of `layout` name it (spec 11): as an editing command does, and also the
/// wires that no editing command names yet: into a structure, by its carry, its clause or the name of the outer value that
/// crosses its edge (`k -> total.k`, `k -> total.m` for `m = k`), or by the selector (`c -> m`); from inside, to `next x` (`grown -> total.acc`), or to
/// `until`, `collect` or `yield` (`stop -> n`); the notifier of an arm by its name (`quit -> h.quit`).
fn entry_wire(
    graph: &Graph<'_>,
    of: &graph::BodyOf,
    body: usize,
    wire: &graph::Wire,
    names: &[Option<String>],
    function_outputs: &HashSet<&str>,
) -> Option<String> {
    // To a part of a structure, the entry names the structure (`stop -> n`), which `layout` reads (spec 11, 14.6).
    let to_a_part = matches!(wire.to, graph::End::Right(_)) && body != 0;
    if !to_a_part
        && !to_a_source(graph, wire)
        && let Some(found) = command_wire(graph, of, body, wire, names, function_outputs)
    {
        return Some(found);
    }
    let value = wire.name.split('.').next().filter(|value| !value.is_empty() && *value != "_" && !value.starts_with('@'))?;
    let end = match wire.to {
        graph::End::Node { node, terminal } => {
            let name = names.get(node)?.as_deref()?;
            match graph.nodes.get(node)?.inputs.get(terminal) {
                // A field enters by its path, which no entry writes.
                Some(input) if input.name.contains('.') => format!("{name}.{}", input.name),
                Some(input) if !input.name.is_empty() => format!("{name}.{}", entering(input)),
                _ => name.to_owned(),
            }
        }
        graph::End::Right(index) if body != 0 => {
            let name = names.get(of.owner?)?.as_deref()?;
            let terminal = of.right.get(index)?;
            match terminal.edge {
                graph::Edge::Register => format!("{name}.{}", terminal.terminal.name.strip_prefix("next ")?),
                _ => name.to_owned(),
            }
        }
        _ => return None,
    };
    Some(format!("{value} -> {end}"))
}

/// A terminal as the reports write it (`docs/cli.md`, 4.3), when it has a form there.
fn terminal_form(graph: &Graph<'_>, of: &graph::BodyOf, body: usize, end: &graph::End, start: bool, ordinals: &[usize]) -> Option<String> {
    match *end {
        graph::End::Node { node, terminal } => {
            let found = graph.nodes.get(node)?;
            // The selector of a `match` or a `handle` has no form.
            if !start
                && terminal == 0
                && matches!(&found.kind, Kind::Structure(structure) if matches!(structure.kind, StructureKind::Match | StructureKind::Handle))
            {
                return None;
            }
            let terminals = if start { &found.outputs } else { &found.inputs };
            Some(format!("{}.{}", found.key, terminals.get(terminal)?.name))
        }
        graph::End::Order(node) => (!start).then(|| graph.nodes.get(node).map(|found| format!("{}.after", found.key))).flatten(),
        graph::End::Left(index) => (body == 0).then(|| of.left.get(index).map(|terminal| format!("fn.{}", terminal.terminal.name))).flatten(),
        graph::End::Right(index) => {
            let terminal = of.right.get(index)?;
            match terminal.edge {
                graph::Edge::Output => Some(format!("fn.{}", terminal.terminal.name)),
                graph::Edge::Register => Some(format!("next.{}", terminal.terminal.name.trim_start_matches("next "))),
                graph::Edge::Until => Some("until".to_owned()),
                graph::Edge::Collect => Some(format!("collect.{}", ordinals.get(index)?)),
                graph::Edge::Last => Some(format!("last.{}", ordinals.get(index)?)),
                graph::Edge::Yield => Some(format!("yield.{}", ordinals.get(index)?)),
                _ => None,
            }
        }
    }
}

#[cfg(test)]
mod tests;
