//! The list of types names each type as the file that it goes into writes it (notation 2.4, 2.6). Each text expected is worked
//! out by hand from spec 4, "Scope": a type of the library of the file has its short name, a type of any other library is
//! qualified and has its `use`, and nothing uses the root; then from the canonical form of spec 5.2: the `use` lines in code
//! point order, `{}` for an empty body. Quick insertion names a function by the same rule.

use egui::accesskit::Role;
use egui_kittest::kittest::NodeT as _;

use super::add_input::input_menu;
use super::project_menu::open_menu;
use super::types::{click, settle, show, type_in};
use super::*;

const MODE: &str = "labcraft 1\n\ntype Mode = enum { Fast, Slow }\n";
const GAIN: &str = "labcraft 1\n\ntype Gain = struct { factor: f64 }\n";
const STEP: &str = "labcraft 1\n\ntype Step = struct { low: f64 }\n";

/// A function and a type at the root, a library, and a library with a sub-library.
const LIBRARIES: [(&str, &str); 9] = [
    ("/p/Step.lct", STEP),
    ("/p/driver/Mode.lct", MODE),
    ("/p/driver/Step.lct", STEP),
    ("/p/driver/read.lcf", "labcraft 1\n\nfn read(x: f64) -> () {}\n"),
    ("/p/a/Step.lct", STEP),
    ("/p/a/b/Gain.lct", GAIN),
    ("/p/a/b/Step.lct", STEP),
    ("/p/a/b/level.lcf", "labcraft 1\n\nfn level(x: f64) -> () {}\n"),
    ("/p/start.lcf", "labcraft 1\n\nfn start(x: f64) -> () {}\n"),
];

/// A project of `files` with no error, `broken.lcf` of every bench made to check, and the shipped library `tool` with its type `Unit`.
fn bench(files: &[(&str, &str)]) -> Harness<'static, State> {
    let clean = [("/p/broken.lcf", "labcraft 1\n\nfn broken() -> () {}\n")];
    let harness = harness(fake_shipped(&[&clean[..], files].concat()));
    assert_eq!(errors(&harness), Vec::<Value>::new(), "CONTROL: the project checks");
    harness
}

/// The errors that `check` finds in the project.
fn errors(harness: &Harness<'_, State>) -> Vec<Value> {
    let report = harness.state().host.session.borrow_mut().execute("library.check", &json!({})).unwrap();
    let diagnostics = report["diagnostics"].as_array().cloned().unwrap_or_default();
    diagnostics.into_iter().filter(|diagnostic| diagnostic["severity"] == "error").collect()
}

/// The rows of the list of types open under `title` once `query` is typed in its search, from the top.
fn offered(harness: &mut Harness<'_, State>, title: &str, query: &str) -> Vec<String> {
    harness.input_mut().events.push(egui::Event::Text(query.to_owned()));
    steps(harness, 2);
    let title = harness.get_by_label(title).rect();
    let mut rows: Vec<(f32, String)> = harness
        .query_all_by_role(Role::Button)
        .filter(|node| (node.rect().left() - title.left()).abs() < 1.0 && node.rect().top() > title.top())
        .filter_map(|node| Some((node.rect().top(), node.accesskit_node().label()?)))
        .collect();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    rows.into_iter().map(|(_, row)| row).collect()
}

/// Enter takes the one row for `query`, which must be `named`, the two differing in their case alone: what is wrong, if anything, in
/// the rows, in the text of `path`, its `layout` left out, or in the errors of the project, whose codes must be `codes`.
fn wrong(harness: &mut Harness<'_, State>, title: &str, (query, named): (&str, &str), (path, text): (&str, &str), codes: &[&str]) -> Option<String> {
    let rows = offered(harness, title, query);
    harness.key_press(Key::Enter);
    settle(harness);
    let written = file(harness, path).unwrap_or_default();
    let written = written.split("\nlayout {").next().unwrap_or_default();
    let errors = errors(harness);
    let right = rows == [named] && written == text && errors.iter().map(|error| &error["code"]).eq(codes);
    (!right).then(|| format!("{path}: `{query}` offers {rows:?}, writes\n{written}and the check says {}", json!(errors)))
}

/// "Type…" of the menu of the terminal of the input `x` of `function`.
fn open_types_of_x(harness: &mut Harness<'_, State>, function: &str) {
    harness.state().host.send("view.show_function", json!({ "function": function })).take().unwrap().unwrap();
    steps(harness, 6);
    input_menu(harness, "x");
    menu_entry(harness, "Type…").click();
    steps(harness, 3);
}

/// The type of an input: of a library of the project and of a shipped one from the root, then of the library of the function.
#[test]
fn the_type_of_an_input_is_named_as_its_file_writes_it() {
    let start = "/p/start.lcf";
    let cases = [
        ("start", ("mode", "driver.Mode"), (start, "labcraft 1\n\nuse driver\n\nfn start(x: driver.Mode) -> () {}\n")),
        ("start", ("unit", "tool.Unit"), (start, "labcraft 1\n\nuse tool\n\nfn start(x: tool.Unit) -> () {}\n")),
        ("driver.read", ("mode", "Mode"), ("/p/driver/read.lcf", "labcraft 1\n\nfn read(x: Mode) -> () {}\n")),
        ("a.b.level", ("gain", "Gain"), ("/p/a/b/level.lcf", "labcraft 1\n\nfn level(x: Gain) -> () {}\n")),
    ];
    let mut found = Vec::new();
    for (function, chosen, expected) in cases {
        let mut harness = bench(&LIBRARIES);
        open_types_of_x(&mut harness, function);
        found.extend(wrong(&mut harness, "A new type for input x", chosen, expected, &[]));
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// In a folder whose manifest gives a `name`, a type of a sub-library has its short name in the files of that library, and
/// its whole name at the root (spec 4.2).
#[test]
fn the_types_of_a_folder_with_a_name_are_named_as_its_files_write_them() {
    let read = "/p/raw/read.lcf";
    let files = [
        ("/p/labcraft.toml", "name = \"meas\"\nversion = \"1.0.0\"\n"),
        ("/p/raw/Mode.lct", MODE),
        (read, "labcraft 1\n\nfn read(x: f64) -> () {}\n"),
        ("/p/start.lcf", "labcraft 1\n\nfn start(x: f64) -> () {}\n"),
    ];
    let cases = [
        ("raw.read", ("mode", "Mode"), (read, "labcraft 1\n\nfn read(x: Mode) -> () {}\n")),
        ("start", ("mode", "meas.raw.Mode"), ("/p/start.lcf", "labcraft 1\n\nuse meas.raw\n\nfn start(x: meas.raw.Mode) -> () {}\n")),
    ];
    let mut found = Vec::new();
    for (function, chosen, expected) in cases {
        let mut harness = bench(&files);
        open_types_of_x(&mut harness, function);
        shot(&mut harness, &format!("types-of-a-named-folder-{function}"));
        found.extend(wrong(&mut harness, "A new type for input x", chosen, expected, &[]));
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// The type of a field added to a struct, of a sub-library too: `a.b.Gain` in a file of `a`, `Gain` in a file of `a.b`.
#[test]
fn the_type_of_a_field_is_named_as_its_file_writes_it() {
    let cases = [
        ("Step.lct", ("mode", "driver.Mode"), "labcraft 1\n\nuse driver\n\ntype Step = struct { low: f64, added: driver.Mode }\n"),
        ("driver/Step.lct", ("mode", "Mode"), "labcraft 1\n\ntype Step = struct { low: f64, added: Mode }\n"),
        ("a/Step.lct", ("gain", "a.b.Gain"), "labcraft 1\n\nuse a.b\n\ntype Step = struct { low: f64, added: a.b.Gain }\n"),
        ("a/b/Step.lct", ("gain", "Gain"), "labcraft 1\n\ntype Step = struct { low: f64, added: Gain }\n"),
    ];
    let mut found = Vec::new();
    for (shown, chosen, text) in cases {
        let mut harness = bench(&LIBRARIES);
        show(&mut harness, shown);
        click(&mut harness, "Add field");
        type_in(&mut harness, "added");
        found.extend(wrong(&mut harness, "The type of added", chosen, (format!("/p/{shown}").as_str(), text), &[]));
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// The type of a `queue.new` inserted in `main`. Its queue is `queue2`, since `queue` is the library (N-14, R-1), and its line is
/// between `a` and `y` in the order of spec 5.2.
#[test]
fn the_type_of_a_queue_inserted_is_named_as_its_file_writes_it() {
    let mut harness = bench(&LIBRARIES);
    steps(&mut harness, 4);
    let (on_a, _) = canvas_element(&harness, "a, core.mul");
    click_at(&mut harness, on_a + egui::vec2(40.0, 200.0), Modifiers::NONE);
    harness.key_press(Key::Space);
    steps(&mut harness, 3);
    type_then_enter(&mut harness, "queue.new");
    let text = "labcraft 1\n\nuse core\nuse driver\nuse queue\n\nfn main(x: f64) -> (y: f64) {\n    a = core.mul(x, 2.0)\n    queue2, _ = queue.new<driver.Mode>()\n    y = core.add(a, 1.0)\n}\n";
    let title = "The type of queue.new (Escape: none yet)";
    // An insertion leaves the required input `capacity` to wire, whatever the type: `LC2101`.
    let found = wrong(&mut harness, title, ("mode", "driver.Mode"), ("/p/main.lcf", text), &["LC2101"]);
    assert_eq!(found, None);
}

/// A function of the library of the file, inserted by its short name: the call is short, without a `use`, and
/// it draws.
#[test]
fn a_function_inserted_in_its_own_library_has_its_short_name() {
    let to_volts = "labcraft 1\n\nfn to_volts(raw: f64) -> (volts: f64) {\n    volts = raw\n}\n";
    let read_volts = "labcraft 1\n\nfn read_volts(raw: f64) -> (volts: f64) {\n    volts = to_volts(raw)\n}\n";
    let mut harness = bench(&[("/p/meas/to_volts.lcf", to_volts), ("/p/meas/read_volts.lcf", read_volts)]);
    show(&mut harness, "meas/read_volts.lcf");
    let (on_call, _) = canvas_element(&harness, "volts, to_volts");
    click_at(&mut harness, on_call + egui::vec2(40.0, 200.0), Modifiers::NONE);
    harness.key_press(Key::Space);
    steps(&mut harness, 3);
    type_then_enter(&mut harness, "to_volts");
    settle(&mut harness);
    let expected = "labcraft 1\n\nfn read_volts(raw: f64) -> (volts: f64) {\n    volts = to_volts(raw)\n    volts2 = to_volts()\n}\n";
    let written = text_of(&harness, "/p/meas/read_volts.lcf");
    assert_eq!(written.split("\nlayout {").next(), Some(expected));
    // The insertion leaves the required input `raw` to wire.
    let codes: Vec<Value> = errors(&harness).iter().map(|error| error["code"].clone()).collect();
    assert_eq!(codes, ["LC2101"]);
    canvas_element(&harness, "volts2, to_volts");
}

/// `New type ▸ Alias…` in the folder `driver`: an alias of a type of that folder.
#[test]
fn a_new_type_names_a_type_of_its_folder_without_its_library() {
    let mut harness = bench(&[("/p/driver/Mode.lct", MODE)]);
    open_menu(&mut harness, "type Mode");
    super::types::new_type(&mut harness, "Alias…");
    type_in(&mut harness, "Speed");
    let title = "The type that driver/Speed.lct stands for";
    let found = wrong(&mut harness, title, ("mode", "Mode"), ("/p/driver/Speed.lct", "labcraft 1\n\ntype Speed = Mode\n"), &[]);
    assert_eq!(found, None);
}

/// Nothing uses the root (spec 4): a type of the root is offered in a file of the root alone, so `Mode` in a file of `driver` is one
/// row, that of `driver`, though the root has a `Mode` too.
#[test]
fn a_type_of_the_root_is_offered_in_a_file_of_the_root_alone() {
    let plan = "labcraft 1\n\ntype Plan = struct { count: i32 }\n";
    let root = [&LIBRARIES[..], &[("/p/Mode.lct", MODE), ("/p/Plan.lct", plan)]].concat();
    let title = "A new type for input x";
    let mut found = Vec::new();
    let mut harness = bench(&root);
    open_types_of_x(&mut harness, "driver.read");
    let rows = offered(&mut harness, title, "plan");
    if rows != ["Write `plan` as typed"] {
        found.push(format!("driver/read.lcf: `plan` offers {rows:?}"));
    }
    let mut harness = bench(&root);
    open_types_of_x(&mut harness, "driver.read");
    let expected = ("/p/driver/read.lcf", "labcraft 1\n\nfn read(x: Mode) -> () {}\n");
    found.extend(wrong(&mut harness, title, ("mode", "Mode"), expected, &[]));
    let mut harness = bench(&root);
    open_types_of_x(&mut harness, "start");
    found.extend(wrong(&mut harness, title, ("plan", "Plan"), ("/p/start.lcf", "labcraft 1\n\nfn start(x: Plan) -> () {}\n"), &[]));
    assert!(found.is_empty(), "{}", found.join("\n"));
}
