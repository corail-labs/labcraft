//! The panel of a function as the view `Panel` gets it. Each place is worked out by hand from spec 11.5 and its table of
//! sizes: a fixed element where its entry says, the free ones in one column at x = 0, 8 under the lowest fixed one and 8
//! apart, at their default size.

use labcraft_types::panel::{Rect, Size};

use super::{checked, index_of};
use crate::panel::{Element, own_panel};

const MODE: &str = "labcraft 1\n\ntype Mode = enum {\n    Fast,\n    Slow,\n}\n";

fn panel_of(function: &str) -> Vec<Element> {
    let (checked, names) = checked(&[("Mode.lct", MODE), ("f.lcf", function)]);
    own_panel(&checked, index_of(&checked, "f.lcf"), &names)
}

fn rect(x: i64, y: i64, width: i64, height: i64) -> Rect {
    Rect { x, y, size: Size { width, height } }
}

const FUNCTION: &str = "labcraft 1\n\nfn f(limit: f64, mode: Mode) -> (y: f64) {\n    y = limit\n}\n";

#[test]
fn each_element_is_at_its_entry_or_in_the_column_under_the_fixed_ones() {
    let elements = panel_of(&format!(
        "{FUNCTION}\npanel {{\n    control limit: numeric\n    control mode: dropdown\n    indicator y: chart(label: \"Live \\\"V\\\"\", history: 500)\n}}\n\n\
         layout {{\n    element y at (0, 0) size (480, 240)\n}}\n"
    ));
    let shown: Vec<(&str, &str, bool, Rect)> =
        elements.iter().map(|element| (element.name.as_str(), element.kind.as_str(), element.control, element.place)).collect();
    // The chart ends at 240: the column starts at 248; a numeric is 48 high, so the dropdown is at 248 + 48 + 8.
    assert_eq!(
        shown,
        [
            ("limit", "numeric", true, rect(0, 248, 144, 48)),
            ("mode", "dropdown", true, rect(0, 304, 144, 48)),
            ("y", "chart", false, rect(0, 0, 480, 240)),
        ]
    );
    // A text without its quotes, its escapes read; another argument as written.
    let y = elements.iter().find(|element| element.name == "y").map(|element| element.arguments.clone());
    assert_eq!(y, Some(vec![("label".to_owned(), "Live \"V\"".to_owned()), ("history".to_owned(), "500".to_owned())]));
    // The variants of a `dropdown`, as commands.md 5 writes them; none for another kind; no value outside a run.
    let variants: Vec<&[String]> = elements.iter().map(|element| &*element.variants).collect();
    assert_eq!(variants, [&[][..], &["Mode.Fast".to_owned(), "Mode.Slow".to_owned()][..], &[][..]]);
    assert!(elements.iter().all(|element| element.value.is_none()));
}

#[test]
fn a_size_below_the_least_is_drawn_at_the_least_and_a_size_refused_is_none() {
    let elements = panel_of(&format!(
        "{FUNCTION}\npanel {{\n    control limit: numeric\n    indicator y: numeric\n}}\n\n\
         layout {{\n    element limit at (-8, 16) size (8, 8)\n    element y at (200, 0) size (0, 100)\n}}\n"
    ));
    let places: Vec<Rect> = elements.iter().map(|element| element.place).collect();
    // The least size of a numeric is (64, 40); a size that is not above zero leaves the default, (144, 48).
    assert_eq!(places, [rect(-8, 16, 64, 40), rect(200, 0, 144, 48)]);
}

#[test]
fn a_function_without_a_panel_has_no_element() {
    assert_eq!(panel_of(FUNCTION), []);
}
