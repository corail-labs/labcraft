//! A preview that the user edits keeps its tab (#1094). What is expected is written by hand from ide.md 3: a preview is "replaced
//! by the next preview, kept when the user edits it".

use super::descriptions::fill;
use super::project_lines::click_line;
use super::types::{click, settle, type_in};
use super::*;

const STEP: &str = "labcraft 1\n\ntype Step = struct { voltage: f64[V], low: f64[V] }\n";

fn opened() -> Harness<'static, State> {
    let mut harness = harness(fake_with(&[("/p/Step.lct", STEP)]));
    steps(&mut harness, 4);
    harness
}

/// The tabs, by name, and the one in preview.
fn tabs(harness: &Harness<'_, State>) -> (Vec<String>, Option<String>) {
    let view = harness.state().host.snapshot().view;
    let name = |tab: &Opened| tab.name().to_owned();
    (view.opened.iter().map(name).collect(), view.preview.as_ref().map(name))
}

fn names(opened: &[&str], preview: Option<&str>) -> (Vec<String>, Option<String>) {
    (opened.iter().map(|name| (*name).to_owned()).collect(), preview.map(str::to_owned))
}

/// `note` typed at the end of the text shown, the pause of the keys not over.
fn type_at_the_end(harness: &mut Harness<'_, State>, file: &str, note: &str) {
    let field = format!("Text of {file}");
    harness.get_by_label(&field).click();
    steps(harness, 1);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::End);
    steps(harness, 1);
    harness.get_by_label(&field).type_text(note);
}

#[test]
fn a_function_in_preview_whose_node_is_moved_keeps_its_tab() {
    let mut harness = opened();
    click_line(&mut harness, "helper");
    assert_eq!(tabs(&harness), names(&["main", "helper"], Some("helper")));
    let (on_y, _) = canvas_element(&harness, "y, core.add");
    drag_from(&mut harness, on_y, on_y + egui::vec2(60.0, 40.0));
    assert!(text_of(&harness, "/p/helper.lcf").contains("layout {"), "the node is moved");
    assert_eq!(tabs(&harness), names(&["main", "helper"], None));
    click_line(&mut harness, "broken  (1 error)");
    assert_eq!(tabs(&harness), names(&["main", "helper", "broken"], Some("broken")));
    shot(&mut harness, "edited-preview");
}

#[test]
fn a_type_in_preview_whose_form_is_edited_keeps_its_tab() {
    let mut harness = opened();
    click_line(&mut harness, "type Step");
    assert_eq!(tabs(&harness), names(&["main", "Step.lct"], Some("Step.lct")));
    click(&mut harness, "Name of low");
    type_in(&mut harness, "least");
    settle(&mut harness);
    assert_eq!(text_of(&harness, "/p/Step.lct"), STEP.replace("low", "least"));
    click_line(&mut harness, "helper");
    assert_eq!(tabs(&harness), names(&["main", "Step.lct", "helper"], Some("helper")));
}

/// A text typed keeps the tab once written: after the pause of the keys, or when a click on another line of `Project` takes the
/// focus from the text before the pause is over.
#[test]
fn a_preview_whose_text_is_typed_keeps_its_tab() {
    for paused in [true, false] {
        let mut harness = opened();
        click_line(&mut harness, "helper");
        click(&mut harness, "Text");
        type_at_the_end(&mut harness, "helper.lcf", "\n// a note\n");
        steps(&mut harness, if paused { 5 } else { 1 });
        if !paused {
            assert_eq!(text_of(&harness, "/p/helper.lcf"), HELPER, "not written yet");
            assert_eq!(tabs(&harness), names(&["main", "helper"], Some("helper")), "typed, not written");
        }
        click_line(&mut harness, "broken  (1 error)");
        assert_eq!(text_of(&harness, "/p/helper.lcf"), format!("{HELPER}\n// a note\n"), "paused: {paused}");
        assert_eq!(tabs(&harness), names(&["main", "helper", "broken"], Some("broken")), "paused: {paused}");
    }
}

/// The click on another line of `Project` that ends the field "Documentation" of the `Inspector` writes it, and keeps the tab.
#[test]
fn a_preview_whose_documentation_is_left_for_another_line_keeps_its_tab() {
    let mut harness = opened();
    click_line(&mut harness, "helper");
    fill(&mut harness, &["Adds 1."]);
    assert_eq!(text_of(&harness, "/p/helper.lcf"), HELPER, "not written yet");
    click_line(&mut harness, "broken  (1 error)");
    assert_eq!(text_of(&harness, "/p/helper.lcf"), HELPER.replace("Adds one.", "Adds 1."));
    assert_eq!(tabs(&harness), names(&["main", "helper", "broken"], Some("broken")));
}
