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

/// The kinds of each element, from the table of spec 10 in its order (numeric, text_box, button, switch, dropdown, led,
/// chart, graph, error), whatever their direction: a number shows in a `numeric` and a `chart`; a plain enumeration in a
/// `dropdown` and a `led`; a `bool` in a `button`, a `switch` and a `led`; a `string` in a `text_box`; an array of numbers
/// of one dimension in a `chart` only (a `graph` takes two); a declared struct of such arrays in a `graph` only. An element
/// whose type is not known (`LC5010`: a kind of several types, no input or output of its name, no `ui.set`), or that only
/// its kind gives (`word`, a `text_box` with no input or output of its name), has every kind.
#[test]
fn each_element_has_the_kinds_that_show_its_type() {
    let function = "labcraft 1\n\nfn f(limit: f64, mode: Mode, on: bool, name: string, trace: [f64], points: Points) -> () {\n}\n\n\
                    panel {\n    control limit: numeric\n    control mode: dropdown\n    control on: switch\n    control name: text_box\n    \
                    indicator trace: chart\n    indicator points: graph\n    indicator loose: numeric\n    control word: text_box\n}\n";
    let points = "labcraft 1\n\ntype Points = struct {\n    x: [f64],\n    y: [f64],\n}\n";
    let (checked, names) = checked(&[("Mode.lct", MODE), ("Points.lct", points), ("f.lcf", function)]);
    let elements = own_panel(&checked, index_of(&checked, "f.lcf"), &names);
    let kinds: Vec<(&str, Vec<&str>)> =
        elements.iter().map(|element| (element.name.as_str(), element.kinds.iter().map(String::as_str).collect())).collect();
    let every = vec!["numeric", "text_box", "button", "switch", "dropdown", "led", "chart", "graph", "error"];
    assert_eq!(
        kinds,
        [
            ("limit", vec!["numeric", "chart"]),
            ("mode", vec!["dropdown", "led"]),
            ("on", vec!["button", "switch", "led"]),
            ("name", vec!["text_box"]),
            ("trace", vec!["chart"]),
            ("points", vec!["graph"]),
            ("loose", every.clone()),
            ("word", every),
        ]
    );
}

/// The type of each element as the signature would write it, whether it shows a terminal of the function, and whether an arm
/// of an `events` names it, at any depth, worked out by hand from spec 10, 6.5 and 3.3 (`mV/s` in its expanded form): `limit`
/// and `y` have the types of their terminals, `peak` that of its `ui.set`, `offset` that of its `default:`, `stop` and `quit`
/// that of their kind; `loose` has none. A control with the name of an output alone shows no input.
#[test]
fn each_element_has_its_type_and_says_what_names_it() {
    let elements = panel_of(
        "labcraft 1\n\nuse ui\n\nfn f(limit: f64[mV/s], mode: Mode) -> (y: Mode, z: bool) {\n    y = mode\n    put = ui.set(peak, limit)\n    \
         z = loop {\n        halt = events {\n            quit => yield true\n            timeout 1 s => {\n                _ = events {\n                    \
         stop => {}\n                }\n                yield false\n            }\n        }\n        last halt\n        until halt\n    }\n}\n\n\
         panel {\n    control limit: numeric\n    control loose: numeric\n    control offset: numeric(default: 1 V)\n    control quit: button\n    \
         control stop: button\n    control z: switch\n    indicator peak: numeric\n    indicator y: led\n}\n",
    );
    let found: Vec<(&str, Option<&str>, bool, bool)> =
        elements.iter().map(|element| (element.name.as_str(), element.ty.as_deref(), element.shows, element.heard)).collect();
    assert_eq!(
        found,
        [
            ("limit", Some("f64[m^2*g/s^4/A]"), true, false),
            ("loose", None, false, false),
            ("offset", Some("f64[V]"), false, false),
            ("quit", Some("bool"), false, true),
            ("stop", Some("bool"), false, true),
            ("z", Some("bool"), false, false),
            ("peak", Some("f64[m^2*g/s^4/A]"), false, false),
            ("y", Some("Mode"), true, false),
        ]
    );
}

/// The unit a `numeric` shows, which a number typed alone takes (ide.md 3, #610), worked out by hand from spec 10 and 5.4: the
/// unit its `format:` names (a fill and a width around it, a complex number, an integer shown at another scale, alike), else
/// that of its type, with or without a default (`v` has none, `s` has its type from its `default:`); a `duration` in seconds;
/// a format of another dimension (`LC5021`) is drawn as if it were not written; none for a type without a unit, and for
/// another kind.
#[test]
fn a_numeric_carries_the_unit_it_shows() {
    let function = "labcraft 1\n\nfn f(v: f64[V], w: f64[V], c: c128[V], d: duration, n: i32[mV], m: f64[V], a: f64[V], plain: f64, \
                    q: string, r: f64[mV/s], rf: f64[mV/s]) -> () {\n}\n\npanel {\n    control v: numeric\n    control w: numeric(format: \"*>14.2 mV\")\n    \
                    control c: numeric(format: \".1 mV\")\n    control d: numeric\n    control n: numeric(format: \".1 V\")\n    \
                    control m: numeric(format: \".2\")\n    control a: numeric(format: \".2 A\")\n    control plain: numeric\n    \
                    control q: text_box\n    control s: numeric(default: 5 V, format: \".2 V\")\n    \
                    control r: numeric\n    control rf: numeric(format: \".1 V/s\")\n}\n";
    let elements = panel_of(function);
    let units: Vec<(&str, Option<&str>)> = elements.iter().map(|element| (element.name.as_str(), element.unit.as_deref())).collect();
    assert_eq!(
        units,
        [
            ("v", Some("V")),
            ("w", Some("mV")),
            ("c", Some("mV")),
            ("d", Some("s")),
            ("n", Some("V")),
            ("m", Some("V")),
            ("a", Some("V")),
            ("plain", None),
            ("q", None),
            ("s", Some("V")),
            // `mV/s` has no name of the table: V is m^2*kg/s^3/A (spec 3.3), and the thousandth goes on the kg.
            ("r", Some("m^2*g/s^4/A")),
            ("rf", Some("V/s")),
        ]
    );
}
