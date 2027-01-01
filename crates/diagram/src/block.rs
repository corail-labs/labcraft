//! The terminals of a compact block that the `terminals` section of its function places (spec 11.2, visual notation
//! 3.2): worked out by `labcraft_check::places`, which `check` judges the lines with, so that the two never disagree on
//! where a terminal goes, but in a call that `check` refuses and whose category needs a place more ([`places`]). A block
//! without a section is drawn as notation 3.2 says, by `size`.

use std::collections::HashSet;

pub use labcraft_check::places::{Block, PITCH, Places};

use labcraft_check::PrimitiveLibrary;
use labcraft_graph::BlockSide;

use crate::graph::{Kind, Node};

/// The places of the terminals of `node`, whose function has the section `block`. The category of an error, no terminal,
/// needs a place of the left side too (notation 2.7): one place more when the terminals take them all, which only
/// arguments that `check` refuses do (#883). One is enough: a primitive has no optional input on its top side, which
/// would come back to the left one as it grows (`labcraft_check::primitive_blocks`).
pub fn places(block: &Block, node: &Node<'_>) -> Places {
    if matches!(&node.kind, Kind::Call { primitive: Some(PrimitiveLibrary::Core), short, .. } if short == "call") {
        return places_of_call(block, node);
    }
    let places = |block: &Block| labcraft_check::places::places(block, &node.inputs, &node.outputs);
    let found = places(block);
    if matches!(node.kind, Kind::Call { category: Some(_), .. }) && free_on_the_left(&found).is_none() {
        return places(&Block { left: Some(found.left.saturating_add(1)), ..block.clone() });
    }
    found
}

/// The places of `core.call` (notation 3.2): the function on the first line, alone, then the places that a block of the
/// function that it calls would have, one lower, so that its outputs start from the second place. No section can say it:
/// the outputs are those of the function, which no signature writes. The `err` pair is then on the last place, and the block
/// grows by one place past its section, as every call that makes terminals of its own.
fn places_of_call(block: &Block, node: &Node<'_>) -> Places {
    // A count of inputs declared that no call has: the terminals are the call's own.
    let called = Block { left: block.left.map(|left| left.saturating_sub(1)), declared_inputs: Some(node.inputs.len()), ..block.clone() };
    let passed = node.inputs.get(1..).unwrap_or_default();
    let mut places = labcraft_check::places::places(&called, passed, &node.outputs);
    places.left = places.left.saturating_add(1);
    for (_, place) in places.inputs.iter_mut().chain(&mut places.outputs) {
        *place = place.saturating_add(1);
    }
    if !node.inputs.is_empty() {
        places.inputs.insert(0, (BlockSide::Left, 1));
    }
    places
}

/// The first place of the left side that no terminal takes.
pub fn free_on_the_left(places: &Places) -> Option<u32> {
    let on_the_left = places.inputs.iter().chain(&places.outputs).filter(|(side, _)| *side == BlockSide::Left);
    let taken: HashSet<u32> = on_the_left.map(|&(_, place)| place).collect();
    (1..=places.left).find(|place| !taken.contains(place))
}
