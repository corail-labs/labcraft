//! A field of a struct in the window (scenario 7 of `docs/acceptance-0.8.0.md`, items 1 and 3; notation 2.7, "A field of a
//! struct"). The struct is the `Step` of `examples/Step.lct`, whose three `f64[V]` fit an input of `f64[V]`. What is
//! expected is written by hand from notation 2.7 and commands.md 9.11: a wire of `step` ended on such an input opens the
//! list of its fields, the one chosen is written as the path, one `wire.connect`; a click on the pill of a field opens the
//! list again, and the one chosen replaces it.

use super::*;

const STEP: &str =
    "labcraft 1\n\ntype Step = struct {\n    name: string,\n    route: string,\n    voltage: f64[V],\n    low: f64[V],\n    high: f64[V],\n}\n";

const MAIN: &str = "labcraft 1\n\nuse core\n\nfn main(step: Step, volts: f64[V]) -> (under: bool, over: bool) {\n    under = core.lt(volts, ?)\n    over = core.gt(volts, step.low)\n}\n";

/// The session draws the file again, as the watcher of the app asks it to once a command wrote it.
fn redrawn(harness: &mut Harness<'_, State>) {
    harness.state().host.session.borrow_mut().files_changed();
    steps(harness, 10);
}

fn shows(harness: &Harness<'_, State>, text: &str) -> bool {
    harness.query_all_by_label_contains(text).next().is_some()
}

#[test]
fn a_struct_ended_where_fields_fit_opens_their_list_and_the_pill_opens_it_again() {
    let mut harness = harness(fake_with(&[("/p/main.lcf", MAIN), ("/p/Step.lct", STEP)]));
    steps(&mut harness, 4);
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let to_screen = screen_of(&harness, "under", "under, core.lt");
    let unit = |port: &labcraft_diagram::Port| egui::pos2(port.x as f32, port.y as f32) / 100.0;
    let step = drawing.ports.iter().find(|port| port.name == "step" && !port.input).unwrap();
    let under = drawing.ports.iter().find(|port| port.name == "under.b" && port.input).unwrap();
    // A wire by clicks from `step`, over the input of `under`: it takes it, and says the fields.
    click_at(&mut harness, to_screen(unit(step)), Modifiers::NONE);
    harness.input_mut().events.push(egui::Event::PointerMoved(to_screen(unit(under))));
    steps(&mut harness, 2);
    shot(&mut harness, "fields-over-the-input");
    click_at(&mut harness, to_screen(unit(under)), Modifiers::NONE);
    steps(&mut harness, 2);
    assert!(shows(&harness, ".voltage") && shows(&harness, ".high"), "the list of the fields is open");
    assert!(!shows(&harness, ".name"), "a text does not fit, and shows only with \"Show all\"");
    shot(&mut harness, "fields-list-after-the-drop");
    harness.key_press(Key::Enter);
    steps(&mut harness, 4);
    redrawn(&mut harness);
    let text = text_of(&harness, "/p/main.lcf");
    assert!(text.contains("    under = core.lt(volts, step.voltage)\n"), "{text}");
    shot(&mut harness, "fields-stub-by-type");
    // A click on the pill `.low` of `over`: the list again, `.low` chosen; Down and Enter take `.high`.
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let to_screen = screen_of(&harness, "over", "over, core.gt");
    let over = drawing.ports.iter().find(|port| port.name == "over.b" && port.input).unwrap();
    let (x, y, width, height) = over.pill.expect("the pill of `.low`");
    click_at(&mut harness, to_screen(egui::pos2((x + width / 2) as f32, (y + height / 2) as f32) / 100.0), Modifiers::NONE);
    steps(&mut harness, 2);
    assert!(shows(&harness, "• .low"), "the list is open on the field of the pill");
    shot(&mut harness, "fields-list-from-the-pill");
    harness.key_press(Key::ArrowDown);
    steps(&mut harness, 1);
    harness.key_press(Key::Enter);
    steps(&mut harness, 4);
    redrawn(&mut harness);
    let text = text_of(&harness, "/p/main.lcf");
    assert!(text.contains("    over = core.gt(volts, step.high)\n"), "{text}");
}
