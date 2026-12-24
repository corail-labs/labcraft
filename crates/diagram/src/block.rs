//! The terminals of a compact block that the `terminals` section of its function places (spec 11.2, visual notation
//! 3.2): worked out by `labcraft_check::places`, which `check` judges the lines with, so that the two never disagree on
//! where a terminal goes, but in a call that `check` refuses and whose category needs a place more ([`places`]). A block
//! without a section is drawn as notation 3.2 says, by `size`.

use std::collections::HashSet;

pub use labcraft_check::places::{Block, PITCH, Places};

use labcraft_graph::BlockSide;

use crate::graph::{Kind, Node};

/// The places of the terminals of `node`, whose function has the section `block`. The category of an error, no terminal,
/// needs a place of the left side too (notation 2.7): one place more when the terminals take them all, which only
/// arguments that `check` refuses do (#883). One is enough: a primitive has no optional input on its top side, which
/// would come back to the left one as it grows (`labcraft_check::primitive_blocks`).
pub fn places(block: &Block, node: &Node<'_>) -> Places {
    let places = |block: &Block| labcraft_check::places::places(block, &node.inputs, &node.outputs);
    let found = places(block);
    if matches!(node.kind, Kind::Call { category: Some(_), .. }) && free_on_the_left(&found).is_none() {
        return places(&Block { left: Some(found.left.saturating_add(1)), ..block.clone() });
    }
    found
}

/// The first place of the left side that no terminal takes.
pub fn free_on_the_left(places: &Places) -> Option<u32> {
    let on_the_left = places.inputs.iter().chain(&places.outputs).filter(|(side, _)| *side == BlockSide::Left);
    let taken: HashSet<u32> = on_the_left.map(|&(_, place)| place).collect();
    (1..=places.left).find(|place| !taken.contains(place))
}
