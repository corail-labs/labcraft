//! A library of another folder in the window (ide.md 4; scenario 6 of acceptance-0.10.0.md, point 3): its functions are offered as those
//! of the project are, and open read only.

use super::*;

const LINK: &str = "[dependencies]\nmeas = { path = \"../bench_a/meas\" }\n";
const MAIN: &str = "labcraft 1\n\nuse core\nuse meas\n\nfn main(x: f64) -> (y: f64) {\n    a = meas.within(x)\n    y = core.add(a, 1.0)\n}\n";
const WITHIN: &str = "labcraft 1\n\nuse core\n\n/// Near enough.\nfn within(x: f64) -> (y: f64) {\n    y = core.abs(x)\n}\n";

fn bench() -> Harness<'static, State> {
    let host = fake_with(&[
        ("/p/labcraft.toml", LINK),
        ("/p/main.lcf", MAIN),
        ("/bench_a/meas/labcraft.toml", "name = \"meas\"\nprivate = [\"own\"]\n"),
        ("/bench_a/meas/within.lcf", WITHIN),
        ("/bench_a/meas/own.lcf", "labcraft 1\n\nfn own() -> () {}\n"),
    ]);
    let mut harness = harness(host);
    steps(&mut harness, 4);
    harness
}

#[test]
fn a_call_of_a_linked_library_opens_it_read_only() {
    let mut harness = bench();
    let (on_a, _) = canvas_element(&harness, "a, meas.within");
    click_at(&mut harness, on_a, Modifiers::NONE);
    harness.key_press(Key::F12);
    steps(&mut harness, 6);
    assert_eq!(harness.state().host.snapshot().view.main.function.as_deref(), Some("meas.within"));
    assert!(harness.query_by_label_contains("A function of a library of another folder: read only").is_some());
    shot(&mut harness, "linked-function");
    let (on_y, _) = canvas_element(&harness, "y, core.abs");
    click_at(&mut harness, on_y, Modifiers::NONE);
    harness.key_press(Key::Delete);
    steps(&mut harness, 3);
    let wrote = |id: &str| id == "commands.batch" || id == "node.delete";
    assert!(!harness.state().host.sent.borrow().iter().any(|(id, _)| wrote(id)), "nothing is deleted there");
}
