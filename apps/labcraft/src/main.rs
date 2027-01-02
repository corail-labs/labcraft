//! `labcraft`, the desktop IDE (`docs/architecture.md`, 12.9; `docs/ide.md`; `docs/cli.md`, section 8): the window of
//! `ide` on eframe, the session of the project on a thread of its own, the disk, the dialogs, the projects opened
//! last. One project per window: a project opened from a window that shows one opens in a window of its own.
//! On Windows it is a program of the window: started outside a terminal it opens no console (#662).
#![cfg_attr(windows, windows_subsystem = "windows")]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable,
    clippy::indexing_slicing,
    clippy::string_slice
)]
#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use craft_dialogs::{Answer, Dialogs, FileDialog};
use craft_settings::{LoadReport, Location, MergeRule, OpenOptions, Settings, SettingsStore};
use craft_ui_contract::fonts::{Family, FontRef, I18nScripts, SystemFonts, UiFonts};
use egui::FontData;
use kit_i18n::{Said, says, tl};
use kit_shell::start::Recent;
use labcraft::agents::{Agents, Channel};
use labcraft::args::{self, Asked, Options};
use labcraft::examples;
use labcraft::frames::{self, Frames};
use labcraft::install::{self, Installer, Step};
use labcraft::reopen;
use labcraft::send::Sender;
use labcraft::session::{self, Handle, Opening};
use labcraft::target;
use labcraft::updates::Checker;
use labcraft_diagram::style;
use labcraft_editor::Canvas;
use labcraft_engine::settings as keyed;
use labcraft_engine::view::export::Export;
use labcraft_engine::workspace::Held;
use labcraft_ide::catalog::{FOLDERS, Folder};
use labcraft_ide::{FolderFor, Host, Ide, Lasting, LeftOpen, Notice, Outward, Reply, StartList};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

/// Exit code of wrong usage, as for `labcraft-cli` (`docs/cli.md`, section 1).
const WRONG_USAGE: u8 = 2;

/// Exit code of a bug that closed the window: that of a Rust program that panics (`docs/cli.md`, section 8).
const PANICKED: u8 = 101;

/// The panic that stopped the program (#701): the first of the main thread, where the window turns. Those of the other
/// threads, which the session and the agents catch, never reach it.
static WINDOW_PANIC: OnceLock<String> = OnceLock::new();

/// How long `labcraft FILE` waits for a window that is opening its project *(proposed)* (cli.md 8), and how often it looks.
const OPENING_WAIT: Duration = Duration::from_secs(30);
const OPENING_LOOK: Duration = Duration::from_millis(50);

/// At most this many recent projects on the start page *(proposed)* (ide.md 10).
const MAX_RECENT: usize = 12;

/// Inter 4.1 Regular, the face of the panels (architecture 11.5; `ATTRIBUTION.md`).
static INTER: &[u8] = include_bytes!("../../../assets/fonts/Inter-Regular.ttf");

/// The settings of the user, on disk: what the window keeps, and the projects opened last. The keys of commands.md 9.7
/// are in `settings.toml` beside it (`labcraft_cli::user_settings`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Prefs {
    window: labcraft_ide::Prefs,
    /// The folders of the projects opened last, the newest first.
    recent: Vec<String>,
    /// What each of them had open, by its folder as `recent` writes it (ide.md 3).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    projects: BTreeMap<String, LeftOpen>,
    /// The preferences of the viewer of M0v, read once into the keys. craft-settings keeps in the file the keys that the
    /// app no longer writes, so they stay there: `viewer_taken` says they were read, and they are never read again.
    #[serde(skip_serializing_if = "Option::is_none")]
    theme: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    standard_everywhere: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reduced_motion: Option<bool>,
    viewer_taken: bool,
}

impl Settings for Prefs {
    const APP_ID: &'static str = "labcraft";
    const SCHEMA_VERSION: u32 = 1;

    /// Two windows of LabCraft, each on its project, keep both among the recent ones, which alone keep what they had
    /// open; what a project had open is that of one window, never a mix of two.
    fn merge_rule(path: &[&str]) -> MergeRule {
        match path {
            ["recent"] => MergeRule::Recent { cap: MAX_RECENT, key: |folder| folder.as_str().map(str::to_owned) },
            ["projects", _] => MergeRule::Whole,
            _ => MergeRule::ByKey,
        }
    }
}

impl Prefs {
    /// A project opened: the newest of the recent ones, which alone keep what they had open.
    fn opened(&mut self, folder: String) {
        self.recent.retain(|recent| *recent != folder);
        self.recent.insert(0, folder);
        self.recent.truncate(MAX_RECENT);
        let recent = &self.recent;
        self.projects.retain(|folder, _| recent.contains(folder));
    }

    /// The preferences of the viewer of M0v go into `keys`, once; whether there is anything to write. When the window
    /// kept settings already, as keys or as the fields of an earlier LabCraft, they are the newer ones, and win.
    fn take_those_of_the_viewer(&mut self, keys: &mut Map<String, Value>) -> bool {
        if self.viewer_taken {
            return false;
        }
        self.viewer_taken = true;
        if !keys.is_empty() || self.window.fields != labcraft_ide::Fields::default() {
            return true;
        }
        if let Some(theme) = self.theme.take() {
            keys.insert(keyed::THEME.to_owned(), json!(if theme == "dark" { "dark" } else { "light" }));
        }
        if let Some(on) = self.standard_everywhere.take() {
            keys.insert(keyed::STANDARD_EVERYWHERE.to_owned(), json!(on));
        }
        if let Some(on) = self.reduced_motion.take() {
            keys.insert(keyed::REDUCED_MOTION.to_owned(), json!(on));
        }
        true
    }
}

/// What the window lost with the `config.toml` of [`Prefs`] when it opened, said once (ide.md 2). The folder comes last: the
/// status bar cuts the end of a long line.
fn lost_at_opening(report: &LoadReport) -> Option<Said> {
    if let Some((name, folder)) = report.broken_moved_to.as_deref().and_then(|moved| moved.file_name().zip(moved.parent())) {
        return Some(says!(
            "`{name}` holds your old layout and recent projects: the file did not read as TOML, and was moved aside in `{folder}`",
            name = name.display().to_string(),
            folder = folder.display(),
        ));
    }
    let keys: Vec<String> = report.section_errors.iter().map(|error| format!("`{}`", error.section)).collect();
    let folder = report.dir.as_deref().filter(|_| !keys.is_empty())?;
    let file = folder.join(craft_settings::store::CONFIG_FILE);
    Some(says!("Not read, so back to the default: {keys}, in `{file}`", keys = keys.join(", "), file = file.display()))
}

/// Why this window will not write its `config.toml`, as long as it is open (ide.md 2).
fn not_kept(report: &LoadReport) -> Option<Notice> {
    let (why, folder) = (report.read_only.as_ref()?, report.dir.as_deref()?);
    let why = why.to_string();
    Some(says!("The layout of the window and the recent projects are not kept in `{folder}`: {why}", folder = folder.display(), why).into())
}

/// Takes from the settings file what it says now that the project of `folder` had open: another LabCraft may have written
/// it since this one read the file.
fn read_left_open(prefs: &mut SettingsStore<Prefs>, folder: &str) {
    let Some(dir) = prefs.dir() else { return };
    let (on_disk, _) = SettingsStore::<Prefs>::read(&OpenOptions::new(Location::Dir(dir.to_owned())));
    if let Some(left) = on_disk.projects.get(folder).cloned() {
        prefs.update_loaded(|prefs| {
            prefs.projects.insert(folder.to_owned(), left);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Location, MAX_RECENT, PANICKED, Prefs, SettingsStore, bug_said, comes_back, ended, keyed, lost_at_opening, not_kept, read_left_open,
    };
    use labcraft_engine::view::{OpenTab, OpenTabs, Opened, ViewKind};
    use labcraft_ide::{LeftOpen, Place, Sides, WindowPlace};
    use serde_json::{Map, json};
    use std::process::ExitCode;

    /// What the window says when it opens on `config`, the text of its `config.toml`: what it lost, and why it will not write
    /// the file. What differs at each run has a fixed name: `DIR` for the folder, `FILE` for its `config.toml`, `MOVED` for the
    /// name of a file moved aside.
    fn said_on(name: &str, config: &str) -> (Option<String>, Option<String>) {
        let folder = std::env::temp_dir().join(format!("labcraft-config-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("config.toml"), config).unwrap();
        let (_, report) = SettingsStore::<Prefs>::open(Location::Dir(folder.clone()));
        let moved = report.broken_moved_to.as_ref().map(|moved| moved.file_name().unwrap().display().to_string());
        let there = moved.as_ref().is_none_or(|moved| std::fs::read_to_string(folder.join(moved)).unwrap() == config);
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(there, "the file named holds the text");
        let plain = |text: String| {
            let text = moved.as_ref().map_or(text.clone(), |moved| text.replace(moved, "MOVED"));
            text.replace(&folder.join("config.toml").display().to_string(), "FILE").replace(&folder.display().to_string(), "DIR")
        };
        (lost_at_opening(&report).map(|said| plain(said.english())), not_kept(&report).map(|notice| plain(notice.text.english())))
    }

    /// #1010: a `config.toml` that does not read is moved aside, and the window says where.
    #[test]
    fn a_damaged_file_of_the_window_is_said_with_its_new_name() {
        let said = "`MOVED` holds your old layout and recent projects: the file did not read as TOML, and was moved aside in `DIR`";
        assert_eq!(said_on("damaged", "[window"), (Some(said.to_owned()), None));
    }

    /// #1010: the values that do not read are named, and only they.
    #[test]
    fn the_values_of_the_window_back_to_their_defaults_are_named() {
        let said = "Not read, so back to the default: `recent`, `viewer_taken`, in `FILE`";
        assert_eq!(said_on("values", "schema_version = 1\nrecent = 3\nviewer_taken = \"no\"\n"), (Some(said.to_owned()), None));
        assert_eq!(said_on("sound", "schema_version = 1\nrecent = [\"/p\"]\nviewer_taken = true\n"), (None, None));
    }

    /// #1010: a file that the window will not write, here that of a later version, is a problem that lasts.
    #[test]
    fn a_file_that_the_window_will_not_write_says_why() {
        let said =
            "The layout of the window and the recent projects are not kept in `DIR`: config.toml has schema version 99, newer than this build's 1";
        assert_eq!(said_on("later", "schema_version = 99\nrecent = [\"/p\"]\n"), (None, Some(said.to_owned())));
    }

    /// What a project had open with one tab of `name`, split, and a window of the same name.
    fn left_with(name: &str) -> LeftOpen {
        let tab = Opened::Function(name.to_owned());
        let how = OpenTab { tab: tab.clone(), view: Some(ViewKind::Diagram), split: Some(ViewKind::Text), divider: Some(0.3) };
        let window = OpenTab { tab: Opened::Type("Volts.lct".to_owned()), view: Some(ViewKind::Text), split: None, divider: None };
        let sides = Some(Sides { palette: true, inspector: false });
        LeftOpen {
            open: OpenTabs { tabs: vec![how], windows: vec![window.clone()], shown: Some(tab) },
            places: vec![WindowPlace { tab: window.tab, place: Place { rect: [10.0, 20.0, 500.0, 400.0], placement: None }, sides }],
            zooms: [(name.to_owned(), 0.8)].into_iter().collect(),
        }
    }

    fn scratch(name: &str) -> std::path::PathBuf {
        let folder = std::env::temp_dir().join(format!("labcraft-config-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    /// ide.md 3: each project keeps its own, and two windows of LabCraft, each on its project, lose nothing of the other.
    #[test]
    fn each_project_keeps_what_it_had_open() {
        let folder = scratch("projects");
        let open = || SettingsStore::<Prefs>::open(Location::Dir(folder.clone())).0;
        let (mut one, mut two) = (open(), open());
        for (store, project) in [(&mut one, "/one"), (&mut two, r"D:\two")] {
            store.update(|prefs| {
                prefs.opened(project.to_owned());
                prefs.projects.insert(project.to_owned(), left_with("main"));
            });
            store.flush().unwrap();
        }
        // The first one writes again, a tab later.
        one.update(|prefs| {
            prefs.projects.insert("/one".to_owned(), left_with("helper"));
        });
        one.flush().unwrap();
        let (read, report) = SettingsStore::<Prefs>::open(Location::Dir(folder.clone()));
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(report.section_errors.is_empty(), "{:?}", report.section_errors);
        let projects = &read.get().projects;
        assert_eq!(projects.get("/one"), Some(&left_with("helper")));
        assert_eq!(projects.get(r"D:\two"), Some(&left_with("main")));
        // Each is still among the recent ones: a project that the first one opens next drops neither.
        assert!(read.get().recent.contains(&"/one".to_owned()) && read.get().recent.contains(&r"D:\two".to_owned()));
    }

    /// A window on its start page since before another LabCraft wrote a project reads what that one kept.
    #[test]
    fn a_project_opens_on_what_another_window_kept_since() {
        let folder = scratch("since");
        let open = || SettingsStore::<Prefs>::open(Location::Dir(folder.clone())).0;
        let (mut waiting, mut other) = (open(), open());
        other.update(|prefs| {
            prefs.opened("/p".to_owned());
            prefs.projects.insert("/p".to_owned(), left_with("helper"));
        });
        other.flush().unwrap();
        read_left_open(&mut waiting, "/p");
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(waiting.get().projects.get("/p"), Some(&left_with("helper")));
        assert!(!waiting.is_dirty(), "it is read, not to be written");
    }

    /// A project that is no longer among the recent ones loses what it had open, in the file too.
    #[test]
    fn only_the_recent_projects_keep_what_they_had_open() {
        let folder = scratch("recent");
        let open = || SettingsStore::<Prefs>::open(Location::Dir(folder.clone())).0;
        let mut store = open();
        for at in 0..=MAX_RECENT {
            store.update(|prefs| {
                prefs.opened(format!("/{at}"));
                prefs.projects.insert(format!("/{at}"), left_with("main"));
            });
            store.flush().unwrap();
        }
        let read = open();
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(read.get().projects.len(), MAX_RECENT);
        assert!(!read.get().projects.contains_key("/0"));
    }

    /// What does not read of one project is left out, said as the other values that do not read; the rest stays.
    #[test]
    fn damaged_tabs_of_a_project_leave_the_other_settings() {
        let folder = scratch("damaged-tabs");
        let config = "schema_version = 1\nrecent = [\"/p\", \"/q\"]\nviewer_taken = true\n\n[projects.\"/p\"]\nzooms = 3\n\n[projects.\"/q\".zooms]\nmain = 0.5\n";
        std::fs::write(folder.join("config.toml"), config).unwrap();
        let (read, report) = SettingsStore::<Prefs>::open(Location::Dir(folder.clone()));
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(report.section_errors.len(), 1, "{:?}", report.section_errors);
        assert_eq!(read.get().recent, ["/p", "/q"]);
        assert_eq!(read.get().projects.get("/p"), None);
        assert_eq!(read.get().projects.get("/q").and_then(|left| left.zooms.get("main")), Some(&0.5));
    }

    #[test]
    fn a_window_comes_back_once_each_time_it_takes_the_focus() {
        let mut had = true;
        let frames = [true, false, false, true, true, false, true];
        assert_eq!(frames.map(|focused| comes_back(&mut had, focused)), [false, false, false, true, false, false, true]);
    }

    /// #701: the box of a bug that stopped the program says what the panic said and where to report it, the issues of
    /// the repository.
    #[test]
    fn a_bug_says_what_it_was_and_where_to_report_it() {
        let said = bug_said("panicked at apps/labcraft/src/main.rs:12:5:\nhalf drawn");
        assert!(said.contains("panicked at apps/labcraft/src/main.rs:12:5:\nhalf drawn"), "{said}");
        assert!(said.contains("https://github.com/corail-labs/labcraft/issues"), "{said}");
    }

    /// #701 and #662: a panic that stopped the program, stderr piped as in a test, a script or the CI, exits with 101
    /// and opens no box: one would wait here for a click that never comes.
    #[test]
    fn a_bug_with_stderr_piped_exits_101_without_a_box() {
        assert_eq!(ended(Err(Box::new("half drawn"))), ExitCode::from(PANICKED));
        assert_eq!(PANICKED, 101);
    }

    /// craft-settings keeps the keys of the viewer of M0v in the file: read once, then never again, and never over the
    /// settings that the window kept.
    #[test]
    fn the_settings_of_the_viewer_are_read_once_and_never_over_those_of_the_window() {
        let mut first = Prefs { theme: Some("dark".to_owned()), ..Prefs::default() };
        let mut keys = Map::new();
        assert!(first.take_those_of_the_viewer(&mut keys));
        assert_eq!(keys.get(keyed::THEME), Some(&json!("dark")));
        assert!(first.viewer_taken);
        // The user turns the dark theme off; the file still has `theme = "dark"`.
        keys.remove(keyed::THEME);
        first.theme = Some("dark".to_owned());
        assert!(!first.take_those_of_the_viewer(&mut keys));
        assert!(keys.is_empty());
        // A file of an earlier LabCraft: the window kept its settings as fields, and the key of the viewer stayed.
        let mut kept = Prefs { theme: Some("dark".to_owned()), ..Prefs::default() };
        kept.window.fields.preview_tabs = Some(false);
        assert!(kept.take_those_of_the_viewer(&mut keys));
        assert!(keys.is_empty() && kept.viewer_taken);
    }
}

/// The value of `appearance.theme` for a theme.
fn theme_name(theme: labcraft_diagram::Theme) -> &'static str {
    if theme == labcraft_diagram::Theme::Dark { "dark" } else { "light" }
}

fn main() -> ExitCode {
    // A bug caught in the session is the `internal` error of its command (commands.md 3); a bug of the window, or one
    // before it opens, is printed, and said in a box when stderr goes nowhere ([`ended`]).
    labcraft_cli::fmt::keep_panics_and_print_them();
    keep_the_panic_of_the_window();
    // A bug of the window comes back here once its loop has ended (winit resumes the panic of its callback): the box
    // opens here rather than in the hook, where the loop of a dying window would turn under it (cli.md 8, #701).
    ended(std::panic::catch_unwind(open))
}

/// Opens what the command line asks for (cli.md 8): its usage, its version, a project in its window or in the window
/// that already shows it.
fn open() -> ExitCode {
    let asked = match args::parse(std::env::args_os().skip(1)) {
        Ok(asked) => asked,
        Err(message) => return wrong_usage(&message),
    };
    let mut options = match asked {
        Asked::Help => {
            let _ = write!(std::io::stdout(), "{}", args::USAGE);
            return ExitCode::SUCCESS;
        }
        Asked::Version => {
            let _ = writeln!(std::io::stdout(), "labcraft {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        Asked::Finish(finish) => return if reopen::finish(&finish) { ExitCode::SUCCESS } else { ExitCode::FAILURE },
        Asked::Open(options) => options,
    };
    // A file opens its project, and shows it (cli.md 8).
    if let Some(path) = options.folder.take() {
        match target::resolve(&path) {
            Ok(target) => {
                // Whole, however it was typed: what a project had open is kept under its folder, and found again from any folder.
                options.folder = Some(std::path::absolute(&target.folder).unwrap_or(target.folder));
                options.file = target.file;
            }
            Err(message) => return wrong_usage(&message),
        }
    }
    let mut turn = None;
    if let (Some(folder), Some(file)) = (&options.folder, &options.file) {
        turn = wait_for_turn(folder);
        if shown_by_its_window(folder, file) {
            return ExitCode::SUCCESS;
        }
    }
    // Who draws the frame (ide.md 2, "the top bar is the title bar"): the app's bar where the desktop allows it, as VS
    // Code does; `LABCRAFT_TITLEBAR=system` (or `app`) overrides it.
    let backend = craft_host::target::Backend::from_env();
    #[cfg(target_os = "linux")]
    if let Some((library, package)) = missing_library(backend) {
        return cannot_start(&format!(
            "the window needs the library `{library}`, which does not load; on Debian and Ubuntu, the package `{package}` has it"
        ));
    }
    let decision = craft_window::policy::decide_for(craft_window::Prefix::new("LABCRAFT"), backend, craft_window::policy::TitleBarPref::Integrated);
    let viewport =
        egui::ViewportBuilder::default().with_title("LabCraft").with_inner_size([1400.0, 860.0]).with_min_inner_size(labcraft_ide::LEAST_SIZE);
    // The icon of the window and of the taskbar: the filled icon of the logo. A PNG that does not read leaves the default.
    let viewport = match eframe::icon_data::from_png_bytes(include_bytes!("../../../assets/brand/labcraft-256.png")) {
        Ok(icon) => viewport.with_icon(icon),
        Err(_) => viewport,
    };
    // On macOS the system keeps its buttons and frame, and the content reaches under a see-through title bar, so the
    // top bar is the title bar there too.
    let native = eframe::NativeOptions { viewport: craft_window::policy::apply(viewport, &decision.frame), ..eframe::NativeOptions::default() };
    let started = eframe::run_native(
        "labcraft",
        native,
        Box::new(move |creation| {
            // The Craft runtime (craft-framework.md 2.2), then the fonts of the window.
            let ctx = creation.egui_ctx.clone();
            let system = craft_ui_contract::runtime::env::SystemReader::start(move || ctx.request_repaint());
            let shell = craft_host::target::ShellInfo::default().backend(backend).double_click(craft_window::desktop::double_click());
            // The window system lists the monitors connected now, and again after a second: the operator window and a
            // detached tab are placed against them (#638).
            let install = craft_ui_contract::InstallSpec::new(shell, labcraft::monitors::listed(creation))
                .frame(decision)
                .system(system)
                .app_id("labcraft")
                // The links the window opens (a release page, the issue of a panel to come) go to the browser of the system.
                .open_links(craft_platform::open::open_external);
            craft_ui_shell::shell::embed::install(&creation.egui_ctx, install, &fonts())?;
            Ok(Box::new(App::new(&creation.egui_ctx, options, turn)))
        }),
    );
    match started {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => cannot_start(&error.to_string()),
    }
}

/// A window that cannot start (cli.md 8): why, on stderr and on Windows in a message box too, exit 1.
fn cannot_start(why: &str) -> ExitCode {
    let said = format!("labcraft: {why}\n");
    let _ = write!(std::io::stderr(), "{said}");
    tell(&said);
    ExitCode::FAILURE
}

/// The library of the keyboard that the window needs and that does not load, and the package of Debian and Ubuntu that
/// has it (#1124). winit panics without it; this loads it by the same functions, so both find it or neither does.
#[cfg(target_os = "linux")]
fn missing_library(backend: craft_host::target::Backend) -> Option<(&'static str, &'static str)> {
    use craft_host::target::Backend;
    match backend {
        // With no display at all, winit says so.
        Backend::X11 if std::env::var_os("DISPLAY").is_none_or(|display| display.is_empty()) => None,
        Backend::X11 if xkbcommon_dl::x11::xkbcommon_x11_option().is_none() => Some(("libxkbcommon-x11.so.0", "libxkbcommon-x11-0")),
        _ if xkbcommon_dl::xkbcommon_option().is_none() => Some(("libxkbcommon.so.0", "libxkbcommon0")),
        _ => None,
    }
}

/// Whether this process has no stderr: a program of the window on Windows started without a redirect, from the Start
/// menu, a double click or a terminal. Elsewhere, never.
fn stderr_goes_nowhere() -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        std::io::stderr().as_raw_handle().is_null()
    }
    #[cfg(not(windows))]
    false
}

/// How the program ended (cli.md 8): with the code of [`open`], or stopped by a bug, which the hook has printed and
/// which a box says too when stderr goes nowhere.
fn ended(opened: std::thread::Result<ExitCode>) -> ExitCode {
    opened.unwrap_or_else(|_| {
        tell(&bug_said(WINDOW_PANIC.get().map_or("a panic", String::as_str)));
        ExitCode::from(PANICKED)
    })
}

/// Keeps in [`WINDOW_PANIC`] what the first panic of the main thread said, its message and where it happened, but for
/// one that the listing of the monitors recovers; the hook that was there still runs.
fn keep_the_panic_of_the_window() {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if std::thread::current().name() == Some("main") && !labcraft::monitors::listing() {
            let _ = WINDOW_PANIC.set(info.to_string());
        }
        before(info);
    }));
}

/// What the box says of a bug that stopped the program (cli.md 8): what the panic said, its message and where it
/// happened, and where to report it.
fn bug_said(panic: &str) -> String {
    format!("labcraft: LabCraft stopped on a bug.\n{panic}\n\nPlease report it at {}/issues\n", labcraft_ide::catalog::REPOSITORY)
}

/// A wrong usage (cli.md 8): the message and the usage on stderr, and on Windows in a message box too, exit 2.
fn wrong_usage(message: &str) -> ExitCode {
    let said = format!("labcraft: {message}\n{}", args::USAGE);
    let _ = write!(std::io::stderr(), "{said}");
    tell(&said);
    ExitCode::from(WRONG_USAGE)
}

/// What a program of the window would say on a console that it does not have (#662): a native message box, on Windows
/// alone, closed before the process ends. Only when stderr goes nowhere: a redirect, a pipe or a test reads it there,
/// and a box would wait for a click that never comes. Nothing when no box can be shown.
fn tell(said: &str) {
    if !stderr_goes_nowhere() {
        return;
    }
    let (woken, wakes) = std::sync::mpsc::channel();
    let mut dialogs: Dialogs<()> = Dialogs::new(craft_dialogs::Wake::new(move || {
        let _ = woken.send(());
    }));
    let message = craft_dialogs::Message {
        level: craft_dialogs::MessageLevel::Error,
        title: "LabCraft".to_owned(),
        description: said.trim_end().to_owned(),
        buttons: craft_dialogs::MessageButtons::Ok,
    };
    dialogs.ask_message(message, ());
    dialogs.show_pending::<eframe::Frame>(None);
    // Each answer, and a worker that stops without one, wakes it.
    while dialogs.is_open() && wakes.recv().is_ok() {
        let _ = dialogs.take_answers();
    }
}

/// Whether the window that shows the project at `folder` took `file` to show (cli.md 8): one project per window. When
/// no window shows it, or its channel does not answer, this process opens it.
fn shown_by_its_window(folder: &Path, file: &str) -> bool {
    let Ok(root) = std::fs::canonicalize(folder) else { return false };
    labcraft_cli::attach::find(&root).is_some_and(|entry| labcraft_cli::attach::show(&entry, file).is_ok())
}

/// The turn of this process to open the project at `folder` (cli.md 8), none while another process holds it. An error,
/// with no channel or no lock there: the project opens without it.
fn turn_of(folder: &Path) -> Result<Option<Held>, String> {
    let root = std::fs::canonicalize(folder).map_err(|error| error.to_string())?;
    let channel = labcraft_cli::attach::folder().ok_or("there is no channel")?;
    labcraft_cli::attach::turn(&channel, &root)
}

/// As [`turn_of`], once a window that is opening the project is there, or did not open it. None after [`OPENING_WAIT`].
fn wait_for_turn(folder: &Path) -> Option<Held> {
    let mut waited = Duration::ZERO;
    loop {
        let Ok(turn) = turn_of(folder) else { return None };
        if turn.is_some() || waited >= OPENING_WAIT {
            return turn;
        }
        std::thread::sleep(OPENING_LOOK);
        waited = waited.saturating_add(OPENING_LOOK);
    }
}

/// What a dialog was asked for.
enum Ask {
    Open,
    New,
    Example(&'static Folder),
    /// A trace for the window that shows this function (the window that had focus), or for the window of the project.
    Trace(Option<String>),
    /// Where the picture of this function goes.
    Export(String, Export),
    /// The folder of a library (ide.md 4).
    Folder(FolderFor),
}

/// A project being opened: its session started, `view.open` not answered yet.
struct Pending {
    folder: PathBuf,
    /// The file to show in a tab that stays, from the root of the project, its folders joined by `/`.
    file: Option<String>,
    handle: Handle,
    reply: Reply,
    /// Where the copy of the examples is, said once it is open.
    said: Option<Said>,
    /// What the project had open when it was last shown.
    left: Option<LeftOpen>,
    /// Held until the channel is open, so that `labcraft FILE` finds it (cli.md 8).
    turn: Option<Held>,
}

/// A copy of the examples, there now.
struct Copied {
    copy: examples::OwnCopy,
    /// The file it opens on.
    file: Option<String>,
    /// A window shows it already, and was asked to come to the front.
    shown: bool,
}

/// A copy of the examples looked for, or made, off the thread of the window: the documents can be on a slow disk.
struct Copying {
    example: &'static Folder,
    copy: Receiver<Result<Copied, Said>>,
}

struct App {
    ide: Ide,
    options: Options,
    /// The agents attached to the project, and the channel they come by (ide.md 8): before `project`, so that it is
    /// dropped first.
    channel: Option<Channel>,
    /// The channel being opened, off the thread of the window: what it gives once open.
    channel_opening: Option<Receiver<Result<Option<Channel>, Said>>>,
    /// The window shows a question about an agent, whose seconds go down.
    agent_asking: bool,
    /// The session of the project the window shows.
    project: Option<Handle>,
    /// The folder of [`App::project`].
    folder: Option<PathBuf>,
    opening: Option<Pending>,
    prefs: SettingsStore<Prefs>,
    /// What the window lost with its `config.toml`, until it is said.
    lost: Option<Said>,
    /// The keys of the user as `settings.toml` held them when read, then as this window last wrote them: a write
    /// changes only those that differ, and keeps those another process wrote.
    kept: Map<String, Value>,
    /// `settings.toml` does not read, or cannot be written: read again each time a window of LabCraft takes the focus.
    settings_fail: bool,
    /// A window of LabCraft had the focus at the last frame, and the user came back to it since the settings were read.
    focused: bool,
    back: bool,
    dialogs: Dialogs<Ask>,
    start: StartList,
    /// Whether each recent project is still there, looked at off the thread of the window.
    found: Option<Receiver<Vec<bool>>>,
    /// The copy of the examples being looked for or made.
    copying: Option<Copying>,
    /// `Connect an AI agent` (ide.md 8), writing off the thread of the window: its lines, once written.
    connecting: Option<Receiver<Vec<Said>>>,
    /// `LABCRAFT_FRAMES`: the time of each frame, and the motion it is measured over.
    timing: Option<Timing>,
    /// The files that `labcraft FILE` asked to show, taken from the channel, shown by the next `ui` (cli.md 8).
    shows: Vec<String>,
    /// The turn to open the project of the command line, until it is being opened.
    turn: Option<Held>,
    /// The checks for a newer version (ide.md 2).
    updates: Checker,
    /// `Send` of a report, on its way (ide.md 2).
    sender: Sender,
    /// `Install now` on its way: the download of the MSI (ide.md 2).
    installer: Option<Installer>,
    /// A download cancelled, until its thread ends: a new one waits for it.
    cancelled: Option<Installer>,
    /// `msiexec` being started, off the thread of the window: whether it runs, and the window closes.
    handing: Option<Receiver<Result<(), Said>>>,
}

impl App {
    fn new(ctx: &egui::Context, options: Options, turn: Option<Held>) -> App {
        let (mut prefs, report) = SettingsStore::<Prefs>::open(Location::Auto);
        let (mut keys, problem) = labcraft_cli::user_settings::read();
        let mut taken = prefs.get().clone();
        let viewer = taken.take_those_of_the_viewer(&mut keys);
        if viewer {
            prefs.set(taken);
        }
        let mut window = labcraft_ide::Prefs { settings: keys.clone(), ..prefs.get().window.clone() };
        // The fields of an earlier LabCraft, once: written with the keys when the window is saved.
        let fields = window.take_fields();
        let kept = keys;
        // `--theme` is for this window: not kept.
        if let Some(theme) = options.theme {
            window.settings.insert(keyed::THEME.to_owned(), json!(theme_name(theme)));
        }
        let wake = ctx.clone();
        let dialogs = Dialogs::new(craft_dialogs::Wake::new(move || wake.request_repaint()));
        let mut app = App {
            ide: Ide::new(ctx, window),
            options,
            channel: None,
            channel_opening: None,
            agent_asking: false,
            project: None,
            folder: None,
            opening: None,
            prefs,
            lost: lost_at_opening(&report),
            kept,
            settings_fail: false,
            focused: true,
            back: false,
            dialogs,
            start: StartList { recent: Vec::new(), examples: true, problem: None, in_memory: false },
            found: None,
            copying: None,
            connecting: None,
            timing: std::env::var_os(frames::VARIABLE).is_some().then(Timing::new),
            shows: Vec::new(),
            turn,
            updates: Checker::of_the_process(),
            sender: Sender::of_the_process(),
            installer: None,
            cancelled: None,
            handing: None,
        };
        app.ide.follow_system_language();
        app.ide.set_connects_agents(true);
        app.ide.set_reaches_hardware(true);
        app.ide.set_checks_updates(true);
        app.ide.set_sends_reports(app.sender.sends());
        app.ide.set_opens_after_update(!reopen::is_administrator());
        app.ide.set_machine(labcraft_cli::machine::machine());
        app.settings_problem(problem);
        app.ide.set_lasting(Lasting::Window, not_kept(&report));
        if fields || viewer {
            app.save_window();
        }
        app.recent_changed(ctx);
        let said = app.updated();
        if let Some(folder) = app.options.folder.clone() {
            let file = app.options.file.take();
            app.open(ctx, &folder, false, file, said);
        } else {
            app.start.problem = app.lost.take().or(said);
        }
        app
    }

    /// The Windows Installer after which this window opens again did not end with 0 (ide.md 2): why, in the dialog of the
    /// update, or the line to say once the project is open.
    fn updated(&mut self) -> Option<Said> {
        let code = self.options.after_update.take()?;
        match reopen::said(code, env!("CARGO_PKG_VERSION"), &std::env::temp_dir().join(install::FOLDER))? {
            reopen::Said::Line(line) => Some(line),
            reopen::Said::Stopped(why) => {
                self.ide.update_failed(why);
                None
            }
        }
    }

    /// What opens this window again on what it shows, from any folder: the options it was given, and its project.
    fn again(&self) -> Options {
        let whole = |path: &PathBuf| std::path::absolute(path).unwrap_or_else(|_| path.clone());
        let folder = self.folder.as_ref().or(self.opening.as_ref().map(|opening| &opening.folder));
        Options {
            folder: folder.map(whole),
            file: None,
            lib_paths: self.options.lib_paths.iter().map(whole).collect(),
            // Not when the user changed it since.
            theme: self.options.theme.filter(|_| self.theme_given(&self.ide.prefs().settings).is_some()),
            style: self.options.style.as_ref().map(whole),
            after_update: None,
        }
    }

    /// Opens a project, on `file` when it is given: in this window when it shows the start page, in a window of its own
    /// otherwise (ide.md 9). `said` is what the status bar says once it is open.
    fn open(&mut self, ctx: &egui::Context, folder: &Path, new: bool, file: Option<String>, said: Option<Said>) {
        if self.project.is_some() || self.opening.is_some() {
            if new && let Err(error) = session::write_first_function(folder, self.options.lib_paths.clone()) {
                self.ide.say(Said::message(error.message));
                return;
            }
            if let Some(said) = said {
                self.ide.tell(said);
            }
            self.another_window(folder, file.as_deref());
            return;
        }
        read_left_open(&mut self.prefs, &folder.display().to_string());
        // A new project has its one function, whatever was in its folder before.
        let left = self.left_open(folder).filter(|_| !new);
        let opening = Opening {
            folder: folder.to_path_buf(),
            lib_paths: self.options.lib_paths.clone(),
            user_settings: self.ide.prefs().settings,
            style: self.options.style.clone(),
            new,
            function: file.as_deref().and_then(labcraft_ide::function_of_file),
            tabs: left.as_ref().map(|left| left.open.clone()),
            windows: labcraft_ide::opens_windows(ctx),
            gesture_wait: labcraft_engine::gesture::WAIT,
        };
        let wake = ctx.clone();
        let turn = self.turn.take().or_else(|| turn_of(folder).ok().flatten());
        match Handle::spawn(opening, Box::new(move || wake.request_repaint())) {
            Ok((handle, reply)) => {
                self.start.problem = None;
                self.opening = Some(Pending { folder: folder.to_path_buf(), file, handle, reply, said, left, turn });
            }
            Err(error) => self.not_opened(folder, Said::as_it_is(error.to_string())),
        }
    }

    /// What the project of `folder` had open when it was last shown; none for one that is not recent.
    fn left_open(&self, folder: &Path) -> Option<LeftOpen> {
        self.prefs.get().projects.get(&folder.display().to_string()).cloned()
    }

    /// Keeps what the project shown has open, along the work: a crash loses nothing of it.
    fn keep_open(&mut self) {
        let Some((folder, left)) = self.folder.as_ref().zip(self.ide.left_open()) else { return };
        let folder = folder.display().to_string();
        if self.prefs.get().projects.get(&folder) == Some(left) {
            return;
        }
        let left = left.clone();
        self.prefs.update(|prefs| {
            prefs.projects.insert(folder, left);
        });
    }

    /// The start page says why `folder` does not open, and what the window lost at its start, if that is not said yet.
    fn not_opened(&mut self, folder: &Path, why: Said) {
        let why = says!("{folder}: {why}", folder = folder.display(), why);
        self.start.problem = Some(match self.lost.take() {
            Some(lost) => says!("{problem}\n{lost}", problem = why, lost),
            None => why,
        });
    }

    /// The same program, on another folder, or on `file` of it (cli.md 8): one project per window.
    fn another_window(&mut self, folder: &Path, file: Option<&str>) {
        let mut command = match std::env::current_exe() {
            Ok(exe) => std::process::Command::new(exe),
            Err(error) => {
                self.ide.say(says!("a window of its own for {folder}: {error}", folder = folder.display(), error = error.to_string()));
                return;
            }
        };
        let target = file.map_or_else(|| folder.to_path_buf(), |file| folder.join(file));
        command.args(Options { folder: Some(target), theme: None, ..self.options.clone() }.command_line());
        if let Err(error) = command.spawn() {
            self.ide.say(says!("a window of its own for {folder}: {error}", folder = folder.display(), error = error.to_string()));
        }
    }

    /// The project being opened has answered.
    fn opened(&mut self, ctx: &egui::Context) {
        let Some(result) = self.opening.as_ref().and_then(|pending| pending.reply.take()) else { return };
        let Some(pending) = self.opening.take() else { return };
        match result {
            Ok(answer) => {
                let changed = answer.get("changed_libraries").and_then(Value::as_array).into_iter().flatten();
                self.ide.libraries_changed(changed.filter_map(Value::as_str).map(str::to_owned).collect());
                let folder = pending.folder.display().to_string();
                ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!(
                    "{} — LabCraft",
                    pending.folder.file_name().map_or(folder.clone(), |name| name.to_string_lossy().into_owned())
                )));
                self.open_channel(ctx, &pending.folder, &pending.handle, pending.turn);
                let examples = examples::is_copy(&pending.folder);
                self.ide.set_examples(examples);
                // A copy of the examples opened in a window of its own says where it is too: the user looks there. Before the file,
                // which can be refused: that is what they must read.
                let there = FOLDERS.first().filter(|_| examples).map(|example| where_is(example, &pending.folder, false));
                // What the window lost is said only now, and comes before it.
                if let Some(lost) = self.lost.take() {
                    self.ide.say(lost);
                } else if let Some(said) = pending.said.or(there) {
                    self.ide.tell(said);
                }
                // What it had open (ide.md 3): the places of its windows and the zooms; its session has its tabs.
                self.ide.reopen(pending.left.unwrap_or_default());
                // The file of the command line (cli.md 8), or the first of the examples (ide.md 10).
                if let Some(file) = &pending.file {
                    self.ide.open_on(&pending.handle, file);
                }
                self.project = Some(pending.handle);
                self.folder = Some(pending.folder);
                self.prefs.update(|prefs| prefs.opened(folder));
                self.recent_changed(ctx);
            }
            Err(error) => self.not_opened(&pending.folder, Said::message(error.message)),
        }
    }

    /// The files that `labcraft FILE` asked this window to show, by its channel (cli.md 8): the window brought to the
    /// front, even from minimized, where eframe calls `logic` and not `ui`; the system may only make it flash in the task
    /// bar. Each is shown by the next `ui`.
    fn take_shows(&mut self, ctx: &egui::Context) {
        let Some(channel) = &self.channel else { return };
        let asked = channel.agents().take_shows();
        if asked.is_empty() {
            return;
        }
        self.shows.extend(asked);
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        ctx.request_repaint();
    }

    /// The files taken by [`App::take_shows`], shown.
    fn show_asked(&mut self) {
        let Some(project) = &self.project else { return };
        for file in std::mem::take(&mut self.shows) {
            self.ide.show_file(project, &file);
        }
    }

    /// Opens the channel of the agents of the project at `folder` (ide.md 8), off the thread of the window: it waits for
    /// the session, and on Windows for `icacls`. What fails is said, and the window works without it. `turn` is let go
    /// then: the channel is there, or will not be.
    fn open_channel(&mut self, ctx: &egui::Context, folder: &Path, handle: &Handle, turn: Option<Held>) {
        let root = std::fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf());
        let sender = handle.sender();
        let wake = ctx.clone();
        let ai = self.ide.ai_enabled();
        let (opened, receiver) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new().name("labcraft-channel".to_owned()).spawn(move || {
            let repaint = wake.clone();
            let agents = Arc::new(Agents::new(&root, Box::new(move || repaint.request_repaint())));
            // With AI off, no agent is let in, from the first connection on (ide.md 8).
            agents.set_enabled(ai);
            let channel = match session::served(&sender) {
                Some(served) => Channel::open(&root, sender, served, agents),
                None => Err(says!("the session did not answer")),
            };
            drop(turn);
            let _ = opened.send(channel);
            wake.request_repaint();
        });
        match spawned {
            Ok(_) => self.channel_opening = Some(receiver),
            Err(error) => self.no_agent(Said::as_it_is(error.to_string())),
        }
    }

    /// No agent can attach while the project is open: said as long as AI is on (ide.md 8).
    fn no_agent(&mut self, why: Said) {
        self.ide.set_lasting(Lasting::Agents, Some(says!("No AI agent can attach to this window: {why}", why).into()));
    }

    /// The channel once open; the switch of AI, the agents attached and the questions about them to the window, when
    /// they changed or one is shown, and its answers to them, and what the user asked of them from the pill.
    fn ask_about_agents(&mut self) {
        if let Some(opened) = self.channel_opening.as_ref().and_then(|receiver| receiver.try_recv().ok()) {
            self.channel_opening = None;
            match opened {
                Ok(channel) => {
                    self.channel = channel;
                    self.keep_policies();
                }
                Err(why) => self.no_agent(why),
            }
        }
        let Some(channel) = &self.channel else { return };
        let agents = channel.agents();
        let ai = self.ide.ai_enabled();
        agents.set_enabled(ai);
        for asked in self.ide.take_agent_asks() {
            match asked {
                labcraft_ide::agents::Asked::Disconnect(id) => agents.disconnect(id),
                labcraft_ide::agents::Asked::Policy(id, policy) => agents.set_policy(id, policy),
                labcraft_ide::agents::Asked::Consent(question, answer) => {
                    agents.desk().answer(question, answer);
                }
                labcraft_ide::agents::Asked::Project(question, answer) => agents.answer(question, answer),
            }
        }
        self.ide.set_agents(if ai { agents.connected_list() } else { Vec::new() });
        // A Work here to keep, for a client whose agent this window took (ide.md 8).
        for (client, folder) in agents.take_kept_offers() {
            self.ide.keep_project(&client, &folder, agents.project());
        }
        for (id, answer) in self.ide.take_agent_answers() {
            agents.answer(id, answer);
        }
        if let Some(questions) = agents.questions(self.agent_asking) {
            self.agent_asking = !questions.is_empty();
            self.ide.set_agent_questions(questions);
        }
        // What the runs of the agents reach (io.md 4): while one waits, its seconds go down.
        if agents.desk().take_changed() || self.ide.consent_asked() {
            self.ide.set_consent_questions(agents.desk().pending());
        }
    }

    /// The policies the user kept (`ai.policies`), and the projects kept for clients started elsewhere (`ai.projects`), to
    /// the agents.
    fn keep_policies(&self) {
        if let Some(channel) = &self.channel {
            let policies = self.ide.prefs().settings.get(keyed::AI_POLICIES).cloned().unwrap_or_else(|| json!({}));
            channel.agents().keep(policies);
            let projects = self.ide.prefs().settings.get(keyed::AI_PROJECTS).cloned().unwrap_or_else(|| json!({}));
            channel.agents().keep_projects(projects);
        }
    }

    /// The recent projects again, and a look, off the thread of the window, at which are still there.
    fn recent_changed(&mut self, ctx: &egui::Context) {
        let recent = self.prefs.get().recent.clone();
        self.start.recent = recent
            .iter()
            .map(|path| Recent {
                name: Path::new(path).file_name().map_or_else(|| path.clone(), |name| name.to_string_lossy().into_owned()),
                path: path.clone(),
                found: None,
            })
            .collect();
        let (sender, receiver) = std::sync::mpsc::channel();
        let wake = ctx.clone();
        let spawned = std::thread::Builder::new().name("labcraft-recent".to_owned()).spawn(move || {
            let _ = sender.send(recent.iter().map(|path| Path::new(path).is_dir()).collect());
            wake.request_repaint();
        });
        self.found = spawned.ok().map(|_| receiver);
    }

    #[expect(clippy::disallowed_methods, reason = "the desktop app, never built for WASM, where the clock traps")]
    fn outward(&mut self, ctx: &egui::Context, asked: Outward) {
        match asked {
            // A folder given (the form of the palette) is taken as the dialog would give it.
            Outward::NewProject(Some(folder)) => self.answered(ctx, Ask::New, Answer::Paths(vec![PathBuf::from(folder)])),
            Outward::OpenFolder(Some(folder)) => self.answered(ctx, Ask::Open, Answer::Paths(vec![PathBuf::from(folder)])),
            Outward::NewProject(None) => self.dialogs.ask(FileDialog::folder().title(tl!("Choose an empty folder for the new project")), Ask::New),
            Outward::OpenFolder(None) => self.dialogs.ask(FileDialog::folder().title(tl!("Open a folder of LabCraft files")), Ask::Open),
            Outward::OpenRecent(at) => {
                if let Some(recent) = self.start.recent.get(at).map(|recent| PathBuf::from(&recent.path)) {
                    self.open(ctx, &recent, false, None, None);
                }
            }
            Outward::OpenExample(at) => {
                if let Some(example) = FOLDERS.get(at) {
                    self.copy_example(ctx, example);
                }
            }
            Outward::OpenLink(link) => ctx.open_url(egui::OpenUrl::new_tab(link)),
            Outward::OpenFile(path) => {
                if let Err(why) = craft_platform::open::open_file(&path) {
                    self.ide.say(says!("`{path}` could not be opened: {why}", path = path.display(), why = why.to_string()));
                }
            }
            Outward::ChooseFolder(chosen_for) => {
                self.dialogs.ask(FileDialog::folder().title(tl!("Choose the folder of a library")), Ask::Folder(chosen_for));
            }
            // The program started there finds the project where it lives, as for a file (`target::resolve`).
            Outward::EditOriginal(place) => {
                let manifest = place.join(labcraft_engine::walk::MANIFEST).is_file().then_some(labcraft_engine::walk::MANIFEST);
                let folder = if manifest.is_some() { place } else { target::project_above(&place) };
                self.another_window(&folder, manifest);
            }
            Outward::OpenTrace(function) => {
                self.dialogs.ask(FileDialog::open().title(tl!("Open a trace")).filter(tl!("Trace"), &["jsonl"]), Ask::Trace(function))
            }
            Outward::ExportDiagram(function, export) => {
                let extension = export.format.extension();
                let name = format!("{function}.{extension}");
                let dialog = FileDialog::save().title(tl!("Export the diagram")).file_name(name).filter(extension.to_uppercase(), &[extension]);
                self.dialogs.ask(dialog, Ask::Export(function, export));
            }
            Outward::ConnectAgent => self.connect_agents(ctx),
            Outward::SendReport(report) => self.sender.send(report, waker(ctx)),
            Outward::InstallUpdate(version) => self.install(ctx, &version),
            Outward::CancelUpdate => {
                if let Some(installer) = self.installer.take() {
                    installer.cancel();
                    self.cancelled = Some(installer);
                }
            }
            Outward::CheckUpdates => {
                let found = self.updates.ask(SystemTime::now(), waker(ctx));
                self.update_found(found);
            }
            // The window never asks it here, whose files are on the disk (`catalog::DOWNLOAD_ON_DISK`).
            Outward::Download => {}
            // Nor this one: it offers it on the web only (`keys::Offers::has`).
            Outward::OpenZip => {}
        }
    }

    /// `Install now` (ide.md 2): the download of the MSI of `version`, on a thread of its own. Not while a download
    /// cancelled is still stopping: both would write the same files.
    fn install(&mut self, ctx: &egui::Context, version: &str) {
        if self.cancelled.as_ref().is_some_and(|cancelled| !cancelled.ended()) {
            self.ide.update_failed(says!("the download cancelled is still stopping: try again in a moment"));
            return;
        }
        self.cancelled = None;
        let Some(release) = self.updates.newest(version).cloned() else {
            self.ide.update_failed(says!("LabCraft {version} is no longer the newest release: check again", version));
            return;
        };
        let started = install::GitHub::new()
            .map_err(Said::as_it_is)
            .and_then(|github| Installer::start(release, std::env::temp_dir().join(install::FOLDER), Arc::new(github), waker(ctx)));
        match started {
            Ok(installer) => self.installer = Some(installer),
            Err(why) => self.ide.update_failed(why),
        }
    }

    /// `msiexec` on the MSI downloaded, and what opens LabCraft again after it (ide.md 2), off the thread of the window.
    fn hand_over(&mut self, ctx: &egui::Context, msi: PathBuf) {
        self.ide.update_starting();
        let options = self.again();
        let (sender, receiver) = std::sync::mpsc::channel();
        let wake = ctx.clone();
        let spawned = std::thread::Builder::new().name("labcraft-hand-over".to_owned()).spawn(move || {
            let _ = sender.send(reopen::hand_over(&msi, options));
            wake.request_repaint();
        });
        match spawned {
            Ok(_) => self.handing = Some(receiver),
            Err(error) => self.ide.update_failed(says!("the Windows Installer cannot start ({error})", error = error.to_string())),
        }
    }

    /// Whether `msiexec` runs, once it is known: then the window closes. Its runs stop with it; Windows Installer goes on
    /// alone.
    fn handed(&mut self, ctx: &egui::Context) {
        let Some(handing) = &self.handing else { return };
        let started = match handing.try_recv() {
            Ok(started) => started,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err(says!("the Windows Installer cannot start (a bug of LabCraft)")),
        };
        self.handing = None;
        match started {
            Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Err(why) => self.ide.update_failed(why),
        }
    }

    /// What the download of the MSI did since the last frame: its progress, or, once it matches, `msiexec` being started
    /// (ide.md 2).
    fn installing(&mut self, ctx: &egui::Context) {
        let Some(installer) = &self.installer else { return };
        for step in installer.steps() {
            match step {
                Step::Downloading(done, total) => self.ide.update_downloading(done, total),
                Step::Ready(msi) => {
                    self.installer = None;
                    self.hand_over(ctx, msi);
                    return;
                }
                Step::Failed(why) => {
                    self.installer = None;
                    self.ide.update_failed(why);
                    return;
                }
            }
        }
    }

    /// What a check for a newer version came to, if it answered, for the window (ide.md 2).
    fn update_found(&mut self, found: Option<(labcraft_ide::updates::Found, bool)>) {
        if let Some((found, asked)) = found {
            self.ide.update_found(found, asked);
        }
    }

    /// `Connect an AI agent` (ide.md 8): the entry of the server in the MCP clients found, as `labcraft-cli mcp setup`
    /// writes it, with the `labcraft-cli` installed beside this program; off the thread of the window, since a file of a
    /// client can be large.
    fn connect_agents(&mut self, ctx: &egui::Context) {
        let cli = std::env::current_exe().ok().and_then(|app| labcraft_cli::setup::beside(&app));
        let Some(cli) = cli else {
            self.ide.connected_clients(vec![says!(
                "labcraft-cli is not beside this program: install LabCraft again, or run `labcraft-cli mcp setup` from a terminal"
            )]);
            return;
        };
        let (sender, receiver) = std::sync::mpsc::channel();
        let wake = ctx.clone();
        let spawned = std::thread::Builder::new().name("labcraft-connect".to_owned()).spawn(move || {
            let outcomes = labcraft_cli::setup::setup(&labcraft_cli::setup::Env::of_the_process(), &cli, &[], false);
            let _ = sender.send(labcraft_cli::setup::report(&outcomes, &[], false).lines().map(|line| Said::message(line.to_owned())).collect());
            wake.request_repaint();
        });
        match spawned {
            Ok(_) => self.connecting = Some(receiver),
            Err(error) => self.ide.connected_clients(vec![says!("The clients cannot be written: {error}", error = error.to_string())]),
        }
    }

    /// Looks for the copy of a folder of examples in the documents of the user, and makes it the first time (ide.md 10).
    fn copy_example(&mut self, ctx: &egui::Context, example: &'static Folder) {
        // Clicked twice: one copy.
        if self.copying.is_some() {
            return;
        }
        let (sender, copy) = std::sync::mpsc::channel();
        let wake = ctx.clone();
        let spawned = std::thread::Builder::new().name("labcraft-examples".to_owned()).spawn(move || {
            let copied = examples::own_copy(example, dirs::document_dir().as_deref()).map(|copy| {
                let file = examples::first(example, &copy.folder);
                // One project per window (cli.md 8): the same copy opens each time.
                let shown = !copy.made && file.as_deref().is_some_and(|file| shown_by_its_window(&copy.folder, file));
                Copied { copy, file, shown }
            });
            let _ = sender.send(copied);
            wake.request_repaint();
        });
        match spawned {
            Ok(_) => self.copying = Some(Copying { example, copy }),
            Err(error) => {
                let name = Said::kept_english(example.name);
                self.choose_for_copy(example, says!("{name}: {error}", name, error = error.to_string()));
            }
        }
    }

    /// The copy of the examples has its answer: it opens on its first example, or the user chooses where it goes.
    fn copied(&mut self, ctx: &egui::Context) {
        let Some(copying) = &self.copying else { return };
        let example = copying.example;
        let copy = match copying.copy.try_recv() {
            Ok(copy) => copy,
            Err(TryRecvError::Empty) => return,
            // The thread ended without a word: a bug, said rather than waited for.
            Err(TryRecvError::Disconnected) => Err(says!("The copy stopped (a bug of LabCraft): choose an empty folder for it")),
        };
        self.copying = None;
        match copy {
            Ok(Copied { copy, file, shown }) => {
                // Clicked twice: the project of the first click is opening here, or open.
                if self.opening.as_ref().is_some_and(|pending| pending.folder == copy.folder) {
                    return;
                }
                let here = self.project.as_ref().filter(|_| self.folder.as_ref() == Some(&copy.folder));
                let said = where_is(example, &copy.folder, copy.made);
                if shown || here.is_some() {
                    self.ide.tell(said);
                    if let (Some(project), Some(file)) = (here, &file) {
                        self.ide.show_file(project, file);
                    }
                } else {
                    self.open(ctx, &copy.folder, false, file, Some(said));
                }
            }
            Err(why) => self.choose_for_copy(example, why),
        }
    }

    /// No copy could be made in the documents: says why, and asks for a folder.
    fn choose_for_copy(&mut self, example: &'static Folder, why: Said) {
        self.say_on_start(why);
        self.dialogs.ask(FileDialog::folder().title(tl!("Choose an empty folder for the copy")), Ask::Example(example));
    }

    fn answered(&mut self, ctx: &egui::Context, ask: Ask, answer: Answer) {
        let path = match answer {
            Answer::Paths(paths) => match paths.into_iter().next() {
                Some(path) => path,
                None => return,
            },
            Answer::Saved { path, .. } => path,
            Answer::Unavailable(why) => {
                self.ide.say(Said::message(why.to_string()));
                return;
            }
            _ => return,
        };
        match ask {
            Ask::Open => self.open(ctx, &path, false, None, None),
            Ask::New => match session::make_new_folder(&path) {
                Ok(()) => self.open(ctx, &path, true, None, None),
                Err(error) => self.say_on_start(Said::message(error.message)),
            },
            Ask::Example(example) => match examples::copy(example, &path) {
                Ok(()) => self.open(ctx, &path, false, examples::first(example, &path), None),
                Err(error) => self.say_on_start(Said::message(error.message)),
            },
            Ask::Trace(function) => {
                if let Some(project) = &self.project {
                    project.open_trace(function, &path);
                }
            }
            Ask::Folder(chosen_for) => {
                if let Some(project) = &self.project {
                    self.ide.folder_chosen(project, chosen_for, &path);
                }
            }
            Ask::Export(function, export) => {
                if let Some(project) = &self.project {
                    self.ide.exporting(project.export_diagram(function, path, export));
                }
            }
        }
    }

    /// The theme of `--theme`, which is for this window only (cli.md 8), while `keys` have it: until the user changes it here.
    fn theme_given(&self, keys: &Map<String, Value>) -> Option<Value> {
        self.options.theme.map(|theme| json!(theme_name(theme))).filter(|given| keys.get(keyed::THEME) == Some(given))
    }

    /// `keys` of the window, as they are to be kept: with the theme saved in place of that of `--theme`.
    fn to_keep(&self, mut keys: Map<String, Value>) -> Map<String, Value> {
        if self.theme_given(&keys).is_some() {
            match self.kept.get(keyed::THEME) {
                Some(saved) => keys.insert(keyed::THEME.to_owned(), saved.clone()),
                None => keys.remove(keyed::THEME),
            };
        }
        keys
    }

    /// What is wrong with `settings.toml`, said until it is solved (ide.md 2), or that nothing is.
    fn settings_problem(&mut self, problem: Option<String>) {
        self.settings_fail = problem.is_some();
        let notice = problem.map(|text| match labcraft_cli::user_settings::path() {
            Some(path) => Notice::open_file(Said::message(text), path),
            None => Said::message(text).into(),
        });
        self.ide.set_lasting(Lasting::Settings, notice);
    }

    /// `settings.toml` had a problem: read again (commands.md 9.7). Once it reads, its keys are those of the window, with
    /// what the user changed here meanwhile, which [`App::save_window`] writes to it. Whether it reads.
    fn settings_again(&mut self) -> bool {
        let (file, problem) = labcraft_cli::user_settings::read();
        if problem.is_some() {
            self.settings_problem(problem);
            return false;
        }
        let window = self.ide.prefs().settings;
        let given = self.theme_given(&window);
        let mut keys = labcraft_cli::user_settings::merged(&file, &self.kept, &self.to_keep(window.clone()));
        self.kept = file;
        if let Some(theme) = given {
            keys.insert(keyed::THEME.to_owned(), theme);
        }
        // A file that reads but is not written comes here at each save: most change nothing.
        if keys != window {
            self.ide.set_user_settings(keys, self.project.as_ref().map(|project| project as &dyn Host));
        }
        self.settings_problem(None);
        true
    }

    /// The user comes back to LabCraft, from the editor of the system for instance: a problem of the settings, theirs or those of
    /// the project, may be solved.
    /// Not while a project opens: its session holds the keys of before, and takes those read only once it is there.
    fn follow_settings_file(&mut self) {
        if self.opening.is_some() || !std::mem::take(&mut self.back) {
            return;
        }
        if let Some(project) = &self.project {
            project.read_settings_again();
        }
        if self.settings_fail && self.settings_again() {
            self.save_window();
            self.keep_policies();
        }
    }

    /// The settings of the window, kept.
    fn save_window(&mut self) {
        let reads = !self.settings_fail || (self.opening.is_none() && self.settings_again());
        let mut window = self.ide.prefs();
        let keys = self.to_keep(std::mem::take(&mut window.settings));
        if self.kept != keys {
            let written = reads
                && match labcraft_cli::user_settings::write(&self.kept, &keys) {
                    Ok(()) => {
                        self.kept = keys;
                        true
                    }
                    Err(error) => {
                        // Broken since it was read: what is wrong with it, as at the start.
                        let unread = (error.code == "file.unparsed").then(|| labcraft_cli::user_settings::read().1).flatten();
                        self.settings_problem(Some(unread.unwrap_or(error.message)));
                        false
                    }
                };
            // The fields of an earlier LabCraft stay in its file until they are in `settings.toml`.
            if !written && !self.prefs.get().window.fields_taken {
                return;
            }
        }
        self.prefs.update(|prefs| {
            prefs.window = window;
            prefs.window.fields_taken = true;
        });
    }

    fn say_on_start(&mut self, problem: Said) {
        if self.project.is_some() {
            self.ide.say(problem);
        } else {
            self.start.problem = Some(problem);
        }
    }
}

/// Where the copy of `example` is, `made` now or before, for the status bar.
fn where_is(example: &Folder, folder: &Path, made: bool) -> Said {
    let (name, folder) = (Said::kept_english(example.name), folder.display());
    if made { says!("{name}: copied into {folder}", name, folder) } else { says!("{name}: your copy, in {folder}", name, folder) }
}

/// Whether a window of LabCraft takes the focus in this frame, `had` it in the last one.
fn comes_back(had: &mut bool, focused: bool) -> bool {
    let before = std::mem::replace(had, focused);
    focused && !before
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        // The reader given to the Craft runtime wakes the window when the answer changes; none where the system gives none.
        let reduced = craft_ui_contract::runtime::env::system_appearance(ctx).appearance.reduced_motion;
        self.ide.set_system(reduced.map(|on| (keyed::REDUCED_MOTION.to_owned(), json!(on))).into_iter().collect());
        self.ide.before_input(ctx);
        // Here, and not in `ui`, which eframe does not call while the window is minimized.
        let focused = input.viewports.values().any(|viewport| viewport.focused == Some(true));
        self.back |= comes_back(&mut self.focused, focused);
    }

    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.take_shows(ctx);
        // Here and not in `ui`, which a window minimized meanwhile does not get: it would hold the installed program.
        self.handed(ctx);
        craft_ui_shell::shell::embed::logic(ctx, || craft_ui_shell::shell::embed::CloseDecision::Close);
    }

    #[expect(clippy::disallowed_methods, reason = "the desktop app, never built for WASM, where the clock traps")]
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        craft_ui_shell::shell::embed::before_ui(ui.ctx(), frame);
        let ctx = ui.ctx().clone();
        let now = ctx.input(|input| input.time);
        if let Some(timing) = &mut self.timing {
            timing.frames.tick(now, frame.info().cpu_usage);
            ctx.request_repaint();
            // What the time is measured on.
            if !std::mem::replace(&mut timing.adapter_said, true) {
                let adapter = frame.wgpu_render_state().map(|state| state.adapter.get_info());
                let said = adapter.map_or("no wgpu adapter".to_owned(), |info| format!("{} ({:?})", info.name, info.backend));
                let _ = writeln!(std::io::stderr(), "labcraft: drawn by {said}");
            }
        }
        self.copied(&ctx);
        self.opened(&ctx);
        self.show_asked();
        if let Some(found) = self.found.as_ref().and_then(|found| found.try_recv().ok()) {
            self.found = None;
            for (recent, found) in self.start.recent.iter_mut().zip(found) {
                recent.found = Some(found);
            }
        }
        let connected = self.connecting.as_ref().map(std::sync::mpsc::Receiver::try_recv);
        match connected {
            Some(Ok(lines)) => {
                self.connecting = None;
                self.ide.connected_clients(lines);
            }
            // The thread ended without a word: a bug of the tool, said rather than waited for.
            Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => {
                self.connecting = None;
                self.ide.connected_clients(vec![says!("The clients could not be set up: the work stopped (a bug of LabCraft)")]);
            }
            Some(Err(std::sync::mpsc::TryRecvError::Empty)) | None => {}
        }
        for (ask, answer) in self.dialogs.take_answers() {
            self.answered(&ctx, ask, answer);
        }
        let shown = self.project.as_ref().and_then(|project| project.snapshot().view.main.function.clone());
        if let (Some(timing), Some(function)) = (&mut self.timing, &shown)
            && let Some((canvas, rect)) = self.ide.shown_canvas(function)
        {
            timing.canvas = rect;
            // The drop of the scripted drag, a move asked as the canvas asks it.
            if let (Some(labcraft_editor::Intent::Move { nodes, by }), Some(project)) = (timing.drive(canvas, now), &self.project) {
                self.ide.ask_canvas_move(project, function, &nodes, by);
            }
        }
        if let Some(end) = self.sender.ended() {
            self.ide.report_sent(end);
        }
        let by_itself = self.ide.checks_updates_by_itself();
        let found = self.updates.tick(SystemTime::now(), by_itself, waker(&ctx));
        self.update_found(found);
        // A window left alone draws no frame: the next check of the day, or the retry, asks for one.
        if let Some(due) = self.updates.due_in(SystemTime::now()).filter(|_| by_itself) {
            ctx.request_repaint_after(due);
        }
        self.ask_about_agents();
        self.follow_settings_file();
        let host = self.project.as_ref().map(|project| project as &dyn Host);
        let outward = self.ide.show(ui, host, &self.start);
        // An answer given in this frame reaches the agent now.
        self.ask_about_agents();
        if let (Some(timing), Some(rect)) = (&self.timing, self.timing.as_ref().and_then(|timing| timing.canvas)) {
            timing.corner(&ctx, rect, now);
        }
        for asked in outward {
            self.outward(&ctx, asked);
        }
        // After what the window asked in this frame: a `Cancel` clicked as the download ends wins over its end.
        self.installing(&ctx);
        if self.ide.take_prefs_changed() {
            self.save_window();
            self.keep_policies();
        }
        self.keep_open();
        // The store writes after a moment without changes: a frame for it, should nothing else ask for one. One that
        // comes a little early asks again.
        if let Some(due) = self.prefs.tick(Instant::now()).next_deadline {
            ctx.request_repaint_after(due.saturating_duration_since(Instant::now()));
        }
        self.dialogs.show_pending(Some(&*frame));
    }

    fn on_exit(&mut self) {
        if let Some(timing) = &self.timing {
            let phase = match timing.motion {
                Motion::Waiting(_) => "before the motion, the first drawing counted",
                Motion::Running(_) => "the motion, cut by the window closed",
                Motion::Dragging(_) | Motion::Dropped(..) => "the drag, cut by the window closed",
                Motion::Done => "by hand",
            };
            let _ = writeln!(std::io::stderr(), "labcraft: {phase}: {}", timing.frames.phase().line());
        }
        self.save_window();
        let _ = self.prefs.flush();
        // The agents go first: their file goes, and nothing more of theirs reaches the session.
        self.channel = None;
        // The session runs what it is sent here before it ends: its `Drop` waits for its thread.
        if let Some(project) = &self.project {
            self.ide.before_exit(project);
        }
    }
}

/// Where the motion of `LABCRAFT_FRAMES` is.
#[derive(Clone, Copy, PartialEq)]
enum Motion {
    /// No drawing yet, or one too recent: when it is.
    Waiting(Option<f64>),
    /// Since when.
    Running(f64),
    /// The scripted drag of 100 nodes, since when (scenario 6 of M1).
    Dragging(f64),
    /// The drop of the drag, when, and the drawing before it, by its address: the new one is another.
    Dropped(f64, usize),
    /// The window moves by hand.
    Done,
}

/// The time of the frames, and the motion it is measured over (`labcraft::frames`).
struct Timing {
    frames: Frames,
    motion: Motion,
    /// The canvas, at the frame before.
    canvas: Option<egui::Rect>,
    /// The centres of the nodes of a drawing, which the motion follows.
    centres: Option<(Arc<labcraft_diagram::Drawing>, Vec<egui::Vec2>)>,
    /// The move of the motion under way.
    current: Option<(usize, &'static str)>,
    /// The adapter of wgpu has been said on stderr.
    adapter_said: bool,
    /// The nodes of the scripted drag, and the time of the preview of each of its frames, in milliseconds.
    dragged: Vec<usize>,
    previews: Vec<f64>,
}

impl Timing {
    fn new() -> Timing {
        let _ = writeln!(
            std::io::stderr(),
            "labcraft: {} is set: the window paints without pause and times each frame; a motion of {} s starts {} s after \
             the first drawing, then move it by hand",
            frames::VARIABLE,
            frames::motion_seconds(),
            frames::MOTION_DELAY
        );
        Timing {
            frames: Frames::new(),
            motion: Motion::Waiting(None),
            canvas: None,
            centres: None,
            current: None,
            adapter_said: false,
            dragged: Vec::new(),
            previews: Vec::new(),
        }
    }

    /// Moves the viewport of `canvas` as the motion says at `now`, and says on stderr how the motion went once it ends;
    /// then drags 100 nodes, and gives the move to ask for at the drop (scenario 6 of M1).
    fn drive(&mut self, canvas: &mut Canvas, now: f64) -> Option<labcraft_editor::Intent> {
        let (Some(drawing), Some(rect)) = (canvas.drawing().cloned(), self.canvas) else { return None };
        let start = match self.motion {
            Motion::Waiting(None) => {
                self.motion = Motion::Waiting(Some(now));
                return None;
            }
            Motion::Waiting(Some(seen)) if now - seen < frames::MOTION_DELAY => return None,
            Motion::Waiting(Some(_)) => {
                // What came before, the first drawing and its fit, is not counted.
                self.frames.next_phase();
                self.motion = Motion::Running(now);
                now
            }
            Motion::Running(start) => start,
            Motion::Dragging(start) => return self.drag(canvas, &drawing, now, start),
            Motion::Dropped(at, before) => {
                // The new drawing, off the thread of the window: no frame waits for it (architecture 12.4).
                let came = Arc::as_ptr(&drawing) as usize != before;
                if came || now - at > 10.0 {
                    let said = if came { format!("came in {:.0} ms", (now - at) * 1000.0) } else { "did not come in 10 s".to_owned() };
                    let stats = self.frames.next_phase();
                    let _ = writeln!(
                        std::io::stderr(),
                        "labcraft: after the drop, the new drawing {said} (budget {} ms): {}",
                        frames::REDRAW_BUDGET_MS,
                        stats.line()
                    );
                    self.motion = Motion::Done;
                }
                return None;
            }
            Motion::Done => return None,
        };
        let size = egui::Vec2::new(drawing.width as f32, drawing.height as f32) / 100.0;
        let coarse = style::scope(&drawing.style, || style::factor(style::coarse_zoom()));
        let centres = match &self.centres {
            Some((of, centres)) if Arc::ptr_eq(of, &drawing) => centres,
            _ => &self.centres.insert((drawing.clone(), frames::centres(&drawing))).1,
        };
        // A line for each move, once it is over.
        let current = frames::move_at(now - start);
        if current.map(|(at, _)| at) != self.current.map(|(at, _)| at) {
            let part = self.frames.next_part();
            if let Some((_, what)) = self.current {
                let _ = writeln!(std::io::stderr(), "labcraft:   {what}: {}", part.line());
            }
            self.current = current;
        }
        match frames::viewport_at(now - start, size, centres, rect.size(), coarse) {
            Some((zoom, origin)) => canvas.move_viewport(zoom, origin),
            None => {
                let stats = self.frames.next_phase();
                let _ = writeln!(std::io::stderr(), "labcraft: the motion, {} nodes: {}", drawing.placed.len(), stats.line());
                // Then the drag, at the fit, where the nodes dragged show.
                canvas.fit();
                self.dragged = frames::dragged(&drawing);
                self.motion = Motion::Dragging(now);
            }
        }
        None
    }

    /// A frame of the scripted drag: the nodes held where the drag goes, the time of the preview of their wires; at its
    /// end, the drop, and the move it asks for.
    #[expect(clippy::disallowed_methods, reason = "the desktop app, never built for WASM, where the clock traps")]
    fn drag(&mut self, canvas: &mut Canvas, drawing: &labcraft_diagram::Drawing, now: f64, start: f64) -> Option<labcraft_editor::Intent> {
        match frames::drag_at(now - start) {
            Some(by) => {
                let began = Instant::now();
                let preview = labcraft_diagram::preview(drawing, &self.dragged, (by.0 * 100, by.1 * 100));
                self.previews.push(began.elapsed().as_secs_f64() * 1000.0);
                drop(preview);
                canvas.hold_move(&self.dragged, by);
                None
            }
            None => {
                let stats = self.frames.next_phase();
                let previews = frames::spread_of(std::mem::take(&mut self.previews));
                let _ = writeln!(
                    std::io::stderr(),
                    "labcraft: the drag of {} nodes: {}; the preview p50 {:.2} p95 {:.2} max {:.2} ms (budget {} ms)",
                    self.dragged.len(),
                    stats.line(),
                    previews.p50,
                    previews.p95,
                    previews.max,
                    frames::PREVIEW_BUDGET_MS
                );
                self.motion = Motion::Dropped(now, std::ptr::from_ref(drawing) as usize);
                canvas.drop_held()
            }
        }
    }

    /// The last 2 seconds, in the top-right corner of the canvas.
    fn corner(&self, ctx: &egui::Context, rect: egui::Rect, now: f64) {
        let stats = self.frames.recent();
        let phase = match self.motion {
            Motion::Waiting(_) => "before the motion".to_owned(),
            Motion::Running(start) => format!("motion, {:.0} of {} s", now - start, frames::motion_seconds()),
            Motion::Dragging(start) => format!("drag of {} nodes, {:.0} of {} s", self.dragged.len(), now - start, frames::DRAG_SECONDS),
            Motion::Dropped(..) => "the drop, the new drawing to come".to_owned(),
            Motion::Done => "by hand".to_owned(),
        };
        let spread = |spread: &frames::Spread| format!("p50 {:5.1}  p95 {:5.1}  max {:5.1} ms", spread.p50, spread.p95, spread.max);
        let text = format!(
            "{:.1} frames/s, {}  ({phase})\nframe {}\ncpu   {}\nlate  {} of {}",
            stats.per_second(),
            if stats.holds_60() { "holds 60" } else { "below 60" },
            spread(&stats.interval),
            stats.cpu.as_ref().map_or("not given".to_owned(), spread),
            stats.late,
            stats.frames
        );
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("labcraft-frames")));
        let visuals = ctx.global_style().visuals.clone();
        let galley = painter.layout_no_wrap(text, egui::FontId::monospace(12.0), visuals.strong_text_color());
        let at = rect.right_top() + egui::Vec2::new(-galley.size().x - 14.0, 10.0);
        painter.rect_filled(egui::Rect::from_min_size(at, galley.size()).expand(6.0), 4.0, visuals.extreme_bg_color);
        painter.galley(at, galley, visuals.strong_text_color());
    }
}

/// The fonts of the window (architecture 11.5): Inter for the panels, Hack for the notation and the text, then the fonts
/// of the system for what they lack. egui is built without its default fonts. The runtime installs them
/// (`embed::install`).
fn fonts() -> UiFonts<'static> {
    UiFonts::new(&I18nScripts)
        .app_face("Inter", FontData::from_static(INTER), &[FontRef::proportional()])
        .app_face("Hack", FontData::from_static(labcraft_editor::HACK), &[FontRef::monospace(), FontRef::named(labcraft_editor::FAMILY)])
        .family(Family::named(labcraft_editor::FAMILY).monospaced())
        .system_fonts(SystemFonts::AfterCraft)
}

/// What a thread calls when its answer is there: the window draws it.
fn waker(ctx: &egui::Context) -> impl Fn() + Send + 'static {
    let ctx = ctx.clone();
    move || ctx.request_repaint()
}
