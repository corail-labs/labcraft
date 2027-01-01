//! The gestures and the results of the help pages of `docs/help/` (ide.md 10), with the mouse and the keyboard, on the names and
//! the values that the pages give: a name that the window or a page no longer has fails here. Not followed: the sentences
//! between them, the install, the dialog of `New project…`, `The examples`, whose copy `apps/labcraft` tests, and the zoom.
//! The results are worked out by hand: 12 V × 1.5 A = 18 W, under 25 W; 24 V × 1.5 A = 36 W, over it. The flight is that of
//! `examples/projectile.lcf` with no drag, in steps of 10 ms: the ball is on the ground after 2 × 20 / 9.81 = 4.08 s, so at the
//! 409th step, 4.09 s; it went 4.09 × 20 = 81.80 m, or 4.09 × 30 = 122.70 m, and rose to about 20² / (2 × 9.81) = 20.4 m.

use egui::accesskit::Role;
use egui_kittest::kittest::NodeT as _;
use labcraft_ide::catalog::HELP_PAGES;

use super::constants::double_click;
use super::*;

const INSTALL: &str = include_str!("../../../../docs/help/1-install-and-run-an-example.md");
const DRAW: &str = include_str!("../../../../docs/help/2-draw-your-first-program.md");
const PANEL: &str = include_str!("../../../../docs/help/3-give-it-a-panel.md");
/// The program of the second page, as it links it.
const LOAD_POWER: &str = include_str!("../../../../docs/help/load_power.lcf");
const FILE: &str = "/p/load_power.lcf";

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A name or a text to type, which `page` gives as code.
fn said<'a>(page: &str, text: &'a str) -> &'a str {
    let page = page.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(page.contains(&format!("`{text}`")), "the page does not say `{text}`");
    text
}

/// The folder is checked again, as the app does when a file changes, and the window draws what came. Twice: what the first
/// check gives is on the canvas at the next one, as after two passes of the session of the app.
fn settle(harness: &mut Harness<'_, State>) {
    for _ in 0..2 {
        harness.state().host.session.borrow_mut().files_changed();
        harness.state().host.session.borrow_mut().execute("library.check", &json!({})).unwrap();
        steps(harness, 5);
    }
}

/// The element of the canvas whose name starts with `start`.
fn on_canvas(harness: &Harness<'_, State>, start: &str) -> egui::Rect {
    let is_it = |node: &egui_kittest::Node<'_>| {
        let node = node.accesskit_node();
        node.role() == Role::ListBoxOption && node.label().is_some_and(|label| label.starts_with(start))
    };
    harness.query_all_by_label_contains(start).find(is_it).unwrap_or_else(|| panic!("no `{start}` on the canvas")).rect()
}

fn choose(harness: &mut Harness<'_, State>, name: &str) {
    let at = menu_entry(harness, name).rect();
    click_at(harness, egui::pos2(at.min.x + 12.0, at.center().y), Modifiers::NONE);
    settle(harness);
}

fn wire(harness: &mut Harness<'_, State>, from: &str, to: &str) {
    let (from, to) = (on_canvas(harness, from).center(), on_canvas(harness, to).center());
    drag_from(harness, from, to);
    settle(harness);
}

/// A right click on the empty canvas at `at`, then the name of a function and Enter.
fn insert(harness: &mut Harness<'_, State>, at: egui::Pos2, name: &str) {
    right_click(harness, at);
    type_then_enter(harness, name);
    settle(harness);
}

/// `Make an output of the function` on the output of `node`, then its name: `result`, `right` points left of its dot at 100 %.
fn make_output(harness: &mut Harness<'_, State>, node: &str, right: f32, name: &str) {
    let at = on_canvas(harness, &format!("output result of {node}")).center();
    right_click(harness, at);
    choose(harness, said(DRAW, "Make an output of the function"));
    // The whole drawing in view, as the page says.
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Num0);
    steps(harness, 30);
    let dot = on_canvas(harness, "output result, ");
    double_click(harness, dot.center() - egui::vec2(right, 0.0) * dot.width() / 16.0);
    type_then_enter(harness, said(DRAW, name));
    settle(harness);
}

/// Steps the window until it shows `text`, at the end of a run.
fn wait_for(harness: &mut Harness<'_, State>, text: &str) {
    for _ in 0..500 {
        steps(harness, 1);
        if harness.query_all_by(|node| node.value().is_some_and(|value| value.contains(text))).next().is_some() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let ended: Vec<_> = harness.query_all_by(|node| node.value().is_some_and(|value| value.starts_with("Ended"))).map(|node| node.value()).collect();
    panic!("the run did not give `{text}`: {ended:?}");
}

/// What is named `label` in the operator window, which is at the left, over the window of the project.
fn in_operator(harness: &Harness<'_, State>, label: &str) -> egui::Rect {
    let area = harness.get_by_label_contains(": operator").rect();
    let mut found = harness.query_all_by_label(label).map(|node| node.rect()).filter(|rect| rect.top() > area.top() && rect.left() < 290.0);
    found.next_back().unwrap_or_else(|| panic!("no `{label}` in the operator window"))
}

fn run_as_operator(harness: &mut Harness<'_, State>, function: &str) {
    let at = in_operator(harness, &format!("Run {function}")).center();
    click_at(harness, at, Modifiers::NONE);
}

fn set_as_operator(harness: &mut Harness<'_, State>, control: &str, value: &str) {
    let at = in_operator(harness, control).center();
    click_at(harness, at, Modifiers::NONE);
    type_then_enter(harness, value);
}

/// A session as the desktop app starts it: its runs keep the text of their outputs, on the clock of the computer, since the window
/// runs in real time unless the user says otherwise.
#[expect(clippy::disallowed_methods, reason = "a native test, never built for WASM, where the clock traps")]
fn project(files: &[(&str, &str)], shown: &str) -> Harness<'static, State> {
    let host = fake_on(files, Arc::new(Real(std::time::Instant::now())));
    host.session.borrow_mut().keep_texts();
    host.send("view.show_function", json!({ "function": shown })).take().unwrap().unwrap();
    let mut harness = harness(host);
    settle(&mut harness);
    harness
}

/// A text without its section `layout`.
fn program(text: &str) -> &str {
    text.split("\nlayout {").next().unwrap_or_default()
}

/// Each page is a file of `docs/help/`, whose title is the name of its command.
#[test]
fn each_help_page_has_the_title_of_its_command() {
    for page in HELP_PAGES {
        let text = std::fs::read_to_string(repository().join("docs/help").join(page.file)).unwrap();
        assert_eq!(text.lines().next(), Some(format!("# {}", labcraft_ide::table::name(page.command)).as_str()));
    }
}

#[test]
fn the_first_page_runs_the_projectile() {
    let example = |file: &str| std::fs::read_to_string(repository().join("examples").join(file)).unwrap();
    let (projectile, path) = (example("projectile.lcf"), example("Path.lct"));
    let mut harness = project(&[("/p/projectile.lcf", &projectile), ("/p/Path.lct", &path)], said(INSTALL, "projectile"));
    // Step 4.
    for said in ["about 4.1 s", "about 82 m", "about 20 m"] {
        assert!(INSTALL.contains(said), "{said}");
    }
    harness.key_press(Key::F5);
    wait_for(&mut harness, "range = 81.8");
    for text in ["Ended", "flight_time = 4.0", "apex = 20."] {
        said(INSTALL, text.split(" = ").next().unwrap_or_default());
        assert!(harness.query_all_by(|node| node.value().is_some_and(|value| value.contains(text))).next().is_some(), "{text}");
    }
    // Step 5.
    menus::open(&mut harness, &[said(INSTALL, "View"), said(INSTALL, "Operator window")]);
    settle(&mut harness);
    run_as_operator(&mut harness, "projectile");
    wait_for(&mut harness, "81.80 m");
    shot(&mut harness, "help-1-operator");
    set_as_operator(&mut harness, said(INSTALL, "vx0"), said(INSTALL, "30"));
    run_as_operator(&mut harness, "projectile");
    assert!(INSTALL.contains("122.70 m"));
    wait_for(&mut harness, "122.70 m");
    shot(&mut harness, "help-1-faster");
}

#[test]
fn the_second_page_draws_load_power_and_the_third_gives_it_its_panel() {
    // Step 1: `New project…` makes this function, and shows it.
    said(DRAW, "New project…");
    let mut harness = project(&[("/p/main.lcf", "labcraft 1\n\nfn main() -> () {}\n")], "main");
    let at = with_role(&harness, "New function, type or library", Role::Button).expect("the + of `Project`").rect().center();
    click_at(&mut harness, at, Modifiers::NONE);
    let at = harness.query_all_by_label_contains(said(DRAW, "New function…")).next().expect("its menu").rect().center();
    click_at(&mut harness, at, Modifiers::NONE);
    type_then_enter(&mut harness, said(DRAW, "load_power"));
    settle(&mut harness);
    // Step 2.
    for typed in ["voltage = 12 V", "current = 1.5 A", "limit = 25 W"] {
        // In a window this low, the field is under the help: the page says to scroll to it.
        assert!(DRAW.contains("(scroll down to it if it"));
        let over = harness.get_by_label("Height of Help").rect().center() - egui::vec2(0.0, 60.0);
        harness.input_mut().events.extend([
            egui::Event::PointerMoved(over),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -60.0),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                modifiers: Modifiers::NONE,
            },
        ]);
        steps(&mut harness, 20);
        let field = harness.get_by_role_and_label(Role::TextInput, said(DRAW, "Add input")).rect().center();
        click_at(&mut harness, field, Modifiers::NONE);
        type_then_enter(&mut harness, said(DRAW, typed));
        harness.key_press(Key::Enter);
        steps(&mut harness, 4);
        settle(&mut harness);
    }
    // Step 3: just to the right of the frame, 160 wide at 100 %.
    let limit = on_canvas(&harness, "input limit").center();
    insert(&mut harness, limit + egui::vec2(193.0, 0.0), said(DRAW, "mul"));
    shot(&mut harness, "help-2-mul");
    // Step 4.
    wire(&mut harness, "input voltage", "input a of product");
    wire(&mut harness, "input current", "input b of product");
    // Step 5: the name of a number is left of its unit, `[W]`: `result` runs from 64 to 28 left of the terminal inside.
    make_output(&mut harness, "product", 46.0, "power");
    // Step 6.
    let node = on_canvas(&harness, "power, core.mul");
    insert(&mut harness, node.right_bottom() + egui::vec2(60.0, 30.0), said(DRAW, "le"));
    wire(&mut harness, "output result of power", "input a of le");
    wire(&mut harness, "input limit", "input b of le");
    make_output(&mut harness, "le", 30.0, "ok");
    shot(&mut harness, "help-2-drawn");
    assert_eq!(program(&text_of(&harness, FILE)), program(LOAD_POWER).replace("\r\n", "\n"));
    // Step 7.
    harness.key_press(Key::F5);
    assert!(DRAW.replace("\r\n", "\n").contains("power = 18.0 W\nok = true"));
    wait_for(&mut harness, "power = 18.0 W\nok = true");
    // Try this.
    let voltage = on_canvas(&harness, "input voltage");
    said(DRAW, "12 V");
    // Its default is outside: its box runs from 61 to 27 left of the terminal inside.
    double_click(&mut harness, voltage.center() - egui::vec2(44.0, 0.0) * voltage.width() / 16.0);
    type_then_enter(&mut harness, said(DRAW, "24 V"));
    settle(&mut harness);
    harness.key_press(Key::F5);
    wait_for(&mut harness, "power = 36.0 W\nok = false");
    shot(&mut harness, "help-2-24");
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    settle(&mut harness);
    assert_eq!(program(&text_of(&harness, FILE)), program(LOAD_POWER).replace("\r\n", "\n"));

    // The third page, step 1.
    for name in ["voltage", "current", "limit", "power", "ok"] {
        let edge = if matches!(name, "power" | "ok") { "output" } else { "input" };
        let at = on_canvas(&harness, &format!("{edge} {}, ", said(PANEL, name))).center();
        right_click(&mut harness, at);
        choose(&mut harness, said(PANEL, "Add to the front panel"));
        assert!(harness.query_by_label_contains("Added to the front panel").is_some(), "the status bar says it");
    }
    let text = text_of(&harness, FILE);
    for line in ["control voltage: numeric", "control current: numeric", "control limit: numeric", "indicator power: numeric", "indicator ok: led"] {
        assert!(text.contains(line), "{line}: {text}");
    }
    // Step 2.
    click_role(&mut harness, said(PANEL, "Panel"), Role::Button);
    settle(&mut harness);
    shot(&mut harness, "help-3-panel");
    // Step 3: dragged, an element has its place in `layout`.
    let power = harness.query_all_by(|node| node.label().as_deref() == Some("power") && node.role() == Role::Label);
    let power = power.map(|node| node.rect().center()).next().expect("the indicator on the panel");
    drag_from(&mut harness, power, power + egui::vec2(200.0, -120.0));
    settle(&mut harness);
    assert!(text_of(&harness, FILE).contains("element power at ("), "{}", text_of(&harness, FILE));
    // Step 4.
    assert!(PANEL.contains("18.0 W") && PANEL.contains("36.0 W, over the limit of 25 W"));
    menus::open(&mut harness, &[said(PANEL, "View"), said(PANEL, "Operator window")]);
    settle(&mut harness);
    run_as_operator(&mut harness, "load_power");
    wait_for(&mut harness, "18.0 W");
    // Step 5.
    set_as_operator(&mut harness, "voltage", said(PANEL, "24"));
    run_as_operator(&mut harness, "load_power");
    wait_for(&mut harness, "power = 36.0 W\nok = false");
    shot(&mut harness, "help-3-operator");
    // The value of the operator is not written in the program.
    assert!(text_of(&harness, FILE).contains("voltage: f64[V] = 12 V"));
}
