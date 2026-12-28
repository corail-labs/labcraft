//! What the help says of the function that a node calls (ide.md 4, #1036): its inputs and its outputs, and its documentation
//! where it has one. Each text expected is written by hand from the file of the function, its name as `functions.list` gives it
//! (commands.md 6.1); that of `core.mul` from spec appendix A.1.

use super::*;

const BENCH: &str = "labcraft 1\n\nuse core\nuse driver\nuse tool\n\nfn main(x: f64) -> (y: f64) {\n    a = core.mul(x, 2.0)\n    b = driver.scale(a)\n    c = tool.probe(b)\n    y = read(c)\n}\n";
const READ: &str = "labcraft 1\n\nuse core\n\n/// Reads at the root.\nfn read(raw: f64) -> (level: f64) {\n    level = core.neg(raw)\n}\n";
const DRIVER_READ: &str =
    "labcraft 1\n\nuse core\n\n/// Reads the driver.\nfn read(volts: f64, gain: f64 = 2.0) -> (level: f64) {\n    level = core.mul(volts, gain)\n}\n";
/// `read` here is that of `driver` (spec 4, "Scope").
const DRIVER_SCALE: &str = "labcraft 1\n\n/// Scales a voltage.\n/// Twice.\nfn scale(volts: f64) -> (scaled: f64) {\n    scaled = read(volts)\n}\n";

fn bench() -> Harness<'static, State> {
    let files = [("/p/main.lcf", BENCH), ("/p/read.lcf", READ), ("/p/driver/read.lcf", DRIVER_READ), ("/p/driver/scale.lcf", DRIVER_SCALE)];
    let mut harness = harness(fake_shipped(&files));
    steps(&mut harness, 6);
    harness
}

/// A click on a node of the canvas, by its name and what it calls.
fn select(harness: &mut Harness<'_, State>, node: &str) {
    let (at, _) = canvas_element(harness, node);
    click_at(harness, at, Modifiers::NONE);
    steps(harness, 3);
}

/// A node that calls a function of `core`, one of a folder, one of a shipped library and one of the root.
#[test]
fn the_help_of_a_node_says_what_the_function_called_is() {
    let mut harness = bench();
    let called = [
        (
            "a, core.mul",
            ["a", "A", "A stands for a type: a number or a duration. Each call has its own.", "b", "B", "result", "A·B"].as_slice(),
            None,
        ),
        ("b, driver.scale", &["volts", "f64", "scaled"], Some("Scales a voltage.\nTwice.")),
        ("c, tool.probe", &["x", "f64", "y"], Some("Gives its input.")),
        ("y, read", &["raw", "f64", "level"], Some("Reads at the root.")),
    ];
    for (node, terminals, doc) in called {
        select(&mut harness, node);
        shot(&mut harness, &format!("inspector-node-{}", node.split(',').next().unwrap_or_default()));
        for text in terminals.iter().copied().chain(doc) {
            assert!(help_says(&harness, text), "`{text}` of `{node}`");
        }
        assert!(!help_says(&harness, "It has no documentation yet."), "`{node}`: a primitive has none to write");
    }
}

/// A call to a function of the same library is written without the name of the library: it is that function, never the one of
/// the same name at the root.
#[test]
fn a_call_inside_a_folder_is_of_the_function_of_that_folder() {
    let mut harness = bench();
    harness.state().host.send("view.show_function", json!({ "function": "driver.scale" })).take().unwrap().unwrap();
    steps(&mut harness, 6);
    select(&mut harness, "scaled, read");
    for text in ["driver.read", "Reads the driver.", "volts", "gain", "f64 = 2.0"] {
        assert!(help_says(&harness, text), "{text}");
    }
    assert!(!help_says(&harness, "Reads at the root."));
}

/// A folder `tool` of the project replaces the shipped library `tool` (cli.md 3): a call from the project is of its function,
/// while a call inside the shipped library stays of the shipped one.
#[test]
fn a_library_of_the_project_in_place_of_a_shipped_one_gives_its_own_function() {
    let file = |name: &'static str, text: &'static str| labcraft_engine::ShippedFile { name, bytes: text.as_bytes() };
    let files = vec![
        file("probe.lcf", "labcraft 1\n\n/// Gives its input.\nfn probe(x: f64) -> (y: f64) {\n    y = x\n}\n"),
        file("twice.lcf", "labcraft 1\n\nfn twice(x: f64) -> (y: f64) {\n    y = probe(x)\n}\n"),
    ];
    let shipped = Shipped::new(vec![labcraft_engine::ShippedLibrary { name: "tool", manifest: "name = \"tool\"\n", files, simulations: Vec::new() }]);
    let main = "labcraft 1\n\nuse tool\n\nfn main(x: f64) -> (y: f64) {\n    y = tool.probe(x)\n}\n";
    let own = "labcraft 1\n\n/// Probes the bench.\nfn probe(volts: f64) -> (y: f64) {\n    y = volts\n}\n";
    let mut harness = harness(fake_in(&[("/p/main.lcf", main), ("/p/tool/probe.lcf", own)], Arc::new(Still), shipped));
    steps(&mut harness, 6);
    select(&mut harness, "y, tool.probe");
    assert!(help_says(&harness, "volts") && help_says(&harness, "Probes the bench."));
    harness.state().host.send("view.show_file", json!({ "file": "<labcraft>/tool/twice.lcf" })).take().unwrap().unwrap();
    steps(&mut harness, 6);
    select(&mut harness, "y, probe");
    assert!(help_says(&harness, "x") && help_says(&harness, "Gives its input."));
}
