//! The window without a window (`docs/architecture.md`, 12.10): `ide` driven through its `Host` by a session of
//! `engine` on a project in memory, its frames run by `egui_kittest`, what it shows read from its AccessKit tree.
//!
//! With `LABCRAFT_IDE_SHOT` set to a folder, each test also renders its last frame there, as a BMP file: for a person to
//! look at, never compared. Only then do the tests render with wgpu, but for the two of the status bar, which read the
//! colour of a segment from its pixels ([`tinted`]): on the CPU adapter egui_kittest prefers, when there is one (WARP
//! under Windows), one harness at a time ([`OneAtATime`]).

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use craft_behavior::dock::PanelState;
use egui::{FontData, Key, Modifiers};
use egui_kittest::kittest::{By, Queryable};
use egui_kittest::{Harness, LazyRenderer, TestRenderer};
use kit_i18n::Said;
use labcraft_engine::view::Opened;
use labcraft_engine::{Config, Memory, Session, Shipped, Still};
use labcraft_ide::{Host, Ide, Outward, Prefs, Reply, Snapshot, StartList};
use labcraft_types::Limits;
use serde_json::{Value, json};

const MAIN: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    a = core.mul(x, 2.0)\n    y = core.add(a, 1.0)\n}\n";
const HELPER: &str = "labcraft 1\n\nuse core\n\n/// Adds one.\nfn helper(x: f64) -> (y: f64) {\n    y = core.add(x, 1.0)\n}\n";
const BROKEN: &str = "labcraft 1\n\nuse core\n\nfn broken(x: f64) -> (y: f64) {\n    y = core.add(nowhere, 1.0)\n}\n";

/// What `hold` calls the texts of the outputs of a run, which no command gives.
const OUTPUT_TEXTS: &str = "output_texts";

/// What the session answers a command.
type Answer = Result<Value, labcraft_engine::CommandError>;

/// The texts of the outputs of a run.
type OutputTexts = Vec<Option<String>>;

/// A session of `engine`, answered at once on the thread of the test; after each command it reads the trace of each
/// window, as the desktop app does (`apps/labcraft/src/session.rs`).
struct Fake {
    session: RefCell<Session>,
    /// The files of the project, which the tests read.
    memory: Arc<Memory>,
    /// The commands the window sent, in order.
    sent: RefCell<Vec<(String, Value)>>,
    /// The answers of `run.start` and `run.status`, in order, when a test gives them: those of a run that writes to the console,
    /// which no library of this session gives (the libraries are those of the apps).
    scripted: RefCell<std::collections::VecDeque<Value>>,
    /// A command whose replies are held until [`Fake::release`]: a session slow to answer.
    hold: RefCell<Option<&'static str>>,
    held: RefCell<Vec<(std::sync::mpsc::Sender<Answer>, Answer)>>,
    /// The texts of the outputs of a run, held while `hold` is [`OUTPUT_TEXTS`].
    held_texts: RefCell<Vec<(std::sync::mpsc::Sender<OutputTexts>, OutputTexts)>>,
    /// `project.describe` fails, as a project that does not describe itself.
    describe_fails: std::cell::Cell<bool>,
    /// The problems that last which the session gives.
    notices: RefCell<Vec<labcraft_ide::Notice>>,
    /// The keys of the user given while `slow_settings`, which the session takes at [`Fake::take_settings`].
    slow_settings: std::cell::Cell<bool>,
    settings_given: RefCell<Vec<serde_json::Map<String, Value>>>,
    /// The number of the session: another one is another project, whatever its folder.
    number: u64,
    /// The folder of the project, as the app shows it.
    folder: &'static str,
}

impl Fake {
    /// The replies held come; the next ones are held still while `hold` says so.
    fn release(&self) {
        for (sender, result) in self.held.borrow_mut().drain(..) {
            let _ = sender.send(result);
        }
        for (sender, texts) in self.held_texts.borrow_mut().drain(..) {
            let _ = sender.send(texts);
        }
    }
}

impl Fake {
    /// The session takes the keys of the user given while it was slow.
    fn take_settings(&self) {
        self.slow_settings.set(false);
        for keys in self.settings_given.borrow_mut().drain(..) {
            self.session.borrow_mut().set_user_settings(&keys);
        }
    }
}

impl Host for Fake {
    fn send(&self, id: &str, params: Value) -> Reply {
        self.sent.borrow_mut().push((id.to_owned(), params.clone()));
        if matches!(id, "run.start" | "run.status")
            && let Some(answer) = self.scripted.borrow_mut().pop_front()
        {
            return Reply::ready(Ok(answer));
        }
        let mut session = self.session.borrow_mut();
        let result = if id == "project.describe" && self.describe_fails.get() {
            session.execute("no.such.command", &params)
        } else {
            session.execute(id, &params)
        };
        session.look_at_trace();
        if *self.hold.borrow() == Some(id) {
            let (sender, reply) = Reply::channel();
            self.held.borrow_mut().push((sender, result));
            return reply;
        }
        Reply::ready(result)
    }

    fn snapshot(&self) -> Snapshot {
        let session = self.session.borrow();
        let steps = Arc::new(session.steps_done().map(labcraft_ide::LastStep::of).collect());
        Snapshot {
            view: session.view().clone(),
            project: Some(self.folder.to_owned()),
            notices: self.notices.borrow().clone(),
            session: self.number,
            waiting: None,
            steps,
        }
    }

    fn set_zoom(&self, function: &str, zoom: f32) {
        self.session.borrow_mut().set_zoom(function, zoom);
    }

    fn set_user_settings(&self, keys: &serde_json::Map<String, Value>) {
        if self.slow_settings.get() {
            self.settings_given.borrow_mut().push(keys.clone());
        } else {
            self.session.borrow_mut().set_user_settings(keys);
        }
    }

    fn set_working(&self, tab: Option<&Opened>) {
        self.session.borrow_mut().set_working(tab.cloned());
    }

    fn set_gesture(&self, gesture: Option<labcraft_engine::Gesture>) {
        self.session.borrow_mut().set_gesture(gesture);
    }

    fn serves_agents(&self) -> bool {
        true
    }

    fn output_texts(&self, run: &str) -> labcraft_ide::Texts {
        let texts = self.session.borrow().runs().output_texts(run).unwrap_or_default();
        if *self.hold.borrow() == Some(OUTPUT_TEXTS) {
            let (sender, held) = labcraft_ide::Texts::channel();
            self.held_texts.borrow_mut().push((sender, texts));
            return held;
        }
        labcraft_ide::Texts::ready(texts)
    }
}

fn fake() -> Fake {
    fake_with(&[])
}

/// [`fake`], with more files.
fn fake_with(files: &[(&str, &str)]) -> Fake {
    fake_on(files, Arc::new(Still))
}

/// The real clock, for runs in real time.
struct Real(std::time::Instant);

impl labcraft_engine::Clock for Real {
    fn real_ns(&self) -> u64 {
        u64::try_from(self.0.elapsed().as_nanos()).unwrap_or(u64::MAX)
    }
    /// From 1970: no test here asserts the time of day.
    fn utc_ns(&self) -> i64 {
        0
    }
}

/// [`fake_with`], on `clock`.
fn fake_on(files: &[(&str, &str)], clock: Arc<dyn labcraft_engine::Clock>) -> Fake {
    fake_in(files, clock, Shipped::default())
}

/// [`fake_on`], with these shipped libraries.
fn fake_in(files: &[(&str, &str)], clock: Arc<dyn labcraft_engine::Clock>, shipped: Shipped) -> Fake {
    let memory = Arc::new(Memory::new());
    memory.put("/p/main.lcf", MAIN);
    memory.put("/p/helper.lcf", HELPER);
    memory.put("/p/broken.lcf", BROKEN);
    for (path, text) in files {
        memory.put(path, *text);
    }
    let config =
        Config { root: PathBuf::from("/p"), lib_paths: Vec::new(), limits: Limits::default(), shipped, natives: Vec::new(), clock, process: 0 };
    let mut session = Session::new(memory.clone(), config, false).unwrap();
    session.with_window();
    session.open_on(Some("main".to_owned()));
    session.execute("view.open", &json!({ "folder": "." })).unwrap();
    Fake {
        session: RefCell::new(session),
        memory,
        sent: RefCell::default(),
        scripted: RefCell::default(),
        hold: RefCell::default(),
        held: RefCell::default(),
        held_texts: RefCell::default(),
        describe_fails: std::cell::Cell::default(),
        notices: RefCell::default(),
        slow_settings: std::cell::Cell::default(),
        settings_given: RefCell::default(),
        number: 0,
        folder: "/p",
    }
}

/// The fonts of the app: Hack everywhere, which the canvas needs under its own name.
fn install_runtime(ctx: &egui::Context, frame: Option<craft_window::policy::Decision>) {
    use craft_ui_fonts::{Family, FontRef, I18nScripts, SystemFonts, UiFonts};
    install_fonts(
        ctx,
        frame,
        &UiFonts::new(&I18nScripts)
            .app_face(
                "Hack",
                FontData::from_static(labcraft_editor::HACK),
                &[FontRef::proportional(), FontRef::monospace(), FontRef::named(labcraft_editor::FAMILY)],
            )
            .family(Family::named(labcraft_editor::FAMILY).monospaced())
            .system_fonts(SystemFonts::Off),
    );
}

/// The runtime of Craft with `fonts`.
fn install_fonts(ctx: &egui::Context, frame: Option<craft_window::policy::Decision>, fonts: &craft_ui_fonts::UiFonts<'_>) {
    let mut spec = craft_ui_contract::InstallSpec::new(craft_host::target::ShellInfo::default(), Arc::new(Screens));
    if let Some(frame) = frame {
        spec = spec.frame(frame);
    }
    craft_ui_shell::shell::embed::install(ctx, spec, fonts).unwrap();
}

thread_local! {
    /// The size of the window in points, and its pixels per point, for the harnesses built next on this thread.
    static WINDOW: std::cell::Cell<([f32; 2], f32)> = const { std::cell::Cell::new(([1280.0, 800.0], 1.0)) };
    /// The screens of the desktop: none, but for the tests of the windows of the system.
    static SCREENS: RefCell<Vec<craft_behavior::Monitor>> = const { RefCell::new(Vec::new()) };
}

/// A desktop that says its screens ([`SCREENS`]) and nothing else.
struct Screens;

impl craft_window::system::WindowSystem for Screens {
    fn desktop_pointer(&self) -> Option<[f32; 2]> {
        None
    }
    fn buttons_held(&self) -> Option<craft_window::system::HeldButtons> {
        None
    }
    fn discard_marked_text(&self) -> bool {
        false
    }
    fn command_held(&self) -> Option<bool> {
        None
    }
    fn monitors(&self) -> Vec<craft_behavior::Monitor> {
        SCREENS.with_borrow(Clone::clone)
    }
}

/// Runs `n` frames, handing the Craft runtime its commands before each one, as the app does before each frame.
fn steps(harness: &mut Harness<'_, State>, n: usize) {
    for _ in 0..n {
        let ctx = harness.ctx.clone();
        harness.state_mut().ide.before_input(&ctx);
        harness.step();
    }
}

/// `craft_ui_contract::fonts`, under a name that says what it is for here.
mod craft_ui_fonts {
    pub use craft_ui_contract::fonts::*;
}

struct State {
    ide: Ide,
    host: Fake,
    /// What the window asked the app for, every frame together.
    outward: Vec<Outward>,
    /// What the app gives the start page: `in_memory` as the web page gives it.
    start: StartList,
    /// No project is open: the window has the start page alone.
    closed: bool,
}

fn harness(host: Fake) -> Harness<'static, State> {
    harness_with(host, Prefs::default())
}

/// `prefs` on the simulated clock (#578): the clock of [`fake`] does not move, and a run in real time needs one that does.
fn simulated(mut prefs: Prefs) -> Prefs {
    prefs.settings.insert(labcraft_engine::settings::REAL_TIME.to_owned(), json!(false));
    prefs
}

/// The settings of the window with one key of the user (commands.md 9.7).
fn prefs_with(key: &str, value: Value) -> Prefs {
    let mut prefs = Prefs::default();
    prefs.settings.insert(key.to_owned(), value);
    prefs
}

fn harness_with(host: Fake, prefs: Prefs) -> Harness<'static, State> {
    harness_framed(host, prefs, None)
}

/// [`harness_with`], in a window whose frame was decided so: the top bar has the buttons of the window where the app draws them.
fn harness_framed(host: Fake, prefs: Prefs, frame: Option<craft_window::policy::Decision>) -> Harness<'static, State> {
    let mut harness = harness_built(host, prefs, frame, |_, _, _| {});
    steps(&mut harness, 4);
    harness
}

/// [`harness_framed`], with what `setup` does before the first frame, and only the frames that egui_kittest runs as it is
/// built.
fn harness_built(
    host: Fake,
    prefs: Prefs,
    frame: Option<craft_window::policy::Decision>,
    setup: impl FnOnce(&egui::Context, &mut Ide, &Fake),
) -> Harness<'static, State> {
    // The runtime is installed before the first pass the harness runs, and fed for it too.
    let ctx = egui::Context::default();
    install_runtime(&ctx, frame);
    let mut ide = Ide::new(&ctx, prefs);
    setup(&ctx, &mut ide, &host);
    ide.before_input(&ctx);
    harness_of(ctx, ide, host, egui::Vec2::from(WINDOW.get().0), show)
}

/// A frame of the app in `ui`.
fn show(ui: &mut egui::Ui, state: &mut State) {
    let host: Option<&dyn Host> = if state.closed { None } else { Some(&state.host) };
    let outward = state.ide.show(ui, host, &state.start);
    state.outward.extend(outward);
}

/// A harness of this size, whose frames are those of `app`.
fn harness_of(
    ctx: egui::Context,
    ide: Ide,
    host: Fake,
    size: egui::Vec2,
    app: impl FnMut(&mut egui::Ui, &mut State) + 'static,
) -> Harness<'static, State> {
    let builder = Harness::builder()
        .with_size(size)
        .with_pixels_per_point(WINDOW.get().1)
        .with_context(ctx)
        .allow_missing_glyphs()
        .renderer(OneAtATime(Some(LazyRenderer::default())));
    builder.build_ui_state(app, State { ide, host, outward: Vec::new(), start: StartList::default(), closed: false })
}

/// Held while a harness touches the GPU (#763). egui_kittest gives each harness its own device, on the CPU adapter it
/// prefers (WARP under Windows); two threads that upload textures or render at once on two such devices stop the process
/// with an access violation, without a test failing. The creation of the device, its use and its drop take the lock.
static GPU: Mutex<()> = Mutex::new(());

/// The lock of [`GPU`], even when a test panicked while it held it: the other tests still render.
fn gpu() -> MutexGuard<'static, ()> {
    GPU.lock().unwrap_or_else(PoisonError::into_inner)
}

/// egui_kittest's renderer, which creates its device at the first render, used by one harness at a time ([`GPU`]).
/// Until then it only keeps the textures: a test that never renders never waits for another's render.
struct OneAtATime(Option<LazyRenderer>);

impl OneAtATime {
    fn has_device(&self) -> bool {
        matches!(self.0, Some(LazyRenderer::Initialized { .. }))
    }
}

impl TestRenderer for OneAtATime {
    fn handle_delta(&mut self, delta: &mut egui::TexturesDelta) {
        // An empty delta touches no GPU: a test that steps frames, and may time them, does not wait for a render.
        let _gpu = (self.has_device() && !delta.is_empty()).then(gpu);
        if let Some(renderer) = &mut self.0 {
            renderer.handle_delta(delta);
        }
    }

    fn render(&mut self, ctx: &egui::Context, output: &egui::FullOutput) -> Result<image::RgbaImage, String> {
        let _gpu = gpu();
        self.0.as_mut().ok_or_else(|| "the renderer is dropped".to_owned())?.render(ctx, output)
    }
}

impl Drop for OneAtATime {
    fn drop(&mut self) {
        let _gpu = self.has_device().then(gpu);
        self.0 = None;
    }
}

/// Renders the last frame into `LABCRAFT_IDE_SHOT`, when it is set.
fn shot(harness: &mut Harness<'_, State>, name: &str) {
    let Some(folder) = std::env::var_os("LABCRAFT_IDE_SHOT") else { return };
    let image = harness.render().unwrap();
    let (width, height) = image.dimensions();
    // A BMP of 32 bits, rows bottom up: no encoder needed.
    let mut bytes = Vec::new();
    let size = 54 + width * height * 4;
    bytes.extend_from_slice(b"BM");
    bytes.extend_from_slice(&size.to_le_bytes());
    bytes.extend_from_slice(&[0; 4]);
    bytes.extend_from_slice(&54u32.to_le_bytes());
    bytes.extend_from_slice(&40u32.to_le_bytes());
    bytes.extend_from_slice(&width.to_le_bytes());
    bytes.extend_from_slice(&height.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&32u16.to_le_bytes());
    bytes.extend_from_slice(&[0; 24]);
    for y in (0..height).rev() {
        for x in 0..width {
            let [r, g, b, a] = image.get_pixel(x, y).0;
            bytes.extend_from_slice(&[b, g, r, a]);
        }
    }
    std::fs::write(PathBuf::from(folder).join(format!("{name}.bmp")), bytes).unwrap();
}

#[test]
fn a_project_opens_with_its_panels_and_the_function_shown_in_its_tab() {
    let mut harness = harness(fake());
    for panel in ["Project", "Palette", "Search", "Build", "Inspector", "Agent", "Problems", "Run", "Console", "Debug"] {
        assert!(harness.query_all_by_label(panel).count() >= 1, "no `{panel}`");
    }
    // `main` has its tab, which took the place of the start page.
    assert!(harness.query_all_by_label("main").count() >= 1);
    assert!(harness.query_by_label("Start").is_none());
    // The function that holds a name not known draws, so `Project` counts no error on its line; `Problems` names its code.
    assert!(harness.query_by_label("broken").is_some());
    assert!(harness.query_by_label_contains("LC2001").is_some());
    // The top bar starts with the logo: its mark, then the name (ide.md 2).
    let mark = harness.get_by_label("labcraft logo").rect();
    let name = harness.get_by_label("labcraft").rect();
    assert!(mark.width() == 20.0 && mark.right() <= name.left(), "mark {mark:?}, name {name:?}");
    // In the middle of a bar 36 high, under the margin of 8 of the harness.
    assert!((mark.center().y - 26.0).abs() < 1.0, "{mark:?}");
    shot(&mut harness, "project");
}

/// `Project` (ide.md 4; #362): one root line named after the folder of the project, which holds its functions, its types
/// and its folders; `New function…` of its menu writes the function at the root of the project.
#[test]
fn project_holds_the_tree_under_a_root_line_whose_menu_writes_at_the_root() {
    let mut harness = harness(fake_with(&[
        ("/p/power/check_power.lcf", "labcraft 1\n\nfn check_power() -> () {}\n"),
        ("/p/Volts.lct", "labcraft 1\n\ntype Volts = f64[V]\n"),
    ]));
    let root = harness.get_by_label("p").rect();
    for line in ["broken", "helper", "type Volts", "power", "check_power"] {
        let rect = harness.get_by_label(line).rect();
        assert!(rect.top() > root.top() && rect.left() >= root.left(), "`{line}` at {rect:?}, under the root line at {root:?}");
    }
    assert_eq!(harness.query_all_by_label("p").count(), 1, "one root line");
    click_with(&mut harness, root.center(), egui::PointerButton::Secondary, Modifiers::NONE);
    let item = harness.get_by_label("New function…").rect().center();
    click_at(&mut harness, item, Modifiers::NONE);
    harness.input_mut().events.push(egui::Event::Text("fresh".to_owned()));
    steps(&mut harness, 2);
    harness.key_press(Key::Enter);
    steps(&mut harness, 6);
    let written = harness.state().host.memory.get("/p/fresh.lcf").map(|bytes| String::from_utf8(bytes).unwrap());
    assert!(written.is_some_and(|text| text.contains("fn fresh(")), "the function written at the root");
    shot(&mut harness, "project-root");
}

#[test]
fn a_click_in_project_shows_the_function_in_preview_and_the_next_preview_takes_its_place() {
    let mut harness = harness(fake());
    harness.get_by_label("helper").click();
    steps(&mut harness, 4);
    let view = harness.state().host.snapshot().view;
    assert_eq!(view.main.function.as_deref(), Some("helper"));
    assert_eq!(view.preview, Some(Opened::Function("helper".to_owned())));
    assert_eq!(view.opened, ["main", "helper"]);
    // The next preview takes its place.
    harness.get_by_label("broken").click();
    steps(&mut harness, 4);
    let view = harness.state().host.snapshot().view;
    assert_eq!(view.opened, ["main", "broken"]);
    shot(&mut harness, "preview");
}

/// ide.md 3 (#1097): the tab of a preview says `helper ◇`; the sign goes when the tab is kept. A function in preview
/// that an agent edited keeps its `●` after the sign, `helper ◇ ●`.
#[test]
fn a_preview_says_its_diamond_on_its_tab_before_the_dot_of_an_agent() {
    use labcraft_ide::agents::{Connected, Policy};
    let mut harness = harness(fake());
    run_in_palette(&mut harness, "view.show_function {\"function\": \"helper\", \"preview\": true}");
    steps(&mut harness, 4);
    assert!(harness.query_all_by_label("helper ◇").count() >= 1, "the tab of the preview has its diamond");
    // The next tab shown leaves the preview open and not shown, and an agent edits it: the dot comes after the sign.
    run_in_palette(&mut harness, "view.show_function {\"function\": \"main\"}");
    steps(&mut harness, 4);
    let claude = Connected { id: 1, client: "claude".to_owned(), signed: "claude".to_owned(), project: "/p".to_owned(), policy: Some(Policy::Edits) };
    harness.state_mut().ide.set_agents(vec![claude]);
    {
        let agent = labcraft_engine::Author::Agent("claude".to_owned());
        let mut session = harness.state().host.session.borrow_mut();
        session.execute_as(&agent, "node.add", &json!({ "file": "helper.lcf", "call": "core.not" })).unwrap();
    }
    harness.state().host.session.borrow_mut().files_changed();
    steps(&mut harness, 4);
    assert!(harness.query_all_by_label("helper ◇ ●").count() >= 1, "the sign of the preview, then the dot of the agent");
    // A double click keeps the tab: the sign goes; the dot of an agent goes too, as the tab is shown (ide.md 8).
    run_in_palette(&mut harness, "view.show_function {\"function\": \"helper\"}");
    steps(&mut harness, 4);
    assert_eq!(harness.query_all_by_label("helper ◇ ●").count(), 0, "the sign goes when the tab is kept");
    assert_eq!(harness.query_all_by_label("helper ◇").count(), 0, "no diamond on a tab that stays");
    assert!(harness.query_all_by_label("helper").count() >= 2, "the tab of the kept one says its name, as the line of `Project` does");
}

/// `labcraft FILE` (cli.md 8): the function of the file in a tab that stays, as a double click opens it, even after a
/// preview; a type in its tab too (#360); a file that is no function and no type of the project is said.
#[test]
fn a_file_given_shows_its_function_in_a_tab_that_stays() {
    let mut harness = harness(fake_with(&[
        ("/p/power/check_power.lcf", "labcraft 1\n\nfn check_power() -> () {}\n"),
        ("/p/Volts.lct", "labcraft 1\n\ntype Volts = f64[V]\n"),
    ]));
    harness.get_by_label("helper").click();
    steps(&mut harness, 4);
    let state = harness.state_mut();
    state.ide.show_file(&state.host, "power/check_power.lcf");
    steps(&mut harness, 4);
    let view = harness.state().host.snapshot().view;
    assert_eq!(view.main.function.as_deref(), Some("power.check_power"));
    // Its tab stays; the preview of `helper` stays one, until the next preview (ide.md 3).
    assert_eq!(view.preview, Some(Opened::Function("helper".to_owned())));
    assert_eq!(view.opened, ["main", "helper", "power.check_power"]);
    let state = harness.state_mut();
    state.ide.show_file(&state.host, "Volts.lct");
    steps(&mut harness, 4);
    let view = harness.state().host.snapshot().view;
    assert_eq!(view.main.type_file.as_deref(), Some("Volts.lct"));
    assert_eq!(view.opened.last(), Some(&Opened::Type("Volts.lct".to_owned())));
    let state = harness.state_mut();
    state.ide.show_file(&state.host, "nowhere.lcf");
    steps(&mut harness, 4);
    let said = "`nowhere.lcf` is no function, no type and no library of the project";
    assert!(harness.query_by_label_contains(said).is_some(), "{said}");
}

const VOLTS: &str = "labcraft 1\n\ntype Volts = f64[V]\n";

/// A session of `files` with one shipped library, `tool`: a function `probe` and a type `Unit`.
fn fake_shipped(files: &[(&str, &str)]) -> Fake {
    let shipped = Shipped::new(vec![labcraft_engine::ShippedLibrary {
        name: "tool",
        manifest: "name = \"tool\"\nversion = \"0.1.0\"\n",
        files: vec![
            labcraft_engine::ShippedFile {
                name: "probe.lcf",
                bytes: b"labcraft 1\n\n/// Gives its input.\nfn probe(x: f64) -> (y: f64) {\n    y = x\n}\n",
            },
            labcraft_engine::ShippedFile { name: "Unit.lct", bytes: b"labcraft 1\n\ntype Unit = struct { x: f64 }\n" },
        ],
        simulations: Vec::new(),
    }]);
    fake_in(files, Arc::new(Still), shipped)
}

/// The shipped libraries in `Project` (ide.md 4; decisions of the owner, 2026-12-11, #697): a group line after the root
/// line, closed, a line per library inside, closed too, its functions then its types. A click opens a function read only
/// in its tab, with the line that says why; the right click has Open, Open in a window and Help only; a primitive opens nothing.
#[test]
fn the_shipped_libraries_follow_the_project_read_only() {
    let mut harness = harness(fake_shipped(&[]));
    let root = harness.get_by_label("p").rect();
    let group = harness.get_by_label("Shipped libraries").rect();
    assert!(group.top() > harness.get_by_label("helper").rect().top() && group.left() <= root.left() + 1.0, "after the root line, outside it");
    assert!(harness.query_by_label("tool").is_none(), "closed by default");
    harness.get_by_label("Shipped libraries").click();
    steps(&mut harness, 2);
    assert!(harness.query_by_label("probe").is_none(), "a library is closed by default");
    harness.get_by_label("tool").click();
    steps(&mut harness, 2);
    // Its functions, then its types.
    assert!(harness.get_by_label("probe").rect().top() < harness.get_by_label("type Unit").rect().top());
    // A primitive gives its help only: a click opens nothing.
    harness.get_by_label("core").click();
    steps(&mut harness, 2);
    let before = harness.state().host.sent.borrow().len();
    harness.get_by_label("abs").click();
    steps(&mut harness, 2);
    let shows = |sent: &[(String, Value)]| sent.iter().filter(|(id, _)| id.starts_with("view.show")).count();
    assert_eq!(shows(&harness.state().host.sent.borrow()[before..]), 0, "a primitive opens nothing");
    let abs = harness.get_by_label("abs").rect().center();
    // The button of the tab bar has the name of the row.
    let named = |harness: &Harness<'_, State>| harness.query_all_by_label("Open in a window").count();
    let before = named(&harness);
    click_with(&mut harness, abs, egui::PointerButton::Secondary, Modifiers::NONE);
    assert!(harness.query_by_label("Open").is_none() && named(&harness) == before, "a primitive has its help alone");
    assert!(harness.query_by_label("Help F1").is_some());
    harness.key_press(Key::Escape);
    steps(&mut harness, 2);
    // `core`, before `tool`, is closed again: its lines would push `tool` out of the panel.
    harness.get_by_label("core").click();
    steps(&mut harness, 2);
    // A function of the library opens in its tab, read only.
    harness.get_by_label("probe").click();
    steps(&mut harness, 6);
    let view = harness.state().host.snapshot().view;
    assert_eq!(view.main.function.as_deref(), Some("tool.probe"));
    assert!(view.is_shipped("tool.probe"));
    assert!(harness.query_by_label("A function of a shipped library: read only").is_some(), "the line that says why");
    // Its signature in `Inspector`, and its file.
    assert!(harness.query_by_label_contains("probe(x: f64)").is_some(), "its signature in Inspector");
    assert!(harness.query_by_label("<labcraft>/tool/probe.lcf").is_some(), "its file in Inspector");
    // Its right click: Open and Open in a window, nothing that writes.
    let unit = harness.get_by_label("type Unit").rect().center();
    click_with(&mut harness, unit, egui::PointerButton::Secondary, Modifiers::NONE);
    for absent in ["Run F5", "Rename… F2", "Delete Delete", "New function…", "New type"] {
        assert!(harness.query_by_label(absent).is_none(), "no `{absent}`");
    }
    assert!(harness.query_by_label("Open").is_some());
    // The button of the tab bar has the name of the row: the row is the one under "Open".
    let left = harness.get_by_label("Open").rect().left();
    let rows = harness.query_all_by_label("Open in a window").map(|node| node.rect());
    let item = rows.min_by(|a, b| (a.left() - left).abs().total_cmp(&(b.left() - left).abs())).unwrap().center();
    click_at(&mut harness, item, Modifiers::NONE);
    steps(&mut harness, 6);
    let view = harness.state().host.snapshot().view;
    let tab = Opened::Type("<labcraft>/tool/Unit.lct".to_owned());
    assert!(view.is_tab_detached(&tab), "in a window of its own: {:?}", view.detached);
    assert!(harness.query_by_label("A type of a shipped library: read only").is_some());
    assert!(harness.query_all_by_label("tool.Unit").count() >= 1, "its tab named by its library");
    shot(&mut harness, "shipped");
}

/// A type opened from `Project` (#360): its tab, named after it, opens on its form (#277); its view `Text` shows its text,
/// and a change typed there is written to its `.lct` after the pause, as for a function (commands.md 9.1).
#[test]
fn a_type_opens_from_project_in_a_tab_that_shows_and_writes_its_text() {
    let mut harness = harness(fake_with(&[("/p/Volts.lct", VOLTS)]));
    harness.get_by_label("type Volts").click();
    steps(&mut harness, 4);
    let view = harness.state().host.snapshot().view;
    assert_eq!(view.main.type_file.as_deref(), Some("Volts.lct"));
    assert_eq!(view.opened, [Opened::Function("main".to_owned()), Opened::Type("Volts.lct".to_owned())]);
    // Its tab, its one view, and its text.
    assert!(harness.query_all_by_label("Volts").count() >= 1, "the tab is named after the type");
    assert!(harness.query_by_label("Diagram").is_none() && harness.query_by_label("Block").is_none(), "no other view");
    assert!(harness.query_all_by_label_contains("Type of Volts: f64[V]").next().is_some(), "its form");
    harness.get_by_label("Text").click();
    steps(&mut harness, 4);
    harness.get_by_label("Text of Volts.lct").click();
    steps(&mut harness, 1);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::End);
    steps(&mut harness, 1);
    harness.get_by_label("Text of Volts.lct").type_text("\n// a note\n");
    steps(&mut harness, 5);
    assert_eq!(file(&harness, "/p/Volts.lct"), Some(format!("{VOLTS}\n// a note\n")));
    shot(&mut harness, "type-tab");
}

/// A type with an error has it in `Problems`, and a click there opens its tab (#360) on its view `Text`, which shows the
/// place of the error; its form is a click away (#277).
#[test]
fn the_error_of_a_type_is_in_problems_and_opens_its_tab() {
    let mut harness = harness(fake_with(&[("/p/Bad.lct", "labcraft 1\n\ntype Bad = nowhere\n")]));
    let problem = harness.query_all_by_label_contains("Bad.lct").count();
    assert!(problem >= 1, "the error of `Bad.lct` is listed");
    let report = harness.state().host.snapshot().view.report.clone().unwrap();
    let error = report.diagnostics().iter().find(|diagnostic| diagnostic.file == "Bad.lct").unwrap();
    harness.get_by_label_contains(&format!("{}:", error.code().as_str())).click();
    steps(&mut harness, 4);
    assert_eq!(harness.state().host.snapshot().view.main.type_file.as_deref(), Some("Bad.lct"));
    let state = harness.state().host.session.borrow_mut().execute("view.get_state", &json!({})).unwrap();
    assert_eq!(state["windows"][0]["tabs"][1]["view"], "text", "the place of the error is in the text");
    assert!(harness.query_by_label("Text of Bad.lct").is_some());
    // It reads: its form shows the alias, which its picker mends (#277).
    harness.get_by_label("Type").click();
    steps(&mut harness, 4);
    assert!(harness.query_all_by_label_contains("Type of Bad: nowhere").next().is_some());
}

/// Go to definition on a type, from the view `Text` of a function, opens the tab of the type (#360).
#[test]
fn f12_on_a_type_opens_its_tab() {
    let uses = "labcraft 1\n\nfn uses(x: Volts) -> (y: Volts) {\n    y = x\n}\n";
    let mut harness = harness(fake_with(&[("/p/Volts.lct", VOLTS), ("/p/uses.lcf", uses)]));
    harness.state().host.session.borrow_mut().execute("view.show_function", &json!({ "function": "uses" })).unwrap();
    harness.state().host.session.borrow_mut().execute("view.set_view", &json!({ "function": "uses", "view": "text" })).unwrap();
    steps(&mut harness, 4);
    harness.get_by_label("Text of uses.lcf").click();
    steps(&mut harness, 1);
    // On `Volts` of `fn uses(x: Volts)`: line 2, column 12.
    cursor_to(&mut harness, 2, 12);
    harness.key_press(Key::F12);
    steps(&mut harness, 4);
    assert_eq!(harness.state().host.snapshot().view.main.type_file.as_deref(), Some("Volts.lct"));
}

/// The tab of a type detaches into a window of its own and docks back, as that of a function; Ctrl+W closes it (#360;
/// decision of the owner: detached as a function is).
#[test]
fn the_tab_of_a_type_detaches_docks_and_closes() {
    let mut harness = harness(fake_with(&[("/p/Volts.lct", VOLTS)]));
    let volts = || Opened::Type("Volts.lct".to_owned());
    run_in_palette(&mut harness, "view.show_file {\"file\": \"Volts.lct\"}");
    run_in_palette(&mut harness, "view.detach {\"file\": \"Volts.lct\"}");
    steps(&mut harness, 4);
    let view = harness.state().host.snapshot().view;
    assert!(view.has_type_tab("Volts.lct") && view.opened == ["main"], "{:?}", view.opened);
    assert!(harness.query_all_by_label_contains("Type of Volts: f64[V]").next().is_some(), "the detached window shows its form");
    // A press in its window gives it focus: Ctrl+W there closes its tab, not the tab of `main`.
    let place = harness.state().ide.prefs().detached.unwrap().rect;
    let centre = egui::pos2(place[0] + place[2] / 2.0, place[1] + place[3] / 2.0);
    harness.hover_at(centre);
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton { pos: centre, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
    }
    steps(&mut harness, 3);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::W);
    steps(&mut harness, 4);
    let view = harness.state().host.snapshot().view;
    assert!(!view.has_type_tab("Volts.lct") && view.opened == ["main"], "{:?}", view.opened);
    run_in_palette(&mut harness, "view.show_file {\"file\": \"Volts.lct\"}");
    run_in_palette(&mut harness, "view.detach {\"file\": \"Volts.lct\"}");
    run_in_palette(&mut harness, "view.dock {\"file\": \"Volts.lct\"}");
    steps(&mut harness, 4);
    let view = harness.state().host.snapshot().view;
    assert_eq!((view.opened.last(), view.main.type_file.as_deref()), (Some(&volts()), Some("Volts.lct")));
    assert!(view.detached.is_empty());
    // Ctrl+W closes the tab shown, a type as a function.
    harness.key_press_modifiers(Modifiers::COMMAND, Key::W);
    steps(&mut harness, 4);
    assert_eq!(harness.state().host.snapshot().view.opened, ["main"]);
}

/// The tab of a type renamed takes its new name (`type.rename`), and closes with its file (#360).
#[test]
fn the_tab_of_a_type_follows_its_rename_and_closes_with_its_file() {
    let mut harness = harness(fake_with(&[("/p/Volts.lct", VOLTS)]));
    harness.get_by_label("type Volts").click();
    steps(&mut harness, 4);
    harness.state().host.session.borrow_mut().execute("type.rename", &json!({ "file": "Volts.lct", "name": "Potential" })).unwrap();
    steps(&mut harness, 4);
    let view = harness.state().host.snapshot().view;
    assert_eq!(view.main.type_file.as_deref(), Some("Potential.lct"));
    assert!(harness.query_all_by_label("Potential").count() >= 1, "the tab takes the new name");
    harness.state().host.session.borrow_mut().execute("file.delete", &json!({ "path": "Potential.lct" })).unwrap();
    // The app reads the folder again when its files change.
    harness.state().host.session.borrow_mut().files_changed();
    steps(&mut harness, 4);
    let view = harness.state().host.snapshot().view;
    assert_eq!(view.opened, ["main"]);
    assert!(harness.query_by_label("Text of Potential.lct").is_none());
}

#[test]
fn the_command_palette_opens_with_its_key_and_runs_a_command_typed_as_json() {
    let mut harness = harness(fake());
    palette_key(&mut harness);
    steps(&mut harness, 3);
    // The one field shown: `Palette`, which has one too, is behind `Project`.
    palette_field(&harness).type_text("view.set_view {\"function\": \"main\", \"view\": \"text\"}");
    steps(&mut harness, 3);
    assert!(harness.query_by_label_contains("valid: Enter runs it").is_some());
    harness.key_press(Key::Enter);
    steps(&mut harness, 4);
    let view = harness.state().host.snapshot().view;
    assert_eq!(view.tabs.get("main").map(|tab| tab.view.as_str()), Some("text"));
    shot(&mut harness, "text");
}

/// Whether the toggle of the toolbar named `label` is on, as AccessKit says it.
fn toolbar_on(harness: &Harness<'_, State>, label: &'static str) -> bool {
    use egui_kittest::kittest::NodeT as _;
    let toggle = harness.query_all(By::new().role(egui::accesskit::Role::Button).predicate(move |node| node.label().as_deref() == Some(label)));
    toggle.map(|node| node.accesskit_node().toggled() == Some(egui::accesskit::Toggled::True)).next().unwrap_or_else(|| panic!("no toggle `{label}`"))
}

/// The toolbar of a tab has a margin around its buttons, the same above and below, and the canvas keeps the whole of its
/// tab under it. Worked out by hand: a margin of 4 above and below, and of 5 at the left, where the line of the dock
/// covers 1, around a group as high as a button (24) with its own margin (2) and line (1) on each side, then the line of 1
/// under the toolbar.
#[test]
fn the_toolbar_of_a_tab_has_a_margin_and_the_canvas_none() {
    let mut harness = harness(fake());
    steps(&mut harness, 4);
    let canvas = harness.get_by_label("Diagram of main").rect();
    let first = harness.get_by_role_and_label(egui::accesskit::Role::Button, "Diagram").rect();
    let near = |found: f32, wanted: f32, what: &str| assert!((found - wanted).abs() < 0.6, "{what}: {found}, not {wanted}");
    near(first.left() - canvas.left(), 5.0 + 3.0, "left of the first button");
    near(canvas.top() - first.bottom(), 3.0 + 4.0 + 1.0, "below the first button");
    // Above it, the tab of the function ends where its toolbar starts.
    let tab = harness.get_by_role_and_label(egui::accesskit::Role::Tab, "main").rect();
    near(first.top() - tab.bottom(), 4.0 + 3.0, "above the first button");
}

const PANEL_SPLIT: &str = "Panel beside the diagram";
const TEXT_SPLIT: &str = "Text beside the diagram";

/// #626: the toggle Panel | Diagram, after the one of Text | Diagram. Worked out from the issue and ide.md 3: lit when the
/// tab shows the panel beside the diagram, the icons of the views then unlit; a click shows that split with `view.set_view`
/// (`view: panel`, `split: diagram`), a click on it lit goes back to the diagram alone.
#[test]
fn the_toggle_panel_diagram_shows_the_split_and_goes_back_to_the_diagram() {
    // The pictures in both themes; the assertions, which no theme changes, once otherwise.
    let themes: &[&str] = if std::env::var_os("LABCRAFT_IDE_SHOT").is_some() { &["light", "dark"] } else { &["light"] };
    for theme in themes {
        toggle_panel_diagram_in(theme);
    }
}

fn toggle_panel_diagram_in(theme: &str) {
    let mut harness = harness_with(fake(), prefs_with("appearance.theme", json!(theme)));
    steps(&mut harness, 4);
    let views_on =
        |harness: &Harness<'_, State>| ["Diagram", "Text", "Block", "Panel"].into_iter().filter(|view| toolbar_on(harness, view)).collect::<Vec<_>>();
    let tab = |harness: &Harness<'_, State>| {
        let view = harness.state().host.snapshot().view;
        view.tabs.get("main").map(|tab| (tab.view.as_str().to_owned(), tab.split.map(|split| split.as_str().to_owned())))
    };
    // The diagram alone: its icon lit, neither split.
    assert_eq!(views_on(&harness), ["Diagram"]);
    assert!(!toolbar_on(&harness, PANEL_SPLIT) && !toolbar_on(&harness, TEXT_SPLIT));
    shot(&mut harness, &format!("panel-split-off-{theme}"));
    // The toggle after the one of Text | Diagram.
    assert!(harness.get_by_label(PANEL_SPLIT).rect().left() > harness.get_by_label(TEXT_SPLIT).rect().right(), "after Text | Diagram");
    // A click: the panel beside the diagram, the toggle lit, no icon of a view lit.
    harness.state().host.sent.borrow_mut().clear();
    harness.get_by_label(PANEL_SPLIT).click();
    steps(&mut harness, 4);
    let sent = harness.state().host.sent.borrow().clone();
    assert!(sent.contains(&("view.set_view".to_owned(), json!({ "function": "main", "view": "panel", "split": "diagram" }))), "{sent:?}");
    assert_eq!(tab(&harness), Some(("panel".to_owned(), Some("diagram".to_owned()))));
    assert!(toolbar_on(&harness, PANEL_SPLIT) && !toolbar_on(&harness, TEXT_SPLIT));
    assert!(views_on(&harness).is_empty(), "{:?}", views_on(&harness));
    harness.hover_at(egui::pos2(600.0, 700.0));
    steps(&mut harness, 2);
    shot(&mut harness, &format!("panel-split-on-{theme}"));
    // A click on it lit: the diagram alone again, the one view a tab keeps no entry for.
    harness.state().host.sent.borrow_mut().clear();
    harness.get_by_label(PANEL_SPLIT).click();
    steps(&mut harness, 4);
    let sent = harness.state().host.sent.borrow().clone();
    assert!(sent.contains(&("view.set_view".to_owned(), json!({ "function": "main", "view": "diagram" }))), "{sent:?}");
    assert_eq!(tab(&harness), None);
    assert_eq!(views_on(&harness), ["Diagram"]);
    assert!(!toolbar_on(&harness, PANEL_SPLIT));
    // The panel beside the text is a split with the text: Text | Diagram is lit, not this one.
    harness.state().host.session.borrow_mut().execute("view.set_view", &json!({ "function": "main", "view": "panel", "split": "text" })).unwrap();
    steps(&mut harness, 4);
    assert!(!toolbar_on(&harness, PANEL_SPLIT) && toolbar_on(&harness, TEXT_SPLIT));
}

/// #709: the toggle Panel | Diagram in the other order (`view: diagram`, `split: panel`), which `view.set_view`
/// accepts since #704. Worked out from ide.md 3 and the Text | Diagram toggle: lit in either order, the icons of the
/// views then unlit; a click on it lit goes back to the diagram alone.
#[test]
fn the_toggle_panel_diagram_is_lit_for_the_diagram_beside_the_panel_too() {
    let mut harness = harness(fake());
    steps(&mut harness, 4);
    harness.state().host.session.borrow_mut().execute("view.set_view", &json!({ "function": "main", "view": "diagram", "split": "panel" })).unwrap();
    steps(&mut harness, 4);
    let views_on =
        |harness: &Harness<'_, State>| ["Diagram", "Text", "Block", "Panel"].into_iter().filter(|view| toolbar_on(harness, view)).collect::<Vec<_>>();
    assert!(toolbar_on(&harness, PANEL_SPLIT) && !toolbar_on(&harness, TEXT_SPLIT));
    assert!(views_on(&harness).is_empty(), "{:?}", views_on(&harness));
    harness.state().host.sent.borrow_mut().clear();
    harness.get_by_label(PANEL_SPLIT).click();
    steps(&mut harness, 4);
    let sent = harness.state().host.sent.borrow().clone();
    assert!(sent.contains(&("view.set_view".to_owned(), json!({ "function": "main", "view": "diagram" }))), "{sent:?}");
    assert_eq!(views_on(&harness), ["Diagram"]);
    assert!(!toolbar_on(&harness, PANEL_SPLIT));
}

const DIVIDER: &str = "Divider of the split";

/// ide.md 3 and #627: the line between the two views of a split is dragged to give one more room than the other, each
/// view keeps at least 160 pixels, a double-click gives back the halves, and the place is view state of the tab, kept
/// with its split: the tab that leaves it comes back at the halves. The window measures the views by the line and by the
/// canvas, the second view of `Text | Diagram`; the expected widths come from those rules, not from a run of the window.
#[test]
fn the_divider_of_a_split_moves_keeps_160_pixels_to_each_view_and_goes_back_to_the_halves() {
    let mut harness = harness(fake());
    steps(&mut harness, 4);
    harness.get_by_label(TEXT_SPLIT).click();
    steps(&mut harness, 4);
    let line = |harness: &Harness<'_, State>| element_rect(harness, DIVIDER);
    let diagram = |harness: &Harness<'_, State>| element_rect(harness, "Diagram of main").width();
    let divider = |harness: &Harness<'_, State>| harness.state().host.snapshot().view.tabs.get("main").map(|tab| tab.divider);
    let sent_divider = |harness: &Harness<'_, State>| {
        let sent = harness.state().host.sent.borrow().clone();
        sent.iter().rev().find(|(id, _)| id == "view.set_view").map(|(_, params)| params.clone())
    };
    let near = |found: f32, want: f32, what: &str| assert!((found - want).abs() <= 1.0, "{what}: {found}, not {want}");
    // The split starts at the halves.
    assert_eq!(divider(&harness), Some(0.5));
    let halves = diagram(&harness);
    let at_halves = line(&harness).center();
    shot(&mut harness, "divider-halves");
    // A drag 100 pixels to the right: the text gains them, the diagram loses them, and the session is told.
    drag(&mut harness, at_halves, at_halves + egui::vec2(100.0, 0.0), None);
    near(diagram(&harness), halves - 100.0, "the diagram after a drag of 100");
    shot(&mut harness, "divider-moved");
    let moved = divider(&harness).unwrap_or_default();
    assert!(moved > 0.5, "{moved}");
    assert_eq!(
        sent_divider(&harness),
        Some(json!({ "function": "main", "view": "text", "split": "diagram", "divider": moved })),
        "the window asks the session for the place shown"
    );
    // Pushed against either side, each view keeps 160 pixels: the diagram 160 on the right; the text 160 on the left,
    // so the diagram the rest of the two halves.
    let from = line(&harness).center();
    drag(&mut harness, from, egui::pos2(1275.0, from.y), None);
    near(diagram(&harness), 160.0, "the diagram against the right");
    shot(&mut harness, "divider-least");
    let right = divider(&harness).unwrap_or_default();
    let from = line(&harness).center();
    drag(&mut harness, from, egui::pos2(5.0, from.y), None);
    near(diagram(&harness), 2.0 * halves - 160.0, "the diagram with the text against the left");
    let left = divider(&harness).unwrap_or_default();
    assert!((left + right - 1.0).abs() <= 1e-4, "the two least places mirror each other: {left} and {right}");
    // A double-click: the halves again.
    let at = line(&harness).center();
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    harness.input_mut().events.extend([egui::Event::PointerMoved(at), button(true), button(false), button(true), button(false)]);
    steps(&mut harness, 6);
    assert_eq!(sent_divider(&harness), Some(json!({ "function": "main", "view": "text", "split": "diagram", "divider": 0.5 })));
    assert_eq!(divider(&harness), Some(0.5));
    near(diagram(&harness), halves, "the diagram after a double-click");
    // Kept with its split: moved, then the panel beside the diagram, then the text again: the halves each time.
    let from = line(&harness).center();
    drag(&mut harness, from, from + egui::vec2(100.0, 0.0), None);
    assert!(divider(&harness).is_some_and(|divider| divider > 0.5));
    harness.get_by_label(PANEL_SPLIT).click();
    steps(&mut harness, 4);
    assert_eq!(divider(&harness), Some(0.5), "another split starts at the halves");
    near(diagram(&harness), halves, "the diagram beside the panel");
    harness.get_by_label(TEXT_SPLIT).click();
    steps(&mut harness, 4);
    assert_eq!(divider(&harness), Some(0.5), "the split shown again starts at the halves");
    near(diagram(&harness), halves, "the diagram beside the text again");
}

/// `view.toggle_panel` (commands.md 6.7): a view behind another comes in front, then its area folds, then it comes back.
#[test]
fn a_view_behind_another_is_shown_then_its_area_folds_then_comes_back() {
    let mut harness = harness(fake());
    let front = |harness: &Harness<'_, State>| harness.state().ide.layout().panel_state(&labcraft_ide::Pane::Run) == PanelState::Front;
    assert!(!front(&harness), "Problems is in front of Run");
    run_in_palette(&mut harness, "view.toggle_panel {\"panel\": \"run\"}");
    assert!(front(&harness) && has_tab(&harness, "Run"));
    harness.state_mut().ide.take_prefs_changed();
    run_in_palette(&mut harness, "view.toggle_panel {\"panel\": \"run\"}");
    assert!(!has_tab(&harness, "Run") && !has_tab(&harness, "Problems"), "the bottom area is folded");
    assert!(harness.state_mut().ide.take_prefs_changed());
    run_in_palette(&mut harness, "view.toggle_panel {\"panel\": \"run\"}");
    assert!(front(&harness) && has_tab(&harness, "Run") && has_tab(&harness, "Problems"));
}

/// The field of the command palette: the inspector has fields of its own (ide.md 4).
fn palette_field<'h>(harness: &'h Harness<'_, State>) -> egui_kittest::Node<'h> {
    use egui_kittest::kittest::NodeT as _;
    let placeholder = Some("Search a command, or type an id and a JSON object");
    harness
        .query_all_by_role(egui::accesskit::Role::TextInput)
        .find(|node| node.accesskit_node().placeholder() == placeholder)
        .unwrap_or_else(|| panic!("the command palette is not open"))
}

/// Folds the help under the `Inspector`, which then has the whole of its area: its last fields show without a scroll.
fn fold_help(harness: &mut Harness<'_, State>) {
    harness.state_mut().ide.ask("view.toggle_help");
    steps(harness, 3);
    assert!(harness.state().ide.prefs().help_folded);
}

/// What the help under the `Inspector` says, a text or a type: whether a label there is `text`.
fn help_says(harness: &Harness<'_, State>, text: &str) -> bool {
    use egui_kittest::kittest::NodeT as _;
    let line = harness.get_by_label("Height of Help").rect();
    let below = |rect: egui::Rect| rect.top() > line.top() && line.x_range().contains(rect.left());
    harness.query_all_by_role(egui::accesskit::Role::Label).any(|node| below(node.rect()) && node.accesskit_node().value().as_deref() == Some(text))
}

/// Presses the key of the command palette.
fn palette_key(harness: &mut Harness<'_, State>) {
    harness.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::P);
}

/// Types a command in the palette, `id {json}`, and runs it.
fn run_in_palette(harness: &mut Harness<'_, State>, typed: &str) {
    palette_key(harness);
    steps(harness, 3);
    palette_field(harness).type_text(typed);
    steps(harness, 2);
    harness.key_press(Key::Enter);
    steps(harness, 4);
}

#[test]
fn the_start_page_stays_in_front_of_the_function_shown() {
    let mut harness = harness(fake());
    assert!(harness.query_by_label_contains("Open folder").is_none());
    run_in_palette(&mut harness, "ide.home {}");
    // Frames after, the session still shows `main`, and the start page is still the one in front.
    steps(&mut harness, 6);
    assert_eq!(harness.state().host.snapshot().view.main.function.as_deref(), Some("main"));
    assert!(harness.query_by_label_contains("Open folder").is_some(), "the start page went behind the function");
    shot(&mut harness, "home");
}

#[test]
fn the_palette_gives_the_folder_typed_to_the_app() {
    let mut harness = harness(fake());
    run_in_palette(&mut harness, "project.open {\"folder\": \"/q\"}");
    assert_eq!(harness.state().outward, [Outward::OpenFolder(Some("/q".to_owned()))]);
    run_in_palette(&mut harness, "project.new {\"folder\": \"/r\"}");
    assert_eq!(harness.state().outward.last(), Some(&Outward::NewProject(Some("/r".to_owned()))));
}

/// `Download` (ide.md 12), asked as the menu and the palette ask it: the app saves the zip of a project held in memory,
/// as the web page holds it; a project on the disk is not downloaded, and the window says why.
#[test]
fn download_asks_the_app_for_the_zip_of_a_project_in_memory_only() {
    let mut harness = harness(fake());
    harness.state_mut().ide.ask("project.download");
    steps(&mut harness, 3);
    assert!(!harness.state().outward.contains(&Outward::Download));
    assert!(harness.query_by_label_contains("web page only").is_some(), "the window says why");
    harness.state_mut().start.in_memory = true;
    harness.state_mut().ide.ask("project.download");
    steps(&mut harness, 3);
    assert_eq!(harness.state().outward, [Outward::Download]);
}

/// Step 1b (ide.md 9): a tab detaches into a window of its own, which floats in the window here (kittest has one
/// viewport, as the web), with its toolbar and its inspector; the palette and `Fit` then act on it, and it docks back.
#[test]
fn a_tab_detaches_into_a_floating_window_and_docks_back() {
    let mut harness = harness(fake());
    run_in_palette(&mut harness, "view.show_function {\"function\": \"helper\"}");
    run_in_palette(&mut harness, "view.detach {\"function\": \"helper\"}");
    steps(&mut harness, 4);
    let view = harness.state().host.snapshot().view;
    assert!(view.is_detached("helper") && view.opened == ["main"], "{:?}", view.opened);
    assert_eq!(view.main.function.as_deref(), Some("main"));
    let layout = harness.state().ide.prefs().layout.unwrap();
    assert!(!layout.layout().contains(&labcraft_ide::Pane::Function("helper".to_owned())), "the tab of a function is never saved");
    // The detached window draws its function, and its inspector names it.
    assert!(view.window_of("helper").is_some_and(|window| window.drawing.is_some()));
    assert!(harness.query_all_by_label("helper").count() >= 2, "the title of the window and its inspector");
    shot(&mut harness, "detached");
    // Its place is kept for the next one.
    assert!(harness.state().ide.prefs().detached.is_some());
    // A press in it gives it focus: the palette acts on its function.
    let place = harness.state().ide.prefs().detached.unwrap().rect;
    harness.hover_at(egui::pos2(place[0] + place[2] / 2.0, place[1] + place[3] / 2.0));
    harness.event(egui::Event::PointerButton {
        pos: egui::pos2(place[0] + place[2] / 2.0, place[1] + place[3] / 2.0),
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    harness.event(egui::Event::PointerButton {
        pos: egui::pos2(place[0] + place[2] / 2.0, place[1] + place[3] / 2.0),
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    steps(&mut harness, 3);
    assert_eq!(harness.state().ide.focused(&harness.state().host.snapshot().view).as_deref(), Some("helper"));
    // Ctrl+W closes the tab of the window that has focus: the detached window closes, with its tab (ide.md 9).
    harness.key_press_modifiers(Modifiers::COMMAND, Key::W);
    steps(&mut harness, 4);
    let view = harness.state().host.snapshot().view;
    assert!(view.detached.is_empty() && view.opened == ["main"], "{:?}", view.opened);
    // Detached again, then docked back once its window is drawn: it is the last tab of the project, shown, and no
    // longer in a window (the layout forgets the window it left, or the tab would open there again).
    run_in_palette(&mut harness, "view.show_function {\"function\": \"helper\"}");
    run_in_palette(&mut harness, "view.detach {\"function\": \"helper\"}");
    steps(&mut harness, 4);
    assert_eq!(harness.state().ide.floating(), [labcraft_ide::Pane::Function("helper".to_owned())]);
    run_in_palette(&mut harness, "view.dock {\"function\": \"helper\"}");
    steps(&mut harness, 4);
    assert!(harness.state().ide.floating().is_empty(), "{:?}", harness.state().ide.floating());
    let view = harness.state().host.snapshot().view;
    assert!(view.detached.is_empty() && view.opened == ["main", "helper"], "{:?}", view.opened);
    assert_eq!(view.main.function.as_deref(), Some("helper"));
    let layout = harness.state().ide.prefs().layout.unwrap();
    assert!(layout.layout().floating.is_empty(), "no floating window is left");
}

/// The tab of a function, by its title in the tab strip.
fn tab_centre(harness: &Harness<'_, State>, title: &str) -> egui::Pos2 {
    tab(harness, title).unwrap_or_else(|| panic!("no tab {title}")).rect().center()
}

fn tab<'h>(harness: &'h Harness<'_, State>, title: &'h str) -> Option<egui_kittest::Node<'h>> {
    use egui_kittest::kittest::NodeT as _;
    // A tab in preview says so after its name (`station ◇`, ide.md 3): the tab of `title` is either one.
    harness.query_all_by_role(egui::accesskit::Role::Tab).find(|node| {
        let label = node.accesskit_node().label().unwrap_or_default();
        label == title || label.strip_prefix(title).is_some_and(|rest| rest.starts_with(' '))
    })
}

/// The header of a view of the left or the right area (ide.md 2).
fn header<'h>(harness: &'h Harness<'_, State>, view: &'h str) -> Option<egui_kittest::Node<'h>> {
    with_role(harness, view, egui::accesskit::Role::Heading)
}

/// The node of `label` with `role`: the panels, their icons and the buttons share some names (`Run`).
fn with_role<'h>(harness: &'h Harness<'_, State>, label: &'h str, role: egui::accesskit::Role) -> Option<egui_kittest::Node<'h>> {
    use egui_kittest::kittest::NodeT as _;
    harness.query_all_by_label(label).find(|node| node.accesskit_node().role() == role)
}

/// The row of a menu, under the top bar, whose toggles have the names of the areas too.
fn menu_row(harness: &Harness<'_, State>, label: &str) -> Option<egui::Pos2> {
    harness.query_all_by_label(label).map(|node| node.rect()).find(|rect| rect.top() > 40.0).map(|rect| rect.center())
}

/// The row `label` of an open menu, or the title `label` of the bar: a row that can be checked has a role of its own.
fn menu_item<'h>(harness: &'h Harness<'_, State>, label: &'h str) -> Option<egui_kittest::Node<'h>> {
    use egui::accesskit::Role;
    harness
        .query_all_by(move |node| {
            let of_a_menu = matches!(node.role(), Role::MenuItem | Role::MenuItemCheckBox | Role::MenuItemRadio);
            of_a_menu && node.label().is_some_and(|found| found == label)
        })
        .last()
}

/// The areas as the layout of the window has them.
fn zones(harness: &Harness<'_, State>) -> labcraft_ide::areas::Zones {
    labcraft_ide::areas::Zones::read(harness.state().ide.layout())
}

/// Moves `Agent` to the left area: the right one has no other view than the `Inspector` then.
fn agent_to_the_left(harness: &mut Harness<'_, State>) {
    run_in_palette(harness, "view.move_panel {\"panel\": \"agent\", \"area\": \"left\"}");
}

/// The areas folded, as the settings keep them.
fn folded(harness: &Harness<'_, State>) -> Vec<labcraft_ide::areas::Area> {
    harness.state().ide.prefs().folded.into_iter().collect()
}

/// The window opened again with the settings that `harness` keeps, through their text.
fn restarted(harness: &Harness<'_, State>) -> Harness<'static, State> {
    let text = serde_json::to_string(&harness.state().ide.prefs()).unwrap();
    harness_with(fake(), serde_json::from_str(&text).unwrap())
}

fn has_tab(harness: &Harness<'_, State>, title: &str) -> bool {
    tab(harness, title).is_some()
}

/// A tab closes by its ×, by a middle click on its title, and by the items of its menu (ide.md 3, #278); the panels
/// have no ×. Each goes through the session, as `view.close_function` and its kin say.
#[test]
fn a_tab_closes_by_its_cross_a_middle_click_and_its_menu() {
    let opened = |harness: &Harness<'_, State>| harness.state().host.snapshot().view.opened.clone();
    let mut harness = harness(fake());
    run_in_palette(&mut harness, "view.show_function {\"function\": \"helper\"}");
    run_in_palette(&mut harness, "view.show_function {\"function\": \"broken\"}");
    steps(&mut harness, 4);
    assert_eq!(opened(&harness), ["main", "helper", "broken"]);
    assert!(harness.query_by_label("Close main").is_some(), "a tab has a ×");
    for panel in ["Project", "Inspector", "Problems"] {
        assert!(harness.query_by_label(&format!("Close {panel}")).is_none(), "the panel {panel} has none");
    }
    shot(&mut harness, "tab-close");
    // The × of a tab not shown: the tab shown stays.
    click_role(&mut harness, "Close helper", egui::accesskit::Role::Button);
    steps(&mut harness, 3);
    assert_eq!(opened(&harness), ["main", "broken"]);
    assert_eq!(harness.state().host.snapshot().view.main.function.as_deref(), Some("broken"));
    // A middle click on the title of the tab shown: the one before it is shown.
    let at = tab_centre(&harness, "broken");
    click_with(&mut harness, at, egui::PointerButton::Middle, Modifiers::NONE);
    assert_eq!(opened(&harness), ["main"]);
    assert_eq!(harness.state().host.snapshot().view.main.function.as_deref(), Some("main"));
    // Close others from the menu of a tab, a right click on its title.
    run_in_palette(&mut harness, "view.show_function {\"function\": \"helper\"}");
    run_in_palette(&mut harness, "view.show_function {\"function\": \"broken\"}");
    steps(&mut harness, 4);
    let at = tab_centre(&harness, "helper");
    click_with(&mut harness, at, egui::PointerButton::Secondary, Modifiers::NONE);
    for item in ["Close to the right", "Close all"] {
        assert!(harness.query_by_label(item).is_some(), "the menu has {item}");
    }
    let item = harness.get_by_label("Close others").rect().center();
    click_at(&mut harness, item, Modifiers::NONE);
    steps(&mut harness, 3);
    assert_eq!(opened(&harness), ["helper"]);
    assert_eq!(harness.state().host.snapshot().view.main.function.as_deref(), Some("helper"));
}

/// The titles of the tabs of functions on the strip, left to right.
fn strip(harness: &Harness<'_, State>, functions: &[&str]) -> Vec<String> {
    let mut tabs: Vec<(f32, String)> = functions
        .iter()
        .filter_map(|title| {
            let tab = tab(harness, title)?;
            Some((tab.rect().center().x, (*title).to_owned()))
        })
        .collect();
    tabs.sort_by(|a, b| a.0.total_cmp(&b.0));
    tabs.into_iter().map(|(_, title)| title).collect()
}

/// The title of the tab the strip shows, among the tabs of functions.
fn shown_tab(harness: &Harness<'_, State>) -> String {
    use egui_kittest::kittest::NodeT as _;
    harness
        .query_all_by_role(egui::accesskit::Role::Tab)
        .find(|node| {
            let label = node.accesskit_node().label().unwrap_or_default();
            node.accesskit_node().is_selected() == Some(true)
                && ["main", "helper", "broken", "other"]
                    .iter()
                    .any(|name| label == *name || label.strip_prefix(name).is_some_and(|rest| rest.starts_with(' ')))
        })
        .and_then(|node| node.accesskit_node().label())
        .and_then(|label| label.split(' ').next().map(str::to_owned))
        .unwrap_or_default()
}

/// The order of the tabs is the one the user sees (ide.md 3): a preview takes the place of the preview before it on the
/// strip as in the session, a tab dragged along the strip moves in the session, and Close to the right closes what is
/// on the right of the tab on the strip.
#[test]
fn the_tabs_keep_the_order_of_the_strip_and_close_to_the_right_follows_it() {
    let names = ["main", "helper", "broken", "other"];
    let other = HELPER.replace("helper", "other");
    let mut harness = harness(fake_with(&[("/p/other.lcf", other.as_str())]));
    let opened = |harness: &Harness<'_, State>| harness.state().host.snapshot().view.opened.clone();
    // `helper` in preview, then `broken` kept, then `other` in preview, in the place of `helper`.
    run_in_palette(&mut harness, "view.show_function {\"function\": \"helper\", \"preview\": true}");
    run_in_palette(&mut harness, "view.show_function {\"function\": \"broken\"}");
    run_in_palette(&mut harness, "view.show_function {\"function\": \"other\", \"preview\": true}");
    steps(&mut harness, 4);
    assert_eq!(opened(&harness), ["main", "other", "broken"]);
    assert_eq!(strip(&harness, &names), ["main", "other", "broken"], "the strip shows the order of the session");
    assert_eq!(harness.state().host.snapshot().view.main.function.as_deref(), Some("other"));
    assert_eq!(shown_tab(&harness), "other", "the strip shows the tab the session shows");
    // `main` dragged to the right of `broken`: the session follows, by one move.
    harness.state().host.sent.borrow_mut().clear();
    let (from, to) = (tab_centre(&harness, "main"), tab_centre(&harness, "broken") + egui::vec2(30.0, 0.0));
    drag_from(&mut harness, from, to);
    steps(&mut harness, 4);
    assert_eq!(strip(&harness, &names), ["other", "broken", "main"]);
    assert_eq!(opened(&harness), ["other", "broken", "main"], "the session takes the order of the strip");
    let moves: Vec<Value> =
        harness.state().host.sent.borrow().iter().filter(|(id, _)| id == "view.move_tab").map(|(_, params)| params.clone()).collect();
    assert_eq!(moves, [json!({ "function": "main", "to": 2 })]);
    // Moved by the session, from the command palette: the strip follows.
    run_in_palette(&mut harness, "view.move_tab {\"function\": \"main\", \"to\": 0}");
    steps(&mut harness, 4);
    assert_eq!(strip(&harness, &names), ["main", "other", "broken"]);
    assert_eq!(opened(&harness), ["main", "other", "broken"]);
    run_in_palette(&mut harness, "view.move_tab {\"function\": \"main\", \"to\": 2}");
    steps(&mut harness, 4);
    // Close to the right of `other` closes `broken` and `main`, on its right.
    let at = tab_centre(&harness, "other");
    click_with(&mut harness, at, egui::PointerButton::Secondary, Modifiers::NONE);
    let item = harness.get_by_label("Close to the right").rect().center();
    click_at(&mut harness, item, Modifiers::NONE);
    steps(&mut harness, 3);
    assert_eq!(opened(&harness), ["other"]);
    assert_eq!(strip(&harness, &names), ["other"]);
}

/// The place kept for the detached windows is where the last one is drawn in the window of the project, under the bar
/// (`Place`): detached again, a tab opens there, no lower.
#[test]
fn a_detached_window_opens_where_the_last_one_was() {
    let mut harness = harness(fake());
    for _ in 0..2 {
        run_in_palette(&mut harness, "view.detach {\"function\": \"main\"}");
        steps(&mut harness, 4);
        let [x, y, ..] = harness.state().ide.prefs().detached.unwrap().rect;
        assert_eq!([x, y], [120.0, 90.0], "the first place, inside the window of 1280 by 800");
        let layer = |x: f32, y: f32| harness.ctx.memory(|memory| memory.layer_id_at(egui::pos2(x, y)));
        let window = layer(x + 40.0, y + 6.0).expect("the detached window is over its place");
        for outside in [layer(x + 40.0, y - 6.0), layer(x - 12.0, y + 40.0)] {
            assert_ne!(outside, Some(window), "and not outside it");
        }
        run_in_palette(&mut harness, "view.dock {\"function\": \"main\"}");
        steps(&mut harness, 4);
    }
}

/// The whole of a detached window that floats in the page takes focus by a press, up to its edges, and nothing around it.
#[test]
fn a_press_near_the_edge_of_a_detached_window_gives_it_focus() {
    let mut harness = harness(fake());
    run_in_palette(&mut harness, "view.show_function {\"function\": \"helper\"}");
    run_in_palette(&mut harness, "view.detach {\"function\": \"helper\"}");
    steps(&mut harness, 4);
    let [x, y, width, height] = harness.state().ide.prefs().detached.unwrap().rect;
    let (inside, above) = (egui::pos2(x + width / 2.0, y + height - 6.0), egui::pos2(x + width / 2.0, y - 6.0));
    for (at, focused) in [(inside, Some("helper")), (above, None), (inside, Some("helper"))] {
        click_at(&mut harness, at, Modifiers::NONE);
        assert_eq!(harness.state().ide.focused(&harness.state().host.snapshot().view).as_deref(), focused, "{at:?}");
    }
}

/// `view.reset_layout` docks every detached tab again (commands.md 6.7), and no floating window is left.
#[test]
fn reset_layout_docks_the_detached_tabs() {
    let mut harness = harness(fake());
    run_in_palette(&mut harness, "view.show_function {\"function\": \"helper\"}");
    run_in_palette(&mut harness, "view.detach {\"function\": \"helper\"}");
    steps(&mut harness, 4);
    assert!(harness.state().host.snapshot().view.is_detached("helper"));
    run_in_palette(&mut harness, "view.reset_layout {}");
    steps(&mut harness, 6);
    let view = harness.state().host.snapshot().view;
    assert!(view.detached.is_empty() && view.opened == ["main", "helper"], "{:?}", view.opened);
    let state = harness.state_mut();
    assert!(state.ide.prefs().layout.unwrap().layout().floating.is_empty(), "no floating window is left");
}

/// F5 runs the function shown (decisions of the owner, 2026-11-16): `run.start`, followed to its end; with "Record
/// values" on, the values of the run reach the function by its trace; off, the default, no trace is written.
#[test]
fn f5_runs_the_function_shown_and_its_values_come_when_recorded() {
    for record in [true, false] {
        let mut harness = harness_with(fake(), simulated(prefs_with(labcraft_engine::settings::RECORD_VALUES, json!(record))));
        let answer = "labcraft 1

use core

fn answer() -> (y: f64) {
    y = core.add(1.0, 2.0)
}
";
        harness.state().host.session.borrow_mut().execute("file.write", &json!({ "path": "answer.lcf", "text": answer })).unwrap();
        run_in_palette(&mut harness, "view.show_function {\"function\": \"answer\"}");
        steps(&mut harness, 4);
        assert!(harness.state().host.snapshot().view.main.trace.is_none(), "no run yet");
        harness.key_press(Key::F5);
        let mut ended = None;
        for _ in 0..200 {
            steps(&mut harness, 2);
            let status = harness.state().host.session.borrow_mut().execute("run.status", &json!({})).unwrap();
            if status["status"] != "running" {
                ended = Some(status);
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        steps(&mut harness, 4);
        assert_eq!(ended.expect("the run ended")["status"], "ok");
        let view = harness.state().host.snapshot().view;
        match (record, view.main.trace.as_ref()) {
            (true, Some(trace)) => assert_eq!(trace.status.as_deref(), Some("ok"), "{trace:?}"),
            (false, None) => {}
            (record, trace) => panic!("record {record}: {trace:?}"),
        }
    }
}

/// Clicks the node of `label` with `role`.
fn click_role(harness: &mut Harness<'_, State>, label: &str, role: egui::accesskit::Role) {
    with_role(harness, label, role).unwrap_or_else(|| panic!("no {role:?} named {label}")).click();
    steps(harness, 3);
}

#[test]
fn a_run_without_record_says_that_the_trace_shown_is_of_an_earlier_run() {
    let mut harness = harness_with(fake(), simulated(prefs_with(labcraft_engine::settings::RECORD_VALUES, json!(true))));
    let answer = "labcraft 1

use core

fn answer() -> (y: f64) {
    y = core.add(1.0, 2.0)
}
";
    harness.state().host.session.borrow_mut().execute("file.write", &json!({ "path": "answer.lcf", "text": answer })).unwrap();
    run_in_palette(&mut harness, "view.show_function {\"function\": \"answer\"}");
    steps(&mut harness, 4);
    click_role(&mut harness, "Run", egui::accesskit::Role::Tab);
    let stale = "of an earlier run";
    for record in [true, false] {
        if !record {
            run_in_palette(&mut harness, "ide.record_values");
        }
        harness.key_press(Key::F5);
        for _ in 0..200 {
            steps(&mut harness, 2);
            if harness.query_by_label_contains("Ended").is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        steps(&mut harness, 4);
        assert!(harness.query_by_label_contains("Ended").is_some(), "record {record}: the run ended");
        assert_eq!(harness.query_by_label_contains(stale).is_some(), !record, "record {record}");
    }
}

/// Once a run ended, the session reads its trace before it gives the texts of its outputs: the panel `Run` says that the run is
/// finishing, not that it goes on (#560).
#[test]
fn a_run_that_ended_is_finishing_until_its_outcome_is_there() {
    for (record, finishing) in [(true, "Finishing: reading the trace…"), (false, "Finishing…")] {
        let mut harness = bench_harness(false, "light");
        if record {
            run_in_palette(&mut harness, "ide.record_values");
        }
        *harness.state().host.hold.borrow_mut() = Some(OUTPUT_TEXTS);
        let report = json!({ "status": "ok", "run": "r1", "function": "answer", "clock": { "real_ms": 9.0 }, "outputs": [] });
        harness.state().host.scripted.borrow_mut().push_back(report);
        harness.key_press(Key::F5);
        steps(&mut harness, 6);
        assert!(harness.query_by_label(finishing).is_some(), "record {record}: the run ended");
        assert!(harness.query_by_label_contains("Running").is_none(), "record {record}: it no longer goes on");
        harness.state().host.release();
        steps(&mut harness, 2);
        assert!(harness.query_by_label("Ended in 9 ms").is_some(), "record {record}: its outcome");
        assert!(harness.query_by_label_contains("Finishing").is_none(), "record {record}");
    }
}

#[test]
fn run_is_greyed_for_a_function_whose_input_has_no_default() {
    let mut harness = harness(fake());
    let twice = "labcraft 1

use core

fn twice(x: f64, k: f64 = 2.0) -> (y: f64) {
    y = core.mul(x, k)
}
";
    harness.state().host.session.borrow_mut().execute("file.write", &json!({ "path": "twice.lcf", "text": twice })).unwrap();
    run_in_palette(&mut harness, "view.show_function {\"function\": \"twice\"}");
    steps(&mut harness, 4);
    let listed = harness.state().host.snapshot().view.functions.iter().find(|listed| listed.function == "twice").cloned();
    assert_eq!(listed.map(|listed| listed.needs), Some(vec!["x".to_owned()]), "only the input with no default");
    // F5 starts no run, and says why (the hover of the greyed Run says the same).
    harness.key_press(Key::F5);
    steps(&mut harness, 4);
    let status = harness.state().host.session.borrow_mut().execute("run.status", &json!({}));
    assert!(matches!(&status, Err(error) if error.code == "run.unknown"), "no run started: {status:?}");
    assert!(harness.query_by_label_contains("`x` has no default value").is_some(), "said in the window");
}

/// The `Listed` of `function`, as the window lists the folder.
fn listed_in(harness: &Harness<'_, State>, function: &str) -> Option<labcraft_engine::view::Listed> {
    harness.state().host.snapshot().view.functions.iter().find(|listed| listed.function == function).cloned()
}

#[test]
fn run_is_greyed_for_an_extern_function() {
    let mut harness = harness(fake());
    // An external function has no body (spec 4.1): a run starts only at a function written in LabCraft (`LC8113`).
    let external = "labcraft 1

extern rust(crate: \"labcraft-visa\", function: \"write\")
fn write(timeout: duration = 2 s, err: error = none) -> (err: error)
";
    harness.state().host.session.borrow_mut().execute("file.write", &json!({ "path": "write.lcf", "text": external })).unwrap();
    run_in_palette(&mut harness, "view.show_function {\"function\": \"write\"}");
    steps(&mut harness, 4);
    assert_eq!(listed_in(&harness, "write").map(|listed| listed.external), Some(true), "the mark of an external function");
    // F5 starts no run, and says why (the hover of the greyed Run says the same).
    harness.key_press(Key::F5);
    steps(&mut harness, 4);
    let status = harness.state().host.session.borrow_mut().execute("run.status", &json!({}));
    assert!(matches!(&status, Err(error) if error.code == "run.unknown"), "no run started: {status:?}");
    assert!(!harness.state().host.sent.borrow().iter().any(|(id, _)| id == "run.start"), "no run is asked for");
    assert!(harness.query_by_label_contains("is an extern function").is_some(), "said in the window");
}

/// ide.md 3: no run starts at a function of a shipped library. `Run` is greyed on its tab, in the menu and in the palette, each with
/// the reason, which F5 says too: that of the library, though `probe` also has an input with no default.
#[test]
fn run_is_greyed_for_a_function_of_a_shipped_library() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::NodeT as _;
    let why = "Run: `tool.probe` belongs to a library of LabCraft; run a function of your project that calls it";
    let says = |harness: &Harness<'_, State>| harness.query_all_by_label_contains(why).next().is_some();
    let mut harness = harness(fake_shipped(&[]));
    harness.state().host.send("view.show_function", json!({ "function": "tool.probe" })).take().unwrap().unwrap();
    steps(&mut harness, 6);
    let button = with_role(&harness, "Run tool.probe", Role::Button).expect("its button");
    let (greyed, at) = (button.accesskit_node().is_disabled(), button.rect().center());
    assert!(greyed, "the button of the tab");
    harness.hover_at(at);
    steps(&mut harness, 60);
    assert!(says(&harness), "its hover");
    shot(&mut harness, "run-shipped-tab");
    menus::open(&mut harness, &["Run"]);
    let row = menu_item(&harness, "Run").expect("its row");
    let (greyed, at) = (row.accesskit_node().is_disabled(), row.rect().center());
    assert!(greyed && at.y > 40.0, "the row of the menu: {at:?}");
    harness.hover_at(at);
    steps(&mut harness, 60);
    assert!(says(&harness), "the hover of the row");
    shot(&mut harness, "run-shipped-menu");
    harness.key_press(Key::Escape);
    harness.hover_at(egui::pos2(600.0, 700.0));
    steps(&mut harness, 10);
    assert!(!says(&harness), "said on hover alone");
    palette_key(&mut harness);
    steps(&mut harness, 3);
    // Found by its placeholder, which goes with the first letter.
    let field = palette_field(&harness).rect();
    palette_field(&harness).type_text("ide.run");
    steps(&mut harness, 3);
    let note = harness.query_all_by_label_contains(why).next().expect("the row of the palette").rect();
    assert!(note.left() > field.left(), "the note stays in the palette: {note:?} beside {field:?}");
    shot(&mut harness, "run-shipped-palette");
    harness.key_press(Key::Escape);
    steps(&mut harness, 3);
    harness.key_press(Key::F5);
    steps(&mut harness, 4);
    assert_eq!(said_in(&harness, why), ["project"], "the status bar");
    assert!(!run_asked(&harness), "no run is asked for");
}

#[test]
fn run_is_live_for_a_function_written_beside_an_extern_one() {
    let mut harness = harness(fake());
    let external = "labcraft 1

extern rust(crate: \"labcraft-visa\", function: \"write\")
fn write(timeout: duration = 2 s, err: error = none) -> (err: error)
";
    // No input, so no reason but the one this test rules out could refuse its run.
    let doubled = "labcraft 1

use core

fn doubled() -> (y: f64) {
    y = core.mul(2.0, 2.0)
}
";
    harness.state().host.session.borrow_mut().execute("file.write", &json!({ "path": "write.lcf", "text": external })).unwrap();
    harness.state().host.session.borrow_mut().execute("file.write", &json!({ "path": "doubled.lcf", "text": doubled })).unwrap();
    run_in_palette(&mut harness, "view.show_function {\"function\": \"doubled\"}");
    steps(&mut harness, 4);
    assert_eq!(listed_in(&harness, "write").map(|listed| listed.external), Some(true), "the mark of the external function beside it");
    assert_eq!(listed_in(&harness, "doubled").map(|listed| listed.external), Some(false), "written in LabCraft");
    // F5 asks for the run: the reason of the external function is not the reason of this one.
    harness.key_press(Key::F5);
    steps(&mut harness, 4);
    let asked = harness.state().host.sent.borrow().iter().any(|(id, params)| id == "run.start" && params["function"] == json!("doubled"));
    assert!(asked, "the run of `doubled` is asked for");
}

/// A press and a release of the primary button at `at`, with `modifiers`.
fn click_at(harness: &mut Harness<'_, State>, at: egui::Pos2, modifiers: egui::Modifiers) {
    click_with(harness, at, egui::PointerButton::Primary, modifiers);
}

/// The two clicks on a terminal that start a wire (notation 2.6): the first selects it.
fn start_wire_at(harness: &mut Harness<'_, State>, at: egui::Pos2) {
    click_at(harness, at, egui::Modifiers::NONE);
    click_at(harness, at, egui::Modifiers::NONE);
}

/// A press and release of `button` at `at`, with `modifiers` held.
fn click_with(harness: &mut Harness<'_, State>, at: egui::Pos2, button: egui::PointerButton, modifiers: egui::Modifiers) {
    let events = &mut harness.input_mut().events;
    events.push(egui::Event::ModifiersChanged(modifiers));
    events.push(egui::Event::PointerMoved(at));
    events.push(egui::Event::PointerButton { pos: at, button, pressed: true, modifiers });
    steps(harness, 1);
    harness.input_mut().events.push(egui::Event::PointerButton { pos: at, button, pressed: false, modifiers });
    steps(harness, 1);
    harness.input_mut().events.push(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
    steps(harness, 3);
}

/// A click at `at`, frame by frame: what was put on the clipboard meanwhile, and whether the platform was asked for its text,
/// which gets `clipboard`.
fn click_watching(harness: &mut Harness<'_, State>, at: egui::Pos2, clipboard: &str) -> (Option<String>, bool) {
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    let (mut copied, mut asked) = (None, false);
    for frame in 0..14 {
        let events = &mut harness.input_mut().events;
        match frame {
            0 => events.push(egui::Event::PointerMoved(at)),
            2 => events.push(button(true)),
            3 => events.push(button(false)),
            _ => {}
        }
        steps(harness, 1);
        let output = harness.output();
        for command in &output.platform_output.commands {
            if let egui::OutputCommand::CopyText(text) = command {
                copied = Some(text.clone());
            }
        }
        let mut commands = output.viewport_output.values().flat_map(|viewport| &viewport.commands);
        if commands.any(|command| matches!(command, egui::ViewportCommand::RequestPaste)) {
            asked = true;
            harness.input_mut().events.push(egui::Event::Paste(clipboard.to_owned()));
        }
    }
    (copied, asked)
}

/// A right click at `at`, on the screen, and the frames that open its menu.
fn right_click(harness: &mut Harness<'_, State>, at: egui::Pos2) {
    click_with(harness, at, egui::PointerButton::Secondary, egui::Modifiers::NONE);
    steps(harness, 2);
}

/// From the units of the drawing to the screen, by the box of the node `name`, which AccessKit names `label`.
fn screen_of(harness: &Harness<'_, State>, name: &str, label: &str) -> impl Fn(egui::Pos2) -> egui::Pos2 + use<> {
    use egui_kittest::kittest::NodeT as _;
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let rect = harness.query_all_by_label(label).find(|node| node.accesskit_node().role() == egui::accesskit::Role::ListBoxOption).unwrap().rect();
    screen_around(&drawing, name, rect)
}

/// From the units of a drawing to the screen, where the element `name` is at `rect`.
fn screen_around(drawing: &labcraft_diagram::Drawing, name: &str, rect: egui::Rect) -> impl Fn(egui::Pos2) -> egui::Pos2 + use<> {
    let placed = drawing.placed.iter().find(|placed| placed.name == name).unwrap();
    let scale = rect.width() / (placed.width as f32 / 100.0);
    let origin = rect.min - egui::vec2(placed.x as f32, placed.y as f32) / 100.0 * scale;
    move |at: egui::Pos2| origin + at.to_vec2() * scale
}

/// The element of the canvas of this name in the tree of AccessKit: its centre, and whether it is selected.
fn canvas_element(harness: &Harness<'_, State>, name: &str) -> (egui::Pos2, bool) {
    use egui_kittest::kittest::NodeT as _;
    let node = harness
        .query_all_by_label(name)
        .find(|node| node.accesskit_node().role() == egui::accesskit::Role::ListBoxOption)
        .unwrap_or_else(|| panic!("no element `{name}` on the canvas"));
    (node.rect().center(), node.accesskit_node().is_selected() == Some(true))
}

fn selection(harness: &Harness<'_, State>) -> labcraft_engine::view::Selection {
    harness.state().host.session.borrow().view().main.selection.clone()
}

/// What the window put on the clipboard in the next frames.
fn copied(harness: &mut Harness<'_, State>) -> Option<String> {
    let mut found = None;
    for _ in 0..6 {
        steps(harness, 1);
        for command in &harness.output().platform_output.commands {
            if let egui::OutputCommand::CopyText(text) = command {
                found = Some(text.clone());
            }
        }
    }
    found
}

#[test]
fn a_click_on_a_node_selects_it_in_the_session_and_the_inspector_and_the_keys_follow() {
    let mut harness = harness(fake());
    steps(&mut harness, 4);
    // Each node of the canvas is an element of the tree, named by its name and what it calls (notation 2.6).
    let (on_a, selected) = canvas_element(&harness, "a, core.mul");
    assert!(!selected);
    click_at(&mut harness, on_a, egui::Modifiers::NONE);
    // The session holds the selection (`view.select`); the canvas and the inspector show what it holds.
    let held = selection(&harness);
    assert_eq!((held.function.as_str(), held.nodes.as_slice()), ("main", ["a".to_owned()].as_slice()));
    assert!(canvas_element(&harness, "a, core.mul").1, "the element says it is selected");
    assert_eq!(inspector::position(&harness), Some("Automatic"), "the inspector of the node says where it is");
    assert!(harness.query_all_by_label("core.mul").count() == 2, "and what it calls, as the help under it");
    // Shift and a click on `y`: both, and the inspector counts them.
    let (on_y, _) = canvas_element(&harness, "y, core.add");
    click_at(&mut harness, on_y, egui::Modifiers::SHIFT);
    assert_eq!(selection(&harness).nodes, ["a", "y"]);
    assert!(harness.query_by_label("2 nodes").is_some());
    // The canvas has the keyboard: Escape selects nothing, Ctrl+A every node of the frame.
    harness.key_press(egui::Key::Escape);
    steps(&mut harness, 3);
    assert!(selection(&harness).nodes.is_empty());
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    steps(&mut harness, 3);
    assert_eq!(selection(&harness).nodes, ["a", "y"]);
    shot(&mut harness, "selection");
}

#[test]
fn a_text_field_keeps_its_keys_once_the_canvas_has_lost_the_focus() {
    let mut harness = harness(fake());
    steps(&mut harness, 4);
    let (on_a, _) = canvas_element(&harness, "a, core.mul");
    click_at(&mut harness, on_a, egui::Modifiers::NONE);
    assert_eq!(selection(&harness).nodes, ["a"]);
    // The field of the command palette takes the focus: Ctrl+A is its own, not the canvas's (notation 2.6: the focus
    // decides).
    palette_key(&mut harness);
    steps(&mut harness, 3);
    // The field of the palette has the focus; the fields of the inspector (X, Y) are text inputs too.
    use egui_kittest::kittest::NodeT as _;
    let focused = harness.query_all_by_role(egui::accesskit::Role::TextInput).any(|node| node.accesskit_node().is_focused());
    assert!(focused, "the field of the palette");
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    steps(&mut harness, 3);
    assert_eq!(selection(&harness).nodes, ["a"], "Ctrl+A in the field selects no node");
}

/// A function that no longer draws keeps its last drawing, read only, under a band that names its first error and shows
/// `Problems`; the band goes when it draws again (ide.md 3).
#[test]
fn a_function_that_no_longer_draws_keeps_its_drawing_under_a_band_until_it_draws_again() {
    let mut harness = harness(fake());
    steps(&mut harness, 4);
    let band = "Not drawn since the last change";
    assert!(harness.query_by_label(band).is_none());
    // `a` selected before: the session keeps it on the drawing kept.
    let (on_a, _) = canvas_element(&harness, "a, core.mul");
    click_at(&mut harness, on_a, egui::Modifiers::NONE);
    assert_eq!(selection(&harness).nodes, ["a"]);
    // `a` is defined twice, `LC2012`, which the drawing cannot get past (cli.md 7.1).
    let broken = MAIN.replace("core.mul(x, 2.0)", "core.mul(x, 2.0)\n    a = core.mul(x, 3.0)");
    harness.state().host.session.borrow_mut().execute("file.write", &json!({ "path": "main.lcf", "text": broken })).unwrap();
    harness.state().host.session.borrow_mut().files_changed();
    steps(&mut harness, 4);
    assert!(harness.state().host.session.borrow().view().main.kept);
    assert!(harness.query_by_label(band).is_some(), "the band");
    // Its first error: the message, then the code and the place of the second `a`, line 7, column 5 of the text written above.
    let first = "`a` is defined twice in this body  ·  LC2012  7:5";
    assert!(harness.query_by_label(first).is_some(), "the first error");
    // "Show in Problems" brings `Problems` forward, from behind `Run`, and back once its area is folded.
    click_role(&mut harness, "Run", egui::accesskit::Role::Tab);
    assert!(harness.query_by_label("Errors only").is_none());
    harness.query_by_label("Show in Problems ›").expect("the end of the band").click();
    steps(&mut harness, 4);
    assert!(harness.query_by_label("Errors only").is_some(), "Problems in front");
    shot(&mut harness, "kept");
    run_in_palette(&mut harness, "view.toggle_panel {\"panel\": \"problems\", \"on\": false}");
    steps(&mut harness, 3);
    assert!(harness.query_by_label("Errors only").is_none(), "its area is folded");
    harness.query_by_label("Show in Problems ›").expect("the end of the band").click();
    steps(&mut harness, 4);
    assert!(harness.query_by_label("Errors only").is_some(), "Problems shown again");
    // Read only: a click on a node of the drawing kept changes nothing, and Delete, from its key or the palette, on the
    // selection kept, edits nothing.
    let (on_y, _) = canvas_element(&harness, "y, core.add");
    click_at(&mut harness, on_y, egui::Modifiers::NONE);
    assert_eq!(selection(&harness).nodes, ["a"], "the drawing kept is not the file: no gesture on it");
    harness.key_press(Key::Delete);
    steps(&mut harness, 3);
    // `ide.delete`: Delete from the palette, on the selection.
    let delete = "ide.delete";
    run_in_palette(&mut harness, delete);
    steps(&mut harness, 3);
    assert_eq!(text_of(&harness, "/p/main.lcf"), broken, "nothing of the window edits it");
    // Drawn again: the band goes, and the same command edits the file.
    harness.state().host.session.borrow_mut().execute("file.write", &json!({ "path": "main.lcf", "text": MAIN })).unwrap();
    harness.state().host.session.borrow_mut().files_changed();
    steps(&mut harness, 4);
    assert!(harness.query_by_label(band).is_none(), "the band goes");
    // The palette stays open on the refusal.
    harness.key_press(Key::Escape);
    steps(&mut harness, 3);
    let (on_y, _) = canvas_element(&harness, "y, core.add");
    click_at(&mut harness, on_y, egui::Modifiers::NONE);
    assert_eq!(selection(&harness).nodes, ["y"], "and the drawing can be edited again");
    run_in_palette(&mut harness, delete);
    steps(&mut harness, 3);
    assert_ne!(text_of(&harness, "/p/main.lcf"), MAIN, "the command that was refused");
}

fn text_of(harness: &Harness<'_, State>, path: &str) -> String {
    String::from_utf8(harness.state().host.memory.get(path).unwrap()).unwrap()
}

/// "Surround with ▸" of the context menu of a node, each kind in turn (notation 2.6, #328): the list of values stays open
/// for the value typed, even when the item chosen lies outside it (`for` does here: without the fix of #328, its list
/// closed in the frame it opened). The bodies written by hand from commands.md 9.6: the node
/// in the first arm, which yields it under the name `a2` (N-14), the other arm a hole; a loop collects it, a `for` over a
/// range names its clause `i`, a `loop` has `until ?`. The `layout` that follows is not read.
#[test]
fn surround_with_from_the_context_menu_makes_each_kind() {
    use egui_kittest::kittest::NodeT as _;
    let main =
        "labcraft 1\n\nuse core\n\nfn main(x: f64, ok: bool, e: error = none) -> (y: f64) {\n    a = core.mul(x, 2.0)\n    y = core.add(a, 1.0)\n}\n";
    let head = "labcraft 1\n\nuse core\n\nfn main(x: f64, ok: bool, e: error = none) -> (y: f64) {\n";
    let inner = "            a2 = core.mul(x, 2.0)\n";
    let cases = [
        (
            "match",
            "ok",
            format!("    a = match ok {{\n        true => {{\n{inner}            yield a2\n        }}\n        false => yield ?\n    }}\n"),
        ),
        (
            "handle",
            "e",
            format!("    a = handle e {{\n        ok => {{\n{inner}            yield a2\n        }}\n        _(other) => yield ?\n    }}\n"),
        ),
        ("for", "0..3", "    a = for i in 0..3 {\n        a2 = core.mul(x, 2.0)\n        collect a2\n    }\n".to_owned()),
        ("loop", "", "    a = loop {\n        a2 = core.mul(x, 2.0)\n        collect a2\n        until ?\n    }\n".to_owned()),
    ];
    for (kind, typed, body) in cases {
        let mut harness = harness(fake_with(&[("/p/main.lcf", main)]));
        steps(&mut harness, 4);
        let (on_a, _) = canvas_element(&harness, "a, core.mul");
        let button =
            |pressed| egui::Event::PointerButton { pos: on_a, button: egui::PointerButton::Secondary, pressed, modifiers: egui::Modifiers::NONE };
        harness.input_mut().events.extend([egui::Event::PointerMoved(on_a), button(true)]);
        steps(&mut harness, 1);
        harness.input_mut().events.push(button(false));
        steps(&mut harness, 3);
        let submenu = harness.get_by_label("Surround with").rect().center();
        harness.input_mut().events.push(egui::Event::PointerMoved(submenu));
        steps(&mut harness, 4);
        let item = harness
            .query_all_by_label_contains(kind)
            .find(|node| {
                let node = node.accesskit_node();
                // The entry of a kind that asks for something first ends with "…".
                node.role() == egui::accesskit::Role::Button && node.label().is_some_and(|label| label.trim_end_matches('…') == kind)
            })
            .unwrap_or_else(|| panic!("no item `{kind}` under Surround with"))
            .rect()
            .center();
        click_at(&mut harness, item, egui::Modifiers::NONE);
        if !typed.is_empty() {
            shot(&mut harness, &format!("surround-{kind}"));
            type_then_enter(&mut harness, typed);
        }
        let text = text_of(&harness, "/p/main.lcf");
        let function = format!("{head}{body}    y = core.add(a, 1.0)\n}}\n");
        let rest = text.strip_prefix(&function).unwrap_or_else(|| panic!("surround with {kind}:\n{text}"));
        assert!(rest.is_empty() || rest.starts_with("\nlayout {"), "surround with {kind}:\n{text}");
    }
}

/// "Make a function…" of the context menu of a node (notation 2.6, commands.md 9.8): the field of its name opens with
/// `new_function` selected, so that what one types replaces it; a name taken keeps it open with the reason, and Enter on
/// a free one makes the function and the call. The texts written by hand from 9.8: `x` enters, `a` leaves, read by `y`.
/// The `layout` that follows is not read.
#[test]
fn make_a_function_from_the_context_menu_asks_its_name() {
    let main = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    a = core.mul(x, 2.0)\n    y = core.add(a, 1.0)\n}\n";
    let mut harness = harness(fake_with(&[("/p/main.lcf", main)]));
    steps(&mut harness, 4);
    let (on_a, _) = canvas_element(&harness, "a, core.mul");
    let button =
        |pressed| egui::Event::PointerButton { pos: on_a, button: egui::PointerButton::Secondary, pressed, modifiers: egui::Modifiers::NONE };
    harness.input_mut().events.extend([egui::Event::PointerMoved(on_a), button(true)]);
    steps(&mut harness, 1);
    harness.input_mut().events.push(button(false));
    steps(&mut harness, 3);
    let item = harness.get_by_label("Make a function…").rect().center();
    click_at(&mut harness, item, egui::Modifiers::NONE);
    steps(&mut harness, 3);
    assert!(harness.query_all_by_value("new_function").next().is_some(), "the name proposed");
    shot(&mut harness, "make-a-function");
    // `main` is taken: the field stays, and says why.
    type_then_enter(&mut harness, "main");
    assert_eq!(text_of(&harness, "/p/main.lcf"), main);
    assert!(harness.query_by_label_contains("`main` is the name of a function").is_some(), "the reason under the field");
    type_then_enter(&mut harness, "doubled");
    let caller = text_of(&harness, "/p/main.lcf");
    let body = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    a = doubled(x)\n    y = core.add(a, 1.0)\n}\n";
    assert!(caller.strip_prefix(body).is_some_and(|rest| rest.is_empty() || rest.starts_with("\nlayout {")), "{caller}");
    let made = text_of(&harness, "/p/doubled.lcf");
    let new = "labcraft 1\n\nuse core\n\nfn doubled(x: f64) -> (a: f64) {\n    a = core.mul(x, 2.0)\n}\n";
    assert!(made.strip_prefix(new).is_some_and(|rest| rest.is_empty() || rest.starts_with("\nlayout {")), "{made}");
}

/// A drag of the primary button from `from` to `to`, over a few frames.
fn drag_from(harness: &mut Harness<'_, State>, from: egui::Pos2, to: egui::Pos2) {
    drag_holding(harness, from, to, Modifiers::NONE);
}

/// [`drag_from`], `modifiers` held from its start to its drop.
fn drag_holding(harness: &mut Harness<'_, State>, from: egui::Pos2, to: egui::Pos2, modifiers: Modifiers) {
    let button = |at, pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers };
    for events in [
        vec![egui::Event::PointerMoved(from), button(from, true)],
        vec![egui::Event::PointerMoved(from + (to - from) / 2.0)],
        vec![egui::Event::PointerMoved(to)],
        vec![egui::Event::PointerMoved(to), button(to, false)],
    ] {
        harness.input_mut().events.push(egui::Event::ModifiersChanged(modifiers));
        harness.input_mut().events.extend(events);
        steps(harness, 1);
    }
    harness.input_mut().events.push(egui::Event::ModifiersChanged(Modifiers::NONE));
    steps(harness, 4);
}

#[test]
fn a_node_dragged_is_fixed_where_it_goes_and_its_fixed_position_is_removed_from_the_inspector() {
    let mut harness = harness(fake());
    steps(&mut harness, 4);
    let before = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let a = before.placed.iter().position(|placed| placed.name == "a").unwrap();
    let (x, y) = before.in_frame(a).unwrap();
    let (on_a, _) = canvas_element(&harness, "a, core.mul");
    drag_from(&mut harness, on_a, on_a + egui::vec2(60.0, 40.0));
    // The drag selected `a`, and moved it: its entry of `layout`, the only line that changed (scenario 5), right and down,
    // on the grid of 8 of its frame (notation 2.4, 2.6, #327).
    assert_eq!(selection(&harness).nodes, ["a"]);
    let text = text_of(&harness, "/p/main.lcf");
    let entry = text.strip_prefix(MAIN).unwrap_or_else(|| panic!("only `layout` added: {text}"));
    let at = entry.strip_prefix("\nlayout {\n    node a at (").and_then(|rest| rest.strip_suffix(")\n}\n")).unwrap_or_else(|| panic!("{entry}"));
    let (x1, y1) = at.split_once(", ").map(|(x, y)| (x.parse::<i64>().unwrap(), y.parse::<i64>().unwrap())).unwrap();
    let (dx, dy) = (x1 - (x + 50).div_euclid(100), y1 - (y + 50).div_euclid(100));
    assert!(dx > 0 && dy > 0 && x1 % 8 == 0 && y1 % 8 == 0, "moved by ({dx}, {dy}) to ({x1}, {y1})");
    // The session drew it again, fixed there: the inspector says so, and removing the fixed position gives the file back.
    harness.state().host.session.borrow_mut().files_changed();
    steps(&mut harness, 4);
    assert_eq!(inspector::position(&harness), Some("Fixed"), "the inspector says the node is fixed");
    click_role(&mut harness, "Automatic", egui::accesskit::Role::Button);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, "/p/main.lcf"), MAIN);
    shot(&mut harness, "move");
}

/// A wire dragged from the output of `a` to the constant `1.0` of `y` replaces the constant (notation 2.4, 2.6): one
/// `wire.connect`, the line of `y` alone changes, written by hand from spec 5.1. The terminals are elements of the tree of
/// AccessKit, named as notation 2.6 says.
#[test]
fn a_wire_dragged_between_two_terminals_is_written() {
    let mut harness = harness(fake());
    steps(&mut harness, 4);
    let (from, _) = canvas_element(&harness, "output result of a, f64");
    let (to, _) = canvas_element(&harness, "input b of y, f64, constant 1.0");
    drag_from(&mut harness, from, to);
    let wired = MAIN.replace("y = core.add(a, 1.0)", "y = core.add(a, a)");
    assert_eq!(text_of(&harness, "/p/main.lcf"), wired);
    shot(&mut harness, "wire");
}

/// A field of a template that no argument gives yet has its terminal, and a wire dragged onto it gives the field by its
/// name (spec 5.4, commands.md 9.4, #475): the text written by hand from R-11, the named argument after the template.
/// The `layout` that follows is not read.
#[test]
fn a_wire_dragged_to_a_field_of_a_template_gives_that_field() {
    let main = "labcraft 1\n\nuse string\n\nfn main(x: f64) -> (t: string) {\n    t = string.format(\"{a} {b:.4}\")\n}\n";
    let mut harness = harness(fake_with(&[("/p/main.lcf", main)]));
    steps(&mut harness, 4);
    let (from, _) = canvas_element(&harness, "input x, f64");
    let (to, _) = canvas_element(&harness, "input b of t, required input, not wired");
    drag_from(&mut harness, from, to);
    let text = text_of(&harness, "/p/main.lcf");
    let wired = "labcraft 1\n\nuse string\n\nfn main(x: f64) -> (t: string) {\n    t = string.format(\"{a} {b:.4}\", b: x)\n}\n";
    assert!(text.strip_prefix(wired).is_some_and(|rest| rest.is_empty() || rest.starts_with("\nlayout {")), "{text}");
}

/// Types `text` into the field that has the keyboard, then Enter.
fn type_then_enter(harness: &mut Harness<'_, State>, text: &str) {
    harness.input_mut().events.push(egui::Event::Text(text.to_owned()));
    steps(harness, 2);
    harness.key_press(Key::Enter);
    steps(harness, 4);
}

fn undo(harness: &mut Harness<'_, State>) {
    harness.state().host.session.borrow_mut().execute("history.undo", &json!({})).unwrap();
    steps(harness, 2);
}

/// A wire from the output of `a` dropped on the empty canvas opens quick insertion, filtered; `core.abs` chosen falls
/// there, already wired, in one step (notation 2.6): its line, read from `a`, and its `node … at` entry (spec 11).
#[test]
fn a_wire_dropped_on_the_empty_canvas_inserts_a_node_already_wired() {
    let mut harness = harness(fake());
    steps(&mut harness, 4);
    let (from, _) = canvas_element(&harness, "output result of a, f64");
    drag_from(&mut harness, from, from + egui::vec2(40.0, 200.0));
    assert!(harness.query_by_label("core.abs").is_some(), "the list holds what takes the wire");
    assert!(harness.query_by_label("core.not").is_none(), "and not what refuses it");
    shot(&mut harness, "quick-insertion");
    type_then_enter(&mut harness, "abs");
    let text = text_of(&harness, "/p/main.lcf");
    let body = text.split("\nlayout {").next().unwrap_or_default();
    assert_eq!(body, MAIN.replace("    y = core.add(a, 1.0)\n", "    abs = core.abs(a)\n    y = core.add(a, 1.0)\n"));
    assert!(text.contains("\nlayout {\n    node abs at ("), "{text}");
    undo(&mut harness);
    assert_eq!(text_of(&harness, "/p/main.lcf"), MAIN, "one step");
}

/// Space with one node selected (autopatch): the node falls to its right, its first input wired from the first output of
/// the node selected (notation 2.6).
#[test]
fn space_on_a_node_selected_inserts_its_next_node_wired_to_it() {
    let mut harness = harness(fake());
    steps(&mut harness, 4);
    let (on_a, _) = canvas_element(&harness, "a, core.mul");
    click_at(&mut harness, on_a, Modifiers::NONE);
    harness.key_press(Key::Space);
    steps(&mut harness, 3);
    type_then_enter(&mut harness, "abs");
    let text = text_of(&harness, "/p/main.lcf");
    assert!(text.contains("    a = core.mul(x, 2.0)\n    abs = core.abs(a)\n    y = core.add(a, 1.0)\n"), "{text}");
}

/// Space with `t` selected, the last node of a loop, 48 from whose right side is past the edge of the loop: the node falls in
/// the loop, which sees `t`, wired to it, in one step (notation 2.6, #1164).
#[test]
fn space_on_a_node_at_the_right_edge_of_a_loop_stays_in_the_loop() {
    // The loop gives nothing: no name of an output keeps room at its right edge.
    let text = "labcraft 1\n\nuse core\n\nfn main(xs: [f64], k: f64) -> (y: f64) {\n    #all: _ = for x in xs {\n        t = core.mul(x, k)\n    }\n    y = core.abs(k)\n}\n";
    let mut harness = harness(fake_with(&[("/p/main.lcf", text)]));
    steps(&mut harness, 4);
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let t = drawing.placed.iter().find(|placed| placed.name == "t").unwrap();
    let (left, _, width, _) = drawing.bodies[t.body].frame;
    assert!(t.x + t.width + 4_800 > left + width, "past the edge of the loop: {} and {}", t.x + t.width, left + width);
    let (on_t, _) = canvas_element(&harness, "t, core.mul");
    click_at(&mut harness, on_t, Modifiers::NONE);
    harness.key_press(Key::Space);
    steps(&mut harness, 3);
    type_then_enter(&mut harness, "abs");
    let after = text_of(&harness, "/p/main.lcf");
    let line = "        t = core.mul(x, k)\n";
    assert_eq!(after.split("\nlayout {").next(), Some(text.replace(line, &format!("{line}        abs = core.abs(t)\n")).as_str()));
    undo(&mut harness);
    assert_eq!(text_of(&harness, "/p/main.lcf"), text, "one step");
}

/// Space with a wire selected: the node goes into it (`node.add` with `into`), placed automatically (notation 2.6); the
/// lines in the order of spec 5.2.
#[test]
fn space_on_a_wire_selected_inserts_a_node_into_it() {
    let mut harness = harness(fake());
    steps(&mut harness, 4);
    let (on_a, _) = canvas_element(&harness, "a, core.mul");
    click_at(&mut harness, on_a, Modifiers::NONE);
    harness.state().host.session.borrow_mut().execute("view.select", &json!({ "function": "main", "wires": ["a -> y.a"] })).unwrap();
    steps(&mut harness, 3);
    harness.key_press(Key::Space);
    steps(&mut harness, 3);
    assert!(harness.query_by_label("core.lt").is_none(), "what gives no number back does not go into the wire");
    type_then_enter(&mut harness, "abs");
    let wired = MAIN.replace("    y = core.add(a, 1.0)\n", "    abs = core.abs(a)\n    y = core.add(abs, 1.0)\n");
    assert_eq!(text_of(&harness, "/p/main.lcf"), wired);
}

const WAITING: &str = "labcraft 1

fn waiting(setpoint: notifier<f64>, level: notifier<f64>) -> (y: f64) {
    kept = events {
        setpoint(got) => yield got
        level(got) => yield got
    }
    y = kept
}
";

/// Delete on the wire of the notifier of an arm sends nothing: the arm writes its source (commands.md 9.2). On a `yield`
/// that two arms give, it sends the arm with the name (`wire.disconnect`), and that `yield` alone gets a hole (9.1).
#[test]
fn delete_names_the_arm_of_a_yield_and_leaves_the_source_of_an_arm() {
    let mut harness = harness(fake_with(&[("/p/waiting.lcf", WAITING)]));
    harness.get_by_label("waiting").click();
    steps(&mut harness, 4);
    let select = |harness: &mut Harness<'_, State>, wire: Value| {
        harness.state().host.session.borrow_mut().execute("view.select", &json!({ "function": "waiting", "wires": [wire] })).unwrap();
        steps(harness, 3);
    };
    select(&mut harness, json!("setpoint -> kept.source.setpoint"));
    run_in_palette(&mut harness, "ide.delete");
    shot(&mut harness, "source_of_an_arm_deleted");
    assert_eq!(text_of(&harness, "/p/waiting.lcf"), WAITING);
    assert!(
        !harness.state().host.sent.borrow().iter().any(|(id, params)| id == "wire.disconnect" || params.to_string().contains("wire.disconnect")),
        "nothing is sent"
    );
    // The arm shown is the first: its `yield` is the one drawn.
    select(&mut harness, json!({ "wire": "got -> kept", "arm": "setpoint" }));
    shot(&mut harness, "yield_of_an_arm_selected");
    select(&mut harness, json!({ "wire": "got -> kept", "arm": "level" }));
    assert_eq!(selection(&harness).wires, [labcraft_types::WireName::in_arm("got -> kept", "level(got)")]);
    run_in_palette(&mut harness, "ide.delete");
    assert_eq!(text_of(&harness, "/p/waiting.lcf"), WAITING.replace("level(got) => yield got", "level(got) => yield ?"));
}

/// Delete removes the node selected, with its wires, in one step (notation 2.6, commands.md 6.7).
#[test]
fn delete_removes_the_node_selected() {
    let mut harness = harness(fake());
    steps(&mut harness, 4);
    let (on_a, _) = canvas_element(&harness, "a, core.mul");
    click_at(&mut harness, on_a, Modifiers::NONE);
    harness.key_press(Key::Delete);
    steps(&mut harness, 4);
    let text = text_of(&harness, "/p/main.lcf");
    assert!(!text.contains("core.mul") && text.contains("    y = core.add("), "the node goes, its reader stays: {text}");
    undo(&mut harness);
    assert_eq!(text_of(&harness, "/p/main.lcf"), MAIN);
}

/// Backspace removes the wire selected: the input it reached gets a hole, which keeps the place of the positional argument
/// after it (spec 5.1, commands.md `wire.disconnect`), one step.
#[test]
fn backspace_removes_the_wire_selected() {
    let mut harness = harness(fake());
    steps(&mut harness, 4);
    let (on_a, _) = canvas_element(&harness, "a, core.mul");
    click_at(&mut harness, on_a, Modifiers::NONE);
    harness.state().host.session.borrow_mut().execute("view.select", &json!({ "function": "main", "wires": ["a -> y.a"] })).unwrap();
    steps(&mut harness, 3);
    harness.key_press(Key::Backspace);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, "/p/main.lcf"), MAIN.replace("core.add(a, 1.0)", "core.add(?, 1.0)"));
    undo(&mut harness);
    assert_eq!(text_of(&harness, "/p/main.lcf"), MAIN, "one step");
}

/// Space with nothing selected: the list holds everything, and the node falls where the pointer is, unwired (notation 2.6).
#[test]
fn space_on_the_empty_canvas_inserts_a_node_where_the_pointer_is() {
    let mut harness = harness(fake());
    steps(&mut harness, 4);
    let (on_a, _) = canvas_element(&harness, "a, core.mul");
    click_at(&mut harness, on_a + egui::vec2(40.0, 200.0), Modifiers::NONE);
    harness.key_press(Key::Space);
    steps(&mut harness, 3);
    assert!(harness.query_by_label("core").is_some() && harness.query_by_label("What takes this value").is_none(), "no wire filters the list");
    type_then_enter(&mut harness, "abs");
    let text = text_of(&harness, "/p/main.lcf");
    let body = text
        .split(
            "
layout {",
        )
        .next()
        .unwrap_or_default();
    assert_eq!(
        body,
        MAIN.replace(
            "    y = core.add(a, 1.0)
",
            "    abs = core.abs()
    y = core.add(a, 1.0)
"
        )
    );
    assert!(
        text.contains(
            "
layout {
    node abs at ("
        ),
        "{text}"
    );
}

/// With autopatch turned off, Space on a node selected inserts the node unwired (notation 2.6).
#[test]
fn without_autopatch_space_on_a_node_inserts_it_unwired() {
    let mut harness = harness_with(fake(), prefs_with(labcraft_engine::settings::AUTOPATCH, json!(false)));
    steps(&mut harness, 4);
    let (on_a, _) = canvas_element(&harness, "a, core.mul");
    click_at(&mut harness, on_a, Modifiers::NONE);
    harness.key_press(Key::Space);
    steps(&mut harness, 3);
    type_then_enter(&mut harness, "abs");
    let text = text_of(&harness, "/p/main.lcf");
    assert!(
        text.contains(
            "    abs = core.abs()
"
        ),
        "{text}"
    );
}

/// A wire drawn back from the constant of an input, dropped on the empty canvas: text that reads as a constant is the
/// first row, and Enter adds it as a named constant wired to the input (notation 2.6, `constant.add`): its line between
/// `a` and `y` in the order of spec 5.2.
#[test]
fn a_constant_typed_in_the_list_goes_on_the_input() {
    let mut harness = harness(fake());
    steps(&mut harness, 4);
    let (from, _) = canvas_element(&harness, "input b of y, f64, constant 1.0");
    drag_from(&mut harness, from, from + egui::vec2(-200.0, 200.0));
    type_then_enter(&mut harness, "2.5");
    assert_eq!(
        text_of(&harness, "/p/main.lcf")
            .split(
                "
layout {"
            )
            .next()
            .unwrap_or_default(),
        MAIN.replace(
            "    y = core.add(a, 1.0)
",
            "    constant = 2.5
    y = core.add(a, constant)
"
        )
    );
}

/// A function of the panel `Palette` dragged onto the canvas: on the empty canvas, a node fixed where it falls; onto a
/// wire that it can take, the node goes into the wire, fixed where it falls too (notation 2.5).
#[test]
fn a_function_dragged_from_the_palette_is_added_where_it_falls_or_into_a_wire() {
    let mut harness = harness(fake());
    steps(&mut harness, 4);
    use egui_kittest::kittest::NodeT as _;
    let (from, _) = canvas_element(&harness, "output result of a, f64");
    let (to, _) = canvas_element(&harness, "input a of y, wired from a");
    // `Palette` is the tab behind `Project` (ide.md 2).
    let tab = harness.query_all_by_label("Palette").map(|node| node.rect().center()).next().unwrap();
    click_at(&mut harness, tab, Modifiers::NONE);
    let field =
        harness.query_all_by_role(egui::accesskit::Role::TextInput).find(|node| node.accesskit_node().placeholder() == Some("Search a function"));
    let Some(field) = field.map(|node| node.rect().center()) else {
        let found: Vec<String> =
            harness.query_all_by_role(egui::accesskit::Role::TextInput).map(|node| format!("{:?}", node.accesskit_node())).collect();
        panic!("the palette is open: {found:#?}")
    };
    click_at(&mut harness, field, Modifiers::NONE);
    harness.input_mut().events.push(egui::Event::Text("core.abs".to_owned()));
    steps(&mut harness, 3);
    let row = |harness: &Harness<'_, State>| harness.query_all_by_label("core.abs").map(|node| node.rect().center()).next().unwrap();
    let start = row(&harness);
    drag_from(&mut harness, start, from + (to - from) / 2.0);
    let wired = MAIN.replace("    y = core.add(a, 1.0)\n", "    abs = core.abs(a)\n    y = core.add(abs, 1.0)\n");
    // Into the wire, and fixed where it fell, as its ghost showed it (`node.add` with `into` and `at`).
    let text = text_of(&harness, "/p/main.lcf");
    assert!(
        text.starts_with(&wired)
            && text.contains(
                "
layout {
    node abs at ("
            ),
        "{text}"
    );
    undo(&mut harness);
    let start = row(&harness);
    drag_from(&mut harness, start, from + egui::vec2(40.0, 200.0));
    let text = text_of(&harness, "/p/main.lcf");
    assert!(text.contains("    abs = core.abs()\n") && text.contains("\nlayout {\n    node abs at ("), "{text}");
}

/// A function of a library with a mask (spec 11.3), whose block the view `Block` shows (ide.md 3).
const SET: &str = "labcraft 1

use core

fn set(x: f64, n: f64) -> (y: f64) {
    y = core.add(x, n)
}

terminals {
    top 5
    top 3 n
}
";
const PSU: &str = "[mask]
band = \"PSU\"
color = \"#B45309\"
";

fn block_harness() -> Harness<'static, State> {
    let mut harness = harness(fake_with(&[("/p/psu/set.lcf", SET), ("/p/psu/labcraft.toml", PSU)]));
    let host = &harness.state().host;
    host.send("view.show_function", json!({ "function": "psu.set" })).take().unwrap().unwrap();
    host.send("view.set_view", json!({ "function": "psu.set", "view": "block" })).take().unwrap().unwrap();
    steps(&mut harness, 6);
    harness
}

#[test]
fn the_view_block_shows_the_block_and_what_comes_from_the_mask() {
    let mut harness = block_harness();
    for label in ["Outline", "Band", "Top", "Colour", "Fill", "Stroke", "Reset the block", "Real size"] {
        assert!(harness.query_by_label_contains(label).is_some(), "no `{label}`");
    }
    // By its whole name: the toggle of the left area and the left bar have the word too.
    assert!(harness.query_by_label("Left").is_some());
    // The colour of the mask, said to come from it.
    assert!(harness.query_by_label_contains("#B45309").is_some());
    assert!(harness.query_by_label_contains("from the mask of psu").is_some());
    shot(&mut harness, "block");
}

#[test]
fn the_template_chosen_in_the_view_block_writes_the_outline() {
    let mut harness = block_harness();
    // The first list of the view: the outline.
    harness.query_all_by_role(egui::accesskit::Role::ComboBox).next().expect("the list of the outline").click();
    steps(&mut harness, 3);
    harness.get_by_label("D").click();
    steps(&mut harness, 6);
    let text = text_of(&harness, "/p/psu/set.lcf");
    assert!(
        text.contains(
            "outline {
    template d
}"
        ),
        "{text}"
    );
    // The drawing that the session publishes holds the block as the file now says it.
    harness.state().host.session.borrow_mut().files_changed();
    steps(&mut harness, 4);
    let view = harness.state().host.snapshot().view;
    let own = view.main.drawing.as_ref().and_then(|drawing| drawing.block.as_ref()).expect("the block of the drawing");
    assert_eq!(own.written.outline, Some(labcraft_diagram::OutlineChoice::Template("d".to_owned())));
    shot(&mut harness, "block-d");
}

#[test]
fn reset_in_the_view_block_removes_the_sections() {
    let mut harness = block_harness();
    harness.get_by_label("Reset the block").click();
    steps(&mut harness, 6);
    let text = text_of(&harness, "/p/psu/set.lcf");
    assert!(!text.contains("terminals {"), "{text}");
}

/// Runs a command of the palette, by its id and its JSON.
fn from_palette(harness: &mut Harness<'_, State>, text: &str) {
    palette_key(harness);
    steps(harness, 3);
    palette_field(harness).type_text(text);
    steps(harness, 2);
    harness.key_press(Key::Enter);
    steps(harness, 4);
}

/// The `Settings` dialog (ide.md 2): a choice and a toggle write the store shown, the user's or the project's, by
/// `settings.set`; the window keeps the keys of the user, which its app writes.
#[test]
fn the_settings_dialog_writes_the_store_of_the_user_or_of_the_project() {
    let mut harness = harness(fake());
    steps(&mut harness, 4);
    // The gear of the top bar.
    harness.get_by_label("Settings…").click();
    steps(&mut harness, 4);
    assert!(harness.query_by_role_and_label(egui::accesskit::Role::Label, "Block fill").is_some(), "open");
    shot(&mut harness, "settings");
    harness.get_by_label("Neutral").click();
    steps(&mut harness, 4);
    let settings = harness.state().host.snapshot().view.settings.clone();
    assert_eq!(settings.user.get("appearance.block_fill"), Some(&json!("neutral")));
    assert_eq!(harness.state().ide.prefs().settings.get("appearance.block_fill"), Some(&json!("neutral")), "kept by the window");
    assert!(harness.state_mut().ide.take_prefs_changed());
    // The switch of the dialog, drawn after the tab `Project` of the dock.
    harness.query_all_by_label("Project").last().unwrap().click();
    steps(&mut harness, 3);
    // Below the fold of the dialog: clicked through accesskit, as a screen reader would.
    harness.get_by_role_and_label(egui::accesskit::Role::CheckBox, "Drag on the empty canvas pans").click_accesskit();
    steps(&mut harness, 4);
    let written = harness.state().host.memory.get("/p/.labcraft/config.toml").map(|bytes| String::from_utf8(bytes).unwrap());
    assert_eq!(written.as_deref(), Some("[editor]\ndrag_pans = true\n"));
    assert!(!harness.state().ide.prefs().settings.contains_key("editor.drag_pans"), "the user's store is not written");
    shot(&mut harness, "settings-project");
    // `Reset` takes the key out of the store shown.
    harness.get_by_label("Reset: Drag on the empty canvas pans").click_accesskit();
    steps(&mut harness, 4);
    let written = harness.state().host.memory.get("/p/.labcraft/config.toml").map(|bytes| String::from_utf8(bytes).unwrap());
    assert_eq!(written.as_deref(), Some(""));
    harness.get_by_label("Close").click();
    steps(&mut harness, 3);
    assert!(harness.query_by_role_and_label(egui::accesskit::Role::Label, "Block fill").is_none(), "closed");
}

/// A search shows the first keys it keeps, from the top of a page scrolled down (ide.md 2).
#[test]
fn a_search_of_the_settings_starts_at_the_top_of_the_page() {
    let mut harness = harness(fake());
    steps(&mut harness, 4);
    harness.get_by_label("Settings…").click();
    steps(&mut harness, 4);
    let top = harness.get_by_role_and_label(egui::accesskit::Role::Label, "Theme").rect().top();
    harness.get_by_role_and_label(egui::accesskit::Role::Button, "AI").click();
    steps(&mut harness, 4);
    let field = harness.query_all_by_role(egui::accesskit::Role::TextInput).last().unwrap();
    field.focus();
    field.type_text("wire");
    steps(&mut harness, 4);
    // The first match, under the heading of `Appearance` as `Theme` was.
    let first = harness.get_by_role_and_label(egui::accesskit::Role::Label, "Color wires by type").rect().top();
    assert!((first - top).abs() < 1.0, "{first} at {top}");
}

/// A toggle of the menus writes the key of the user (commands.md 9.7), through the session when a project is open.
#[test]
fn a_toggle_of_the_menus_writes_the_key_of_the_user() {
    let mut harness = harness(fake());
    steps(&mut harness, 4);
    from_palette(&mut harness, "ide.dark");
    let settings = harness.state().host.snapshot().view.settings.clone();
    assert_eq!(settings.user.get("appearance.theme"), Some(&json!("dark")));
    assert_eq!(harness.state().ide.prefs().settings.get("appearance.theme"), Some(&json!("dark")));
    from_palette(&mut harness, "ide.dark");
    assert_eq!(harness.state().host.snapshot().view.settings.user.get("appearance.theme"), Some(&json!("light")));
}

/// What the system asks for is the default of the theme and of the motion (architecture.md 11.5): the window follows it, with a
/// project and at the next start, and another setting changed keeps neither as a choice of the user (#917). A theme that the
/// user chose stays, whatever the system asks for, `light` too, the default of the table.
#[test]
fn what_the_system_asks_for_is_followed_and_never_kept() {
    fn asked(harness: &mut Harness<'_, State>, theme: &str, reduced: bool) {
        let system = json!({ "appearance.theme": theme, "appearance.reduced_motion": reduced });
        harness.state_mut().ide.set_system(system.as_object().unwrap().clone());
        steps(harness, 4);
    }
    fn reduced(harness: &mut Harness<'_, State>) -> bool {
        use egui_kittest::kittest::NodeT as _;
        harness.get_by_label("Settings…").click();
        steps(harness, 4);
        let toggle = harness.get_by_role_and_label(egui::accesskit::Role::CheckBox, "Reduced motion");
        let on = toggle.accesskit_node().toggled() == Some(egui::accesskit::Toggled::True);
        harness.key_press(Key::Escape);
        steps(harness, 4);
        on
    }
    let mut first = harness(fake());
    steps(&mut first, 4);
    asked(&mut first, "dark", true);
    assert_eq!((first.ctx.theme(), reduced(&mut first)), (egui::Theme::Dark, true));
    first.get_by_label("Types in colour").click();
    steps(&mut first, 4);
    let kept = first.state().ide.prefs();
    assert_eq!(Value::Object(kept.settings.clone()), json!({ "appearance.color_by_type": false }));
    assert_eq!(first.state().host.snapshot().view.settings.user, kept.settings);

    // A start later, once the system asks for the opposite.
    let kept: Prefs = serde_json::from_value(serde_json::to_value(kept).unwrap()).unwrap();
    let mut later = harness_with(fake(), kept);
    steps(&mut later, 4);
    asked(&mut later, "light", false);
    assert_eq!((later.ctx.theme(), reduced(&mut later)), (egui::Theme::Light, false));
    asked(&mut later, "dark", true);
    from_palette(&mut later, "ide.dark");
    assert_eq!(later.state().ide.prefs().settings.get("appearance.theme"), Some(&json!("light")));
    for theme in ["light", "dark"] {
        asked(&mut later, theme, false);
        assert_eq!((later.ctx.theme(), reduced(&mut later)), (egui::Theme::Light, false), "{theme}");
    }
}

/// Color by type (notation 4.3) is on by default; the status bar switches it, and the drawing follows (ide.md 2).
#[test]
fn the_status_bar_switches_color_by_type_and_the_drawing_follows() {
    let mut harness = harness(fake());
    steps(&mut harness, 4);
    let drawn = |harness: &Harness<'_, State>| {
        let snapshot = harness.state().host.snapshot();
        snapshot.view.windows().filter_map(|window| window.drawing.as_ref()).map(|drawing| drawing.by_type).collect::<Vec<_>>()
    };
    assert_eq!(drawn(&harness), vec![true], "on by default");
    harness.get_by_label("Types in colour").click();
    steps(&mut harness, 4);
    assert_eq!(harness.state().host.snapshot().view.settings.user.get("appearance.color_by_type"), Some(&json!(false)));
    assert_eq!(drawn(&harness), vec![false]);
    harness.get_by_label("Types in one ink").click();
    steps(&mut harness, 4);
    assert_eq!(drawn(&harness), vec![true]);
}

/// The entry of an open menu whose text starts with `text`, its key after it: the last such node, after the segment
/// that shows the same text.
fn menu_entry<'a>(harness: &'a Harness<'_, State>, text: &'a str) -> egui_kittest::Node<'a> {
    find_entry(harness, text).unwrap_or_else(|| panic!("no entry {text}"))
}

/// The entry of an open menu as [`menu_entry`] finds it, or none.
fn find_entry<'a>(harness: &'a Harness<'_, State>, text: &'a str) -> Option<egui_kittest::Node<'a>> {
    use egui_kittest::kittest::NodeT as _;
    harness.query_all_by_label_contains(text).rfind(|node| {
        let node = node.accesskit_node();
        node.role() == egui::accesskit::Role::Button && node.label().is_some_and(|label| label.starts_with(text))
    })
}

/// Ctrl+1 and the menu of the zoom of the status bar (ide.md 2, #476): six zooms and `Fit`, each around the
/// centre of the view. Worked out by hand: a zoom `z` with the point `o` at the top-left of a canvas of size `s` has at
/// its centre the point `o + s / 2z`, which the new zoom keeps there. Nothing goes to the session.
#[test]
fn ctrl_1_and_the_menu_of_the_zoom_keep_the_centre_of_the_view() {
    let mut harness = harness(fake());
    steps(&mut harness, 4);
    let canvas = harness.get_by_label("Diagram of main").rect().size();
    let viewport = |harness: &Harness<'_, State>| harness.state().ide.viewport("main").unwrap();
    let centre = |(zoom, origin): (f32, egui::Vec2)| origin + canvas / (2.0 * zoom);
    let steps_before = harness.state().host.session.borrow().steps_done().count();
    let (fitted, _) = viewport(&harness);
    let segment = |harness: &Harness<'_, State>| format!("{:.0} %", viewport(harness).0 * 100.0);
    // An entry of the menu of the zoom, or Ctrl+1 for none; then the zoom, and the centre kept.
    let zoom = |harness: &mut Harness<'_, State>, entry: Option<&str>, wanted: f32| {
        let before = viewport(harness);
        match entry {
            Some(entry) => {
                harness.get_by_label(&segment(harness)).click();
                steps(harness, 3);
                menu_entry(harness, entry).click();
            }
            None => harness.key_press_modifiers(Modifiers::COMMAND, Key::Num1),
        }
        steps(harness, 4);
        let after = viewport(harness);
        assert_eq!(after.0, wanted, "{entry:?}");
        assert!((centre(after) - centre(before)).length() < 0.01, "{entry:?}: {:?} then {:?}", centre(before), centre(after));
    };
    harness.get_by_label(&segment(&harness)).click();
    steps(&mut harness, 3);
    for entry in ["400 %", "200 %", "100 %", "50 %", "25 %", "10 %", "Fit"] {
        menu_entry(&harness, entry);
    }
    harness.key_press(Key::Escape);
    steps(&mut harness, 3);
    zoom(&mut harness, Some("200 %"), 2.0);
    zoom(&mut harness, None, 1.0);
    for (entry, wanted) in [("50 %", 0.5), ("25 %", 0.25), ("10 %", 0.1), ("400 %", 4.0)] {
        zoom(&mut harness, Some(entry), wanted);
    }
    zoom(&mut harness, Some("100 %"), 1.0);
    zoom(&mut harness, Some("200 %"), 2.0);
    // `Fit`, from 200 %, gives back the zoom of the first frame.
    assert_ne!(viewport(&harness).0, fitted);
    harness.get_by_label(&segment(&harness)).click();
    steps(&mut harness, 3);
    menu_entry(&harness, "Fit").click();
    steps(&mut harness, 4);
    assert_eq!(viewport(&harness).0, fitted);
    // The view only: no step of undo, and no file written.
    assert_eq!(harness.state().host.session.borrow().steps_done().count(), steps_before);
    assert_eq!(harness.state().host.memory.get("/p/main.lcf").as_deref(), Some(MAIN.as_bytes()));
}

/// A toggle whose key the project holds shows the project's value and is not enabled: the dialog changes it (ide.md 2).
#[test]
fn a_toggle_whose_key_the_project_holds_is_not_enabled() {
    let mut harness = harness(fake_with(&[(
        "/p/.labcraft/config.toml",
        "[editor]
drag_pans = true
",
    )]));
    steps(&mut harness, 4);
    from_palette(&mut harness, "Drag on the empty canvas pans");
    let settings = harness.state().host.snapshot().view.settings.clone();
    assert_eq!(settings.user.get("editor.drag_pans"), None, "the user's store is not written");
    assert_eq!(settings.project.get("editor.drag_pans"), Some(&json!(true)));
}

/// The keys that the window keeps reach a session that does not hold them (`Stores::given`).
#[test]
fn the_keys_of_the_user_reach_the_session() {
    let mut harness = harness_with(fake(), prefs_with("editor.drag_pans", json!(true)));
    steps(&mut harness, 4);
    let settings = harness.state().host.snapshot().view.settings.clone();
    assert!(settings.given > 0);
    assert_eq!(settings.user.get("editor.drag_pans"), Some(&json!(true)));
}

/// The view `Text` of `main`, its field focused at the end of the text (commands.md 9.1; step 7a).
fn text_of_main() -> Harness<'static, State> {
    let mut harness = harness(fake());
    harness.state().host.session.borrow_mut().execute("view.set_view", &json!({ "function": "main", "view": "text" })).unwrap();
    steps(&mut harness, 4);
    harness.get_by_label("Text of main.lcf").click();
    steps(&mut harness, 1);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::End);
    steps(&mut harness, 1);
    harness
}

fn file(harness: &Harness<'_, State>, path: &str) -> Option<String> {
    harness.state().host.memory.get(path).map(|bytes| String::from_utf8(bytes).unwrap())
}

/// A text that parses is written after a pause of the keys, one step of history; its errors of `check` do not stop it.
#[test]
fn a_text_typed_is_written_after_a_pause_when_it_parses() {
    let mut harness = text_of_main();
    harness.get_by_label("Text of main.lcf").type_text("\n// a note\n");
    steps(&mut harness, 1);
    assert_eq!(file(&harness, "/p/main.lcf").as_deref(), Some(MAIN), "not before the pause");
    steps(&mut harness, 4);
    assert_eq!(file(&harness, "/p/main.lcf"), Some(format!("{MAIN}\n// a note\n")));
    let history = harness.state().host.session.borrow_mut().execute("history.list", &json!({})).unwrap();
    assert_eq!(history["steps"][0]["label"], "Edit text", "{history}");
    shot(&mut harness, "text-written");
}

/// Ctrl+S pressed and released, after the events given, in one frame: 0.25 s on the clock of the harness, half of the pause
/// of the keys. `key_press_modifiers` takes four frames, in which the pause would end. Without the release, egui takes the
/// next press for a repeat, which runs no command.
fn ctrl_s_after(harness: &mut Harness<'_, State>, events: impl IntoIterator<Item = egui::Event>) {
    harness.input_mut().events.extend(events);
    let modifiers = Modifiers::COMMAND;
    for pressed in [true, false] {
        harness.input_mut().events.push(egui::Event::Key { key: Key::S, physical_key: Some(Key::S), pressed, repeat: false, modifiers });
    }
    steps(harness, 1);
}

/// The status bar answers `Save` that nothing waits to be written (ide.md 2).
fn already_written(harness: &Harness<'_, State>) -> bool {
    harness.query_by_label("Already written: every change is, as you make it").is_some()
}

/// The labels of the steps of the history, the last one first.
fn history_labels(harness: &Harness<'_, State>) -> Vec<String> {
    let history = harness.state().host.session.borrow_mut().execute("history.list", &json!({})).unwrap();
    history["steps"].as_array().unwrap().iter().map(|step| step["label"].as_str().unwrap().to_owned()).collect()
}

/// How many times a text was sent to be written.
fn texts_sent(harness: &Harness<'_, State>) -> usize {
    sent(harness, "text.save")
}

/// How many times the window sent the command `id`.
fn sent(harness: &Harness<'_, State>, id: &str) -> usize {
    harness.state().host.sent.borrow().iter().filter(|(sent, _)| sent == id).count()
}

/// Ctrl+S on the canvas writes nothing, since every change is written as it is made: the status bar says so, then the answer
/// goes by itself (ide.md 2).
#[test]
fn ctrl_s_on_a_diagram_answers_that_all_is_written_and_writes_nothing() {
    let mut harness = harness(fake());
    steps(&mut harness, 4);
    let (on_a, _) = canvas_element(&harness, "a, core.mul");
    click_at(&mut harness, on_a, Modifiers::NONE);
    // Each file with the time of its last change, which a write of the same bytes moves too.
    let files = |harness: &Harness<'_, State>| -> Vec<_> {
        let memory = &harness.state().host.memory;
        memory.files("/").into_iter().map(|(path, modified)| (memory.get(&path), path, modified)).collect()
    };
    let history = |harness: &Harness<'_, State>| harness.state().host.session.borrow_mut().execute("history.list", &json!({})).unwrap();
    let before = (files(&harness), history(&harness));
    harness.key_press_modifiers(Modifiers::COMMAND, Key::S);
    steps(&mut harness, 3);
    assert!(already_written(&harness), "the status bar answers");
    assert_eq!((files(&harness), history(&harness)), before, "no file written, no step");
    shot(&mut harness, "save-answered");
    // No key and no pointer comes: the window itself asks for the frame that takes the answer away. Something else asks for
    // frames too, so the test looks at who asks, not at the delay.
    let causes = harness.ctx.repaint_causes();
    assert!(causes.iter().any(|cause| std::path::Path::new(cause.file).ends_with("ide/src/messages.rs")), "asked by {causes:?}");
    // 10 s later.
    steps(&mut harness, 40);
    assert!(!already_written(&harness), "the answer goes");
}

/// Ctrl+S in the view `Text` writes the text typed before its pause ends, in one step (commands.md 9.1), whether the text
/// came a frame before the key or in the same one. The pause starts at the frame after the one that takes the text, the
/// first that sees it: a frame later, 0.25 s of its 0.5 s have gone.
#[test]
fn ctrl_s_in_the_text_writes_at_once_what_waits_for_its_pause() {
    for same_frame in [false, true] {
        let mut harness = text_of_main();
        let typed = egui::Event::Text("\n// a note\n".to_owned());
        if same_frame {
            ctrl_s_after(&mut harness, [typed]);
            steps(&mut harness, 1);
        } else {
            harness.input_mut().events.push(typed);
            steps(&mut harness, 1);
            ctrl_s_after(&mut harness, []);
            steps(&mut harness, 1);
        }
        let expected = format!("{MAIN}\n// a note\n");
        assert_eq!(file(&harness, "/p/main.lcf").as_ref(), Some(&expected), "before the pause ends, same frame: {same_frame}");
        assert!(!already_written(&harness), "the text was not written yet, same frame: {same_frame}");
        // The pause passes: nothing more to write.
        steps(&mut harness, 8);
        assert_eq!(file(&harness, "/p/main.lcf"), Some(expected));
        assert_eq!(history_labels(&harness), ["Edit text"], "one step, same frame: {same_frame}");
        assert_eq!(texts_sent(&harness), 1, "sent once, same frame: {same_frame}");
    }
}

/// Ctrl+S while a text is on its way to the file: the text typed since is sent as soon as the answer comes, once, and not
/// before. With a frame that passes while the answer is held, the window could send that text too early, and does not; that
/// frame uses up the pause, so only without it do the two frames after the answer prove that the text does not wait for its
/// pause.
#[test]
fn ctrl_s_while_a_text_is_being_written_sends_the_next_one_after_it() {
    for held in [0, 1] {
        let mut harness = text_of_main();
        *harness.state().host.hold.borrow_mut() = Some("text.save");
        ctrl_s_after(&mut harness, [egui::Event::Text("// one".to_owned())]);
        steps(&mut harness, 1);
        assert_eq!(texts_sent(&harness), 1, "sent, its answer held");
        ctrl_s_after(&mut harness, [egui::Event::Text(", two".to_owned())]);
        steps(&mut harness, held);
        assert_eq!(texts_sent(&harness), 1, "the second text waits for the answer about the first, frames held: {held}");
        *harness.state().host.hold.borrow_mut() = None;
        harness.state().host.release();
        // A frame takes the answer and reads the file again after its check, the next one writes: 0.25 s of the pause of
        // 0.5 s, and all of it with the frame held.
        steps(&mut harness, 2);
        assert_eq!(file(&harness, "/p/main.lcf"), Some(format!("{MAIN}// one, two")), "after the answer, frames held: {held}");
        steps(&mut harness, 8);
        assert_eq!(texts_sent(&harness), 2, "frames held: {held}");
        assert_eq!(history_labels(&harness), ["Edit text", "Edit text"], "a step for each text, frames held: {held}");
    }
}

/// Ctrl+S in a view `Text` whose text is written answers as on a diagram, and the text typed after it waits for its pause.
/// Pressed again on a text to write, it takes the answer away.
#[test]
fn ctrl_s_on_a_text_already_written_does_not_hurry_the_next_one() {
    let mut harness = text_of_main();
    ctrl_s_after(&mut harness, []);
    steps(&mut harness, 1);
    assert!(already_written(&harness), "the status bar answers");
    harness.get_by_label("Text of main.lcf").type_text("// later");
    steps(&mut harness, 1);
    // The frame that sees the text, then 0.25 s of the pause.
    steps(&mut harness, 2);
    assert_eq!(file(&harness, "/p/main.lcf").as_deref(), Some(MAIN), "not before the pause");
    steps(&mut harness, 3);
    assert_eq!(file(&harness, "/p/main.lcf"), Some(format!("{MAIN}// later")));
    // The answer is 1.5 s old, and 2 s two frames later: its 4 s have not passed.
    assert!(already_written(&harness), "the answer is still there");
    ctrl_s_after(&mut harness, [egui::Event::Text("!".to_owned())]);
    steps(&mut harness, 1);
    assert!(!already_written(&harness), "the press on a text to write takes it away");
}

/// Ctrl+S on a text that does not parse: the banner comes at once and nothing else is said, then or when the key is pressed
/// again; the file keeps its text.
#[test]
fn ctrl_s_on_a_text_that_does_not_parse_leaves_its_banner_alone() {
    let mut harness = text_of_main();
    ctrl_s_after(&mut harness, [egui::Event::Text("fn (".to_owned())]);
    // Sent in a frame, answered in the next one: the pause of 0.5 s has not ended.
    steps(&mut harness, 2);
    for press in ["the first press", "a press on the text already sent"] {
        assert!(harness.query_by_label_contains("The text does not read").is_some(), "{press}: the banner");
        assert!(!already_written(&harness), "{press}: nothing else is said");
        assert_eq!(file(&harness, "/p/main.lcf").as_deref(), Some(MAIN), "{press}: the file");
        ctrl_s_after(&mut harness, []);
        steps(&mut harness, 2);
    }
    assert!(harness.query_by_label_contains("The text does not read").is_some());
    assert!(!already_written(&harness));
    assert_eq!(texts_sent(&harness), 1, "sent once");
}

/// Ctrl+S never writes over a file that changed while the text was typed: the banner offers the file or the text, and what is
/// typed under it goes to the recovery folder alone.
#[test]
fn ctrl_s_does_not_write_over_a_file_changed_while_typing() {
    let mut harness = text_of_main();
    harness.get_by_label("Text of main.lcf").type_text("// mine");
    steps(&mut harness, 1);
    let changed = MAIN.replace("2.0", "3.0");
    {
        let mut session = harness.state().host.session.borrow_mut();
        session.execute("file.write", &json!({ "path": "main.lcf", "text": changed })).unwrap();
        session.files_changed();
    }
    for (press, typed, mine) in [("while the window reads the file", None, "// mine"), ("under the banner", Some(" again"), "// mine again")] {
        ctrl_s_after(&mut harness, typed.map(|text| egui::Event::Text(text.to_owned())));
        steps(&mut harness, 5);
        assert_eq!(file(&harness, "/p/main.lcf").as_ref(), Some(&changed), "{press}: not written over");
        assert!(harness.query_by_label_contains("The file changed while you typed").is_some(), "{press}: the banner");
        assert!(!already_written(&harness), "{press}: the text is not in the file");
        assert_eq!(file(&harness, "/p/.labcraft/recovery/main.lcf"), Some(format!("{MAIN}{mine}")), "{press}: kept");
    }
}

/// A rename typed in the view, its line first: the entries of `layout` take the new name in the field as in the file, one
/// step (spec 11). Worked out by hand: `a` becomes `volta` in `node a` and `wire a -> y`, nothing else changes.
#[test]
fn a_rename_typed_in_the_text_keeps_the_entries_of_its_node() {
    let main = "labcraft 1

use core

fn main(x: f64) -> (y: f64) {
a = core.mul(x, 2.0)
    y = core.add(a, 1.0)
}

layout {
    node a at (40, 80)
    wire a -> y via (120, 80)
}
";
    let mut harness = harness(fake_with(&[("/p/main.lcf", main)]));
    harness.state().host.session.borrow_mut().execute("view.set_view", &json!({ "function": "main", "view": "text" })).unwrap();
    steps(&mut harness, 4);
    harness.get_by_label("Text of main.lcf").click();
    steps(&mut harness, 1);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Home);
    for _ in 0..5 {
        harness.key_press(Key::ArrowDown);
    }
    harness.key_press(Key::Home);
    steps(&mut harness, 1);
    harness.get_by_label("Text of main.lcf").type_text("volt");
    steps(&mut harness, 5);
    let expected = "labcraft 1

use core

fn main(x: f64) -> (y: f64) {
volta = core.mul(x, 2.0)
    y = core.add(a, 1.0)
}

layout {
    node volta at (40, 80)
    wire volta -> y via (120, 80)
}
";
    assert_eq!(file(&harness, "/p/main.lcf").as_deref(), Some(expected));
    let history = harness.state().host.session.borrow_mut().execute("history.list", &json!({})).unwrap();
    assert_eq!(history["steps"].as_array().map(Vec::len), Some(1), "one step: {history}");
    steps(&mut harness, 4);
    assert_eq!(file(&harness, "/p/main.lcf").as_deref(), Some(expected), "the field holds what was written: no second write");
    assert!(harness.query_by_label_contains("changed").is_none(), "no banner of a file changed under the text");
}

/// A text that does not parse stays in the view with its banner, and in the recovery folder; the file keeps its text,
/// and the diagram of the function cannot be edited until the text parses again.
#[test]
fn a_text_that_does_not_parse_is_kept_and_locks_the_diagram() {
    let mut harness = text_of_main();
    harness.get_by_label("Text of main.lcf").type_text("fn (");
    steps(&mut harness, 5);
    assert_eq!(file(&harness, "/p/main.lcf").as_deref(), Some(MAIN));
    assert_eq!(file(&harness, "/p/.labcraft/recovery/main.lcf"), Some(format!("{MAIN}fn (")));
    assert!(harness.query_by_label_contains("The text does not read").is_some());
    harness.state().host.session.borrow_mut().execute("view.set_view", &json!({ "function": "main", "view": "text", "split": "diagram" })).unwrap();
    steps(&mut harness, 3);
    assert!(harness.query_by_label_contains("fix it in the view Text").is_some(), "the diagram says why it cannot be edited");
    shot(&mut harness, "text-unparsed");
    // Nor does a command of the palette edit it.
    run_in_palette(&mut harness, "node.add {\"file\": \"main.lcf\", \"call\": \"core.abs\"}");
    steps(&mut harness, 3);
    assert_eq!(file(&harness, "/p/main.lcf").as_deref(), Some(MAIN), "refused while the text does not read");
    // Fixed: written, the copy gone, the banners gone. The split gave the field another place: it takes the focus again.
    harness.get_by_label("Text of main.lcf").click();
    steps(&mut harness, 1);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::End);
    for _ in 0..4 {
        harness.key_press(Key::Backspace);
    }
    steps(&mut harness, 5);
    assert_eq!(file(&harness, "/p/.labcraft/recovery/main.lcf"), None);
    // The banner of the view goes; the refused command has said why in the status bar.
    assert!(harness.query_by_label_contains("The file keeps the last text that read").is_none());
}

/// Ctrl+Z in the view undoes in the field, not in the history of the project (notation 2.6: the focus decides).
#[test]
fn ctrl_z_in_the_text_undoes_the_field() {
    let mut harness = text_of_main();
    harness.get_by_label("Text of main.lcf").type_text("// x");
    steps(&mut harness, 5);
    assert_eq!(file(&harness, "/p/main.lcf"), Some(format!("{MAIN}// x")));
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    steps(&mut harness, 5);
    // The field went back, and its text was written again: two steps, none undone by the history.
    assert_eq!(file(&harness, "/p/main.lcf").as_deref(), Some(MAIN));
    let history = harness.state().host.session.borrow_mut().execute("history.list", &json!({})).unwrap();
    assert_eq!(history["steps"].as_array().map(Vec::len), Some(2), "{history}");
}

/// An edit from outside while the view holds no text of its own: the view follows the file.
#[test]
fn the_text_follows_a_file_changed_elsewhere() {
    let mut harness = text_of_main();
    let changed = MAIN.replace("2.0", "3.0");
    {
        // As the app does when the files it watches change.
        let mut session = harness.state().host.session.borrow_mut();
        session.execute("file.write", &json!({ "path": "main.lcf", "text": changed })).unwrap();
        session.files_changed();
    }
    steps(&mut harness, 4);
    harness.get_by_label("Text of main.lcf").type_text("// y");
    steps(&mut harness, 5);
    assert_eq!(file(&harness, "/p/main.lcf"), Some(format!("{changed}// y")));
}

/// A text of the recovery folder newer than its file is offered back when the project opens (architecture 12.6).
#[test]
fn a_recovered_text_is_offered_back() {
    let fake = fake_with(&[]);
    fake.memory.put("/p/.labcraft/recovery/main.lcf", format!("{MAIN}fn ("));
    let mut harness = harness(fake);
    steps(&mut harness, 2);
    assert!(harness.query_by_label_contains("A text of `main.lcf` that did not read was kept").is_some());
    harness.state().host.session.borrow_mut().execute("view.set_view", &json!({ "function": "main", "view": "text" })).unwrap();
    steps(&mut harness, 3);
    harness.get_by_label("Take it back").click();
    steps(&mut harness, 5);
    assert!(harness.query_by_label_contains("The text does not read").is_some());
    assert!(harness.query_by_label_contains("A text of `main.lcf` that did not read was kept").is_none(), "taken back");
    assert_eq!(file(&harness, "/p/main.lcf").as_deref(), Some(MAIN));
}

/// The file changed while a text typed waited for its pause: the text stays, and the banner offers the file or the text
/// (decision of the owner, 2026-11-21).
#[test]
fn a_file_changed_while_typing_offers_the_file_or_the_text() {
    let mut harness = text_of_main();
    harness.get_by_label("Text of main.lcf").type_text("// mine");
    steps(&mut harness, 1);
    let changed = MAIN.replace("2.0", "3.0");
    {
        let mut session = harness.state().host.session.borrow_mut();
        session.execute("file.write", &json!({ "path": "main.lcf", "text": changed })).unwrap();
        session.files_changed();
    }
    steps(&mut harness, 5);
    assert!(harness.query_by_label_contains("The file changed while you typed").is_some());
    assert_eq!(file(&harness, "/p/main.lcf"), Some(changed.clone()), "not written over");
    assert_eq!(file(&harness, "/p/.labcraft/recovery/main.lcf"), Some(format!("{MAIN}// mine")), "kept");
    shot(&mut harness, "text-stale");
    harness.get_by_label("Keep my text").click();
    steps(&mut harness, 4);
    assert_eq!(file(&harness, "/p/main.lcf"), Some(format!("{MAIN}// mine")));
    assert!(harness.query_by_label_contains("The file changed while you typed").is_none());
}

/// "Show the file": the view takes the file, and the text typed is one Ctrl+Z away.
#[test]
fn show_the_file_takes_the_file_and_keeps_the_text_in_the_undo() {
    let mut harness = text_of_main();
    harness.get_by_label("Text of main.lcf").type_text("// mine");
    steps(&mut harness, 1);
    let changed = MAIN.replace("2.0", "3.0");
    {
        let mut session = harness.state().host.session.borrow_mut();
        session.execute("file.write", &json!({ "path": "main.lcf", "text": changed })).unwrap();
        session.files_changed();
    }
    steps(&mut harness, 5);
    harness.get_by_label("Show the file").click();
    steps(&mut harness, 4);
    assert!(harness.query_by_label_contains("The file changed while you typed").is_none());
    assert_eq!(file(&harness, "/p/main.lcf"), Some(changed));
    assert_eq!(file(&harness, "/p/.labcraft/recovery/main.lcf"), Some(format!("{MAIN}// mine")), "kept");
    // One Ctrl+Z in the view gives the text typed back, which is then written.
    harness.get_by_label("Text of main.lcf").click();
    steps(&mut harness, 1);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    steps(&mut harness, 5);
    assert_eq!(file(&harness, "/p/main.lcf"), Some(format!("{MAIN}// mine")));
}

/// A file with CR LF line endings is written on the first pause, not taken for a file changed elsewhere: the revision
/// is that of its bytes (code review of 7a).
#[test]
fn a_file_with_cr_lf_is_written_at_the_first_pause() {
    let fake = fake();
    let windows = MAIN.replace('\n', "\r\n");
    fake.memory.put("/p/main.lcf", windows.as_str());
    fake.session.borrow_mut().files_changed();
    let mut harness = harness(fake);
    harness.state().host.session.borrow_mut().execute("view.set_view", &json!({ "function": "main", "view": "text" })).unwrap();
    steps(&mut harness, 4);
    harness.get_by_label("Text of main.lcf").click();
    steps(&mut harness, 1);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::End);
    harness.get_by_label("Text of main.lcf").type_text("// z");
    steps(&mut harness, 5);
    assert!(harness.query_by_label_contains("The file changed while you typed").is_none());
    assert_eq!(file(&harness, "/p/main.lcf"), Some(format!("{MAIN}// z")), "written, its line endings LF");
}

/// The cursor of the view `Text` of `main` at a line and a column, from 0, by the keys.
fn cursor_to(harness: &mut Harness<'_, State>, line: usize, column: usize) {
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Home);
    for _ in 0..line {
        harness.key_press(Key::ArrowDown);
    }
    for _ in 0..column {
        harness.key_press(Key::ArrowRight);
    }
    steps(harness, 1);
}

/// The error of a text typed that does not parse is in `Problems`, before the diagnostics of its file (step 7b).
#[test]
fn the_error_of_a_text_typed_is_in_problems() {
    let mut harness = text_of_main();
    harness.get_by_label("Text of main.lcf").type_text("fn (");
    steps(&mut harness, 5);
    assert!(harness.query_by_label_contains("The text typed does not read").is_some(), "in Problems");
    shot(&mut harness, "text-unparsed-underlined");
}

/// The field keeps the keyboard while a banner shows above it, or goes: what is typed goes on landing in the text (the
/// owner's test of step 7b).
#[test]
fn the_field_keeps_the_focus_as_a_banner_comes_and_goes() {
    use egui_kittest::kittest::NodeT as _;
    let mut harness = text_of_main();
    let focused = |harness: &Harness<'_, State>| harness.get_by_label("Text of main.lcf").accesskit_node().is_focused();
    harness.input_mut().events.push(egui::Event::Text("\nfn (".to_owned()));
    steps(&mut harness, 5);
    assert!(harness.query_by_label_contains("The text does not read").is_some(), "the banner shows");
    assert!(focused(&harness), "focused under the banner");
    harness.input_mut().events.push(egui::Event::Text("x".to_owned()));
    steps(&mut harness, 5);
    assert_eq!(file(&harness, "/p/.labcraft/recovery/main.lcf"), Some(format!("{MAIN}\nfn (x")));
    // Back to the text that reads: the banner goes, and the field still has the keyboard.
    for _ in 0.."\nfn (x".len() {
        harness.key_press(Key::Backspace);
    }
    steps(&mut harness, 5);
    assert!(harness.query_by_label_contains("The text does not read").is_none(), "the banner went");
    assert!(focused(&harness), "focused once the banner went");
}

/// Completion opens at the first character of a name typed, and Enter takes the entry chosen (ide.md 7): at the top of
/// the file, after `us`, the word `use`.
#[test]
fn completion_opens_as_a_name_is_typed_and_enter_takes_it() {
    let mut harness = text_of_main();
    harness.get_by_label("Text of main.lcf").type_text("\nus");
    steps(&mut harness, 2);
    assert!(harness.query_by_label("use").is_some(), "the list shows `use`");
    shot(&mut harness, "text-completion");
    harness.key_press(Key::Enter);
    steps(&mut harness, 5);
    // `use` alone does not parse: the text is kept, and holds the word taken, with no line ending added by Enter.
    assert_eq!(file(&harness, "/p/.labcraft/recovery/main.lcf"), Some(format!("{MAIN}\nuse")));
}

/// Ctrl+Space lists what a body can write, the values of the function first: Enter takes the first, `a`.
#[test]
fn ctrl_space_lists_the_values_of_the_body_first() {
    let mut harness = text_of_main();
    // The end of the line `    y = core.add(a, 1.0)`, then a new line, indented as it is.
    cursor_to(&mut harness, 6, 0);
    harness.key_press(Key::End);
    harness.key_press(Key::Enter);
    harness.key_press_modifiers(Modifiers::CTRL, Key::Space);
    steps(&mut harness, 2);
    harness.key_press(Key::Enter);
    steps(&mut harness, 5);
    let expected = MAIN.replace("    y = core.add(a, 1.0)\n", "    y = core.add(a, 1.0)\n    a\n");
    assert_eq!(file(&harness, "/p/.labcraft/recovery/main.lcf"), Some(expected), "a line `a` alone does not parse: kept");
}

/// F12 on a value read takes the cursor to the line that binds it (decision of the owner, 2026-11-21).
#[test]
fn f12_goes_to_the_binding_of_a_value() {
    let mut harness = text_of_main();
    // On `a` in `    y = core.add(a, 1.0)`: line 6, column 17.
    cursor_to(&mut harness, 6, 17);
    harness.key_press(Key::F12);
    steps(&mut harness, 2);
    // The cursor is at `a` of `    a = core.mul(x, 2.0)`: what is typed goes there.
    harness.get_by_label("Text of main.lcf").type_text("z");
    steps(&mut harness, 5);
    assert_eq!(file(&harness, "/p/main.lcf"), Some(MAIN.replace("    a = core.mul", "    za = core.mul")));
}

/// Shift+Alt+F in the view writes the text typed, then formats its file (`file.format`).
#[test]
fn shift_alt_f_formats_the_file_once_the_text_is_written() {
    let mut harness = text_of_main();
    harness.get_by_label("Text of main.lcf").type_text("\n\n");
    harness.key_press_modifiers(Modifiers::SHIFT | Modifiers::ALT, Key::F);
    steps(&mut harness, 6);
    // The canonical form ends the file with one line ending (spec 5.2).
    assert_eq!(file(&harness, "/p/main.lcf").as_deref(), Some(MAIN));
    let history = harness.state().host.session.borrow_mut().execute("history.list", &json!({})).unwrap();
    assert!(history["steps"].as_array().is_some_and(|steps| steps.len() >= 2), "written, then formatted: {history}");
}

/// A press of a key with `modifiers`, as egui-winit sends it, then the text it typed.
fn press_then_text(harness: &mut Harness<'_, State>, physical: Key, modifiers: Modifiers, text: &str) {
    harness.input_mut().events.push(egui::Event::Key { key: physical, physical_key: Some(physical), pressed: true, repeat: false, modifiers });
    harness.input_mut().events.push(egui::Event::Text(text.to_owned()));
    steps(harness, 2);
}

/// Windows sends a Text event for Shift+Alt+F: the command runs and the `F` is not typed (#538).
#[test]
fn shift_alt_f_with_its_text_formats_and_types_nothing() {
    let mut harness = text_of_main();
    harness.get_by_label("Text of main.lcf").type_text("\n\n");
    steps(&mut harness, 2);
    press_then_text(&mut harness, Key::F, Modifiers::SHIFT | Modifiers::ALT, "F");
    steps(&mut harness, 6);
    // With the `F` typed, the text would not parse: it would be neither written nor formatted.
    assert_eq!(file(&harness, "/p/main.lcf").as_deref(), Some(MAIN), "formatted, with no `F` typed");
    let history = harness.state().host.session.borrow_mut().execute("history.list", &json!({})).unwrap();
    assert!(history["steps"].as_array().is_some_and(|steps| steps.len() >= 2), "written, then formatted: {history}");
}

/// On macOS, where Shift+Option+F types a character, Cmd+Option+L formats the file (notation 2.6). egui-winit sends no Text
/// event with Cmd.
#[test]
fn cmd_option_l_on_macos_formats_and_types_nothing() {
    let mut harness = text_of_main();
    harness.ctx.set_os(egui::os::OperatingSystem::Mac);
    harness.get_by_label("Text of main.lcf").type_text("\n\n");
    steps(&mut harness, 2);
    harness.key_press_modifiers(Modifiers::ALT | Modifiers::MAC_CMD | Modifiers::COMMAND, Key::L);
    steps(&mut harness, 6);
    assert_eq!(file(&harness, "/p/main.lcf").as_deref(), Some(MAIN), "formatted, with nothing typed");
    let history = harness.state().host.session.borrow_mut().execute("history.list", &json!({})).unwrap();
    assert!(history["steps"].as_array().is_some_and(|steps| steps.len() >= 2), "written, then formatted: {history}");
}

/// AltGr (the right Alt held) still types its text (#538). egui-winit sends no Alt for it; the press carries Alt here
/// so that the guard on the right Alt, not the missing modifier, is what keeps the text.
#[test]
fn altgr_still_types() {
    let mut harness = text_of_main();
    harness.input_mut().events.push(egui::Event::Key {
        key: Key::AltRight,
        physical_key: Some(Key::AltRight),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    });
    press_then_text(&mut harness, Key::F, Modifiers::SHIFT | Modifiers::ALT, "F");
    steps(&mut harness, 5);
    assert_eq!(file(&harness, "/p/.labcraft/recovery/main.lcf"), Some(format!("{MAIN}F")));
}

/// What AltGr types, with the key of the layout that types it and the key at its place: on a French keyboard, then on a
/// Polish one, where Ctrl+A and Ctrl+Z are keys of a text.
const FRENCH: [(Key, Key, &str); 5] = [
    (Key::Num0, Key::Num0, "@"),
    (Key::Num3, Key::Num3, "#"),
    (Key::OpenCurlyBracket, Key::Num4, "{"),
    (Key::OpenBracket, Key::Num5, "["),
    (Key::Pipe, Key::Num6, "|"),
];
const POLISH: [(Key, Key, &str); 2] = [(Key::A, Key::A, "ą"), (Key::Z, Key::Z, "ż")];
/// On a Hungarian keyboard, the brace is on the key of `Show the right area` (Ctrl+Alt+B).
const HUNGARIAN: [(Key, Key, &str); 1] = [(Key::B, Key::B, "{")];

/// Types `keys` on Windows with AltGr held, as egui-winit reports them: the right Alt, then each press with no modifier and
/// its text. The Craft runtime reads such a press as Ctrl+Alt where it sees no text field.
fn type_with_altgr(harness: &mut Harness<'_, State>, keys: &[(Key, Key, &str)]) {
    harness.ctx.set_os(egui::os::OperatingSystem::Windows);
    let event = |key, physical, pressed| egui::Event::Key { key, physical_key: Some(physical), pressed, repeat: false, modifiers: Modifiers::NONE };
    harness.input_mut().events.push(event(Key::AltRight, Key::AltRight, true));
    steps(harness, 1);
    for (key, physical, text) in keys {
        harness.input_mut().events.push(event(*key, *physical, true));
        harness.input_mut().events.push(egui::Event::Text((*text).to_owned()));
        steps(harness, 1);
        harness.input_mut().events.push(event(*key, *physical, false));
        steps(harness, 1);
    }
    harness.input_mut().events.push(event(Key::AltRight, Key::AltRight, false));
    steps(harness, 1);
}

/// In the view `Text`, a character that AltGr types goes in the text, and is no key of it: read as Ctrl+Alt+A, `ą` would
/// select the whole text and take its place.
#[test]
fn altgr_types_its_characters_in_the_text() {
    let mut harness = text_of_main();
    type_with_altgr(&mut harness, &FRENCH);
    type_with_altgr(&mut harness, &POLISH);
    type_with_altgr(&mut harness, &HUNGARIAN);
    steps(&mut harness, 5);
    assert_eq!(file(&harness, "/p/.labcraft/recovery/main.lcf"), Some(format!("{MAIN}@#{{[|ąż{{")));
    assert!(folded(&harness).is_empty(), "no area folded");
}

/// Ctrl and the right Alt of a keyboard without AltGr, such as the American one, are Ctrl and Alt: the key runs its command
/// while the view `Text` types.
#[test]
fn ctrl_and_the_right_alt_without_altgr_run_a_command() {
    let mut harness = text_of_main();
    harness.ctx.set_os(egui::os::OperatingSystem::Windows);
    let held = Modifiers::CTRL | Modifiers::ALT | Modifiers::COMMAND;
    harness.input_mut().events.push(egui::Event::ModifiersChanged(held));
    for key in [Key::AltRight, Key::B] {
        harness.input_mut().events.push(egui::Event::Key { key, physical_key: Some(key), pressed: true, repeat: false, modifiers: held });
    }
    steps(&mut harness, 3);
    assert_eq!(folded(&harness), [labcraft_ide::areas::Area::Right], "Ctrl+Alt+B folds the right area");
    assert_eq!(file(&harness, "/p/main.lcf").as_deref(), Some(MAIN));
}

/// The same in a field: the search of quick insertion on the canvas, that of the command palette, and the description of
/// `Report a bug`. Nothing runs.
#[test]
fn altgr_types_its_characters_in_a_field() {
    use egui_kittest::kittest::NodeT as _;
    for name in ["quick insertion", "the palette", "the report"] {
        let mut harness = harness(fake());
        steps(&mut harness, 4);
        match name {
            "quick insertion" => locked::quick(&mut harness, ""),
            "the palette" => dialogs::open_palette(&mut harness),
            _ => report::describe(&mut harness),
        }
        type_with_altgr(&mut harness, &FRENCH);
        type_with_altgr(&mut harness, &POLISH);
        type_with_altgr(&mut harness, &HUNGARIAN);
        let lines = harness.query_all_by_role(egui::accesskit::Role::MultilineTextInput);
        let fields: Vec<_> =
            harness.query_all_by_role(egui::accesskit::Role::TextInput).chain(lines).filter_map(|field| field.accesskit_node().value()).collect();
        assert!(fields.iter().any(|value| value == "@#{[|ąż{"), "{name}: {fields:?}");
        assert_eq!(file(&harness, "/p/main.lcf").as_deref(), Some(MAIN), "{name}");
        assert!(folded(&harness).is_empty(), "{name}: no area folded");
    }
}

/// On the canvas, with no field open, the characters that AltGr types on a French keyboard run nothing.
#[test]
fn altgr_on_the_canvas_runs_nothing() {
    let mut harness = harness(fake());
    steps(&mut harness, 4);
    locked::quick(&mut harness, "");
    harness.key_press(Key::Escape);
    steps(&mut harness, 4);
    let steps_of = |harness: &Harness<'_, State>| {
        let history = harness.state().host.session.borrow_mut().execute("history.list", &json!({})).unwrap();
        history["steps"].as_array().map(Vec::len)
    };
    let (before, fields) = (steps_of(&harness), harness.query_all_by_role(egui::accesskit::Role::TextInput).count());
    type_with_altgr(&mut harness, &FRENCH);
    assert_eq!(steps_of(&harness), before, "nothing edited");
    assert_eq!(harness.query_all_by_role(egui::accesskit::Role::TextInput).count(), fields, "no field opened");
    assert_eq!(file(&harness, "/p/main.lcf").as_deref(), Some(MAIN));
    assert!(folded(&harness).is_empty(), "no area folded");
    harness.key_press(Key::Space);
    steps(&mut harness, 3);
    assert!(dialogs::quick_insertion_open(&harness), "CONTROL: the canvas had the keyboard");
}

/// A diagnostic of the check is underlined in the view, and its message and code show under the pointer at rest (ide.md
/// 7): `nowhere`, which no line binds, in `broken`.
#[test]
fn a_diagnostic_is_underlined_and_its_message_shows_on_hover() {
    let mut harness = harness(fake());
    harness.state().host.session.borrow_mut().execute("view.show_function", &json!({ "function": "broken" })).unwrap();
    harness.state().host.session.borrow_mut().execute("view.set_view", &json!({ "function": "broken", "view": "text" })).unwrap();
    steps(&mut harness, 6);
    let field = harness.get_by_label("Text of broken.lcf").rect();
    // `nowhere` on line 5 (from 0), at columns 17 to 24: the pointer on its fourth character. The gutter is five
    // characters wide (three digits and two spaces), in the monospace face of 13 points.
    let glyph = harness.ctx.fonts_mut(|fonts| fonts.glyph_width(&egui::FontId::monospace(13.0), '0'));
    let row = harness.ctx.fonts_mut(|fonts| fonts.row_height(&egui::FontId::monospace(13.0)));
    let at = egui::pos2(field.min.x + glyph * (5.0 + 20.5), field.min.y + row * 5.5);
    harness.input_mut().events.push(egui::Event::PointerMoved(at));
    steps(&mut harness, 40);
    assert!(harness.query_by_label_contains("error[LC").is_some(), "the message of the diagnostic, as the hover writes it");
    shot(&mut harness, "text-hover");
}

/// The first connection of an agent asks (ide.md 8): the three policies, `Connect` once one is chosen, and a policy
/// kept for that client and that project written in `ai.policies` by `settings.set`, under the name of the client.
#[test]
fn the_first_connection_of_an_agent_asks_for_a_policy() {
    use labcraft_ide::agents::{Answer, Asks, Policy, Question};
    let mut harness = harness(fake());
    let question = |id| Question {
        id,
        client: "Claude Code".to_owned(),
        signed: "Claude Code 2".to_owned(),
        project: "/p".to_owned(),
        asks: Asks::Connect,
        seconds_left: 58,
    };
    harness.state_mut().ide.set_agent_questions(vec![question(1)]);
    steps(&mut harness, 4);
    assert!(harness.query_by_label("Claude Code 2 wants to connect").is_some(), "asked, by the name it signs with");
    shot(&mut harness, "agent-connect");
    harness.get_by_label("Edits").click();
    steps(&mut harness, 2);
    harness.get_by_label("Remember for this client and this project").click();
    steps(&mut harness, 2);
    harness.get_by_label("Connect").click();
    steps(&mut harness, 4);
    assert_eq!(harness.state_mut().ide.take_agent_answers(), vec![(1, Answer::Policy { policy: Policy::Edits, keep: true })]);
    let kept = harness.state().host.snapshot().view.settings.user.get("ai.policies").cloned();
    assert_eq!(kept, Some(json!({ "Claude Code": { "/p": "edits" } })));
    // A command that the policy does not let run alone.
    let command =
        Question { asks: Asks::Command { label: "Start Run".to_owned(), effects: vec![labcraft_engine::registry::Effect::Run] }, ..question(3) };
    harness.state_mut().ide.set_agent_questions(vec![command]);
    steps(&mut harness, 4);
    assert!(harness.query_by_label("Claude Code 2 asks: Start Run").is_some());
    shot(&mut harness, "agent-command");
    harness.get_by_label("Refuse").click();
    steps(&mut harness, 3);
    assert_eq!(harness.state_mut().ide.take_agent_answers(), vec![(3, Answer::Refuse)]);
}

/// A client started in a folder that no window shows (ide.md 8; #303): the window asks "CLIENT started in FOLDER. Work
/// on PROJECT instead?", in the dialog of the first connection, with Work here, Leave it in FOLDER and a box that keeps
/// the answer. Each button calls `agents.answer_project`, which the app takes; a Work here kept is written in
/// `ai.projects` (client, canonical folder it started in, canonical project), a Leave it never.
#[test]
fn a_client_started_elsewhere_is_asked_whether_it_works_here() {
    use labcraft_ide::agents::{Answer, Asked, Asks, Question};
    for theme in ["light", "dark"] {
        let mut harness = harness_with(fake(), prefs_with("appearance.theme", json!(theme)));
        let question = |id| Question {
            id,
            client: "Codex".to_owned(),
            signed: "Codex".to_owned(),
            project: "/p".to_owned(),
            asks: Asks::Project { folder: "/w/thread".to_owned() },
            seconds_left: 58,
        };
        harness.state_mut().ide.set_agent_questions(vec![question(1)]);
        steps(&mut harness, 4);
        assert!(harness.query_by_label("Codex started in /w/thread").is_some());
        assert!(harness.query_by_label("Work on /p instead?").is_some());
        assert!(harness.query_by_label_contains("in 58 s without an answer").is_some());
        shot(&mut harness, &format!("agent-elsewhere-{theme}"));
        harness.get_by_label("Remember for this client started in this folder").click();
        steps(&mut harness, 2);
        harness.get_by_label("Work here").click();
        steps(&mut harness, 4);
        assert_eq!(harness.state_mut().ide.take_agent_asks(), vec![Asked::Project(1, Answer::Here { keep: true })]);
        // Kept only once the app says the agent was taken (review of #303).
        let kept = |harness: &Harness<'_, State>| harness.state().host.snapshot().view.settings.user.get("ai.projects").cloned();
        assert_eq!(kept(&harness), None, "not kept before the agent is taken");
        harness.state_mut().ide.keep_project("Codex", "/w/thread", "/p");
        steps(&mut harness, 2);
        assert_eq!(kept(&harness), Some(json!({ "Codex": { "/w/thread": "/p" } })));
        // Two in one frame: the second builds on the first (review of #303).
        harness.state_mut().ide.keep_project("Codex", "/w/one", "/p");
        harness.state_mut().ide.keep_project("Codex", "/w/two", "/p");
        steps(&mut harness, 2);
        assert_eq!(kept(&harness), Some(json!({ "Codex": { "/w/thread": "/p", "/w/one": "/p", "/w/two": "/p" } })));
        harness.state_mut().ide.keep_project("Codex", "/w/one", "/q");
        steps(&mut harness, 2);
        // Answered: no longer shown while the app still lists it.
        harness.state_mut().ide.set_agent_questions(vec![question(1)]);
        steps(&mut harness, 2);
        assert!(harness.query_by_label("Work here").is_none());
        // Leave it, the box ticked: nothing kept.
        harness.state_mut().ide.set_agent_questions(vec![question(2)]);
        steps(&mut harness, 4);
        harness.get_by_label("Remember for this client started in this folder").click();
        steps(&mut harness, 2);
        harness.get_by_label("Leave it in /w/thread").click();
        steps(&mut harness, 4);
        assert_eq!(harness.state_mut().ide.take_agent_asks(), vec![Asked::Project(2, Answer::Leave)]);
        let kept_before = json!({ "Codex": { "/w/thread": "/p", "/w/one": "/q", "/w/two": "/p" } });
        assert_eq!(kept(&harness), Some(kept_before), "a Leave it is never kept");
        // From the palette: a question that waits is answered, as by its button; one gone is let be.
        harness.state_mut().ide.set_connects_agents(true);
        harness.state_mut().ide.set_agent_questions(vec![question(3)]);
        steps(&mut harness, 2);
        run_in_palette(&mut harness, "agents.answer_project {\"question\": 3, \"answer\": \"leave\"}");
        steps(&mut harness, 3);
        assert_eq!(harness.state_mut().ide.take_agent_asks(), vec![Asked::Project(3, Answer::Leave)], "the palette runs it");
        run_in_palette(&mut harness, "agents.answer_project {\"question\": 9, \"answer\": \"here\"}");
        steps(&mut harness, 3);
        assert!(harness.state_mut().ide.take_agent_asks().is_empty());
        harness.state_mut().ide.set_connects_agents(false);
    }
}

fn gesture(harness: &Harness<'_, State>) -> Option<labcraft_engine::Gesture> {
    harness.state().host.session.borrow().gesture()
}

/// The window tells the session when a gesture starts and ends (architecture 12.5): a drag of a node while it goes, a
/// text typed until it is written (decision of the owner, 2026-11-21).
#[test]
fn the_window_says_a_drag_and_a_text_typed_while_they_go() {
    let mut harness = harness(fake());
    steps(&mut harness, 4);
    let (on_a, _) = canvas_element(&harness, "a, core.mul");
    let button =
        |at, pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    let to = on_a + egui::vec2(60.0, 40.0);
    harness.input_mut().events.extend([egui::Event::PointerMoved(on_a), button(on_a, true)]);
    steps(&mut harness, 1);
    harness.input_mut().events.push(egui::Event::PointerMoved(on_a + egui::vec2(30.0, 20.0)));
    steps(&mut harness, 1);
    assert_eq!(gesture(&harness), Some(labcraft_engine::Gesture::Move));
    harness.input_mut().events.extend([egui::Event::PointerMoved(to), button(to, false)]);
    steps(&mut harness, 4);
    assert_eq!(gesture(&harness), None);
    // A text: from the first key not written to its writing.
    let mut harness = text_of_main();
    assert_eq!(gesture(&harness), None, "a field with the focus holds nothing");
    harness.get_by_label("Text of main.lcf").type_text("\n// a note\n");
    steps(&mut harness, 1);
    assert_eq!(gesture(&harness), Some(labcraft_engine::Gesture::Field));
    steps(&mut harness, 4);
    assert_eq!(file(&harness, "/p/main.lcf"), Some(format!("{MAIN}\n// a note\n")));
    assert_eq!(gesture(&harness), None);
}

/// A text that does not parse holds the lock while its tab is open (decision of the owner, 2026-11-21); its tab closed,
/// no field shows it, and it holds nothing.
#[test]
fn a_text_that_does_not_parse_holds_the_lock_until_its_tab_closes() {
    let mut harness = text_of_main();
    harness.get_by_label("Text of main.lcf").type_text("fn (");
    steps(&mut harness, 5);
    assert_eq!(gesture(&harness), Some(labcraft_engine::Gesture::Field));
    harness.state().host.session.borrow_mut().execute("view.close_function", &json!({ "function": "main" })).unwrap();
    steps(&mut harness, 4);
    assert_eq!(gesture(&harness), None);
}

/// What the window shows of an agent (ide.md 8): the pill, then for its step the notice and the highlight of what it
/// touched; Undo on the notice takes the step back; with AI off, nothing of it.
#[test]
fn an_edit_of_an_agent_shows_in_its_pill_its_notice_and_its_highlight_and_the_notice_undoes_it() {
    use labcraft_ide::agents::{Connected, Policy};
    let mut harness = harness(fake());
    assert!(harness.query_by_label("No agent").is_some());
    let claude = Connected { id: 1, client: "claude".to_owned(), signed: "claude".to_owned(), project: "/p".to_owned(), policy: Some(Policy::Edits) };
    harness.state_mut().ide.set_agents(vec![claude]);
    steps(&mut harness, 2);
    assert!(harness.query_by_label("● claude · Edits").is_some());
    let before = text_of(&harness, "/p/main.lcf");
    let agent = labcraft_engine::Author::Agent("claude".to_owned());
    {
        // A call of an agent, as the session of the app runs it.
        let mut session = harness.state().host.session.borrow_mut();
        session.execute_as(&agent, "node.add", &json!({ "file": "main.lcf", "call": "core.not" })).unwrap();
    }
    steps(&mut harness, 2);
    // Its file, written, is drawn again once the watcher of the app sees it: after the step.
    harness.state().host.session.borrow_mut().files_changed();
    steps(&mut harness, 2);
    assert!(harness.query_by_label_contains("in main").is_some(), "the notice says what it did, and where");
    assert!(harness.state_mut().ide.shown_canvas("main").unwrap().0.highlighted().is_some_and(|touched| !touched.nodes.is_empty()));
    click_role(&mut harness, "Undo", egui::accesskit::Role::Button);
    assert_eq!(text_of(&harness, "/p/main.lcf"), before, "Undo on the notice takes the step back");
    assert!(harness.query_by_label_contains("in main").is_none(), "and the notice goes");
    // AI off: no pill.
    let mut off = harness_with(fake(), prefs_with(labcraft_engine::settings::AI_ENABLED, json!(false)));
    steps(&mut off, 2);
    assert!(off.query_by_label("No agent").is_none());
    assert!(!off.state().ide.ai_enabled());
}

/// A double click on the body of a call to a function of the project shows that function in a tab that stays, not in
/// preview (notation 2.6, ide.md 3, #330); so does "Go to definition" of the menu of the node. On a primitive: nothing, and
/// the entry greyed. The two presses come in one frame, as a quick double click does.
#[test]
fn a_double_click_or_open_on_a_call_shows_the_function_called_in_a_tab_that_stays() {
    let main = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    a = helper(x)\n    y = core.add(a, 1.0)\n}\n";
    let button = |at, button, pressed| egui::Event::PointerButton { pos: at, button, pressed, modifiers: egui::Modifiers::NONE };
    let primary = egui::PointerButton::Primary;
    // The double click.
    let mut harness = harness(fake_with(&[("/p/main.lcf", main)]));
    steps(&mut harness, 4);
    let (on_a, _) = canvas_element(&harness, "a, helper");
    harness.input_mut().events.extend([
        egui::Event::PointerMoved(on_a),
        button(on_a, primary, true),
        button(on_a, primary, false),
        button(on_a, primary, true),
        button(on_a, primary, false),
    ]);
    steps(&mut harness, 6);
    let view = harness.state().host.snapshot().view;
    assert_eq!(view.main.function.as_deref(), Some("helper"));
    assert_eq!(view.preview, None, "a double click keeps the tab");
    assert_eq!(view.opened, ["main", "helper"]);
    // A double click on a primitive opens nothing.
    let mut harness = self::harness(fake_with(&[("/p/main.lcf", main)]));
    steps(&mut harness, 4);
    let (on_y, _) = canvas_element(&harness, "y, core.add");
    harness.input_mut().events.extend([
        egui::Event::PointerMoved(on_y),
        button(on_y, primary, true),
        button(on_y, primary, false),
        button(on_y, primary, true),
        button(on_y, primary, false),
    ]);
    steps(&mut harness, 6);
    assert_eq!(harness.state().host.snapshot().view.opened, ["main"]);
    // "Go to definition" of the menu of the call; greyed on the primitive.
    let secondary = egui::PointerButton::Secondary;
    let mut harness = self::harness(fake_with(&[("/p/main.lcf", main)]));
    steps(&mut harness, 4);
    let (on_y, _) = canvas_element(&harness, "y, core.add");
    harness.input_mut().events.extend([egui::Event::PointerMoved(on_y), button(on_y, secondary, true)]);
    steps(&mut harness, 1);
    harness.input_mut().events.push(button(on_y, secondary, false));
    steps(&mut harness, 3);
    assert!(harness.query_by_label("Label…").is_some(), "the menu of the primitive is open");
    use egui_kittest::kittest::NodeT as _;
    assert!(menu_entry(&harness, "Go to definition").accesskit_node().is_disabled(), "a primitive");
    harness.key_press(Key::Escape);
    steps(&mut harness, 3);
    let (on_a, _) = canvas_element(&harness, "a, helper");
    harness.input_mut().events.extend([egui::Event::PointerMoved(on_a), button(on_a, secondary, true)]);
    steps(&mut harness, 1);
    harness.input_mut().events.push(button(on_a, secondary, false));
    steps(&mut harness, 3);
    let item = menu_entry(&harness, "Go to definition").rect().center();
    click_at(&mut harness, item, egui::Modifiers::NONE);
    let view = harness.state().host.snapshot().view;
    assert_eq!(view.main.function.as_deref(), Some("helper"));
    assert_eq!(view.preview, None);
    assert_eq!(view.opened, ["main", "helper"]);
}

/// The question of the window about what a run of an agent reaches (io.md 4; issue #239), over everything: the client,
/// the project, the endpoint with the name the program gave (decision of the owner, 2026-11-28), or the folder, and the
/// three answers, each the command `agents.answer_consent`, which the app takes. The values are those of io.md 4.
#[test]
fn a_run_of_an_agent_that_reaches_real_hardware_asks_over_the_window() {
    use labcraft_engine::consent::{Asked, ConsentAnswer, Reaches};
    for theme in ["light", "dark"] {
        let mut harness = harness_with(fake(), prefs_with("appearance.theme", json!(theme)));
        // A question of `claude` on `/p`.
        let question = |id: u64, run: &str, reaches: Reaches, seconds_left: u64| Asked {
            id,
            run: run.to_owned(),
            client: "claude".to_owned(),
            project: Some(PathBuf::from("/p")),
            reaches,
            seconds_left,
        };
        let given = "TCPIP0::10.0.0.5::5025::SOCKET".to_owned();
        let endpoint = question(1, "r3", Reaches::Endpoint { endpoint: "tcp:10.0.0.5:5025".to_owned(), given }, 58);
        harness.state_mut().ide.set_consent_questions(vec![endpoint.clone()]);
        steps(&mut harness, 4);
        for label in ["claude wants to reach real hardware", "tcp:10.0.0.5:5025", "TCPIP0::10.0.0.5::5025::SOCKET", "For this run", "Refuse"] {
            assert!(harness.query_by_label(label).is_some(), "{label}");
        }
        assert!(harness.query_by_label_contains("Its run r3 of /p").is_some());
        assert!(harness.query_by_label_contains("Refused in 58 s").is_some());
        shot(&mut harness, &format!("consent-endpoint-{theme}"));
        harness.get_by_label("Until the window closes").click();
        steps(&mut harness, 4);
        assert_eq!(harness.state_mut().ide.take_agent_asks(), vec![labcraft_ide::agents::Asked::Consent(1, ConsentAnswer::UntilClosed)]);
        assert!(!harness.state().ide.consent_asked(), "answered: no longer shown while the app still lists it");
        harness.state_mut().ide.set_consent_questions(vec![endpoint]);
        steps(&mut harness, 2);
        assert!(harness.query_by_label("claude wants to reach real hardware").is_none());
        // A path: its folder, which the answer covers.
        let path = Reaches::Path { path: PathBuf::from("/data/bench/run1.csv"), folder: PathBuf::from("/data/bench") };
        let folder = question(2, "r4", path, 60);
        harness.state_mut().ide.set_consent_questions(vec![folder]);
        steps(&mut harness, 4);
        assert!(harness.query_by_label("claude wants to reach a folder outside the project").is_some());
        assert!(harness.query_by_label("/data/bench").is_some());
        shot(&mut harness, &format!("consent-folder-{theme}"));
        harness.get_by_label("Refuse").click();
        steps(&mut harness, 4);
        assert_eq!(harness.state_mut().ide.take_agent_asks(), vec![labcraft_ide::agents::Asked::Consent(2, ConsentAnswer::Refuse)]);
        // The name `net` gives, `host:port`, says nothing more than the endpoint: no row for it (review of #239).
        let plain = Reaches::Endpoint { endpoint: "tcp:10.0.0.5:5025".to_owned(), given: "10.0.0.5:5025".to_owned() };
        harness.state_mut().ide.set_consent_questions(vec![question(3, "r5", plain, 60)]);
        steps(&mut harness, 4);
        assert!(harness.query_by_label("tcp:10.0.0.5:5025").is_some());
        assert!(harness.query_by_label("Name in the program").is_none());
        // Escape refuses (decision of the owner, 2026-11-28).
        harness.key_press(Key::Escape);
        steps(&mut harness, 4);
        assert_eq!(harness.state_mut().ide.take_agent_asks(), vec![labcraft_ide::agents::Asked::Consent(3, ConsentAnswer::Refuse)]);
        assert!(!harness.state().ide.consent_asked());
    }
}

/// Real hardware (ide.md 4 and 6; io.md 9; #578): the bench with no simulation file, the default of a project that has
/// none, and an entry of the menu `Run`; in real time, the default of the toolbar, F5 starts `run.start` with no `sim`
/// and `mode: "real_time"` (commands.md 6.4), and the panel says Real hardware. Where the host has no native library
/// (the web), the same bench is said No simulation.
#[test]
fn real_hardware_is_the_bench_with_no_simulation_file() {
    for theme in ["light", "dark"] {
        let mut harness = harness_with(fake(), prefs_with("appearance.theme", json!(theme)));
        let answer = "labcraft 1\n\nuse core\n\nfn answer() -> (y: f64) {\n    y = core.add(1.0, 2.0)\n}\n";
        harness.state().host.session.borrow_mut().execute("file.write", &json!({ "path": "answer.lcf", "text": answer })).unwrap();
        run_in_palette(&mut harness, "view.show_function {\"function\": \"answer\"}");
        steps(&mut harness, 4);
        assert_eq!(harness.state().ide.bench(None), labcraft_ide::RunOn::RealHardware);
        click_role(&mut harness, "Run", egui::accesskit::Role::Tab);
        steps(&mut harness, 3);
        // A host without the native libraries (the web): the bench has no file, and is said No simulation.
        harness.get_by_role(egui::accesskit::Role::ComboBox).click();
        steps(&mut harness, 3);
        assert!(harness.query_by_label("Real hardware").is_none(), "not on a host without the native libraries");
        assert!(harness.query_all_by_label_contains("No simulation").count() >= 2, "the segment and the entry of the combo");
        harness.key_press(Key::Escape);
        steps(&mut harness, 3);
        harness.state_mut().ide.set_reaches_hardware(true);
        steps(&mut harness, 6);
        // No simulation file in the project: Real hardware, in real time, which the panel says.
        assert_eq!(harness.state().ide.bench(None), labcraft_ide::RunOn::RealHardware, "the default with no simulation file");
        assert!(harness.query_by_label_contains("Real hardware: real time").is_some());
        harness.get_by_role(egui::accesskit::Role::ComboBox).click();
        steps(&mut harness, 3);
        assert!(harness.query_by_label("No simulation").is_none(), "the entry is gone");
        harness.key_press(Key::Escape);
        steps(&mut harness, 3);
        shot(&mut harness, &format!("run-real-hardware-{theme}"));
        harness.state().host.sent.borrow_mut().clear();
        harness.key_press(Key::F5);
        steps(&mut harness, 4);
        let sent = harness.state().host.sent.borrow().clone();
        let start = sent.iter().find(|(id, _)| id == "run.start").map(|(_, params)| params.clone()).expect("run.start");
        assert_eq!(start["mode"], "real_time", "{start}");
        assert!(start.get("sim").is_none(), "{start}");
        // The menu: no simulation file was chosen, so a second time it stays on Real hardware.
        from_palette(&mut harness, "ide.real_hardware");
        assert_eq!(harness.state().ide.bench(None), labcraft_ide::RunOn::RealHardware);
    }
    let keymap = labcraft_ide::keys::keymap(craft_keymap::Platform::Windows);
    let desktop = labcraft_ide::keys::Offers { agents: true, hardware: true, updates: true, ..labcraft_ide::keys::Offers::default() };
    let entries = labcraft_ide::catalog::palette_entries(&keymap, true, &desktop);
    let web = labcraft_ide::catalog::palette_entries(&keymap, true, &labcraft_ide::keys::Offers { hardware: false, updates: false, ..desktop });
    assert!(web.iter().all(|entry| entry.id != "ide.real_hardware"), "not where the host has no native library");
    let real = entries.iter().find(|entry| entry.id == "ide.real_hardware").expect("an entry of the palette");
    assert_eq!(real.state, kit_shell::palette::State::Enabled);
}

/// Whether the command palette is open.
fn palette_open(harness: &Harness<'_, State>) -> bool {
    use egui_kittest::kittest::NodeT as _;
    let placeholder = Some("Search a command, or type an id and a JSON object");
    harness.query_all_by_role(egui::accesskit::Role::TextInput).any(|node| node.accesskit_node().placeholder() == placeholder)
}

/// Review of #239, defect 5: Escape on the question refuses it, and reaches nothing else: the command palette, open under
/// the question, stays open.
#[test]
fn escape_on_the_question_reaches_nothing_else() {
    use labcraft_engine::consent::{Asked, ConsentAnswer, Reaches};
    let mut harness = harness(fake());
    palette_key(&mut harness);
    steps(&mut harness, 3);
    assert!(palette_open(&harness));
    let reaches = Reaches::Endpoint { endpoint: "tcp:10.0.0.5:5025".to_owned(), given: "10.0.0.5:5025".to_owned() };
    let question = Asked { id: 7, run: "r1".to_owned(), client: "claude".to_owned(), project: Some(PathBuf::from("/p")), reaches, seconds_left: 60 };
    harness.state_mut().ide.set_consent_questions(vec![question]);
    steps(&mut harness, 3);
    harness.key_press(Key::Escape);
    steps(&mut harness, 3);
    assert_eq!(harness.state_mut().ide.take_agent_asks(), vec![labcraft_ide::agents::Asked::Consent(7, ConsentAnswer::Refuse)]);
    assert!(palette_open(&harness), "the palette did not see Escape");
}

/// Review of #239, defect 6: F5 on a simulation file looks whether it is still there before it starts: gone, nothing is
/// sent with it, the choice goes back to the default bench, and the window says why. With #578, the menu `Run > Real
/// hardware` chooses Real hardware, and a second time the simulation file chosen last.
#[test]
fn f5_never_sends_a_simulation_file_gone() {
    let answer = "labcraft 1\n\nuse core\n\nfn answer() -> (y: f64) {\n    y = core.add(1.0, 2.0)\n}\n";
    let mut harness = harness(fake_with(&[("/p/answer.lcf", answer), ("/p/bench.toml", "")]));
    harness.state_mut().ide.set_reaches_hardware(true);
    run_in_palette(&mut harness, "view.show_function {\"function\": \"answer\"}");
    steps(&mut harness, 4);
    click_role(&mut harness, "Run", egui::accesskit::Role::Tab);
    steps(&mut harness, 4);
    harness.get_by_role(egui::accesskit::Role::ComboBox).click();
    steps(&mut harness, 3);
    harness.get_by_label("bench.toml").click();
    steps(&mut harness, 3);
    assert_eq!(harness.state().ide.bench(None), labcraft_ide::RunOn::File("bench.toml".to_owned()));
    from_palette(&mut harness, "ide.real_hardware");
    assert_eq!(harness.state().ide.bench(None), labcraft_ide::RunOn::RealHardware);
    from_palette(&mut harness, "ide.real_hardware");
    assert_eq!(harness.state().ide.bench(None), labcraft_ide::RunOn::File("bench.toml".to_owned()), "the file chosen last");
    // The file goes; the panel is not shown, so its list is not asked again.
    click_role(&mut harness, "Problems", egui::accesskit::Role::Tab);
    steps(&mut harness, 3);
    labcraft_engine::Workspace::remove_file(&*harness.state().host.memory, std::path::Path::new("/p/bench.toml")).unwrap();
    harness.state().host.sent.borrow_mut().clear();
    harness.key_press(Key::F5);
    steps(&mut harness, 6);
    let sent = harness.state().host.sent.borrow().clone();
    assert!(sent.iter().all(|(id, _)| id != "run.start"), "{sent:?}");
    assert_eq!(harness.state().ide.bench(None), labcraft_ide::RunOn::RealHardware, "no simulation file left");
    assert!(harness.query_by_label_contains("is gone").is_some());
}

/// The status-bar buttons that say `text`: the segment of the bench, not the entries of the combo of the `Run` panel
/// (those are there only while it is open), nor the line of the panel.
fn segments(harness: &Harness<'_, State>, text: &str) -> usize {
    use egui_kittest::kittest::NodeT as _;
    harness.query_all_by_label(text).filter(|node| node.accesskit_node().role() == egui::accesskit::Role::Button).count()
}

/// Whether the segment that says `text` is drawn in a warm colour (the warning colour of the theme): its rectangle,
/// rendered, holds a pixel whose red is far above its blue; the text of the bar is grey in both themes.
fn tinted(harness: &mut Harness<'_, State>, text: &str) -> bool {
    let rect = harness.get_by_label(text).rect();
    let scale = harness.ctx.pixels_per_point();
    let image = harness.render().unwrap();
    let (x0, x1) = ((rect.min.x * scale) as u32, ((rect.max.x * scale) as u32).min(image.width()));
    let (y0, y1) = ((rect.min.y * scale) as u32, ((rect.max.y * scale) as u32).min(image.height()));
    (y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y))).any(|(x, y)| {
        let [red, _, blue, _] = image.get_pixel(x, y).0;
        i32::from(red) - i32::from(blue) > 60
    })
}

/// A project of a function and, when `bench` is, a simulation file; where it would run on the hardware.
fn bench_harness(bench: bool, theme: &str) -> Harness<'static, State> {
    let answer = "labcraft 1\n\nuse core\n\nfn answer() -> (y: f64) {\n    y = core.add(1.0, 2.0)\n}\n";
    let mut files = vec![("/p/answer.lcf", answer)];
    if bench {
        files.push(("/p/bench.toml", ""));
    }
    let mut harness = harness_with(fake_with(&files), prefs_with("appearance.theme", json!(theme)));
    run_in_palette(&mut harness, "view.show_function {\"function\": \"answer\"}");
    steps(&mut harness, 4);
    harness
}

/// A new check of the project, by writing `answer` again with a comment more.
fn recheck(harness: &mut Harness<'_, State>, comment: &str) {
    let text = format!("labcraft 1\n\nuse core\n\n/// {comment}\nfn answer() -> (y: f64) {{\n    y = core.add(1.0, 2.0)\n}}\n");
    harness.state().host.session.borrow_mut().execute("file.write", &json!({ "path": "answer.lcf", "text": text })).unwrap();
    // What the watcher of the folder does after a change of files (`Session::files_changed`): a new check.
    harness.state().host.session.borrow_mut().files_changed();
    steps(harness, 6);
}

/// The status bar says where a run would go (ide.md 2, #537): `Simulation` while the bench is a simulation file, the
/// default of a project that has one; `Real hardware`, tinted, once the `Run` panel chooses it, in real time on a host
/// that reaches it; `No simulation` where the host cannot. A click shows the `Run` panel, even behind another tab.
/// The texts are those of the issue; the tint is read from the rendered pixels of the segment.
#[test]
fn the_status_bar_says_where_a_run_would_go() {
    for theme in ["light", "dark"] {
        let mut harness = bench_harness(true, theme);
        // A host without the native libraries: the bench has no hardware to reach, and the segment is not tinted.
        assert_eq!(segments(&harness, "No simulation"), 1);
        assert!(!tinted(&mut harness, "No simulation"));
        harness.state_mut().ide.set_reaches_hardware(true);
        steps(&mut harness, 4);
        assert_eq!(segments(&harness, "Simulation"), 1, "the simulation file of the project, by default");
        assert_eq!(segments(&harness, "Real hardware"), 0);
        assert!(!tinted(&mut harness, "Simulation"));
        shot(&mut harness, &format!("status-simulation-{theme}"));
        // The `Run` panel chooses Real hardware.
        click_role(&mut harness, "Run", egui::accesskit::Role::Tab);
        steps(&mut harness, 3);
        harness.get_by_role(egui::accesskit::Role::ComboBox).click();
        steps(&mut harness, 3);
        harness.get_by_label("Real hardware").click();
        steps(&mut harness, 4);
        assert_eq!(harness.state().ide.bench(None), labcraft_ide::RunOn::RealHardware);
        assert_eq!(segments(&harness, "Simulation"), 0);
        assert_eq!(segments(&harness, "Real hardware"), 1);
        assert!(tinted(&mut harness, "Real hardware"), "only Real hardware is tinted");
        shot(&mut harness, &format!("status-real-hardware-{theme}"));
        // A click on the segment shows the `Run` panel, which another tab hid.
        click_role(&mut harness, "Problems", egui::accesskit::Role::Tab);
        steps(&mut harness, 3);
        assert!(harness.query_by_label_contains("Real hardware: real time").is_none(), "the Run panel is hidden");
        harness.state().host.sent.borrow_mut().clear();
        harness.get_by_label("Real hardware").click();
        steps(&mut harness, 4);
        assert!(harness.query_by_label_contains("Real hardware: real time").is_some(), "the Run panel is shown");
        assert!(harness.state().host.sent.borrow().iter().all(|(id, _)| id != "view.toggle_panel"), "no command of the program");
    }
}

/// A project of a function, with a simulation file when `bench` is, on the simulated clock of the toolbar, where it
/// reaches the hardware when `hardware` is; the function shown, and its operator window opened.
fn operator_harness(bench: bool, hardware: bool, theme: &str) -> Harness<'static, State> {
    let answer = "labcraft 1\n\nuse core\n\nfn answer() -> (y: f64) {\n    y = core.add(1.0, 2.0)\n}\n";
    let mut files = vec![("/p/answer.lcf", answer)];
    if bench {
        files.push(("/p/bench.toml", ""));
    }
    let mut harness = harness_with(fake_with(&files), simulated(prefs_with("appearance.theme", json!(theme))));
    run_in_palette(&mut harness, "view.show_function {\"function\": \"answer\"}");
    harness.state_mut().ide.set_reaches_hardware(hardware);
    steps(&mut harness, 4);
    harness
}

/// The operator window of `answer`, asked of the session as a command does (ide.md 9).
fn open_operator(harness: &mut Harness<'_, State>) {
    harness.state().host.session.borrow_mut().execute("view.operator_window", &json!({ "function": "answer" })).unwrap();
    steps(harness, 6);
    assert!(harness.query_by_label_contains("answer: operator").is_some(), "the operator window is open");
}

/// While the operator window is open, which always runs in real time, the segment says Real hardware, tinted, even on
/// the simulated clock of the toolbar, when Real hardware is chosen on a host that reaches it, and its hover says both;
/// closed, by the user or by the session, it says No simulation again (ide.md 2, #605). With a simulation file chosen,
/// or on a host that reaches no hardware, the operator window changes nothing. The texts are those of the rule of the
/// issue, the tint is read from the rendered pixels.
#[test]
fn the_status_bar_says_real_hardware_while_the_operator_window_is_open() {
    let hover_text = "The operator window runs in real time and reaches the real instruments; a run of this window, on the simulated clock, reaches none. Click to show the Run panel";
    for theme in ["light", "dark"] {
        // No simulation file: Real hardware is the bench, but the clock is simulated and no operator window is open.
        let mut harness = operator_harness(false, true, theme);
        assert_eq!(segments(&harness, "No simulation"), 1);
        assert_eq!(segments(&harness, "Real hardware"), 0);
        assert!(!tinted(&mut harness, "No simulation"));
        // The operator window opens: it runs in real time, on the bench of the `Run` panel.
        open_operator(&mut harness);
        assert_eq!(segments(&harness, "No simulation"), 0);
        assert_eq!(segments(&harness, "Real hardware"), 1);
        assert!(tinted(&mut harness, "Real hardware"), "tinted as the real time of the toolbar tints it");
        shot(&mut harness, &format!("status-operator-real-hardware-{theme}"));
        // Its hover says both.
        let at = harness.get_by_label("Real hardware").rect().center();
        harness.hover_at(at);
        steps(&mut harness, 12);
        assert!(harness.query_by_label(hover_text).is_some(), "the hover says both");
        // Closed by the user, with the cross of its window: the session is asked, and the bar follows.
        harness.get_by_label("Close window").click();
        steps(&mut harness, 6);
        assert!(harness.query_by_label_contains("answer: operator").is_none(), "the operator window is closed");
        assert_eq!(segments(&harness, "No simulation"), 1);
        assert_eq!(segments(&harness, "Real hardware"), 0);
        assert!(!tinted(&mut harness, "No simulation"));
        // Opened again, and closed by the session.
        open_operator(&mut harness);
        assert_eq!(segments(&harness, "Real hardware"), 1);
        harness.state().host.session.borrow_mut().execute("view.close_operator_window", &json!({})).unwrap();
        steps(&mut harness, 6);
        assert_eq!(segments(&harness, "No simulation"), 1);
        assert_eq!(segments(&harness, "Real hardware"), 0);
        // A simulation file is the bench: the operator window changes nothing, and nothing is tinted.
        let mut harness = operator_harness(true, true, theme);
        open_operator(&mut harness);
        assert_eq!(segments(&harness, "Simulation"), 1);
        assert_eq!(segments(&harness, "Real hardware"), 0);
        assert!(!tinted(&mut harness, "Simulation"));
        // A host that reaches no hardware: no tint either.
        let mut harness = operator_harness(false, false, theme);
        open_operator(&mut harness);
        assert_eq!(segments(&harness, "No simulation"), 1);
        assert_eq!(segments(&harness, "Real hardware"), 0);
        assert!(!tinted(&mut harness, "No simulation"));
    }
}

/// The segment is not drawn where it could say Real hardware for want of knowing the simulation files, nor with no
/// function shown (ide.md 2).
#[test]
fn the_status_bar_segment_waits_for_the_files_and_for_a_function() {
    let mut harness = bench_harness(true, "light");
    harness.state().host.describe_fails.set(true);
    harness.state_mut().ide.set_reaches_hardware(true);
    steps(&mut harness, 4);
    for text in ["Real hardware", "Simulation", "No simulation"] {
        assert_eq!(segments(&harness, text), 0, "{text}: the files are not known");
    }
    // The next check, with the project described again: the list is known, and the segment says it.
    harness.state().host.describe_fails.set(false);
    recheck(&mut harness, "again");
    assert_eq!(segments(&harness, "Simulation"), 1);
    // No function shown, no segment.
    harness.state().host.session.borrow_mut().execute("view.close_all", &json!({})).unwrap();
    steps(&mut harness, 4);
    for text in ["Real hardware", "Simulation", "No simulation"] {
        assert_eq!(segments(&harness, text), 0, "{text}: no function shown");
    }
}

/// The segment follows the files of the project after a check, with the `Run` panel hidden: a simulation file added
/// shows `Simulation`, deleted shows Real hardware again; one chosen and gone is said so, as a run says it.
#[test]
fn the_status_bar_segment_follows_the_simulation_files() {
    let mut harness = bench_harness(false, "light");
    harness.state_mut().ide.set_reaches_hardware(true);
    steps(&mut harness, 4);
    assert_eq!(segments(&harness, "Real hardware"), 1, "no simulation file");
    let memory = harness.state().host.memory.clone();
    labcraft_engine::Workspace::write(&*memory, std::path::Path::new("/p/bench.toml"), b"").unwrap();
    labcraft_engine::Workspace::write(&*memory, std::path::Path::new("/p/other.toml"), b"").unwrap();
    recheck(&mut harness, "added");
    assert_eq!(segments(&harness, "Simulation"), 1, "a file added");
    assert_eq!(segments(&harness, "Real hardware"), 0);
    // Chosen in the panel (the default is the first file, bench.toml), then gone: the choice stays, and the segment says so.
    click_role(&mut harness, "Run", egui::accesskit::Role::Tab);
    steps(&mut harness, 3);
    harness.get_by_role(egui::accesskit::Role::ComboBox).click();
    steps(&mut harness, 3);
    harness.get_by_label("other.toml").click();
    steps(&mut harness, 3);
    click_role(&mut harness, "Problems", egui::accesskit::Role::Tab);
    steps(&mut harness, 3);
    labcraft_engine::Workspace::remove_file(&*memory, std::path::Path::new("/p/other.toml")).unwrap();
    recheck(&mut harness, "gone");
    assert_eq!(harness.state().ide.bench(None), labcraft_ide::RunOn::File("other.toml".to_owned()), "still chosen");
    assert_eq!(segments(&harness, "Simulation file gone"), 1);
    assert_eq!(segments(&harness, "Real hardware"), 0);
    assert_eq!(segments(&harness, "Simulation"), 0);
}

/// In a copy of the examples, each runs on its own bench until the user chooses one (ide.md 4 and 10), which F5 gives to
/// `run.start`; a function that is none of them, and another project, run on the first simulation file of the project. A
/// bench chosen is that of every function.
#[test]
fn each_example_runs_on_its_own_bench_until_one_is_chosen() {
    use labcraft_ide::RunOn;
    let answer = |name: &str| format!("labcraft 1\n\nuse core\n\nfn {name}() -> (y: f64) {{\n    y = core.add(1.0, 2.0)\n}}\n");
    let (soak, other) = (answer("soak_bench"), answer("other"));
    let files: [(&str, &str); 4] =
        [("/p/soak_bench/soak_bench.lcf", &soak), ("/p/other.lcf", &other), ("/p/bench.toml", ""), ("/p/soak_bench/supply.toml", "")];
    let mut harness = harness(fake_with(&files));
    harness.state_mut().ide.set_reaches_hardware(true);
    steps(&mut harness, 4);
    let on = |file: &str| RunOn::File(file.to_owned());
    let example = Some("soak_bench.soak_bench");
    assert_eq!(harness.state().ide.bench(example), on("bench.toml"), "another project that has a function of this name");
    harness.state_mut().ide.set_examples(true);
    assert_eq!(harness.state().ide.bench(example), on("soak_bench/supply.toml"));
    assert_eq!(harness.state().ide.bench(Some("other")), on("bench.toml"));
    for (function, file) in [("soak_bench.soak_bench", "soak_bench/supply.toml"), ("other", "bench.toml")] {
        run_in_palette(&mut harness, &format!("view.show_function {{\"function\": \"{function}\"}}"));
        steps(&mut harness, 4);
        harness.state().host.sent.borrow_mut().clear();
        harness.key_press(Key::F5);
        steps(&mut harness, 8);
        let sent = harness.state().host.sent.borrow().clone();
        let start = sent.iter().find(|(id, _)| id == "run.start").map(|(_, params)| params.clone()).expect("run.start");
        assert_eq!((&start["function"], &start["sim"]), (&json!(function), &json!(file)), "{start}");
        // One run at a time: this one ends first.
        harness.key_press_modifiers(Modifiers::SHIFT, Key::F5);
        steps(&mut harness, 8);
    }
    from_palette(&mut harness, "ide.real_hardware");
    assert_eq!(harness.state().ide.bench(example), RunOn::RealHardware);
    from_palette(&mut harness, "ide.real_hardware");
    assert_eq!(harness.state().ide.bench(example), on("soak_bench/supply.toml"), "none was chosen: each on its own again");
    assert_eq!(harness.state().ide.bench(Some("other")), on("bench.toml"));
    // Its own file gone: said, never another bench unseen.
    labcraft_engine::Workspace::remove_file(&*harness.state().host.memory, std::path::Path::new("/p/soak_bench/supply.toml")).unwrap();
    run_in_palette(&mut harness, "view.show_function {\"function\": \"soak_bench.soak_bench\"}");
    steps(&mut harness, 4);
    harness.state().host.sent.borrow_mut().clear();
    harness.key_press(Key::F5);
    steps(&mut harness, 8);
    let sent = harness.state().host.sent.borrow().clone();
    assert!(sent.iter().all(|(id, _)| id != "run.start"), "{sent:?}");
    assert!(harness.query_by_label_contains("`soak_bench/supply.toml` is gone").is_some());
}

/// #578, review: a simulation file the window showed as its bench by default, never chosen, that is gone at F5 is said so,
/// as a file chosen is: the run never falls back to Real hardware, in real time, unseen.
#[test]
fn f5_never_falls_back_to_real_hardware_from_a_default_file_gone() {
    let answer = "labcraft 1

use core

fn answer() -> (y: f64) {
    y = core.add(1.0, 2.0)
}
";
    let mut harness = harness(fake_with(&[("/p/answer.lcf", answer), ("/p/bench.toml", "")]));
    harness.state_mut().ide.set_reaches_hardware(true);
    run_in_palette(&mut harness, "view.show_function {\"function\": \"answer\"}");
    steps(&mut harness, 4);
    assert_eq!(harness.state().ide.bench(None), labcraft_ide::RunOn::File("bench.toml".to_owned()), "the default, known without the Run panel");
    labcraft_engine::Workspace::remove_file(&*harness.state().host.memory, std::path::Path::new("/p/bench.toml")).unwrap();
    harness.state().host.sent.borrow_mut().clear();
    harness.key_press(Key::F5);
    steps(&mut harness, 6);
    let sent = harness.state().host.sent.borrow().clone();
    assert!(sent.iter().all(|(id, _)| id != "run.start"), "{sent:?}");
    assert!(harness.query_by_label_contains("is gone").is_some());
    assert_eq!(harness.state().ide.bench(None), labcraft_ide::RunOn::RealHardware, "said, then the default of a project with none");
}

/// #578: the toggle always wins: a function that reads its panel live (`ui.get` of a control that is no input) runs on the
/// simulated clock when the toolbar says so, with no `mode` (ide.md 3; commands.md 6.4).
#[test]
fn a_function_that_reads_its_panel_live_follows_the_toggle() {
    let peek = "labcraft 1

use ui

fn peek() -> (b: bool) {
    b = ui.get(stop)
}

panel {
    control stop: button
}
";
    let mut harness = harness_with(fake_with(&[("/p/peek.lcf", peek)]), simulated(Prefs::default()));
    run_in_palette(&mut harness, "view.show_function {\"function\": \"peek\"}");
    steps(&mut harness, 4);
    assert!(harness.state().host.snapshot().view.functions.iter().any(|listed| listed.function == "peek" && listed.live), "it reads its panel live");
    harness.state().host.sent.borrow_mut().clear();
    harness.key_press(Key::F5);
    let report = final_report(&mut harness);
    let sent = harness.state().host.sent.borrow().clone();
    let start = sent.iter().find(|(id, _)| id == "run.start").map(|(_, params)| params.clone()).expect("run.start");
    assert!(start.get("mode").is_none(), "{start}");
    assert_eq!(report["mode"], "deterministic", "{report}");
}

/// A function that waits two seconds, for the clock of the toolbar (#578).
const PAUSE: &str = "labcraft 1

use time

fn pause() -> (err: error) {
    err = time.wait(2 s)
}
";

/// Whether the toggle of the clock is on, real time, as the readers of the screen hear it.
fn real_time_on(harness: &Harness<'_, State>) -> bool {
    use egui_kittest::kittest::NodeT as _;
    harness.get_by_label("Real time").accesskit_node().toggled() == Some(egui::accesskit::Toggled::True)
}

/// The final report of the run the window started, once it ended: `run.status` asked of the session until then.
fn final_report(harness: &mut Harness<'_, State>) -> Value {
    for _ in 0..1000 {
        steps(harness, 1);
        let status = harness.state().host.session.borrow_mut().execute("run.status", &json!({})).ok();
        if let Some(status) = status.filter(|status| status["status"] != "running") {
            return status;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("the run never ended");
}

/// #578, acceptance: the clock is a toggle of the toolbar, real time by default. A function that waits 2 s, with no panel,
/// on the simulation file of the project (the default bench of a project that has one): in real time it lasts about 2 s
/// and its report says `"mode": "real_time"`; on the simulated clock it ends at once, with `"simulated_ms": 2000`
/// (commands.md 7). Worked out from the issue and commands.md 6.4 and 7.
#[test]
#[expect(clippy::disallowed_methods, reason = "a native test, never built for WASM, where the clock traps")]
fn the_clock_of_the_toolbar_gives_the_mode_of_the_run() {
    let fake = fake_on(&[("/p/pause.lcf", PAUSE), ("/p/bench.toml", "")], Arc::new(Real(std::time::Instant::now())));
    let mut harness = harness(fake);
    harness.state_mut().ide.set_reaches_hardware(true);
    run_in_palette(&mut harness, "view.show_function {\"function\": \"pause\"}");
    steps(&mut harness, 4);
    assert!(real_time_on(&harness), "real time by default");
    shot(&mut harness, "clock-real-time");
    for real_time in [true, false] {
        if !real_time {
            // The toggle of the toolbar, by its name, whatever its state.
            harness.get_by_label("Real time").click();
            steps(&mut harness, 4);
            assert!(!real_time_on(&harness), "the toggle says its state");
            shot(&mut harness, "clock-simulated");
        }
        harness.state().host.sent.borrow_mut().clear();
        let start = std::time::Instant::now();
        harness.key_press(Key::F5);
        let report = final_report(&mut harness);
        let lasted = start.elapsed();
        let sent = harness.state().host.sent.borrow().clone();
        let asked = sent.iter().find(|(id, _)| id == "run.start").map(|(_, params)| params.clone()).expect("run.start");
        assert_eq!(asked["sim"], "bench.toml", "the default bench: the simulation file of the project; {asked}");
        assert_eq!(report["status"], "ok", "{report}");
        if real_time {
            assert_eq!(report["mode"], "real_time", "{report}");
            assert!(lasted >= std::time::Duration::from_millis(1900), "{lasted:?}");
        } else {
            assert_eq!(report["mode"], "deterministic", "{report}");
            assert_eq!(report["clock"]["simulated_ms"].as_f64(), Some(2000.0), "{report}");
            // The time of the run itself: its thread can start seconds late, while another test of the same process loads a library
            // and holds the lock of the dynamic loader.
            assert!(report["clock"]["real_ms"].as_u64().is_some_and(|real| real < 1500), "at once: {report}");
        }
    }
}

/// Puts two values in a queue of eight, then waits a minute.
const FILL: &str = "labcraft 1

use queue
use time

fn fill() -> (err: error) {
    readings, e0 = queue.new<f64>(capacity: 8)
    e1 = queue.enqueue(readings, 1.0, err: e0)
    e2 = queue.enqueue(readings, 2.0, err: e1)
    waited = time.wait(60 s, err: e2)
    err = queue.close(readings, err: waited)
}
";

/// Issue 637, ide.md 4: while a run goes, the panel `Run` says how full each of its queues is; it is no longer said once the run
/// ends. Two values of eight, by hand from [`FILL`].
#[test]
#[expect(clippy::disallowed_methods, reason = "a native test, never built for WASM, where the clock traps")]
fn the_panel_run_says_how_full_the_queues_of_a_run_are() {
    let mut harness = harness(fake_on(&[("/p/fill.lcf", FILL)], Arc::new(Real(std::time::Instant::now()))));
    run_in_palette(&mut harness, "view.show_function {\"function\": \"fill\"}");
    steps(&mut harness, 4);
    click_role(&mut harness, "Run", egui::accesskit::Role::Tab);
    steps(&mut harness, 3);
    harness.key_press(Key::F5);
    let line = "Queue readings: 2 of 8";
    for _ in 0..1000 {
        steps(&mut harness, 1);
        if harness.query_by_label(line).is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(harness.query_by_label(line).is_some(), "the panel says how full `readings` is");
    shot(&mut harness, "queue-depth");
    harness.key_press_modifiers(Modifiers::SHIFT, Key::F5);
    let report = final_report(&mut harness);
    assert_eq!(report["status"], "aborted", "{report}");
    steps(&mut harness, 40);
    assert!(harness.query_by_label(line).is_none(), "the run ended");
}

/// #578, acceptance: Real hardware on the simulated clock is the pure computation: `run.start` goes with no `sim` and no
/// `mode` (deterministic, commands.md 6.4), so that a real name gives `io.needs_real_time` (io.md 3; the session test
/// `real_hardware_on_the_simulated_clock_reaches_no_real_name` runs it), and the panel says No simulation. The clock, a
/// setting of the user, is kept across a restart: a window opened again on the prefs it left runs on the simulated clock.
#[test]
fn real_hardware_on_the_simulated_clock_reaches_nothing() {
    let answer = "labcraft 1

use core

fn answer() -> (y: f64) {
    y = core.add(1.0, 2.0)
}
";
    let mut harness = harness(fake_with(&[("/p/answer.lcf", answer)]));
    harness.state_mut().ide.set_reaches_hardware(true);
    run_in_palette(&mut harness, "view.show_function {\"function\": \"answer\"}");
    steps(&mut harness, 4);
    run_in_palette(&mut harness, "ide.real_time");
    assert_eq!(harness.state().ide.prefs().settings.get(labcraft_engine::settings::REAL_TIME), Some(&json!(false)));
    // A restart: a window on the prefs the other kept.
    let prefs = harness.state().ide.prefs();
    let mut harness = harness_with(fake_with(&[("/p/answer.lcf", answer)]), prefs);
    harness.state_mut().ide.set_reaches_hardware(true);
    run_in_palette(&mut harness, "view.show_function {\"function\": \"answer\"}");
    steps(&mut harness, 4);
    assert!(!real_time_on(&harness), "the toggle kept its state");
    click_role(&mut harness, "Run", egui::accesskit::Role::Tab);
    steps(&mut harness, 6);
    assert_eq!(harness.state().ide.bench(None), labcraft_ide::RunOn::RealHardware);
    assert!(harness.query_by_label_contains("Real hardware").is_none(), "no warning: nothing is reached");
    harness.get_by_role(egui::accesskit::Role::ComboBox).click();
    steps(&mut harness, 3);
    assert!(
        harness.query_all_by_label("No simulation").count() >= 2,
        "said No simulation on the simulated clock: the segment and the entry of the combo"
    );
    assert!(harness.query_by_label("Real hardware").is_none());
    harness.key_press(Key::Escape);
    steps(&mut harness, 3);
    harness.state().host.sent.borrow_mut().clear();
    harness.key_press(Key::F5);
    let report = final_report(&mut harness);
    let sent = harness.state().host.sent.borrow().clone();
    let asked = sent.iter().find(|(id, _)| id == "run.start").map(|(_, params)| params.clone()).expect("run.start");
    assert!(asked.get("mode").is_none() && asked.get("sim").is_none(), "{asked}");
    assert_eq!(report["mode"], "deterministic", "{report}");
}

/// The lines of a run with `console.write_line`, as the report of `run.status` gives them (commands.md 7): `a` at 0 ms and `b`
/// at 5 ms of the clock of the run.
fn console_report(status: &str, lines: usize) -> Value {
    let all = [json!({ "t_ms": 0.0, "text": "a" }), json!({ "t_ms": 5.0, "text": "b" })];
    let mut report = json!({ "status": status, "run": "r1", "function": "answer", "clock": { "real_ms": 12.0 } });
    if lines > 0 {
        report["console"] = json!({ "lines": &all[..lines], "truncated": false });
    }
    report
}

/// ide.md 4, issue 236: the view `Console` has the lines of the run of the function shown, each with its time,
/// as they come; running the function again empties it. Each expected row is worked out by hand from the reports given.
#[test]
fn the_console_shows_the_lines_of_the_run_with_their_times_and_a_new_run_empties_it() {
    for theme in ["light", "dark"] {
        let mut harness = harness_with(fake(), prefs_with("appearance.theme", json!(theme)));
        let answer = "labcraft 1\n\nuse core\n\nfn answer() -> (y: f64) {\n    y = core.add(1.0, 2.0)\n}\n";
        harness.state().host.session.borrow_mut().execute("file.write", &json!({ "path": "answer.lcf", "text": answer })).unwrap();
        run_in_palette(&mut harness, "view.show_function {\"function\": \"answer\"}");
        steps(&mut harness, 4);
        click_role(&mut harness, "Run", egui::accesskit::Role::Tab);
        steps(&mut harness, 3);
        // The run goes on with one line, then ends with both.
        *harness.state().host.scripted.borrow_mut() =
            [console_report("running", 0), console_report("running", 1), console_report("ok", 2)].into_iter().collect();
        harness.key_press(Key::F5);
        for _ in 0..200 {
            steps(&mut harness, 2);
            if harness.query_by_label_contains("Ended").is_some() {
                break;
            }
        }
        steps(&mut harness, 4);
        assert!(harness.query_by_label_contains("Ended").is_some(), "the run ended");
        click_role(&mut harness, "Console (2)", egui::accesskit::Role::Tab);
        // Two rows, each with its time: `0 ms` and `a`, `5 ms` and `b`.
        for label in ["0 ms", "a", "5 ms", "b"] {
            assert!(harness.query_by_label(label).is_some(), "{label}");
        }
        shot(&mut harness, &format!("console-two-lines-{theme}"));
        // The function runs again: `Console` stays in front and starts empty, and says so until a line comes.
        *harness.state().host.scripted.borrow_mut() = std::iter::repeat_n(console_report("running", 0), 200).collect();
        harness.key_press(Key::F5);
        steps(&mut harness, 6);
        for label in ["a", "b"] {
            assert!(harness.query_by_label(label).is_none(), "{label}: emptied by the new run");
        }
        assert!(has_tab(&harness, "Console"), "no count when it holds no line");
        assert!(harness.query_by_label("This run has written no line with console.write_line yet").is_some(), "the run goes on");
        shot(&mut harness, &format!("console-empty-{theme}"));
    }
}

/// `Console` moved to the right area shows the lines of a run while `Run`, at the bottom, shows its end; back at the bottom, it is
/// the last tab there.
#[test]
fn the_lines_of_a_run_show_beside_its_end() {
    let mut harness = harness(fake());
    let answer = "labcraft 1\n\nuse core\n\nfn answer() -> (y: f64) {\n    y = core.add(1.0, 2.0)\n}\n";
    harness.state().host.session.borrow_mut().execute("file.write", &json!({ "path": "answer.lcf", "text": answer })).unwrap();
    run_in_palette(&mut harness, "view.show_function {\"function\": \"answer\"}");
    // `Console` is in front when it goes: `Run` takes its place, before any run brings it there.
    for area in ["left", "right"] {
        click_role(&mut harness, "Console", egui::accesskit::Role::Tab);
        steps(&mut harness, 3);
        assert_eq!(zones(&harness).bottom.active, Some(labcraft_ide::Pane::Console));
        run_in_palette(&mut harness, &format!("view.move_panel {{\"panel\": \"console\", \"area\": \"{area}\"}}"));
        steps(&mut harness, 4);
        assert_eq!(zones(&harness).bottom.active, Some(labcraft_ide::Pane::Run), "{area}");
        if area == "left" {
            run_in_palette(&mut harness, "view.move_panel {\"panel\": \"console\", \"area\": \"bottom\"}");
            steps(&mut harness, 3);
        }
    }
    *harness.state().host.scripted.borrow_mut() = [console_report("running", 1), console_report("ok", 2)].into_iter().collect();
    harness.key_press(Key::F5);
    for _ in 0..200 {
        steps(&mut harness, 2);
        if harness.query_by_label_contains("Ended").is_some() {
            break;
        }
    }
    assert!(harness.query_by_label_contains("Ended").is_some(), "the end of the run, in `Run`");
    assert!(header(&harness, "Console").is_some());
    for label in ["0 ms", "a", "5 ms", "b"] {
        assert!(harness.query_by_label(label).is_some(), "{label}");
    }
    shot(&mut harness, "console-beside-run");
    run_in_palette(&mut harness, "view.move_panel {\"panel\": \"console\", \"area\": \"bottom\"}");
    steps(&mut harness, 3);
    let bottom = zones(&harness).bottom;
    let console = Some(&labcraft_ide::Pane::Console);
    assert_eq!((bottom.views.last(), bottom.active.as_ref()), (console, console));
    assert!(has_tab(&harness, "Console (2)"));
}

/// ide.md 4, issue 609: the panel `Run` scrolls. In a window 600 high, a run with twelve outputs, a line each, passes the bottom of
/// the panel; the wheel brings the last line of the panel, `Open a trace…`, above the status bar, and the first one back; so
/// too in a panel 60 lower, which leaves about 40 under its tabs.
#[test]
fn the_panel_run_scrolls_to_its_last_line() {
    let mut harness = bench_harness(false, "light");
    harness.set_size(egui::vec2(1280.0, 600.0));
    steps(&mut harness, 3);
    click_role(&mut harness, "Run", egui::accesskit::Role::Tab);
    steps(&mut harness, 3);
    let outputs: Vec<Value> = (1..=12).map(|index| json!({ "name": format!("o{index}"), "value": index })).collect();
    let report = json!({ "status": "ok", "run": "r1", "function": "answer", "clock": { "real_ms": 9.0 }, "outputs": outputs });
    *harness.state().host.scripted.borrow_mut() = [report].into_iter().collect();
    harness.key_press(Key::F5);
    steps(&mut harness, 6);
    let first = harness.get_by_label("Run on").rect();
    let last = |harness: &Harness<'_, State>| harness.get_by_label("Open a trace…").rect();
    let status = harness.get_by_label("answer.lcf · saved").rect().top();
    assert!(first.bottom() < status && last(&harness).top() > status, "{first:?}, {:?}, {status}", last(&harness));
    constants::wheel_at(&mut harness, first.center(), -1000.0, Modifiers::NONE);
    shot(&mut harness, "run-scrolled");
    assert!(last(&harness).bottom() < status, "{:?}, {status}", last(&harness));
    constants::wheel_at(&mut harness, first.center(), 1000.0, Modifiers::NONE);
    assert_eq!(harness.get_by_label("Run on").rect(), first);
    let divider = egui::pos2(first.center().x, tab_centre(&harness, "Problems").y - 16.0);
    drag(&mut harness, divider, divider + egui::vec2(0.0, 60.0), None);
    let low = harness.get_by_label("Run on").rect();
    assert!((low.top() - first.top() - 60.0).abs() < 4.0, "the panel is lower: {low:?}, {first:?}");
    constants::wheel_at(&mut harness, low.center(), -1000.0, Modifiers::NONE);
    shot(&mut harness, "run-scrolled-low");
    assert!(last(&harness).bottom() < status, "{:?}, {status}", last(&harness));
}

/// A double click anywhere on the pill of a constant opens its field in the window (#351, the owner's reflex,
/// 2026-11-29): on its text (24 points left of the terminal of `a.b`), on the end of its capsule past the text (12
/// points), and on the terminal. At 100 %, the pill of `1.5` ends 8 units left of its terminal (notation 3.2) and its
/// text 15 units left of it, so 12 points is on the capsule and not on the text.
#[test]
fn a_double_click_anywhere_on_a_pill_opens_its_field_in_the_window() {
    let main = "labcraft 1

use core

fn main(x: f64) -> (y: f64) {
    b = core.mul(x, 2.0)
    a = core.add(b, 1.5)
    y = a
}
";
    let button =
        |at, pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    for left in [0.0f32, 12.0, 24.0] {
        let mut harness = harness(fake_with(&[("/p/main.lcf", main)]));
        steps(&mut harness, 4);
        let (on, _) = canvas_element(&harness, "input b of a, f64, constant 1.5");
        let at = on - egui::vec2(left, 0.0);
        let before = harness.query_all_by_value("1.5").count();
        harness.input_mut().events.extend([egui::Event::PointerMoved(at), button(at, true), button(at, false), button(at, true), button(at, false)]);
        steps(&mut harness, 6);
        assert!(harness.query_all_by_value("1.5").count() > before, "{left} points left of the terminal: no field");
    }
}

/// Three error chains, the third place a hole (notation 2.6, #419). Each expected text is written by hand from
/// commands.md 9 (`input.add_value`, `input.remove_value`) and spec 5.1.
const MERGE: &str = "labcraft 1\n\nuse errors\n\nfn main(e1: error, e2: error, e3: error) -> (err: error) {\n    err = errors.merge(e1, e2, ?)\n}\n";

/// From units of the canvas to the screen, read off the element of the node `err` and its box in the drawing.
fn merge_to_screen(harness: &Harness<'_, State>) -> impl Fn(egui::Pos2) -> egui::Pos2 + use<> {
    use egui_kittest::kittest::NodeT as _;
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let placed = drawing.placed.iter().find(|placed| placed.name == "err").unwrap();
    let rect = harness
        .query_all_by_label("err, errors.merge")
        .find(|node| node.accesskit_node().role() == egui::accesskit::Role::ListBoxOption)
        .unwrap()
        .rect();
    let scale = rect.width() / (placed.width as f32 / 100.0);
    let origin = rect.min - egui::vec2(placed.x as f32, placed.y as f32) / 100.0 * scale;
    move |at: egui::Pos2| origin + at.to_vec2() * scale
}

/// The middle of the bottom edge of `err`, in units, and where a port named `name` is.
fn merge_points(harness: &Harness<'_, State>, port: &str) -> (egui::Pos2, egui::Pos2) {
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let placed = drawing.placed.iter().find(|placed| placed.name == "err").unwrap();
    let edge = egui::pos2((placed.x + placed.width / 2) as f32, (placed.y + placed.height) as f32) / 100.0;
    let found = drawing.ports.iter().find(|found| found.name == port).map_or(edge, |found| egui::pos2(found.x as f32, found.y as f32) / 100.0);
    (edge, found)
}

#[test]
fn the_bottom_edge_of_a_variadic_call_adds_and_removes_values_in_one_step() {
    let mut harness = harness(fake_with(&[("/p/main.lcf", MERGE)]));
    steps(&mut harness, 4);
    let screen = merge_to_screen(&harness);
    let (edge, _) = merge_points(&harness, "");
    // Down two places: two holes, one step.
    drag_from(&mut harness, screen(edge), screen(edge + egui::vec2(0.0, 16.0)));
    assert_eq!(text_of(&harness, "/p/main.lcf"), MERGE.replace("merge(e1, e2, ?)", "merge(e1, e2, ?, ?, ?)"));
    undo(&mut harness);
    assert_eq!(text_of(&harness, "/p/main.lcf"), MERGE, "one step");
    // Up two places: the hole, then `e2` and its wire.
    steps(&mut harness, 4);
    let screen = merge_to_screen(&harness);
    let (edge, _) = merge_points(&harness, "");
    drag_from(&mut harness, screen(edge), screen(edge - egui::vec2(0.0, 16.0)));
    assert_eq!(text_of(&harness, "/p/main.lcf"), MERGE.replace("merge(e1, e2, ?)", "merge(e1)"));
    undo(&mut harness);
    assert_eq!(text_of(&harness, "/p/main.lcf"), MERGE, "one step");
}

#[test]
fn escape_during_a_drag_of_the_bottom_edge_writes_nothing() {
    let mut harness = harness(fake_with(&[("/p/main.lcf", MERGE)]));
    steps(&mut harness, 4);
    let screen = merge_to_screen(&harness);
    let (edge, _) = merge_points(&harness, "");
    let (from, to) = (screen(edge), screen(edge + egui::vec2(0.0, 24.0)));
    let button =
        |at, pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    for events in [
        vec![egui::Event::PointerMoved(from), button(from, true)],
        vec![egui::Event::PointerMoved(from + (to - from) / 2.0)],
        vec![
            egui::Event::PointerMoved(to),
            egui::Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE },
        ],
        vec![egui::Event::PointerMoved(to), button(to, false)],
    ] {
        harness.input_mut().events.extend(events);
        steps(&mut harness, 1);
    }
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, "/p/main.lcf"), MERGE);
}

#[test]
fn a_wire_dropped_on_a_hole_fills_it() {
    let mut harness = harness(fake_with(&[("/p/main.lcf", MERGE)]));
    steps(&mut harness, 4);
    let screen = merge_to_screen(&harness);
    let (_, hole) = merge_points(&harness, "err.errs.2");
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let e3 = drawing.ports.iter().find(|port| port.frame && !port.input && port.name == "e3").unwrap();
    // From the hole back to the value, as from any input (notation 2.6): a terminal of the frame dragged moves instead.
    drag_from(&mut harness, screen(hole), screen(egui::pos2(e3.x as f32, e3.y as f32) / 100.0));
    assert_eq!(text_of(&harness, "/p/main.lcf"), MERGE.replace("merge(e1, e2, ?)", "merge(e1, e2, e3)"));
}

#[test]
fn remove_value_of_the_menu_of_a_terminal_removes_a_value_in_the_middle() {
    let mut harness = harness(fake_with(&[("/p/main.lcf", MERGE)]));
    steps(&mut harness, 4);
    let screen = merge_to_screen(&harness);
    let (_, second) = merge_points(&harness, "err.errs.1");
    // On the terminal, just inside the block, so that the menu is that of its node.
    let at = screen(second + egui::vec2(3.0, 0.0));
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed, modifiers: egui::Modifiers::NONE };
    harness.input_mut().events.extend([egui::Event::PointerMoved(at), button(true)]);
    steps(&mut harness, 1);
    harness.input_mut().events.push(button(false));
    steps(&mut harness, 3);
    // The entry shows its key (notation 2.6).
    click_role(&mut harness, "Remove value Delete", egui::accesskit::Role::Button);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, "/p/main.lcf"), MERGE.replace("merge(e1, e2, ?)", "merge(e1, ?)"));
    undo(&mut harness);
    assert_eq!(text_of(&harness, "/p/main.lcf"), MERGE, "one step");
}

/// Six rows of fourteen calls each: wider and taller than the canvas at 200 %.
fn wide_and_tall() -> String {
    let mut text = String::from("labcraft 1\n\nuse core\n\nfn main(x: f64) -> (");
    text.push_str(&(0..6).map(|row| format!("y{row}: f64")).collect::<Vec<_>>().join(", "));
    text.push_str(") {\n");
    for row in 0..6 {
        let mut last = "x".to_owned();
        for step in 0..14 {
            let name = format!("r{row}s{step}");
            text.push_str(&format!("    {name} = core.neg({last})\n"));
            last = name;
        }
        text.push_str(&format!("    y{row} = core.neg({last})\n"));
    }
    text.push_str("}\n");
    text
}

/// The scroll bars of the canvas (notation 2.6, #383), in the window, in both themes: at 200 % both show while the
/// pointer is over the canvas, and a click on the horizontal track after its thumb pans to the right. The view only:
/// nothing goes to the session.
#[test]
fn the_canvas_shows_its_scroll_bars_and_a_click_on_a_track_pans() {
    for theme in ["light", "dark"] {
        let main = wide_and_tall();
        let mut harness = harness_with(fake_with(&[("/p/main.lcf", &main)]), prefs_with("appearance.theme", json!(theme)));
        steps(&mut harness, 4);
        let viewport = |harness: &Harness<'_, State>| harness.state().ide.viewport("main").unwrap();
        let label = format!("{:.0} %", viewport(&harness).0 * 100.0);
        harness.get_by_label(&label).click();
        steps(&mut harness, 3);
        menu_entry(&harness, "200 %").click();
        steps(&mut harness, 4);
        let canvas = harness.get_by_label("Diagram of main").rect();
        harness.input_mut().events.push(egui::Event::PointerMoved(canvas.center()));
        steps(&mut harness, 3);
        let steps_before = harness.state().host.session.borrow().steps_done().count();
        let before = viewport(&harness);
        // The horizontal track runs along the bottom edge, 2 points in, 8 high; its right end is past the thumb.
        click_at(&mut harness, egui::pos2(canvas.max.x - 20.0, canvas.max.y - 6.0), Modifiers::NONE);
        let after = viewport(&harness);
        assert_eq!(after.0, 2.0);
        assert!(after.1.x > before.1.x && after.1.y == before.1.y, "{before:?} then {after:?}");
        assert_eq!(harness.state().host.session.borrow().steps_done().count(), steps_before);
        harness.input_mut().events.push(egui::Event::PointerMoved(canvas.center()));
        steps(&mut harness, 3);
        shot(&mut harness, &format!("scroll-bars-{theme}"));
    }
}

/// A function with a front panel (spec 10, 11.5), which the view `Panel` shows (ide.md 3).
const GAUGE: &str = "labcraft 1

fn gauge(limit: f64) -> (y: f64) {
    y = limit
}

panel {
    control limit: numeric(label: \"Limit\")
    indicator y: numeric
}

layout {
    element y at (200, 0)
}
";

#[test]
fn the_view_panel_shows_the_elements_and_says_when_there_is_none() {
    let mut harness = harness(fake_with(&[("/p/gauge.lcf", GAUGE)]));
    let host = &harness.state().host;
    host.send("view.show_function", json!({ "function": "gauge" })).take().unwrap().unwrap();
    host.send("view.set_view", json!({ "function": "gauge", "view": "panel", "split": "diagram" })).take().unwrap().unwrap();
    steps(&mut harness, 6);
    // Each element by the role of its kind and its label, its `label:` or its name (the query by label alone skips a node
    // of the role `Label`).
    let element = |role: egui::accesskit::Role, label: &'static str| {
        harness.query_all(By::new().role(role).predicate(move |node| node.label().is_some_and(|name| names_element(&name, label)))).count()
    };
    assert_eq!(element(egui::accesskit::Role::SpinButton, "Limit"), 1);
    assert_eq!(element(egui::accesskit::Role::Label, "y"), 1);
    shot(&mut harness, "panel");
    // A function without a panel: its ground says so (decision 64 of the owner).
    let host = &harness.state().host;
    host.send("view.show_function", json!({ "function": "main" })).take().unwrap().unwrap();
    host.send("view.set_view", json!({ "function": "main", "view": "panel" })).take().unwrap().unwrap();
    steps(&mut harness, 6);
    assert!(harness.query_by_label_contains("No element on the panel.").is_some());
}

/// Sets its `count` with no wait until its `stop` is pressed: it reads its panel live.
const LIVE: &str = "labcraft 1

use core
use ui

fn live() -> (n: f64) {
    n = loop carry i = 0.0 {
        m = core.add(i, 1.0)
                            shown = ui.set(count, m)
        halt = ui.get(stop, after: shown)
        next i = m
        until halt
    }
}

                    panel {
    control stop: button
    indicator count: numeric(format: \".1\")
}
";

/// The value that the AccessKit tree gives the element of this label.
fn spoken(harness: &Harness<'_, State>, label: &'static str) -> Option<String> {
    harness.query_all(By::new().predicate(move |node| node.label().is_some_and(|name| names_element(&name, label)))).find_map(|node| node.value())
}

/// Whether `name`, of the AccessKit tree, is that of the element of the panel with this label: followed by what it is to the
/// function where the panel is edited (ide.md 3), alone during a run.
fn names_element(name: &str, label: &str) -> bool {
    name.strip_prefix(label).is_some_and(|rest| rest.is_empty() || rest.starts_with(". Shows the ") || rest.starts_with(". Live: "))
}

/// Scenario 9, point 1, and ide.md 3: with `Record values` off, `Run` on the clock by default runs a function that reads its
/// panel live in real time;
/// its panel shows the values of the run, written with its `format:`, a click on its `button` is `run.set_element`, which
/// ends the run, and the values stay shown after it, until a change of the file. Out of a run, the starting value.
#[test]
#[expect(clippy::disallowed_methods, reason = "a native test, never built for WASM, where the clock traps")]
fn the_panel_shows_the_run_and_its_button_stops_it() {
    let mut harness = harness(fake_on(&[("/p/live.lcf", LIVE)], Arc::new(Real(std::time::Instant::now()))));
    let host = &harness.state().host;
    host.send("view.show_function", json!({ "function": "live" })).take().unwrap().unwrap();
    host.send("view.set_view", json!({ "function": "live", "view": "panel" })).take().unwrap().unwrap();
    steps(&mut harness, 6);
    // Out of a run: the default of `f64`, written with `.1`.
    assert_eq!(spoken(&harness, "count").as_deref(), Some("0.0"));
    harness.state().host.sent.borrow_mut().clear();
    harness.key_press(Key::F5);
    steps(&mut harness, 2);
    let sent = harness.state().host.sent.borrow().clone();
    let start = sent.iter().find(|(id, _)| id == "run.start").map(|(_, params)| params.clone()).expect("run.start");
    assert_eq!((&start["mode"], &start["trace"]), (&json!("real_time"), &json!("none")), "{start}");
    // The values come from the run, without its trace.
    let mut counted = None;
    for _ in 0..300 {
        std::thread::sleep(std::time::Duration::from_millis(10));
        steps(&mut harness, 1);
        counted = spoken(&harness, "count").filter(|count| count != "0.0");
        if counted.is_some() {
            break;
        }
    }
    let counted = counted.expect("the value of the run is shown");
    assert!(counted.ends_with(".0") && counted.parse::<f64>().is_ok_and(|count| count >= 1.0), "{counted}");
    harness.get_by_label("stop").click();
    steps(&mut harness, 2);
    let pressed = harness
        .state()
        .host
        .sent
        .borrow()
        .iter()
        .any(|(id, params)| id == "run.set_element" && params["element"] == "stop" && params["value"] == true);
    assert!(pressed, "a click on the button is `run.set_element`");
    // The run ends on the press, and its last value stays.
    let mut ended = false;
    for _ in 0..300 {
        std::thread::sleep(std::time::Duration::from_millis(10));
        steps(&mut harness, 1);
        let status = harness.state().host.session.borrow_mut().execute("run.status", &json!({})).ok();
        if status.is_some_and(|status| status["status"] != "running") {
            ended = true;
            break;
        }
    }
    assert!(ended, "the press ends the run");
    // The window asks `run.status` every 0.25 s of its clock, a frame being 1/60 s: it sees the end within 30 frames.
    steps(&mut harness, 30);
    let last = spoken(&harness, "count").expect("a value");
    assert_ne!(last, "0.0", "the values of the run stay after it");
    shot(&mut harness, "panel-run");
    // A change of the file gives the starting values back.
    let changed = LIVE.replace("format: \".1\"", "format: \".2\"");
    harness.state().host.session.borrow_mut().execute("file.write", &json!({ "path": "live.lcf", "text": changed })).unwrap();
    harness.state().host.session.borrow_mut().files_changed();
    steps(&mut harness, 6);
    assert_eq!(spoken(&harness, "count").as_deref(), Some("0.00"));
}

/// Sets its indicator once and ends: a deterministic run, which ends at the answer of `run.start`.
const ONCE: &str =
    "labcraft 1\n\nuse ui\n\nfn once() -> (y: f64) {\n    y = ui.set(shown, 42.5)\n}\n\npanel {\n    indicator shown: numeric(format: \".2\")\n}\n";

/// A run that ends at its first answer still shows its values after it (ide.md 3): `42.50`, its value written with `.2`.
#[test]
fn the_panel_of_a_run_that_ends_at_once_shows_its_values() {
    let mut harness = harness_with(fake_with(&[("/p/once.lcf", ONCE)]), simulated(Prefs::default()));
    let host = &harness.state().host;
    host.send("view.show_function", json!({ "function": "once" })).take().unwrap().unwrap();
    host.send("view.set_view", json!({ "function": "once", "view": "panel" })).take().unwrap().unwrap();
    steps(&mut harness, 6);
    assert_eq!(spoken(&harness, "shown").as_deref(), Some("0.00"));
    let shown = run_until_shown(&mut harness, "shown", "42.50");
    let sent = harness.state().host.sent.borrow().clone();
    let start = sent.iter().find(|(id, _)| id == "run.start").map(|(_, params)| params.clone()).expect("run.start");
    assert!(start.get("mode").is_none(), "on the simulated clock: {start}");
    assert_eq!(shown.as_deref(), Some("42.50"), "the panel shows the value of the run");
}

/// As `ONCE`, with a `chart` beside its indicator.
const TRACED: &str = "labcraft 1

use ui

fn once() -> (y: f64) {
    y = ui.set(shown, 42.5)
    drawn = ui.set(trail, y)
}

panel {
    indicator shown: numeric(format: \".2\")
    indicator trail: chart
}
";

/// Writes a file of the folder as another editor does, and draws the frames after the check that follows.
fn written_elsewhere(harness: &mut Harness<'_, State>, path: &str, text: &str) {
    let checks = harness.state().host.session.borrow().view().checks;
    harness.state().host.session.borrow_mut().execute("file.write", &json!({ "path": path, "text": text })).unwrap();
    harness.state().host.session.borrow_mut().files_changed();
    assert!(harness.state().host.session.borrow().view().checks > checks, "checked again");
    steps(harness, 6);
}

/// ide.md 3: the values of a run stay on the view `Panel`, the history of a `chart` too, when another file of the project
/// changes, is added or is deleted; a change of the file of the function, here a comment, gives the starting values back.
#[test]
fn the_values_of_a_run_stay_until_its_own_file_changes() {
    let other = "labcraft 1\n\nfn other() -> (y: f64) {\n    y = 1.0\n}\n";
    let mut harness = harness_with(fake_with(&[("/p/once.lcf", TRACED), ("/p/other.lcf", other)]), simulated(Prefs::default()));
    let host = &harness.state().host;
    host.send("view.show_function", json!({ "function": "once" })).take().unwrap().unwrap();
    host.send("view.set_view", json!({ "function": "once", "view": "panel" })).take().unwrap().unwrap();
    steps(&mut harness, 6);
    assert_eq!(run_until_shown(&mut harness, "shown", "42.50").as_deref(), Some("42.50"));
    // The window sees the end of the run.
    steps(&mut harness, 30);
    let trail = |harness: &Harness<'_, State>| harness.state().ide.panel_values("once").and_then(|values| values.value("trail").cloned());
    // A `chart` starts from its starting value.
    assert_eq!(trail(&harness), Some(json!([0.0, 42.5])));
    let kept = |harness: &Harness<'_, State>, what: &str| {
        assert_eq!(spoken(harness, "shown").as_deref(), Some("42.50"), "{what}");
        assert_eq!(trail(harness), Some(json!([0.0, 42.5])), "{what}");
    };
    written_elsewhere(&mut harness, "other.lcf", &other.replacen("fn ", "// A comment.\nfn ", 1));
    kept(&harness, "another file changed");
    written_elsewhere(&mut harness, "third.lcf", "labcraft 1\n\nfn third() -> (y: f64) {\n    y = 3.0\n}\n");
    kept(&harness, "a file added");
    harness.state().host.session.borrow_mut().execute("file.delete", &json!({ "path": "other.lcf" })).unwrap();
    harness.state().host.session.borrow_mut().files_changed();
    steps(&mut harness, 6);
    kept(&harness, "another file deleted");
    written_elsewhere(&mut harness, "once.lcf", &TRACED.replacen("fn ", "// A comment.\nfn ", 1));
    assert_eq!(spoken(&harness, "shown").as_deref(), Some("0.00"), "its own file changed");
    assert_eq!(trail(&harness), None);
}

/// F5, then the frames until the element `label` says `want`, which it gives, or about 3 s.
fn run_until_shown(harness: &mut Harness<'_, State>, label: &'static str, want: &str) -> Option<String> {
    harness.key_press(Key::F5);
    // The answer of `run.start` is the end of the run or, when the run has not ended yet, `running`, and then the window
    // asks `run.status` every 0.25 s of its clock (#556): either way the panel reads its values. Step until it shows them,
    // with a bound of about 3 s, as the test above, in place of a fixed number of frames.
    for _ in 0..300 {
        std::thread::sleep(std::time::Duration::from_millis(10));
        steps(harness, 1);
        if let Some(shown) = spoken(harness, label).filter(|value| value == want) {
            return Some(shown);
        }
    }
    spoken(harness, label)
}

/// The program of #557: its indicators are its outputs, which no `ui.set` writes.
const OUTPUTS: &str = "labcraft 1

use core

fn panelled(x: f64 = 100, gain: f64 = 5) -> (y: f64, on: bool) {
    y = core.mul(x, gain)
    on = core.gt(y, gain)
}

panel {
    control x: numeric
    control gain: numeric
    indicator y: numeric(format: \".1\")
    indicator on: led
}
";

/// Spec 10: an indicator that has the name of an output shows it once the run produced it, `500.0`, 100 × 5 written with
/// `.1` (#557).
#[test]
fn the_panel_shows_the_outputs_of_a_run() {
    let mut harness = harness_with(fake_with(&[("/p/panelled.lcf", OUTPUTS)]), simulated(Prefs::default()));
    let host = &harness.state().host;
    host.send("view.show_function", json!({ "function": "panelled" })).take().unwrap().unwrap();
    host.send("view.set_view", json!({ "function": "panelled", "view": "panel" })).take().unwrap().unwrap();
    steps(&mut harness, 6);
    assert_eq!(spoken(&harness, "y").as_deref(), Some("0.0"));
    shot(&mut harness, "outputs-before");
    assert_eq!(run_until_shown(&mut harness, "y", "500.0").as_deref(), Some("500.0"), "the panel shows the output of the run");
    shot(&mut harness, "outputs-after");
}

/// Two free elements, placed automatically one under the other (spec 11.5): `x` at (0, 0), `y` 8 under it at (0, 56).
const PANELLED: &str =
    "labcraft 1\n\nfn panelled(x: f64) -> (y: f64) {\n    y = x\n}\n\npanel {\n    control x: numeric\n    indicator y: numeric\n}\n";

/// The view `Panel` of `panelled`, beside its diagram.
fn panel_shown() -> Harness<'static, State> {
    panel_of("panelled", PANELLED)
}

/// The view `Panel` of the function `name`, the only file of the project, beside its diagram.
fn panel_of(name: &str, text: &str) -> Harness<'static, State> {
    let mut harness = harness(fake_with(&[(&format!("/p/{name}.lcf"), text)]));
    let host = &harness.state().host;
    host.send("view.show_function", json!({ "function": name })).take().unwrap().unwrap();
    host.send("view.set_view", json!({ "function": name, "view": "panel", "split": "diagram" })).take().unwrap().unwrap();
    steps(&mut harness, 6);
    harness
}

/// The view `Panel`, the field of the name of `x` open.
fn naming_x() -> Harness<'static, State> {
    let mut harness = panel_shown();
    let x = element_rect(&harness, "x");
    click(&mut harness, x.center());
    harness.key_press(Key::F2);
    steps(&mut harness, 3);
    harness
}

/// A text input holds `text`.
fn field_holds(harness: &Harness<'_, State>, text: &str) -> bool {
    harness.query_all(By::new().role(egui::accesskit::Role::TextInput)).any(|node| node.value().as_deref() == Some(text))
}

/// Where the element of this label is on the screen.
fn element_rect(harness: &Harness<'_, State>, label: &'static str) -> egui::Rect {
    harness.query_all(By::new().predicate(move |node| node.label().is_some_and(|name| names_element(&name, label)))).last().expect(label).rect()
}

/// A press at `from`, a drag to `to` in a few moves, and the release there; with `shown`, a picture before the release.
fn drag(harness: &mut Harness<'_, State>, from: egui::Pos2, to: egui::Pos2, shown: Option<&str>) {
    harness.hover_at(from);
    harness.event(egui::Event::PointerButton { pos: from, button: egui::PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    steps(harness, 2);
    for step in 1..=4 {
        harness.hover_at(from + (to - from) * (step as f32 / 4.0));
        steps(harness, 1);
    }
    if let Some(name) = shown {
        shot(harness, name);
    }
    harness.event(egui::Event::PointerButton { pos: to, button: egui::PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    steps(harness, 3);
}

fn click(harness: &mut Harness<'_, State>, at: egui::Pos2) {
    harness.hover_at(at);
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
    }
    steps(harness, 3);
}

/// ide.md 3 and spec 11.5 (decision 73 of the owner, 2026-12-05): a drag moves the element on the grid of 8, and fixes
/// the free elements where they are in the same step, so that `x` stays at (0, 0); one Ctrl+Z gives the file back byte
/// for byte. Worked out by hand: `y` at (0, 56) dragged by (161, -53) lands at (160, 0), the nearest point of the grid.
#[test]
fn a_drag_moves_an_element_and_fixes_the_free_ones_in_one_step() {
    let mut harness = panel_shown();
    let y = element_rect(&harness, "y");
    drag(&mut harness, y.center(), y.center() + egui::vec2(161.0, -53.0), Some("panel-move"));
    let text = text_of(&harness, "/p/panelled.lcf");
    assert!(text.contains("    element x at (0, 0)\n"), "{text}");
    assert!(text.contains("    element y at (160, 0)\n"), "{text}");
    let sent = harness.state().host.sent.borrow().clone();
    let batch = sent.iter().rev().find(|(id, _)| id == "commands.batch").map(|(_, params)| params.clone()).expect("one batch");
    assert_eq!(batch["commands"][0]["params"]["elements"], json!(["x", "y"]), "{batch}");
    assert_eq!(batch["commands"][1]["params"]["by"], json!([160, -56]), "{batch}");
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    steps(&mut harness, 3);
    assert_eq!(text_of(&harness, "/p/panelled.lcf"), PANELLED);
}

/// ide.md 3: a click selects an element, which the session holds (`view.select` with `elements`) and the `Inspector`
/// shows; Delete removes it, one step, and the free element left is fixed where it was.
#[test]
fn a_click_selects_an_element_and_delete_removes_it() {
    let mut harness = panel_shown();
    let x = element_rect(&harness, "x");
    click(&mut harness, x.center());
    let view = harness.state().host.snapshot().view;
    assert_eq!(view.window_of("panelled").map(|window| window.selection.elements.clone()), Some(vec!["x".to_owned()]));
    assert!(harness.query_by_label("control of the panel").is_some(), "the inspector shows the element selected");
    shot(&mut harness, "panel-selected");
    harness.key_press(Key::Delete);
    steps(&mut harness, 3);
    let text = text_of(&harness, "/p/panelled.lcf");
    assert!(!text.contains("control x"), "{text}");
    assert!(text.contains("    element y at (0, 56)\n"), "{text}");
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    steps(&mut harness, 3);
    assert_eq!(text_of(&harness, "/p/panelled.lcf"), PANELLED);
}

/// ide.md 3: the field Kind of the inspector lists the kinds that show the type of the element in its direction. Worked
/// out by hand from the table of spec 10: of the indicators, a `numeric` and a `chart` show an `f64`, which `y` is; the
/// two are side by side, and a `panel.set_kind` to `chart` writes it.
#[test]
fn the_kind_of_an_element_is_chosen_among_those_that_show_its_type() {
    let mut harness = panel_shown();
    let y = element_rect(&harness, "y");
    click(&mut harness, y.center());
    shot(&mut harness, "panel-kinds");
    let kinds = |harness: &Harness<'static, State>, kind: &str| {
        harness.query_all(By::new().role(egui::accesskit::Role::Button).predicate(|node| node.label().as_deref() == Some(kind))).count()
    };
    for kind in ["numeric", "chart"] {
        assert_eq!(kinds(&harness, kind), 1, "the field Kind offers `{kind}`");
    }
    for kind in ["text_box", "dropdown", "led", "graph", "error"] {
        assert_eq!(kinds(&harness, kind), 0, "an `f64` does not show in a `{kind}`");
    }
    let chart = harness
        .query_all(By::new().role(egui::accesskit::Role::Button).predicate(|node| node.label().as_deref() == Some("chart")))
        .next()
        .expect("the kind `chart`")
        .rect();
    click(&mut harness, chart.center());
    steps(&mut harness, 3);
    let text = text_of(&harness, "/p/panelled.lcf");
    assert!(text.contains("    indicator y: chart\n"), "{text}");
}

/// ide.md 3 (decisions of the owner, 2026-12-05): the field Kind keeps the kind of the element even when it does not show
/// its type, and lists only the kinds of its direction. Worked out by hand from the table of spec 10: `y`, a `string`
/// shown in a `numeric` (`LC5011`), offers its `numeric` and the `text_box`; `on`, a `bool` output, offers a `switch`
/// and a `led`, never a `button`, which is no indicator.
#[test]
fn the_kind_field_keeps_a_wrong_kind_and_follows_the_direction() {
    let text = "labcraft 1\n\nfn wrong(y: string) -> (on: bool) {\n}\n\npanel {\n    indicator on: switch\n    control y: numeric\n}\n";
    let mut harness = panel_of("wrong", text);
    let offered = |harness: &Harness<'static, State>| -> Vec<String> {
        let kinds = ["numeric", "text_box", "button", "switch", "dropdown", "led", "chart", "graph", "error"];
        let button = |kind: &'static str| By::new().role(egui::accesskit::Role::Button).predicate(move |node| node.label().as_deref() == Some(kind));
        kinds.into_iter().filter(|kind| harness.query_all(button(kind)).next().is_some()).map(str::to_owned).collect()
    };
    let y = element_rect(&harness, "y");
    click(&mut harness, y.center());
    shot(&mut harness, "panel-kind-wrong");
    assert_eq!(offered(&harness), ["numeric", "text_box"]);
    let on = element_rect(&harness, "on");
    click(&mut harness, on.center());
    assert_eq!(offered(&harness), ["switch", "led"]);
}

/// ide.md 3: F2 opens the field of the name of the element selected; a name refused (`y` is taken) keeps the field open
/// with the text typed, and changes nothing.
#[test]
fn a_name_refused_keeps_its_field_open() {
    let mut harness = naming_x();
    harness.event(egui::Event::Text("y".to_owned()));
    steps(&mut harness, 1);
    harness.key_press(Key::Enter);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, "/p/panelled.lcf"), PANELLED);
    assert!(field_holds(&harness, "y"), "the field is open again with the text typed");
}

/// ide.md 3 and 4 (decisions 74 and 75 of the owner): with the view `Panel` used last, the `Palette` lists the kinds;
/// one dragged onto the panel is `panel.add` at the place of its ghost, the field of its name opens, and the name typed
/// renames it, one step each; the free `x` and `y` are fixed where they are in the step of the drop. Worked out by hand:
/// the default name is the kind, numbered only when an element, an input or an output has it (commands.md 9.9):
/// `numeric`; dropped with the pointer 256 right of and 40 under the centre of `x` at (0, 0), its ghost of 144 by 48 has
/// its centre there, so its corner at (256, 40), on the grid.
#[test]
fn a_kind_dragged_from_the_palette_adds_an_element_named_in_place() {
    let mut harness = panel_shown();
    // The drop is 256 right of `x`, on the panel, which has half of the centre.
    harness.set_size(egui::vec2(1400.0, 800.0));
    steps(&mut harness, 4);
    let x = element_rect(&harness, "x");
    // The ground of the panel, right of the elements.
    click(&mut harness, x.center() + egui::vec2(260.0, 0.0));
    // `Palette` is behind `Project`.
    let tab = harness.query_all_by_label("Palette").next().expect("the tab of the palette").rect();
    click(&mut harness, tab.center());
    assert!(harness.query_by_label("Elements of the panel").is_some(), "the palette lists the kinds");
    let numeric = harness
        .query_all(By::new().role(egui::accesskit::Role::Button).predicate(|node| node.label().as_deref() == Some("numeric")))
        .next()
        .expect("the kind `numeric` in the palette")
        .rect();
    shot(&mut harness, "panel-palette");
    drag(&mut harness, numeric.center(), x.center() + egui::vec2(256.0, 40.0), Some("panel-ghost"));
    steps(&mut harness, 2);
    shot(&mut harness, "panel-name");
    let text = text_of(&harness, "/p/panelled.lcf");
    assert!(text.contains("    control numeric: numeric\n"), "{text}");
    for entry in [
        "    element x at (0, 0)
",
        "    element y at (0, 56)
",
        "    element numeric at (256, 40)
",
    ] {
        assert!(text.contains(entry), "{entry}{text}");
    }
    steps(&mut harness, 3);
    harness.event(egui::Event::Text("volts".to_owned()));
    steps(&mut harness, 1);
    harness.key_press(Key::Enter);
    steps(&mut harness, 3);
    let text = text_of(&harness, "/p/panelled.lcf");
    assert!(text.contains("    control volts: numeric\n"), "{text}");
    for _ in 0..2 {
        harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        steps(&mut harness, 3);
    }
    assert_eq!(text_of(&harness, "/p/panelled.lcf"), PANELLED);
}

/// Reads the element `stop` of its panel.
const GATE: &str = "labcraft 1\n\nuse ui\n\nfn gate() -> (halt: bool) {\n    halt = ui.get(stop)\n}\n\npanel {\n    control stop: button\n}\n";

/// ide.md 3 and notation 2.6 (#575): `go` dragged from the panel onto the `ui.get` of the diagram beside it is named there,
/// one step of the history, and stays where it was on the panel; dropped beside the node, it changes nothing.
#[test]
fn an_element_dragged_from_the_panel_onto_the_diagram_is_named_there() {
    let text = GATE.replace("    control stop: button\n", "    control go: button\n    control stop: button\n");
    let mut harness = panel_of("gate", &text);
    let (get, _) = canvas_element(&harness, "halt, ui.get stop");
    let go = element_rect(&harness, "go");
    drag(&mut harness, go.center(), get + egui::vec2(0.0, 120.0), None);
    assert_eq!(text_of(&harness, "/p/gate.lcf"), text);
    drag(&mut harness, go.center(), get, Some("panel-element-dragged"));
    steps(&mut harness, 3);
    assert_eq!(text_of(&harness, "/p/gate.lcf"), text.replace("ui.get(stop)", "ui.get(go)"));
    assert_eq!((sent(&harness, "input.set_element"), sent(&harness, "panel.move")), (1, 0));
}

/// Each diagnostic of the last check of the session: its code, its file and its message.
fn codes(harness: &Harness<'_, State>) -> Vec<String> {
    let report = harness.state().host.snapshot().view.report.clone();
    report
        .map(|report| {
            report
                .diagnostics()
                .iter()
                .map(|diagnostic| format!("{} {} {}", diagnostic.code().as_str(), diagnostic.file, diagnostic.message))
                .collect()
        })
        .unwrap_or_default()
}

/// Whether the session drew `function` now, as it publishes it.
fn drawn(harness: &Harness<'_, State>, function: &str) -> bool {
    harness.state().host.snapshot().view.window_of(function).is_some_and(|window| window.drawn)
}

/// ide.md 3 (#611, #1381): a function whose `ui.get` names an element that its panel lacks (`LC2010`) draws, and shows its panel,
/// what the file declares, here an empty one, editable; the `Palette` lists the kinds, and the element added and named `stop`
/// removes the error. The same once its panel went. Worked out by hand from spec 10 (`LC2010`) and ide.md 3.
#[test]
fn an_element_that_the_panel_lacks_is_added_to_it_and_leaves_no_error() {
    let bare = GATE.replace("\npanel {\n    control stop: button\n}\n", "");
    let hint = "No element on the panel. Drag one from the Palette.";
    let mut harness = panel_of("gate", &bare);
    assert!(codes(&harness).iter().any(|code| code.starts_with("LC2010")), "{:?}", codes(&harness));
    assert!(drawn(&harness, "gate"));
    assert!(harness.query_by_label_contains("Drawing…").is_none());
    assert!(harness.query_by_label_contains("This function is not drawn now").is_none());
    let ground = harness.query_by_label(hint).expect("the empty panel, editable").rect().center() + egui::vec2(0.0, 60.0);
    shot(&mut harness, "panel-without-its-element");
    // The ground of the panel, then the `Palette`, behind `Project`.
    click(&mut harness, ground);
    let tab = harness.query_all_by_label("Palette").next().expect("the tab of the palette").rect();
    click(&mut harness, tab.center());
    assert!(harness.query_by_label("Elements of the panel").is_some(), "the palette lists the kinds");
    let button = harness
        .query_all(By::new().role(egui::accesskit::Role::Button).predicate(|node| node.label().as_deref() == Some("button")))
        .next()
        .expect("the kind `button` in the palette")
        .rect();
    drag(&mut harness, button.center(), ground, None);
    steps(&mut harness, 5);
    harness.event(egui::Event::Text("stop".to_owned()));
    steps(&mut harness, 1);
    harness.key_press(Key::Enter);
    steps(&mut harness, 3);
    let text = text_of(&harness, "/p/gate.lcf");
    assert!(text.contains("    control stop: button\n"), "{text}");
    // The session checks the folder again when the app sees the file change, as its watcher does.
    harness.state().host.session.borrow_mut().files_changed();
    steps(&mut harness, 6);
    assert!(!codes(&harness).iter().any(|code| code.starts_with("LC2010")), "{:?}", codes(&harness));
    assert!(drawn(&harness, "gate"));
    // Then its panel gone: it still draws, and the view `Panel` shows the panel of the file, editable.
    harness.state().host.session.borrow_mut().execute("file.write", &json!({ "path": "gate.lcf", "text": bare })).unwrap();
    harness.state().host.session.borrow_mut().files_changed();
    steps(&mut harness, 6);
    assert!(drawn(&harness, "gate") && !harness.state().host.session.borrow().view().main.kept);
    assert!(harness.query_by_label(hint).is_some(), "the empty panel, editable");
    assert!(harness.query_by_label_contains("This function is not drawn now").is_none());
}

/// ide.md 3 (decision of the owner, 2026-12-07, #611): a function that does not draw and has no panel to show, its text not
/// read, says so, as the diagram does, and never `Drawing…` once the session answered.
#[test]
fn a_function_with_no_panel_to_show_says_it_is_not_drawn() {
    let harness = panel_of("unread", "labcraft 1\n\nfn unread() -> (y: f64) {\n    y =\n}\n");
    assert!(harness.query_by_label("This function is not drawn now: see Problems").is_some());
    assert!(harness.query_by_label_contains("Drawing…").is_none());
}

/// A control that shows the input `level`, and an indicator that shows the output `y`.
const METER: &str = "labcraft 1

fn meter(level: f64 = 2.5) -> (y: f64) {
    y = level
}

panel {
    control level: numeric
    indicator y: numeric
}
";

/// `y` selected, then the kind `chart` chosen in the field Kind of the `Inspector`.
fn choose_chart(harness: &mut Harness<'static, State>) {
    let y = element_rect(harness, "y");
    click(harness, y.center());
    let chart = harness
        .query_all(By::new().role(egui::accesskit::Role::Button).predicate(|node| node.label().as_deref() == Some("chart")))
        .next()
        .expect("the kind `chart`")
        .rect();
    click(harness, chart.center());
    steps(harness, 3);
}

/// ide.md 3 (#611): the `Inspector` edits the panel of a function that does not draw, whether it never drew or its drawing
/// is kept: a change of kind, which fixes the free elements in the same step (a batch of `panel.*`), is written. Worked out
/// by hand from ide.md 3: `y`, an `f64`, shows in a `chart`; `level`, defined twice (`LC2012`), keeps the function from being drawn.
#[test]
fn the_inspector_edits_the_panel_of_a_function_that_does_not_draw() {
    let broken = METER.replace("y = level", "y = level\n    level = 1.0");
    let mut harness = panel_of("meter", &broken);
    assert!(!drawn(&harness, "meter") && !harness.state().host.session.borrow().view().main.kept, "never drawn");
    choose_chart(&mut harness);
    let text = text_of(&harness, "/p/meter.lcf");
    assert!(
        text.contains(
            "    indicator y: chart
"
        ),
        "{text}"
    );
    let mut harness = panel_of("meter", METER);
    assert!(drawn(&harness, "meter"));
    harness.state().host.session.borrow_mut().execute("file.write", &json!({ "path": "meter.lcf", "text": broken })).unwrap();
    harness.state().host.session.borrow_mut().files_changed();
    steps(&mut harness, 6);
    assert!(harness.state().host.session.borrow().view().main.kept, "the drawing is kept");
    choose_chart(&mut harness);
    let text = text_of(&harness, "/p/meter.lcf");
    assert!(
        text.contains(
            "    indicator y: chart
"
        ),
        "{text}"
    );
}

/// ide.md 3 and spec 10 (#611): on a function that never drew, the field `default` of a control that shows an input is the
/// default of that input, `2.5` as written, and what is typed there is `signature.set_default`, never a `default:` of the
/// element, which spec 10 refuses (`LC5012`).
#[test]
fn the_default_of_an_input_is_edited_on_a_function_that_never_drew() {
    use egui_kittest::kittest::NodeT as _;
    let mut harness = panel_of("meter", &METER.replace("y = level", "y = level\n    level = 1.0"));
    let level = element_rect(&harness, "level");
    click(&mut harness, level.center());
    let field = harness
        .query_all_by_role(egui::accesskit::Role::TextInput)
        .find(|node| node.accesskit_node().value().as_deref() == Some("2.5"))
        .expect("the field `default`, with the default of the input")
        .rect();
    click(&mut harness, field.center());
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    steps(&mut harness, 1);
    harness.event(egui::Event::Text("4.5".to_owned()));
    steps(&mut harness, 1);
    harness.key_press(Key::Enter);
    steps(&mut harness, 3);
    let text = text_of(&harness, "/p/meter.lcf");
    assert!(text.contains("fn meter(level: f64 = 4.5)"), "{text}");
    assert!(!text.contains("default:"), "{text}");
}

/// A soak test: its input `volts` has no default and an element; it counts by `volts` until its `stop` is pressed.
const SOAK: &str = "labcraft 1

use core
use ui

fn soak(volts: f64) -> (n: f64) {
    n = loop carry i = 0.0 {
        m = core.add(i, volts)
        shown = ui.set(count, m)
        halt = ui.get(stop, after: shown)
        next i = m
        until halt
    }
}

panel {
    control volts: numeric
    control gain: numeric(default: 1.0)
    control stop: button
    indicator count: numeric
}
";

/// The status of the last run of the session, once it is no longer running; none after 3 s.
fn ended(harness: &mut Harness<'_, State>) -> Option<String> {
    for _ in 0..300 {
        std::thread::sleep(std::time::Duration::from_millis(10));
        steps(harness, 1);
        let status = harness.state().host.session.borrow_mut().execute("run.status", &json!({})).ok()?;
        if status["status"] != "running" {
            return status["status"].as_str().map(str::to_owned);
        }
    }
    None
}

/// The `run.start` sent last.
fn last_start(harness: &Harness<'_, State>) -> Value {
    let sent = harness.state().host.sent.borrow().clone();
    sent.iter().rev().find(|(id, _)| id == "run.start").map(|(_, params)| params.clone()).expect("run.start")
}

/// #553, ide.md 9: a rename of its function, and its undo, leave the operator window as it is: what the operator set
/// stays, `Run` gives it, and the window does not come to the front. Opened again after a close, it has nothing set.
#[test]
fn the_operator_window_keeps_its_settings_through_a_rename() {
    let fake = fake_with(&[("/p/soak.lcf", SOAK)]);
    let mut harness = harness_with(fake, Prefs::default());
    let execute = |harness: &mut Harness<'_, State>, id: &str, params: Value| {
        harness.state().host.session.borrow_mut().execute(id, &params).unwrap();
        steps(harness, 6);
    };
    let waits = |harness: &Harness<'_, State>| harness.query_by_label_contains("Run: set `volts` first").is_some();
    // Another window of the same layer, put in front of it.
    let other = egui::LayerId::new(egui::Order::Middle, egui::Id::unique("another window"));
    let front = |harness: &Harness<'_, State>| {
        let layers: Vec<_> = harness.ctx.memory(|memory| memory.layer_ids().collect());
        layers.into_iter().rfind(|layer| layer.order == egui::Order::Middle)
    };
    execute(&mut harness, "view.operator_window", json!({ "function": "soak" }));
    assert!(waits(&harness), "nothing set yet");
    harness.get_by_label("volts").focus();
    steps(&mut harness, 2);
    harness.get_by_label("volts").type_text("2");
    steps(&mut harness, 2);
    harness.key_press(Key::Enter);
    steps(&mut harness, 2);
    let set = spoken(&harness, "volts");
    assert!(set.is_some() && !waits(&harness), "`volts` is set: {set:?}");
    harness.ctx.move_to_top(other);
    steps(&mut harness, 2);
    assert_eq!(front(&harness), Some(other));
    for (id, params, name) in [
        ("function.rename", json!({ "file": "soak.lcf", "name": "soak2" }), "soak2"),
        ("history.undo", json!({}), "soak"),
        ("history.redo", json!({}), "soak2"),
    ] {
        execute(&mut harness, id, params);
        assert!(harness.query_by_label_contains(&format!("{name}: operator")).is_some(), "{id}: the window follows");
        assert_eq!(spoken(&harness, "volts"), set, "{id}: `volts` stays set");
        assert!(!waits(&harness), "{id}: `Run` stays enabled");
        assert_eq!(front(&harness), Some(other), "{id}: the window stays where it is");
    }
    // Asked for, it comes to the front, and still holds what was set.
    execute(&mut harness, "view.operator_window", json!({ "function": "soak2" }));
    assert_ne!(front(&harness), Some(other));
    assert_eq!(spoken(&harness, "volts"), set);
    // Closed and opened between two frames: another opening, with nothing set.
    harness.state().host.session.borrow_mut().execute("view.close_operator_window", &json!({})).unwrap();
    execute(&mut harness, "view.operator_window", json!({ "function": "soak2" }));
    assert!(waits(&harness), "opened again, nothing is set");
}

/// The openings of another session count from 0 again: one of the same count is another window,
/// and nothing set in the project before goes to it.
#[test]
fn another_project_forgets_what_the_operator_set() {
    let fake = fake_with(&[("/p/soak.lcf", SOAK)]);
    let mut harness = harness_with(fake, Prefs::default());
    let params = json!({ "function": "soak" });
    harness.state().host.session.borrow_mut().execute("view.operator_window", &params).unwrap();
    steps(&mut harness, 6);
    harness.get_by_label("volts").focus();
    steps(&mut harness, 2);
    harness.get_by_label("volts").type_text("2");
    steps(&mut harness, 2);
    harness.key_press(Key::Enter);
    steps(&mut harness, 2);
    assert!(harness.query_by_label_contains("Run: set `volts` first").is_none());
    harness.state_mut().host.number += 1;
    steps(&mut harness, 6);
    assert!(harness.query_by_label_contains("Run: set `volts` first").is_some());
}

/// The operator window of `soak`, with `volts` set to 2 and `gain` at its default; the values
/// of the two as they are spoken.
fn soak_with_volts_set(fake: Fake) -> (Harness<'static, State>, Option<String>, Option<String>) {
    let mut harness = harness_with(fake, Prefs::default());
    edit(&mut harness, "view.operator_window", json!({ "function": "soak" }));
    type_into(&mut harness, "volts", "2");
    harness.key_press(Key::Enter);
    steps(&mut harness, 2);
    let (set, default) = (spoken(&harness, "volts"), spoken(&harness, "gain"));
    assert!(set.is_some() && default.is_some() && set != default, "{set:?} {default:?}");
    (harness, set, default)
}

/// A command, then the check of what it wrote, then the frames that show it.
fn edit(harness: &mut Harness<'_, State>, id: &str, params: Value) {
    harness.state().host.session.borrow_mut().execute(id, &params).unwrap();
    harness.state().host.session.borrow_mut().files_changed();
    steps(harness, 6);
}

/// #1523, ide.md 9: what the operator set follows its control through a rename, by the panel or
/// by the signature, its undo and its redo; a control that takes the name left free has its own
/// value, and `Run` gives each its own.
#[test]
fn what_the_operator_set_follows_its_control_through_a_rename() {
    for (id, params) in [
        ("panel.rename", json!({ "file": "soak.lcf", "element": "volts", "name": "bias" })),
        ("signature.rename", json!({ "file": "soak.lcf", "terminal": "input volts", "name": "bias" })),
    ] {
        let (mut harness, set, default) = soak_with_volts_set(fake_with(&[("/p/soak.lcf", SOAK)]));
        edit(&mut harness, id, params);
        assert_eq!(spoken(&harness, "bias"), set, "{id}: the value follows");
        let taken = json!({ "file": "soak.lcf", "element": "gain", "name": "volts" });
        edit(&mut harness, "panel.rename", taken);
        assert_eq!(spoken(&harness, "volts"), default, "{id}: `gain` keeps its own value");
        edit(&mut harness, "history.undo", json!({}));
        edit(&mut harness, "history.undo", json!({}));
        assert_eq!(spoken(&harness, "volts"), set, "{id}: undone");
        assert_eq!(spoken(&harness, "gain"), default, "{id}: undone");
        edit(&mut harness, "history.redo", json!({}));
        edit(&mut harness, "history.redo", json!({}));
        assert_eq!(spoken(&harness, "bias"), set, "{id}: redone");
        assert_eq!(spoken(&harness, "volts"), default, "{id}: redone");
        harness.state().host.sent.borrow_mut().clear();
        harness.get_by_label("Run soak").click();
        steps(&mut harness, 3);
        let start = last_start(&harness);
        assert_eq!(start["panel"]["bias"], json!(2), "{id}: {start}");
        assert_ne!(start["panel"]["volts"], json!(2), "{id}: {start}");
    }
}

/// #1523: two controls that swap their names before the window draws again, by commands one
/// after the other or in one batch, swap no value.
#[test]
fn controls_that_swap_their_names_keep_their_values() {
    let renames = [("volts", "spare"), ("gain", "volts"), ("spare", "gain")]
        .map(|(from, to)| json!({ "id": "panel.rename", "params": { "file": "soak.lcf", "element": from, "name": to } }));
    for batch in [false, true] {
        let (mut harness, set, default) = soak_with_volts_set(fake_with(&[("/p/soak.lcf", SOAK)]));
        if batch {
            edit(&mut harness, "commands.batch", json!({ "commands": renames }));
        } else {
            for rename in &renames {
                let mut session = harness.state().host.session.borrow_mut();
                session.execute("panel.rename", &rename["params"]).unwrap();
            }
            harness.state().host.session.borrow_mut().files_changed();
            steps(&mut harness, 6);
        }
        assert_eq!(spoken(&harness, "gain"), set, "batch {batch}");
        assert_eq!(spoken(&harness, "volts"), default, "batch {batch}");
        for _ in 0..if batch { 1 } else { 3 } {
            edit(&mut harness, "history.undo", json!({}));
        }
        assert_eq!(spoken(&harness, "volts"), set, "batch {batch}: undone");
        assert_eq!(spoken(&harness, "gain"), default, "batch {batch}: undone");
    }
}

/// #1523: what was set while a run went follows its control too, once the run has ended.
#[test]
#[expect(clippy::disallowed_methods, reason = "a native test, never built for WASM, where the clock traps")]
fn what_was_set_in_a_run_follows_its_control_through_a_rename() {
    let fake = fake_on(&[("/p/soak.lcf", SOAK)], Arc::new(Real(std::time::Instant::now())));
    let (mut harness, _, default) = soak_with_volts_set(fake);
    harness.get_by_label("Run soak").click();
    steps(&mut harness, 6);
    harness.get_by_label("gain").focus();
    steps(&mut harness, 2);
    harness.key_press(Key::End);
    for _ in 0..6 {
        harness.key_press(Key::Backspace);
    }
    harness.get_by_label("gain").type_text("5");
    harness.key_press(Key::Enter);
    for _ in 0..30 {
        std::thread::sleep(std::time::Duration::from_millis(10));
        steps(&mut harness, 1);
    }
    harness.get_by_label("stop").click();
    steps(&mut harness, 2);
    assert_eq!(ended(&mut harness).as_deref(), Some("ok"));
    steps(&mut harness, 6);
    let set = spoken(&harness, "gain");
    assert!(set.is_some() && set != default, "{set:?}");
    edit(&mut harness, "panel.rename", json!({ "file": "soak.lcf", "element": "gain", "name": "slope" }));
    assert_eq!(spoken(&harness, "slope"), set);
}

/// Scenario 1 of 0.6.0 and ide.md 9: the operator window opens with the project that names it; `Run` waits for the input with
/// no default; its control gives the argument, and the run goes in real time; Stop ends it `ok`; `Run` again runs with the
/// same settings; `Abort` ends a run `aborted`. Closing the window asks the session, and closes no tab.
#[test]
#[expect(clippy::disallowed_methods, reason = "a native test, never built for WASM, where the clock traps")]
fn the_operator_window_runs_the_test_from_its_panel() {
    let fake = fake_on(
        &[("/p/soak.lcf", SOAK), ("/p/.labcraft/config.toml", "[panel]\noperator_window = \"soak\"\n")],
        Arc::new(Real(std::time::Instant::now())),
    );
    // The setting is read when the session opens its folder: opened again, as the window does when it starts.
    fake.session.borrow_mut().execute("view.open", &json!({ "folder": "." })).unwrap();
    // On the simulated clock of the toolbar: the operator window runs in real time whatever it says (#578).
    let mut harness = harness_with(fake, simulated(Prefs::default()));
    steps(&mut harness, 6);
    assert!(harness.query_by_label_contains("soak: operator").is_some(), "the window opens with the project");
    assert!(harness.query_by_label_contains("Run: set `volts` first").is_some(), "Run waits for `volts`");
    shot(&mut harness, "operator-waiting");
    let tabs = harness.state().host.session.borrow().view().opened.clone();
    // The operator sets `volts`, then runs.
    harness.get_by_label("volts").focus();
    steps(&mut harness, 2);
    harness.get_by_label("volts").type_text("2");
    steps(&mut harness, 2);
    harness.key_press(Key::Enter);
    steps(&mut harness, 2);
    assert!(harness.query_by_label_contains("Run: set `volts` first").is_none(), "set, `volts` no longer greys Run");
    harness.state().host.sent.borrow_mut().clear();
    harness.get_by_label("Run soak").click();
    steps(&mut harness, 2);
    let start = last_start(&harness);
    assert_eq!((&start["function"], &start["panel"]["volts"], &start["mode"]), (&json!("soak"), &json!(2), &json!("real_time")), "{start}");
    // The values of the run show while it goes; Stop ends it, `ok`.
    let mut counted = None;
    for _ in 0..300 {
        std::thread::sleep(std::time::Duration::from_millis(10));
        steps(&mut harness, 1);
        counted = spoken(&harness, "count").filter(|count| count != "0");
        if counted.is_some() {
            break;
        }
    }
    assert!(counted.is_some(), "the values of the run are shown");
    // Set while the run goes: `run.set_element` (scenario 1, point 3).
    harness.get_by_label("gain").focus();
    steps(&mut harness, 2);
    harness.key_press(Key::End);
    for _ in 0..6 {
        harness.key_press(Key::Backspace);
    }
    harness.get_by_label("gain").type_text("5");
    harness.key_press(Key::Enter);
    for _ in 0..30 {
        std::thread::sleep(std::time::Duration::from_millis(10));
        steps(&mut harness, 1);
    }
    harness.get_by_label("stop").click();
    steps(&mut harness, 2);
    assert_eq!(ended(&mut harness).as_deref(), Some("ok"), "Stop ends the run cleanly");
    steps(&mut harness, 30);
    // It says beside its `Run` how the run ended: the window of the project is as it was (ide.md 2 and 4).
    assert!(messages::in_front(&harness, &labcraft_ide::Pane::Problems));
    assert!(!messages::announced(&harness).iter().any(|text| text.starts_with("Run soak")), "{:?}", messages::announced(&harness));
    // A change of another file leaves the values of the run (ide.md 3).
    let last = spoken(&harness, "count").expect("a value");
    assert_ne!(last, "0.0", "the values of the run stay after it");
    let checks = harness.state().host.session.borrow().view().checks;
    harness
        .state()
        .host
        .session
        .borrow_mut()
        .execute(
            "file.write",
            &json!({ "path": "other.lcf", "text": "labcraft 1
" }),
        )
        .unwrap();
    // Asked again while it is open: the folder is checked again, and the window comes to the front.
    let raised = harness.state().host.session.borrow().view().operator.as_ref().map(|operator| operator.raised);
    harness.state().host.session.borrow_mut().execute("view.operator_window", &json!({ "function": "soak" })).unwrap();
    let view = harness.state().host.session.borrow().view().clone();
    assert!(view.checks > checks, "checked again");
    assert_eq!(view.operator.as_ref().map(|operator| operator.raised), raised.map(|raised| raised + 1));
    steps(&mut harness, 6);
    assert_eq!(spoken(&harness, "count"), Some(last), "another file changed");
    // A change of its own file drops them: each control keeps its last value (decision 80).
    written_elsewhere(&mut harness, "soak.lcf", &SOAK.replacen("fn ", "// A comment.\nfn ", 1));
    assert_eq!(spoken(&harness, "count").as_deref(), Some("0.0"), "its own file changed");
    // Run again: the same settings, without a question.
    harness.get_by_label("Run soak").click();
    steps(&mut harness, 2);
    let start = last_start(&harness);
    assert_eq!(start["panel"]["volts"].as_f64(), Some(2.0), "the value the run kept, as it writes it");
    assert_eq!(start["panel"]["gain"].as_f64(), Some(5.0), "the last value of the run: {start}");
    for _ in 0..30 {
        std::thread::sleep(std::time::Duration::from_millis(10));
        steps(&mut harness, 1);
    }
    harness.get_by_label("Abort the run of soak").click();
    steps(&mut harness, 2);
    assert_eq!(ended(&mut harness).as_deref(), Some("aborted"), "Abort is `run.abort`");
    steps(&mut harness, 30);
    shot(&mut harness, "operator");
    // Closed by the session: the window goes, and no tab closes.
    harness.state().host.session.borrow_mut().execute("view.close_operator_window", &json!({})).unwrap();
    steps(&mut harness, 6);
    assert!(harness.query_by_label_contains("soak: operator").is_none());
    assert_eq!(harness.state().host.session.borrow().view().opened, tabs);
}

/// A function with a `text_box` input and a `numeric` one, both with a default: the operator window of #613.
const TYPED: &str = "labcraft 1

use core

fn typed(who: string = \"ASRL3::INSTR\", times: f64 = 1.0) -> (twice: f64) {
    twice = core.add(times, times)
}

panel {
    control who: text_box
    control times: numeric
    indicator twice: numeric
}
";

/// The operator window says beside its `Run` how a run ended; closed while the run goes on, the status bar of the project
/// says it.
#[test]
fn a_run_whose_operator_window_was_closed_is_said_in_the_status_bar() {
    for closed in [false, true] {
        let mut harness = typed_window();
        let going = json!({ "status": "running", "run": "r1", "function": "typed" });
        let end = json!({ "status": "ok", "run": "r1", "function": "typed", "clock": { "real_ms": 9.0 }, "outputs": [] });
        *harness.state().host.scripted.borrow_mut() = std::iter::repeat_n(going, 12).chain([end]).collect();
        harness.get_by_label("Run typed").click();
        steps(&mut harness, 3);
        if closed {
            harness.state().host.session.borrow_mut().execute("view.close_operator_window", &json!({})).unwrap();
        }
        for _ in 0..100 {
            steps(&mut harness, 1);
            if harness.state().host.scripted.borrow().is_empty() {
                break;
            }
        }
        steps(&mut harness, 6);
        let said = messages::announced(&harness).iter().any(|text| text == "Run typed: Ended in 9 ms");
        assert_eq!(said, closed, "{:?}", messages::announced(&harness));
    }
}

/// The operator window of `typed`, open; what `Run` gave `run.start` is read with `last_start`.
#[expect(clippy::disallowed_methods, reason = "a native test, never built for WASM, where the clock traps")]
fn typed_window() -> Harness<'static, State> {
    let fake = fake_on(
        &[("/p/typed.lcf", TYPED), ("/p/.labcraft/config.toml", "[panel]\noperator_window = \"typed\"\n")],
        Arc::new(Real(std::time::Instant::now())),
    );
    fake.session.borrow_mut().execute("view.open", &json!({ "folder": "." })).unwrap();
    let mut harness = harness_with(fake, simulated(Prefs::default()));
    steps(&mut harness, 6);
    assert!(harness.query_by_label_contains("typed: operator").is_some(), "the window opens with the project");
    harness
}

/// #613, ide.md 9: what the operator typed before `Run` is what the run gets, whatever ended the typing: a click on `Run` with
/// the focus still in the field (the release, not the press, takes the focus: the click is the release), Enter, or Tab; and the field
/// shows it afterwards. Expected values: the text typed, 2 (not the defaults "ASRL3::INSTR" and 1.0).
#[test]
fn what_is_typed_before_run_is_what_the_run_gets() {
    for ending in ["click", "enter", "tab"] {
        for (field, typed, wanted) in [("who", "ASRL21::INSTR", json!("ASRL21::INSTR")), ("times", "2", json!(2))] {
            let mut harness = typed_window();
            harness.get_by_label(field).focus();
            steps(&mut harness, 2);
            // The field's text is replaced: select it all first for the numeric, which shows "1".
            harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
            harness.key_press(Key::Backspace);
            harness.get_by_label(field).type_text(typed);
            steps(&mut harness, 2);
            match ending {
                "enter" => {
                    harness.key_press(Key::Enter);
                    steps(&mut harness, 2);
                }
                "tab" => {
                    harness.key_press(Key::Tab);
                    steps(&mut harness, 2);
                }
                _ => {}
            }
            harness.state().host.sent.borrow_mut().clear();
            harness.get_by_label("Run typed").click();
            steps(&mut harness, 3);
            let start = last_start(&harness);
            assert_eq!(start["panel"][field], wanted, "{field} by {ending}: {start}");
            steps(&mut harness, 20);
            let shown = spoken(&harness, field).unwrap_or_default();
            // A number shows as a number: 2 as `2.0`, as the default 1.0 does.
            let wanted = if field == "times" { "2.0" } else { typed };
            assert_eq!(shown, wanted, "{field} by {ending} shows what was typed");
        }
    }
}

/// #614, ide.md 3: in the operator window, the field entered holds the value shown, so one character is corrected with the
/// keys of a text field: Home, four times →, Delete and `21` make `ASRL3::INSTR` into `ASRL21::INSTR`, which `Run` gives. A
/// field entered and left as it was gives the default, `1.0` of `times`, as written.
#[test]
fn a_value_shown_is_corrected_in_place() {
    let mut harness = typed_window();
    harness.get_by_label("who").focus();
    steps(&mut harness, 2);
    harness.key_press(Key::Home);
    for _ in 0..4 {
        harness.key_press(Key::ArrowRight);
    }
    harness.key_press(Key::Delete);
    harness.get_by_label("who").type_text("21");
    steps(&mut harness, 2);
    harness.get_by_label("times").focus();
    steps(&mut harness, 2);
    harness.state().host.sent.borrow_mut().clear();
    harness.get_by_label("Run typed").click();
    steps(&mut harness, 3);
    let start = last_start(&harness);
    assert_eq!(start["panel"]["who"], json!("ASRL21::INSTR"), "{start}");
    assert!(start["panel"].get("times").is_none_or(|times| times.as_f64() == Some(1.0)), "{start}");
    steps(&mut harness, 20);
}

/// The operator window of `soak`, open: `volts` has no default, `gain` has one, `stop` ends the run.
#[expect(clippy::disallowed_methods, reason = "a native test, never built for WASM, where the clock traps")]
fn soak_window() -> Harness<'static, State> {
    let fake = fake_on(
        &[
            ("/p/soak.lcf", SOAK),
            (
                "/p/.labcraft/config.toml",
                "[panel]
operator_window = \"soak\"
",
            ),
        ],
        Arc::new(Real(std::time::Instant::now())),
    );
    fake.session.borrow_mut().execute("view.open", &json!({ "folder": "." })).unwrap();
    let mut harness = harness_with(fake, simulated(Prefs::default()));
    steps(&mut harness, 6);
    assert!(harness.query_by_label_contains("soak: operator").is_some(), "the window opens with the project");
    harness
}

/// Types `text` into the control `label`, from the start of its field, with no Enter.
fn type_into(harness: &mut Harness<'_, State>, label: &'static str, text: &str) {
    harness.get_by_label(label).focus();
    steps(harness, 2);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    harness.key_press(Key::Backspace);
    harness.get_by_label(label).type_text(text);
    steps(harness, 2);
}

/// #613, ide.md 9 and decision 25 of 0.6.0: an input with no default, typed and not entered, enables `Run` at once: one click
/// runs, with what was typed (2).
#[test]
fn one_click_on_run_takes_what_is_typed_in_an_input_with_no_default() {
    let mut harness = soak_window();
    assert!(harness.query_by_label_contains("Run: set `volts` first").is_some(), "Run waits for `volts`");
    type_into(&mut harness, "volts", "2");
    assert!(harness.query_by_label_contains("Run: set `volts` first").is_none(), "typed, `volts` no longer greys Run");
    harness.state().host.sent.borrow_mut().clear();
    harness.get_by_label("Run soak").click();
    steps(&mut harness, 3);
    let start = last_start(&harness);
    assert_eq!(start["panel"]["volts"], json!(2), "{start}");
}

/// #613: Escape cancels what is typed, so `Run` gives the default of the input ("ASRL3::INSTR"); a `numeric` typed then
/// emptied is no value either, and gives its default (1.0).
#[test]
fn run_gives_the_default_of_a_field_whose_typing_was_cancelled() {
    let mut harness = typed_window();
    type_into(&mut harness, "who", "ASRL21::INSTR");
    harness.key_press(Key::Escape);
    steps(&mut harness, 2);
    harness.state().host.sent.borrow_mut().clear();
    harness.get_by_label("Run typed").click();
    steps(&mut harness, 3);
    assert_eq!(last_start(&harness)["panel"]["who"], json!("ASRL3::INSTR"));
    let mut harness = typed_window();
    type_into(&mut harness, "times", "2");
    harness.key_press(Key::Backspace);
    steps(&mut harness, 2);
    harness.state().host.sent.borrow_mut().clear();
    harness.get_by_label("Run typed").click();
    steps(&mut harness, 3);
    assert_eq!(last_start(&harness)["panel"]["times"].as_f64(), Some(1.0));
}

/// A function with a control in volts that is an input with no default, and another one that has a default; `stop` ends it.
const DRIVE: &str = "labcraft 1

use core
use ui

fn drive(level: f64[V]) -> (n: f64[V]) {
    n = loop carry i = 0 V {
        m = core.add(i, level)
        shown = ui.set(count, m)
        halt = ui.get(stop, after: shown)
        next i = m
        until halt
    }
}

panel {
    control level: numeric
    control trim: numeric(default: 1 V)
    control stop: button
    indicator count: numeric
}
";

/// The operator window of `drive`, open.
#[expect(clippy::disallowed_methods, reason = "a native test, never built for WASM, where the clock traps")]
fn drive_window() -> Harness<'static, State> {
    let fake = fake_on(
        &[("/p/drive.lcf", DRIVE), ("/p/.labcraft/config.toml", "[panel]\noperator_window = \"drive\"\n")],
        Arc::new(Real(std::time::Instant::now())),
    );
    fake.session.borrow_mut().execute("view.open", &json!({ "folder": "." })).unwrap();
    let mut harness = harness_with(fake, simulated(Prefs::default()));
    steps(&mut harness, 6);
    assert!(harness.query_by_label_contains("drive: operator").is_some(), "the window opens with the project");
    harness
}

/// Where a text that holds `part` shows: in the status bar of the window of the project, or above it, in the operator window.
fn said_in(harness: &Harness<'_, State>, part: &str) -> Vec<&'static str> {
    let bottom = harness.ctx.content_rect().bottom();
    let shown = harness.query_all_by_label_contains(part).filter(|node| node.rect().width() > 0.0);
    shown.map(|node| if messages::in_bar(node.rect(), bottom) { "project" } else { "operator" }).collect()
}

/// Whether a run was asked since the requests were cleared.
fn run_asked(harness: &Harness<'_, State>) -> bool {
    harness.state().host.sent.borrow().iter().any(|(id, _)| id == "run.start")
}

/// ide.md 9: a value that `Run` refuses is said in the bar of the operator window, not in the window of the project, and no run
/// starts. It stays, past the 8 s of a message of the status bar, until the operator types another value.
#[test]
fn the_operator_window_says_why_run_refuses_a_value() {
    let mut harness = drive_window();
    type_into(&mut harness, "level", "2 pa");
    harness.state().host.sent.borrow_mut().clear();
    harness.get_by_label("Run drive").click();
    steps(&mut harness, 3);
    let why = "level: `pa` may be `Pa` or `pA`: type the unit as it is written";
    assert_eq!(said_in(&harness, why), ["operator"]);
    assert!(!run_asked(&harness), "no run starts");
    shot(&mut harness, "operator-refused");
    // A frame is 1/60 s: 10 s.
    steps(&mut harness, 600);
    assert_eq!(said_in(&harness, why), ["operator"], "it stays");
    type_into(&mut harness, "level", "2 V");
    assert!(said_in(&harness, why).is_empty(), "another value takes it away");
    harness.get_by_label("Run drive").click();
    steps(&mut harness, 3);
    assert_eq!(last_start(&harness)["panel"]["level"], json!("2 V"));
}

/// While the values of a panel are read, the session learns there that the run ended, and reads its trace before it answers
/// `run.status`: the bar of the operator window says that the run is finishing as soon as its panel says so (#560).
#[test]
fn the_operator_window_says_that_a_run_is_finishing_before_its_report_comes() {
    let mut harness = drive_window();
    run_in_palette(&mut harness, "ide.record_values");
    type_into(&mut harness, "level", "2 V");
    harness.key_press(Key::Enter);
    steps(&mut harness, 2);
    harness.get_by_label("Run drive").click();
    steps(&mut harness, 3);
    assert_eq!(said_in(&harness, "Running…"), ["operator"]);
    *harness.state().host.hold.borrow_mut() = Some("run.status");
    harness.get_by_label("stop").click();
    steps(&mut harness, 2);
    assert_eq!(ended(&mut harness).as_deref(), Some("ok"), "Stop ends the run cleanly");
    steps(&mut harness, 6);
    assert_eq!(said_in(&harness, "Finishing: reading the trace…"), ["operator"]);
    assert!(said_in(&harness, "Running").is_empty(), "the run no longer goes on");
    *harness.state().host.hold.borrow_mut() = None;
    harness.state().host.release();
    steps(&mut harness, 6);
    assert!(said_in(&harness, "Finishing").is_empty());
    assert_eq!(said_in(&harness, "Ended in"), ["operator"]);
}

/// The same for a value entered with Enter, which a run that starts takes away, and for one that the run refuses
/// (`run.set_element`), beside how the run goes. A click on `stop` with a value typed enters it first: its reason stays.
#[test]
fn the_operator_window_says_why_a_run_refuses_a_value() {
    let mut harness = drive_window();
    type_into(&mut harness, "level", "2 V");
    harness.key_press(Key::Enter);
    type_into(&mut harness, "trim", "2 pa");
    harness.key_press(Key::Enter);
    steps(&mut harness, 2);
    assert_eq!(said_in(&harness, "trim: `pa` may be"), ["operator"]);
    harness.get_by_label("Run drive").click();
    steps(&mut harness, 3);
    assert!(said_in(&harness, "trim: ").is_empty(), "a run that starts takes it away");
    // Another dimension than volts, judged by the run: `LC8105`.
    let mut said = Vec::new();
    for _ in 0..10 {
        type_into(&mut harness, "trim", "3 A");
        harness.key_press(Key::Enter);
        for _ in 0..30 {
            std::thread::sleep(std::time::Duration::from_millis(10));
            steps(&mut harness, 1);
        }
        said = said_in(&harness, "trim: LC8105");
        if !said.is_empty() {
            break;
        }
    }
    assert_eq!(said, ["operator"]);
    let reason = harness.get_by_label_contains("trim: LC8105").rect().center().y;
    let beside = harness.query_all_by_label_contains("Running…").any(|node| (node.rect().center().y - reason).abs() < 2.0);
    assert!(beside, "beside how the run goes");
    type_into(&mut harness, "trim", "3 V");
    harness.key_press(Key::Enter);
    steps(&mut harness, 2);
    assert!(said_in(&harness, "trim: ").is_empty(), "a value changed takes it away");
    type_into(&mut harness, "trim", "4 pa");
    harness.get_by_label("stop").click();
    steps(&mut harness, 3);
    assert_eq!(said_in(&harness, "trim: `pa` may be"), ["operator"]);
    assert_eq!(ended(&mut harness).as_deref(), Some("ok"), "Stop ends the run cleanly");
    steps(&mut harness, 30);
    assert_eq!(said_in(&harness, "trim: `pa` may be"), ["operator"], "it stays after the run");
}

/// A value refused in the view `Panel` of the project is said in the window of the project.
#[test]
#[expect(clippy::disallowed_methods, reason = "a native test, never built for WASM, where the clock traps")]
fn the_window_of_the_project_says_why_its_panel_refuses_a_value() {
    let drive = DRIVE.replace("level: f64[V]", "level: f64[V] = 1 V");
    let mut harness = harness(fake_on(&[("/p/drive.lcf", &drive)], Arc::new(Real(std::time::Instant::now()))));
    let host = &harness.state().host;
    host.send("view.show_function", json!({ "function": "drive" })).take().unwrap().unwrap();
    host.send("view.set_view", json!({ "function": "drive", "view": "panel" })).take().unwrap().unwrap();
    steps(&mut harness, 6);
    let counted = |harness: &Harness<'_, State>| spoken(harness, "count").filter(|count| !count.starts_with("0"));
    harness.key_press(Key::F5);
    for _ in 0..300 {
        std::thread::sleep(std::time::Duration::from_millis(10));
        steps(&mut harness, 1);
        if counted(&harness).is_some() {
            break;
        }
    }
    assert!(counted(&harness).is_some(), "the run goes");
    type_into(&mut harness, "trim", "2 pa");
    harness.key_press(Key::Enter);
    steps(&mut harness, 3);
    assert_eq!(said_in(&harness, "trim: `pa` may be"), ["project"]);
    harness.get_by_label("stop").click();
    assert_eq!(ended(&mut harness).as_deref(), Some("ok"), "Stop ends the run cleanly");
}

/// The `run.set_element` sent so far, by element, in order.
fn set_elements(harness: &Harness<'_, State>) -> Vec<String> {
    let sent = harness.state().host.sent.borrow().clone();
    sent.iter().filter(|(id, _)| id == "run.set_element").filter_map(|(_, params)| params["element"].as_str().map(str::to_owned)).collect()
}

/// #613, ide.md 3 and 9: while a run goes, a value typed goes to the run (`run.set_element`) when its field enters it, not to the
/// values of the window; and a click on the `stop` of the panel, with a value typed in `gain` and not entered, sends the value
/// first, so that a program that ends on Stop reads it.
#[test]
fn a_value_typed_during_a_run_goes_to_the_run_before_a_click_elsewhere() {
    let mut harness = soak_window();
    type_into(&mut harness, "volts", "2");
    harness.key_press(Key::Enter);
    steps(&mut harness, 2);
    harness.get_by_label("Run soak").click();
    steps(&mut harness, 3);
    for _ in 0..30 {
        std::thread::sleep(std::time::Duration::from_millis(10));
        steps(&mut harness, 1);
    }
    harness.state().host.sent.borrow_mut().clear();
    type_into(&mut harness, "gain", "5");
    // `Run` is greyed while the run goes: a greyed button only senses hover, so its click never reaches `operator_run` and this
    // does not prove the refused-`Run` ordering (that path is the F5 key, only in a native viewport, which the harness cannot
    // drive). What it proves: the field enters what is typed as its focus leaves it, and it goes to the run,
    // `run.set_element`, with no second run.
    harness.get_by_label("Run soak").click();
    steps(&mut harness, 3);
    assert!(harness.state().host.sent.borrow().iter().all(|(id, _)| id != "run.start"), "no second run");
    assert_eq!(set_elements(&harness), ["gain"], "entered, it goes to the run");
    // A value typed again, then the click on `stop`: the value goes first.
    harness.state().host.sent.borrow_mut().clear();
    type_into(&mut harness, "gain", "7");
    harness.get_by_label("stop").click();
    steps(&mut harness, 3);
    assert_eq!(set_elements(&harness), ["gain", "stop"], "the value typed goes before the click on stop");
    assert_eq!(ended(&mut harness).as_deref(), Some("ok"), "Stop ends the run cleanly");
}

/// A function of a library of the project, with an icon, for the ghost of a drag from the palette.
const CELL: &str = "labcraft 1\n\nuse core\n\n/// Scales a reading.\nfn cell(x: f64, gain: f64 = 1) -> (y: f64) {\n    y = core.mul(x, gain)\n}\n\nterminals {\n    top 3\n    left 3\n}\n\nicon 32 {\n    path \"M6 26l20 -20\" width 2\n    path \"M6 6l20 20\" width 2\n}\n";

/// The row of `call` in `Palette`, searched for there.
fn palette_row(harness: &mut Harness<'_, State>, call: &str) -> egui::Pos2 {
    palette_search(harness, call);
    harness.get_by_label(call).rect().center()
}

/// `text` typed in the search field of `Palette`, over what an earlier search typed.
fn palette_search(harness: &mut Harness<'_, State>, text: &str) {
    use egui_kittest::kittest::NodeT as _;
    let field = |harness: &Harness<'_, State>| {
        harness
            .query_all_by_role(egui::accesskit::Role::TextInput)
            .find(|node| {
                // Its placeholder while empty, what was searched before otherwise.
                let found = node.accesskit_node();
                found.placeholder() == Some("Search a function")
                    || matches!(found.value().as_deref(), Some("core.add" | "lab.cell" | "lab.wide" | "lab" | "core"))
            })
            .map(|node| node.rect().center())
            .unwrap_or_else(|| panic!("no search in `Palette`"))
    };
    // `Palette` shares its dock with other panels: its tab shows it.
    let shown = harness.query_all_by_role(egui::accesskit::Role::TextInput).any(|node| {
        let found = node.accesskit_node();
        found.placeholder() == Some("Search a function")
            || matches!(found.value().as_deref(), Some("core.add" | "lab.cell" | "lab.wide" | "lab" | "core"))
    });
    if !shown {
        let tab = harness.query_all_by_label("Palette").last().map(|node| node.rect().center()).unwrap_or_else(|| panic!("no `Palette`"));
        click_at(harness, tab, egui::Modifiers::NONE);
    }
    // What an earlier search typed goes: the field selected all, then typed over.
    let at = field(harness);
    click_at(harness, at, egui::Modifiers::NONE);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, Key::A);
    steps(harness, 1);
    harness.input_mut().events.push(egui::Event::Text(text.to_owned()));
    steps(harness, 3);
}

/// The pointer pressed on `from` and moved to `to`, the button still down: a drag from the palette under way.
fn drag_to(harness: &mut Harness<'_, State>, from: egui::Pos2, to: egui::Pos2) {
    let button = egui::Event::PointerButton { pos: from, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE };
    for events in [
        vec![egui::Event::PointerMoved(from), button],
        vec![egui::Event::PointerMoved(from + egui::vec2(8.0, 0.0))],
        vec![egui::Event::PointerMoved(from + (to - from) / 2.0)],
        vec![egui::Event::PointerMoved(to)],
    ] {
        harness.input_mut().events.extend(events);
        steps(harness, 1);
    }
    steps(harness, 3);
}

fn release_at(harness: &mut Harness<'_, State>, at: egui::Pos2) {
    let button = egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE };
    harness.input_mut().events.extend([egui::Event::PointerMoved(at), button]);
    steps(harness, 4);
}

/// A drag from `Palette` asks the session for the block of the function once (`functions.block`), in the file shown, and
/// the ghost is that block; dropped on a wire that takes it, the node goes into the wire where the ghost showed it
/// (`node.add` with `into` and `at`, notation 2.5): the node drawn after the drop has the box of the ghost. With
/// `LABCRAFT_IDE_SHOT`, the ghost of a primitive and of a function with an icon, alone and over a wire, and in standard view.
#[test]
fn a_drag_from_the_palette_asks_for_the_block_once_and_drops_into_a_wire() {
    let mut harness = harness(fake_with(&[("/p/lab/cell.lcf", CELL)]));
    let (on_a, _) = canvas_element(&harness, "a, core.mul");
    let (on_y, _) = canvas_element(&harness, "y, core.add");
    let added = |harness: &Harness<'_, State>| harness.state().host.sent.borrow().iter().filter(|(id, _)| id == "node.add").count();
    // Alone, below the nodes.
    let below = egui::pos2((on_a.x + on_y.x) / 2.0, on_a.y.max(on_y.y) + 120.0);
    for (call, name) in [("core.add", "ghost-core-add"), ("lab.cell", "ghost-lab-cell")] {
        let row = palette_row(&mut harness, call);
        drag_to(&mut harness, row, below);
        shot(&mut harness, name);
        let asked: Vec<Value> = harness
            .state()
            .host
            .sent
            .borrow()
            .iter()
            .filter(|(id, params)| id == "functions.block" && params["name"] == json!(call))
            .map(|(_, params)| params.clone())
            .collect();
        assert_eq!(asked, [json!({ "name": call, "file": "main.lcf" })], "`{call}` asked once for the drag, in the file shown");
        // The reply reads as the block the canvas draws: nothing swallows an error here.
        let reply = harness.state().host.session.borrow_mut().execute("functions.block", &asked[0]).unwrap();
        let block: labcraft_diagram::CallBlock = serde_json::from_value(reply["block"].clone()).unwrap();
        assert_eq!(block.drawing.placed.len(), 1);
        // Released over the palette: nothing is added.
        let before = added(&harness);
        release_at(&mut harness, row);
        assert_eq!(added(&harness), before, "released over the palette, `{call}` adds nothing");
    }
    // Over the wire from `a` to `y`: a point on its way, between the two nodes, at the height of `a`.
    let row = palette_row(&mut harness, "core.add");
    let on_wire = egui::pos2((on_a.x + on_y.x) / 2.0, on_a.y);
    drag_to(&mut harness, row, on_wire);
    shot(&mut harness, "ghost-over-wire");
    release_at(&mut harness, on_wire);
    let sent = harness.state().host.sent.borrow().clone();
    let params = sent.iter().rev().find(|(id, _)| id == "node.add").map(|(_, params)| params.clone()).unwrap();
    assert!(params["into"].as_str().is_some_and(|into| into.starts_with("a ->")), "{params}");
    let at = params["at"].as_array().map(|at| at.iter().filter_map(Value::as_i64).collect::<Vec<_>>()).unwrap();
    assert_eq!(at.len(), 2, "{params}");
    // The node drawn after the drop has the box of the ghost: its corner at `at` from the origin of the body of the
    // function, the size of the block of `functions.block`.
    let block = harness.state().host.session.borrow_mut().execute("functions.block", &json!({ "name": "core.add", "file": "main.lcf" })).unwrap();
    let block: labcraft_diagram::CallBlock = serde_json::from_value(block["block"].clone()).unwrap();
    let ghost = &block.drawing.placed[0];
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let origin = drawing.bodies[0].origin;
    let added =
        drawing.placed.iter().find(|placed| placed.at == Some((at[0] * 100, at[1] * 100))).unwrap_or_else(|| {
            panic!("no node fixed at {at:?}: {:?}", drawing.placed.iter().map(|placed| (&placed.key, placed.at)).collect::<Vec<_>>())
        });
    assert_eq!((added.x - origin.0, added.y - origin.1), (at[0] * 100, at[1] * 100), "the node has the corner of its ghost");
    assert_eq!((added.width, added.height), (ghost.width, ghost.height), "the node has the size of its ghost");
    // In standard view everywhere, the ghost has the form of a standard node.
    harness.state().host.session.borrow_mut().execute("view.set_standard_view", &json!({ "on": true })).unwrap();
    steps(&mut harness, 4);
    let row = palette_row(&mut harness, "lab.cell");
    drag_to(&mut harness, row, below);
    shot(&mut harness, "ghost-standard-view");
    release_at(&mut harness, row);
}

/// A function whose wire `a -> b` lies in the body of a `for`.
const LOOPED: &str = "labcraft 1\n\nuse core\n\nfn looped(xs: [f64]) -> (ys: [f64]) {\n    ys = for x in xs {\n        a = core.mul(x, 2.0)\n        b = core.abs(a)\n        collect b\n    }\n}\n";

/// Dropped on a wire in the body of a `for`, a function goes into it, fixed where its ghost was: `at` in the units of
/// the frame of that wire, which the drop is in, and no `inside` with `into` (commands.md 9.2).
#[test]
fn a_function_dropped_on_a_wire_inside_a_for_goes_into_it_where_its_ghost_was() {
    let mut harness = harness(fake_with(&[("/p/looped.lcf", LOOPED)]));
    run_in_palette(&mut harness, "view.show_function {\"function\": \"looped\"}");
    let (on_a, _) = canvas_element(&harness, "a, core.mul");
    let (on_b, _) = canvas_element(&harness, "b, core.abs");
    let row = palette_row(&mut harness, "core.add");
    let on_wire = egui::pos2((on_a.x + on_b.x) / 2.0, on_a.y);
    drag_to(&mut harness, row, on_wire);
    release_at(&mut harness, on_wire);
    let sent = harness.state().host.sent.borrow().clone();
    let params = sent.iter().rev().find(|(id, _)| id == "node.add").map(|(_, params)| params.clone()).unwrap();
    assert!(params["into"].as_str().is_some_and(|into| into.starts_with("a ->")), "{params}");
    assert!(params.get("inside").is_none() && params.get("arm").is_none(), "{params}");
    let text = text_of(&harness, "/p/looped.lcf");
    assert!(text.contains("core.add(a"), "inserted: {text}");
    let at = params["at"].as_array().map(|at| at.iter().filter_map(Value::as_i64).collect::<Vec<_>>()).unwrap();
    // Fixed where its ghost was: at `at` from the origin of the body of the `for`, its frame, once drawn again.
    harness.state().host.session.borrow_mut().execute("view.show_function", &json!({ "function": "looped" })).unwrap();
    steps(&mut harness, 4);
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let added = drawing.placed.iter().find(|placed| placed.at == Some((at[0] * 100, at[1] * 100))).unwrap_or_else(|| {
        panic!("{at:?} {:?}", drawing.placed.iter().map(|placed| (&placed.key, placed.at, placed.x, placed.y, placed.body)).collect::<Vec<_>>())
    });
    let origin = drawing.bodies[added.body].origin;
    assert!(drawing.bodies[added.body].owner.is_some(), "in the body of the `for`");
    assert_eq!((added.x - origin.0, added.y - origin.1), (at[0] * 100, at[1] * 100), "the node has the corner of its ghost");
}

/// Dropped on the wire of the notifier of an arm, a function is not inserted, and the status bar says why (#683): the
/// canvas asks `node.add` with `into` that wire, `setpoint -> kept.source.setpoint` (commands.md 9.2), and the command
/// refuses it, as it refuses any wire that no node goes into, so nothing is written. The text of the notice is the
/// refusal of the command: the source of an arm is written in the arm. With `LABCRAFT_IDE_SHOT`, the ghost over that wire
/// and the notice after the drop.
#[test]
fn a_function_dropped_on_the_source_of_an_arm_is_not_inserted_and_the_notice_says_why() {
    let mut harness = harness(fake_with(&[("/p/waiting.lcf", WAITING)]));
    run_in_palette(&mut harness, "view.show_function {\"function\": \"waiting\"}");
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let wire = drawing
        .groups
        .iter()
        .filter_map(|group| group.wire.as_ref())
        .find(|wire| wire.value == "setpoint")
        .unwrap_or_else(|| panic!("no wire of `setpoint`"));
    assert_eq!(wire.arm_sources, [Some("setpoint -> kept.source.setpoint".to_owned())], "its one reader is the source of its arm");
    // Half way along the first segment of the wire, in the units of the canvas, then on the screen.
    let path = &wire.readers[0].1;
    let unit = egui::vec2((path[0].0 + path[1].0) as f32, (path[0].1 + path[1].1) as f32) / 200.0;
    // Where the canvas is now: the notice of a refusal moves it down.
    let on_wire = |harness: &Harness<'_, State>| {
        let canvas = harness.get_by_label("Diagram of waiting").rect();
        let (zoom, origin) = harness.state().ide.viewport("waiting").unwrap();
        canvas.min + (unit - origin) * zoom
    };
    let at = on_wire(&harness);
    let row = palette_row(&mut harness, "core.add");
    drag_to(&mut harness, row, at);
    shot(&mut harness, "drop_on_the_source_of_an_arm");
    release_at(&mut harness, at);
    steps(&mut harness, 3);
    let sent = harness.state().host.sent.borrow().clone();
    let params = sent.iter().rev().find(|(id, _)| id == "node.add").map(|(_, params)| params.clone()).unwrap();
    assert_eq!(params["into"], json!("setpoint -> kept.source.setpoint"), "{params}");
    assert_eq!(text_of(&harness, "/p/waiting.lcf"), WAITING, "nothing is written");
    assert!(
        harness.query_by_label_contains("`setpoint -> kept.source.setpoint` is the source of an arm, written in the arm").is_some(),
        "the notice says why"
    );
    shot(&mut harness, "drop_on_the_source_of_an_arm_refused");
    // A notifier asks for its type at a drop (notation 2.6), but not over the source: the command is asked at once, and
    // refuses it whatever the type, so no type is asked for nothing.
    let row = palette_row(&mut harness, "notifier.new");
    let at = on_wire(&harness);
    drag_to(&mut harness, row, at);
    release_at(&mut harness, at);
    steps(&mut harness, 3);
    let sent = harness.state().host.sent.borrow().clone();
    let params = sent.iter().rev().find(|(id, _)| id == "node.add").map(|(_, params)| params.clone()).unwrap();
    assert_eq!((&params["call"], &params["into"]), (&json!("notifier.new"), &json!("setpoint -> kept.source.setpoint")), "{params}");
    assert_eq!(text_of(&harness, "/p/waiting.lcf"), WAITING, "nothing is written");
}

/// The centre of the element of the canvas, in the tree of AccessKit, named so: a node or a terminal.
fn terminal_at(harness: &Harness<'_, State>, name: &str) -> egui::Pos2 {
    canvas_element(harness, name).0
}

/// Moves the pointer to `at`, with `held` down, and lets the frames pass.
fn hover(harness: &mut Harness<'_, State>, at: egui::Pos2, held: Modifiers) {
    harness.input_mut().events.push(egui::Event::ModifiersChanged(held));
    harness.input_mut().events.push(egui::Event::PointerMoved(at));
    steps(harness, 3);
}

/// The status bar names the gestures on what the pointer is over (#357; notation 2.6, ide.md 2): over the wire from `a`
/// to `y`, those of a wire, and with Alt held only Alt's; over the wired input `a` of `y`, those of a terminal that holds a
/// wire. The texts are those of the table of gestures, the keys as the platform says them. The setting
/// `view.gesture_hints` off leaves them out at the same points.
#[test]
fn the_status_bar_names_the_gestures_on_what_the_pointer_is_over() {
    let (alt, ctrl) = if cfg!(target_os = "macos") { ("Option", "Cmd") } else { ("Alt", "Ctrl") };
    let mut harness = harness(fake());
    steps(&mut harness, 4);
    // The wire runs straight from the output of `a` to the input `a` of `y`: its middle is clear of every node.
    let (from, to) = (terminal_at(&harness, "output result of a, f64"), terminal_at(&harness, "input a of y, wired from a"));
    let on_wire = egui::pos2((from.x + to.x) / 2.0, from.y);
    let wire = format!("drag: move a segment · {alt}+drag: branch · click: select · Shift+click: add · {ctrl}+click: add");
    hover(&mut harness, on_wire, Modifiers::NONE);
    assert!(harness.query_by_label(&wire).is_some(), "no `{wire}`");
    shot(&mut harness, "status-hint-wire");
    hover(&mut harness, on_wire, Modifiers::ALT);
    assert!(harness.query_by_label(&format!("{alt}+drag: branch")).is_some());
    assert!(harness.query_by_label_contains("click: select").is_none());
    shot(&mut harness, "status-hint-wire-alt");
    let terminal = format!("drag: wire · {ctrl}+drag: move the end of its wire · click: select");
    hover(&mut harness, to, Modifiers::NONE);
    assert!(harness.query_by_label(&terminal).is_some(), "no `{terminal}`");
    shot(&mut harness, "status-hint-terminal");
    // The setting off: the same point says nothing.
    let mut off = harness_with(fake(), prefs_with("view.gesture_hints", json!(false)));
    steps(&mut off, 4);
    hover(&mut off, on_wire, Modifiers::NONE);
    assert!(off.query_by_label_contains("drag: ").is_none());
}

/// A function of a library of the project whose block is 48 × 48 on the canvas: `top 5`, `left 5` (spec 11.2).
const WIDE: &str = "labcraft 1\n\nfn wide(x: f64) -> (y: f64) {\n    y = x\n}\n\nterminals {\n    top 5\n    left 5\n}\n";
/// The width of the cell of `lab.wide`, and its height but for its name: 48 × 1.25, and 6 around.
const WIDE_CELL: f32 = 48.0 * 1.25 + 2.0 * 6.0;
/// The height of a cell whose block has not come: the block of a primitive, 32 × 1.25 (spec 11.2 for its `left 3`), 6
/// around, 16 for the name.
const WAITING_CELL: f32 = 32.0 * 1.25 + 2.0 * 6.0 + 16.0;

/// The cell of `call` in the grid of `Palette`: a button named after it (ide.md 4); none in the list, whose rows are labels.
fn palette_cell(harness: &Harness<'_, State>, call: &str) -> Option<egui::Rect> {
    harness
        .query_all(By::new().role(egui::accesskit::Role::Button).predicate(|node| node.label().as_deref() == Some(call)))
        .next()
        .map(|node| node.rect())
}

/// The batches of blocks that the grid asked for (`functions.block` with `names`), each its names and its file.
fn grid_asked(harness: &Harness<'_, State>) -> Vec<(Vec<String>, String)> {
    let sent = harness.state().host.sent.borrow();
    sent.iter()
        .filter(|(id, params)| id == "functions.block" && params.get("names").is_some())
        .map(|(_, params)| {
            let names = params["names"].as_array().map(|names| names.iter().filter_map(Value::as_str).map(str::to_owned).collect()).unwrap();
            (names, params["file"].as_str().unwrap_or_default().to_owned())
        })
        .collect()
}

/// ide.md 4 (#541): `Palette` shows the functions as a grid of their blocks by default, each drawn as its call draws it,
/// 1.25 times its size on the canvas, its name under it; its blocks are asked in one batch for the cells shown, in the
/// file shown; under the title of its library a cell names the function without it (decision of the owner,
/// 2026-12-06). The search filters the grid as it filters the list. The menu … after the search field chooses the list,
/// which asks for no block, and the choice is kept after a restart. Worked out by hand: `core.add` is 16 × 32 on the
/// canvas (spec 11.2 and notation 3.2 for its `top 1`, `left 3`, as `functions.block` tests it in `engine`), so its block
/// is 20 × 40 in the grid; `lab.wide` (`top 5`, `left 5`) is 48 × 48 on the canvas, (5 + 1) × 8 each way, 60 × 60 in the
/// grid, and its cell that and the room of the grid around it (6) and for the name under it (16).
#[test]
fn the_palette_shows_a_grid_of_blocks_by_default_and_the_list_from_its_menu() {
    for theme in ["light", "dark"] {
        let mut harness =
            harness_with(fake_with(&[("/p/lab/cell.lcf", CELL), ("/p/lab/wide.lcf", WIDE)]), prefs_with("appearance.theme", json!(theme)));
        let tab = harness.query_all_by_label("Palette").last().map(|node| node.rect().center()).unwrap();
        click_at(&mut harness, tab, Modifiers::NONE);
        steps(&mut harness, 4);
        // The functions of the project, the group open by default, each a cell, their blocks asked in `main.lcf`.
        for call in ["main", "helper"] {
            assert!(palette_cell(&harness, call).is_some(), "the cell of `{call}`");
        }
        let asked = grid_asked(&harness);
        assert!(asked.iter().any(|(names, file)| names.iter().any(|name| name == "helper") && file == "main.lcf"), "{asked:?}");
        // Under the title of its library, a cell names the function without it; in a search, by its call.
        harness.get_by_label("lab").click();
        steps(&mut harness, 4);
        assert!(palette_cell(&harness, "cell").is_some() && palette_cell(&harness, "lab.cell").is_none(), "`cell` under `lab`");
        shot(&mut harness, &format!("palette-grid-{theme}"));
        // The search filters the grid: `lab.wide` there, the functions of the project gone.
        palette_row(&mut harness, "lab.wide");
        steps(&mut harness, 3);
        let wide = palette_cell(&harness, "lab.wide").expect("the cell of `lab.wide`");
        assert!(palette_cell(&harness, "helper").is_none(), "the search filters the grid");
        assert_eq!(wide.size(), egui::vec2(WIDE_CELL, WIDE_CELL + 16.0), "the block of `lab.wide` 1.25 times its size, its name under it");
        palette_search(&mut harness, "core");
        steps(&mut harness, 4);
        shot(&mut harness, &format!("palette-grid-core-{theme}"));
    }
    let mut harness = harness(fake());
    let tab = harness.query_all_by_label("Palette").last().map(|node| node.rect().center()).unwrap();
    click_at(&mut harness, tab, Modifiers::NONE);
    steps(&mut harness, 2);
    assert!(!harness.state().ide.prefs().palette_list, "the grid by default");
    let _ = harness.state_mut().ide.take_prefs_changed();
    harness.get_by_label("…").click();
    steps(&mut harness, 2);
    harness.get_by_label("List").click();
    steps(&mut harness, 3);
    assert!(harness.state().ide.prefs().palette_list, "the list chosen");
    assert!(harness.state_mut().ide.take_prefs_changed(), "kept for the user");
    palette_row(&mut harness, "core.add");
    assert!(palette_cell(&harness, "core.add").is_none(), "a row of the list, no cell");
    shot(&mut harness, "palette-list");
    // After a restart, with the preferences the app stored: the list, and no block asked.
    let stored = serde_json::to_value(harness.state().ide.prefs()).unwrap();
    let prefs: Prefs = serde_json::from_value(stored).unwrap();
    let mut harness = harness_with(fake(), prefs);
    let tab = harness.query_all_by_label("Palette").last().map(|node| node.rect().center()).unwrap();
    click_at(&mut harness, tab, Modifiers::NONE);
    steps(&mut harness, 4);
    palette_row(&mut harness, "core.add");
    assert!(palette_cell(&harness, "core.add").is_none() && palette_cell(&harness, "helper").is_none(), "still the list");
    assert!(grid_asked(&harness).is_empty(), "the list asks for no block");
}

/// ide.md 4 (#541): a function dragged from a cell of the grid onto the empty canvas is a node added where it falls
/// (`node.add`), as from the list.
#[test]
fn a_function_dragged_from_the_grid_is_added_where_it_falls() {
    let mut harness = harness(fake());
    let (from, _) = canvas_element(&harness, "output result of a, f64");
    let start = palette_row(&mut harness, "core.abs");
    let cell = palette_cell(&harness, "core.abs").expect("the cell of `core.abs` in the grid");
    assert!(cell.contains(start));
    drag_from(&mut harness, cell.center(), from + egui::vec2(40.0, 200.0));
    let text = text_of(&harness, "/p/main.lcf");
    assert!(text.contains("    abs = core.abs()\n") && text.contains("\nlayout {\n    node abs at ("), "{text}");
}

/// A batch of the grid not answered yet leaves the frames going and the cell a box of the size of a block of a primitive,
/// asked once; its reply draws the block. A settings change, a new check and another file shown ask again (ide.md 4).
/// A type has no block: its cell is never asked, and a drag cannot add an alias, so it is no button.
#[test]
fn the_grid_asks_again_after_a_setting_a_check_and_a_file_and_never_waits() {
    let files = [("/p/lab/wide.lcf", WIDE), ("/p/Volts.lct", "labcraft 1\n\ntype Volts = f64[V]\n")];
    let mut harness = harness(fake_with(&files));
    *harness.state().host.hold.borrow_mut() = Some("functions.block");
    palette_row(&mut harness, "lab.wide");
    // The batch of the functions of the project, shown before the search, comes; that of `lab.wide` is held.
    harness.state().host.release();
    steps(&mut harness, 6);
    let asked = |harness: &Harness<'_, State>, file: &str| {
        grid_asked(harness).iter().filter(|(names, asked_in)| names.iter().any(|name| name == "lab.wide") && asked_in == file).count()
    };
    assert_eq!(asked(&harness, "main.lcf"), 1, "asked once while its reply has not come");
    assert_eq!(palette_cell(&harness, "lab.wide").map(|cell| cell.height()), Some(WAITING_CELL), "a box until its block comes");
    *harness.state().host.hold.borrow_mut() = None;
    harness.state().host.release();
    steps(&mut harness, 3);
    assert_eq!(palette_cell(&harness, "lab.wide").map(|cell| cell.size()), Some(egui::vec2(WIDE_CELL, WIDE_CELL + 16.0)), "its block");
    // A settings change asks again.
    harness.state().host.send("view.set_standard_view", json!({ "on": true })).take().unwrap().unwrap();
    steps(&mut harness, 3);
    assert_eq!(asked(&harness, "main.lcf"), 2, "asked again after a setting");
    // A new check asks again: an edit, which the watcher of the app reports, as the other tests do.
    harness.state().host.send("node.add", json!({ "file": "main.lcf", "call": "core.not" })).take().unwrap().unwrap();
    harness.state().host.session.borrow_mut().files_changed();
    steps(&mut harness, 3);
    assert_eq!(asked(&harness, "main.lcf"), 3, "asked again after a check");
    // Another function shown: drawn in its file.
    harness.state().host.send("view.show_function", json!({ "function": "helper" })).take().unwrap().unwrap();
    steps(&mut harness, 3);
    assert_eq!(asked(&harness, "helper.lcf"), 1, "asked again in the file shown");
    // A type: a label, never asked.
    palette_search(&mut harness, "Volts");
    steps(&mut harness, 3);
    assert!(palette_cell(&harness, "Volts").is_none(), "no button for a type");
    assert!(harness.query_by_label("Volts").is_some(), "its cell, a label");
    assert!(grid_asked(&harness).iter().all(|(names, _)| !names.iter().any(|name| name == "Volts")), "a type never asked");
}

/// A newer version (ide.md 2, #331, #1289): what the app found, given here as GitHub would make it found, shows a button beside
/// the version in the top bar and opens nothing; a click opens the dialog, whose `Skip this version` keeps the version
/// in `updates.skipped`, so that its button goes and that of a newer one comes; `Help > Check for updates` asks the app
/// and always answers in the dialog, and a release found again by hand is no longer skipped.
#[test]
fn a_newer_version_shows_a_button_whose_dialog_skips_it() {
    use labcraft_ide::updates::{Found, Release};
    let release = |version: &str| Release {
        version: version.to_owned(),
        notes: "What changed.".to_owned(),
        page: format!("https://github.com/corail-labs/labcraft/releases/tag/v{version}"),
        installs: false,
    };
    // The name of the button, as the readers of the screen hear it.
    let offered = |version: &str| format!("Update to {version}");
    let mut harness = harness(fake());
    harness.state_mut().ide.set_checks_updates(true);
    steps(&mut harness, 2);
    assert!(harness.query_by_label(labcraft_ide::VERSION).is_some());
    assert!(harness.query_by_label_contains("Update to").is_none(), "no button with no newer version");
    harness.state_mut().ide.update_found(Found::Newer(release("9.1.0")), false);
    steps(&mut harness, 2);
    assert!(harness.query_by_label("LabCraft 9.1.0 is out").is_none(), "nothing opens by itself");
    harness.get_by_label(&offered("9.1.0")).click();
    steps(&mut harness, 2);
    assert!(harness.query_by_label("LabCraft 9.1.0 is out").is_some());
    assert!(harness.query_by_label("What changed.").is_some(), "the notes of the release");
    shot(&mut harness, "update-dialog");
    harness.key_press(Key::Escape);
    steps(&mut harness, 2);
    assert!(harness.query_by_label("LabCraft 9.1.0 is out").is_none(), "Escape closes it");
    harness.get_by_label(&offered("9.1.0")).click();
    steps(&mut harness, 2);
    harness.get_by_label("Open the release page").click();
    steps(&mut harness, 2);
    assert_eq!(harness.state().outward, [Outward::OpenLink("https://github.com/corail-labs/labcraft/releases/tag/v9.1.0".to_owned())]);
    harness.get_by_label("Skip this version").click();
    steps(&mut harness, 4);
    assert!(harness.query_by_label("LabCraft 9.1.0 is out").is_none(), "the dialog closes");
    assert_eq!(harness.state().ide.prefs().settings.get("updates.skipped"), Some(&json!("9.1.0")));
    assert!(harness.query_by_label(&offered("9.1.0")).is_none(), "a version skipped has no button");
    harness.state_mut().ide.update_found(Found::Newer(release("9.1.0")), false);
    steps(&mut harness, 2);
    assert!(harness.query_by_label(&offered("9.1.0")).is_none(), "nor at the next day's check");
    harness.state_mut().ide.update_found(Found::Newer(release("9.2.0")), false);
    steps(&mut harness, 2);
    assert!(harness.query_by_label(&offered("9.2.0")).is_some(), "a newer one shows");
    // `Help > Check for updates`: the app is asked, and the dialog waits for its answer.
    harness.state_mut().outward.clear();
    harness.state_mut().ide.ask("ide.check_updates");
    steps(&mut harness, 2);
    assert_eq!(harness.state().outward, [Outward::CheckUpdates]);
    assert!(harness.query_by_label("Checking…").is_some());
    harness.state_mut().ide.update_found(Found::UpToDate, true);
    steps(&mut harness, 2);
    assert!(harness.query_by_label(&format!("LabCraft {} is up to date.", labcraft_ide::VERSION)).is_some());
    assert!(harness.query_by_label(&offered("9.2.0")).is_none(), "up to date: no button");
    harness.get_by_label("Close").click();
    steps(&mut harness, 2);
    harness.state_mut().ide.ask("ide.check_updates");
    steps(&mut harness, 2);
    harness.state_mut().ide.update_found(Found::Failed(kit_i18n::says!("couldn't reach GitHub (dns failed)")), true);
    steps(&mut harness, 2);
    assert!(harness.query_by_label("The check failed: couldn't reach GitHub (dns failed).").is_some(), "a failure asked for is said");
    harness.get_by_label("Close").click();
    steps(&mut harness, 2);
    // The release skipped, found again by hand: shown, and no longer skipped.
    harness.state_mut().ide.ask("ide.check_updates");
    steps(&mut harness, 2);
    harness.state_mut().ide.update_found(Found::Newer(release("9.1.0")), true);
    steps(&mut harness, 4);
    assert!(harness.query_by_label("LabCraft 9.1.0 is out").is_some());
    assert_eq!(harness.state().ide.prefs().settings.get("updates.skipped"), None);
    harness.get_by_label("Remind me later").click();
    steps(&mut harness, 2);
    assert!(harness.query_by_label(&offered("9.1.0")).is_none(), "put off until the next check");
    harness.state_mut().ide.update_found(Found::Newer(release("9.1.0")), false);
    steps(&mut harness, 2);
    assert!(harness.query_by_label(&offered("9.1.0")).is_some(), "the next day's check shows it again");
    shot(&mut harness, "update-button");
}

/// `Install now` (ide.md 2; decisions of the owner, 2026-12-12): only for a release that this copy installs; it says
/// first what closing stops, then asks the app for the download, shows its progress, and says why it stopped, with
/// `Try again` and the release page; `Cancel` while it downloads asks the app to stop it.
#[test]
fn install_now_says_what_it_stops_then_asks_the_app_for_the_download() {
    use labcraft_ide::updates::{Found, Release};
    let release = |installs: bool| Release {
        version: "9.1.0".to_owned(),
        notes: "What changed.".to_owned(),
        page: "https://github.com/corail-labs/labcraft/releases/tag/v9.1.0".to_owned(),
        installs,
    };
    let mut harness = harness(fake());
    harness.state_mut().ide.set_checks_updates(true);
    harness.state_mut().ide.update_found(Found::Newer(release(false)), false);
    steps(&mut harness, 2);
    harness.get_by_label("Update to 9.1.0").click();
    steps(&mut harness, 2);
    assert!(harness.query_by_label("Install now").is_none(), "a copy that the MSI did not install updates by hand");
    harness.get_by_label("Remind me later").click();
    steps(&mut harness, 2);
    harness.state_mut().ide.update_found(Found::Newer(release(true)), false);
    steps(&mut harness, 2);
    harness.get_by_label("Update to 9.1.0").click();
    steps(&mut harness, 2);
    harness.get_by_label("Install now").click();
    steps(&mut harness, 2);
    assert!(harness.query_by_label("Install LabCraft 9.1.0").is_some());
    assert!(harness.query_by_label_contains("will not open again by itself").is_some(), "an app that does not open again says so");
    harness.state_mut().ide.set_opens_after_update(true);
    steps(&mut harness, 2);
    assert!(harness.query_by_label_contains("LabCraft opens again where you were").is_some());
    assert!(harness.state().outward.is_empty(), "nothing before the answer");
    harness.get_by_label("Cancel").click();
    steps(&mut harness, 2);
    assert!(harness.query_by_label("LabCraft 9.1.0 is out").is_some(), "Cancel keeps everything");
    harness.get_by_label("Install now").click();
    steps(&mut harness, 2);
    harness.get_by_label("Cancel").focus();
    steps(&mut harness, 2);
    harness.key_press(egui::Key::Tab);
    steps(&mut harness, 2);
    assert!(harness.get_by_label("Install and close LabCraft").is_focused(), "Tab goes from left to right");
    harness.get_by_label("Install and close LabCraft").click();
    steps(&mut harness, 2);
    assert_eq!(harness.state().outward, [Outward::InstallUpdate("9.1.0".to_owned())]);
    harness.state_mut().ide.update_downloading(10_500_000, Some(21_000_000));
    steps(&mut harness, 2);
    assert!(harness.query_by_label_contains("10.5 of 21.0 MB").is_some(), "its progress");
    shot(&mut harness, "update-installing");
    harness.get_by_label("Cancel").click();
    steps(&mut harness, 2);
    assert_eq!(harness.state().outward.last(), Some(&Outward::CancelUpdate));
    harness.get_by_label("Install now").click();
    steps(&mut harness, 2);
    harness.get_by_label("Install and close LabCraft").click();
    steps(&mut harness, 2);
    harness.state_mut().ide.update_starting();
    steps(&mut harness, 2);
    assert!(harness.query_by_label("Starting the Windows Installer…").is_some());
    assert!(harness.query_by_label("Cancel").is_none(), "too late to cancel");
    let asked = harness.state().outward.len();
    harness.key_press(egui::Key::Escape);
    steps(&mut harness, 2);
    assert!(harness.query_by_label("Starting the Windows Installer…").is_some(), "Escape leaves it");
    assert_eq!(harness.state().outward.len(), asked);
    harness.state_mut().ide.update_failed(kit_i18n::says!("the download does not match its published SHA-256"));
    steps(&mut harness, 2);
    assert!(harness.query_by_label("The update stopped: the download does not match its published SHA-256.").is_some());
    harness.get_by_label("Close").focus();
    steps(&mut harness, 2);
    for next in ["Open the release page", "Try again"] {
        harness.key_press(egui::Key::Tab);
        steps(&mut harness, 2);
        assert!(harness.get_by_label(next).is_focused(), "Tab goes from left to right: {next}");
    }
    shot(&mut harness, "update-stopped");
    harness.state_mut().outward.clear();
    harness.get_by_label("Try again").click();
    steps(&mut harness, 2);
    assert!(harness.state().outward.is_empty(), "it says what closing stops, and asks, once more");
    harness.get_by_label("Install and close LabCraft").click();
    steps(&mut harness, 2);
    assert_eq!(harness.state().outward, [Outward::InstallUpdate("9.1.0".to_owned())]);
    harness.state_mut().ide.update_failed(kit_i18n::says!("the connection was lost"));
    steps(&mut harness, 2);
    harness.state_mut().outward.clear();
    harness.get_by_label("Open the release page").click();
    steps(&mut harness, 2);
    assert_eq!(harness.state().outward, [Outward::OpenLink("https://github.com/corail-labs/labcraft/releases/tag/v9.1.0".to_owned())]);
}

/// The web page always serves the latest (ide.md 2): `Check for updates` asked all the same says why, and asks nothing.
#[test]
fn a_window_that_does_not_check_says_so_when_asked_to() {
    let mut harness = harness(fake());
    harness.state_mut().ide.ask("ide.check_updates");
    steps(&mut harness, 2);
    assert!(harness.state().outward.is_empty());
    assert!(harness.query_by_label_contains("it always serves the latest").is_some());
}

#[path = "window/add_input.rs"]
mod add_input;
#[path = "window/areas.rs"]
mod areas;
#[path = "window/arms.rs"]
mod arms;
#[path = "window/asking.rs"]
mod asking;
#[path = "window/back_forward.rs"]
mod back_forward;
#[path = "window/bars.rs"]
mod bars;
#[path = "window/behind_question.rs"]
mod behind_question;
#[path = "window/branches.rs"]
mod branches;
#[path = "window/called.rs"]
mod called;
#[path = "window/canvas_menus.rs"]
mod canvas_menus;
#[cfg(feature = "native-windows")]
#[path = "window/column.rs"]
mod column;
#[path = "window/constants.rs"]
mod constants;
#[path = "window/constructions.rs"]
mod constructions;
#[path = "window/descriptions.rs"]
mod descriptions;
#[cfg(feature = "native-windows")]
#[path = "window/detached.rs"]
mod detached;
#[path = "window/dialogs.rs"]
mod dialogs;
#[path = "window/discs.rs"]
mod discs;
#[path = "window/edited_preview.rs"]
mod edited_preview;
#[path = "window/empty_panel.rs"]
mod empty_panel;
#[path = "window/entering.rs"]
mod entering;
#[path = "window/export.rs"]
mod export;
#[path = "window/fields.rs"]
mod fields;
#[path = "window/find.rs"]
mod find;
#[path = "window/help.rs"]
mod help;
#[path = "window/help_pages.rs"]
mod help_pages;
#[path = "window/in_its_box.rs"]
mod in_its_box;
#[path = "window/inspector.rs"]
mod inspector;
#[path = "window/inward.rs"]
mod inward;
#[path = "window/kinds.rs"]
mod kinds;
#[path = "window/language.rs"]
mod language;
#[path = "window/libraries.rs"]
mod libraries;
#[path = "window/linked_libraries.rs"]
mod linked_libraries;
#[path = "window/lit.rs"]
mod lit;
#[path = "window/locked.rs"]
mod locked;
#[path = "window/menus.rs"]
mod menus;
#[path = "window/messages.rs"]
mod messages;
#[path = "window/moving.rs"]
mod moving;
#[path = "window/open.rs"]
mod open;
#[path = "window/panel_terminals.rs"]
mod panel_terminals;
#[path = "window/planned.rs"]
mod planned;
#[path = "window/problem_lines.rs"]
mod problem_lines;
#[path = "window/project_lines.rs"]
mod project_lines;
#[path = "window/project_menu.rs"]
mod project_menu;
#[path = "window/reopen.rs"]
mod reopen;
#[path = "window/report.rs"]
mod report;
#[path = "window/right_click_node.rs"]
mod right_click_node;
#[path = "window/right_edge.rs"]
mod right_edge;
#[path = "window/run_refused.rs"]
mod run_refused;
#[path = "window/save.rs"]
mod save;
#[path = "window/search.rs"]
mod search;
#[path = "window/settings.rs"]
mod settings;
#[cfg(feature = "native-windows")]
#[path = "window/settings_window.rs"]
mod settings_window;
#[cfg(feature = "native-windows")]
#[path = "window/sides.rs"]
mod sides;
#[path = "window/sliding_function.rs"]
mod sliding_function;
#[path = "window/sliding_notch.rs"]
mod sliding_notch;
#[path = "window/start_page.rs"]
mod start_page;
#[path = "window/structures.rs"]
mod structures;
#[path = "window/theme.rs"]
mod theme;
#[path = "window/to_the_edge.rs"]
mod to_the_edge;
#[path = "window/toolbar.rs"]
mod toolbar;
#[path = "window/translated.rs"]
mod translated;
#[path = "window/type_names.rs"]
mod type_names;
#[path = "window/types.rs"]
mod types;
#[path = "window/units.rs"]
mod units;
#[path = "window/view_menus.rs"]
mod view_menus;
#[path = "window/where_constants_go.rs"]
mod where_constants_go;
#[path = "window/widths.rs"]
mod widths;
#[path = "window/wires.rs"]
mod wires;
#[path = "window/zoom.rs"]
mod zoom;

/// Scenario 4 of 0.10.0, point 6: `Palette` gives a private function while a function of its library is shown, and not for a function
/// outside it (ide.md 4).
#[test]
fn the_palette_gives_a_private_function_to_its_library_alone() {
    let files = [("/p/lab/cell.lcf", CELL), ("/p/lab/wide.lcf", WIDE), ("/p/lab/labcraft.toml", "private = [\"cell\"]\n")];
    let mut harness = harness(fake_with(&files));
    steps(&mut harness, 4);
    palette_search(&mut harness, "lab");
    let cells = |harness: &Harness<'_, State>| ["lab.cell", "lab.wide"].map(|call| palette_cell(harness, call).is_some());
    assert_eq!(cells(&harness), [false, true], "`main` is shown");
    shot(&mut harness, "palette-private-outside");
    run_in_palette(&mut harness, "view.show_function {\"function\": \"lab.wide\"}");
    steps(&mut harness, 6);
    assert_eq!(cells(&harness), [true, true], "`lab.wide` is shown");
    shot(&mut harness, "palette-private-inside");
    run_in_palette(&mut harness, "view.show_function {\"function\": \"main\"}");
    steps(&mut harness, 6);
    assert_eq!(cells(&harness), [false, true], "`main` again");
}
