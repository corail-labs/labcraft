//! The context menus outside the canvas (ide.md 1, 3, 4 and 7; scenario 4, point 7, of the acceptance of 0.9.0): the
//! view `Text`, the view `Panel`, the view `Type`, `Problems`, `Console`, then `Values of the last run` and the icon of the
//! operator window. What is expected is written by hand from the documents.

use egui::accesskit::Role;
use egui_kittest::kittest::NodeT as _;

use super::messages::{settings_unread, shown_in_bar, undo, written};
use super::types::{settle, show};
use super::*;

const THEMES: [&str; 2] = ["light", "dark"];

fn themed(theme: &str) -> Prefs {
    prefs_with("appearance.theme", json!(theme))
}

/// The entry of the menu open named `label`, its key after it.
fn entry<'a>(harness: &'a Harness<'_, State>, label: &'a str) -> egui_kittest::Node<'a> {
    with_role(harness, label, Role::Button).unwrap_or_else(|| panic!("no entry {label}"))
}

/// The entries of the menu open, from the top, and whether each can be chosen: the buttons as wide as the entry `of`.
fn entries(harness: &Harness<'_, State>, of: &str) -> Vec<(String, bool)> {
    let width = entry(harness, of).rect().x_range();
    let same = |rect: egui::Rect| (rect.left() - width.min).abs() < 1.0 && (rect.right() - width.max).abs() < 1.0;
    let mut found: Vec<(f32, String, bool)> = harness
        .query_all_by_role(Role::Button)
        .filter(|node| same(node.rect()))
        .filter_map(|node| Some((node.rect().top(), node.accesskit_node().label()?, !node.accesskit_node().is_disabled())))
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|(_, label, can)| (label, can)).collect()
}

fn listed(expected: &[(&str, bool)]) -> Vec<(String, bool)> {
    expected.iter().map(|(label, can)| ((*label).to_owned(), *can)).collect()
}

/// Clicks the entry `label` of the menu open, frame by frame: what was put on the clipboard meanwhile, and whether the
/// platform was asked for its text, which gets `clipboard`.
fn choose(harness: &mut Harness<'_, State>, label: &str, clipboard: &str) -> (Option<String>, bool) {
    let at = entry(harness, label).rect().center();
    let done = click_watching(harness, at, clipboard);
    steps(harness, 4);
    done
}

/// Whether the entry `label`, greyed, shows `why` under the pointer: one more text of it than with the pointer on the
/// entry `quiet`, which says nothing.
fn says_why(harness: &mut Harness<'_, State>, quiet: &str, label: &str, why: &str) -> bool {
    let count = |harness: &mut Harness<'_, State>, on: &str| {
        let at = entry(harness, on).rect().center();
        harness.hover_at(at);
        steps(harness, 60);
        harness.query_all_by_label(why).count()
    };
    let before = count(harness, quiet);
    count(harness, label) > before
}

fn no_menu(harness: &Harness<'_, State>, entries: &[&str]) {
    for label in entries {
        assert!(harness.query_by_label(label).is_none(), "a menu with `{label}`");
    }
}

// The view `Text`.

const CUT: &str = "Cut Ctrl+X";
const COPY: &str = "Copy Ctrl+C";
const PASTE: &str = "Paste Ctrl+V";
const SELECT_ALL: &str = "Select all Ctrl+A";
const DEFINITION: &str = "Go to definition F12";
const FORMAT: &str = "Format file Alt+Shift+F";

/// The view `Text` of `function`, whose field is `label`, focused at the end of its text.
fn text_view(host: Fake, prefs: Prefs, function: &str, label: &str) -> Harness<'static, State> {
    let mut harness = harness_with(host, prefs);
    let shown = harness.state().host.send("view.show_function", json!({ "function": function }));
    shown.take().unwrap().unwrap();
    let text = harness.state().host.send("view.set_view", json!({ "function": function, "view": "text" }));
    text.take().unwrap().unwrap();
    steps(&mut harness, 6);
    harness.get_by_label(label).click();
    steps(&mut harness, 1);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::End);
    steps(&mut harness, 1);
    harness
}

/// The point of the view `Text` of `file` at `column` characters of line `line` (from 0): `column` 8.25 is a quarter into the
/// ninth character. The gutter is five characters wide (three digits and two spaces), in the monospace face of 13 points.
fn glyph_at(harness: &Harness<'_, State>, file: &str, line: usize, column: f32) -> egui::Pos2 {
    let field = harness.get_by_label(&format!("Text of {file}")).rect();
    let font = egui::FontId::monospace(13.0);
    let glyph = harness.ctx.fonts_mut(|fonts| fonts.glyph_width(&font, '0'));
    let row = harness.ctx.fonts_mut(|fonts| fonts.row_height(&font));
    egui::pos2(field.min.x + glyph * (5.0 + column), field.min.y + row * (line as f32 + 0.5))
}

/// `count` characters selected from `column` of line `line`, both from 0, by the keys.
fn select(harness: &mut Harness<'_, State>, line: usize, column: usize, count: usize) {
    cursor_to(harness, line, column);
    for _ in 0..count {
        harness.key_press_modifiers(Modifiers::SHIFT, Key::ArrowRight);
    }
    steps(harness, 1);
}

fn in_the_bar(harness: &Harness<'_, State>, place: &str) -> bool {
    shown_in_bar(harness, place).is_some()
}

/// What Ctrl+C puts on the clipboard now.
fn copy_by_key(harness: &mut Harness<'_, State>) -> Option<String> {
    harness.input_mut().events.push(egui::Event::Copy);
    copied(harness)
}

/// ide.md 7: `Cut`, `Copy`, `Paste` and `Select all`, then `Go to definition`, then `Format file`, each with its key; with
/// nothing selected, `Cut` and `Copy` are greyed. A right click puts the cursor where it is: column 4 of line 3 is
/// "Line 3, column 5" in the status bar.
#[test]
fn the_menu_of_the_text_has_its_entries_in_order() {
    for theme in THEMES {
        let mut harness = text_view(fake(), themed(theme), "main", "Text of main.lcf");
        // `use core` is the third line.
        let at = glyph_at(&harness, "main.lcf", 2, 4.25);
        right_click(&mut harness, at);
        let expected = [(CUT, false), (COPY, false), (PASTE, true), (SELECT_ALL, true), (DEFINITION, true), (FORMAT, true)];
        assert_eq!(entries(&harness, FORMAT), listed(&expected), "{theme}");
        assert!(in_the_bar(&harness, "Line 3, column 5"), "the cursor is where the click was");
        shot(&mut harness, &format!("view-menu-text-{theme}"));
    }
}

/// ide.md 7: a right click on the selection keeps it, one elsewhere drops it and puts the cursor there. `core.mul` is at
/// columns 8 to 15 of line 6 (`    a = core.mul(x, 2.0)`); `y` at column 4 of line 7.
#[test]
fn a_right_click_keeps_the_selection_it_is_on_and_drops_the_others() {
    let mut harness = text_view(fake(), Prefs::default(), "main", "Text of main.lcf");
    select(&mut harness, 5, 8, 8);
    // In the middle, on the right half of the first character, on the right half of the last one.
    for column in [11.25, 8.75, 15.75] {
        let at = glyph_at(&harness, "main.lcf", 5, column);
        right_click(&mut harness, at);
        let all = [(CUT, true), (COPY, true), (PASTE, true), (SELECT_ALL, true), (DEFINITION, true), (FORMAT, true)];
        assert_eq!(entries(&harness, FORMAT), listed(&all), "column {column}");
        assert_eq!(choose(&mut harness, COPY, "").0.as_deref(), Some("core.mul"), "column {column}");
    }
    // The `(` just after the selection is not part of it.
    let at = glyph_at(&harness, "main.lcf", 5, 16.25);
    right_click(&mut harness, at);
    assert_eq!(entries(&harness, FORMAT)[..2], listed(&[(CUT, false), (COPY, false)]));
    assert!(in_the_bar(&harness, "Line 6, column 17"));
    harness.key_press(Key::Escape);
    steps(&mut harness, 2);
    select(&mut harness, 5, 8, 8);
    let at = glyph_at(&harness, "main.lcf", 6, 4.25);
    right_click(&mut harness, at);
    assert_eq!(entries(&harness, FORMAT)[..2], listed(&[(CUT, false), (COPY, false)]));
    assert!(in_the_bar(&harness, "Line 7, column 5"));
    harness.key_press(Key::Escape);
    steps(&mut harness, 2);
    harness.input_mut().events.push(egui::Event::Text("z".to_owned()));
    steps(&mut harness, 5);
    assert_eq!(file(&harness, "/p/main.lcf"), Some(MAIN.replace("    y = core.add", "    zy = core.add")));
}

/// ide.md 7: each entry as its key does it. `.0` of `2.0` (columns 21 and 22 of line 6) is cut, then `.5` pasted there, by
/// the menu in one window and by the keys in another; each is one step of the undo of the field.
#[test]
fn cut_and_paste_of_the_menu_do_as_their_keys() {
    let without = MAIN.replace("2.0)", "2)");
    let pasted = MAIN.replace("2.0)", "2.5)");
    let mut by_menu = text_view(fake(), Prefs::default(), "main", "Text of main.lcf");
    let mut by_key = text_view(fake(), Prefs::default(), "main", "Text of main.lcf");
    let both = |harness: &Harness<'_, State>| file(harness, "/p/main.lcf").unwrap();

    select(&mut by_menu, 5, 21, 2);
    let at = glyph_at(&by_menu, "main.lcf", 5, 21.75);
    right_click(&mut by_menu, at);
    assert_eq!(choose(&mut by_menu, CUT, "").0.as_deref(), Some(".0"));
    select(&mut by_key, 5, 21, 2);
    by_key.input_mut().events.push(egui::Event::Cut);
    assert_eq!(copied(&mut by_key).as_deref(), Some(".0"));
    steps(&mut by_menu, 5);
    steps(&mut by_key, 5);
    assert_eq!((both(&by_menu), both(&by_key)), (without.clone(), without.clone()), "cut");

    let at = glyph_at(&by_menu, "main.lcf", 5, 21.25);
    right_click(&mut by_menu, at);
    let (_, asked) = choose(&mut by_menu, PASTE, ".5");
    assert!(asked, "Paste asks the platform for its text");
    by_key.input_mut().events.push(egui::Event::Paste(".5".to_owned()));
    steps(&mut by_menu, 5);
    steps(&mut by_key, 5);
    assert_eq!((both(&by_menu), both(&by_key)), (pasted.clone(), pasted), "paste");

    // The keyboard is back in the field: Ctrl+Z undoes there.
    for expected in [&without, &MAIN.to_owned()] {
        for harness in [&mut by_menu, &mut by_key] {
            harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
            steps(harness, 5);
            assert_eq!(&both(harness), expected);
        }
    }
}

/// ide.md 7: `Select all` of the menu selects the whole text, which `Copy` then takes.
#[test]
fn select_all_then_copy_takes_the_whole_file() {
    let mut harness = text_view(fake(), Prefs::default(), "main", "Text of main.lcf");
    let at = glyph_at(&harness, "main.lcf", 2, 4.25);
    right_click(&mut harness, at);
    choose(&mut harness, SELECT_ALL, "");
    // On the selection, which is the whole text.
    let at = glyph_at(&harness, "main.lcf", 4, 3.25);
    right_click(&mut harness, at);
    assert_eq!(choose(&mut harness, COPY, "").0.as_deref(), Some(MAIN));
    assert_eq!(file(&harness, "/p/main.lcf").as_deref(), Some(MAIN));
}

/// ide.md 7: `Go to definition` of the menu goes where F12 goes: from `a` in `core.add(a, 1.0)` (column 17 of line 7) to the
/// line that binds it, and from the name of a function of the project to that function.
#[test]
fn go_to_definition_of_the_menu_goes_to_the_binding_and_to_the_function() {
    let mut harness = text_view(fake(), Prefs::default(), "main", "Text of main.lcf");
    let at = glyph_at(&harness, "main.lcf", 6, 17.25);
    right_click(&mut harness, at);
    choose(&mut harness, DEFINITION, "");
    assert!(in_the_bar(&harness, "Line 6, column 5"), "on `a` of `    a = core.mul`");
    harness.input_mut().events.push(egui::Event::Text("z".to_owned()));
    steps(&mut harness, 5);
    assert_eq!(file(&harness, "/p/main.lcf"), Some(MAIN.replace("    a = core.mul", "    za = core.mul")));

    let caller = "labcraft 1\n\nfn caller() -> (y: f64) {\n    y = helper(1.0)\n}\n";
    let mut harness = text_view(fake_with(&[("/p/caller.lcf", caller)]), Prefs::default(), "caller", "Text of caller.lcf");
    // `helper` starts at column 8 of line 4.
    let at = glyph_at(&harness, "caller.lcf", 3, 10.25);
    right_click(&mut harness, at);
    choose(&mut harness, DEFINITION, "");
    assert_eq!(harness.state().host.snapshot().view.main.function.as_deref(), Some("helper"));
}

/// ide.md 7: `Format file` of the menu gives the file that Shift+Alt+F gives: `MAIN`, which is canonical, once the two empty
/// lines typed after it are gone (spec 5.2).
#[test]
fn format_file_of_the_menu_does_as_its_key() {
    let typed = |harness: &mut Harness<'_, State>| {
        harness.get_by_label("Text of main.lcf").type_text("\n\n");
        steps(harness, 1);
    };
    let mut by_menu = text_view(fake(), Prefs::default(), "main", "Text of main.lcf");
    typed(&mut by_menu);
    let at = glyph_at(&by_menu, "main.lcf", 2, 4.25);
    right_click(&mut by_menu, at);
    choose(&mut by_menu, FORMAT, "");
    steps(&mut by_menu, 6);
    let mut by_key = text_view(fake(), Prefs::default(), "main", "Text of main.lcf");
    typed(&mut by_key);
    by_key.key_press_modifiers(Modifiers::SHIFT | Modifiers::ALT, Key::F);
    steps(&mut by_key, 8);
    assert_eq!(file(&by_menu, "/p/main.lcf").as_deref(), Some(MAIN));
    assert_eq!(file(&by_key, "/p/main.lcf").as_deref(), Some(MAIN));
    assert_eq!(history_labels(&by_menu), history_labels(&by_key));
}

/// ide.md 7: the menu open takes the keys, Escape closes it and changes nothing, and the field still has
/// the keyboard with its selection: a letter typed then takes the place of `core.mul`.
#[test]
fn escape_closes_the_menu_of_the_text_and_leaves_the_keyboard_there() {
    let mut harness = text_view(fake(), Prefs::default(), "main", "Text of main.lcf");
    select(&mut harness, 5, 8, 8);
    let at = glyph_at(&harness, "main.lcf", 5, 11.25);
    right_click(&mut harness, at);
    harness.input_mut().events.push(egui::Event::Text("k".to_owned()));
    steps(&mut harness, 2);
    for key in [Key::ArrowLeft, Key::Backspace, Key::Delete] {
        harness.key_press(key);
        steps(&mut harness, 2);
    }
    steps(&mut harness, 5);
    assert_eq!(file(&harness, "/p/main.lcf").as_deref(), Some(MAIN), "no key reaches the text under the menu");
    assert_eq!(file(&harness, "/p/.labcraft/recovery/main.lcf"), None);
    harness.key_press(Key::Escape);
    steps(&mut harness, 3);
    no_menu(&harness, &[CUT, COPY, PASTE, SELECT_ALL, DEFINITION, FORMAT]);
    assert!(harness.get_by_label("Text of main.lcf").accesskit_node().is_focused(), "the field has the keyboard");
    assert_eq!(copy_by_key(&mut harness).as_deref(), Some("core.mul"), "the selection is kept");
    harness.input_mut().events.push(egui::Event::Text("Q".to_owned()));
    steps(&mut harness, 5);
    assert_eq!(file(&harness, "/p/main.lcf"), Some(MAIN.replace("core.mul", "Q")));
}

/// ide.md 7: in a text that is read only, `Cut`, `Paste` and `Format file` are greyed and say why; `Copy` and `Select all`
/// are not.
#[test]
fn the_menu_of_the_text_of_a_shipped_library_greys_what_would_write() {
    let label = "Text of <labcraft>/tool/probe.lcf";
    let mut harness = text_view(fake_shipped(&[]), Prefs::default(), "tool.probe", label);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    steps(&mut harness, 2);
    let at = glyph_at(&harness, "<labcraft>/tool/probe.lcf", 3, 4.25);
    right_click(&mut harness, at);
    let found = entries(&harness, FORMAT);
    let expected = [(CUT, false), (COPY, true), (PASTE, false), (SELECT_ALL, true)];
    assert_eq!(found[..4], listed(&expected));
    assert_eq!(found[5], (FORMAT.to_owned(), false));
    for greyed in [CUT, PASTE, FORMAT] {
        assert!(says_why(&mut harness, COPY, greyed, "A file of a shipped library: read only"), "{greyed} does not say why");
    }
    shot(&mut harness, "view-menu-text-shipped");
    let probe = "labcraft 1\n\n/// Gives its input.\nfn probe(x: f64) -> (y: f64) {\n    y = x\n}\n";
    assert_eq!(choose(&mut harness, COPY, "").0.as_deref(), Some(probe));
}

// The view `Panel`.

const RENAME: &str = "Rename… F2";
const MAKE_INPUT: &str = "Make an input of the function";
const MAKE_OUTPUT: &str = "Make an output of the function";
const FREE: &str = "Remove the fixed position";
const DELETE: &str = "Delete Delete";
const USES: &str = "Find every use Shift+F12";

/// `y` fixed at (160, 0); `x`, free, is then placed 8 under its lowest edge, 48 (spec 11.5): at (0, 56).
const HALF_FIXED: &str = "labcraft 1\n\nfn panelled(x: f64) -> (y: f64) {\n    y = x\n}\n\npanel {\n    control x: numeric\n    indicator y: numeric\n}\n\nlayout {\n    element y at (160, 0)\n}\n";

fn half_fixed() -> Harness<'static, State> {
    panel_of("panelled", HALF_FIXED)
}

fn menu_of(harness: &mut Harness<'_, State>, element: &'static str) {
    let at = element_rect(harness, element).center();
    right_click(harness, at);
    steps(harness, 2);
}

fn selected(harness: &Harness<'_, State>) -> Vec<String> {
    let view = harness.state().host.snapshot().view;
    let mut names = view.window_of("panelled").map(|window| window.selection.elements.clone()).unwrap_or_default();
    names.sort();
    names
}

fn panel_file(harness: &Harness<'_, State>) -> String {
    text_of(harness, "/p/panelled.lcf")
}

/// ide.md 3: `Rename…` (F2), the entry that makes a terminal and `Remove the fixed position`, then `Delete`, then `Find every use`; the second
/// greyed on an element that shows a terminal, the third on one placed automatically. A right click on an element outside the selection selects it.
#[test]
fn the_menu_of_an_element_selects_it_and_has_its_entries() {
    for theme in THEMES {
        let host = fake_with(&[("/p/panelled.lcf", HALF_FIXED)]);
        let mut harness = harness_with(host, themed(theme));
        for (id, params) in [
            ("view.show_function", json!({ "function": "panelled" })),
            ("view.set_view", json!({ "function": "panelled", "view": "panel", "split": "diagram" })),
        ] {
            harness.state().host.send(id, params).take().unwrap().unwrap();
        }
        steps(&mut harness, 6);
        let x = element_rect(&harness, "x");
        click(&mut harness, x.center());
        assert_eq!(selected(&harness), ["x"]);
        menu_of(&mut harness, "y");
        assert_eq!(selected(&harness), ["y"], "selected by the right click");
        assert_eq!(entries(&harness, DELETE), listed(&[(RENAME, true), (MAKE_OUTPUT, false), (FREE, true), (DELETE, true), (USES, true)]), "{theme}");
        shot(&mut harness, &format!("view-menu-panel-{theme}"));
        harness.key_press(Key::Escape);
        steps(&mut harness, 3);
        menu_of(&mut harness, "x");
        assert_eq!(selected(&harness), ["x"]);
        assert_eq!(entries(&harness, DELETE), listed(&[(RENAME, true), (MAKE_INPUT, false), (FREE, false), (DELETE, true), (USES, true)]), "{theme}");
        assert_eq!(panel_file(&harness), HALF_FIXED, "a right click writes nothing");
    }
}

/// ide.md 3: `Rename…` opens the field of the name, as F2; what is typed there renames the element.
#[test]
fn rename_of_the_menu_of_an_element_opens_its_field() {
    let mut harness = half_fixed();
    menu_of(&mut harness, "y");
    choose(&mut harness, RENAME, "");
    assert!(field_holds(&harness, "y"), "the field of the name is open");
    harness.input_mut().events.push(egui::Event::Key {
        key: Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    });
    steps(&mut harness, 3);
    assert_eq!(panel_file(&harness), HALF_FIXED);
}

/// ide.md 3 and spec 11.5: `Remove the fixed position` takes the line `element y at …` away, after it fixed the free `x`
/// where it is, at (0, 56), in one step.
#[test]
fn remove_the_fixed_position_of_the_menu_frees_the_element_in_one_step() {
    let mut harness = half_fixed();
    menu_of(&mut harness, "y");
    choose(&mut harness, FREE, "");
    steps(&mut harness, 3);
    let expected = HALF_FIXED.replace("    element y at (160, 0)\n", "    element x at (0, 56)\n");
    assert_eq!(panel_file(&harness), expected);
    // The keyboard is back on the panel.
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    steps(&mut harness, 3);
    assert_eq!(panel_file(&harness), HALF_FIXED);
}

/// ide.md 3: `Delete` of the menu does what the key does, in one step.
#[test]
fn delete_of_the_menu_of_an_element_does_as_its_key() {
    let mut by_menu = half_fixed();
    menu_of(&mut by_menu, "x");
    choose(&mut by_menu, DELETE, "");
    steps(&mut by_menu, 3);
    let mut by_key = half_fixed();
    let x = element_rect(&by_key, "x");
    click(&mut by_key, x.center());
    by_key.key_press(Key::Delete);
    steps(&mut by_key, 3);
    assert!(!panel_file(&by_key).contains("control x"), "{}", panel_file(&by_key));
    assert_eq!(panel_file(&by_menu), panel_file(&by_key));
    by_menu.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    steps(&mut by_menu, 3);
    assert_eq!(panel_file(&by_menu), HALF_FIXED);
}

/// ide.md 3: a right click on one of two selected keeps both; `Rename…` is greyed, `Delete` takes both in one step.
#[test]
fn the_menu_of_one_of_two_elements_selected_acts_on_both() {
    let mut harness = panel_shown();
    let x = element_rect(&harness, "x");
    let y = element_rect(&harness, "y");
    click(&mut harness, x.center());
    click_at(&mut harness, y.center(), Modifiers::COMMAND);
    assert_eq!(selected(&harness), ["x", "y"]);
    menu_of(&mut harness, "y");
    assert_eq!(selected(&harness), ["x", "y"], "both stay selected");
    assert_eq!(entries(&harness, DELETE), listed(&[(RENAME, false), (MAKE_INPUT, false), (FREE, false), (DELETE, true), (USES, false)]));
    choose(&mut harness, DELETE, "");
    steps(&mut harness, 3);
    let text = panel_file(&harness);
    assert!(!text.contains("control x") && !text.contains("indicator y"), "{text}");
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    steps(&mut harness, 3);
    assert_eq!(panel_file(&harness), PANELLED, "one step");
}

/// The function `demo` with `panel` as its panel.
fn demo(head: &str, body: &str, panel: &str) -> String {
    format!("labcraft 1\n\nuse core\nuse ui\n\nfn demo{head} {{\n{body}}}\n\npanel {{\n    {panel}\n}}\n")
}

/// `Make an input of the function` on a control with a `default:` changes the two lines of #1142, in one step that one undo takes
/// back, and the status bar says what was made (spec 10, `LC5012`).
#[test]
fn a_control_is_made_an_input_and_its_default_goes_to_the_signature() {
    let body = "    level = ui.get(offset)\n    total = core.add(gain, level)\n";
    let before = demo("(gain: f64[V]) -> (total: f64[V])", body, "control offset: numeric(default: 1 V, label: \"Offset\")");
    let after = demo("(gain: f64[V], offset: f64[V] = 1 V) -> (total: f64[V])", body, "control offset: numeric(label: \"Offset\")");
    for theme in THEMES {
        let mut harness = harness_with(fake_with(&[("/p/demo.lcf", &before)]), themed(theme));
        for (id, params) in [
            ("view.show_function", json!({ "function": "demo" })),
            ("view.set_view", json!({ "function": "demo", "view": "panel", "split": "diagram" })),
        ] {
            harness.state().host.send(id, params).take().unwrap().unwrap();
        }
        steps(&mut harness, 6);
        menu_of(&mut harness, "Offset");
        assert_eq!(entries(&harness, DELETE), listed(&[(RENAME, true), (MAKE_INPUT, true), (FREE, false), (DELETE, true), (USES, true)]), "{theme}");
        shot(&mut harness, &format!("make-input-menu-{theme}"));
        choose(&mut harness, MAKE_INPUT, "");
        steps(&mut harness, 3);
        assert_eq!(text_of(&harness, "/p/demo.lcf"), after);
        assert!(in_the_bar(&harness, "Made an input of the function: `offset: f64[V] = 1 V`"), "{theme}");
        written(&mut harness);
        shot(&mut harness, &format!("make-input-made-{theme}"));
        menu_of(&mut harness, "Offset");
        let why = "The function has the input `offset` already";
        assert!(says_why(&mut harness, RENAME, MAKE_INPUT, why), "{theme}");
        harness.key_press(Key::Escape);
        steps(&mut harness, 3);
        undo(&mut harness);
        steps(&mut harness, 2);
        assert_eq!(text_of(&harness, "/p/demo.lcf"), before, "one step");
    }
}

/// #1142: a control whose kind gives its type, and no `default:`, gives a required input; an indicator gives an output of the
/// type that its `ui.set` writes, and the node stays.
#[test]
fn a_switch_is_made_a_required_input_and_an_indicator_an_output() {
    for (label, entry, before, after) in [
        (
            "enabled",
            MAKE_INPUT,
            demo("() -> (lit: bool)", "    lit = ui.get(enabled)\n", "control enabled: switch"),
            demo("(enabled: bool) -> (lit: bool)", "    lit = ui.get(enabled)\n", "control enabled: switch"),
        ),
        (
            "peak",
            MAKE_OUTPUT,
            demo("(gain: f64[V]) -> ()", "    put = ui.set(peak, gain)\n", "indicator peak: numeric"),
            demo("(gain: f64[V]) -> (peak: f64[V])", "    put = ui.set(peak, gain)\n", "indicator peak: numeric"),
        ),
    ] {
        let mut harness = panel_of("demo", &before);
        menu_of(&mut harness, label);
        choose(&mut harness, entry, "");
        steps(&mut harness, 3);
        assert_eq!(text_of(&harness, "/p/demo.lcf"), after);
        undo(&mut harness);
        steps(&mut harness, 2);
        assert_eq!(text_of(&harness, "/p/demo.lcf"), before, "one step");
    }
}

/// #1142: nothing gives the type of a `numeric` that only a `ui.get` names (`LC5010`): the list of types opens with the numbers alone.
/// Escape writes nothing and gives the keyboard back to the panel; the type chosen is that of the input.
#[test]
fn a_control_of_no_known_type_asks_for_one_that_its_kind_shows() {
    let before = demo("() -> (total: f64)", "    total = ui.get(offset)\n", "control offset: numeric");
    let after = demo("(offset: f64) -> (total: f64)", "    total = ui.get(offset)\n", "control offset: numeric");
    let mut harness = panel_of("demo", &before);
    let title = "The type of input offset";
    menu_of(&mut harness, "offset");
    choose(&mut harness, MAKE_INPUT, "");
    assert!(harness.query_by_label(title).is_some(), "the list is open");
    let offered = |harness: &Harness<'_, State>, ty: &'static str| with_role(harness, ty, Role::Button).is_some();
    for (ty, shown) in [("f64", true), ("f64[V]", true), ("duration", true), ("bool", false), ("string", false), ("timestamp", false)] {
        assert_eq!(offered(&harness, ty), shown, "{ty}");
    }
    harness.key_press(Key::Escape);
    steps(&mut harness, 3);
    assert!(harness.query_by_label(title).is_none(), "the list is closed");
    assert_eq!(text_of(&harness, "/p/demo.lcf"), before);
    harness.key_press(Key::Delete);
    steps(&mut harness, 3);
    assert!(!text_of(&harness, "/p/demo.lcf").contains("control"), "the panel has the keyboard");
    undo(&mut harness);
    steps(&mut harness, 2);
    menu_of(&mut harness, "offset");
    choose(&mut harness, MAKE_INPUT, "");
    harness.key_press(Key::Enter);
    steps(&mut harness, 3);
    assert_eq!(text_of(&harness, "/p/demo.lcf"), after);
    assert!(in_the_bar(&harness, "Made an input of the function: `offset: f64`"));
}

/// R-23: an input is read once, so an element that an arm of an `events` names cannot become one.
#[test]
fn an_element_that_an_events_names_is_not_made_an_input() {
    let text = demo("() -> (quit: bool)", "    quit = events {\n        stop => yield true\n    }\n", "control stop: button");
    let mut harness = panel_of("demo", &text);
    menu_of(&mut harness, "stop");
    let why = "An arm of an `events` waits on `stop`: it cannot wait on an input of the function";
    assert!(says_why(&mut harness, RENAME, MAKE_INPUT, why));
    assert_eq!(text_of(&harness, "/p/demo.lcf"), text);
}

/// ide.md 3: with two selected and one of them fixed, `Remove the fixed position` is not greyed and acts on both.
#[test]
fn remove_the_fixed_position_acts_on_the_elements_selected() {
    let mut harness = half_fixed();
    let x = element_rect(&harness, "x");
    let y = element_rect(&harness, "y");
    click(&mut harness, x.center());
    click_at(&mut harness, y.center(), Modifiers::COMMAND);
    menu_of(&mut harness, "x");
    assert_eq!(entries(&harness, DELETE), listed(&[(RENAME, false), (MAKE_INPUT, false), (FREE, true), (DELETE, true), (USES, false)]));
    choose(&mut harness, FREE, "");
    steps(&mut harness, 3);
    // Both free: the section `layout`, empty, is removed (spec 5.2).
    assert_eq!(panel_file(&harness), PANELLED);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    steps(&mut harness, 3);
    assert_eq!(panel_file(&harness), HALF_FIXED, "one step");
}

/// ide.md 3: Escape closes the menu and keeps the selection; the panel has the keyboard, so Delete then acts on it.
#[test]
fn escape_closes_the_menu_of_an_element_and_keeps_the_selection_and_the_keyboard() {
    let mut harness = panel_shown();
    let x = element_rect(&harness, "x");
    click(&mut harness, x.center());
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    steps(&mut harness, 3);
    menu_of(&mut harness, "x");
    harness.key_press(Key::Escape);
    steps(&mut harness, 3);
    no_menu(&harness, &[RENAME, FREE, DELETE]);
    assert_eq!(selected(&harness), ["x", "y"]);
    assert_eq!(panel_file(&harness), PANELLED);
    harness.key_press(Key::Delete);
    steps(&mut harness, 3);
    let text = panel_file(&harness);
    assert!(!text.contains("control x") && !text.contains("indicator y"), "{text}");
}

/// ide.md 3: the empty panel has no menu; a right-button drag moves nothing.
#[test]
fn the_empty_panel_has_no_menu_and_the_right_button_drags_nothing() {
    let mut harness = panel_shown();
    let x = element_rect(&harness, "x");
    let ground = x.center() + egui::vec2(260.0, 0.0);
    click(&mut harness, x.center());
    right_click(&mut harness, ground);
    no_menu(&harness, &[RENAME, FREE, DELETE]);
    let steps_before = history_labels(&harness);
    // `x` is selected: its corner is a handle.
    for from in [element_rect(&harness, "y").center(), ground, x.max] {
        let to = from + egui::vec2(161.0, 53.0);
        let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Secondary, pressed, modifiers: Modifiers::NONE };
        harness.hover_at(from);
        harness.event(button(from, true));
        steps(&mut harness, 2);
        for step in 1..=4 {
            harness.hover_at(from + (to - from) * (step as f32 / 4.0));
            steps(&mut harness, 1);
        }
        harness.event(button(to, false));
        steps(&mut harness, 3);
    }
    assert_eq!(panel_file(&harness), PANELLED);
    assert_eq!(history_labels(&harness), steps_before);
}

/// ide.md 3: a panel that cannot be edited now, during a run, has no menu.
#[test]
fn the_panel_of_a_run_that_goes_has_no_menu() {
    let answer = "labcraft 1\n\nfn answer() -> (y: f64) {\n    y = 1.0\n}\n\npanel {\n    indicator y: numeric\n}\n";
    let mut harness = panel_of("answer", answer);
    let going = || json!({ "status": "running", "run": "r1", "function": "answer" });
    harness.state().host.scripted.borrow_mut().extend(std::iter::repeat_with(going).take(500));
    harness.key_press(Key::F5);
    steps(&mut harness, 6);
    assert!(sent(&harness, "run.start") == 1, "the run goes");
    let at = element_rect(&harness, "y").center();
    right_click(&mut harness, at);
    no_menu(&harness, &[RENAME, FREE, DELETE]);
}

// The view `Type`.

const UP: &str = "Move up Alt+Up";
const DOWN: &str = "Move down Alt+Down";
const PAIR: &str = "labcraft 1\n\ntype Pair = struct { a: f64[V], b: f64[A] }\n";
const READING: &str = "labcraft 1\n\ntype Reading = enum { Volts(f64[V]), Off }\n";

/// The view `Type` of `file`.
fn type_view(file: &str, prefs: Prefs) -> Harness<'static, State> {
    let mut harness = harness_with(fake_with(&[("/p/Pair.lct", PAIR), ("/p/Reading.lct", READING)]), prefs);
    show(&mut harness, file);
    harness
}

fn menu_on(harness: &mut Harness<'_, State>, cell: &str) {
    let at = harness.get_by_label(cell).rect().center();
    right_click(harness, at);
    steps(harness, 2);
}

/// ide.md 3: the menu of a line, on any of its cells, has `Move up`, `Move down`, `Rename…` and `Delete` with their keys; the
/// first line does not go up, the last one does not go down.
#[test]
fn the_menu_of_a_line_of_a_type_is_on_every_cell() {
    for theme in THEMES {
        let mut harness = type_view("Pair.lct", themed(theme));
        for (line, unit, up, down) in [("a", "V", false, true), ("b", "A", true, false)] {
            let cells = [
                format!("Move {line}"),
                format!("Name of {line}"),
                format!("Type of {line}: f64[{unit}]"),
                format!("Unit of {line}: {unit}"),
                format!("Used of {line}: new"),
            ];
            for cell in cells {
                menu_on(&mut harness, &cell);
                let expected = [(UP, up), (DOWN, down), (RENAME, true), (DELETE, true)];
                assert_eq!(entries(&harness, DELETE), listed(&expected), "{cell}");
                if cell == format!("Type of {line}: f64[{unit}]") && line == "a" {
                    shot(&mut harness, &format!("view-menu-type-{theme}"));
                }
                harness.key_press(Key::Escape);
                steps(&mut harness, 3);
                no_menu(&harness, &[UP, DOWN, RENAME, DELETE]);
            }
        }
        assert_eq!(text_of(&harness, "/p/Pair.lct"), PAIR);
    }
}

/// The cells of a line that hold nothing have the menu too: the value of a variant without one, the unit of a field that takes
/// none.
#[test]
fn the_menu_of_a_line_of_a_type_is_on_its_empty_cells() {
    let mut harness = type_view("Reading.lct", Prefs::default());
    for cell in ["Value of Off: none", "Add a value to Off", "Add a value to Volts"] {
        menu_on(&mut harness, cell);
        let first = cell.ends_with("Volts");
        assert_eq!(entries(&harness, DELETE), listed(&[(UP, !first), (DOWN, first), (RENAME, true), (DELETE, true)]), "{cell}");
        harness.key_press(Key::Escape);
        steps(&mut harness, 3);
    }
    let flags = "labcraft 1\n\ntype Flags = struct { on: bool, a: f64[V] }\n";
    let mut harness = harness_with(fake_with(&[("/p/Flags.lct", flags)]), Prefs::default());
    show(&mut harness, "Flags.lct");
    let at = egui::pos2(harness.get_by_label("Unit of a: V").rect().center().x, harness.get_by_label("Name of on").rect().center().y);
    right_click(&mut harness, at);
    assert_eq!(entries(&harness, DELETE), listed(&[(UP, false), (DOWN, true), (RENAME, true), (DELETE, true)]));
}

/// ide.md 3: `Delete` of the menu does what the key does; `Move down` and `Rename…` too.
#[test]
fn the_entries_of_the_menu_of_a_line_do_as_their_keys() {
    let mut by_menu = type_view("Pair.lct", Prefs::default());
    menu_on(&mut by_menu, "Type of a: f64[V]");
    choose(&mut by_menu, DELETE, "");
    settle(&mut by_menu);
    let mut by_key = type_view("Pair.lct", Prefs::default());
    by_key.get_by_label("Move a").click();
    steps(&mut by_key, 3);
    by_key.key_press(Key::Delete);
    settle(&mut by_key);
    let left = "labcraft 1\n\ntype Pair = struct { b: f64[A] }\n";
    assert_eq!(text_of(&by_key, "/p/Pair.lct"), left);
    assert_eq!(text_of(&by_menu, "/p/Pair.lct"), left);
    undo(&mut by_menu);
    assert_eq!(text_of(&by_menu, "/p/Pair.lct"), PAIR);

    let swapped = "labcraft 1\n\ntype Pair = struct { b: f64[A], a: f64[V] }\n";
    for (cell, entry) in [("Used of a: new", DOWN), ("Unit of b: A", UP)] {
        let mut harness = type_view("Pair.lct", Prefs::default());
        menu_on(&mut harness, cell);
        choose(&mut harness, entry, "");
        settle(&mut harness);
        assert_eq!(text_of(&harness, "/p/Pair.lct"), swapped, "{entry}");
    }

    let mut harness = type_view("Pair.lct", Prefs::default());
    menu_on(&mut harness, "Name of b");
    choose(&mut harness, RENAME, "");
    assert!(field_holds(&harness, "b"), "the field of the name is open");
}

/// ide.md 3: the menu of a type held by a variant has `Remove the value` alone, which takes it off the variant.
#[test]
fn the_menu_of_a_value_of_a_variant_removes_it() {
    const REMOVE: &str = "Remove the value";
    let mut harness = type_view("Reading.lct", Prefs::default());
    menu_on(&mut harness, "Value 1 of Volts: f64[V]");
    assert_eq!(entries(&harness, REMOVE), listed(&[(REMOVE, true)]));
    no_menu(&harness, &[UP, DOWN, RENAME, DELETE]);
    choose(&mut harness, REMOVE, "");
    settle(&mut harness);
    assert_eq!(text_of(&harness, "/p/Reading.lct"), "labcraft 1\n\ntype Reading = enum { Volts, Off }\n");
}

// `Problems`.

/// `Copy` of the line of `Problems` whose text holds `line`: what it puts on the clipboard. `picture`: its name.
fn copy_line(harness: &mut Harness<'_, State>, line: &str, picture: Option<String>) -> Option<String> {
    let at = harness.query_all_by_label_contains(line).next().unwrap_or_else(|| panic!("no line {line}")).rect().center();
    right_click(harness, at);
    assert_eq!(entries(harness, "Copy"), listed(&[("Copy", true), ("Report a bug…", true), ("Help F1", true)]));
    if let Some(name) = picture {
        shot(harness, &name);
    }
    choose(harness, "Copy", "").0
}

/// Scenario 4, point 7, and ide.md 4: `Copy` of a diagnostic gives the first line of cli.md 4.1. `nowhere` of `broken.lcf` is
/// on line 6, after four spaces and `y = core.add(`, so at column 18. The place, the severity and the code are written by
/// hand; the message is that of `check`, which the documents give the start of alone, taken from the report of the session.
#[test]
fn copy_of_a_diagnostic_gives_its_place_code_and_message() {
    for theme in THEMES {
        let mut harness = harness_with(fake(), themed(theme));
        steps(&mut harness, 4);
        let report = harness.state().host.snapshot().view.report.clone().expect("a check");
        let diagnostic = report.diagnostics().iter().find(|diagnostic| diagnostic.code().as_str() == "LC2001").expect("LC2001");
        let message = diagnostic.message.clone();
        assert!(message.starts_with("unknown value `nowhere`"), "{message}");
        let copied = copy_line(&mut harness, "LC2001", Some(format!("view-menu-problems-{theme}")));
        assert_eq!(copied, Some(format!("broken.lcf:6:18: error[LC2001]: {message}")), "{theme}");
    }
}

/// The menu is on the whole line, its blank end included, and on no line under the last.
#[test]
fn copy_is_on_the_blank_end_of_a_line_and_not_under_the_last() {
    let mut harness = harness(fake());
    steps(&mut harness, 4);
    let line = harness.query_all_by_label_contains("LC2001").next().expect("its line").rect();
    let blank = egui::pos2(900.0, line.bottom() - 4.0);
    right_click(&mut harness, blank);
    assert!(choose(&mut harness, "Copy", "").0.is_some_and(|text| text.starts_with("broken.lcf:6:18: error[LC2001]: ")));
    right_click(&mut harness, egui::pos2(900.0, line.bottom() + 20.0));
    assert!(harness.query_by_label("Copy").is_none());

    let mut harness = console_of(Prefs::default(), &[json!({ "t_ms": 2.0, "text": "x\ny" }), json!({ "t_ms": 5.0, "text": "z" })]);
    // A right click on another line moves the menu there.
    let on_z = row(&harness, "z");
    right_click(&mut harness, on_z);
    let blank = egui::pos2(900.0, row(&harness, "y").y);
    right_click(&mut harness, blank);
    assert_eq!(choose(&mut harness, "Copy", "").0.as_deref(), Some("x\ny"));
}

/// ide.md 4: a text not written yet has no code: its file, its line and its message. `fn (` typed at the end of `MAIN`,
/// eight lines, is on line 9. The message is the one the line shows.
#[test]
fn copy_of_a_text_that_does_not_read_gives_its_file_and_message() {
    let mut harness = text_of_main();
    harness.get_by_label("Text of main.lcf").type_text("fn (");
    steps(&mut harness, 5);
    let said = "The text typed does not read: ";
    let line = harness.query_all_by_label_contains(said).find_map(|node| node.accesskit_node().label()).expect("its line");
    let (_, message) = line.split_once(said).unwrap();
    assert!(!message.is_empty());
    let expected = format!("main.lcf:9: error: {said}{message}");
    assert_eq!(copy_line(&mut harness, said, None), Some(expected));
}

/// ide.md 4: a problem of LabCraft has no code: its file, when it has one, and its message.
#[test]
fn copy_of_a_problem_of_labcraft_gives_its_file_and_message() {
    let mut harness = harness(fake());
    harness.state_mut().ide.set_lasting(labcraft_ide::Lasting::Settings, Some(settings_unread()));
    harness.state().host.notices.borrow_mut().push(kit_i18n::says!("the folder cannot be watched").into());
    steps(&mut harness, 3);
    let copied = copy_line(&mut harness, "cannot be read", None);
    assert_eq!(copied.as_deref(), Some("/config/settings.toml: settings.toml cannot be read: line 3"));
    assert_eq!(copy_line(&mut harness, "cannot be watched", None).as_deref(), Some("the folder cannot be watched"));
}

// `Console`.

fn report(status: &str, lines: &[Value]) -> Value {
    let console = json!({ "lines": lines, "truncated": false });
    json!({ "status": status, "run": "r1", "function": "answer", "clock": { "real_ms": 12.0 }, "console": console })
}

/// The view `Console` of `answer`, its run going with the reports `lines`.
fn console_of(prefs: Prefs, lines: &[Value]) -> Harness<'static, State> {
    let mut harness = harness_with(fake(), prefs);
    let answer = "labcraft 1\n\nuse core\n\nfn answer() -> (y: f64) {\n    y = core.add(1.0, 2.0)\n}\n";
    harness.state().host.session.borrow_mut().execute("file.write", &json!({ "path": "answer.lcf", "text": answer })).unwrap();
    run_in_palette(&mut harness, "view.show_function {\"function\": \"answer\"}");
    steps(&mut harness, 4);
    click_role(&mut harness, "Run", Role::Tab);
    let going = report("running", lines);
    *harness.state().host.scripted.borrow_mut() = std::iter::repeat_n(going, 600).collect();
    harness.key_press(Key::F5);
    steps(&mut harness, 6);
    let tab = console_tab(&harness).center();
    click_at(&mut harness, tab, Modifiers::NONE);
    steps(&mut harness, 3);
    harness
}

/// The tab of `Console`, which counts its lines.
fn console_tab(harness: &Harness<'_, State>) -> egui::Rect {
    let mut tabs = harness.query_all_by_role(Role::Tab);
    let tab = tabs.find(|node| node.accesskit_node().label().is_some_and(|label| label.starts_with("Console (")));
    tab.expect("the tab Console").rect()
}

/// The row of the console that shows `text`, under the tab.
fn row(harness: &Harness<'_, State>, text: &str) -> egui::Pos2 {
    let tab = console_tab(harness).bottom();
    let row = harness.query_all_by_label(text).find(|node| node.accesskit_node().role() == Role::Label && node.rect().top() >= tab);
    row.unwrap_or_else(|| panic!("no row {text}")).rect().center()
}

/// ide.md 4: `Copy` of a line takes the whole text that the program wrote at once, on two rows here, without its time.
#[test]
fn copy_of_a_line_of_the_console_takes_its_whole_text() {
    let lines = [json!({ "t_ms": 2.0, "text": "x\ny" }), json!({ "t_ms": 5.0, "text": "z" })];
    for theme in THEMES {
        let mut harness = console_of(themed(theme), &lines);
        for (on, expected) in [("y", "x\ny"), ("x", "x\ny"), ("z", "z"), ("2 ms", "x\ny")] {
            let at = row(&harness, on);
            right_click(&mut harness, at);
            assert_eq!(entries(&harness, "Copy"), listed(&[("Copy", true)]), "{on}");
            if on == "y" {
                shot(&mut harness, &format!("view-menu-console-{theme}"));
            }
            assert_eq!(choose(&mut harness, "Copy", "").0.as_deref(), Some(expected), "{theme}: {on}");
        }
    }
}

/// ide.md 4: a line wider than the view is cut with `…` and read whole under the pointer, in the bottom area and in the right one; a line
/// that fits has no tooltip.
#[test]
fn a_line_wider_than_the_console_is_read_whole_under_the_pointer() {
    let long = format!("{}the end", "the wait is over: 0.0000045 s; ".repeat(9));
    let lines = [json!({ "t_ms": 2.0, "text": long }), json!({ "t_ms": 5.0, "text": "short" })];
    let shown = |harness: &Harness<'_, State>, text: &str| harness.query_all_by_label(text).map(|node| node.rect()).collect::<Vec<_>>();
    for theme in THEMES {
        for area in ["bottom", "right"] {
            let mut harness = console_of(themed(theme), &lines);
            run_in_palette(&mut harness, &format!("view.move_panel {{\"panel\": \"console\", \"area\": \"{area}\"}}"));
            steps(&mut harness, 4);
            shot(&mut harness, &format!("console-long-line-{area}-{theme}"));
            for (text, whole) in [("short", 1), (long.as_str(), 2)] {
                let [line] = shown(&harness, text)[..] else { panic!("one row {text}") };
                hover(&mut harness, line.left_center() + egui::vec2(6.0, 0.0), Modifiers::NONE);
                steps(&mut harness, 40);
                assert_eq!(shown(&harness, text).len(), whole, "{area}, {theme}: {text}");
            }
            shot(&mut harness, &format!("console-long-line-whole-{area}-{theme}"));
        }
    }
}

/// ide.md 4: the rows are as close as the lines of a text, so the place of a row in a long list is where it is drawn.
#[test]
fn the_rows_of_the_console_are_as_close_as_the_lines_of_a_text() {
    let lines: Vec<_> = (0..60).map(|index| json!({ "t_ms": 6.0, "text": format!("line {index}") })).collect();
    let mut harness = console_of(Prefs::default(), &lines);
    let height = harness.ctx.global_style().text_styles[&egui::TextStyle::Monospace].clone();
    let height = harness.ctx.fonts_mut(|fonts| fonts.row_height(&height));
    let apart = row(&harness, "line 59").y - row(&harness, "line 58").y;
    assert!((apart - height).abs() <= 1.0, "{apart} apart, a line of text is {height} high");
    shot(&mut harness, "console-rows");
}

/// ide.md 4: the menu open on a line while the run writes more lines, which scroll it away, still copies the line clicked.
#[test]
fn copy_takes_the_line_clicked_though_more_lines_came() {
    let mut lines = vec![json!({ "t_ms": 2.0, "text": "x\ny" }), json!({ "t_ms": 5.0, "text": "z" })];
    let mut harness = console_of(Prefs::default(), &lines);
    let at = row(&harness, "y");
    right_click(&mut harness, at);
    entry(&harness, "Copy");
    lines.extend((0..60).map(|index| json!({ "t_ms": 6.0, "text": format!("line {index}") })));
    let more = report("running", &lines);
    *harness.state().host.scripted.borrow_mut() = std::iter::repeat_n(more, 600).collect();
    steps(&mut harness, 8);
    assert!(harness.query_by_label("line 59").is_some(), "the new lines came");
    assert_eq!(choose(&mut harness, "Copy", "").0.as_deref(), Some("x\ny"));
}

// `Run`, and the toolbar.

/// ide.md 4: `Values of the last run` is greyed while no trace is opened by hand, and goes back from one.
#[test]
fn values_of_the_last_run_goes_back_from_a_trace_opened() {
    const LAST: &str = "Values of the last run";
    let prefs = simulated(prefs_with(labcraft_engine::settings::RECORD_VALUES, json!(true)));
    let mut harness = harness_with(fake(), prefs);
    let answer = "labcraft 1\n\nuse core\n\nfn answer() -> (y: f64) {\n    y = core.add(1.0, 2.0)\n}\n";
    harness.state().host.session.borrow_mut().execute("file.write", &json!({ "path": "answer.lcf", "text": answer })).unwrap();
    run_in_palette(&mut harness, "view.show_function {\"function\": \"answer\"}");
    steps(&mut harness, 4);
    click_role(&mut harness, "Run", Role::Tab);
    // The cross beside the name of a trace opened has the same name: the button is the last of the two.
    let button = |harness: &Harness<'_, State>| {
        let last = harness.query_all_by_label(LAST).rfind(|node| node.accesskit_node().role() == Role::Button);
        let node = last.expect("the button");
        (node.accesskit_node().is_disabled(), node.rect().center())
    };
    let greyed = |harness: &Harness<'_, State>| button(harness).0;
    assert!(greyed(&harness), "no run yet");
    harness.key_press(Key::F5);
    for _ in 0..200 {
        steps(&mut harness, 2);
        if harness.query_by_label_contains("Ended").is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    steps(&mut harness, 4);
    assert!(harness.query_by_label_contains("Ended").is_some(), "the run ended");
    assert!(greyed(&harness), "the values of the last run are shown already");
    let trace = harness.state().host.memory.get("/p/.labcraft/runs/answer.trace.jsonl").expect("its trace");
    harness.state().host.memory.put("/p/kept/r7.jsonl", trace);
    let opened = harness.state().host.send("view.open_trace", json!({ "function": "answer", "file": "kept/r7.jsonl" }));
    opened.take().unwrap().unwrap();
    steps(&mut harness, 4);
    let by_hand = |harness: &Harness<'_, State>| harness.state().host.snapshot().view.main.trace_opened;
    assert!(by_hand(&harness) && !greyed(&harness));
    // The bottom area is low: the end of the panel is under it.
    let top = harness.get_by_label("Run on").rect().center();
    constants::wheel_at(&mut harness, top, -1000.0, Modifiers::NONE);
    shot(&mut harness, "view-run-values-of-the-last-run");
    let before = sent(&harness, "view.open_trace");
    let (_, at) = button(&harness);
    click_at(&mut harness, at, Modifiers::NONE);
    steps(&mut harness, 3);
    assert_eq!(sent(&harness, "view.open_trace"), before + 1);
    let last = harness.state().host.sent.borrow().iter().rev().find(|(id, _)| id == "view.open_trace").map(|(_, params)| params.clone());
    assert_eq!(last, Some(json!({ "function": "answer" })));
    assert!(!by_hand(&harness) && greyed(&harness));
}

/// ide.md 4 (the toolbar of a tab): an icon opens the operator window in every view, between `Fit` and detaching; it is greyed for
/// a function without a panel.
#[test]
fn the_toolbar_has_the_operator_window_in_every_view() {
    const OPERATOR: &str = "Operator window";
    for theme in THEMES {
        let mut harness = harness_with(fake_with(&[("/p/panelled.lcf", PANELLED)]), themed(theme));
        // `main` has no panel.
        let greyed = |harness: &Harness<'_, State>| with_role(harness, OPERATOR, Role::Button).map(|node| node.accesskit_node().is_disabled());
        harness.state().host.send("view.show_function", json!({ "function": "main" })).take().unwrap().unwrap();
        steps(&mut harness, 6);
        assert_eq!(greyed(&harness), Some(true), "{theme}: no panel");
        shot(&mut harness, &format!("view-toolbar-operator-greyed-{theme}"));
        harness.state().host.send("view.show_function", json!({ "function": "panelled" })).take().unwrap().unwrap();
        steps(&mut harness, 6);
        for (view, split) in
            [("text", None), ("block", None), ("panel", None), ("panel", Some("diagram")), ("diagram", Some("panel")), ("diagram", None)]
        {
            let mut params = json!({ "function": "panelled", "view": view });
            if let Some(split) = split {
                params["split"] = json!(split);
            } else {
                params["split"] = Value::Null;
            }
            harness.state().host.send("view.set_view", params).take().unwrap().unwrap();
            steps(&mut harness, 6);
            assert_eq!(greyed(&harness), Some(false), "{view} {split:?}");
        }
        let at = |harness: &Harness<'_, State>, label: &str| with_role(harness, label, Role::Button).expect("its button").rect();
        let (fit, operator, detach) = (at(&harness, "Fit"), at(&harness, OPERATOR), at(&harness, "Open in a window"));
        assert!(fit.right() <= operator.left() && operator.right() <= detach.left(), "{fit:?} {operator:?} {detach:?}");
        harness.hover_at(operator.center());
        steps(&mut harness, 60);
        shot(&mut harness, &format!("view-toolbar-operator-{theme}"));
        click_at(&mut harness, operator.center(), Modifiers::NONE);
        steps(&mut harness, 6);
        let asked = harness.state().host.sent.borrow().iter().find(|(id, _)| id == "view.operator_window").map(|(_, params)| params.clone());
        assert_eq!(asked, Some(json!({ "function": "panelled" })), "{theme}");
        assert!(harness.query_by_label_contains("panelled: operator").is_some(), "the operator window is open");
    }
}

/// ide.md 2 and 4: `View > Operator window` is greyed when the button of the toolbar is: for a function without a panel.
#[test]
fn the_entry_of_the_operator_window_is_greyed_as_its_button_is() {
    let mut harness = harness_with(fake_with(&[("/p/panelled.lcf", PANELLED)]), themed("light"));
    let greyed = |harness: &mut Harness<'_, State>, function: &str| {
        harness.state().host.send("view.show_function", json!({ "function": function })).take().unwrap().unwrap();
        steps(harness, 6);
        let button = with_role(harness, "Operator window", Role::Button).map(|node| node.accesskit_node().is_disabled());
        super::menus::open(harness, &["View"]);
        let entry = menu_item(harness, "Operator window").expect("its entry").accesskit_node().is_disabled();
        harness.key_press(Key::Escape);
        steps(harness, 6);
        (button, entry)
    };
    // `main` has no panel.
    assert_eq!(greyed(&mut harness, "main"), (Some(true), true));
    assert_eq!(greyed(&mut harness, "panelled"), (Some(false), false));
}
