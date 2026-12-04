//! Scenario 8, point 1 (`docs/acceptance-0.6.0.md`): each element in the AccessKit tree with the role of its kind and the
//! name of its label; Tab through the controls in the order of their places; Space presses a `button` and flips a
//! `switch`; the arrows change a `numeric`. And what a control operated asks for (ide.md 3). No GPU: nothing is drawn.

mod common;

use common::{element, harness, named, named_as, taken, with};
use egui::Key;
use egui::accesskit::{Role, Toggled};
use egui_kittest::kittest::NodeT;
use labcraft_panel::{Act, Intent, Theme};
use serde_json::{Value, json};

fn operate(element: &str, act: Act) -> Intent {
    Intent::Operate { element: element.to_owned(), act }
}

/// One element of each kind of 4a and 4b, as a control and as an indicator where the kind is both, in two columns.
fn bench() -> Vec<labcraft_panel::Element> {
    vec![
        with(element("voltage", "numeric", true, (0, 0), Some(json!("230.03 V"))), "label", "Voltage"),
        element("reading", "numeric", false, (160, 0), Some(json!(12.5))),
        element("command", "text_box", true, (0, 56), Some(json!("MEAS?"))),
        element("answer", "text_box", false, (176, 56), Some(json!("ok"))),
        with(element("stop", "button", true, (0, 112), Some(json!(false))), "mode", "held"),
        element("go", "button", true, (104, 112), Some(json!(false))),
        element("output", "switch", true, (0, 160), Some(json!(false))),
        element("enabled", "switch", false, (72, 160), Some(json!(true))),
        element("verdict", "led", false, (144, 160), Some(json!("Verdict.Pass"))),
        element("dial", "dial", false, (0, 216), Some(json!(3))),
        element("trend", "chart", false, (0, 272), Some(json!([1, "2.0 V"]))),
        element("sweep", "graph", false, (328, 272), Some(json!([[0, 1, 2], [3, 4, 5]]))),
    ]
}

#[test]
fn each_element_has_the_role_of_its_kind_and_the_name_of_its_label() {
    let harness = harness(common::builder(&bench()), bench(), Theme::Light, true);
    let role = |role: Role, label: &str| named_as(&harness, role, label).accesskit_node().value();
    assert_eq!(role(Role::SpinButton, "Voltage"), Some("230.03 V".to_owned()));
    assert_eq!(role(Role::Label, "reading"), Some("12.5".to_owned()));
    assert_eq!(role(Role::TextInput, "command"), Some("MEAS?".to_owned()));
    assert_eq!(role(Role::Label, "answer"), Some("ok".to_owned()));
    assert_eq!(role(Role::Button, "stop"), Some("false".to_owned()));
    assert_eq!(role(Role::Status, "verdict"), Some("Verdict.Pass".to_owned()));
    // A kind that the table does not hold is a label with its value.
    assert_eq!(role(Role::Label, "dial"), Some("3".to_owned()));
    // A plot is an image with its last value (ide.md 3).
    assert_eq!(role(Role::Figure, "trend"), Some("2.0 V".to_owned()));
    assert_eq!(role(Role::Figure, "sweep"), Some("1 curve, 3 points".to_owned()));
    assert_eq!(named_as(&harness, Role::Switch, "output").accesskit_node().toggled(), Some(Toggled::False));
    assert_eq!(named_as(&harness, Role::Switch, "enabled").accesskit_node().toggled(), Some(Toggled::True));
}

/// Tab goes through the controls only, top to bottom then left to right, whatever their order in the section.
#[test]
fn tab_reaches_the_controls_in_the_order_of_their_places() {
    let mut elements = bench();
    elements.reverse();
    let mut harness = harness(common::builder(&elements), elements, Theme::Light, true);
    let mut reached = Vec::new();
    for _ in 0..5 {
        harness.key_press(Key::Tab);
        harness.run_steps(2);
        let focused = ["Voltage", "command", "stop", "go", "output", "reading", "answer", "enabled", "verdict", "dial"]
            .into_iter()
            .filter(|label| named(&harness, label).is_focused())
            .collect::<Vec<_>>();
        reached.extend(focused);
    }
    assert_eq!(reached, ["Voltage", "command", "stop", "go", "output"]);
}

/// Space presses a `button`, and its release releases a `held` one; a `latched` one has nothing to release (cli.md 6.4).
#[test]
fn space_presses_a_button() {
    let mut harness = harness(common::builder(&bench()), bench(), Theme::Light, true);
    named(&harness, "stop").focus();
    harness.run_steps(2);
    harness.key_down(Key::Space);
    harness.run_steps(2);
    assert_eq!(taken(&mut harness), [operate("stop", Act::Press)]);
    harness.key_up(Key::Space);
    harness.run_steps(2);
    assert_eq!(taken(&mut harness), [operate("stop", Act::Release)]);

    named(&harness, "go").focus();
    harness.run_steps(2);
    harness.key_down(Key::Space);
    harness.run_steps(2);
    harness.key_up(Key::Space);
    harness.run_steps(2);
    assert_eq!(taken(&mut harness), [operate("go", Act::Press)]);
}

/// A click on a `held` button presses it while the pointer is down, and releases it after.
#[test]
fn a_click_presses_and_releases_a_held_button() {
    let mut harness = harness(common::builder(&bench()), bench(), Theme::Light, true);
    named(&harness, "stop").click();
    harness.run_steps(3);
    assert_eq!(taken(&mut harness), [operate("stop", Act::Press), operate("stop", Act::Release)]);
}

/// A press and its release in one frame, a tap or the action of a screen reader, still press the button, and release a
/// `held` one.
#[test]
fn a_tap_presses_a_button() {
    let mut harness = harness(common::builder(&bench()), bench(), Theme::Light, true);
    named(&harness, "stop").click_accesskit();
    harness.run_steps(2);
    named(&harness, "go").click_accesskit();
    harness.run_steps(2);
    assert_eq!(taken(&mut harness), [operate("stop", Act::Press), operate("stop", Act::Release), operate("go", Act::Press)]);
}

/// One button held at a time: a second one pressed releases the first, which the run would otherwise keep down.
#[test]
fn a_second_button_releases_the_first() {
    let mut elements = bench();
    elements.push(with(element("pause", "button", true, (0, 272), Some(json!(false))), "mode", "released"));
    let mut harness = harness(common::builder(&elements), elements, Theme::Light, true);
    named(&harness, "stop").focus();
    harness.run_steps(2);
    harness.key_down(Key::Space);
    harness.run_steps(2);
    named(&harness, "pause").click();
    harness.run_steps(3);
    let intents = taken(&mut harness);
    assert_eq!(intents.first(), Some(&operate("stop", Act::Press)));
    assert!(intents.contains(&operate("stop", Act::Release)), "{intents:?}");
    assert!(intents.contains(&operate("pause", Act::Press)), "{intents:?}");
    harness.key_up(Key::Space);
}

/// A `numeric` left empty sends nothing: an empty text is no value.
#[test]
fn an_empty_numeric_sends_nothing() {
    let mut harness = harness(common::builder(&bench()), bench(), Theme::Light, true);
    named(&harness, "Voltage").focus();
    harness.run_steps(2);
    named(&harness, "Voltage").type_text("1");
    harness.run_steps(2);
    harness.key_press(Key::Backspace);
    harness.run_steps(2);
    harness.key_press(Key::Enter);
    harness.run_steps(2);
    assert_eq!(taken(&mut harness), []);
}

/// Space and a click flip a `switch`: it writes the other value.
#[test]
fn space_flips_a_switch() {
    let mut harness = harness(common::builder(&bench()), bench(), Theme::Light, true);
    named(&harness, "output").focus();
    harness.run_steps(2);
    harness.key_press(Key::Space);
    harness.run_steps(2);
    assert_eq!(taken(&mut harness), [operate("output", Act::Set(Value::Bool(true)))]);
    named(&harness, "output").click();
    harness.run_steps(2);
    assert_eq!(taken(&mut harness), [operate("output", Act::Set(Value::Bool(true)))]);
}

/// The arrows change a `numeric` by its last digit shown: 230.03 V up is 230.04 V, down 230.02 V.
#[test]
fn the_arrows_change_a_numeric_by_its_last_digit() {
    let mut harness = harness(common::builder(&bench()), bench(), Theme::Light, true);
    named(&harness, "Voltage").focus();
    harness.run_steps(2);
    harness.key_press(Key::ArrowUp);
    harness.run_steps(2);
    harness.key_press(Key::ArrowDown);
    harness.run_steps(2);
    assert_eq!(taken(&mut harness), [operate("voltage", Act::Set(json!("230.04 V"))), operate("voltage", Act::Set(json!("230.02 V")))]);
    // The arrows keep the focus where it is.
    assert!(named(&harness, "Voltage").is_focused());
}

/// A value typed is entered by Enter, or when the focus leaves it; Escape forgets it.
#[test]
fn a_value_typed_is_entered() {
    let mut harness = harness(common::builder(&bench()), bench(), Theme::Light, true);
    named(&harness, "command").focus();
    harness.run_steps(2);
    named(&harness, "command").type_text("*IDN?");
    harness.run_steps(2);
    assert_eq!(taken(&mut harness), []);
    harness.key_press(Key::Enter);
    harness.run_steps(2);
    assert_eq!(taken(&mut harness), [operate("command", Act::Set(json!("*IDN?")))]);

    named(&harness, "Voltage").focus();
    harness.run_steps(2);
    named(&harness, "Voltage").type_text("12");
    harness.run_steps(2);
    harness.key_press(Key::Tab);
    harness.run_steps(2);
    assert_eq!(taken(&mut harness), [operate("voltage", Act::Set(json!(12)))]);

    named(&harness, "Voltage").focus();
    harness.run_steps(2);
    named(&harness, "Voltage").type_text("230 V");
    harness.run_steps(2);
    harness.key_press(Key::Escape);
    harness.run_steps(2);
    harness.key_press(Key::Tab);
    harness.run_steps(2);
    assert_eq!(taken(&mut harness), []);
}

/// Outside a run, the controls show their values and take no gesture, nor the focus.
#[test]
fn outside_a_run_nothing_is_operated() {
    let mut harness = harness(common::builder(&bench()), bench(), Theme::Light, false);
    named(&harness, "stop").click();
    harness.key_press(Key::Tab);
    harness.key_press(Key::Space);
    harness.run_steps(3);
    assert_eq!(taken(&mut harness), []);
    assert!(!named(&harness, "Voltage").is_focused());
    assert_eq!(named_as(&harness, Role::SpinButton, "Voltage").accesskit_node().value(), Some("230.03 V".to_owned()));
}
