//! A constant edited in its box (#778; notation 2.7, "Editing in its box"), from the window to the file. What is
//! expected is written by hand from the rules of the issue and spec 14.1: a text typed without quotes is written with
//! them, a `"` typed escaped and an `\n` typed kept as the escape it is; one undo gives the file back byte for byte; the
//! right edge of the box stays while its text grows; a refusal keeps the box in edition, and Escape then writes nothing;
//! under 10 points, at 50 %, the field opens over the box, its text in the size of the window.

use super::*;

const SPLIT: &str = "labcraft 1\n\nuse core\nuse string\n\nfn main(x: string, v: f64) -> (p: [string], y: f64) {\n    \
                     p = string.split(x, \",\")\n    y = core.mul(v, 2.0)\n}\n";

fn path() -> &'static str {
    "/p/main.lcf"
}

/// [`SPLIT`] shown in `theme`, at the zoom `percent`, chosen in the menu of the zoom of the status bar.
fn on(theme: &str, percent: &str) -> Harness<'static, State> {
    let mut harness = harness_with(fake_with(&[(path(), SPLIT)]), prefs_with("appearance.theme", json!(theme)));
    harness.state().host.send("view.show_function", json!({ "function": "main" })).take().unwrap().unwrap();
    steps(&mut harness, 6);
    let zoom = harness.state().ide.viewport("main").unwrap().0;
    harness.get_by_label(&format!("{:.0} %", zoom * 100.0)).click();
    steps(&mut harness, 3);
    menu_entry(&harness, percent).click();
    steps(&mut harness, 6);
    harness
}

/// The box of the constant of the input `name` on the screen.
fn box_of(harness: &Harness<'_, State>, name: &str) -> egui::Rect {
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let to_screen = screen_of(harness, "p", "p, string.split");
    let (x, y, width, height) = drawing.ports.iter().find(|port| port.name == name && port.input).and_then(|port| port.constant).unwrap();
    let area = egui::Rect::from_min_size(egui::pos2(x as f32, y as f32) / 100.0, egui::vec2(width as f32, height as f32) / 100.0);
    egui::Rect::from_min_max(to_screen(area.min), to_screen(area.max))
}

fn double_click(harness: &mut Harness<'_, State>, at: egui::Pos2) {
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    harness.input_mut().events.extend([egui::Event::PointerMoved(at), button(true), button(false), button(true), button(false)]);
    steps(harness, 4);
}

/// The field that has the keyboard: where it is, and its text.
fn field(harness: &Harness<'_, State>) -> (egui::Rect, String) {
    use egui_kittest::kittest::NodeT as _;
    let node = harness.query_all_by_role(egui::accesskit::Role::TextInput).find(|node| node.accesskit_node().is_focused()).expect("a field open");
    (node.rect(), node.accesskit_node().value().unwrap_or_default().to_owned())
}

fn typed(harness: &mut Harness<'_, State>, text: &str) {
    harness.input_mut().events.push(egui::Event::Text(text.to_owned()));
    steps(harness, 2);
}

/// Rules 1 and 2: in the box of `","`, its text `,` without its quotes; `a"b\nc` typed, then Enter, writes `"a\"b\nc"`,
/// one step, which undo takes back byte for byte. In both themes for the pictures.
#[test]
fn a_text_is_typed_without_its_quotes_in_its_box() {
    let themes: &[&str] = if std::env::var_os("LABCRAFT_IDE_SHOT").is_some() { &["light", "dark"] } else { &["light"] };
    for theme in themes {
        let mut harness = on(theme, "100 %");
        let separator = box_of(&harness, "p.separator");
        double_click(&mut harness, separator.center());
        let (rect, text) = field(&harness);
        assert_eq!(text, ",");
        assert!(separator.expand(0.5).contains_rect(rect), "{rect:?} in {separator:?}");
        typed(&mut harness, "a\"b\\nc");
        shot(&mut harness, &format!("in-its-box-text-{theme}"));
        harness.key_press(Key::Enter);
        steps(&mut harness, 4);
        assert_eq!(text_of(&harness, path()), SPLIT.replace("\",\"", "\"a\\\"b\\nc\""));
        undo(&mut harness);
        assert_eq!(text_of(&harness, path()), SPLIT);
    }
}

/// Rule 3: the text grows to the left, its right edge where it was, which is where the box ends less its padding.
#[test]
fn the_right_edge_stays_while_the_text_grows() {
    let mut harness = on("light", "100 %");
    let separator = box_of(&harness, "p.separator");
    double_click(&mut harness, separator.center());
    typed(&mut harness, "abc");
    let (short, _) = field(&harness);
    typed(&mut harness, "defghijklmnopqrstuvwxyz");
    let (long, text) = field(&harness);
    assert_eq!(text, "abcdefghijklmnopqrstuvwxyz");
    assert!((long.max.x - short.max.x).abs() < 0.5, "{short:?} then {long:?}");
    assert!(long.max.x <= separator.max.x && long.min.x < separator.min.x, "{long:?} beside {separator:?}");
    shot(&mut harness, "in-its-box-grows");
}

/// Rule 5: a value that does not read is refused; the box stays in edition, its text kept and the message under it, and
/// Escape then writes nothing.
#[test]
fn a_refusal_keeps_the_box_then_escape_writes_nothing() {
    let mut harness = on("light", "100 %");
    let steps_before = harness.state().host.session.borrow().steps_done().count();
    let number = box_of(&harness, "y.b");
    double_click(&mut harness, number.center());
    assert_eq!(field(&harness).1, "2.0");
    typed(&mut harness, "2.0 +");
    harness.key_press(Key::Enter);
    steps(&mut harness, 6);
    assert_eq!(text_of(&harness, path()), SPLIT);
    assert_eq!(field(&harness).1, "2.0 +", "the box stays in edition, its text kept");
    assert!(harness.state_mut().ide.shown_canvas("main").is_some_and(|(canvas, _)| canvas.field_open()));
    shot(&mut harness, "in-its-box-refused");
    harness.key_press(Key::Escape);
    steps(&mut harness, 4);
    assert!(!harness.state_mut().ide.shown_canvas("main").is_some_and(|(canvas, _)| canvas.field_open()), "Escape closes it");
    assert_eq!(text_of(&harness, path()), SPLIT);
    assert_eq!(harness.state().host.session.borrow().steps_done().count(), steps_before);
}

/// Rule 6: at 50 %, the text of a box is 5 points, under 10: the field opens over the box, its text in the size of the
/// window, and still without quotes; at 100 %, it is the box itself, as high as its text, 10 points.
#[test]
fn under_ten_points_the_field_opens_over_the_box() {
    let mut harness = on("light", "100 %");
    let separator = box_of(&harness, "p.separator");
    double_click(&mut harness, separator.center());
    let (inside, _) = field(&harness);
    harness.key_press(Key::Escape);
    steps(&mut harness, 4);
    let mut harness = on("light", "50 %");
    let separator = box_of(&harness, "p.separator");
    double_click(&mut harness, separator.center());
    let (over, text) = field(&harness);
    assert_eq!(text, ",");
    assert!(inside.height() < 13.0 && over.height() > 13.0, "{inside:?}, then {over:?} over {separator:?}");
    shot(&mut harness, "in-its-box-over");
    typed(&mut harness, "x\"y");
    harness.key_press(Key::Enter);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, path()), SPLIT.replace("\",\"", "\"x\\\"y\""));
}

/// Decision of the owner, 2026-12-19: a text emptied, then Enter, writes the empty text `""`, not a removal.
#[test]
fn a_text_emptied_writes_the_empty_text() {
    let mut harness = on("light", "100 %");
    let separator = box_of(&harness, "p.separator");
    double_click(&mut harness, separator.center());
    harness.key_press(Key::Backspace);
    steps(&mut harness, 2);
    assert_eq!(field(&harness).1, "");
    harness.key_press(Key::Enter);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, path()), SPLIT.replace("\",\"", "\"\""));
}
