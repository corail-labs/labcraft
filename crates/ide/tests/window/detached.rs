//! A detached window of the system and its status bar (ide.md 9, "Around a detached window"; scenario 7 of
//! `docs/acceptance-0.9.0.md`, item 1). What is expected is written by hand from ide.md 2 and 9.
//!
//! egui_kittest has one window: [`open_windows`] draws the others, each in a pass inside that of the window of the project, as
//! eframe does. They exist with the feature `native-windows` alone, which the desktop app turns on, and with it the tests of
//! the whole workspace.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

use egui::accesskit::{self, Live, Role};
use egui::{Event, PointerButton, Pos2, Rect, ViewportCommand, ViewportId, ViewportInfo};

use super::messages::{announced, in_bar, said_by};
use super::*;

/// An element of a window, as the readers of the screen have it.
pub(super) struct Element {
    pub(super) role: Role,
    pub(super) text: Option<String>,
    announced: bool,
    /// It has the keyboard.
    pub(super) keyed: bool,
    /// Where it is in its window.
    pub(super) rect: Rect,
}

/// The elements of a pass, each where its parents move it (the canvas has a view of its own).
fn elements(update: accesskit::TreeUpdate) -> Vec<Element> {
    let keyed = update.focus;
    let root = update.tree.map(|tree| tree.root);
    let nodes: BTreeMap<accesskit::NodeId, accesskit::Node> = update.nodes.into_iter().collect();
    let mut found = Vec::new();
    let mut next: Vec<(accesskit::NodeId, accesskit::Affine)> = root.map(|root| (root, accesskit::Affine::IDENTITY)).into_iter().collect();
    while let Some((id, outer)) = next.pop() {
        let Some(node) = nodes.get(&id) else { continue };
        let moved = node.transform().map_or(outer, |own| outer * *own);
        next.extend(node.children().iter().map(|child| (*child, moved)));
        let bounds = moved.transform_rect_bbox(node.bounds().unwrap_or_default());
        // AccessKit keeps the text of a label in its value.
        let text = if node.role() == Role::Label { node.value() } else { node.label() };
        found.push(Element {
            role: node.role(),
            text: text.map(str::to_owned),
            announced: node.live() == Some(Live::Polite),
            keyed: id == keyed,
            rect: Rect::from_min_max(egui::pos2(bounds.x0 as f32, bounds.y0 as f32), egui::pos2(bounds.x1 as f32, bounds.y1 as f32)),
        });
    }
    found
}

/// A window of the system: what its next pass is given, and what the last one gave.
#[derive(Default)]
pub(super) struct Child {
    pub(super) id: Option<ViewportId>,
    pub(super) events: Vec<Event>,
    pub(super) elements: Vec<Element>,
    /// Where it asked to open, and its size when the user cannot change it.
    pub(super) at: Option<Pos2>,
    pub(super) fixed: Option<egui::Vec2>,
    /// Where the mark of its bar was in each of its passes: the window of the project may draw it more than once in a frame.
    marks: Vec<Rect>,
}

thread_local! {
    /// The windows of the system, by their title: the function that each shows.
    pub(super) static CHILDREN: RefCell<BTreeMap<String, Child>> = const { RefCell::new(BTreeMap::new()) };
    /// The title of the window that has the focus: none, the window of the project.
    pub(super) static FOCUSED: RefCell<Option<String>> = const { RefCell::new(None) };
    /// What the passes of the windows of the system took out of the context to ask of the system: the pass of any window takes
    /// what was asked for all of them before it.
    pub(super) static ASKED: RefCell<Vec<(ViewportId, ViewportCommand)>> = const { RefCell::new(Vec::new()) };
    /// Where the system says a window is, by its title, when a test puts one elsewhere than the others.
    pub(super) static PLACES: RefCell<BTreeMap<String, Pos2>> = const { RefCell::new(BTreeMap::new()) };
    /// The scale of the screen where the windows of the system are.
    pub(super) static SCALE: Cell<f32> = const { Cell::new(1.0) };
    /// Whether the windows of the system are minimized.
    pub(super) static MINIMIZED: Cell<bool> = const { Cell::new(false) };
    /// The title of the window that the system asks to close.
    pub(super) static CLOSES: RefCell<Option<String>> = const { RefCell::new(None) };
    /// How wide the windows of the system are.
    static WIDTH: Cell<f32> = const { Cell::new(SIZE.x) };
}

/// The two toggles of the toolbar of a detached window.
pub(super) const PALETTE: &str = "Palette in this window";
pub(super) const INSPECTOR: &str = "Inspector in this window";

const SIZE: egui::Vec2 = egui::vec2(900.0, 600.0);

fn size_of(title: &str) -> egui::Vec2 {
    let fixed = CHILDREN.with_borrow(|children| children.get(title).and_then(|child| child.fixed));
    fixed.unwrap_or(egui::vec2(WIDTH.get(), SIZE.y))
}

/// What the system says of the window of this title.
fn info_of(title: &str) -> ViewportInfo {
    let at = PLACES.with_borrow(|places| places.get(title).copied()).unwrap_or(egui::pos2(100.0, 100.0));
    let place = Rect::from_min_size(at, size_of(title));
    ViewportInfo {
        parent: Some(ViewportId::ROOT),
        inner_rect: Some(place),
        outer_rect: Some(place),
        native_pixels_per_point: Some(SCALE.get()),
        minimized: Some(MINIMIZED.get()),
        focused: Some(FOCUSED.with_borrow(|focused| focused.as_deref() == Some(title))),
        events: CLOSES.with_borrow(|closes| closes.as_deref() == Some(title)).then_some(egui::ViewportEvent::Close).into_iter().collect(),
        ..ViewportInfo::default()
    }
}

/// The system tells the window of the project of every window, as eframe does ([`tell`]), then two frames.
pub(super) fn told(harness: &mut Harness<'_, State>) {
    tell(harness);
    steps(harness, 2);
}

pub(super) fn tell(harness: &mut Harness<'_, State>) {
    let focused = FOCUSED.with_borrow(Option::is_none);
    let viewports = &mut harness.input_mut().viewports;
    viewports.entry(ViewportId::ROOT).or_default().focused = Some(focused);
    CHILDREN.with_borrow(|children| viewports.extend(children.iter().filter_map(|(title, child)| Some((child.id?, info_of(title))))));
}

/// The passes of the windows of the system, on this thread.
pub(super) fn open_windows(ctx: &egui::Context) {
    ctx.set_embed_viewports(false);
    egui::Context::set_immediate_viewport_renderer(|ctx, viewport| {
        let title = viewport.builder.title.clone().unwrap_or_default();
        let id = viewport.ids.this;
        let mut draw = viewport.viewport_ui_cb;
        let events = CHILDREN.with_borrow_mut(|children| {
            let child = children.entry(title.clone()).or_default();
            child.id = Some(id);
            child.at = viewport.builder.position.or(child.at);
            child.fixed = viewport.builder.max_inner_size.filter(|most| Some(*most) == viewport.builder.min_inner_size);
            std::mem::take(&mut child.events)
        });
        let mut input = egui::RawInput {
            viewport_id: id,
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size_of(&title))),
            time: Some(ctx.input(|input| input.time)),
            events,
            ..egui::RawInput::default()
        };
        input.viewports.insert(id, info_of(&title));
        let mut output = ctx.run_ui(input, |ui| draw(ui));
        // Nothing here is painted.
        output.textures_delta.clear();
        let asked = output.viewport_output.into_iter().flat_map(|(id, output)| output.commands.into_iter().map(move |command| (id, command)));
        ASKED.with_borrow_mut(|commands| commands.extend(asked));
        let drawn = output.platform_output.accesskit_update.take().map(elements).unwrap_or_default();
        CHILDREN.with_borrow_mut(|children| {
            let child = children.entry(title).or_default();
            child.marks.extend(drawn.iter().find(|element| element.text.as_deref() == Some("labcraft logo")).map(|mark| mark.rect));
            child.elements = drawn;
        });
    });
}

/// What `read` finds in the elements of the window of `function`.
pub(super) fn in_window<R>(function: &str, read: impl FnOnce(&[Element]) -> R) -> R {
    CHILDREN.with_borrow(|children| read(&children.get(function).unwrap_or_else(|| panic!("no window of {function}")).elements))
}

/// The texts of the status bar of the window of `function`, the hidden ones left out.
pub(super) fn bar_of(function: &str) -> Vec<String> {
    in_window(function, |elements| {
        let shown = elements.iter().filter(|element| in_bar(element.rect, SIZE.y));
        shown.filter_map(|element| element.text.clone()).collect()
    })
}

/// The same, of the window of the project.
pub(super) fn bar_of_project(harness: &Harness<'_, State>) -> Vec<String> {
    let bottom = harness.ctx.content_rect().bottom();
    let drawn = harness.query_all(By::new().predicate(|node| node.raw_bounds().is_some()));
    drawn.filter(|node| in_bar(node.rect(), bottom)).filter_map(|node| said_by(&node)).collect()
}

/// What the status bar of the window of `function` announces to the readers of the screen, hidden or not.
fn announced_in(function: &str) -> Vec<String> {
    in_window(function, |elements| {
        let live = elements.iter().filter(|element| element.announced);
        live.filter_map(|element| element.text.clone()).filter(|text| !text.is_empty()).collect()
    })
}

fn announced_in_project(harness: &Harness<'_, State>) -> usize {
    announced(harness).len()
}

/// The user goes to the window of `function`, or to that of the project.
pub(super) fn focus(harness: &mut Harness<'_, State>, function: Option<&str>) {
    FOCUSED.with_borrow_mut(|focused| *focused = function.map(str::to_owned));
    told(harness);
}

/// `event` in the window of `function`, and a frame.
pub(super) fn send(harness: &mut Harness<'_, State>, function: &str, event: Event) {
    CHILDREN.with_borrow_mut(|children| children.get_mut(function).unwrap().events.push(event));
    steps(harness, 1);
}

fn press(harness: &mut Harness<'_, State>, function: &str, at: Pos2, pressed: bool) {
    send(harness, function, Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
}

pub(super) fn click_in(harness: &mut Harness<'_, State>, function: &str, at: Pos2) {
    send(harness, function, Event::PointerMoved(at));
    press(harness, function, at, true);
    press(harness, function, at, false);
    steps(harness, 2);
}

/// Where the first element shown that `wanted` takes is in the window of `function`.
pub(super) fn element_in(function: &str, wanted: impl Fn(&Element) -> bool) -> Rect {
    in_window(function, |elements| {
        let found = elements.iter().find(|element| element.rect.width() > 0.0 && wanted(element));
        found.unwrap_or_else(|| panic!("no such element in the window of {function}")).rect
    })
}

/// Where the element that says `text` is in the window of `function`.
pub(super) fn place_in(function: &str, text: &str) -> Pos2 {
    element_in(function, |element| element.text.as_deref() == Some(text)).center()
}

/// `main` and `helper`, each with a `string` and an `f64`, the tab of `helper` in a window of its own, which has the focus.
pub(super) fn detached() -> Harness<'static, State> {
    let mixed = |name: &str| {
        format!(
            "labcraft 1\n\nuse core\n\nfn {name}(x: f64 = 2.0, s: string = \"a\") -> (y: f64, t: string) {{\n    y = core.add(x, 1.0)\n    t = s\n}}\n"
        )
    };
    let (main, helper) = (mixed("main"), mixed("helper"));
    let host = fake_with(&[("/p/main.lcf", main.as_str()), ("/p/helper.lcf", helper.as_str())]);
    let mut harness = harness_with(host, prefs_with(labcraft_engine::settings::REAL_TIME, json!(false)));
    open_windows(&harness.ctx);
    run_in_palette(&mut harness, "view.show_function {\"function\": \"helper\"}");
    run_in_palette(&mut harness, "view.detach {\"function\": \"helper\"}");
    steps(&mut harness, 4);
    focus(&mut harness, Some("helper"));
    harness
}

/// F1 in a detached window: its own help, under its own `Inspector`, which shows with it; the window of the project stays as it is
/// (ide.md 9). F1 again gives the keyboard back.
#[test]
fn f1_in_a_detached_window_shows_its_own_help() {
    let mut harness = detached();
    harness.state().host.session.borrow_mut().execute("view.select", &json!({ "function": "helper", "nodes": ["y"] })).unwrap();
    harness.state_mut().ide.ask("ide.detached_inspector");
    steps(&mut harness, 4);
    let has = |text: &str| in_window("helper", |elements| elements.iter().any(|element| element.text.as_deref() == Some(text)));
    assert!(!has("Help core.add"), "CONTROL: its Inspector is not shown");
    let f1 = |harness: &mut Harness<'_, State>| {
        for pressed in [true, false] {
            let key = Event::Key { key: Key::F1, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
            send(harness, "helper", key);
        }
        steps(harness, 4);
    };
    f1(&mut harness);
    assert!(has("Help core.add") && has("The block of core.add"));
    let keyed = || in_window("helper", |elements| elements.iter().any(|element| element.keyed && element.text.as_deref() == Some("Help core.add")));
    assert!(keyed());
    f1(&mut harness);
    assert!(!keyed());
    assert!(has("The block of core.add"), "it stays shown");
}

/// A size typed in the view `Block` of a detached window, with another one open, stays there from pass to pass: each pass of the
/// window of the project draws every window (architecture 12.7). Enter writes it.
#[test]
fn a_size_typed_in_a_detached_window_stays_until_it_is_entered() {
    let mut harness = detached();
    harness.state().host.session.borrow_mut().execute("view.detach", &json!({ "function": "main" })).unwrap();
    harness.state().host.session.borrow_mut().execute("view.set_view", &json!({ "function": "helper", "view": "block" })).unwrap();
    steps(&mut harness, 4);
    focus(&mut harness, Some("helper"));
    let label = element_in("helper", |element| element.text.as_deref() == Some("Top"));
    let beside = |rect: Rect| rect.left() > label.right() && rect.y_range().contains(label.center().y);
    let top = element_in("helper", |element| element.role == Role::SpinButton && beside(element.rect)).center();
    click_in(&mut harness, "helper", top);
    send(&mut harness, "helper", Event::Text("7".to_owned()));
    steps(&mut harness, 12);
    let gesture = |harness: &Harness<'_, State>| harness.state().host.session.borrow().gesture();
    assert_eq!(gesture(&harness), Some(labcraft_engine::Gesture::Field), "held");
    assert!(!text_of(&harness, "/p/helper.lcf").contains("top"));
    let enter = |pressed| Event::Key { key: Key::Enter, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
    send(&mut harness, "helper", enter(true));
    send(&mut harness, "helper", enter(false));
    steps(&mut harness, 4);
    assert!(text_of(&harness, "/p/helper.lcf").contains("    top 7\n"), "{}", text_of(&harness, "/p/helper.lcf"));
}

/// The bar of a window keeps its height, and the mark in it its place, each time it is drawn: from the first one, and while the
/// focus goes from one window to another, through no window at all, as the system does it.
#[test]
fn the_mark_in_the_bar_of_a_window_never_moves() {
    let mut harness = detached();
    harness.state().host.session.borrow_mut().execute("view.detach", &json!({ "function": "main" })).unwrap();
    steps(&mut harness, 4);
    for focused in ["none", "main", "none", "helper"] {
        focus(&mut harness, Some(focused));
        steps(&mut harness, 2);
    }
    CHILDREN.with_borrow(|children| {
        assert_eq!(children.keys().collect::<Vec<_>>(), ["helper", "main"]);
        for (title, child) in children {
            assert!(child.marks.len() >= 16, "the mark is in the bar of {title} each time: {:?}", child.marks);
            assert!(child.marks.iter().all(|mark| *mark == child.marks[child.marks.len() - 1]), "{title}: {:?}", child.marks);
            // In the middle of a bar 32 high (ide.md 9).
            assert!((child.marks[0].center().y - 16.0).abs() < 1.0, "{title}: {:?}", child.marks[0]);
        }
    });
}

/// Where the wire of `s` starts and the input `a` of `y`, which takes an `f64`, from the place of the node on the screen.
fn wrong_wire(harness: &Harness<'_, State>, function: &str, node: Rect) -> (Pos2, Pos2) {
    let drawing = harness.state().host.snapshot().view.window_of(function).unwrap().drawing.clone().unwrap();
    let to_screen = screen_around(&drawing, "y", node);
    let at = |name: &str, input: bool| {
        let port = drawing.ports.iter().find(|port| port.name == name && port.input == input).unwrap();
        to_screen(egui::pos2(port.x as f32, port.y as f32) / 100.0)
    };
    (at("s", false), at("y.a", true))
}

/// Whether the window of the project was brought to the front in the last frame, or is in the next ones.
fn to_the_front(harness: &mut Harness<'_, State>) -> bool {
    (0..3).any(|_| {
        let root = harness.output().viewport_output.get(&ViewportId::ROOT);
        let raised = root.is_some_and(|root| root.commands.contains(&ViewportCommand::Focus));
        steps(harness, 1);
        raised
    })
}

/// Whether a text of a status bar is why a `string` does not go to an `f64`.
fn why(bar: &[String]) -> Option<&String> {
    bar.iter().find(|text| text.contains("string") && text.contains("expected"))
}

/// The button at the start of the bar of a detached window has the name of the project, the folder `/p`, and brings its window
/// to the front; `Palette` is before `Inspector` in the toolbar, as the sides that they show.
#[test]
fn the_bar_of_a_detached_window_leads_back_to_the_project() {
    let mut harness = detached();
    assert!(!to_the_front(&mut harness));
    let (back, title) = (place_in("helper", "Bring the window of p to the front"), place_in("helper", "labcraft logo"));
    assert!(title.x < back.x && back.x < SIZE.x / 4.0 && back.y < 32.0, "after the mark, in the bar: {back:?}");
    send(&mut harness, "helper", Event::PointerMoved(back));
    press(&mut harness, "helper", back, true);
    press(&mut harness, "helper", back, false);
    assert!(to_the_front(&mut harness));
    let (palette, inspector) = (place_in("helper", PALETTE), place_in("helper", INSPECTOR));
    assert!(palette.x < inspector.x && palette.y == inspector.y);
}

/// The window of the project comes back when it was minimized.
#[test]
fn the_button_back_restores_the_window_of_the_project() {
    let mut harness = detached();
    harness.input_mut().viewports.entry(ViewportId::ROOT).or_default().minimized = Some(true);
    steps(&mut harness, 2);
    let back = place_in("helper", "Bring the window of p to the front");
    send(&mut harness, "helper", Event::PointerMoved(back));
    press(&mut harness, "helper", back, true);
    press(&mut harness, "helper", back, false);
    let restored = (0..3).any(|_| {
        let root = harness.output().viewport_output.get(&ViewportId::ROOT);
        let restored = root.is_some_and(|root| root.commands.contains(&ViewportCommand::Minimized(false)));
        steps(&mut harness, 1);
        restored
    });
    assert!(restored);
}

/// #477: a wire refused says why in the window where it was drawn, and nowhere else.
#[test]
fn a_wire_refused_says_why_in_its_window_alone() {
    let mut harness = detached();
    let node = element_in("helper", |element| element.role == Role::ListBoxOption && element.text.as_deref() == Some("y, core.add"));
    let (from, to) = wrong_wire(&harness, "helper", node);
    send(&mut harness, "helper", Event::PointerMoved(from));
    press(&mut harness, "helper", from, true);
    for step in 1..=4 {
        send(&mut harness, "helper", Event::PointerMoved(from + (to - from) * (step as f32 / 4.0)));
    }
    press(&mut harness, "helper", to, false);
    steps(&mut harness, 2);
    assert!(why(&bar_of("helper")).is_some(), "{:?}", bar_of("helper"));
    assert_eq!(why(&bar_of_project(&harness)), None);

    // The other way round: a new refusal, in the window of the project.
    focus(&mut harness, None);
    let node = harness.query_all_by_label("y, core.add").next().unwrap().rect();
    let (from, to) = wrong_wire(&harness, "main", node);
    drag(&mut harness, from, to, None);
    assert!(why(&bar_of_project(&harness)).is_some(), "{:?}", bar_of_project(&harness));
    assert_eq!(why(&bar_of("helper")), None);
}

/// A command that the session refuses, asked by a key of the detached window: its answer comes later, and is said there.
#[test]
fn a_command_refused_later_is_said_in_the_window_that_asked_it() {
    let mut harness = detached();
    *harness.state().host.hold.borrow_mut() = Some("history.undo");
    let undo = Event::Key { key: Key::Z, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND };
    send(&mut harness, "helper", Event::ModifiersChanged(Modifiers::COMMAND));
    send(&mut harness, "helper", undo);
    send(&mut harness, "helper", Event::ModifiersChanged(Modifiers::NONE));
    // The user has gone back to the window of the project when it comes.
    focus(&mut harness, None);
    harness.state().host.release();
    steps(&mut harness, 2);
    let said = |bar: Vec<String>| bar.iter().any(|text| text.starts_with("history.undo: "));
    assert!(said(bar_of("helper")), "{:?}", bar_of("helper"));
    assert!(!said(bar_of_project(&harness)));
}

/// The zoom of the detached window is on the right of its bar; its menu, with its slider, and `100 %` of its toolbar change that
/// window alone.
#[test]
fn the_zoom_of_a_detached_window_changes_that_window_alone() {
    let mut harness = detached();
    let zoom = |harness: &Harness<'_, State>, function: &str| harness.state().ide.viewport(function).unwrap().0;
    let of_main = zoom(&harness, "main");
    let segment = format!("{:.0} %", zoom(&harness, "helper") * 100.0);
    let at = place_in("helper", &segment);
    assert!(at.y > SIZE.y - 32.0 && at.x > SIZE.x - 80.0, "at the right of its bar: {at:?}");
    click_in(&mut harness, "helper", at);
    place_in("helper", "Zoom");
    let entry = place_in("helper", "200 %");
    click_in(&mut harness, "helper", entry);
    steps(&mut harness, 4);
    assert_eq!((zoom(&harness, "helper"), zoom(&harness, "main")), (2.0, of_main));
    assert!(bar_of("helper").iter().any(|text| text == "200 %"), "{:?}", bar_of("helper"));
    click_in(&mut harness, "helper", place_in("helper", "Actual size"));
    steps(&mut harness, 4);
    assert_eq!((zoom(&harness, "helper"), zoom(&harness, "main")), (1.0, of_main));
    // What concerns the project or a run stays in the window of the project, for the function where the user works.
    let project = bar_of_project(&harness);
    assert!(project.iter().any(|text| text == "helper.lcf · saved") && project.iter().any(|text| text.starts_with("Types in")), "{project:?}");
    assert!(!bar_of("helper").iter().any(|text| text.contains("saved") || text.starts_with("Types in")), "{:?}", bar_of("helper"));
}

/// The toolbar of a narrow detached window has its last buttons in the menu "…", `Dock` and its two sides among them (#1436).
#[test]
fn a_narrow_detached_window_has_the_menu_of_its_toolbar() {
    let mut harness = detached();
    let has = |text: &str| in_window("helper", |elements| elements.iter().any(|element| element.text.as_deref() == Some(text)));
    assert!(!has("More buttons") && has("Dock") && has(INSPECTOR), "CONTROL: a wide one has them in its row");
    WIDTH.set(360.0);
    steps(&mut harness, 4);
    assert!(has("More buttons") && !has("Dock") && !has(INSPECTOR));
    let shows = |harness: &Harness<'_, State>| {
        let host = &harness.state().host;
        harness.state().ide.viewport("helper").is_some() && host.snapshot().view.window_of("helper").is_some()
    };
    assert!(shows(&harness));
    click_in(&mut harness, "helper", place_in("helper", "More buttons"));
    steps(&mut harness, 3);
    let [zoom, dock, palette, inspector] = ["Actual size Ctrl+1", "Dock", PALETTE, INSPECTOR].map(|text| place_in("helper", text).y);
    assert!(zoom < dock && dock < palette && palette < inspector, "{zoom} {dock} {palette} {inspector}");
    click_in(&mut harness, "helper", place_in("helper", "Dock"));
    steps(&mut harness, 4);
    WIDTH.set(SIZE.x);
    assert_eq!(sent(&harness, "view.dock"), 1);
}

/// In the view `Text`, the place of the cursor is in the bar of the window that shows the text.
#[test]
fn the_place_of_the_cursor_is_in_the_window_of_the_text() {
    let mut harness = detached();
    focus(&mut harness, None);
    run_in_palette(&mut harness, "view.set_view {\"function\": \"helper\", \"view\": \"text\"}");
    focus(&mut harness, Some("helper"));
    steps(&mut harness, 4);
    let line = |bar: Vec<String>| bar.iter().any(|text| text.starts_with("Line 1, column 1"));
    assert!(line(bar_of("helper")), "{:?}", bar_of("helper"));
    assert!(!line(bar_of_project(&harness)));
}

/// Ctrl+Z in the detached window: what it undid is said there.
#[test]
fn what_an_undo_undid_is_said_in_the_window_of_the_key() {
    let mut harness = detached();
    {
        let mut session = harness.state().host.session.borrow_mut();
        session.execute("node.add", &json!({ "file": "main.lcf", "call": "core.abs" })).unwrap();
        session.files_changed();
    }
    steps(&mut harness, 4);
    send(&mut harness, "helper", Event::ModifiersChanged(Modifiers::COMMAND));
    send(&mut harness, "helper", Event::Key { key: Key::Z, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND });
    steps(&mut harness, 2);
    let said = |bar: Vec<String>| bar.iter().any(|text| text.starts_with("Undone: "));
    assert!(said(bar_of("helper")), "{:?}", bar_of("helper"));
    assert!(!said(bar_of_project(&harness)));
}

/// The last step of the project shows in both windows, and the readers of the screen hear it from the one that has the focus.
#[test]
fn the_last_step_shows_in_each_window_and_one_announces_it() {
    let mut harness = detached();
    let edit = |harness: &Harness<'_, State>, id: &str, params: Value| {
        let mut session = harness.state().host.session.borrow_mut();
        session.execute(id, &params).unwrap();
        session.files_changed();
    };
    edit(&harness, "node.add", json!({ "file": "helper.lcf", "call": "core.abs" }));
    steps(&mut harness, 4);
    let last = format!("{} · user", history_labels(&harness)[0]);
    assert!(bar_of("helper").contains(&last) && bar_of_project(&harness).contains(&last), "{last}: {:?}", bar_of("helper"));
    assert_eq!((announced_in("helper"), announced_in_project(&harness)), (vec![last], 0));
    // Going to the other window announces nothing again.
    focus(&mut harness, None);
    assert_eq!((announced_in("helper").len(), announced_in_project(&harness)), (1, 0));
    // The next step is announced there.
    edit(&harness, "node.place", json!({ "file": "main.lcf", "node": "y", "at": [160, 80] }));
    steps(&mut harness, 4);
    assert_eq!((announced_in("helper").len(), announced_in_project(&harness)), (0, 1));
}

/// A run started in the detached window says there how it ended, since the panel `Run` is in that of the project, which stays
/// where it is, with `Run` in front.
#[test]
fn a_run_that_ended_well_is_said_where_it_was_started() {
    let mut harness = detached();
    let report = json!({ "status": "ok", "run": "r1", "function": "helper", "clock": { "real_ms": 9.0 }, "outputs": [] });
    *harness.state().host.scripted.borrow_mut() = [report].into_iter().collect();
    focus(&mut harness, Some("helper"));
    send(&mut harness, "helper", Event::Key { key: Key::F5, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE });
    steps(&mut harness, 6);
    let said = "Run helper: Ended in 9 ms";
    assert!(bar_of("helper").iter().any(|text| text == said), "{:?}", bar_of("helper"));
    assert!(!bar_of_project(&harness).iter().any(|text| text == said));
    assert!(messages::in_front(&harness, &labcraft_ide::Pane::Run));
    assert!(!to_the_front(&mut harness), "the window of the project stays where it is");
}

/// A run started in the detached window says there that it failed; a click shows `Run`, and brings the window of the project,
/// which has that panel, to the front.
#[test]
fn a_run_that_failed_is_said_where_it_was_started() {
    let mut harness = detached();
    let report = json!({ "status": "error", "run": "r1", "function": "helper", "clock": { "real_ms": 12.0 }, "error": { "message": "no answer" } });
    *harness.state().host.scripted.borrow_mut() = [report].into_iter().collect();
    focus(&mut harness, Some("helper"));
    send(&mut harness, "helper", Event::Key { key: Key::F5, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE });
    steps(&mut harness, 6);
    let said = "Run helper: Ended with an error in 12 ms: no answer";
    assert!(bar_of("helper").iter().any(|text| text == said), "{:?}", bar_of("helper"));
    assert!(!bar_of_project(&harness).iter().any(|text| text == said));
    let at = place_in("helper", said);
    send(&mut harness, "helper", Event::PointerMoved(at));
    press(&mut harness, "helper", at, true);
    press(&mut harness, "helper", at, false);
    assert!(to_the_front(&mut harness));
    assert!(!bar_of("helper").iter().any(|text| text == said), "seen");
    // The window of the project has the focus now: `Run` stays on the function of the run, a press in it included.
    let shown = |harness: &Harness<'_, State>| harness.query_by_label_contains("Ended with an error in 12 ms: no answer").map(|node| node.rect());
    focus(&mut harness, None);
    let at = shown(&harness).expect("the panel Run is on the run that failed").center();
    click(&mut harness, at);
    assert!(shown(&harness).is_some());
    // The keys are those of the window of the project: they act on `main`.
    assert_eq!(harness.state().ide.focused(&harness.state().host.snapshot().view), None);
    // Until the user goes to the function of that window.
    let canvas = harness.state_mut().ide.shown_canvas("main").and_then(|(_, rect)| rect).unwrap();
    click(&mut harness, canvas.max - egui::vec2(40.0, 40.0));
    assert!(shown(&harness).is_none(), "`Run` is on `main`");
}

/// The end of the band of a function that no longer draws leads to `Problems`, which the window of the project has: it comes to
/// the front.
#[test]
fn problems_shown_from_a_detached_window_brings_the_window_of_the_project() {
    let mut harness = detached();
    // `x` is defined twice, which the drawing cannot get past (cli.md 7.1).
    let broken = HELPER.replace("core.add(x, 1.0)", "core.add(x, 1.0)\n    x = 1.0");
    {
        let mut session = harness.state().host.session.borrow_mut();
        session.execute("file.write", &json!({ "path": "helper.lcf", "text": broken })).unwrap();
        session.files_changed();
    }
    steps(&mut harness, 4);
    assert!(!to_the_front(&mut harness));
    // Of the function shown alone, which is `main` in the window of the project.
    click_role(&mut harness, "Function shown only", Role::CheckBox);
    focus(&mut harness, Some("helper"));
    let link = place_in("helper", "Show in Problems ›");
    send(&mut harness, "helper", Event::PointerMoved(link));
    press(&mut harness, "helper", link, true);
    press(&mut harness, "helper", link, false);
    assert!(to_the_front(&mut harness));
    focus(&mut harness, None);
    assert!(harness.query_by_label_contains("`x` is defined twice").is_some(), "`Problems` stays on `helper`");
}

/// A command of the palette of the project on the function of the detached window, refused: said where it was typed.
#[test]
fn a_command_typed_in_the_window_of_the_project_is_refused_there() {
    let mut harness = detached();
    focus(&mut harness, None);
    run_in_palette(&mut harness, "node.add {\"file\": \"helper.lcf\", \"call\": \"core.nope\"}");
    let said = |bar: Vec<String>| bar.iter().any(|text| text.contains("core.nope"));
    assert!(said(bar_of_project(&harness)), "{:?}", bar_of_project(&harness));
    assert!(!said(bar_of("helper")));
}

/// The time of a run that failed starts when the user is back in the window that says it, whatever they do in another; with
/// that window minimized, the window of the project says it.
#[test]
fn a_run_that_failed_waits_for_the_user_in_its_window() {
    let mut harness = detached();
    let report = json!({ "status": "error", "run": "r1", "function": "helper", "clock": { "real_ms": 12.0 }, "error": { "message": "no answer" } });
    *harness.state().host.scripted.borrow_mut() = [report].into_iter().collect();
    send(&mut harness, "helper", Event::Key { key: Key::F5, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE });
    focus(&mut harness, None);
    let said = |bar: Vec<String>| bar.iter().any(|text| text.starts_with("Run helper: "));
    // 32 steps are the 8 s of a message.
    for step in 0..40_u8 {
        harness.hover_at(egui::pos2(500.0 + f32::from(step), 300.0));
        steps(&mut harness, 1);
    }
    assert!(said(bar_of("helper")) && !said(bar_of_project(&harness)), "{:?}", bar_of("helper"));
    MINIMIZED.set(true);
    told(&mut harness);
    steps(&mut harness, 1);
    assert!(said(bar_of_project(&harness)) && !said(bar_of("helper")), "{:?}", bar_of_project(&harness));
}

/// Its window closed, or its tab docked, a message is said by the window of the project.
#[test]
fn a_message_of_a_window_that_closed_is_said_by_that_of_the_project() {
    let mut harness = detached();
    // The canvas takes the keyboard.
    let canvas = element_in("helper", |element| element.text.as_deref() == Some("Diagram of helper"));
    click_in(&mut harness, "helper", canvas.max - egui::vec2(40.0, 40.0));
    send(&mut harness, "helper", Event::Key { key: Key::W, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE });
    steps(&mut harness, 1);
    let said = |bar: Vec<String>| bar.iter().any(|text| text.starts_with("W starts a wire"));
    assert!(said(bar_of("helper")), "{:?}", bar_of("helper"));
    harness.state().host.session.borrow_mut().execute("view.dock", &json!({ "function": "helper" })).unwrap();
    steps(&mut harness, 3);
    assert!(said(bar_of_project(&harness)), "{:?}", bar_of_project(&harness));
}
