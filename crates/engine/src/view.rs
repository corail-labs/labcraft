//! The state of the viewer (`docs/architecture.md`, 10.8 and 11.5; `docs/commands.md`, 6.5): the folder open, its
//! check, what each window shows, the view state that the file does not hold, the preference of the standard view. The
//! `view.*` commands change it; the app reads what it publishes ([`Session::view`]), the drawings as `Arc<Drawing>`.
//!
//! Each window of the project shows one function (ide.md 9): the window of the project the function of its tab shown,
//! and each detached window its own. Each has its drawing, its values, its trace, its selection and its zoom
//! ([`Shown`]); the view state of a file and the last drawing of each file are shared.
//!
//! It writes no file of the project: the viewer is read-only (scenario 6, point 6). The files are read through the [`Workspace`] of
//! the session; the app watches them and calls [`Session::files_changed`], and a command of the session that writes
//! marks the view stale, so that the next `view.*` command reads the folder again (decisions of the owner, 2026-11-11).

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use labcraft_check::DeclaredFunction;
use labcraft_diagram::style::{self, Style};
use labcraft_diagram::{Choice, DiagramLimits, Drawing, Judged, Overlay, ViewState};
use labcraft_trace::Trace;
use labcraft_types::{Code, Report};
use serde_json::{Map, Value, json};

use crate::drawings::{self, Function, Loaded, TracePart};
use crate::error::CommandError;
use crate::history::{Author, Folder, path_moved, shown_moved};
use crate::kept::Seen;
use crate::linked::{self, Links, ReadOnlyKind};
use crate::params::Params;
use crate::paths::{self, Wanted};
use crate::session::Session;
use crate::walk::{self, slashed};
use crate::workspace::Workspace;

pub mod export;
pub mod jumps;
mod open_tabs;
mod originals;
pub mod window;

pub use open_tabs::{OpenTab, OpenTabs};
use originals::{LinkedFrom, Original, follow_moved, linked_from, open_linked, open_linked_now, read_linked_again};
pub use window::{Opened, Selection, Tab, VIEWS_OF_A_FUNCTION, ViewKind, views_of};

/// The view state of a function that its file does not hold (notation 2.1), kept for the session only, by its file,
/// across changes of the file, by the keys of its nodes (decided at the start of step 6).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ViewOf {
    /// The arm shown of each structure in tabs, as the developer picked it: over the arm that the run took until an
    /// iteration selector moves or another trace arrives (notation 6.1).
    pub arms: HashMap<String, usize>,
    pub unfolded: BTreeSet<String>,
    /// The constructions that a window showed with a hole, which only a fold closes ([`ViewState::kept_open`]).
    pub kept_open: BTreeSet<String>,
    pub standard: BTreeSet<String>,
    /// The iteration chosen of each loop, from 0, kept across runs and bounded by the last of each (decisions of the owner,
    /// 2026-11-13); a loop not here shows its last.
    pub iterations: HashMap<String, u64>,
    /// The trace whose values were shown last over this file: another one is another run, and the tabs picked give way.
    pub(crate) trace_seen: Option<Stamp>,
}

/// A function of the folder, as the tree of the window lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub function: String,
    pub file: String,
    pub drawable: bool,
    pub errors: u64,
    pub warnings: u64,
    /// Its inputs with no default, in their order: a run started with no argument cannot give them (`LC8103`).
    pub needs: Vec<String>,
    /// Its inputs, in their order, its element parameters left out: an element of its panel with the name of one gives
    /// its argument (spec 10).
    pub inputs: Vec<String>,
    /// The default of each input that has one, by its name, as the file writes it (`check::DeclaredFunction::defaults`).
    pub defaults: Vec<(String, String)>,
    /// The first input that its body reads as what it is not, and whether it is an element (`check::Resolved::misread_input`):
    /// `signature.update_readers` puts it right.
    pub misread: Option<(String, bool)>,
    /// The error of the check for which `run.start` would refuse it (commands.md 7): in its file, or in what a run of it
    /// reaches.
    pub refused: Option<Arc<crate::refusal::Refusal>>,
    /// Declared `extern` (spec 4.1): it has no body, so no run starts at it (`LC8113`).
    pub external: bool,
    /// It reads its panel while it runs (`check::Resolved::reads_panel_live`): `Run` runs it in real time (ide.md 3).
    pub live: bool,
    /// Its file declares an element of a panel: the operator window has something to show (ide.md 3).
    pub panel: bool,
    /// The SHA-256 of its file, as the check read it: what the window keeps of a run of it goes when this changes
    /// (architecture 13.3).
    pub sha: Option<String>,
}

/// A type of the folder, as the tree of the window lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedType {
    pub name: String,
    pub file: String,
    /// The check read its declaration: its tab opens on its form, else on its text (ide.md 3).
    pub reads: bool,
}

/// A library of the folder that has a page, as the tree of the window lists it: a folder with a manifest or programs of its
/// own (spec 4), but the root of a project.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ListedLibrary {
    /// What its manifest names it, else its folder.
    pub name: String,
    /// Its folder, `.` for the folder open.
    pub folder: String,
    /// Its manifest, which names its tab, there or not.
    pub file: String,
    /// Why its manifest does not read: its tab opens on its text then, else on its page (ide.md 3).
    pub unread: Option<String>,
}

/// A library of another folder that the folder open uses by its `dependencies` (spec 4.3), found or not, as the tree of the window lists it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LinkedLibrary {
    /// Its page, read only: it bears the name that a `use` writes, and its files are under `<linked>/`.
    pub page: ListedLibrary,
    /// Its path, as the manifest writes it; none for an entry that gives none.
    pub path: Option<String>,
    /// Its folder on the disk; none when it is not found, or not linked.
    pub place: Option<PathBuf>,
    /// Why the project cannot use it, in the words of the report, when it is not that nothing is there: its name is taken, its entry gives
    /// no path.
    pub refused: Option<String>,
    pub version: Option<String>,
}

impl LinkedLibrary {
    /// Its folder, as the system writes it; none when it is not found.
    pub fn shown_place(&self) -> Option<String> {
        self.place.as_ref().map(|place| place.display().to_string())
    }
}

/// What one window shows (ide.md 9): the window of the project, the function of its tab shown; a detached window, its
/// function.
#[derive(Clone, Debug, Default)]
pub struct Shown {
    /// Which detached window it is: the same number when its function is renamed. 0 in the window of the
    /// project, and where the viewer does not say.
    pub window: u64,
    /// None in the window of the project when no tab is open or its tab shown is a type or a library; in a detached window,
    /// none only when it holds one of these.
    pub function: Option<String>,
    /// The file of the type that the window shows (`Step.lct`), in the view `Type` or `Text` (ide.md 3): no drawing, no
    /// values, no selection.
    pub type_file: Option<String>,
    /// The manifest of the library that the window shows (`meas/labcraft.toml`), in the view `Page` or `Text`: as a type,
    /// with nothing drawn.
    pub library: Option<String>,
    pub drawing: Option<Arc<Drawing>>,
    /// Changes with each drawing of this window. One count for all the windows: a function that moves to another
    /// window is never given a count that its canvas has seen.
    pub drawing_generation: u64,
    /// Whether the nodes glide to this drawing: the file of the function changed.
    pub glide: bool,
    /// The function is not drawable now: its last drawing stays, with its diagnostics (scenario 6, point 3).
    pub kept: bool,
    /// Its function was drawn now, and the drawing is not kept from before nor the frame of a function that does not draw:
    /// only then are values drawn over it.
    pub drawn: bool,
    /// The arm shown of each structure in tabs: the one the developer picked, else the one the run took (notation 6.1).
    pub arms: HashMap<String, usize>,
    /// The trace whose values show and the iterations chosen, from which the canvas works out the values of a wire over
    /// the iterations of its loop (notation 6.1); published with each overlay.
    pub run: Option<(Arc<Trace>, Choice)>,
    /// The values of the run over the drawing (notation 6.1): none until its trace is read, and none without one.
    pub overlay: Option<Arc<Overlay>>,
    /// Changes with each overlay, counted as `drawing_generation` is.
    pub overlay_generation: u64,
    /// The trace read for the function, as the `trace` part of `labcraft-diagram/1` says it; none when it has none.
    pub trace: Option<TracePart>,
    /// The trace was opened by hand (`view.open_trace` with a `file`): it stays until the window shows another function.
    pub trace_opened: bool,
    /// The selection of the window (`view.select`), in the function it names.
    pub selection: Selection,
}

impl Shown {
    /// The tab that the window shows, when it shows one.
    pub fn tab(&self) -> Option<Opened> {
        match (&self.function, &self.type_file, &self.library) {
            (Some(function), _, _) => Some(Opened::Function(function.clone())),
            (None, Some(file), _) => Some(Opened::Type(file.clone())),
            (None, None, Some(file)) => Some(Opened::Library(file.clone())),
            (None, None, None) => None,
        }
    }

    /// The window shows this tab, or none.
    pub(crate) fn set_tab(&mut self, tab: Option<&Opened>) {
        self.function = tab.and_then(Opened::function).map(str::to_owned);
        self.type_file = tab.and_then(Opened::type_file).map(str::to_owned);
        self.library = tab.and_then(Opened::library_file).map(str::to_owned);
    }

    /// Whether the window shows this tab.
    pub fn shows(&self, tab: &Opened) -> bool {
        match tab {
            Opened::Function(function) => self.function.as_deref() == Some(function),
            Opened::Type(file) => self.function.is_none() && self.type_file.as_deref() == Some(file),
            Opened::Library(file) => self.function.is_none() && self.type_file.is_none() && self.library.as_deref() == Some(file),
        }
    }
}

/// What the windows show, as the session last published it.
#[derive(Clone, Debug, Default)]
pub struct Published {
    /// Changes with each publication.
    pub generation: u64,
    /// The folder open, as the paths of the session show it (`.` for the root); none when none is open or it could not
    /// be read.
    pub folder: Option<String>,
    pub functions: Vec<Listed>,
    /// The types of the folder, each with its file (`Step.lct`), as the tree of the window lists them (ide.md 4).
    pub types: Vec<ListedType>,
    /// The libraries of the folder that have a page, one without a program included, in the order of their folders.
    pub libraries: Vec<ListedLibrary>,
    /// The libraries of the `dependencies` of the folder, when it is the root of the project, in the order of their names.
    pub linked: Vec<LinkedLibrary>,
    /// The functions of the libraries that the project only reads, shipped or of another folder, that a tab or a window asked
    /// for, each library whole (ide.md 4): named by their library (`scpi.query_f64`), each file as reports show it
    /// (`<labcraft>/scpi/query_f64.lcf`, `<linked>/meas/within.lcf`).
    pub shipped: Vec<Listed>,
    /// Their types, the same way (`<labcraft>/visa/Address.lct`).
    pub shipped_types: Vec<ListedType>,
    /// The report of the check of the folder, with the diagnostics of the drawings shown (`LC7005`) and of reading their
    /// traces; a new one with each check and each drawing.
    pub report: Option<Arc<Report>>,
    /// Changes with each check of the folder, and only then: what the window read of the files is read again.
    pub checks: u64,
    pub errors: u64,
    pub warnings: u64,
    /// What the window of the project shows. Set in the snapshot only: the session holds the windows apart.
    pub main: Shown,
    /// The tabs of the window of the project.
    pub opened: Vec<Opened>,
    /// The detached windows, in the order they were detached, each with its function (ide.md 9).
    pub detached: Vec<Shown>,
    pub standard_everywhere: bool,
    /// `view.constant_names` (notation 2.7).
    pub constant_names: bool,
    /// The view of each tab open, in any window, whose view is not the diagram alone (ide.md 3).
    pub tabs: HashMap<String, Tab>,
    /// The view chosen for the tab of each type and of each library open, by its file (`view.set_view`): `window::view_of_file`
    /// gives the view of one that has none.
    pub file_views: HashMap<String, window::ViewKind>,
    /// The tab that is a preview, replaced by the next one (ide.md 3): never one with a window of its own.
    pub preview: Option<Opened>,
    /// Every function and every type opens in a window of its own (ide.md 9): the setting `view.functions_in_windows`, where
    /// the window can open windows of the system.
    pub in_windows: bool,
    /// The settings of the user and of the project (commands.md 9.7): the window reads what they give, and the host
    /// keeps those of the user.
    pub settings: Arc<crate::settings::Stores>,
    /// The operator window, when it is open (ide.md 9; `view.operator_window`).
    pub operator: Option<Operator>,
    /// Where Back and Forward go (ide.md 3). Set in the snapshot only: the session holds the places.
    pub jumps: jumps::Jumps,
}

/// The operator window of the project (ide.md 9): a window of the run, of one function, whatever its tabs.
#[derive(Clone, Debug, PartialEq)]
pub struct Operator {
    pub function: String,
    /// Changes each time the window opens on a function, and not when that function is renamed (ide.md 9), counted as
    /// `drawing_generation` is.
    pub opened: u64,
    /// Its panel, each element with its starting value (ide.md 3), worked out again at each check; none while the
    /// function does not draw, which `check` says why.
    pub panel: Option<Arc<[labcraft_diagram::panel::Element]>>,
    /// Changes with each panel worked out, counted as `drawing_generation` is.
    pub generation: u64,
    /// The elements renamed since this opening, each from its name to the new one, in their order, undo and
    /// redo included: what the operator set follows them. It changes with `panel`.
    pub renamed: Vec<(String, String)>,
    /// Counts the calls of `view.operator_window` on the window already open: each brings it to the front.
    pub raised: u64,
}

impl Published {
    /// The window of the project, then the detached ones.
    pub fn windows(&self) -> impl Iterator<Item = &Shown> {
        std::iter::once(&self.main).chain(&self.detached)
    }

    /// The window that shows this function: the window of the project when it is its tab shown, or its detached window.
    pub fn window_of(&self, function: &str) -> Option<&Shown> {
        self.windows().find(|shown| shown.function.as_deref() == Some(function))
    }

    /// Whether the function is in a window of its own.
    pub fn is_detached(&self, function: &str) -> bool {
        self.detached.iter().any(|shown| shown.function.as_deref() == Some(function))
    }

    /// Whether the function is one of a shipped library or of a linked one, and not of the folder: shown read only (ide.md 4).
    pub fn is_shipped(&self, function: &str) -> bool {
        !self.functions.iter().any(|listed| listed.function == function) && self.shipped.iter().any(|listed| listed.function == function)
    }

    /// What the library of the function is, when the project only reads it: none for a function of the folder.
    pub fn read_only(&self, function: &str) -> Option<ReadOnlyKind> {
        let listed = self.shipped.iter().find(|listed| listed.function == function).filter(|_| self.is_shipped(function))?;
        linked::read_only_path(&listed.file).map(|(kind, _)| kind)
    }

    /// The library of this manifest, when it has a page.
    pub fn library_of(&self, file: &str) -> Option<&ListedLibrary> {
        if linked::is_linked_file(file) {
            return self.linked_of(file).map(|linked| &linked.page);
        }
        let folder = if file == walk::MANIFEST { "." } else { file.strip_suffix(walk::MANIFEST)?.strip_suffix('/')? };
        let at = self.libraries.binary_search_by(|listed| listed.folder.as_str().cmp(folder)).ok()?;
        self.libraries.get(at)
    }

    /// The library of `dependencies` of this manifest, `<linked>/meas/labcraft.toml`.
    pub fn linked_of(&self, file: &str) -> Option<&LinkedLibrary> {
        self.linked.iter().find(|linked| linked.page.file == file)
    }

    /// The tab of a file of the folder, or of a library read only: the function it gives, its type, or the library of this
    /// manifest.
    pub fn tab_of_file(&self, file: &str) -> Option<Opened> {
        if let Some(listed) = self.functions.iter().chain(&self.shipped).find(|listed| listed.file == file) {
            return Some(Opened::Function(listed.function.clone()));
        }
        if self.library_of(file).is_some() {
            return Some(Opened::Library(file.to_owned()));
        }
        self.types.iter().chain(&self.shipped_types).any(|listed| listed.file == file).then(|| Opened::Type(file.to_owned()))
    }

    /// Whether this tab is in a window of its own.
    pub fn is_tab_detached(&self, tab: &Opened) -> bool {
        self.detached.iter().any(|shown| shown.shows(tab))
    }

    /// Whether the type of this file has a tab, among the tabs of the window of the project or in a window of its own.
    pub fn has_type_tab(&self, file: &str) -> bool {
        self.has_tab(&Opened::Type(file.to_owned()))
    }

    /// Whether this tab is open, among the tabs of the window of the project or in a window of its own.
    pub fn has_tab(&self, tab: &Opened) -> bool {
        self.opened.contains(tab) || self.is_tab_detached(tab)
    }
}

/// The trace of the function of a window (notation 6.1; decisions of the owner, 2026-11-13).
#[derive(Default)]
struct Traced {
    /// The trace opened by hand, and how it is shown; none for the last run of the function.
    opened: Option<(PathBuf, String)>,
    /// The trace read last, as its file then was; none when none was read.
    read: Option<Stamp>,
    /// What it gave for the drawing shown, and how it stands against the files: the values are worked out again from it
    /// when an iteration is chosen, without reading the file.
    kept: Option<(Arc<Trace>, Judged)>,
    /// The drawing is new: its values must be read again.
    due: bool,
}

/// A trace file as it is: where, its length and its time; none of the two when it does not exist.
type Stamp = (PathBuf, Option<(u64, Option<u128>)>);

/// A window as the session holds it: what it publishes, and what it keeps to work it out.
#[derive(Default)]
struct Window {
    shown: Shown,
    /// The file of its function: two files can give one name.
    file: Option<String>,
    /// The entry of its function in `labcraft-diagram/1`.
    entry: Value,
    traced: Traced,
    /// What drawing its function added to the report of the check (`LC7005`), and what reading its trace added.
    drawing_report: Option<Report>,
    trace_report: Option<Report>,
}

/// Which window: the one of the project, or the detached one of a function.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Which {
    Main,
    Detached(String),
}

/// The last drawing of a file, with what draws it again when the reader changes the appearance while the file does not
/// draw: the folder as it was checked then, and the appearance the drawing was made in.
struct Last {
    drawing: Arc<Drawing>,
    /// None once a check finds no window showing the file: the drawing stays, as it was drawn, and only the folders of
    /// the files shown are kept.
    program: Option<Arc<Loaded>>,
    appearance: labcraft_diagram::Appearance,
}

/// The state of the viewer that the session holds.
#[derive(Default)]
pub struct View {
    /// The folder open, without links, and how it is shown.
    folder: Option<(PathBuf, String)>,
    loaded: Option<Arc<Loaded>>,
    /// Each shipped library that a tab or a window asked for, by its name, checked once for the session: its files never
    /// change.
    shipped: BTreeMap<String, Arc<Loaded>>,
    /// Each library of another folder, or sub-library of one, that a tab or a window asked for, by its name.
    linked: BTreeMap<String, Original>,
    /// The report of the check of the folder, as `load` published it: what the window shows when no window adds to it.
    checked: Option<Arc<Report>>,
    views: HashMap<String, ViewOf>,
    /// The last drawing of each file whose function was drawable: it holds the values it was drawn with.
    last: HashMap<String, Last>,
    /// The zoom of the canvas of each function with a tab, as the window last gave it (`Session::set_zoom`): each tab
    /// has its canvas, which keeps its zoom across tabs and windows. `view.get_state` returns that of the function each
    /// window shows, `null` until the window gives it.
    pub(crate) zooms: HashMap<String, f32>,
    /// The window of the project, and the detached ones in their order.
    main: Window,
    detached: Vec<Window>,
    /// The elements of the operator window renamed since its panel was worked out: published with the next one.
    operator_renamed: Vec<(String, String)>,
    /// What is shown now, the one state of the view (architecture 12.5), but for the windows: the snapshot takes them
    /// from `main` and `detached`.
    now: Published,
    /// What the window reads: a snapshot of `now` and of the windows, made by each publication and kept nowhere else.
    snapshot: Arc<Published>,
    /// The jumps from a function to another (`view.back`, `view.forward`).
    jumps: jumps::History,
    /// `now` was published since the snapshot was made.
    due: bool,
    /// The count of the drawings and the overlays of all the windows.
    counted: u64,
    /// The values of the notation in force (notation 10): those of `--style`, given by the app.
    style: Arc<Style>,
    /// What the settings of `now` change of the colours of the blocks, computed when they change.
    appearance: labcraft_diagram::Appearance,
    /// The detached tab where the user works, as the window last said it (`Session::set_working`).
    pub(crate) working: Option<Opened>,
    /// The window can open windows of the system (`Session::with_windows`).
    pub(crate) opens_windows: bool,
    /// A command wrote files since the folder was read.
    pub(crate) stale: bool,
    /// The gesture of the user in progress, as the window last said it (`Session::set_gesture`).
    pub(crate) gesture: Option<crate::Gesture>,
    /// The functions never drawn, whose drawing stopped a worker of the web viewer before (architecture 11.5).
    pub(crate) skipped: BTreeSet<String>,
    /// The function that the next `view.open` shows instead of the first one, when the folder has it (architecture
    /// 11.5).
    pub(crate) open_on: Option<String>,
    /// The tabs and the windows that the next `view.open` puts back, where the setting `view.restore_tabs` is on.
    pub(crate) reopen: Option<OpenTabs>,
    /// Called with the name of each function just before it is drawn: the worker of the web viewer tells its page, so
    /// that a trap while drawing is put down to that function (architecture 11.5).
    pub(crate) before_drawing: Option<fn(&str)>,
}

impl View {
    /// The view state that the function of `file` is drawn in, and the values of the notation in force: what a move of a
    /// node placed automatically starts from is the drawing that the window shows (architecture 12.3).
    pub(crate) fn state_of(&self, file: &str) -> (ViewState, Arc<Style>) {
        let of = self.views.get(file).cloned().unwrap_or_default();
        let state = ViewState {
            standard_everywhere: self.now.standard_everywhere,
            constant_names: self.now.constant_names,
            scrolling: true,
            fold_constructions: true,
            tabs: true,
            fields: true,
            unfolded: of.unfolded,
            kept_open: of.kept_open,
            standard: of.standard,
            appearance: self.appearance.clone(),
        };
        (state, self.style.clone())
    }

    /// The folder open, without links.
    pub(crate) fn folder_open(&self) -> Option<&Path> {
        self.folder.as_ref().map(|(path, _)| path.as_path())
    }

    pub fn published(&self) -> &Arc<Published> {
        &self.snapshot
    }

    /// The functions of the folder, then those of the libraries read only asked for (ide.md 4).
    fn all_listed(&self) -> impl Iterator<Item = &Listed> {
        self.now.functions.iter().chain(&self.now.shipped)
    }

    /// The folder as it was checked that holds `file`: the folder open, or for `<labcraft>/…` and `<linked>/…` its library.
    fn loaded_of(&self, file: &str) -> Option<&Arc<Loaded>> {
        if !linked::is_read_only_file(file) {
            return self.loaded.as_ref();
        }
        self.read_only().find(|loaded| loaded.functions.iter().any(|function| function.shown == file))
    }

    /// The libraries that the project only reads, each as it was checked.
    fn read_only(&self) -> impl Iterator<Item = &Arc<Loaded>> {
        self.shipped.values().chain(self.linked.values().map(|original| &original.loaded))
    }

    /// The file of the function that this window shows: two files can give one name.
    pub(crate) fn file_shown(&self, which: &Which) -> Option<&str> {
        self.window(which).and_then(|window| window.file.as_deref())
    }

    /// Where the detached window of this function is among the detached ones.
    fn detached_at(&self, function: &str) -> Option<usize> {
        self.detached.iter().position(|window| window.shown.function.as_deref() == Some(function))
    }

    /// Whether the function is in a window of its own.
    pub(crate) fn is_detached(&self, function: &str) -> bool {
        self.detached_at(function).is_some()
    }

    /// The functions in a window of their own, in their order.
    fn detached_functions(&self) -> impl Iterator<Item = &str> {
        self.detached.iter().filter_map(|window| window.shown.function.as_deref())
    }

    /// Whether the tab of `function` shows the view `kind`, alone or in a split (ide.md 3).
    pub(crate) fn shows(&self, function: &str, kind: window::ViewKind) -> bool {
        self.now.tabs.get(function).is_some_and(|tab| tab.view == kind || tab.split == Some(kind))
    }

    /// The window that shows this function.
    pub(crate) fn which_shows(&self, function: &str) -> Option<Which> {
        if self.main.shown.function.as_deref() == Some(function) {
            return Some(Which::Main);
        }
        self.is_detached(function).then(|| Which::Detached(function.to_owned()))
    }

    fn window(&self, which: &Which) -> Option<&Window> {
        match which {
            Which::Main => Some(&self.main),
            Which::Detached(function) => self.detached.get(self.detached_at(function)?),
        }
    }

    fn window_mut(&mut self, which: &Which) -> Option<&mut Window> {
        match which {
            Which::Main => Some(&mut self.main),
            Which::Detached(function) => {
                let at = self.detached_at(function)?;
                self.detached.get_mut(at)
            }
        }
    }

    /// Where the detached window of this tab is among the detached ones.
    fn detached_at_tab(&self, tab: &Opened) -> Option<usize> {
        self.detached.iter().position(|window| window.shown.shows(tab))
    }

    /// Removes the detached window of a tab.
    fn remove_detached_tab(&mut self, tab: &Opened) -> Option<Window> {
        let at = self.detached_at_tab(tab)?;
        Some(self.detached.remove(at))
    }

    /// Each window: the one of the project, then the detached ones.
    fn all(&self) -> Vec<Which> {
        std::iter::once(Which::Main).chain(self.detached_functions().map(|function| Which::Detached(function.to_owned()))).collect()
    }

    /// The next count of a drawing, an overlay or a place gone back to.
    fn count(&mut self) -> u64 {
        self.counted = self.counted.wrapping_add(1);
        self.counted
    }

    fn publish(&mut self) {
        self.now.generation = self.now.generation.wrapping_add(1);
        self.due = true;
    }

    /// Makes the snapshot that the window reads, once what a command or a change from the system published is all
    /// done: the session calls it at the end of each.
    pub(crate) fn settle(&mut self) {
        if std::mem::take(&mut self.due) {
            self.snapshot = Arc::new(Published {
                main: self.main.shown.clone(),
                detached: self.detached.iter().map(|window| window.shown.clone()).collect(),
                jumps: self.jumps.published(&self.now),
                ..self.now.clone()
            });
        }
    }

    /// The function of `file` is `name` in `new_file` (`function.rename`, `library.move`): its tab, its window, its view and its
    /// zoom follow it, in their places (ide.md 4), before the folder is read again.
    pub(crate) fn function_renamed(&mut self, file: &str, name: &str, new_file: &str) {
        let Some(old) = self.now.functions.iter().find(|listed| listed.file == file).map(|listed| listed.function.clone()) else { return };
        // The name of a function ends with the folders of its file, from the folder open.
        let Some((from, to)) = self.folders_of(file).zip(self.folders_of(new_file)) else { return };
        let mut segments: Vec<&str> = old.split('.').collect();
        // The name of a folder may hold a `.`.
        let folders = from.split('.').filter(|folder| !folder.is_empty()).count();
        segments.truncate(segments.len().saturating_sub(folders + 1));
        segments.extend(to.split('.').filter(|folder| !folder.is_empty()));
        segments.push(name);
        let new = segments.join(".");
        self.function_moved(file, &old, new, new_file);
    }

    /// The folders that hold a file, from the folder open, separated by `.`, as names write them; `None` for a file outside it.
    fn folders_of(&self, file: &str) -> Option<String> {
        let open = self.folder.as_ref().map_or("", |(_, shown)| shown.as_str());
        let below = if matches!(open, "" | ".") { file } else { file.strip_prefix(open)?.strip_prefix('/')? };
        let (folders, _) = below.rsplit_once('/').unwrap_or_default();
        Some(labcraft_types::normalize(folders).replace('/', "."))
    }

    /// The function `old` of `file` is `new` in `new_file`: what shows it follows it.
    fn function_moved(&mut self, file: &str, old: &str, new: String, new_file: &str) {
        let follow = |function: &mut String| {
            if function == old {
                function.clone_from(&new);
            }
        };
        for opened in self.now.opened.iter_mut().chain(self.now.preview.as_mut()) {
            if let Opened::Function(function) = opened {
                follow(function);
            }
        }
        self.jumps.renamed(&Opened::Function(old.to_owned()), &Opened::Function(new.clone()));
        if let Some(tab) = self.now.tabs.remove(old) {
            self.now.tabs.insert(new.clone(), tab);
        }
        if let Some(operator) = &mut self.now.operator {
            follow(&mut operator.function);
        }
        if let Some(zoom) = self.zooms.remove(old) {
            self.zooms.insert(new.clone(), zoom);
        }
        for window in std::iter::once(&mut self.main).chain(self.detached.iter_mut()) {
            if window.file.as_deref() == Some(file) {
                window.file = Some(new_file.to_owned());
            }
            if let Some(function) = &mut window.shown.function {
                follow(function);
            }
        }
        if let Some(of) = self.views.remove(file) {
            self.views.insert(new_file.to_owned(), of);
        }
        if let Some(last) = self.last.remove(file) {
            self.last.insert(new_file.to_owned(), last);
        }
        if let Some(listed) = self.now.functions.iter_mut().find(|listed| listed.file == file) {
            listed.function.clone_from(&new);
            listed.file = new_file.to_owned();
        }
        self.publish();
    }

    /// The folder `from` is renamed (`library.rename`, its undo and redo): the functions and the types it holds keep their
    /// tabs, their windows and their views under their new names, and so does the folder open.
    pub(crate) fn folder_renamed(&mut self, from: &Folder, to: &Folder) {
        if let Some((path, shown)) = &mut self.folder
            && let (Some(new_path), Some(new_shown)) = (path_moved(path, &from.path, &to.path), shown_moved(shown, &from.shown, &to.shown))
        {
            (*path, *shown) = (new_path, new_shown);
        }
        let depth = from.shown.split('/').count();
        let name = to.shown.rsplit('/').next().unwrap_or_default();
        let functions: Vec<(String, String)> = self.now.functions.iter().map(|listed| (listed.file.clone(), listed.function.clone())).collect();
        for (file, old) in functions {
            let Some(new_file) = shown_moved(&file, &from.shown, &to.shown) else { continue };
            // The name of a function ends with the folders of its file, as many as there are from the folder open.
            let mut segments: Vec<&str> = old.split('.').collect();
            let place = (segments.len() + depth).checked_sub(file.split('/').count() + 1);
            if let Some(segment) = place.and_then(|place| segments.get_mut(place)) {
                *segment = name;
            }
            let new = segments.join(".");
            self.function_moved(&file, &old, new, &new_file);
        }
        let types: Vec<String> = self.now.types.iter().map(|listed| listed.file.clone()).collect();
        for file in types {
            if let Some(new_file) = shown_moved(&file, &from.shown, &to.shown) {
                self.type_renamed(&file, &new_file);
            }
        }
        let libraries: Vec<String> = self.now.libraries.iter().map(|listed| listed.file.clone()).collect();
        for file in libraries {
            if let Some(new_file) = shown_moved(&file, &from.shown, &to.shown) {
                self.tab_renamed(&Opened::Library(file.clone()), &Opened::Library(new_file.clone()));
                if let Some(listed) = self.now.libraries.iter_mut().find(|listed| listed.file == file) {
                    listed.folder = shown_moved(&listed.folder, &from.shown, &to.shown).unwrap_or_default();
                    if file.rsplit_once('/').is_some_and(|(folder, _)| folder == from.shown) {
                        listed.name = name.to_owned();
                    }
                    listed.file = new_file;
                }
                // [`Published::library_of`] looks for a folder in their order.
                self.now.libraries.sort_by(|a, b| a.folder.cmp(&b.folder));
                self.publish();
            }
        }
    }

    /// The type or the library of the tab `old` is that of `new`: its tab and its window follow it, in their places (ide.md 4),
    /// before the folder is read again; whether something showed it.
    fn tab_renamed(&mut self, old: &Opened, new: &Opened) -> bool {
        let mut followed = false;
        self.jumps.renamed(old, new);
        for opened in self.now.opened.iter_mut().chain(self.now.preview.as_mut()) {
            if opened == old {
                opened.clone_from(new);
                followed = true;
            }
        }
        for window in std::iter::once(&mut self.main).chain(self.detached.iter_mut()) {
            if window.shown.shows(old) {
                window.shown.set_tab(Some(new));
                followed = true;
            }
        }
        if let Some(chosen) = self.now.file_views.remove(old.name()) {
            self.now.file_views.insert(new.name().to_owned(), chosen);
        }
        followed
    }

    /// The function or the type of `file` is `name` in `new_file` (`function.rename`, `type.rename`, `library.move`, their undo
    /// and redo).
    pub(crate) fn declaration_renamed(&mut self, file: &str, name: &str, new_file: &str) {
        if file.ends_with(".lct") {
            self.type_renamed(file, new_file);
        } else {
            self.function_renamed(file, name, new_file);
        }
    }

    /// The element `from` of the panel of the function of `file` is `to` (`panel.rename`, `signature.rename`,
    /// their undo and redo): the operator window follows it with its next panel.
    pub(crate) fn element_renamed(&mut self, file: &str, from: &str, to: &str) {
        if let Some(operator) = &self.now.operator
            && file_for(&self.now.functions, &operator.function) == Some(file)
        {
            self.operator_renamed.push((from.to_owned(), to.to_owned()));
        }
    }

    /// The type of `file` is renamed in `new_file` (`type.rename`): its tab and its window follow it, in their places
    /// (ide.md 4), before the folder is read again.
    fn type_renamed(&mut self, file: &str, new_file: &str) {
        let mut followed = self.tab_renamed(&Opened::Type(file.to_owned()), &Opened::Type(new_file.to_owned()));
        if let Some(listed) = self.now.types.iter_mut().find(|listed| listed.file == file) {
            listed.file = new_file.to_owned();
            if let Some(stem) = Path::new(new_file).file_stem() {
                listed.name = stem.to_string_lossy().into_owned();
            }
            followed = true;
        }
        if followed {
            self.publish();
        }
    }

    /// The zoom of the canvas of this function, which has a tab.
    pub(crate) fn set_zoom(&mut self, function: &str, zoom: f32) {
        if self.now.opened.iter().any(|opened| opened.is_function(function)) || self.is_detached(function) {
            self.zooms.insert(function.to_owned(), zoom);
        }
    }
}

/// Runs `work` on a window swapped out of the view, with the rest of the view, and swaps it back: meanwhile its slot
/// holds an empty window, which `work` never looks at.
fn on_window<R>(view: &mut View, which: &Which, work: impl FnOnce(&mut View, &mut Window) -> R) -> Option<R> {
    let at = match which {
        Which::Main => None,
        Which::Detached(function) => Some(view.detached_at(function)?),
    };
    let mut window = std::mem::take(slot(view, at)?);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(view, &mut window)));
    if let Some(slot) = slot(view, at) {
        *slot = window;
    }
    match result {
        Ok(result) => Some(result),
        // The panic goes on to the caller that catches it (`panics::guarded`, the thread of the app).
        Err(panic) => std::panic::resume_unwind(panic),
    }
}

/// The window of the project, or the detached window at `at`.
fn slot(view: &mut View, at: Option<usize>) -> Option<&mut Window> {
    match at {
        None => Some(&mut view.main),
        Some(at) => view.detached.get_mut(at),
    }
}

/// `view.open`.
pub fn open(session: &mut Session, params: &Params) -> Result<Value, CommandError> {
    let folder = params.text("folder")?;
    let (path, shown) = paths::existing_in_project(&*session.ws, &session.root, folder, "folder", Wanted::Folder)?;
    let view = &mut session.view;
    view.folder = Some((path, shown));
    view.views.clear();
    view.last.clear();
    view.main = Window::default();
    view.detached.clear();
    view.now.opened.clear();
    view.now.operator = None;
    view.jumps = jumps::History::default();
    window::forget_closed(view);
    let changed = load(session);
    // The operator window of the function that the project names opens with it (commands.md 9.9); a name that is no
    // function of the folder opens none.
    let named = crate::settings::find(crate::settings::OPERATOR_WINDOW).map(|key| session.settings.stores.get(key).0);
    let view = &mut session.view;
    if let Some(function) =
        named.as_ref().and_then(Value::as_str).filter(|function| view.now.functions.iter().any(|listed| listed.function == *function))
    {
        open_operator(view, function.to_owned());
    }
    // What the project had open, when the host gave it (ide.md 3); then the function the app asked for, in front of it.
    // With nothing to put back, that function, else the first one, so that the window shows something.
    let left = view.reopen.take().filter(|_| session.settings.drawn().values().restore_tabs);
    let reopened = left.is_some_and(|left| open_tabs::reopen(session, left));
    let view = &mut session.view;
    let functions = &view.now.functions;
    let asked = view.open_on.take().filter(|asked| functions.iter().any(|listed| listed.function == *asked));
    let first = functions.first().map(|listed| listed.function.clone()).filter(|_| !reopened);
    if let Some(first) = asked.or(first)
        && !window::show_in_window(view, &Opened::Function(first.clone()))
    {
        choose(view, &first);
    }
    draw(view, &Which::Main, false);
    let functions: Vec<Value> =
        view.now.functions.iter().map(|listed| json!({ "function": listed.function, "file": listed.file, "drawable": listed.drawable })).collect();
    let check = view.loaded.as_ref().and_then(|loaded| serde_json::to_value(loaded.report.check_document(loaded.counts, false)).ok());
    let mut answer = json!({ "functions": functions, "check": check });
    if let Some(answer) = answer.as_object_mut().filter(|_| !changed.is_empty()) {
        answer.insert("changed_libraries".to_owned(), json!(changed));
    }
    Ok(answer)
}

/// `view.show_function`: a function in a window of its own is shown there, and opens no tab.
pub fn show_function(session: &mut Session, author: &Author, params: &Params) -> Result<Value, CommandError> {
    let name = params.text("function")?;
    read_again_if_stale(session);
    open_library_of(session, &Opened::Function(name.to_owned()));
    let view = &mut session.view;
    known(view, name)?;
    // What an agent shows is no jump of the user.
    if !author.is_agent() {
        jumps::shows(view, &Opened::Function(name.to_owned()), params);
    }
    Ok(show_a_function(view, name, params.bool("preview")))
}

/// Shows a function of the folder in its tab, or in its window when it has one of its own; its entry of `diagrams`.
fn show_a_function(view: &mut View, name: &str, preview: bool) -> Value {
    let tab = Opened::Function(name.to_owned());
    if window::show_in_window(view, &tab) {
        return view.window(&Which::Detached(name.to_owned())).map(|window| window.entry.clone()).unwrap_or_default();
    }
    window::place_tab(view, &tab, preview);
    choose(view, name);
    draw(view, &Which::Main, false)
}

/// `view.show_file`: shows the function, the type or the library of a file of the folder in its tab, as `view.show_function`
/// shows a function; a tab in a window of its own stays there. Returns what it shows: for a function, its entry of `diagrams`
/// in `labcraft-diagram/1`; for a type, `{ "type", "file" }`; for a library, `{ "library", "file" }`.
pub fn show_file(session: &mut Session, author: &Author, params: &Params) -> Result<Value, CommandError> {
    let file = params.text("file")?;
    read_again_if_stale(session);
    open_library_of_file(session, file);
    let view = &mut session.view;
    let tab = window::named(view, params)?;
    let preview = params.bool("preview");
    if !author.is_agent() {
        jumps::shows(view, &tab, params);
    }
    match &tab {
        Opened::Function(name) => Ok(show_a_function(view, name, preview)),
        Opened::Type(file) => {
            let name = view.now.types.iter().chain(&view.now.shipped_types).find(|listed| listed.file == *file).map(|listed| listed.name.clone());
            let answer = json!({ "type": name, "file": file });
            show_a_file(view, &tab, preview);
            Ok(answer)
        }
        Opened::Library(file) => {
            let answer = json!({ "library": view.now.library_of(file).map(|listed| listed.name.clone()), "file": file });
            show_a_file(view, &tab, preview);
            Ok(answer)
        }
    }
}

/// Shows the type of a file of the folder, or the library of a manifest, in its tab, or in its window when it has one of its
/// own.
fn show_a_file(view: &mut View, tab: &Opened, preview: bool) {
    // Its view is fixed as it opens: a file that starts or stops reading while it is open keeps the view it shows.
    let file = tab.name();
    if !view.now.file_views.contains_key(file) {
        let kind = window::view_of_file(&view.now, file);
        view.now.file_views.insert(file.to_owned(), kind);
    }
    if !window::show_in_window(view, tab) {
        window::place_tab(view, tab, preview);
        choose_tab(view, tab);
        draw(view, &Which::Main, false);
    }
}

/// `view.set_standard_view`: the setting `view.standard_everywhere` of the user (commands.md 9.7). Returns the value it
/// had, as `{ "before": … }`.
pub fn set_standard_view(session: &mut Session, params: &Params) -> Result<Value, CommandError> {
    let on = params.bool("on");
    let before = session.view.now.standard_everywhere;
    crate::settings::write_user(session, crate::settings::STANDARD_EVERYWHERE, Some(Value::Bool(on)))?;
    settings_changed(session);
    Ok(json!({ "before": before }))
}

/// `functions.block` (commands.md 6.1): one call of the function or the primitive `name`, alone, as the function of
/// `file` in the folder open draws it once `node.add` adds it there, in the view of a node that the settings give
/// (compact, or standard with `view.standard_everywhere`) and the values of the notation in force, and what going into
/// a wire changes of it: `{ "block": … }`, a [`labcraft_diagram::CallBlock`], or `null` for a name that gives no block
/// (a type, a name that is not there). With `names` in place of `name`, `{ "drawings": { name: … } }`, the drawing of
/// the call of each name alone, without what going into a wire changes, `null` for one that gives none or that fails to
/// draw: what the grid of the `Palette` shows (ide.md 4), one reply for the cells shown, each name drawn once, a library
/// that the folder does not use checked once for all its names. A library that the folder does not use yet (a shipped
/// one, one of `--lib-path`) is found as `node.add` finds it, which adds its `use`. No folder open, or a file that it
/// does not hold, is `params.invalid`.
pub fn function_block(session: &mut Session, params: &Params) -> Result<Value, CommandError> {
    // The registry has judged `names` an array of at most 256 strings.
    let names: Option<Vec<String>> =
        params.get("names").and_then(Value::as_array).map(|names| names.iter().filter_map(Value::as_str).map(str::to_owned).collect());
    let name = params.str("name").map(str::to_owned);
    let names = match (name, names) {
        (Some(_), Some(_)) => return Err(CommandError::of("params.invalid", "names", "give `name` or `names`, not both")),
        (None, None) => return Err(CommandError::of("params.missing", "name", "`name` or `names` is required")),
        (Some(name), None) => Err(name),
        (None, Some(names)) => Ok(names),
    };
    let file = params.text("file")?.to_owned();
    let outside = params.bool("outside");
    read_again_if_stale(session);
    let (state, style) = session.view.state_of(&file);
    let Some(loaded) = session.view.loaded.clone() else {
        return Err(CommandError::of("params.invalid", "file", format!("`{file}`: no folder is open, `view.open` opens one")));
    };
    let index = drawings::files_of(loaded.checked.as_ref()).get(file.as_str()).copied();
    let (Some(checked), Some(index)) = (loaded.checked.as_ref(), index) else {
        return Err(CommandError::of("params.invalid", "file", format!("`{file}` is no file of the folder open")));
    };
    // The check of each library that the folder does not use, made once for all the names of that library.
    let mut used: HashMap<String, Option<(labcraft_check::Checked, labcraft_types::Interner)>> = HashMap::new();
    let own = checked.files.get(index).map(|file| file.library);
    let mut drawn = |name: &str, whole: bool| {
        let library = name.rsplit_once('.').map_or("", |(library, _)| library);
        let called = labcraft_diagram::Called { name, outside };
        let known = library.is_empty()
            || own.map_or_else(|| checked.library_called(library), |own| checked.library_from(own, library)).is_some()
            || labcraft_check::PrimitiveLibrary::from_name(library).is_some();
        if known {
            return call_drawn(checked, index, &loaded.names, called, (&state, &style), whole);
        }
        match used.entry(library.to_owned()).or_insert_with(|| using(session, library)) {
            Some((checked, names)) => call_drawn(checked, 0, names, called, (&state, &style), whole),
            None => Ok(None),
        }
    };
    match names {
        Err(name) => Ok(json!({ "block": drawn(&name, true)? })),
        Ok(names) => {
            let mut drawings = serde_json::Map::new();
            for name in names {
                if !drawings.contains_key(&name) {
                    // One name that fails to draw is `null`, the others drawn all the same.
                    let drawing = drawn(&name, false).ok().flatten().unwrap_or(Value::Null);
                    drawings.insert(name, drawing);
                }
            }
            Ok(json!({ "drawings": drawings }))
        }
    }
}

/// A check of one file that uses `library`, with the libraries of the session (those of `dependencies`, then of `--lib-path`, then
/// the shipped ones): where a call of a library that the folder does not use yet is drawn, as `node.add` would write it with
/// its `use`. None when the check holds no such library.
fn using(session: &Session, library: &str) -> Option<(labcraft_check::Checked, labcraft_types::Interner)> {
    let from = linked_from(session, library);
    using_for(session, library, false, &session.config.limits, from.as_ref(), None)
}

/// [`using`], with a check for a run when `for_run`: then the files of every library it uses are in `files`, each
/// resolved and typed as a file of the folder is, which is what draws one. `from`: the folder that gives the library by its
/// `dependencies`. What the check looks for is noted in `seen`.
fn using_for(
    session: &Session,
    library: &str,
    for_run: bool,
    limits: &labcraft_types::Limits,
    from: Option<&LinkedFrom>,
    seen: Option<&RefCell<Seen>>,
) -> Option<(labcraft_check::Checked, labcraft_types::Interner)> {
    let mut root = ghost_using(library);
    if let Some(from) = from {
        root.place.clone_from(&from.folder);
        root.manifest = Some(Ok(from.manifest.clone()));
    }
    let (checked, names) = check_alone(session, root, for_run, limits, seen)?;
    checked.libraries.iter().any(|declared| declared.called == library).then_some((checked, names))
}

/// The file of [`ghost_using`].
pub(crate) const GHOST: &str = "ghost.lcf";

/// A folder that is not on the disk, with one file, that uses `library`.
pub(crate) fn ghost_using(library: &str) -> labcraft_check::LibrarySource {
    use labcraft_check::{Content, LibrarySource, Origin, SourceFile};
    let text = format!("labcraft 1\n\nuse {library}\n\nfn ghost() -> () {{}}\n");
    let mut root = LibrarySource::new(String::new(), String::new(), Origin::Project);
    root.files.push(SourceFile { shown: GHOST.to_owned(), content: Content::Bytes(std::borrow::Cow::Owned(text.into_bytes())) });
    root
}

/// A check of a folder that is not on the disk, with the libraries of the session.
pub(crate) fn check_alone(
    session: &Session,
    root: labcraft_check::LibrarySource,
    for_run: bool,
    limits: &labcraft_types::Limits,
    seen: Option<&RefCell<Seen>>,
) -> Option<(labcraft_check::Checked, labcraft_types::Interner)> {
    let in_the_walk = std::collections::HashSet::new();
    let host = crate::folders::Host {
        ws: &*session.ws,
        shipped: &session.config.shipped,
        lib_paths: &session.config.lib_paths,
        in_the_walk: &in_the_walk,
        current: Some(&session.root),
        limits,
        seen,
        hashes: None,
        links: None,
    };
    let mut names = session.config.shipped.names();
    let work = || {
        if for_run { labcraft_check::check_for_run(root, &host, &mut names, limits) } else { labcraft_check::check(root, &host, &mut names, limits) }
    };
    let checked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).ok()?;
    Some((checked, names))
}

/// The drawing of a call of `name` alone in `checked.files[file]`, with the settings of the session, as `functions.block` with `names`
/// draws it; none when it gives no block or fails to draw.
pub(crate) fn block_alone(
    session: &Session,
    checked: &labcraft_check::Checked,
    file: usize,
    names: &labcraft_types::Interner,
    name: &str,
) -> Option<Value> {
    let (state, style) = session.view.state_of("");
    call_drawn(checked, file, names, labcraft_diagram::Called { name, outside: false }, (&state, &style), false).ok().flatten()
}

/// The shipped library `library`, checked once for the session; none when it is no shipped library, or does not check. The
/// window lists nothing of it: [`open_shipped`] does.
pub(crate) fn check_shipped(session: &mut Session, library: &str) -> Option<Arc<Loaded>> {
    if let Some(loaded) = session.checked_shipped.get(library) {
        return Some(Arc::clone(loaded));
    }
    let folder = session.config.shipped.find(library).map(crate::shipped::ShippedLibrary::shown)?;
    // Each file keeps the first diagnostics of its picture, as for the folder (`drawings::load`).
    let mut limits = session.config.limits.clone();
    limits.keep_per_file = labcraft_diagram::MAX_LINES;
    let (checked, names) = using_for(session, library, true, &limits, None, None)?;
    let loaded = Arc::new(drawings::read_only_loaded(checked, names, &folder, Vec::new(), &limits));
    session.checked_shipped.insert(library.to_owned(), Arc::clone(&loaded));
    Some(loaded)
}

/// The library of `file`, one that the project only reads (`<labcraft>/visa/open.lcf`, `<linked>/meas/within.lcf`), checked as the
/// window that shows it draws it, and as its files are now; none when it holds no such file.
pub(crate) fn read_only_of(session: &mut Session, file: &str) -> Option<Arc<Loaded>> {
    read_again_if_stale(session);
    match linked::library_of_file(file) {
        Some(library) => drop(open_linked_now(session, &library)),
        None => open_library_of_file(session, file),
    }
    let holds =
        |loaded: &&Arc<Loaded>| loaded.functions.iter().any(|function| function.shown == file) || loaded.type_files.iter().any(|of| of == file);
    session.view.read_only().find(holds).cloned()
}

/// Checks the library of what a tab shows, when the project only reads it: a shipped one, or one of another folder.
fn open_library_of(session: &mut Session, tab: &Opened) {
    match tab {
        Opened::Function(name) => {
            // A function of the folder first: a library is checked only for one of its own.
            let of_the_folder = session.view.now.functions.iter().any(|listed| listed.function == *name);
            let Some((library, _)) = name.rsplit_once('.').filter(|_| !of_the_folder) else { return };
            // A library of `dependencies` takes the place of a shipped one of its name (spec 4.3).
            if !open_linked(session, library) {
                open_shipped(session, library);
            }
        }
        Opened::Library(_) => {}
        Opened::Type(file) => open_library_of_file(session, file),
    }
}

/// [`open_library_of`], by a file of the library, of a function or of a type.
fn open_library_of_file(session: &mut Session, file: &str) {
    if let Some(library) = linked::library_of_file(file) {
        open_linked(session, &library);
    } else if let Some(library) = session.config.shipped.library_of_file(file).map(|library| library.name) {
        open_shipped(session, library);
    }
}

/// Checks the shipped library `library` once for the session, when it is one, and lists its functions and its types with
/// those of the other shipped libraries asked for (ide.md 4): what shows one of them in a tab, read only. A name that is
/// no shipped library, or a library that does not check, lists nothing.
fn open_shipped(session: &mut Session, library: &str) {
    if session.view.shipped.contains_key(library) {
        return;
    }
    let Some(loaded) = check_shipped(session, library) else { return };
    list_read_only(&mut session.view, library, &loaded);
    session.view.shipped.insert(library.to_owned(), loaded);
}

/// Lists the functions and the types of a library that the project only reads.
fn list_read_only(view: &mut View, library: &str, loaded: &Loaded) {
    // One of `dependencies` takes the place of a shipped one of its name (spec 4.3): the first of a name is the one shown.
    let is_linked = loaded.functions.iter().any(|function| linked::is_linked_file(&function.shown));
    let at = if is_linked { 0 } else { view.now.shipped.len() };
    view.now.shipped.splice(at..at, listed(loaded));
    // A type named by its library, as `functions.list` names it (`visa.Address`).
    view.now.shipped_types.extend(listed_types(loaded).into_iter().map(|listed| ListedType { name: format!("{library}.{}", listed.name), ..listed }));
    view.publish();
}

/// [`labcraft_diagram::call_block`] in `checked.files[file]`, as JSON, or with `whole` false its drawing alone
/// ([`labcraft_diagram::call_drawing`]); none when it gives no block. A bug of the tool there is an `internal` error of
/// the command, never the session stopped.
fn call_drawn(
    checked: &labcraft_check::Checked,
    file: usize,
    names: &labcraft_types::Interner,
    called: labcraft_diagram::Called<'_>,
    (state, style): (&ViewState, &Arc<Style>),
    whole: bool,
) -> Result<Option<Value>, CommandError> {
    let limits = DiagramLimits::default();
    let work = || {
        style::scope(style, || {
            if whole {
                labcraft_diagram::call_block(checked, file, names, called, state, &limits).map(|block| serde_json::to_value(&block))
            } else {
                labcraft_diagram::call_drawing(checked, file, names, called, state, &limits).map(|drawing| serde_json::to_value(&drawing))
            }
        })
    };
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)) {
        Ok(Some(written)) => written.map(Some).map_err(|error| CommandError::internal(format!("the block does not write as JSON: {error}"))),
        Ok(None) => Ok(None),
        Err(_) => Err(CommandError::internal(format!("internal error, which is a bug of the tool: {}", crate::panics::last_panic()))),
    }
}

/// The settings changed, or were read: published, and the windows drawn again when what they draw changed.
pub(crate) fn settings_changed(session: &mut Session) {
    let values = session.settings.drawn().values();
    let standard = values.standard_everywhere;
    let appearance = labcraft_diagram::Appearance {
        neutral_blocks: values.neutral_blocks,
        library_colors: values.library_colors,
        by_type: values.by_type,
        channel_color: values.channel_color,
    };
    let names = values.constant_names;
    let drawn_again =
        standard != session.view.now.standard_everywhere || names != session.view.now.constant_names || appearance != session.view.appearance;
    session.view.now.settings = Arc::new(session.settings.stores.clone());
    session.view.now.standard_everywhere = standard;
    session.view.now.constant_names = names;
    session.view.appearance = appearance;
    if drawn_again {
        read_again_if_stale(session);
        draw_all(&mut session.view, false);
    } else {
        session.view.publish();
    }
    // The mode turned on: every tab has its window. Turned off: every window is a tab again (ide.md 9).
    let in_windows = values.functions_in_windows && session.view.opens_windows;
    if in_windows != session.view.now.in_windows {
        session.view.now.in_windows = in_windows;
        if in_windows {
            read_again_if_stale(session);
            window::open_windows(&mut session.view);
        } else {
            window::dock_windows(&mut session.view);
        }
    }
}

/// `view.set_state`: all of it, or nothing.
pub fn set_state(session: &mut Session, params: &Params) -> Result<Value, CommandError> {
    let name = params.text("function")?;
    let Some(state) = params.get("state").and_then(Value::as_object) else {
        return Err(CommandError::of("params.invalid", "state", "`state` is an object"));
    };
    read_again_if_stale(session);
    let view = &mut session.view;
    known(view, name)?;
    let file = file_of(view, name);
    // Read into a copy first.
    let mut of = view.views.get(&file).cloned().unwrap_or_default();
    let (placed, moved) = read_state(state, &mut of)?;
    let which = view.which_shows(name);
    if !moved.is_empty() {
        let drawing = view.last.get(&file).map(|last| last.drawing.clone());
        let overlay = which.as_ref().and_then(|which| view.window(which)).and_then(|window| window.shown.overlay.clone());
        moved_iterations(&mut of, &moved, drawing.as_deref(), overlay.as_deref());
        // An iteration moved: the tabs picked before give way to the arms that the run took, those of this call stay.
        let given: BTreeSet<&str> =
            state.get("arms").and_then(Value::as_object).map(|arms| arms.keys().map(String::as_str).collect()).unwrap_or_default();
        if let Some(overlay) = &overlay {
            of.arms.retain(|structure, _| given.contains(structure.as_str()) || !overlay.taken.contains_key(structure));
        }
    }
    view.views.insert(file.clone(), of);
    if let Some(which) = which {
        // An arm shown or an iteration places nothing: only a structure or a construction unfolded, or a node in
        // another view, draws again.
        if placed {
            return Ok(draw(view, &which, false));
        }
        on_window(view, &which, |view, window| {
            if moved.is_empty() {
                publish_arms(view, window);
                view.publish();
            } else {
                revalue(view, window, false);
            }
        });
        return Ok(view.window(&which).map(|window| window.entry.clone()).unwrap_or(Value::Null));
    }
    Ok(render(view, name, &file).map(|(_, _, entry, _)| entry).unwrap_or(Value::Null))
}

/// After the iterations `moved` were chosen: the loops inside each go to their last iteration in its new one, and a loop
/// put on its last iteration follows the last of the runs to come (notation 6.1; decisions of the owner, 2026-11-13). The
/// counts are those of the values shown, unless a loop around it moved too.
fn moved_iterations(of: &mut ViewOf, moved: &[String], drawing: Option<&Drawing>, overlay: Option<&Overlay>) {
    let mut inside: BTreeSet<String> = BTreeSet::new();
    for key in moved {
        inside.extend(drawing.map(|drawing| labcraft_diagram::loops_inside(drawing, key)).unwrap_or_default());
    }
    for key in &inside {
        if !moved.contains(key) {
            of.iterations.remove(key);
        }
    }
    for key in moved {
        let count = overlay.and_then(|overlay| overlay.loops.iter().find(|(looped, _, _)| looped == key)).map(|(_, count, _)| *count);
        if let (Some(count), Some(&chosen), false) = (count, of.iterations.get(key), inside.contains(key))
            && chosen.saturating_add(1) >= count
        {
            of.iterations.remove(key);
        }
    }
}

/// The arm shown of each structure: the one the developer picked, else the one the run took (notation 6.1).
fn publish_arms(view: &View, window: &mut Window) {
    let mut arms = window.file.as_ref().and_then(|file| view.views.get(file)).map(|of| of.arms.clone()).unwrap_or_default();
    if let Some(overlay) = &window.shown.overlay {
        for (structure, &arm) in &overlay.taken {
            arms.entry(structure.clone()).or_insert(arm);
        }
    }
    window.shown.arms = arms;
}

/// Works out the values of the trace kept over the drawing of a window, at the iterations chosen, and publishes them.
/// With `forget_picks`, an iteration selector moved or another trace arrived: the tabs the developer picked give way to
/// the arms the run took (notation 6.1).
fn revalue(view: &mut View, window: &mut Window, forget_picks: bool) {
    let drawing = window.shown.drawing.clone().filter(|_| window.shown.drawn);
    let file = window.file.clone().unwrap_or_default();
    let choice = Choice { iterations: view.views.get(&file).map(|of| of.iterations.clone()).unwrap_or_default() };
    let overlay = match (drawing, &window.traced.kept) {
        (Some(drawing), Some((trace, judged))) => Some(style::scope(&view.style, || labcraft_diagram::values(&drawing, trace, judged, &choice))),
        _ => None,
    };
    if forget_picks && let (Some(overlay), Some(of)) = (&overlay, view.views.get_mut(&file)) {
        of.arms.retain(|structure, _| !overlay.taken.contains_key(structure));
    }
    window.shown.run = window.traced.kept.as_ref().filter(|_| overlay.is_some()).map(|(trace, _)| (trace.clone(), choice));
    window.shown.overlay = overlay.map(Arc::new);
    window.shown.overlay_generation = view.count();
    publish_arms(view, window);
    view.publish();
}

/// `view.open_trace`: the values of the run of `file` over the function of a window, until that window shows another
/// function; without `file`, those of its last run again (decisions of the owner, 2026-11-13). The window is the one that
/// shows `function`, else the window of the project (decision of the owner, 2026-11-16: the window that has focus,
/// which the IDE names). Returns the `trace` part of `labcraft-diagram/1`, or `null` when the function has no trace.
pub fn open_trace(session: &mut Session, params: &Params) -> Result<Value, CommandError> {
    let opened = match params.str("file") {
        Some(given) => {
            let (path, shown, _) = paths::in_project(&*session.ws, &session.root, given, "file", Wanted::Trace)?;
            Some((path, shown))
        }
        None => None,
    };
    let which = show_trace(session, params.str("function"), opened)?;
    Ok(session
        .view
        .window(&which)
        .and_then(|window| window.shown.trace.as_ref())
        .and_then(|part| serde_json::to_value(part).ok())
        .unwrap_or(Value::Null))
}

/// The values of the run of the trace at `path` over the function of a window (the one that shows `function`, else the
/// window of the project), as `view.open_trace` shows them: a trace that the viewer's window chose anywhere on the
/// disk, which a command cannot name (commands.md 2). Not a command.
pub fn open_trace_at(session: &mut Session, function: Option<&str>, path: PathBuf) -> Result<(), CommandError> {
    let shown = match &session.view.folder {
        Some((folder, _)) if path.starts_with(folder) => slashed(path.strip_prefix(folder).unwrap_or(&path)),
        _ => slashed(&path),
    };
    show_trace(session, function, Some((path, shown))).map(|_| ())
}

/// Shows the values of the trace `opened` by hand, or of the last run, over the function of a window; the window.
fn show_trace(session: &mut Session, function: Option<&str>, opened: Option<(PathBuf, String)>) -> Result<Which, CommandError> {
    read_again_if_stale(session);
    let view = &mut session.view;
    let which = match function {
        Some(function) => view.which_shows(function).ok_or_else(|| {
            CommandError::of("params.invalid", "function", format!("`{function}` is not shown in a window: `view.show_function` shows it"))
        })?,
        None => Which::Main,
    };
    let Some(window) = view.window_mut(&which).filter(|window| window.shown.function.is_some()) else {
        return Err(CommandError::of("params.invalid", "file", "no function is shown: `view.show_function` shows one"));
    };
    window.traced.opened = opened;
    window.traced.due = true;
    look_at_trace_of(session, &which);
    compose_report(&mut session.view);
    Ok(which)
}

/// How many folders above the folder open the viewer looks for the last run of a function (as many as a path holds).
const MAX_ABOVE: usize = 64;

/// The trace of the last run of `function` of `folder` (notation 6.1; decisions of the owner, 2026-11-13): where a
/// session whose root is the folder, or a folder above it, writes it (commands.md 8), as `labcraft-cli run FOLDER` does
/// for the folder itself; from a folder above, both for a run given that `folder` and for one of the function named
/// from the root (`power.check_power`), as an agent names it; the most recent, and at the same time the nearest. Shown
/// from the folder.
fn last_run(ws: &dyn Workspace, folder: &Path, function: &str) -> Option<(PathBuf, String)> {
    let mut best: Option<(PathBuf, String, Option<u128>)> = None;
    for (level, above) in folder.ancestors().enumerate().take(MAX_ABOVE) {
        let below = slashed(folder.strip_prefix(above).unwrap_or(folder));
        let mut candidates = vec![crate::runs::trace_path(&below, function)];
        if !below.is_empty() && below != "." {
            candidates.push(crate::runs::trace_path("", &format!("{}.{function}", below.replace('/', "."))));
        }
        for from_above in candidates {
            let path = above.join(&from_above);
            let Ok(metadata) = ws.metadata(&path) else { continue };
            if metadata.kind != crate::workspace::Kind::File || best.as_ref().is_some_and(|(_, _, time)| metadata.modified <= *time) {
                continue;
            }
            best = Some((path, format!("{}{from_above}", "../".repeat(level)), metadata.modified));
        }
    }
    best.map(|(path, shown, _)| (path, shown))
}

/// A file as it is now.
fn stamp_of(ws: &dyn Workspace, path: &Path) -> Stamp {
    (path.to_path_buf(), ws.metadata(path).ok().map(|metadata| (metadata.len, metadata.modified)))
}

/// The time of day of a time of a file, in UTC, as a short form gives a timestamp (notation 6.1): `14:02Z`.
fn time_of_day(nanoseconds: u128) -> String {
    let minutes = nanoseconds / 60_000_000_000;
    format!("{:02}:{:02}Z", (minutes / 60) % 24, minutes % 60)
}

/// Reads the trace of the function of each window when its drawing is new or the trace changed: the trace opened by
/// hand, or else that of the last run. Whether anything was published. The app calls it after each command and each
/// second (a new run replaces the trace), and the drawing shows meanwhile, without values (`docs/cli.md`, 7.4).
pub fn look_at_trace(session: &mut Session) -> bool {
    let mut published = false;
    for which in session.view.all() {
        published |= look_at_trace_of(session, &which);
    }
    if published {
        compose_report(&mut session.view);
    }
    published
}

/// [`look_at_trace`] for one window, without the report.
fn look_at_trace_of(session: &mut Session, which: &Which) -> bool {
    let ws = &*session.ws;
    on_window(&mut session.view, which, |view, window| look_at_trace_in(ws, view, window)).unwrap_or(false)
}

fn look_at_trace_in(ws: &dyn Workspace, view: &mut View, window: &mut Window) -> bool {
    let (Some(name), Some(file)) = (window.shown.function.clone(), window.file.clone()) else { return false };
    let target = match (&window.traced.opened, &view.folder) {
        (Some(opened), _) => Some(opened.clone()),
        (None, Some((folder, _))) => last_run(ws, folder, &name),
        (None, None) => None,
    };
    let stamp = target.as_ref().map(|(path, _)| stamp_of(ws, path));
    if !window.traced.due && stamp == window.traced.read {
        return false;
    }
    window.traced.due = false;
    // The diagnostics of reading the trace, which join those of the drawing.
    let mut read_report = Report::new(usize::MAX);
    let (mut kept, mut part) = (None, None);
    if let (Some((path, shown)), Some(loaded)) = (&target, &view.loaded)
        && let Some(function) = loaded.functions.iter().find(|function| function.shown == file)
    {
        let drawing = window.shown.drawing.clone().filter(|_| window.shown.drawn);
        // A trace that a run replaces while it is read is read again from its start (`docs/cli.md`, 7.4), a few times.
        let mut before = stamp.clone();
        let mut settled = false;
        for _ in 0..3 {
            // The trace of the attempt before goes first: never two read at once.
            drop(kept.take());
            read_report = Report::new(usize::MAX);
            let written = before.as_ref().and_then(|(_, now)| now.and_then(|(_, time)| time)).map(time_of_day);
            let (read, said) = style::scope(&view.style, || {
                drawings::read_trace(ws, path, shown, drawing.as_deref(), function, loaded, drawings::DEFAULT_TRACE_SIZE, written, &mut read_report)
            });
            (kept, part) = (read.map(|(trace, judged)| (Arc::new(trace), judged)), Some(said));
            let after = Some(stamp_of(ws, path));
            if after == before {
                settled = true;
                break;
            }
            before = after;
        }
        // A trace that kept changing while it was read is read again at the next look.
        window.traced.read = if settled { before } else { None };
    } else {
        window.traced.read = stamp;
    }
    window.trace_report = Some(read_report);
    // Another trace than the one shown last over this file, not over another function: the tabs picked give way to
    // the arms that the run took (notation 6.1).
    let of = view.views.entry(file.clone()).or_default();
    let arrived = window.traced.read.is_some() && of.trace_seen != window.traced.read;
    of.trace_seen.clone_from(&window.traced.read);
    window.traced.kept = kept;
    window.shown.trace = part;
    window.shown.trace_opened = window.traced.opened.is_some();
    revalue(view, window, arrived);
    true
}

/// The report that the window shows: that of the check of the folder, with what drawing the function of each window
/// added (`LC7005`) and what reading its trace added.
fn compose_report(view: &mut View) {
    let Some(checked) = view.checked.clone() else { return };
    // What a function of a library read only adds is no diagnostic of the folder.
    let added: Vec<&Report> = std::iter::once(&view.main)
        .chain(&view.detached)
        .filter(|window| !window.file.as_deref().is_some_and(linked::is_read_only_file))
        .flat_map(|window| [&window.drawing_report, &window.trace_report])
        .flatten()
        .filter(|added| !is_empty(added))
        .collect();
    let report = if added.is_empty() {
        checked
    } else {
        let mut report = (*checked).clone();
        for added in added {
            report.merge(added.clone());
        }
        report.finish();
        Arc::new(report)
    };
    view.now.errors = report.errors();
    view.now.warnings = report.warnings();
    view.now.report = Some(report);
    view.publish();
}

/// A report that says nothing.
fn is_empty(report: &Report) -> bool {
    report.diagnostics().is_empty() && report.errors() == 0 && report.warnings() == 0
}

/// Reads `state` into `of`; whether it changes what placement depends on, and the loops whose iteration it chose.
fn read_state(state: &Map<String, Value>, of: &mut ViewOf) -> Result<(bool, Vec<String>), CommandError> {
    let mut placed = false;
    let mut moved = Vec::new();
    for (part, value) in state {
        let Some(entries) = value.as_object() else {
            return Err(CommandError::of("params.invalid", "state", format!("`state.{part}` is an object of keys")));
        };
        for (key, value) in entries {
            match (part.as_str(), value) {
                ("arms", Value::Number(number)) => {
                    let arm = number
                        .as_u64()
                        .and_then(|arm| usize::try_from(arm).ok())
                        .ok_or_else(|| CommandError::of("params.invalid", "state", format!("`state.arms.{key}` is the rank of an arm, from 0")))?;
                    of.arms.insert(key.clone(), arm);
                }
                ("iterations", Value::Number(number)) => {
                    let iteration = number
                        .as_u64()
                        .ok_or_else(|| CommandError::of("params.invalid", "state", format!("`state.iterations.{key}` is an iteration, from 0")))?;
                    if of.iterations.insert(key.clone(), iteration) != Some(iteration) {
                        moved.push(key.clone());
                    }
                }
                ("unfolded" | "standard", Value::Bool(on)) => {
                    let set = if part == "unfolded" { &mut of.unfolded } else { &mut of.standard };
                    if *on {
                        set.insert(key.clone());
                    } else {
                        set.remove(key);
                        if part == "unfolded" {
                            of.kept_open.remove(key);
                        }
                    }
                    placed = true;
                }
                _ => {
                    let error = CommandError::of("params.invalid", "state", format!("`state.{part}.{key}` is not part of the view state"));
                    return Err(error.expecting(&["arms", "unfolded", "standard", "iterations"]));
                }
            }
        }
    }
    Ok((placed, moved))
}

/// The files changed: reads and checks the folder again and draws the function of each window, its nodes gliding when
/// it is the same file.
pub fn files_changed(session: &mut Session) {
    session.view.stale = false;
    if session.view.folder.is_none() {
        return;
    }
    let before = session.view.main.file.clone();
    load(session);
    follow_moved(session);
    let view = &mut session.view;
    // A function whose file went away is no longer shown; what was kept of a file gone goes too.
    let exists = |name: &String, functions: &[Listed]| functions.iter().any(|listed| listed.function == *name);
    // Those of the libraries read only stay while their library is there.
    let functions: Vec<Listed> = view.all_listed().cloned().collect();
    let types: BTreeSet<String> = view.now.types.iter().chain(&view.now.shipped_types).map(|listed| listed.file.clone()).collect();
    let pages = view.now.libraries.iter().chain(view.now.linked.iter().map(|linked| &linked.page));
    let libraries: BTreeSet<String> = pages.map(|listed| listed.file.clone()).collect();
    let still = |tab: &Opened| match tab {
        Opened::Function(name) => exists(name, &functions),
        Opened::Type(file) => types.contains(file),
        Opened::Library(file) => libraries.contains(file),
    };
    view.now.opened.retain(still);
    // A detached window whose function, type or library went away closes.
    view.detached.retain(|window| window.shown.tab().as_ref().is_some_and(still));
    window::forget_closed(view);
    let files: BTreeSet<&str> = functions.iter().map(|listed| listed.file.as_str()).collect();
    view.views.retain(|file, _| files.contains(file.as_str()));
    view.last.retain(|file, _| files.contains(file.as_str()));
    match view.main.shown.function.clone() {
        // The same file while it is there: a file that breaks keeps its last drawing, even when another file gives the
        // same name.
        Some(name) if before.as_ref().is_some_and(|file| functions.iter().any(|listed| listed.function == name && listed.file == *file)) => {}
        Some(name) if exists(&name, &functions) => choose(view, &name),
        // A type or a library shown while it is there.
        None if view.main.shown.tab().as_ref().is_some_and(still) => {}
        _ => match view.now.opened.first().cloned() {
            Some(tab) => choose_tab(view, &tab),
            None => {
                view.main.shown.set_tab(None);
                view.main.file = None;
            }
        },
    }
    let same = before.is_some() && before == view.main.file;
    draw_one(view, &Which::Main, same);
    // Each detached window, the same way: its file while it gives the function, else the file that gives it now.
    let detached: Vec<(String, Option<String>)> =
        view.detached.iter().filter_map(|window| Some((window.shown.function.clone()?, window.file.clone()))).collect();
    for (name, before) in detached {
        let still = before.as_ref().is_some_and(|file| functions.iter().any(|listed| listed.function == name && listed.file == *file));
        let which = Which::Detached(name.clone());
        if !still && let Some(window) = view.window_mut(&which) {
            window.file = file_for(&functions, &name).map(str::to_owned);
        }
        draw_one(view, &which, still);
    }
    // A file that no window shows lets go of the folder it was drawn in: each file drawn would otherwise keep a whole
    // folder, one per check.
    let shown: BTreeSet<String> = view.main.file.iter().chain(view.detached.iter().filter_map(|window| window.file.as_ref())).cloned().collect();
    for (file, last) in &mut view.last {
        if !shown.contains(file) {
            last.program = None;
        }
    }
    refresh_operator(view);
    compose_report(view);
}

/// Works out the panel of the operator window again, after a check: a window whose function went away closes, as a detached
/// window does.
pub(crate) fn refresh_operator(view: &mut View) {
    let Some(function) = view.now.operator.as_ref().map(|operator| operator.function.clone()) else { return };
    view.publish();
    if !view.now.functions.iter().any(|listed| listed.function == function) {
        view.now.operator = None;
        return;
    }
    let panel = operator_panel(view, &function);
    let generation = view.count();
    let renamed = std::mem::take(&mut view.operator_renamed);
    if let Some(operator) = &mut view.now.operator {
        operator.panel = panel;
        operator.renamed.extend(renamed);
        operator.generation = generation;
    }
}

/// Opens the operator window on `function`, a function of the folder, with its panel.
pub(crate) fn open_operator(view: &mut View, function: String) {
    let opened = view.count();
    view.operator_renamed.clear();
    view.now.operator = Some(Operator { function, opened, panel: None, generation: 0, renamed: Vec::new(), raised: 0 });
    refresh_operator(view);
}

/// The panel of `function` with the starting values of its elements, as the view `Panel` shows it at rest (ide.md 3), from the
/// folder as it was checked; none while the function does not draw. A bug of the tool there leaves the window without its
/// panel, never the session without its state.
fn operator_panel(view: &View, function: &str) -> Option<Arc<[labcraft_diagram::panel::Element]>> {
    let loaded = view.loaded.as_deref()?;
    let file = file_for(&view.now.functions, function)?;
    if !view.now.functions.iter().any(|listed| listed.function == function && listed.file == file && listed.drawable) {
        return None;
    }
    let checked = loaded.checked.as_ref()?;
    let index = *drawings::files_of(Some(checked)).get(file)?;
    // The operator window shows no terminal: their colours are those of any mode.
    let work = || panel_at_rest(checked, index, &loaded.names, false);
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).ok().map(Arc::from)
}

/// Draws with these values of the notation (`--style`, notation 10); the nodes glide to their new places.
pub fn set_style(session: &mut Session, style: Arc<Style>) {
    let view = &mut session.view;
    if *view.style == *style {
        return;
    }
    view.style = style;
    draw_all(view, true);
}

fn read_again_if_stale(session: &mut Session) {
    if session.view.stale {
        files_changed(session);
    }
}

/// Reads and checks the folder open again: the libraries of other folders that changed since the project was last open.
fn load(session: &mut Session) -> Vec<String> {
    let Some((path, shown)) = session.view.folder.clone() else { return Vec::new() };
    let config = &session.config;
    let links = Links::of(session);
    let root = Some(session.root.as_path());
    let loaded = drawings::load_following(&*session.ws, &config.shipped, &path, &config.lib_paths, &config.limits, root, Some(&links));
    let found = links.done();
    let changed = linked::since_last_time(session, found, loaded.report.errors() > 0);
    let view = &mut session.view;
    // The commands of `dependencies` act on the manifest of the root.
    let shown_is_root = shown == ".";
    view.now.folder = loaded.root.as_ref().map(|_| shown);
    view.now.functions = listed(&loaded);
    view.now.types = listed_types(&loaded);
    view.now.libraries = loaded.libraries.clone();
    view.now.linked = if shown_is_root { loaded.linked.clone() } else { Vec::new() };
    let checked = Arc::new(loaded.report.clone());
    view.checked = Some(checked.clone());
    view.now.report = Some(checked);
    view.now.checks = view.now.checks.wrapping_add(1);
    view.now.errors = loaded.report.errors();
    view.now.warnings = loaded.report.warnings();
    view.loaded = Some(Arc::new(loaded));
    view.publish();
    read_linked_again(session);
    changed
}

/// The file that shows the function of this name: when two files give it (`a.b.lcf` and `a/b.lcf`), the first that is
/// drawable.
pub(crate) fn file_for<'a>(functions: &'a [Listed], name: &str) -> Option<&'a str> {
    let matching = || functions.iter().filter(|listed| listed.function == name);
    matching().find(|listed| listed.drawable).or_else(|| matching().next()).map(|listed| listed.file.as_str())
}

/// The file that shows the function of this name, as [`file_for`] gives it: of the folder, else of a library read only.
pub(crate) fn file_named<'a>(view: &'a View, name: &str) -> Option<&'a str> {
    file_for(&view.now.functions, name).or_else(|| file_for(&view.now.shipped, name))
}

/// Shows the function of this name in the window of the project.
fn choose(view: &mut View, name: &str) {
    let file = file_named(view, name).map(str::to_owned);
    let main = &mut view.main;
    // A trace opened by hand is that of one function.
    if main.shown.function.as_deref() != Some(name) {
        main.traced.opened = None;
    }
    main.shown.set_tab(Some(&Opened::Function(name.to_owned())));
    main.file = file;
    if !view.now.opened.iter().any(|opened| opened.is_function(name)) {
        view.now.opened.push(Opened::Function(name.to_owned()));
    }
}

/// Shows this tab in the window of the project: a function as [`choose`] does, a type or a library in the view its tab has.
fn choose_tab(view: &mut View, tab: &Opened) {
    match tab {
        Opened::Function(name) => choose(view, name),
        Opened::Type(_) | Opened::Library(_) => {
            let main = &mut view.main;
            main.traced.opened = None;
            main.shown.set_tab(Some(tab));
            main.file = None;
            if !view.now.opened.contains(tab) {
                view.now.opened.push(tab.clone());
            }
        }
    }
}

fn known(view: &View, name: &str) -> Result<(), CommandError> {
    if view.all_listed().any(|listed| listed.function == name) {
        return Ok(());
    }
    if view.folder.is_none() {
        return Err(CommandError::of("params.invalid", "function", format!("unknown function `{name}`: no folder is open, `view.open` opens one")));
    }
    let names: Vec<&str> = view.all_listed().map(|listed| listed.function.as_str()).take(10).collect();
    Err(CommandError::of(
        "params.invalid",
        "function",
        format!("unknown function `{name}`: not a function of the folder open nor of a library it can read"),
    )
    .expecting(&names))
}

/// The file of the function of this name that the viewer shows for it: the one of its window, when one shows it.
fn file_of(view: &View, name: &str) -> String {
    if let Some(which) = view.which_shows(name)
        && let Some(file) = view.file_shown(&which)
    {
        return file.to_owned();
    }
    file_named(view, name).unwrap_or_default().to_owned()
}

/// The picture of a function in its view state, whether it is drawn, its entry of `diagrams` in `labcraft-diagram/1`,
/// and what drawing it added to the report of the check (`LC7005`, in this view state).
fn render(view: &View, name: &str, file: &str) -> Option<(Arc<Drawing>, bool, Value, Report)> {
    render_in(view, view.loaded_of(file)?, name, file)
}

/// [`render`] over a folder as it was checked: the current one, or the one a file last drew in.
fn render_in(view: &View, loaded: &Loaded, name: &str, file: &str) -> Option<(Arc<Drawing>, bool, Value, Report)> {
    let function = loaded.functions.iter().find(|function| function.shown == file)?;
    let (state, _) = view.state_of(file);
    let files = drawings::files_of(loaded.checked.as_ref());
    // Drawn with the values in force (notation 10).
    style::scope(&view.style, || {
        let mut added = Report::new(usize::MAX);
        let keeping = loaded.report.keeping_from_drawing(&function.shown);
        let (mut drawing, nodes, codes) =
            drawings::drawing_apart(function, loaded.checked.as_ref(), &files, &loaded.names, &state, &DiagramLimits::default(), keeping, &mut added);
        // The block of the function alone and its panel, for a tab that shows the view `Block` or `Panel` (ide.md 3); an
        // export never has them.
        let (mut panel, mut panel_inputs, mut panel_failed) = (None, Vec::new(), false);
        if let (Some(checked), Some(&index)) = (loaded.checked.as_ref(), files.get(file)) {
            if let Some(drawing) = drawing.as_mut()
                && view.shows(name, window::ViewKind::Block)
            {
                // A bug of the tool there leaves the view without its block, and says so; never the session without its
                // drawing.
                let work = || labcraft_diagram::own_block(checked, index, &loaded.names, &state.appearance, &DiagramLimits::default());
                match std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)) {
                    Ok(block) => drawing.block = block.map(Box::new),
                    Err(_) => {
                        let message = format!("internal error, which is a bug of the tool: {}", crate::panics::last_panic());
                        added.push(labcraft_types::Diagnostic::new(Code::Lc0099, message, function.shown.as_str()));
                    }
                }
            }
            // The panel even when the function does not draw: what its file declares, which the view edits (ide.md 3, #611).
            if view.shows(name, window::ViewKind::Panel) {
                // As for the block: a bug of the tool leaves the view without its panel, and says so.
                let by_type = state.appearance.by_type;
                let work =
                    || (panel_at_rest(checked, index, &loaded.names, by_type), labcraft_diagram::panel::own_inputs(checked, index, &loaded.names));
                match std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)) {
                    Ok((elements, inputs)) => (panel, panel_inputs) = (Some(elements), inputs),
                    Err(_) => {
                        panel_failed = true;
                        let message = format!("internal error, which is a bug of the tool: {}", crate::panics::last_panic());
                        added.push(labcraft_types::Diagnostic::new(Code::Lc0099, message, function.shown.as_str()));
                    }
                }
            }
        }
        let drawn = drawing.is_some();
        let mut picture = if is_empty(&added) {
            drawings::picture(function, drawing, &loaded.report)
        } else {
            let mut report = loaded.report.clone();
            report.merge(added.clone());
            drawings::picture(function, drawing, &report)
        };
        (picture.panel, picture.panel_inputs, picture.panel_failed) = (panel, panel_inputs, panel_failed);
        let picture = Arc::new(picture);
        Some((picture, drawn, entry_of(name, file, drawn, nodes, &codes), added))
    })
}

/// The panel of the function of file `index` with the starting values of its elements, as the view `Panel` shows it at rest.
/// `by_type`: as `own_panel` takes it.
fn panel_at_rest(
    checked: &labcraft_check::Checked,
    index: usize,
    names: &labcraft_types::Interner,
    by_type: bool,
) -> Vec<labcraft_diagram::panel::Element> {
    let mut elements = labcraft_diagram::panel::own_panel(checked, index, names, by_type);
    starting_values(&mut elements, checked, index, names);
    elements
}

/// At most this many bytes of the text of the starting value of an element.
const STARTING_LIMIT: usize = 64 * 1024;

/// Gives the elements of a panel their starting values (ide.md 3): its panel lowered alone, as a run would start it, and
/// the values written by the runtime. A function that does not lower, which `check` says why, shows them without values.
fn starting_values(
    elements: &mut [labcraft_diagram::panel::Element],
    checked: &labcraft_check::Checked,
    index: usize,
    names: &labcraft_types::Interner,
) {
    if elements.is_empty() {
        return;
    }
    // Lowering may name what it meets: on a copy, so that the names of the session stay those its check gave.
    let mut names = names.clone();
    let Ok(program) = labcraft_ir::lower_panel(checked, index, &mut names) else { return };
    let mut starting: HashMap<String, labcraft_runtime::report::Starting> =
        labcraft_runtime::report::panel_start(&program, &names, STARTING_LIMIT).into_iter().map(|start| (start.element.clone(), start)).collect();
    for element in elements {
        let Some(start) = starting.remove(&element.name) else { continue };
        element.value = serde_json::from_str(&start.value).ok();
        element.text = start.text;
    }
}

/// Draws the function of each window.
fn draw_all(view: &mut View, glide: bool) {
    for which in view.all() {
        draw_one(view, &which, glide);
    }
    compose_report(view);
}

/// Draws the function of a window; returns its entry of `diagrams` in `labcraft-diagram/1`.
fn draw(view: &mut View, which: &Which, glide: bool) -> Value {
    let entry = draw_one(view, which, glide);
    compose_report(view);
    entry
}

/// [`draw`], without the report: the caller composes it once the windows are drawn.
fn draw_one(view: &mut View, which: &Which, glide: bool) -> Value {
    on_window(view, which, |view, window| draw_in(view, window, glide)).unwrap_or(Value::Null)
}

fn draw_in(view: &mut View, window: &mut Window, glide: bool) -> Value {
    view.publish();
    window.shown.drawing_generation = view.count();
    window.shown.glide = glide;
    let before = window.shown.drawing.clone();
    // The values of the drawing before are not those of this one: they come once its trace is read.
    window.traced.due = true;
    window.shown.drawn = false;
    window.traced.kept = None;
    window.shown.run = None;
    window.trace_report = None;
    if window.shown.overlay.take().is_some() {
        window.shown.overlay_generation = view.count();
    }
    let rendered = match (window.shown.function.clone(), window.file.clone()) {
        (Some(name), Some(file)) if !view.skipped.contains(&name) => {
            if let Some(before) = view.before_drawing {
                before(&name);
            }
            render(view, &name, &file).map(|rendered| (file, rendered))
        }
        _ => None,
    };
    // An element that the panel of the file no longer has leaves the selection: a node stays while its name names one, and an
    // element is known by its name (decision of the owner, 2026-12-05).
    if let (Some(file), false) = (window.file.as_deref(), window.shown.selection.elements.is_empty())
        && let Some(names) = panel_names(view, file)
    {
        window.shown.selection.elements.retain(|name| names.contains(name.as_str()));
    }
    let Some((file, (picture, drawn, entry, added))) = rendered else {
        keep_lines(&mut window.shown.selection, before.as_deref(), None);
        window.shown.drawing = None;
        window.shown.kept = false;
        window.shown.trace = None;
        window.drawing_report = None;
        window.entry = Value::Null;
        return Value::Null;
    };
    window.shown.drawn = drawn;
    let shown = if drawn {
        keep_open(view, &file, &picture);
        view.last
            .insert(file.clone(), Last { drawing: picture.clone(), program: view.loaded_of(&file).cloned(), appearance: view.appearance.clone() });
        window.shown.kept = false;
        picture
    } else if let Some(last) = view.last.get(&file) {
        window.shown.kept = true;
        let (kept, program) = (last.drawing.clone(), last.program.clone());
        let kept = if last.appearance == view.appearance {
            kept
        } else {
            // The file no longer draws, and the reader changed the appearance since: the drawing kept is drawn again in the
            // new one, from the folder it was drawn in (colours and sizes are laid out with it), and it stays the one kept.
            // When it does not draw again, the old one stays, and is not tried again before the next change of appearance.
            let again = program
                .as_deref()
                .zip(window.shown.function.as_deref())
                .and_then(|(program, function)| {
                    if let Some(before) = view.before_drawing {
                        before(function);
                    }
                    render_in(view, program, function, &file)
                })
                .filter(|(_, drawn, _, _)| *drawn)
                .map(|(again, ..)| again);
            let drawing = again.unwrap_or(kept);
            view.last.insert(file.clone(), Last { drawing: drawing.clone(), program, appearance: view.appearance.clone() });
            drawing
        };
        // Patched once per change of the panel: the drawing kept holds it after.
        match with_panel_of(&kept, &picture) {
            Some(patched) => {
                if let Some(last) = view.last.get_mut(&file) {
                    last.drawing = patched.clone();
                }
                patched
            }
            None => kept,
        }
    } else {
        window.shown.kept = false;
        picture
    };
    keep_lines(&mut window.shown.selection, before.as_deref(), Some(&shown));
    window.shown.drawing = Some(shown);
    // The warnings of the drawing (`LC7005`) have no mark: the problems of the viewer list them.
    window.drawing_report = Some(added);
    window.shown.arms = view.views.get(&file).map(|of| of.arms.clone()).unwrap_or_default();
    window.entry = entry.clone();
    entry
}

/// A construction of `file` that `drawing` shows with a hole stays its block once its last hole is filled, whatever fills it,
/// until "Fold" or `view.set_state` folds it (notation 3.1; decision of the owner, 2026-12-25).
fn keep_open(view: &mut View, file: &str, drawing: &Drawing) {
    let mut open = drawing.placed.iter().filter(|placed| placed.has_a_hole).map(|placed| placed.key.clone()).peekable();
    if open.peek().is_some() {
        view.views.entry(file.to_owned()).or_default().kept_open.extend(open);
    }
}

/// The drawing kept of a function that no longer draws, with the panel of its file now, that of `now`: the panel is not the
/// drawing kept, and the view `Panel` edits it (ide.md 3, #611). None when it has that panel already, or when `now` has none
/// because no tab shows the view: the elements selected keep the panel they were read from.
fn with_panel_of(kept: &Arc<Drawing>, now: &Drawing) -> Option<Arc<Drawing>> {
    let asked = now.panel.is_some() || now.panel_failed;
    let same = kept.panel == now.panel && kept.panel_inputs == now.panel_inputs && kept.panel_failed == now.panel_failed;
    if !asked || same {
        return None;
    }
    let mut drawing = Drawing::clone(kept);
    drawing.panel.clone_from(&now.panel);
    drawing.panel_inputs.clone_from(&now.panel_inputs);
    drawing.panel_failed = now.panel_failed;
    Some(Arc::new(drawing))
}

/// The names of the elements of the panel of the file, as the check of the folder reads it; none while the folder is not
/// checked or does not hold the file.
fn panel_names<'a>(view: &'a View, file: &str) -> Option<std::collections::HashSet<&'a str>> {
    let loaded = view.loaded_of(file)?;
    let checked = loaded.checked.as_ref()?;
    let index = *drawings::files_of(loaded.checked.as_ref()).get(file)?;
    let items = checked.files.get(index)?.file.panel.as_ref().map(|section| section.items.as_slice()).unwrap_or_default();
    Some(items.iter().map(|item| loaded.names.resolve(item.name)).collect())
}

/// A node named by its line (`@N`, commands.md 9.2) stays in the selection while the same node, known by its key, starts
/// on that line in the new drawing; otherwise its line names another node now, or none, and it leaves the selection with
/// the wires that reach it (decision of the owner, 2026-11-17).
fn keep_lines(selection: &mut window::Selection, before: Option<&Drawing>, after: Option<&Drawing>) {
    keep_keys(selection, |name| key_of_line(before, name), after);
}

/// [`keep_lines`], from the key that each line named had.
fn keep_keys(selection: &mut window::Selection, before: impl Fn(&str) -> Option<String>, after: Option<&Drawing>) {
    let stays = |name: &str| {
        let key = before(name);
        key.is_some() && key == key_of_line(after, name)
    };
    selection.nodes.retain(|name| !name.starts_with('@') || stays(name));
    selection.wires.retain(|wire| lines_of(&wire.wire).all(stays));
}

/// The key of the node that starts on line N of a drawing, `@N`, whatever its name there; for the line of a `collect` or a `last`
/// (commands.md 9.2), that of its loop and its part.
fn key_of_line(drawing: Option<&Drawing>, name: &str) -> Option<String> {
    let line = name.strip_prefix('@')?.parse::<u32>().ok()?;
    let drawing = drawing?;
    if let Some(node) = drawing.placed.iter().find(|placed| placed.line == line) {
        return Some(node.key.clone());
    }
    let part = drawing.ports.iter().find(|port| port.input && port.name == name && !port.part.is_empty())?;
    Some(format!("{} {}", drawing.placed.get(part.placed?)?.key, part.part))
}

/// The nodes that the name of a wire names by their lines.
fn lines_of(wire: &str) -> impl Iterator<Item = &str> {
    wire.split(|letter: char| !(letter.is_alphanumeric() || letter == '@' || letter == '_')).filter(|piece| piece.starts_with('@'))
}

/// An entry of `diagrams` in `labcraft-diagram/1` (`docs/cli.md`, 7.5), without the path of an SVG.
fn entry_of(name: &str, file: &str, drawn: bool, nodes: Option<u64>, codes: &[Code]) -> Value {
    let codes: Vec<&str> = codes.iter().map(|code| code.as_str()).collect();
    let mut entry = json!({ "function": name, "file": file, "drawn": drawn });
    if let Some(object) = entry.as_object_mut() {
        if let Some(nodes) = nodes {
            object.insert("nodes".to_owned(), json!(nodes));
        }
        if !codes.is_empty() {
            object.insert("codes".to_owned(), json!(codes));
        }
    }
    entry
}

/// The inputs of `function`, as `check` declared them, its element parameters left out: run directly, each is an element
/// of its own (spec 10.1). Gives those with no default, then all of them; none when it did not declare it.
fn inputs(loaded: &Loaded, declared: Option<&DeclaredFunction>) -> (Vec<String>, Vec<String>) {
    let mut needs = Vec::new();
    let mut inputs = Vec::new();
    for param in declared.iter().flat_map(|declared| declared.params.iter()).filter(|param| !param.element) {
        let name = loaded.names.resolve(param.name).to_owned();
        if !param.has_default {
            needs.push(name.clone());
        }
        inputs.push(name);
    }
    (needs, inputs)
}

/// The inputs of `function` that have a default, each with it.
fn defaults(loaded: &Loaded, declared: Option<&DeclaredFunction>) -> Vec<(String, String)> {
    let inputs = declared.into_iter().flat_map(|declared| declared.params.iter().zip(&declared.defaults));
    inputs.filter_map(|(param, default)| Some((loaded.names.resolve(param.name).to_owned(), default.clone()?))).collect()
}

/// The input that the body of `function` reads as what it is not, as `check` found it.
fn misread(loaded: &Loaded, files: &HashMap<&str, usize>, function: &Function) -> Option<(String, bool)> {
    let file = files.get(function.shown.as_str()).and_then(|index| loaded.checked.as_ref()?.files.get(*index))?;
    file.resolved.misread_input().map(|(input, element)| (loaded.names.resolve(input).to_owned(), element))
}

/// Whether `function` reads its panel while it runs, as `check` found it.
fn live(loaded: &Loaded, files: &HashMap<&str, usize>, function: &Function) -> bool {
    let checked = loaded.checked.as_ref();
    files.get(function.shown.as_str()).and_then(|index| checked?.files.get(*index)).is_some_and(|file| file.resolved.reads_panel_live())
}

/// Whether the file of `function` declares an element of a panel, as `check` read it.
fn has_panel(loaded: &Loaded, files: &HashMap<&str, usize>, function: &Function) -> bool {
    let file = files.get(function.shown.as_str()).and_then(|index| loaded.checked.as_ref()?.files.get(*index));
    file.and_then(|file| file.file.panel.as_ref()).is_some_and(|section| !section.items.is_empty())
}

/// `function` as `check` declared it, if it did.
fn declared<'a>(loaded: &'a Loaded, files: &HashMap<&str, usize>, function: &Function) -> Option<&'a DeclaredFunction> {
    let checked = loaded.checked.as_ref()?;
    let library =
        files.get(function.shown.as_str()).and_then(|index| checked.files.get(*index)).and_then(|file| checked.libraries.get(file.library as usize));
    function.name.rsplit('.').next().and_then(|name| loaded.names.find(name)).and_then(|name| library?.functions.get(&name))
}

/// The types of the folder, by their file: those the check read, and each other `.lct` of the folder.
fn listed_types(loaded: &Loaded) -> Vec<ListedType> {
    let mut found: Vec<ListedType> = loaded
        .checked
        .iter()
        .flat_map(|checked| {
            checked.files.iter().filter(|file| checked.libraries.get(file.library as usize).is_some_and(|library| library.checked)).filter_map(
                |file| match &file.file.decl {
                    labcraft_graph::Decl::Type(declared) => {
                        Some(ListedType { name: loaded.names.resolve(declared.name).to_owned(), file: file.shown.clone(), reads: true })
                    }
                    _ => None,
                },
            )
        })
        .collect();
    // A `.lct` of the folder that declares no type it reads, or that does not read: named after its file, so that its
    // tab opens on its text and its errors (ide.md 3). One that the check read in a library it did not judge (a shipped one)
    // reads.
    let read: HashSet<&str> = loaded
        .checked
        .iter()
        .flat_map(|checked| {
            checked.files.iter().filter(|file| matches!(file.file.decl, labcraft_graph::Decl::Type(_))).map(|file| file.shown.as_str())
        })
        .collect();
    let listed: HashSet<String> = found.iter().map(|listed| listed.file.clone()).collect();
    for file in &loaded.type_files {
        if !listed.contains(file) {
            let stem = file.rsplit_once('/').map_or(file.as_str(), |(_, name)| name);
            let reads = read.contains(file.as_str());
            found.push(ListedType { name: stem.strip_suffix(".lct").unwrap_or(stem).to_owned(), file: file.clone(), reads });
        }
    }
    found.sort_by(|a, b| a.file.cmp(&b.file));
    found
}

/// The functions of a folder, with whether each is drawable and the counts of its file.
fn listed(loaded: &Loaded) -> Vec<Listed> {
    let files = drawings::files_of(loaded.checked.as_ref());
    let mut refusals = crate::refusal::Refusals::of(loaded, &files);
    let hashes: HashMap<&str, &str> = loaded.hashes.iter().map(|(file, sha)| (file.as_str(), sha.as_str())).collect();
    loaded
        .functions
        .iter()
        .map(|function: &Function| {
            let counts = loaded.report.counts_of(&function.shown);
            let drawable = files.contains_key(function.shown.as_str()) && loaded.report.keeping_from_drawing(&function.shown).is_empty();
            let declared = declared(loaded, &files, function);
            let (needs, inputs) = inputs(loaded, declared);
            Listed {
                function: function.name.clone(),
                file: function.shown.clone(),
                drawable,
                errors: counts.errors,
                warnings: counts.warnings,
                needs,
                inputs,
                defaults: defaults(loaded, declared),
                misread: misread(loaded, &files, function),
                refused: refusals.of_file(&function.shown),
                // Declared `extern` (spec 4.1): it has no body, so no run starts at it (`LC8113`).
                external: declared.is_some_and(|declared| declared.external),
                live: live(loaded, &files, function),
                panel: has_panel(loaded, &files, function),
                sha: hashes.get(function.shown.as_str()).map(|sha| (*sha).to_owned()),
            }
        })
        .collect()
}
