//! The examples of the start page (ide.md 10; acceptance-0.9.0, scenario 10, point 1): copied as its link copies them, each
//! runs as F5 runs it, on its bench and in real time, with nothing typed or chosen.

use std::time::Duration;

use labcraft::examples::{copy, is_copy};
use labcraft::session::Handle;
use labcraft_ide::catalog::{EXAMPLES, FOLDERS};
use labcraft_ide::{Host, RunOn, Running, default_bench};
use serde_json::{Value, json};

mod common;
use common::{Folder, follow, spawn};

/// The example that only its Stop ends, and the button of its panel.
const STOPPED: (&str, &str) = ("soak_bench", "stop");

fn command(session: &Handle, id: &str, params: Value) -> Value {
    session.send(id, params).wait(Duration::from_secs(30)).unwrap().unwrap_or_else(|error| panic!("{id}: {}", error.message))
}

/// What the window says of a run of `function` on `on`, in real time, the default of its clock; `stop`, the button that
/// ends it, pressed once it goes on.
fn run(session: &Handle, function: &str, on: &RunOn, stop: Option<&str>) -> Result<String, String> {
    let mut running = Running::start(session, function, 0.0, true, on, true);
    let mut pressed = false;
    let said = follow(session, &mut running, |running, since| {
        // Half a second is more than two periods of `soak_bench`, 200 ms: it measures, then the user presses Stop.
        if let (Some(element), Some(run), false) = (stop, running.run(), pressed)
            && since > Duration::from_millis(500)
        {
            command(session, "run.set_element", json!({ "run": run, "element": element, "value": true }));
            pressed = true;
        }
    })?;
    if stop.is_some() && !pressed { Err(format!("before its Stop: {said}")) } else { Ok(said) }
}

/// The copy that the link of the start page makes opens on the first example, and each of the seven runs to its end, with
/// no error, on the bench the window takes for it until the user chooses one.
#[test]
fn every_example_of_the_start_page_runs_with_f5() {
    let folder = Folder::new(&[]);
    copy(&FOLDERS[0], &folder.0).unwrap();
    assert!(is_copy(&folder.0), "the window gives each example its bench");
    let session = spawn(&folder.0, false, EXAMPLES[0].function());
    assert_eq!(session.snapshot().view.main.function.as_deref(), Some("projectile"));
    // The files that `Run` offers.
    let described = command(&session, "project.describe", json!({}));
    let offered: Vec<String> =
        described["simulations"].as_array().unwrap().iter().map(|listed| listed["file"].as_str().unwrap().to_owned()).collect();
    let mut failed = Vec::new();
    for example in EXAMPLES {
        let function = example.function().unwrap();
        let on = default_bench(&offered, Some(&function));
        assert!(example.simulation.is_none_or(|own| on == RunOn::File(own.to_owned())), "{}: `Run` does not offer its bench", example.name);
        match run(&session, &function, &on, (example.name == STOPPED.0).then_some(STOPPED.1)) {
            // Not "Ended with an error", nor a run refused or aborted.
            Ok(said) if said.starts_with("Ended in") => {}
            Ok(said) | Err(said) => failed.push(format!("{}: {said}", example.name)),
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
    let seven = ["projectile", "read_voltage", "check_voltage", "two_benches", "soak_bench", "run_station", "first_bench"];
    assert_eq!(EXAMPLES.iter().map(|example| example.name).collect::<Vec<_>>(), seven, "the seven examples of ide.md 10");
}
