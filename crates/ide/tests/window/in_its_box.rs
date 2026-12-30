//! A constant edited in its box (#778; notation 2.7, "Editing in its box"), from the window to the file. What is
//! expected is written by hand from the rules of the issue and spec 14.1: a text typed without quotes is written with
//! them, a `"` typed escaped and an `\n` typed kept as the escape it is; one undo gives the file back byte for byte; the
//! right edge of the box stays while its text grows; a refusal keeps the box in edition, and Escape then writes nothing;
//! under 10 points, at 50 %, the field opens over the box, its text in the size of the window.

use super::*;

pub(super) const SPLIT: &str = "labcraft 1\n\nuse core\nuse string\n\nfn main(x: string, v: f64) -> (p: [string], y: f64) {\n    \
                     p = string.split(x, \",\")\n    y = core.mul(v, 2.0)\n}\n";

pub(super) fn path() -> &'static str {
    "/p/main.lcf"
}

/// [`SPLIT`] shown in `theme`, at the zoom `percent`, chosen in the menu of the zoom of the status bar.
pub(super) fn on(theme: &str, percent: &str) -> Harness<'static, State> {
    shown(SPLIT, theme, percent)
}

pub(super) fn shown(text: &str, theme: &str, percent: &str) -> Harness<'static, State> {
    let mut harness = harness_with(fake_with(&[(path(), text)]), prefs_with("appearance.theme", json!(theme)));
    harness.state().host.send("view.show_function", json!({ "function": "main" })).take().unwrap().unwrap();
    steps(&mut harness, 6);
    let zoom = harness.state().ide.viewport("main").unwrap().0;
    harness.get_by_label(&format!("{:.0} %", zoom * 100.0)).click();
    steps(&mut harness, 3);
    menu_entry(&harness, percent).click();
    steps(&mut harness, 6);
    harness
}

/// A `string.format` whose template is `{v} in volts` (#793).
pub(super) const FORMAT: &str = "labcraft 1\n\nuse string\n\nfn main(x: f64) -> (t: string) {\n    t = string.format(\"{v} in volts\", v: x)\n}\n";

/// The box of the constant of the input `name` of [`SPLIT`] on the screen.
pub(super) fn box_of(harness: &Harness<'_, State>, name: &str) -> egui::Rect {
    box_in(harness, "p", "p, string.split", name)
}

/// The box of the constant of the input `name` on the screen, its node `node` labelled `label`.
pub(super) fn box_in(harness: &Harness<'_, State>, node: &str, label: &str, name: &str) -> egui::Rect {
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let to_screen = screen_of(harness, node, label);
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

fn pasted(harness: &mut Harness<'_, State>, text: &str) {
    harness.input_mut().events.push(egui::Event::Paste(text.to_owned()));
    steps(harness, 2);
}

/// #1353: a path of Windows pasted is that path, in the box and in the field over it (50 %): the quotes around it go, each
/// `\` is written `\\`; one undo in the field gives back its text. `\n` pasted alone stays the escape it is.
#[test]
fn a_path_of_windows_pasted_in_a_text_is_that_path() {
    for percent in ["100 %", "50 %"] {
        for (text, shown, written) in [
            (r#""C:\new\test.txt""#, r"C:\\new\\test.txt", r#""C:\\new\\test.txt""#),
            (r"\\server\share\a.txt", r"\\\\server\\share\\a.txt", r#""\\\\server\\share\\a.txt""#),
            (r"\n", r"\n", r#""\n""#),
        ] {
            let mut harness = on("light", percent);
            let separator = box_of(&harness, "p.separator");
            double_click(&mut harness, separator.center());
            pasted(&mut harness, text);
            assert_eq!(field(&harness).1, shown, "{percent}");
            harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
            steps(&mut harness, 2);
            assert_eq!(field(&harness).1, ",", "{percent}: one undo in the field");
            harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
            steps(&mut harness, 2);
            pasted(&mut harness, text);
            harness.key_press(Key::Enter);
            steps(&mut harness, 4);
            assert_eq!(text_of(&harness, path()), SPLIT.replace("\",\"", written), "{percent}");
        }
    }
}

/// #1353: what was typed just before the paste stays when one undo takes the paste back.
#[test]
fn one_undo_takes_back_the_path_pasted_and_not_what_was_typed_before_it() {
    let mut harness = on("light", "100 %");
    let separator = box_of(&harness, "p.separator");
    double_click(&mut harness, separator.center());
    typed(&mut harness, "log ");
    pasted(&mut harness, r"C:\new");
    assert_eq!(field(&harness).1, r"log C:\\new");
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    steps(&mut harness, 2);
    assert_eq!(field(&harness).1, "log ");
}

/// #1353, in the template of a `string.format`; and a number, which is no text, keeps what is pasted.
#[test]
fn a_path_pasted_in_a_template_is_that_path_and_a_number_keeps_the_paste() {
    let mut harness = shown(FORMAT, "light", "100 %");
    let template = box_in(&harness, "t", "t, string.format", "t.template");
    double_click(&mut harness, template.center());
    pasted(&mut harness, r"C:\new\");
    typed(&mut harness, "{v}.txt");
    harness.key_press(Key::Enter);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, path()), FORMAT.replace("{v} in volts", r"C:\\new\\{v}.txt"));
    let mut harness = on("light", "100 %");
    let number = box_of(&harness, "y.b");
    double_click(&mut harness, number.center());
    pasted(&mut harness, r"C:\new");
    assert_eq!(field(&harness).1, r"C:\new");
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

/// Decision of the owner, 2026-12-19 (#741): Enter in the box of a text that holds nothing yet, nothing typed, writes the
/// empty text `""`, one step; a click elsewhere and Escape write nothing. A number with nothing typed stays missing, and
/// the dot of a default, which has its value, stays a dot.
#[test]
fn enter_on_a_text_that_holds_nothing_writes_the_empty_text() {
    let missing = SPLIT.replace("string.split(x, \",\")", "string.split(x)");
    let opened = |text: &str, node: &str, label: &str, input: &str| {
        let mut harness = shown(text, "light", "100 %");
        let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
        let port = drawing.ports.iter().find(|port| port.name == input && port.input).unwrap();
        let at = screen_of(&harness, node, label)(egui::pos2(port.x as f32, port.y as f32) / 100.0);
        double_click(&mut harness, at);
        assert_eq!(field(&harness).1, "", "{input}");
        harness
    };
    let separator = || opened(&missing, "p", "p, string.split", "p.separator");
    let mut harness = separator();
    harness.key_press(Key::Enter);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, path()), SPLIT.replace("\",\"", "\"\""));
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, path()), missing);
    let mut harness = separator();
    let beside = screen_of(&harness, "p", "p, string.split")(egui::Pos2::ZERO) + egui::vec2(4.0, 4.0);
    click_with(&mut harness, beside, egui::PointerButton::Primary, Modifiers::NONE);
    steps(&mut harness, 4);
    assert!(harness.query_all_by_role(egui::accesskit::Role::TextInput).all(|node| !node.is_focused()), "the field is closed");
    assert_eq!(text_of(&harness, path()), missing);
    let mut harness = separator();
    harness.key_press(Key::Escape);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, path()), missing);
    let number = SPLIT.replace("core.mul(v, 2.0)", "core.mul(v)");
    let mut harness = opened(&number, "y", "y, core.mul", "y.b");
    harness.key_press(Key::Enter);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, path()), number);
    let default = "labcraft 1\n\nuse errors\n\nfn main() -> (b: error) {\n    b = errors.make(io.timeout)\n}\n";
    let mut harness = opened(default, "b", "b, errors.make", "b.message");
    harness.key_press(Key::Enter);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, path()), default);
}

/// An enlarged array of two texts.
const ARRAY: &str = "labcraft 1\n\nuse string\n\nfn main() -> (t: string) {\n    k = [\"a\", \"b\"]\n    t = string.join(k)\n}\n\nlayout {\n    node k at (40, 40) size (80, 64)\n}\n";

/// [`ARRAY`] shown, the field of a new element open by a click on the `+` under it.
fn new_element() -> Harness<'static, State> {
    let mut harness = shown(ARRAY, "light", "100 %");
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let (x, y, _, height) = drawing.placed.iter().find(|node| node.name == "k").and_then(|node| node.constant).unwrap();
    let under = egui::pos2(x as f32, (y + height) as f32) / 100.0 + egui::vec2(5.0, 7.0);
    let plus = screen_of(&harness, "t", "t, string.join")(under);
    harness.hover_at(plus);
    steps(&mut harness, 2);
    click_at(&mut harness, plus, Modifiers::NONE);
    steps(&mut harness, 2);
    harness
}

/// The same rule where else a text holds nothing: a hole, and the new element of an enlarged array (notation 2.7, "Size").
/// A wired input holds its wire: "Constant…" then Enter with nothing typed leaves it.
#[test]
fn the_empty_text_goes_in_a_hole_and_an_array_and_never_over_a_wire() {
    let port_at = |harness: &Harness<'_, State>| {
        let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
        let port = drawing.ports.iter().find(|port| port.name == "p.separator" && port.input).unwrap();
        screen_of(harness, "p", "p, string.split")(egui::pos2(port.x as f32, port.y as f32) / 100.0)
    };
    let hole = SPLIT.replace("\",\"", "?");
    let mut harness = shown(&hole, "light", "100 %");
    let at = port_at(&harness);
    double_click(&mut harness, at - egui::vec2(16.0, 0.0));
    assert_eq!(field(&harness).1, "");
    harness.key_press(Key::Enter);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, path()), SPLIT.replace("\",\"", "\"\""));
    let wired = SPLIT.replace("\",\"", "x");
    let mut harness = shown(&wired, "light", "100 %");
    let at = port_at(&harness);
    click_with(&mut harness, at, egui::PointerButton::Secondary, Modifiers::NONE);
    menu_entry(&harness, "Constant…").click();
    steps(&mut harness, 4);
    assert_eq!(field(&harness).1, "");
    harness.key_press(Key::Enter);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, path()), wired);
    let mut harness = new_element();
    assert_eq!(field(&harness).1, "");
    harness.key_press(Key::Enter);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, path()), ARRAY.replace("[\"a\", \"b\"]", "[\"a\", \"b\", \"\"]"));
}

/// #1353, in the new element of an enlarged array and in a box of several lines, where the `\n` of a path makes no line.
#[test]
fn a_path_pasted_in_an_array_and_in_several_lines_is_that_path() {
    let mut harness = new_element();
    pasted(&mut harness, r#""C:\new\test.txt""#);
    harness.key_press(Key::Enter);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, path()), ARRAY.replace("\"b\"]", r#""b", "C:\\new\\test.txt"]"#));
    let mut harness = greeting_open();
    pasted(&mut harness, r"C:\new\test.txt");
    assert_eq!(field_of_lines(&harness).1, r"C:\\new\\test.txt");
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Enter);
    steps(&mut harness, 4);
    let line = LINES.lines().find(|line| line.contains("greeting = ")).unwrap();
    assert_eq!(text_of(&harness, path()), LINES.replace(line, r#"    greeting = "C:\\new\\test.txt""#));
}

/// #793: the template of a `string.format` is edited in its box, as a text is: a double-click on the far left of the box
/// of `{v} in volts`, away from its terminal, opens it without its quotes, in its box; `say "{v}"` typed grows the box to
/// the left, its right edge where it was, and Enter writes it with its `"` escaped, one step (`node.set_template` keeps
/// the wire of `v`, a field that stays), which one undo takes back byte for byte. In both themes for the pictures.
#[test]
fn a_template_is_typed_in_its_box() {
    let themes: &[&str] = if std::env::var_os("LABCRAFT_IDE_SHOT").is_some() { &["light", "dark"] } else { &["light"] };
    for theme in themes {
        let mut harness = shown(FORMAT, theme, "100 %");
        let template = box_in(&harness, "t", "t, string.format", "t.template");
        double_click(&mut harness, template.left_center() + egui::vec2(4.0, 0.0));
        let (rect, text) = field(&harness);
        assert_eq!(text, "{v} in volts");
        assert!(template.expand(0.5).contains_rect(rect), "{rect:?} in {template:?}");
        typed(&mut harness, "say \"{v}\" in volts");
        let (long, text) = field(&harness);
        assert_eq!(text, "say \"{v}\" in volts");
        assert!(long.max.x <= template.max.x && long.min.x < template.min.x, "{long:?} beside {template:?}");
        shot(&mut harness, &format!("in-its-box-template-{theme}"));
        harness.key_press(Key::Enter);
        steps(&mut harness, 4);
        assert_eq!(text_of(&harness, path()), FORMAT.replace("\"{v} in volts\"", "\"say \\\"{v}\\\" in volts\""));
        undo(&mut harness);
        assert_eq!(text_of(&harness, path()), FORMAT);
    }
}

/// #793, by the rules of 2.7: a template that `node.set_template` refuses, `{v` whose field is not closed (spec 5.4),
/// leaves the box in edition, its text kept, and Escape then writes nothing; a template that is a hole takes the empty
/// text `""` on Enter with nothing typed, as a text that holds nothing does.
#[test]
fn a_template_refused_stays_in_its_box_and_a_hole_takes_the_empty_text() {
    let template_of = |harness: &Harness<'_, State>| box_in(harness, "t", "t, string.format", "t.template").center();
    let mut harness = shown(FORMAT, "light", "100 %");
    let at = template_of(&harness);
    double_click(&mut harness, at);
    typed(&mut harness, "{v");
    harness.key_press(Key::Enter);
    steps(&mut harness, 6);
    assert_eq!(text_of(&harness, path()), FORMAT);
    assert_eq!(field(&harness).1, "{v", "the box stays in edition, its text kept");
    harness.key_press(Key::Escape);
    steps(&mut harness, 4);
    assert!(!harness.state_mut().ide.shown_canvas("main").is_some_and(|(canvas, _)| canvas.field_open()), "Escape closes it");
    assert_eq!(text_of(&harness, path()), FORMAT);
    let hole = "labcraft 1\n\nuse string\n\nfn main() -> (t: string) {\n    t = string.format(?)\n}\n";
    let mut harness = shown(hole, "light", "100 %");
    let at = template_of(&harness);
    double_click(&mut harness, at);
    assert_eq!(field(&harness).1, "");
    harness.key_press(Key::Enter);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, path()), hole.replace('?', "\"\""));
}

/// An enlarged text of twelve lines, its longest the second, in a box as high as they are and wide enough that none goes
/// on under itself.
pub(super) const LINES: &str = "labcraft 1\n\nuse string\n\nfn main() -> (p: [string]) {\n    \
                     greeting = \"ab\\nthe longest line\\ncd\\nd\\ne\\nf\\ng\\nh\\ni\\nj\\nk\\nl\"\n    \
                     p = string.split(greeting, \",\")\n}\n\nlayout {\n    node greeting at (40, 40) size (240, 192)\n}\n";

/// [`LINES`] shown, the field of its enlarged text open by a double-click on the middle of its box.
fn greeting_open() -> Harness<'static, State> {
    let mut harness = shown(LINES, "light", "100 %");
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let (x, y, width, height) = drawing.placed.iter().find(|node| node.name == "greeting").and_then(|node| node.constant).unwrap();
    let to_screen = screen_of(&harness, "p", "p, string.split");
    double_click(&mut harness, to_screen(egui::pos2((x + width / 2) as f32, (y + height / 2) as f32) / 100.0));
    harness
}

/// The field of several lines that has the keyboard: where it is, and its text.
fn field_of_lines(harness: &Harness<'_, State>) -> (egui::Rect, String) {
    use egui_kittest::kittest::NodeT as _;
    let mut fields = harness.query_all_by_role(egui::accesskit::Role::MultilineTextInput);
    let node = fields.find(|node| node.accesskit_node().is_focused()).expect("a field of several lines open");
    (node.rect(), node.accesskit_node().value().unwrap_or_default().to_owned())
}

/// The rows of the field of several lines that has the keyboard, top to bottom: their text and where they are.
fn rows(harness: &Harness<'_, State>) -> Vec<(String, egui::Rect)> {
    use egui_kittest::kittest::NodeT as _;
    let mut rows: Vec<(String, egui::Rect)> = harness
        .query_all_by_role(egui::accesskit::Role::TextRun)
        .filter(|run| {
            run.accesskit_node().parent().is_some_and(|field| field.role() == egui::accesskit::Role::MultilineTextInput && field.is_focused())
        })
        .map(|run| (run.accesskit_node().value().unwrap_or_default().to_owned(), run.rect()))
        .collect();
    rows.sort_by(|a, b| a.1.min.y.total_cmp(&b.1.min.y));
    rows
}

/// #794, notation 2.7, "Size": an enlarged text edited in its box never wraps by itself, and its lines stand where the box
/// draws them. `!` typed at the end of its longest line stays on it, on the frame of the key too; each line of the field
/// is centred where the box draws it, worked out by hand from 2.7: the first 8 under the top of the box, half the height
/// of a node, each next one 16 lower, at the zoom of the canvas, 100 %, 200 % and 110 %, where a line is 17.6 pixels and
/// the twelfth 193.6 under the first. Ctrl+Enter writes the text, one step, which one undo takes back byte for byte. In the
/// dark theme too for the pictures.
#[test]
fn the_lines_of_an_enlarged_text_stay_put_while_it_is_typed() {
    let mut runs = vec![("light", "100 %", 1.0), ("light", "200 %", 2.0), ("light", "110 %", 1.1)];
    if std::env::var_os("LABCRAFT_IDE_SHOT").is_some() {
        runs.push(("dark", "100 %", 1.0));
    }
    let lines = ["ab", "the longest line", "cd", "d", "e", "f", "g", "h", "i", "j", "k", "l"];
    let typed = lines.map(|line| if line == "the longest line" { "the longest line!" } else { line });
    for (theme, percent, scale) in runs {
        let mut harness = shown(LINES, theme, if percent == "110 %" { "100 %" } else { percent });
        if percent == "110 %" {
            harness.state_mut().ide.shown_canvas("main").unwrap().0.zoom_to(1.1);
            steps(&mut harness, 6);
        }
        let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
        let (x, y, width, height) = drawing.placed.iter().find(|node| node.name == "greeting").and_then(|node| node.constant).unwrap();
        let to_screen = screen_of(&harness, "p", "p, string.split");
        let area = egui::Rect::from_min_size(egui::pos2(x as f32, y as f32) / 100.0, egui::vec2(width as f32, height as f32) / 100.0);
        let drawn = egui::Rect::from_min_max(to_screen(area.min), to_screen(area.max));
        assert!((drawn.width() - 240.0 * scale).abs() < 0.5, "{drawn:?} at {percent}");
        double_click(&mut harness, drawn.center());
        assert_eq!(field_of_lines(&harness).1, lines.join("\n"));
        for key in [Key::ArrowLeft, Key::ArrowDown, Key::End] {
            harness.key_press(key);
            steps(&mut harness, 1);
        }
        harness.input_mut().events.push(egui::Event::Text("!".to_owned()));
        harness.step();
        let texts =
            |harness: &Harness<'_, State>| rows(harness).into_iter().map(|(text, _)| text.trim_end_matches('\n').to_owned()).collect::<Vec<_>>();
        assert_eq!(texts(&harness), typed, "on the frame of the key, at {percent}");
        steps(&mut harness, 2);
        assert_eq!(texts(&harness), typed, "at {percent}");
        for (index, (text, rect)) in rows(&harness).into_iter().enumerate() {
            let middle = drawn.min.y + (8.0 + 16.0 * index as f32) * scale;
            assert!((rect.center().y - middle).abs() <= 1.0, "{text:?}: {rect:?} centred {middle} at {percent}");
        }
        if percent == "100 %" {
            shot(&mut harness, &format!("in-its-box-lines-{theme}"));
        }
        harness.key_press_modifiers(Modifiers::COMMAND, Key::Enter);
        steps(&mut harness, 4);
        assert_eq!(text_of(&harness, path()), LINES.replace("line\\ncd", "line!\\ncd"), "at {percent}");
        undo(&mut harness);
        assert_eq!(text_of(&harness, path()), LINES, "at {percent}");
    }
}

/// Ctrl+S writes a text of several lines as Ctrl+Enter does (ide.md 2, #888), and makes no line of it.
#[test]
fn ctrl_s_writes_a_text_of_several_lines() {
    let mut harness = greeting_open();
    for key in [Key::ArrowLeft, Key::ArrowDown, Key::End] {
        harness.key_press(key);
        steps(&mut harness, 1);
    }
    ctrl_s_after(&mut harness, [egui::Event::Text("!".to_owned())]);
    steps(&mut harness, 3);
    assert_eq!(text_of(&harness, path()), LINES.replace("line\\ncd", "line!\\ncd"));
    assert!(already_written(&harness), "the status bar answers");
    undo(&mut harness);
    assert_eq!(text_of(&harness, path()), LINES, "one step");
}

/// Two inputs of the function with a default, a text and a number, and one without (#792).
const DEFAULTS: &str = "labcraft 1\n\nfn main(v: f64, n: f64 = 2.5, x: string = \"abc\") -> (y: string) {\n    y = x\n}\n";
/// [`DEFAULTS`], `x` required.
const TEXT_REQUIRED: &str = "labcraft 1\n\nfn main(v: f64, n: f64 = 2.5, x: string) -> (y: string) {\n    y = x\n}\n";
/// [`DEFAULTS`], `n` required.
const NUMBER_REQUIRED: &str = "labcraft 1\n\nfn main(v: f64, n: f64, x: string = \"abc\") -> (y: string) {\n    y = x\n}\n";

/// A right-click on the terminal of the frame of the input `name`: its menu.
fn menu_of_input(harness: &mut Harness<'_, State>, name: &str) {
    use egui_kittest::kittest::NodeT as _;
    let label = format!("input {name}");
    let at = harness
        .query_all_by_label_contains(&label)
        .find(|node| {
            let node = node.accesskit_node();
            node.role() == egui::accesskit::Role::ListBoxOption && node.label().is_some_and(|found| found.starts_with(&format!("{label},")))
        })
        .map(|node| node.rect().center())
        .unwrap_or_else(|| panic!("no terminal `{label}` on the canvas"));
    click_with(harness, at, egui::PointerButton::Secondary, Modifiers::NONE);
    steps(harness, 2);
}

/// #792 (notation 2.4, 2.6): "Make required", in the menu of an input of the function that has a default, beside
/// "Default…", makes it required, a text as a number: `signature.set_default` with no default, one step, which undo
/// takes back byte for byte. On an input without a default, the entry is greyed. The files expected are written by hand from
/// spec 14: a required input is `name: type`.
#[test]
fn make_required_takes_the_default_of_an_input_of_the_function() {
    use egui_kittest::kittest::NodeT as _;
    for (theme, input, required) in [("light", "x", TEXT_REQUIRED), ("dark", "x", TEXT_REQUIRED), ("light", "n", NUMBER_REQUIRED)] {
        let mut harness = shown(DEFAULTS, theme, "100 %");
        menu_of_input(&mut harness, "v");
        assert!(find_entry(&harness, "Default…").is_some(), "the menu of `v` is open");
        assert!(menu_entry(&harness, "Make required").accesskit_node().is_disabled(), "`v` has no default");
        harness.key_press(Key::Escape);
        steps(&mut harness, 2);
        menu_of_input(&mut harness, input);
        if input == "x" {
            shot(&mut harness, &format!("make-required-{theme}"));
        }
        menu_entry(&harness, "Make required").click();
        steps(&mut harness, 4);
        assert_eq!(text_of(&harness, path()), required, "`{input}` in {theme}");
        undo(&mut harness);
        assert_eq!(text_of(&harness, path()), DEFAULTS, "`{input}` in {theme}");
    }
}
