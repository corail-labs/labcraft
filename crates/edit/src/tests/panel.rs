//! `panel.add`, `panel.delete`, `panel.move`, `panel.free`, `panel.resize`, `panel.rename`, `panel.set_kind` and
//! `panel.set_argument` (commands.md 6.7, "The panel"), and `signature.rename` of a terminal that an element shows. Each
//! expected text is written by hand from spec 5.2 (the `panel` items: controls, then indicators, the terminals in signature
//! order, then the others by name; the `element` entries by name; an empty section removed), 10 and 11.5 (the automatic
//! places: one column at x = 0, 8 apart, under the lowest fixed element; the sizes of the kinds), and the grid of 8 of
//! commands.md 6.7, where a value goes to the nearest line, the larger one on a tie.

use labcraft_types::Limits;

use super::{FILE, Table, gives, refused, text};
use crate::{Files, Op, Point, Terminal, apply};

const SIGNAL: &str = "fn f(level: f64) -> (shown: f64) {\n    shown = level\n}\n";

fn with_panel(items: &str) -> String {
    format!("{SIGNAL}\npanel {{\n{items}}}\n")
}

fn with_layout(items: &str, entries: &str) -> String {
    format!("{SIGNAL}\npanel {{\n{items}}}\n\nlayout {{\n{entries}}}\n")
}

fn file() -> String {
    FILE.to_owned()
}

fn add(kind: &str, control: bool, name: Option<&str>, at: Option<(i64, i64)>) -> Op {
    Op::PanelAdd { file: file(), kind: kind.to_owned(), control, name: name.map(str::to_owned), at: at.map(|(x, y)| Point { x, y }) }
}

fn list(elements: &[&str]) -> Vec<String> {
    elements.iter().map(|element| (*element).to_owned()).collect()
}

fn move_by(elements: &[&str], x: i64, y: i64) -> Op {
    Op::PanelMove { file: file(), elements: list(elements), by: Point { x, y } }
}

fn resize(element: &str, size: Option<(i64, i64)>) -> Op {
    Op::PanelResize { file: file(), element: element.to_owned(), size: size.map(|(x, y)| Point { x, y }) }
}

fn rename(element: &str, name: &str) -> Op {
    Op::PanelRename { file: file(), element: element.to_owned(), name: name.to_owned() }
}

fn set_kind(element: &str, kind: &str, control: Option<bool>) -> Op {
    Op::PanelSetKind { file: file(), element: element.to_owned(), kind: kind.to_owned(), control }
}

fn set_argument(element: &str, argument: &str, value: Option<&str>) -> Op {
    Op::PanelSetArgument { file: file(), element: element.to_owned(), argument: argument.to_owned(), value: value.map(str::to_owned) }
}

/// The texts that an operation changes: none when it comes to nothing.
fn changed(before: &str, op: &Op) -> usize {
    let before = text(before);
    let mut files = Files::new();
    files.insert(FILE, &before);
    apply(&files, op, &Table, &Limits::default()).map(|edited| edited.texts.len()).unwrap_or(usize::MAX)
}

#[test]
fn an_element_is_named_after_its_kind_and_numbered_when_taken() {
    // No panel yet: the section is made. `numeric` is free, then taken: `numeric_2`.
    let edited = gives(SIGNAL, add("numeric", true, None, None), &with_panel("    control numeric: numeric\n"));
    assert_eq!(edited.names.get("element").map(String::as_str), Some("numeric"));
    gives(
        &with_panel("    control numeric: numeric\n"),
        add("numeric", true, None, None),
        &with_panel("    control numeric: numeric\n    control numeric_2: numeric\n"),
    );
    // An input or an output of that name is taken too: an element of its name would show it.
    let signal = "fn f(led: bool) -> (lit: bool) {\n    lit = led\n}\n";
    gives(signal, add("led", false, None, None), &format!("{signal}\npanel {{\n    indicator led_2: led\n}}\n"));
}

#[test]
fn an_element_named_after_an_input_shows_it_and_takes_its_place_in_canonical_order() {
    // A control with the name of an input comes before the controls that exist only live (spec 5.2).
    gives(
        &with_panel("    control gain: numeric\n"),
        add("numeric", true, Some("level"), None),
        &with_panel("    control level: numeric\n    control gain: numeric\n"),
    );
    // An indicator comes after the controls.
    gives(
        &with_panel("    control gain: numeric\n"),
        add("led", false, Some("alarm"), None),
        &with_panel("    control gain: numeric\n    indicator alarm: led\n"),
    );
}

#[test]
fn an_element_given_a_place_is_fixed_on_the_grid() {
    // (13, 21) goes to (16, 24): 13 is nearer 16 than 8, 21 nearer 24 than 16.
    gives(SIGNAL, add("numeric", true, Some("gain"), Some((13, 21))), &with_layout("    control gain: numeric\n", "    element gain at (16, 24)\n"));
    // A tie goes to the larger line: 4 to 8, -4 to 0.
    gives(SIGNAL, add("numeric", true, Some("gain"), Some((4, -4))), &with_layout("    control gain: numeric\n", "    element gain at (8, 0)\n"));
}

#[test]
fn panel_add_refuses_what_spec_10_refuses() {
    refused(SIGNAL, add("dial", true, None, None), "params.invalid");
    // A `led` is no control, a `button` no indicator (`LC5020`).
    let error = refused(SIGNAL, add("led", true, None, None), "params.invalid");
    assert!(error.message.contains("LC5020"), "{error:?}");
    assert_eq!(error.parameter, Some("direction"));
    refused(SIGNAL, add("button", false, None, None), "params.invalid");
    refused(&with_panel("    control gain: numeric\n"), add("switch", true, Some("gain"), None), "name.taken");
    refused(SIGNAL, add("switch", true, Some("2go"), None), "name.invalid");
    refused(SIGNAL, add("switch", true, None, Some((2_000_000, 0))), "params.invalid");
}

#[test]
fn a_deleted_element_takes_its_entry_and_an_empty_section_goes() {
    let before = with_layout("    control gain: numeric\n    indicator alarm: led\n", "    element alarm at (0, 56)\n    element gain at (0, 0)\n");
    gives(
        &before,
        Op::PanelDelete { file: file(), elements: list(&["gain"]) },
        &with_layout("    indicator alarm: led\n", "    element alarm at (0, 56)\n"),
    );
    gives(&before, Op::PanelDelete { file: file(), elements: list(&["gain", "alarm"]) }, SIGNAL);
}

#[test]
fn a_deleted_element_leaves_what_names_it_in_the_diagram() {
    // `check` gives the `ui.get` `LC2010`; the command leaves it, and the input `level` that an element showed.
    let body = "use ui\n\nfn f(level: f64) -> (pressed: bool) {\n    pressed = ui.get(halt)\n}\n";
    gives(
        &format!("{body}\npanel {{\n    control level: numeric\n    control halt: switch\n}}\n"),
        Op::PanelDelete { file: file(), elements: list(&["halt", "level"]) },
        body,
    );
}

#[test]
fn an_unknown_element_is_edit_unknown_with_the_nearest_names() {
    let before = with_panel("    control gain: numeric\n");
    let error = refused(&before, Op::PanelDelete { file: file(), elements: list(&["gian"]) }, "edit.unknown");
    assert_eq!(error.expected, vec!["gain".to_owned()]);
    refused(&before, Op::PanelDelete { file: file(), elements: Vec::new() }, "params.invalid");
    refused(&before, rename("gian", "g"), "edit.unknown");
}

#[test]
fn a_free_element_moves_from_its_automatic_place_and_is_fixed() {
    // `gain`, a `numeric` of 48 high, is at (0, 0); `stop`, a `switch`, 8 under it at (0, 56). By (10, 3), `stop` goes to
    // about (10, 59), whose nearest point of the grid is (8, 56): it lands 8 to the right.
    let before = with_panel("    control gain: numeric\n    control stop: switch\n");
    gives(&before, move_by(&["stop"], 10, 3), &with_layout("    control gain: numeric\n    control stop: switch\n", "    element stop at (8, 56)\n"));
    // The first named lands on the grid, (0, 0) by (100, 100) at (104, 104); the other goes as far.
    gives(
        &before,
        move_by(&["gain", "stop"], 100, 100),
        &with_layout("    control gain: numeric\n    control stop: switch\n", "    element gain at (104, 104)\n    element stop at (104, 160)\n"),
    );
}

#[test]
fn a_fixed_element_keeps_its_size_when_it_moves_and_a_move_to_nothing_writes_nothing() {
    let before = with_layout("    control gain: numeric\n", "    element gain at (0, 0) size (200, 64)\n");
    gives(&before, move_by(&["gain"], 8, 16), &with_layout("    control gain: numeric\n", "    element gain at (8, 16) size (200, 64)\n"));
    // (3, -3) comes back to (0, 0).
    assert_eq!(changed(&before, &move_by(&["gain"], 3, -3)), 0);
}

/// A move that comes to nothing fixes the free elements where they are (spec 11.5, decision of the owner, 2026-12-05):
/// `gain` keeps its entry as it is, and `stop`, free at (0, 72) under it (0 + 64 + 8), gets its own.
#[test]
fn a_move_to_nothing_fixes_the_free_elements_where_they_are() {
    let before = with_layout(
        "    control gain: numeric
    control stop: switch
",
        "    element gain at (0, 0) size (200, 64)
",
    );
    gives(
        &before,
        move_by(&["gain", "stop"], 0, 0),
        &with_layout(
            "    control gain: numeric
    control stop: switch
",
            "    element gain at (0, 0) size (200, 64)
    element stop at (0, 72)
",
        ),
    );
}

/// A move along one axis leaves the other where it is, off the grid: `gain` at (3, 5) moved by (10, 0) goes to (16, 5),
/// 3 + 10 = 13 to the nearest point of the grid.
#[test]
fn a_move_along_one_axis_lands_on_that_axis_alone() {
    let before = with_layout(
        "    control gain: numeric
",
        "    element gain at (3, 5)
",
    );
    gives(
        &before,
        move_by(&["gain"], 10, 0),
        &with_layout(
            "    control gain: numeric
",
            "    element gain at (16, 5)
",
        ),
    );
}

/// By exactly nothing, an element off the grid stays where it is: `gain` at (3, 5) is not brought to the grid, and `stop`,
/// free at (0, 77) under it (5 + 64 + 8), gets its entry there.
#[test]
fn a_move_by_nothing_lands_nothing_on_the_grid() {
    let before = with_layout(
        "    control gain: numeric
    control stop: switch
",
        "    element gain at (3, 5) size (200, 64)
",
    );
    gives(
        &before,
        move_by(&["gain", "stop"], 0, 0),
        &with_layout(
            "    control gain: numeric
    control stop: switch
",
            "    element gain at (3, 5) size (200, 64)
    element stop at (0, 77)
",
        ),
    );
}

#[test]
fn a_freed_element_loses_its_entry() {
    let before = with_layout(
        "    control gain: numeric\n    control stop: switch\n",
        "    element gain at (40, 0)\n    element stop at (0, 0) size (64, 48)\n",
    );
    gives(
        &before,
        Op::PanelFree { file: file(), elements: list(&["stop"]) },
        &with_layout("    control gain: numeric\n    control stop: switch\n", "    element gain at (40, 0)\n"),
    );
    gives(
        &before,
        Op::PanelFree { file: file(), elements: list(&["stop", "gain"]) },
        &with_panel("    control gain: numeric\n    control stop: switch\n"),
    );
}

#[test]
fn a_size_goes_on_the_grid_and_never_under_the_least_size_of_the_kind() {
    // A free `numeric` gets its entry at its automatic place, (0, 0). (100, 30) goes to (104, 32) on the grid, and the
    // least size of a `numeric` is (64, 40): (104, 40).
    let before = with_panel("    control gain: numeric\n");
    gives(&before, resize("gain", Some((100, 30))), &with_layout("    control gain: numeric\n", "    element gain at (0, 0) size (104, 40)\n"));
    // A kind that the table does not hold has the least size (64, 40) too.
    gives(
        &with_panel("    control gain: dial\n"),
        resize("gain", Some((8, 8))),
        &with_layout("    control gain: dial\n", "    element gain at (0, 0) size (64, 40)\n"),
    );
    // A second free element is placed 8 under the first, a `numeric` of 48 high: at (0, 56), where its entry goes.
    gives(
        &with_panel("    control gain: numeric\n    indicator trend: chart\n"),
        resize("trend", Some((480, 240))),
        &with_layout("    control gain: numeric\n    indicator trend: chart\n", "    element trend at (0, 56) size (480, 240)\n"),
    );
}

#[test]
fn no_size_removes_the_size_of_the_entry_and_leaves_a_free_element_free() {
    let fixed = with_layout("    control gain: numeric\n", "    element gain at (16, 8) size (200, 64)\n");
    gives(&fixed, resize("gain", None), &with_layout("    control gain: numeric\n", "    element gain at (16, 8)\n"));
    assert_eq!(changed(&with_panel("    control gain: numeric\n"), &resize("gain", None)), 0);
}

#[test]
fn an_element_that_exists_only_live_is_renamed_where_the_function_names_it() {
    // Its item, its entry, the `ui.set` that writes it, the `ui.get` that reads it and the argument of the element parameter `stop` of `wait_for`.
    let before = |name: &str| {
        format!(
            "use ui\n\nfn f(x: i32) -> (reads: i32) {{\n    pressed = ui.get({name})\n    reads = wait_for(stop: {name}, n: x)\n    shown = ui.set({name}, true)\n}}\n\npanel {{\n    control {name}: switch\n}}\n\nlayout {{\n    element {name} at (0, 0)\n}}\n"
        )
    };
    let edited = gives(&before("halt"), rename("halt", "stop_button"), &before("stop_button"));
    assert_eq!(edited.names.get("element").map(String::as_str), Some("stop_button"));
    // A value of the same name is another thing: it stays.
    let value = "use ui\n\nfn f(halt: bool) -> (shown: bool) {\n    shown = ui.set(stop, halt)\n}\n\npanel {\n    control stop: switch\n}\n";
    let renamed = "use ui\n\nfn f(halt: bool) -> (shown: bool) {\n    shown = ui.set(halt_2, halt)\n}\n\npanel {\n    control halt_2: switch\n}\n";
    gives(value, rename("stop", "halt_2"), renamed);
}

#[test]
fn an_element_that_an_events_hears_is_renamed_in_its_arm() {
    // The source of the arm is the element (spec 6.5): it follows the name, the name its arm binds stays.
    let before = |name: &str| {
        format!(
            "fn f(x: i32) -> (y: i32) {{
    y = events {{
        {name}(v) => yield v
    }}
}}

panel {{
    control {name}: numeric
}}
"
        )
    };
    gives(&before("level"), rename("level", "volts"), &before("volts"));
    // A new name that an arm already names, a notifier here, would change what that arm hears (R-23).
    let notifier = "fn f(n: notifier<i32>) -> (y: i32) {
    y = events {
        n(v) => yield v
    }
}

panel {
    control level: numeric
}
";
    refused(notifier, rename("level", "n"), "name.taken");
}

#[test]
fn panel_rename_refuses_a_name_that_another_element_has_or_that_is_no_name() {
    let before = with_panel("    control gain: numeric\n    control stop: switch\n");
    refused(&before, rename("stop", "gain"), "name.taken");
    refused(&before, rename("stop", "for"), "name.invalid");
}

#[test]
fn an_element_that_shows_a_terminal_is_renamed_with_it() {
    // `level` shows the input, `shown` the output: each is renamed with its terminal, in the signature and the body.
    let before = with_layout("    control level: numeric\n    indicator shown: numeric\n", "    element level at (0, 0)\n");
    let after_input = "fn f(volts: f64) -> (shown: f64) {\n    shown = volts\n}\n\npanel {\n    control volts: numeric\n    indicator shown: numeric\n}\n\nlayout {\n    element volts at (0, 0)\n}\n";
    gives(&before, rename("level", "volts"), after_input);
    let after_output = "fn f(level: f64) -> (result: f64) {\n    result = level\n}\n\npanel {\n    control level: numeric\n    indicator result: numeric\n}\n\nlayout {\n    element level at (0, 0)\n}\n";
    gives(&before, rename("shown", "result"), after_output);
    // `signature.rename` of the input renames the element that shows it, and of the output its indicator: the same texts.
    gives(&before, Op::SignatureRename { file: file(), terminal: Terminal::Input("level".to_owned()), name: "volts".to_owned() }, after_input);
    gives(&before, Op::SignatureRename { file: file(), terminal: Terminal::Output("shown".to_owned()), name: "result".to_owned() }, after_output);
}

#[test]
fn signature_rename_leaves_the_panel_when_no_element_shows_the_terminal() {
    // `gain` exists only live, and `level` is an indicator, which shows no input: only the signature and the body change.
    let before = with_layout("    control gain: numeric\n    indicator level: led\n", "    element level at (0, 0)\n");
    let after = "fn f(volts: f64) -> (shown: f64) {\n    shown = volts\n}\n\npanel {\n    control gain: numeric\n    indicator level: led\n}\n\nlayout {\n    element level at (0, 0)\n}\n";
    gives(&before, Op::SignatureRename { file: file(), terminal: Terminal::Input("level".to_owned()), name: "volts".to_owned() }, after);
}

const SWITCHES: &str = "fn f(on: bool) -> (lit: bool) {\n    lit = on\n}\n";

fn switches(items: &str) -> String {
    format!("{SWITCHES}\npanel {{\n{items}}}\n")
}

#[test]
fn a_new_kind_keeps_the_arguments_it_takes() {
    // A `led` takes `label:`; a `switch` takes `label:` and not `mode:`.
    gives(
        &switches("    control on: switch\n    indicator lit: switch(label: \"Lit\")\n"),
        set_kind("lit", "led", None),
        &switches("    control on: switch\n    indicator lit: led(label: \"Lit\")\n"),
    );
    gives(
        &switches("    control on: switch\n    control go: button(mode: held, label: \"Go\")\n"),
        set_kind("go", "switch", None),
        &switches("    control on: switch\n    control go: switch(label: \"Go\")\n"),
    );
}

#[test]
fn panel_set_kind_refuses_what_check_would_find_wrong_with_the_element() {
    let before = switches("    control on: switch\n    indicator lit: switch\n");
    // A `led` is no control (`LC5020`).
    let error = refused(&before, set_kind("on", "led", None), "params.invalid");
    assert!(error.message.contains("LC5020"), "{error:?}");
    // `on` is an input only: an indicator of its name is `LC5002`.
    let error = refused(&before, set_kind("on", "switch", Some(false)), "params.invalid");
    assert!(error.message.contains("LC5002"), "{error:?}");
    // A `numeric` does not show the `bool` of the input `on` (`LC5011`).
    let error = refused(&before, set_kind("on", "numeric", None), "params.invalid");
    assert!(error.message.contains("LC5011"), "{error:?}");
    refused(&before, set_kind("on", "dial", None), "params.invalid");
}

#[test]
fn an_argument_is_written_in_its_place_or_last_and_removed() {
    let button = |args: &str| switches(&format!("    control on: switch\n    control go: button{args}\n"));
    gives(&button(""), set_argument("go", "mode", Some("held")), &button("(mode: held)"));
    gives(&button("(mode: held)"), set_argument("go", "label", Some("\"Go\"")), &button("(mode: held, label: \"Go\")"));
    gives(&button("(mode: held, label: \"Go\")"), set_argument("go", "mode", Some("released")), &button("(mode: released, label: \"Go\")"));
    gives(&button("(mode: held, label: \"Go\")"), set_argument("go", "mode", None), &button("(label: \"Go\")"));
    gives(&button("(label: \"Go\")"), set_argument("go", "label", None), &button(""));
    // An argument of how the element looks is written as given: `check` gives `LC5021`, a warning.
    gives(&button(""), set_argument("go", "history", Some("20")), &button("(history: 20)"));
}

#[test]
fn panel_set_argument_refuses_what_changes_what_the_program_reads_wrongly() {
    let before = switches("    control on: switch\n    control go: button\n");
    let error = refused(&before, set_argument("go", "mode", Some("pressed")), "params.invalid");
    assert!(error.message.contains("LC5022"), "{error:?}");
    // A `default:` on an input (`LC5012`), and one of the wrong type (`LC3017`).
    let error = refused(&before, set_argument("on", "default", Some("true")), "params.invalid");
    assert!(error.message.contains("LC5012"), "{error:?}");
    let error = refused(&before, set_argument("go", "default", Some("1")), "params.invalid");
    assert!(error.message.contains("LC3017"), "{error:?}");
    // What is not one value of an argument.
    refused(&before, set_argument("go", "label", Some("\"a\", mode: held")), "params.invalid");
    refused(&before, set_argument("go", "label", Some("?")), "params.invalid");
    refused(&before, set_argument("go", "2x", Some("1")), "params.invalid");
}

#[test]
fn a_name_that_check_would_find_wrong_on_the_element_is_refused() {
    // `shown` is an output only: a control of its name is `LC5002`.
    let error = refused(SIGNAL, add("numeric", true, Some("shown"), None), "params.invalid");
    assert!(error.message.contains("LC5002"), "{error:?}");
    // `level` is an `f64` input, which a `switch` does not show (`LC5011`).
    let error = refused(SIGNAL, add("switch", true, Some("level"), None), "params.invalid");
    assert!(error.message.contains("LC5011"), "{error:?}");
    // A live element with a `default:` renamed onto an input (`LC5012`).
    let error = refused(&with_panel("    control gain: numeric(default: 0.5)\n"), rename("gain", "level"), "params.invalid");
    assert!(error.message.contains("LC5012"), "{error:?}");
    // An input renamed onto the name of a live `switch`, which would show it (`LC5011`).
    let rename_input = Op::SignatureRename { file: file(), terminal: Terminal::Input("level".to_owned()), name: "gain".to_owned() };
    let error = refused(&with_panel("    control gain: switch\n"), rename_input, "params.invalid");
    assert!(error.message.contains("LC5011"), "{error:?}");
    // With no error, a live element renamed onto an input shows it: a `numeric` shows the `f64` of `level`.
    gives(&with_panel("    control gain: numeric\n"), rename("gain", "level"), &with_panel("    control level: numeric\n"));
}

#[test]
fn a_new_kind_that_does_not_show_the_type_of_the_default_is_refused() {
    // The `default: 0.5` of a live element gives it an `f64`, which a `switch` does not show (`LC3017`).
    let error = refused(&with_panel("    control gain: numeric(default: 0.5)\n"), set_kind("gain", "switch", None), "params.invalid");
    assert!(error.message.contains("LC3017"), "{error:?}");
}
