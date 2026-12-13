//! `panel` of `run.start` (commands.md 6.4; ide.md 9; #554): the values of the panel, split by the session as the operator
//! window splits them. The expected values are worked out by hand from commands.md 6.4 and the program below.

use serde_json::{Value, json};

use super::{codes, ok, project, session};
use crate::Session;

/// Two inputs, `volts` and the button `go`, each with its control; a `switch`, a `numeric` with a `default:` and a `latched`
/// button that are no input; an indicator of the output `v`.
const SOAK: &str = "labcraft 1\n\nuse core\nuse ui\n\n/// Reads its panel.\nfn soak(volts: f64, go: bool) -> (v: f64, pressed: bool, f: bool, g: f64) {\n    v = core.mul(volts, 2.0)\n    pressed = core.and(go, true)\n    f = ui.get(fast)\n    g = ui.get(gain)\n}\n\npanel {\n    control volts: numeric\n    control go: button\n    control fast: switch\n    control gain: numeric(default: 1.5)\n    control stop: button\n    indicator v: numeric\n}\n";

fn soak_session() -> Session {
    let memory = project();
    memory.put("/p/soak.lcf", SOAK);
    session(&memory)
}

fn start(session: &mut Session, panel: Value) -> Value {
    ok(session, "run.start", json!({ "function": "soak", "panel": panel, "trace": "none" }))
}

fn outputs(report: &Value) -> Vec<Value> {
    report["outputs"].as_array().unwrap().iter().map(|output| output["value"].clone()).collect()
}

/// The elements the run set, in the order of its `panel`.
fn set_elements(report: &Value) -> Vec<String> {
    report["panel"].as_array().map_or_else(Vec::new, |panel| panel.iter().map(|entry| entry["element"].as_str().unwrap().to_owned()).collect())
}

/// An input's value is its argument; another element is set at 0 s, and left out at its starting value; the button that is an
/// input and that nothing gives is released.
#[test]
fn the_panel_gives_the_arguments_and_the_settings_at_0_s() {
    let mut session = soak_session();
    let report = start(&mut session, json!({ "volts": 2.5, "fast": true, "gain": 1.5 }));
    assert_eq!(report["status"], "ok", "{report}");
    assert_eq!(outputs(&report), [json!(5.0), json!(false), json!(true), json!(1.5)], "{report}");
    assert_eq!(set_elements(&report), ["fast"], "`gain` is at its starting value: {report}");
    let fast = &report["panel"][0];
    assert_eq!((&fast["value"], fast["at_ms"].as_f64()), (&json!(true), Some(0.0)), "{report}");
    // A button that is an input, given by `panel`, is given as it says.
    let report = start(&mut session, json!({ "volts": 1.0, "go": true, "gain": 3.0 }));
    assert_eq!(outputs(&report), [json!(2.0), json!(true), json!(false), json!(3.0)], "{report}");
    assert_eq!(set_elements(&report), ["gain"], "{report}");
}

/// A value at rest is left out before it is judged: the starting value of a `switch`, its type's default, and the `false` of
/// a `latched` button, which `set` would refuse (cli.md 6.4).
#[test]
fn values_at_rest_are_left_out_before_they_are_judged() {
    let mut session = soak_session();
    let report = start(&mut session, json!({ "volts": 1.0, "fast": false, "gain": 1.5, "stop": false }));
    assert_eq!(report["status"], "ok", "{report}");
    assert_eq!(set_elements(&report), Vec::<String>::new(), "{report}");
}

/// Without `panel`, `run.start` is as it was: the button that is an input has no argument (`LC8103`). With it, only the
/// input that is no button still needs one.
#[test]
fn a_button_that_is_an_input_is_released_only_with_a_panel() {
    let mut session = soak_session();
    let report = ok(&mut session, "run.start", json!({ "function": "soak", "args": { "volts": 1.0 }, "trace": "none" }));
    assert_eq!(codes(&report), ["LC8103"], "{report}");
    assert!(report["check"]["diagnostics"][0]["message"].as_str().unwrap().contains("`go`"), "{report}");
    let report = start(&mut session, json!({}));
    assert_eq!(codes(&report), ["LC8103"], "{report}");
    assert!(report["check"]["diagnostics"][0]["message"].as_str().unwrap().contains("`volts`"), "{report}");
    // `args` gives an input beside `panel`.
    let report = ok(&mut session, "run.start", json!({ "function": "soak", "args": { "volts": 1.0 }, "panel": { "fast": true }, "trace": "none" }));
    assert_eq!(outputs(&report), [json!(2.0), json!(false), json!(true), json!(1.5)], "{report}");
}

/// A `button` that is an input with a default takes its default when nothing gives it: only one with none is released.
#[test]
fn a_button_that_is_an_input_with_a_default_keeps_it() {
    let memory = project();
    memory.put(
        "/p/armed.lcf",
        "labcraft 1\n\nuse core\n\n/// Armed unless told.\nfn armed(go: bool = true) -> (on: bool) {\n    on = core.and(go, true)\n}\n\npanel {\n    control go: button\n}\n",
    );
    let mut session = session(&memory);
    let report = ok(&mut session, "run.start", json!({ "function": "armed", "panel": {}, "trace": "none" }));
    assert_eq!(outputs(&report), [json!(true)], "{report}");
}

/// What `panel` gives is judged as `args` and `set` judge it: a value that does not convert, an element that is an output or
/// that the panel does not hold.
#[test]
fn the_panel_is_judged_as_args_and_set_are() {
    let mut session = soak_session();
    let by_args = ok(&mut session, "run.start", json!({ "function": "soak", "args": { "volts": "abc", "go": false }, "trace": "none" }));
    let by_panel = start(&mut session, json!({ "volts": "abc" }));
    assert_eq!(codes(&by_panel), codes(&by_args), "{by_panel}");
    let by_set = ok(
        &mut session,
        "run.start",
        json!({ "function": "soak", "args": { "volts": 1.0, "go": false }, "set": [{ "element": "v", "value": 3.0, "at": "0 s" }], "trace": "none" }),
    );
    assert_eq!(codes(&start(&mut session, json!({ "volts": 1.0, "v": 3.0 }))), codes(&by_set));
    assert_eq!(codes(&start(&mut session, json!({ "volts": 1.0, "nope": 3.0 }))), ["LC8108"]);
}

/// An element named by `panel` and by `args` or `set` is `params.invalid`, and so is a key that is not a name.
#[test]
fn an_element_given_twice_is_wrong_usage() {
    let mut session = soak_session();
    for params in [
        json!({ "function": "soak", "panel": { "volts": 1.0 }, "args": { "volts": 2.0 } }),
        json!({ "function": "soak", "panel": { "volts": 1.0, "fast": true }, "set": [{ "element": "fast", "value": false, "at": "1 s" }] }),
        json!({ "function": "soak", "panel": { "not a name": 1.0 } }),
        json!({ "function": "soak", "panel": [1.0] }),
    ] {
        let error = session.execute("run.start", &params).unwrap_err();
        assert_eq!((error.code, error.parameter.as_deref()), ("params.invalid", Some("panel")), "{params}");
    }
}
