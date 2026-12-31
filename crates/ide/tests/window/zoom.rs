//! The slider in the menu of the zoom, `100 %` in the toolbar, and the zoom at which a function opens (#1035; ide.md 2 and 3,
//! notation 7). What is expected is worked out by hand from those sections.

use egui::accesskit::Role;
use egui_kittest::kittest::NodeT as _;

use super::*;

/// `Fit` in the menu, its key after it: the button of the toolbar is `Fit` alone.
const FIT: &str = "Fit Ctrl+0";

fn viewport(harness: &Harness<'_, State>, function: &str) -> (f32, egui::Vec2) {
    harness.state().ide.viewport(function).unwrap()
}

/// The size of the canvas of `function`.
fn canvas_of(harness: &Harness<'_, State>, function: &str) -> egui::Vec2 {
    harness.get_by_label(&format!("Diagram of {function}")).rect().size()
}

/// The primary button pressed, moved while held or released at `at`, and the frame that reads it.
fn pointer(harness: &mut Harness<'_, State>, at: egui::Pos2, pressed: Option<bool>) {
    let events = &mut harness.input_mut().events;
    events.push(egui::Event::PointerMoved(at));
    if let Some(pressed) = pressed {
        events.push(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
    }
    steps(harness, 1);
}

fn slider<'a>(harness: &'a Harness<'_, State>) -> egui_kittest::Node<'a> {
    harness.get(By::new().role(Role::Slider).label("Zoom"))
}

/// Ide.md 2: each entry stands beside its mark, each doubling has the same length, from 5 % at the bottom to 400 % at the top. A
/// drag zooms at once around the centre of the view, sticks to 100 % within 4 points of its mark and to no other, and leaves the
/// menu open and the bar whole; so does a key, and nothing goes to the session.
#[test]
fn a_drag_of_the_slider_zooms_at_once_and_leaves_the_menu_open() {
    let themes: &[&str] = if std::env::var_os("LABCRAFT_IDE_SHOT").is_some() { &["light", "dark"] } else { &["light"] };
    for theme in themes {
        let mut harness = harness_with(fake(), prefs_with("appearance.theme", json!(theme)));
        let canvas = canvas_of(&harness, "main");
        let centre = |harness: &Harness<'_, State>| {
            let (zoom, origin) = viewport(harness, "main");
            origin + canvas / (2.0 * zoom)
        };
        let (kept, steps_before) = (centre(&harness), harness.state().host.session.borrow().steps_done().count());
        let shown = |harness: &Harness<'_, State>| format!("{:.0} %", viewport(harness, "main").0 * 100.0);
        harness.get_by_label(&shown(&harness)).click();
        steps(&mut harness, 3);
        shot(&mut harness, &format!("zoom-slider-{theme}"));

        let height = |entry: &str| menu_entry(&harness, entry).rect().center().y;
        let [double, whole, half] = ["200 %", "100 %", "50 %"].map(height);
        let doubling = whole - double;
        assert!(doubling > 0.0, "{double}, {whole}");
        for (entry, zoom) in [("400 %", 4.0_f32), ("50 %", 0.5), ("25 %", 0.25), ("10 %", 0.1)] {
            let wanted = whole - doubling * zoom.log2();
            assert!((height(entry) - wanted).abs() < 1.0, "{entry} at {}, not {wanted}", height(entry));
        }
        let rail = slider(&harness).rect();
        assert!(rail.right() <= menu_entry(&harness, "200 %").rect().left() && rail.bottom() < menu_entry(&harness, FIT).rect().top());
        let at = |y: f32| egui::pos2(rail.center().x, y);

        pointer(&mut harness, at(double), Some(true));
        // The zoom under a point, away from the marks.
        let under = |y: f32| ((whole - y) / doubling).exp2();
        for (y, wanted, exact) in [
            (double, 2.0, true),
            (whole + 3.0, 1.0, true),
            (whole + 6.0, under(whole + 6.0), false),
            (whole - 3.0, 1.0, true),
            (whole - 6.0, under(whole - 6.0), false),
            (half + 3.0, under(half + 3.0), false),
            (rail.bottom() + 40.0, 0.05, true),
            (rail.top() - 40.0, 4.0, true),
            (half, 0.5, true),
        ] {
            pointer(&mut harness, at(y), None);
            assert!(harness.query_by_label("Types in colour").is_some(), "the rest of the bar is drawn while the slider moves");
            steps(&mut harness, 3);
            let (zoom, _) = viewport(&harness, "main");
            assert!((zoom / wanted).log2().abs() * doubling < 1.5, "{zoom}, not {wanted}");
            assert!(if exact { zoom == wanted } else { zoom != 1.0 && zoom != 0.5 }, "{zoom}, not {wanted}");
            assert!((centre(&harness) - kept).length() < 0.1, "at {zoom}: {:?}, not {kept:?}", centre(&harness));
            menu_entry(&harness, FIT);
            assert_eq!(slider(&harness).accesskit_node().value(), Some(shown(&harness)), "what a screen reader says");
            assert!(harness.query_all_by_label(&shown(&harness)).count() >= 1, "the bar says {}", shown(&harness));
        }
        pointer(&mut harness, at(half), Some(false));
        steps(&mut harness, 3);
        // Let go near the mark, it stays there.
        for y in [whole + 3.0, whole - 3.0] {
            pointer(&mut harness, at(half), Some(true));
            pointer(&mut harness, at(y), None);
            pointer(&mut harness, at(y), Some(false));
            steps(&mut harness, 3);
            assert_eq!(viewport(&harness, "main").0, 1.0, "let go {} points from the mark", y - whole);
        }

        slider(&harness).focus();
        steps(&mut harness, 2);
        for (key, more) in [(Key::ArrowUp, true), (Key::ArrowDown, false)] {
            let (before, _) = viewport(&harness, "main");
            harness.key_press(key);
            steps(&mut harness, 3);
            let (after, _) = viewport(&harness, "main");
            assert!((after > before) == more && after != before, "{key:?}: {before} then {after}");
        }
        // An entry closes the menu.
        menu_entry(&harness, FIT).click();
        steps(&mut harness, 3);
        assert!(harness.query(By::new().role(Role::Slider).label("Zoom")).is_none());
        assert_eq!(harness.state().host.session.borrow().steps_done().count(), steps_before);
        assert_eq!(harness.state().host.memory.get("/p/main.lcf").as_deref(), Some(MAIN.as_bytes()));
    }
}

/// Ide.md 3: `100 %` in the toolbar is `Actual size`, around the centre of the view.
#[test]
fn the_toolbar_has_the_actual_size() {
    let mut harness = harness(fake());
    harness.state_mut().ide.shown_canvas("main").unwrap().0.zoom_to(0.5);
    steps(&mut harness, 3);
    let canvas = canvas_of(&harness, "main");
    let (zoom, origin) = viewport(&harness, "main");
    assert_eq!(zoom, 0.5);
    harness.get_by_label("Actual size").click();
    steps(&mut harness, 3);
    let after = viewport(&harness, "main");
    assert_eq!(after.0, 1.0);
    assert!((after.1 + canvas / 2.0 - origin - canvas).length() < 0.01, "{after:?}");
}

/// Notation 7: a function whose whole holds at 75 % or more opens whole; a larger one at 100 %, from its left edge, its inputs in
/// view, and `Fit` then shows it whole. The zoom of the whole is the least of the two ratios of the canvas to the drawing.
#[test]
fn a_function_opens_whole_or_at_a_zoom_that_reads() {
    let chain = |calls: usize| {
        let mut text = format!("labcraft 1\n\nuse core\n\nfn chain{calls}(x: f64) -> (y: f64) {{\n");
        for call in 1..calls {
            let last = if call == 1 { "x".to_owned() } else { format!("s{}", call - 1) };
            text.push_str(&format!("    s{call} = core.neg({last})\n"));
        }
        text + &format!("    y = core.neg(s{})\n}}\n", calls - 1)
    };
    let files: Vec<(String, String)> = (4..40).map(|calls| (format!("/p/chain{calls}.lcf"), chain(calls))).collect();
    let files: Vec<(&str, &str)> = files.iter().map(|(path, text)| (path.as_str(), text.as_str())).collect();
    let mut harness = harness(fake_with(&files));
    // What opens `chain{calls}`, and the zoom at which its whole holds.
    let open = |harness: &mut Harness<'_, State>, calls: usize| {
        let name = format!("chain{calls}");
        harness.state().host.send("view.show_function", json!({ "function": name })).take().unwrap().unwrap();
        steps(harness, 6);
        let canvas = canvas_of(harness, &name);
        let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
        let (width, height) = (drawing.width as f32 / 100.0, drawing.height as f32 / 100.0);
        (name, (canvas.x / width).min(canvas.y / height))
    };
    // The first that does not hold at 100 %: each call adds less than a quarter to the width of four.
    let (smaller, whole) = (4..40).map(|calls| open(&mut harness, calls)).find(|(_, whole)| *whole < 1.0).unwrap();
    assert!(whole >= 0.75, "{whole}");
    assert!((viewport(&harness, &smaller).0 - whole).abs() < 0.001, "{:?}, not {whole}", viewport(&harness, &smaller));

    let (larger, whole) = open(&mut harness, 39);
    assert!(whole < 0.5, "{whole}");
    let (zoom, origin) = viewport(&harness, &larger);
    assert_eq!((zoom, origin.x), (1.0, 0.0));
    let canvas = canvas_of(&harness, &larger);
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let input = drawing.ports.iter().find(|port| port.placed.is_none() && port.caption == "x").unwrap();
    let input = egui::vec2(input.x as f32, input.y as f32) / 100.0;
    assert!(egui::Rect::from_min_size(origin.to_pos2(), canvas).contains(input.to_pos2()), "{input:?} from {origin:?}");
    harness.get_by_label("Fit").click();
    steps(&mut harness, 3);
    assert!((viewport(&harness, &larger).0 - whole).abs() < 0.001, "`Fit` shows it whole");
}
