//! Scenario 8, point 1 (`docs/acceptance-0.6.0.md`): each element in the AccessKit tree with the role of its kind and the
//! name of its label; Tab through the controls in the order of their places; Space presses a `button` and flips a
//! `switch`; the arrows change a `numeric`. And what a control operated asks for (ide.md 3). No GPU: nothing is drawn.

mod common;

use common::{element, harness, named, named_as, taken, with};
use egui::Key;
use egui::accesskit::{Role, Toggled};
use egui_kittest::kittest::NodeT;
use kit_i18n::{Said, says};
use labcraft_panel::{Act, Intent, Theme};
use serde_json::{Value, json};

fn operate(element: &str, act: Act) -> Intent {
    Intent::Operate { element: element.to_owned(), act }
}

/// One element of each kind of 4a and 4b, as a control and as an indicator where the kind is both, in two columns.
fn bench() -> Vec<labcraft_panel::Element> {
    vec![
        // Of an `f64[V]`, which it shows in volts.
        labcraft_panel::Element {
            unit: Some("V".to_owned()),
            ..with(element("voltage", "numeric", true, (0, 0), Some(json!("230.03 V"))), "label", "Voltage")
        },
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
    // A number typed alone takes the unit the control shows, V (#610).
    assert_eq!(taken(&mut harness), [operate("voltage", Act::Set(json!("12 V")))]);

    // A unit typed in any case, without its space, goes as the language writes it; one that spells two is said, not sent.
    for (typed, asked) in [
        ("500mv", operate("voltage", Act::Set(json!("500 mV")))),
        (
            "2 pa",
            Intent::Say(says!(
                "{element}: {why}",
                element = "Voltage",
                why = Said::message("`pa` may be `Pa` or `pA`: type the unit as it is written".to_owned())
            )),
        ),
    ] {
        named(&harness, "Voltage").focus();
        harness.run_steps(2);
        named(&harness, "Voltage").type_text(typed);
        harness.run_steps(2);
        harness.key_press(Key::Enter);
        harness.run_steps(2);
        assert_eq!(taken(&mut harness), [asked]);
    }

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

/// Scenario 2 of `docs/acceptance-0.6.0.md` with a resource that ends `INSTR`, as `ASRL3::INSTR`.
fn resource() -> Vec<labcraft_panel::Element> {
    vec![
        with(element("resource", "text_box", true, (0, 0), Some(json!("ASRL3::INSTR"))), "label", "Resource"),
        element("count", "numeric", true, (0, 56), Some(json!(12))),
    ]
}

fn press(harness: &mut egui_kittest::Harness<'_, common::State>, key: Key, modifiers: egui::Modifiers) {
    harness.key_press_modifiers(modifiers, key);
    harness.run_steps(2);
}

/// Entering a field selects the value shown, all of it: a character typed takes its place (ide.md 3, #614). Worked out from
/// the rule: `7` typed into `12` entered is `7`, and into `ASRL3::INSTR` entered, `7`.
#[test]
fn entering_a_field_selects_the_value_shown() {
    let mut harness = harness(common::builder(&resource()), resource(), Theme::Light, true);
    named(&harness, "count").focus();
    harness.run_steps(2);
    named(&harness, "count").type_text("7");
    harness.run_steps(2);
    press(&mut harness, Key::Enter, egui::Modifiers::NONE);
    assert_eq!(taken(&mut harness), [operate("count", Act::Set(json!(7)))]);

    // By Tab, from the field before it.
    named(&harness, "count").focus();
    harness.run_steps(2);
    press(&mut harness, Key::Tab, egui::Modifiers::SHIFT);
    assert!(named(&harness, "Resource").is_focused());
    named(&harness, "Resource").type_text("7");
    harness.run_steps(2);
    press(&mut harness, Key::Enter, egui::Modifiers::NONE);
    assert_eq!(taken(&mut harness), [operate("resource", Act::Set(json!("7")))]);
}

/// The keys of a text field place the caret, so that one character is corrected: Home, four times →, Delete, then `21`,
/// make `ASRL3::INSTR` into `ASRL21::INSTR`; → then ← puts the caret before the last character, where `1` goes.
#[test]
fn the_arrows_place_the_caret_to_correct_a_character() {
    let mut harness = harness(common::builder(&resource()), resource(), Theme::Light, true);
    named(&harness, "Resource").focus();
    harness.run_steps(2);
    press(&mut harness, Key::Home, egui::Modifiers::NONE);
    for _ in 0..4 {
        press(&mut harness, Key::ArrowRight, egui::Modifiers::NONE);
    }
    press(&mut harness, Key::Delete, egui::Modifiers::NONE);
    named(&harness, "Resource").type_text("21");
    harness.run_steps(2);
    // What is typed is not sent before it is entered; the field says it.
    assert_eq!(taken(&mut harness), []);
    assert_eq!(named(&harness, "Resource").accesskit_node().value(), Some("ASRL21::INSTR".to_owned()));
    press(&mut harness, Key::Enter, egui::Modifiers::NONE);
    assert_eq!(taken(&mut harness), [operate("resource", Act::Set(json!("ASRL21::INSTR")))]);
    assert!(named(&harness, "Resource").is_focused());

    named(&harness, "count").focus();
    harness.run_steps(2);
    press(&mut harness, Key::ArrowRight, egui::Modifiers::NONE);
    press(&mut harness, Key::ArrowLeft, egui::Modifiers::NONE);
    named(&harness, "count").type_text("5");
    harness.run_steps(2);
    press(&mut harness, Key::Tab, egui::Modifiers::NONE);
    assert_eq!(taken(&mut harness), [operate("count", Act::Set(json!(152)))]);
}

/// The click that enters a field selects the value shown, as Tab does: `COM3` typed then takes its place. A click in a field
/// entered places the caret where it is: at the end of the text, past its last character, `?` goes after `ASRL3::INSTR`.
/// The window puts 8 around the panel and the panel 16 around its elements: the field of `Resource` is from x 24, and from
/// y 24 + 18 = 42 to 24 + 48 = 72, so (150, 57) is in it, past the text.
#[test]
fn a_click_enters_then_places_the_caret() {
    let mut harness = harness(common::builder(&resource()), resource(), Theme::Light, true);
    click_at(&mut harness, egui::pos2(150.0, 57.0));
    assert!(named(&harness, "Resource").is_focused());
    named(&harness, "Resource").type_text("COM3");
    harness.run_steps(2);
    press(&mut harness, Key::Enter, egui::Modifiers::NONE);
    assert_eq!(taken(&mut harness), [operate("resource", Act::Set(json!("COM3")))]);
    // The run has not given `COM3` back: the field holds `ASRL3::INSTR` again, all of it selected.
    click_at(&mut harness, egui::pos2(150.0, 57.0));
    named(&harness, "Resource").type_text("?");
    harness.run_steps(2);
    press(&mut harness, Key::Enter, egui::Modifiers::NONE);
    assert_eq!(taken(&mut harness), [operate("resource", Act::Set(json!("ASRL3::INSTR?")))]);
}

/// ↑ and ↓ change a `numeric` only while its field holds the value shown: once `5` is typed, ↑ sends nothing, and Enter
/// sends 5.
#[test]
fn the_arrows_leave_a_number_typed_alone() {
    let mut harness = harness(common::builder(&resource()), resource(), Theme::Light, true);
    named(&harness, "count").focus();
    harness.run_steps(2);
    named(&harness, "count").type_text("5");
    harness.run_steps(2);
    press(&mut harness, Key::ArrowUp, egui::Modifiers::NONE);
    assert_eq!(taken(&mut harness), []);
    press(&mut harness, Key::Enter, egui::Modifiers::NONE);
    assert_eq!(taken(&mut harness), [operate("count", Act::Set(json!(5)))]);
}

/// The arrows at the end of `count` (at (0, 56), 144 by 48): the window puts 8 around the panel and the panel 16 around
/// its elements, so its field is from x 24 to 168 and from y 80 + 18 = 98 to 128, its arrows from x 168 - 16 - 2 = 150, the
/// upper one above y 113: (159, 105) is on it. Pressed, it steps what is typed when the field was changed (`50` up is 51,
/// and nothing else is sent), otherwise the value (12 up is 13), after a value typed in another field (`COM3`).
#[test]
fn the_arrow_buttons_step_what_is_typed() {
    let up = egui::pos2(159.0, 105.0);
    let mut harness = harness(common::builder(&resource()), resource(), Theme::Light, true);
    named(&harness, "count").focus();
    harness.run_steps(2);
    named(&harness, "count").type_text("50");
    harness.run_steps(2);
    click_at(&mut harness, up);
    assert_eq!(taken(&mut harness), [operate("count", Act::Set(json!(51)))]);
    assert!(named(&harness, "count").is_focused());
    press(&mut harness, Key::Tab, egui::Modifiers::NONE);
    assert_eq!(taken(&mut harness), []);

    named(&harness, "Resource").focus();
    harness.run_steps(2);
    named(&harness, "Resource").type_text("COM3");
    harness.run_steps(2);
    click_at(&mut harness, up);
    assert_eq!(taken(&mut harness), [operate("resource", Act::Set(json!("COM3"))), operate("count", Act::Set(json!(13)))]);
}

/// What a paste brings that no key types in a field, a tab or a line break, is not sent: `COM3` pasted with a tab
/// after it is `COM3`.
#[test]
fn a_paste_sends_no_control_character() {
    let mut harness = harness(common::builder(&resource()), resource(), Theme::Light, true);
    named(&harness, "Resource").focus();
    harness.run_steps(2);
    harness.input_mut().events.push(egui::Event::Paste("COM3\t".to_owned()));
    harness.run_steps(2);
    press(&mut harness, Key::Enter, egui::Modifiers::NONE);
    assert_eq!(taken(&mut harness), [operate("resource", Act::Set(json!("COM3")))]);
}

/// A field entered and left as it was sends nothing, by Tab, Enter or Escape; Escape puts the value shown back in place of
/// what is typed, and keeps the focus.
#[test]
fn a_field_left_as_it_was_sends_nothing() {
    let mut harness = harness(common::builder(&resource()), resource(), Theme::Light, true);
    named(&harness, "Resource").focus();
    harness.run_steps(2);
    press(&mut harness, Key::Enter, egui::Modifiers::NONE);
    press(&mut harness, Key::Tab, egui::Modifiers::NONE);
    assert!(named(&harness, "count").is_focused());
    press(&mut harness, Key::Tab, egui::Modifiers::NONE);
    assert_eq!(taken(&mut harness), []);

    named(&harness, "Resource").focus();
    harness.run_steps(2);
    named(&harness, "Resource").type_text("COM3");
    harness.run_steps(2);
    press(&mut harness, Key::Escape, egui::Modifiers::NONE);
    assert!(named(&harness, "Resource").is_focused());
    assert_eq!(named(&harness, "Resource").accesskit_node().value(), Some("ASRL3::INSTR".to_owned()));
    press(&mut harness, Key::Enter, egui::Modifiers::NONE);
    assert_eq!(taken(&mut harness), []);
}

/// A field left as it was follows its value: the run changes it, and what is typed then takes the place of the new one.
#[test]
fn a_field_left_as_it_was_follows_its_value() {
    let mut harness = harness(common::builder(&resource()), resource(), Theme::Light, true);
    named(&harness, "Resource").focus();
    harness.run_steps(2);
    harness.state_mut().elements[0].value = Some(json!("TCPIP::10.0.0.7::INSTR"));
    harness.run_steps(2);
    assert_eq!(named(&harness, "Resource").accesskit_node().value(), Some("TCPIP::10.0.0.7::INSTR".to_owned()));
    named(&harness, "Resource").type_text("COM3");
    harness.run_steps(2);
    press(&mut harness, Key::Enter, egui::Modifiers::NONE);
    assert_eq!(taken(&mut harness), [operate("resource", Act::Set(json!("COM3")))]);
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

/// A `dropdown` of three variants as a control, its value the second; another as an indicator; an `error` under them.
fn choices() -> Vec<labcraft_panel::Element> {
    let variants = |element: labcraft_panel::Element| labcraft_panel::Element {
        variants: ["Mode.Off", "Mode.Slow", "Mode.Fast"].map(str::to_owned).into(),
        ..element
    };
    let timeout = json!({ "category": "io.timeout", "code": 5, "message": "no answer", "origin": {}, "others": [] });
    vec![
        variants(element("mode", "dropdown", true, (0, 0), Some(json!("Mode.Slow")))),
        variants(element("speed", "dropdown", false, (160, 0), Some(json!("Mode.Fast")))),
        element("fault", "error", false, (0, 160), Some(timeout)),
    ]
}

/// Room under the panel for the list of `mode`, which is drawn past it.
fn with_room(elements: &[labcraft_panel::Element]) -> egui_kittest::HarnessBuilder<common::State> {
    common::builder(elements).with_size(egui::vec2(480.0, 320.0))
}

/// A press and a release of the primary button of the pointer at a point of the window.
fn click_at(harness: &mut egui_kittest::Harness<'_, common::State>, at: egui::Pos2) {
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    harness.input_mut().events.push(egui::Event::PointerMoved(at));
    harness.run_steps(1);
    harness.input_mut().events.push(button(true));
    harness.run_steps(1);
    harness.input_mut().events.push(button(false));
    harness.run_steps(2);
}

/// A `dropdown` control is a combo box that says the name of its variant and whether its list is open; an indicator, a
/// label; an `error`, a status that says all of it, as `string.format` writes it (spec 5.4).
#[test]
fn a_dropdown_is_a_combo_box_and_an_error_a_status() {
    let harness = harness(common::builder(&choices()), choices(), Theme::Light, true);
    let mode = named_as(&harness, Role::ComboBox, "mode");
    assert_eq!(mode.accesskit_node().value(), Some("Slow".to_owned()));
    assert_eq!(mode.accesskit_node().data().is_expanded(), Some(false));
    assert_eq!(named_as(&harness, Role::Label, "speed").accesskit_node().value(), Some("Fast".to_owned()));
    assert_eq!(named_as(&harness, Role::Status, "fault").accesskit_node().value(), Some("io.timeout (5): no answer".to_owned()));
}

/// The arrows send the variant before or after the one chosen, and stop at either end; the focus stays.
#[test]
fn the_arrows_change_a_dropdown_by_a_variant() {
    let mut harness = harness(common::builder(&choices()), choices(), Theme::Light, true);
    named(&harness, "mode").focus();
    harness.run_steps(2);
    harness.key_press(Key::ArrowUp);
    harness.run_steps(2);
    harness.key_press(Key::ArrowDown);
    harness.run_steps(2);
    assert_eq!(taken(&mut harness), [operate("mode", Act::Set(json!("Mode.Off"))), operate("mode", Act::Set(json!("Mode.Fast")))]);
    assert!(named(&harness, "mode").is_focused());
    harness.state_mut().elements[0].value = Some(json!("Mode.Fast"));
    harness.key_press(Key::ArrowDown);
    harness.run_steps(2);
    assert_eq!(taken(&mut harness), []);
}

/// Space opens the list on the variant chosen, the arrows light another without sending it, Enter sends it and closes
/// the list; Escape closes it and sends nothing.
#[test]
fn the_keys_choose_in_the_list_of_a_dropdown() {
    let mut harness = harness(with_room(&choices()), choices(), Theme::Light, true);
    named(&harness, "mode").focus();
    harness.run_steps(2);
    harness.key_press(Key::Space);
    harness.run_steps(2);
    assert_eq!(named(&harness, "mode").accesskit_node().data().is_expanded(), Some(true));
    harness.key_press(Key::ArrowDown);
    harness.run_steps(2);
    harness.key_press(Key::ArrowDown);
    harness.run_steps(2);
    assert_eq!(taken(&mut harness), []);
    // While the list is open, the combo box says the variant lit, which Enter sends.
    assert_eq!(named(&harness, "mode").accesskit_node().value(), Some("Fast".to_owned()));
    harness.key_press(Key::Enter);
    harness.run_steps(2);
    assert_eq!(taken(&mut harness), [operate("mode", Act::Set(json!("Mode.Fast")))]);
    assert_eq!(named(&harness, "mode").accesskit_node().data().is_expanded(), Some(false));

    harness.key_press(Key::Enter);
    harness.run_steps(2);
    harness.key_press(Key::ArrowUp);
    harness.run_steps(2);
    harness.key_press(Key::Escape);
    harness.run_steps(2);
    assert_eq!(taken(&mut harness), []);
    assert_eq!(named(&harness, "mode").accesskit_node().data().is_expanded(), Some(false));
    assert!(named(&harness, "mode").is_focused());
}

/// A click opens the list; a click on a variant sends it. The window puts 8 around the panel and the panel 16 around its
/// elements, so `mode` is at (24, 24), 48 high, and its list starts at 24 + 48 + 2 = 74: its first row, `Off`, from
/// 74 + 3 to 101. A press anywhere else closes the list and sends nothing.
#[test]
fn a_click_chooses_in_the_list_of_a_dropdown() {
    let mut harness = harness(with_room(&choices()), choices(), Theme::Light, true);
    named(&harness, "mode").click();
    harness.run_steps(2);
    assert_eq!(named(&harness, "mode").accesskit_node().data().is_expanded(), Some(true));
    click_at(&mut harness, egui::pos2(60.0, 89.0));
    assert_eq!(taken(&mut harness), [operate("mode", Act::Set(json!("Mode.Off")))]);
    assert_eq!(named(&harness, "mode").accesskit_node().data().is_expanded(), Some(false));
    // The focus is back on the field, as on a combo box of the system: the arrows go on from there.
    assert!(named(&harness, "mode").is_focused());

    named(&harness, "mode").click();
    harness.run_steps(2);
    click_at(&mut harness, egui::pos2(400.0, 300.0));
    assert_eq!(taken(&mut harness), []);
    assert_eq!(named(&harness, "mode").accesskit_node().data().is_expanded(), Some(false));
}

/// Tab reaches a `dropdown` control, and not an indicator nor an `error`.
#[test]
fn tab_reaches_a_dropdown() {
    let mut harness = harness(common::builder(&choices()), choices(), Theme::Light, true);
    harness.key_press(Key::Tab);
    harness.run_steps(2);
    assert!(named(&harness, "mode").is_focused());
    harness.key_press(Key::Tab);
    harness.run_steps(2);
    assert!(!named(&harness, "speed").is_focused() && !named(&harness, "fault").is_focused());
}

/// Where the window has no room under it, the list opens over its field. A `dropdown` alone at (0, 100) makes a panel of
/// 148 + 32 = 180 high, in a window of 196: the field is from 8 + 16 + 100 = 124 to 172, a list of 3 rows (78 high) under
/// it would end at 252, so it goes from 124 - 2 - 78 = 44 to 122, its first row, `Off`, from 47 to 71.
#[test]
fn a_list_with_no_room_under_it_opens_above() {
    let mut alone = choices();
    alone.truncate(1);
    alone[0].place.y = 100;
    let mut harness = harness(common::builder(&alone), alone, Theme::Light, true);
    named(&harness, "mode").click();
    harness.run_steps(2);
    click_at(&mut harness, egui::pos2(60.0, 59.0));
    assert_eq!(taken(&mut harness), [operate("mode", Act::Set(json!("Mode.Off")))]);
}

/// Two arrows in one frame, before the run gives back the first variant sent, go on from it: from `Off`, `Slow` then `Fast`.
#[test]
fn two_arrows_in_one_frame_step_twice() {
    let mut harness = harness(common::builder(&choices()), choices(), Theme::Light, true);
    harness.state_mut().elements[0].value = Some(json!("Mode.Off"));
    named(&harness, "mode").focus();
    harness.run_steps(2);
    let down = |pressed| egui::Event::Key { key: Key::ArrowDown, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE };
    harness.input_mut().events.extend([down(true), down(false), down(true), down(false)]);
    harness.run_steps(2);
    assert_eq!(taken(&mut harness), [operate("mode", Act::Set(json!("Mode.Slow"))), operate("mode", Act::Set(json!("Mode.Fast")))]);
}
