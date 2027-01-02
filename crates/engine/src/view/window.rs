//! The state of the windows of the IDE that the session holds (`docs/ide.md`; `docs/commands.md`, 6.7, "The window";
//! `docs/architecture.md`, 12.5): the view of each tab, the tab in preview, the detached windows, and for each window
//! its selection and its zoom, and the commands of the window that change them. The layout of the panels is a setting
//! of the user that the window keeps, not a state of the session (`view.toggle_panel`, `view.move_panel`,
//! `view.toggle_area`, `view.toggle_icon`, `view.toggle_help`, `view.reset_bar`, `view.reset_layout`), and so are the lines of `Project`
//! (`view.collapse_project`, `view.show_in_project`); a project is opened by the app, which makes its session (`project.new`, `project.open`), and saved as a zip by the web page
//! (`project.download`).

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::{Published, View, Which, Window, choose_tab, compose_report, draw, draw_one, file_for, known, open_operator, read_again_if_stale};
use crate::edits::{bytes_now, revision};
use crate::error::CommandError;
use crate::history::Author;
use crate::params::Params;
use crate::paths::{self, Wanted};
use crate::registry;
use crate::session::Session;

/// The commands of the window that a session runs only when a window shows it (commands.md 6.7, "The window").
pub const WINDOW_ONLY: &[&str] = &[
    "project.new",
    "project.open",
    "project.download",
    "view.get_state",
    "view.select",
    "view.set_view",
    "view.close_function",
    "view.close_others",
    "view.close_to_the_right",
    "view.close_all",
    "view.move_tab",
    "view.back",
    "view.forward",
    "view.detach",
    "view.dock",
    "view.dock_all",
    "view.toggle_panel",
    "view.move_panel",
    "view.toggle_area",
    "view.toggle_icon",
    "view.collapse_project",
    "view.show_in_project",
    "view.toggle_help",
    "view.reset_bar",
    "view.reset_layout",
    "agents.disconnect",
    "agents.set_policy",
    "agents.answer_consent",
    "agents.answer_project",
    "text.save",
    "text.recovered",
    "text.discard",
];

/// The commands of the window that the window runs itself, never the session: a project is opened by the app, which
/// makes its session; it is downloaded by the web page, which saves the zip that its worker writes from the files of
/// the session (ide.md 12); the layout of the panels is a setting of the user; and the app holds the agents attached.
pub const RUN_BY_THE_WINDOW: &[&str] = &[
    "project.new",
    "project.open",
    "project.download",
    "view.toggle_panel",
    "view.move_panel",
    "view.toggle_area",
    "view.toggle_icon",
    "view.collapse_project",
    "view.show_in_project",
    "view.toggle_help",
    "view.reset_bar",
    "view.reset_layout",
    "agents.disconnect",
    "agents.set_policy",
    "agents.answer_consent",
    "agents.answer_project",
];

/// At most this many items of a selection, in `view.select` and in what `view.get_state` returns *(proposed)*.
pub const MAX_SELECTED: usize = 1_000;

/// A view of a tab (ide.md 3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ViewKind {
    #[default]
    Diagram,
    Text,
    Block,
    /// The front panel of the function (0.6.0).
    Panel,
    /// The form of a type (0.8.0, #277).
    Type,
    /// The page of a library.
    Page,
}

/// The names of the views, for the message of a view that is none.
const VIEW_NAMES: [&str; 6] = ["diagram", "text", "block", "panel", "type", "page"];

impl ViewKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ViewKind::Diagram => "diagram",
            ViewKind::Text => "text",
            ViewKind::Block => "block",
            ViewKind::Panel => "panel",
            ViewKind::Type => "type",
            ViewKind::Page => "page",
        }
    }

    pub fn parse(name: &str) -> Option<ViewKind> {
        match name {
            "diagram" => Some(ViewKind::Diagram),
            "text" => Some(ViewKind::Text),
            "block" => Some(ViewKind::Block),
            "panel" => Some(ViewKind::Panel),
            "type" => Some(ViewKind::Type),
            "page" => Some(ViewKind::Page),
            _ => None,
        }
    }

    /// Whether a split shows these two views side by side, either way round (ide.md 3): `text` with `diagram`, `block`
    /// or `panel`, and `panel` with `diagram`.
    pub fn beside(self, other: ViewKind) -> bool {
        use ViewKind::{Block, Diagram, Panel, Text};
        matches!((self, other), (Text, Diagram | Block | Panel) | (Diagram | Block | Panel, Text) | (Panel, Diagram) | (Diagram, Panel))
    }
}

/// What a tab shows (ide.md 3): a function, by its name; a type, by its file (`Step.lct`), in its form or its text; or a
/// library of the project, by its manifest (`meas/labcraft.toml`), there or not, in its page or the text of its manifest.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Opened {
    Function(String),
    Type(String),
    Library(String),
}

impl Opened {
    /// The function of the tab, when it shows one.
    pub fn function(&self) -> Option<&str> {
        match self {
            Opened::Function(function) => Some(function),
            Opened::Type(_) | Opened::Library(_) => None,
        }
    }

    /// The file of the type of the tab, when it shows one.
    pub fn type_file(&self) -> Option<&str> {
        match self {
            Opened::Type(file) => Some(file),
            Opened::Function(_) | Opened::Library(_) => None,
        }
    }

    /// The manifest of the library of the tab, when it shows one.
    pub fn library_file(&self) -> Option<&str> {
        match self {
            Opened::Library(file) => Some(file),
            Opened::Function(_) | Opened::Type(_) => None,
        }
    }

    /// What names the tab: the name of its function, the file of its type, or the manifest of its library.
    pub fn name(&self) -> &str {
        match self {
            Opened::Function(name) | Opened::Type(name) | Opened::Library(name) => name,
        }
    }

    /// The parameter by which a command of the window names the tab: `function` or `file`.
    pub fn parameter(&self) -> &'static str {
        match self {
            Opened::Function(_) => "function",
            Opened::Type(_) | Opened::Library(_) => "file",
        }
    }

    /// The parameters of a command of the window that names the tab.
    pub fn params(&self) -> Value {
        let mut params = Map::new();
        params.insert(self.parameter().to_owned(), Value::String(self.name().to_owned()));
        Value::Object(params)
    }

    /// The command that shows the tab: `view.show_function` for a function, `view.show_file` for a type and a library.
    pub fn show_command(&self) -> &'static str {
        match self {
            Opened::Function(_) => "view.show_function",
            Opened::Type(_) | Opened::Library(_) => "view.show_file",
        }
    }

    pub fn is_function(&self, name: &str) -> bool {
        self.function() == Some(name)
    }

    pub fn is_type(&self, file: &str) -> bool {
        self.type_file() == Some(file)
    }
}

/// The tab of a function is its name, as the tabs were named before types had one: `opened == ["main", "gain"]`.
impl PartialEq<&str> for Opened {
    fn eq(&self, name: &&str) -> bool {
        self.is_function(name)
    }
}

/// The views of the tab of a function.
pub const VIEWS_OF_A_FUNCTION: &[ViewKind] = &[ViewKind::Diagram, ViewKind::Text, ViewKind::Block, ViewKind::Panel];

/// The views of a tab, by what it shows (ide.md 3): a function has the three of M1 and its panel, a type its form and its
/// text, a library its page and the text of its manifest, both without a split.
pub fn views_of(opened: &Opened) -> &'static [ViewKind] {
    match opened {
        Opened::Function(_) => VIEWS_OF_A_FUNCTION,
        Opened::Type(_) => &[ViewKind::Type, ViewKind::Text],
        Opened::Library(_) => &[ViewKind::Page, ViewKind::Text],
    }
}

/// The view of the tab of the type of `file`, or of the library of this manifest (ide.md 3): the last one chosen while its
/// tab is open; else its form or its page, or its text when the file does not read.
pub fn view_of_file(published: &Published, file: &str) -> ViewKind {
    if let Some(chosen) = published.file_views.get(file) {
        return *chosen;
    }
    if let Some(library) = published.library_of(file) {
        return if library.unread.is_none() { ViewKind::Page } else { ViewKind::Text };
    }
    let reads = published.types.iter().chain(&published.shipped_types).find(|listed| listed.file == file).is_some_and(|listed| listed.reads);
    if reads { ViewKind::Type } else { ViewKind::Text }
}

/// How a tab shows its function: a view, and a second one beside it (ide.md 3).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tab {
    pub view: ViewKind,
    pub split: Option<ViewKind>,
    /// The share of the tab given to the first view of the split, above 0 and below 1 (`view.set_view` with `divider`);
    /// [`HALVES`] without a split.
    pub divider: f64,
}

impl Default for Tab {
    fn default() -> Self {
        Tab { view: ViewKind::Diagram, split: None, divider: HALVES }
    }
}

/// Where the line of a split stands until it is moved, and where a double-click on it puts it back (ide.md 3).
pub const HALVES: f64 = 0.5;

/// The selection of a window, in the function it shows, named as the editing commands name what they edit
/// (commands.md 9.2).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    pub function: String,
    pub nodes: Vec<String>,
    /// With the arm of a `yield` that the name alone does not tell apart.
    pub wires: Vec<labcraft_types::WireName>,
    pub terminals: Vec<String>,
    /// The elements of the panel of the function (spec 10), named by their names.
    pub elements: Vec<String>,
}

impl Selection {
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty() && self.wires.is_empty() && self.terminals.is_empty() && self.elements.is_empty()
    }

    /// The selection as a window holds it: one of nothing names no function.
    pub(super) fn or_none(self) -> Selection {
        if self.is_empty() { Selection::default() } else { self }
    }

    /// How many items it holds, all lists together.
    pub fn len(&self) -> usize {
        self.nodes.len() + self.wires.len() + self.terminals.len() + self.elements.len()
    }
}

/// The view of the tab of a function: the diagram until it is set.
pub fn tab_of(published: &Published, function: &str) -> Tab {
    published.tabs.get(function).copied().unwrap_or_default()
}

/// What the window keeps of the tabs once some closed: a tab closed has no view, no preview, no selection.
pub(super) fn forget_closed(view: &mut View) {
    let detached: Vec<String> = view.detached_functions().map(str::to_owned).collect();
    let now = &mut view.now;
    let opened = &now.opened;
    let open = |function: &String| opened.iter().any(|opened| opened.is_function(function)) || detached.contains(function);
    now.tabs.retain(|function, _| open(function));
    let in_windows: Vec<Opened> = view.detached.iter().filter_map(|window| window.shown.tab()).collect();
    now.file_views.retain(|file, _| opened.iter().chain(&in_windows).any(|tab| tab.function().is_none() && tab.name() == file));
    view.zooms.retain(|function, _| open(function));
    if now.preview.as_ref().is_some_and(|preview| !opened.contains(preview)) {
        now.preview = None;
    }
    if !opened.iter().any(|opened| opened.is_function(&view.main.shown.selection.function)) {
        view.main.shown.selection = Selection::default();
    }
}

/// `view.show_function` or `view.show_file` with `preview`: the tab shown in preview takes the place of the tab in
/// preview before it (ide.md 3); a tab shown without `preview` stays.
pub(super) fn place_tab(view: &mut View, tab: &Opened, preview: bool) {
    if !preview {
        keep(view, tab);
        return;
    }
    let now = &mut view.now;
    if now.opened.contains(tab) {
        return;
    }
    if let Some(before) = now.preview.take()
        && let Some(at) = now.opened.iter().position(|opened| *opened == before)
        && let Some(slot) = now.opened.get_mut(at)
    {
        *slot = tab.clone();
        // The tab replaced is closed: its view and its selection go with it.
        forget_closed(view);
    }
    view.now.preview = Some(tab.clone());
}

/// A tab stays: it is no longer the one in preview.
fn keep(view: &mut View, tab: &Opened) {
    view.now.preview.take_if(|preview| preview == tab);
}

/// What the tab in preview showed before a command of the user that names its file to change it.
pub(crate) struct Edited {
    file: String,
    revision: String,
}

/// The tab in preview, when `command`, run by the user, names its file to change it: by `file`, by `path`, by the `folder` of a
/// library, or by the `file` of a command of a batch. A file that a command changes besides the one it names (a caller, for
/// `function.rename`) does not count.
pub(crate) fn preview_named(session: &Session, author: &Author, command: &str, params: &Value) -> Option<Edited> {
    let preview = session.view.now.preview.as_ref()?;
    if *author != Author::User || !registry::command(command).is_some_and(|command| command.undoable) {
        return None;
    }
    let file = file_of_opened(&session.view.now, preview)?;
    if let Opened::Library(_) = preview {
        let (_, folder) = paths::existing_in_project(&*session.ws, &session.root, params.get("folder")?.as_str()?, "folder", Wanted::Folder).ok()?;
        let (path, shown, _) =
            paths::in_project(&*session.ws, &session.root, &labcraft_check::manifest::shown(&folder), "folder", Wanted::Manifest).ok()?;
        // A library may have no manifest yet.
        let bytes = bytes_now(session, &path).ok()?.unwrap_or_default();
        return (shown == file).then(|| Edited { file: shown, revision: revision(&bytes) });
    }
    let of_batch = params.get("commands").and_then(Value::as_array).into_iter().flatten().filter_map(|command| command.get("params")?.get("file"));
    // Each path judged once: the commands of a batch mostly name the same file.
    let named: BTreeSet<&str> = params.get("file").into_iter().chain(params.get("path")).chain(of_batch).filter_map(Value::as_str).collect();
    let path = named.into_iter().find_map(|given| {
        let (path, shown) = paths::existing_in_project(&*session.ws, &session.root, given, "file", Wanted::File).ok()?;
        (shown == file).then_some(path)
    })?;
    let bytes = bytes_now(session, &path).ok()??;
    Some(Edited { file: file.to_owned(), revision: revision(&bytes) })
}

/// The command wrote `wrote`, each file with its revision: the tab in preview stays when its file changed (ide.md 3), under its
/// new name after a rename. A file deleted keeps no tab.
pub(crate) fn keep_edited(view: &mut View, before: &Edited, wrote: &[(String, Option<String>)]) {
    let changed = wrote.iter().any(|(file, now)| *file == before.file && now.as_ref() != Some(&before.revision));
    // A library renamed takes its manifest with its folder: the tab has followed it, and the file is not written at its old place.
    let moved = matches!(&view.now.preview, Some(Opened::Library(file)) if *file != before.file);
    if !(changed || moved) || wrote.iter().all(|(_, now)| now.is_none()) {
        return;
    }
    if let Some(tab) = view.now.preview.take() {
        // A jump, as when a double click keeps it, but for a tab behind another: the user did not go to it.
        if view.main.shown.shows(&tab) {
            super::jumps::leave(view, &tab);
        }
        view.publish();
    }
}

/// Shows a tab in the window of its own that it has, or that it opens in while every function has its window (ide.md 9);
/// whether it is there: a tab of the window of the project stays a tab until it is closed. A window is never a preview.
pub(super) fn show_in_window(view: &mut View, tab: &Opened) -> bool {
    if view.detached_at_tab(tab).is_some() {
        return true;
    }
    if !view.now.in_windows || view.now.opened.contains(tab) {
        return false;
    }
    let window = window_for(view, tab);
    push_window(view, window);
    forget_closed(view);
    draw_detached(view, tab);
    true
}

/// Every tab of the window of the project goes to a window of its own, in their order, the one shown last: the mode was
/// turned on (ide.md 9). None is a preview any more.
pub(super) fn open_windows(view: &mut View) {
    let shown = view.main.shown.tab();
    let main = std::mem::take(&mut view.main);
    for tab in std::mem::take(&mut view.now.opened).into_iter().filter(|tab| shown.as_ref() != Some(tab)) {
        add_window(view, &tab);
    }
    if shown.is_some() {
        push_window(view, main);
    }
    forget_closed(view);
    compose_report(view);
    view.publish();
}

/// One more window, on a tab that no window shows, its function drawn.
pub(super) fn add_window(view: &mut View, tab: &Opened) {
    let window = window_for(view, tab);
    push_window(view, window);
    if let Opened::Function(name) = tab {
        draw_one(view, &Which::Detached(name.clone()), false);
    }
}

/// One more detached window, with a number of its own.
fn push_window(view: &mut View, mut window: Window) {
    window.shown.window = view.count();
    view.detached.push(window);
}

/// A new window that shows a tab, not drawn yet.
fn window_for(view: &View, tab: &Opened) -> Window {
    match tab {
        Opened::Function(name) => Window {
            shown: super::Shown { function: Some(name.clone()), ..super::Shown::default() },
            file: super::file_named(view, name).map(str::to_owned),
            ..Window::default()
        },
        Opened::Type(file) => Window { shown: super::Shown { type_file: Some(file.clone()), ..super::Shown::default() }, ..Window::default() },
        Opened::Library(file) => Window { shown: super::Shown { library: Some(file.clone()), ..super::Shown::default() }, ..Window::default() },
    }
}

/// Draws what the window of a tab shows: a type and a library have no drawing.
fn draw_detached(view: &mut View, tab: &Opened) {
    match tab {
        Opened::Function(name) => {
            draw(view, &Which::Detached(name.clone()), false);
        }
        Opened::Type(_) | Opened::Library(_) => {
            compose_report(view);
            view.publish();
        }
    }
}

/// The tab that a command of the window names, by `function` or by `file` (one of them): a function of the folder, a type by
/// its file, or a library by its manifest (`view.show_file`, `view.close_function`, `view.set_view`, `view.detach`, `view.dock`).
pub(super) fn named(view: &View, params: &Params) -> Result<Opened, CommandError> {
    match (params.str("function"), params.str("file")) {
        (Some(_), Some(_)) => Err(CommandError::of("params.invalid", "file", "a tab is named by `function` or by `file`, not both")),
        (Some(name), None) => known(view, name).map(|()| Opened::Function(name.to_owned())),
        (None, Some(file)) => tab_of_file(view, file),
        (None, None) => Err(CommandError::of("params.missing", "function", "`function` or `file` names the tab")),
    }
}

/// The tab of a file of the folder open: the function it gives, its type, or the library of its manifest.
fn tab_of_file(view: &View, file: &str) -> Result<Opened, CommandError> {
    if let Some(tab) = view.now.tab_of_file(file) {
        return Ok(tab);
    }
    let files: Vec<&str> = view
        .now
        .functions
        .iter()
        .map(|listed| listed.file.as_str())
        .chain(view.now.types.iter().map(|listed| listed.file.as_str()))
        .take(10)
        .collect();
    let why = if labcraft_check::manifest::is_one(file) {
        "is the manifest of no library of the folder open: the root of a project has no page"
    } else {
        "is no function and no type of the folder open"
    };
    Err(CommandError::of("params.invalid", "file", format!("`{file}` {why}")).expecting(&files))
}

/// Whether the tab is open, among the tabs of the window of the project or in a window of its own.
pub(super) fn is_open(view: &View, tab: &Opened) -> bool {
    view.now.opened.contains(tab) || view.detached_at_tab(tab).is_some()
}

/// The file of a function that a tab shows: when two files give its name (`a.b.lcf` and `a/b.lcf`), the first that is
/// drawable, as `view.show_function` chooses it.
pub fn file_of_tab<'a>(published: &'a Published, function: &str) -> Option<&'a str> {
    file_for(&published.functions, function).or_else(|| file_for(&published.shipped, function))
}

/// The file that a tab shows: that of its function, as [`file_of_tab`] gives it, that of its type, or the manifest of its library.
pub fn file_of_opened<'a>(published: &'a Published, tab: &'a Opened) -> Option<&'a str> {
    match tab {
        Opened::Function(function) => file_of_tab(published, function),
        Opened::Type(file) | Opened::Library(file) => Some(file),
    }
}

/// The tabs of the window of the project lost the one at `at`, which it showed: the next tab is shown, else the one
/// before it, else none.
fn show_next(view: &mut View, at: usize) {
    let next = view.now.opened.get(at).or_else(|| at.checked_sub(1).and_then(|before| view.now.opened.get(before))).cloned();
    match next {
        Some(next) => choose_tab(view, &next),
        None => view.main = Window::default(),
    }
    draw(view, &Which::Main, false);
}

/// What `view.close_function`, `view.detach` and `view.dock` return: the function that the window of the project shows,
/// or `null` when it shows the start page, a type or a library (`view.get_state` says which).
fn shown_now(view: &View) -> Value {
    json!({ "shown": view.main.shown.function })
}

/// `view.close_function`: closes the tab of a function or of a type; when it was shown, the next tab is, else the one
/// before it. A tab in a window of its own closes with its window (decision of the owner, 2026-11-16).
pub fn close_function(session: &mut Session, params: &Params) -> Result<Value, CommandError> {
    read_again_if_stale(session);
    let view = &mut session.view;
    let tab = named_open(view, params)?;
    if view.remove_detached_tab(&tab).is_some() {
        forget_closed(view);
        compose_report(view);
        return Ok(shown_now(view));
    }
    let at = position_of(view, &tab, "has no tab open")?;
    view.now.opened.remove(at);
    forget_closed(view);
    if view.main.shown.tab().as_ref() == Some(&tab) {
        show_next(view, at);
    } else {
        view.publish();
    }
    Ok(shown_now(view))
}

/// The tab that a command that closes it names: as [`named`], but a tab whose function or type went away names nothing
/// of the folder, and is named as it was.
fn named_open(view: &View, params: &Params) -> Result<Opened, CommandError> {
    named(view, params).or_else(|error| match (params.str("function"), params.str("file")) {
        (Some(name), None) => Ok(Opened::Function(name.to_owned())),
        (None, Some(file)) if file.ends_with(".lct") => Ok(Opened::Type(file.to_owned())),
        (None, Some(file)) if labcraft_check::manifest::is_one(file) => Ok(Opened::Library(file.to_owned())),
        _ => Err(error),
    })
}

/// Where the tab is among the tabs of the window of the project; else `params.invalid`, `` `NAME` `` followed by
/// `missing`, with the tabs open.
fn position_of(view: &View, tab: &Opened, missing: &str) -> Result<usize, CommandError> {
    view.now.opened.iter().position(|opened| opened == tab).ok_or_else(|| {
        let opened: Vec<&str> = view.now.opened.iter().map(Opened::name).take(10).collect();
        CommandError::of("params.invalid", tab.parameter(), format!("`{}` {missing}", tab.name())).expecting(&opened)
    })
}

/// The tabs that `view.close_others`, `view.close_to_the_right` and `view.close_all` close, among the tabs of the
/// window of the project (ide.md 3).
#[derive(Clone, Copy)]
pub enum Closing {
    /// All but the tab named.
    Others,
    /// Those after the tab named.
    ToTheRight,
    /// All of them.
    All,
}

/// `view.close_others`, `view.close_to_the_right` and `view.close_all`: close tabs of the window of the project as
/// `view.close_function` closes one; the tabs of the detached windows are not among them (ide.md 3). When the tab shown
/// is closed, the tab named is shown, or none after `view.close_all`. Returns `{ "shown" }`.
pub fn close_tabs(session: &mut Session, params: &Params, closing: Closing) -> Result<Value, CommandError> {
    read_again_if_stale(session);
    let view = &mut session.view;
    let named_at = |view: &View| -> Result<(Opened, usize), CommandError> {
        let tab = named_open(view, params)?;
        let at = position_of(view, &tab, "has no tab among the tabs of the window of the project")?;
        Ok((tab, at))
    };
    let (kept, retained) = match closing {
        Closing::All => (None, Vec::new()),
        Closing::Others => {
            let (tab, _) = named_at(view)?;
            (Some(tab.clone()), vec![tab])
        }
        Closing::ToTheRight => {
            let (tab, at) = named_at(view)?;
            (Some(tab), view.now.opened.iter().take(at + 1).cloned().collect())
        }
    };
    let shown = view.main.shown.tab();
    let shown_closed = shown.as_ref().is_some_and(|shown| view.now.opened.contains(shown) && !retained.contains(shown));
    view.now.opened = retained;
    forget_closed(view);
    if shown_closed {
        match &kept {
            Some(tab) => choose_tab(view, tab),
            None => view.main = Window::default(),
        }
        draw(view, &Which::Main, false);
    } else {
        view.publish();
    }
    Ok(shown_now(view))
}

/// `view.move_tab`: moves a tab of the window of the project to the place `to` among its tabs, the first being 0, as the
/// user drags it there (ide.md 3); the tabs between move by one. The tab shown stays shown. Returns `{ "before" }`, the
/// place it had.
pub fn move_tab(session: &mut Session, params: &Params) -> Result<Value, CommandError> {
    read_again_if_stale(session);
    let view = &mut session.view;
    let tab = named_open(view, params)?;
    let at = position_of(view, &tab, "has no tab among the tabs of the window of the project")?;
    let last = view.now.opened.len().saturating_sub(1);
    let to =
        params.u64("to").and_then(|to| usize::try_from(to).ok()).filter(|to| *to <= last).ok_or_else(|| {
            CommandError::of("params.invalid", "to", format!("the window of the project has {} tabs: `to` is 0 to {last}", last + 1))
        })?;
    if to != at {
        let moved = view.now.opened.remove(at);
        view.now.opened.insert(to, moved);
        view.publish();
    }
    Ok(json!({ "before": at }))
}

/// `view.detach`: moves the tab of a function or of a type into a window of its own (ide.md 9). The tab shown takes its
/// window with it: its drawing, its values, its selection and its zoom; the window of the project shows the next tab. A
/// tab already in a window of its own stays there. Returns `{ "shown" }`, the function that the window of the project
/// shows.
pub fn detach(session: &mut Session, params: &Params) -> Result<Value, CommandError> {
    read_again_if_stale(session);
    let view = &mut session.view;
    let tab = named(view, params)?;
    if view.detached_at_tab(&tab).is_some() {
        return Ok(shown_now(view));
    }
    let Some(at) = view.now.opened.iter().position(|opened| *opened == tab) else {
        let part = tab.parameter();
        return Err(CommandError::of("params.invalid", part, format!("`{}` has no tab open: `view.show_file` opens it", tab.name())));
    };
    view.now.opened.remove(at);
    // A tab in its own window is kept: it is no longer a preview.
    super::jumps::leave(view, &tab);
    keep(view, &tab);
    let shown = view.main.shown.tab().as_ref() == Some(&tab);
    let window = if shown { std::mem::take(&mut view.main) } else { window_for(view, &tab) };
    push_window(view, window);
    forget_closed(view);
    if shown {
        show_next(view, at);
    } else {
        draw_detached(view, &tab);
    }
    Ok(shown_now(view))
}

/// `view.operator_window`: opens the operator window of a function, by default that of the tab shown (ide.md 9). One per
/// project: a call shows the function asked in it. A window of the run, not of a tab: no tab opens, moves or closes. Returns
/// `{ "function" }`.
pub fn operator_window(session: &mut Session, params: &Params) -> Result<Value, CommandError> {
    read_again_if_stale(session);
    let view = &mut session.view;
    let function =
        match params.get("function").and_then(Value::as_str) {
            Some(function) => function.to_owned(),
            None => view.main.shown.function.clone().ok_or_else(|| {
                CommandError::of("params.invalid", "function", "the window of the project shows no function: name one in `function`")
            })?,
        };
    known(view, &function)?;
    // A window of the run: never of a shipped function, which no run starts at.
    if !view.now.functions.iter().any(|listed| listed.function == function) {
        return Err(CommandError::of(
            "params.invalid",
            "function",
            format!("`{function}` is a function of a library that is read only here: no run starts there"),
        ));
    }
    match &mut view.now.operator {
        // Open already: it comes to the front.
        Some(operator) if operator.function == function => {
            operator.raised = operator.raised.wrapping_add(1);
            view.publish();
        }
        _ => open_operator(view, function.clone()),
    }
    Ok(json!({ "function": function }))
}

/// `view.close_operator_window`: closes the operator window; no tab closes and no run stops (ide.md 9). Returns
/// `{ "function" }`, the function it showed, or `null` when none was open.
pub fn close_operator_window(session: &mut Session) -> Value {
    let view = &mut session.view;
    let closed = view.now.operator.take().map(|operator| operator.function);
    if closed.is_some() {
        view.publish();
    }
    json!({ "function": closed })
}

/// `view.dock`: moves the tab of a detached function or type back among the tabs of the window of the project, as its
/// last tab, shown there with what its window showed. A tab there already stays. Not while every function has its window.
/// Returns `{ "shown" }`.
pub fn dock(session: &mut Session, params: &Params) -> Result<Value, CommandError> {
    read_again_if_stale(session);
    let view = &mut session.view;
    let tab = named(view, params)?;
    if view.now.opened.contains(&tab) {
        return Ok(shown_now(view));
    }
    docks(view)?;
    let Some(window) = view.remove_detached_tab(&tab) else {
        let part = tab.parameter();
        return Err(CommandError::of(
            "params.invalid",
            part,
            format!("`{}` is not in a window of its own: `view.detach` moves it there", tab.name()),
        ));
    };
    view.now.opened.push(tab);
    view.main = window;
    forget_closed(view);
    compose_report(view);
    Ok(shown_now(view))
}

/// Whether a window can be a tab again: not while every function has its window (ide.md 9), which the mode turned off ends for
/// all of them.
fn docks(view: &View) -> Result<(), CommandError> {
    if view.now.in_windows {
        let why = "every function has its window: with the setting `view.functions_in_windows` off, each is a tab again";
        return Err(CommandError::new("command.not_enabled", why));
    }
    Ok(())
}

/// `view.dock_all`: every detached tab is back among those of the window of the project (ide.md 9). Returns `{ "shown" }`.
pub fn dock_all(session: &mut Session) -> Result<Value, CommandError> {
    read_again_if_stale(session);
    let view = &mut session.view;
    docks(view)?;
    dock_windows(view);
    Ok(shown_now(view))
}

/// Every detached window is a tab again, after those of the window of the project, in their order. That window shows the tab
/// that it showed; with none, the one where the user works, else that of the last window, with what its window showed.
pub(super) fn dock_windows(view: &mut View) {
    let mut windows = std::mem::take(&mut view.detached);
    view.now.opened.extend(windows.iter().filter_map(|window| window.shown.tab()));
    if view.main.shown.tab().is_none() && !windows.is_empty() {
        let working = view.working.as_ref().and_then(|tab| windows.iter().position(|window| window.shown.shows(tab)));
        view.main = windows.remove(working.unwrap_or(windows.len() - 1));
    }
    forget_closed(view);
    compose_report(view);
    view.publish();
}

/// `view.set_view`.
pub fn set_view(session: &mut Session, params: &Params) -> Result<Value, CommandError> {
    let asked = params.text("view")?;
    let split = params.str("split");
    let Some(first) = ViewKind::parse(asked) else {
        return Err(CommandError::of("params.invalid", "view", format!("unknown view `{asked}`")).expecting(&VIEW_NAMES));
    };
    let second = match split {
        None => None,
        Some(other) => match ViewKind::parse(other) {
            Some(other) => Some(other),
            None => {
                return Err(CommandError::of("params.invalid", "split", format!("unknown view `{other}`")).expecting(&VIEW_NAMES));
            }
        },
    };
    if let Some(second) = second
        && !first.beside(second)
    {
        let message = format!(
            "`{}` cannot be beside `{}`: a split shows `text` with `diagram`, `block` or `panel`, or `panel` with `diagram`",
            second.as_str(),
            first.as_str()
        );
        return Err(CommandError::of("params.invalid", "split", message));
    }
    // Where the line of the split stands (ide.md 3): a share of the tab, so only with a split.
    let divider = params.get("divider").and_then(Value::as_f64);
    if let Some(divider) = divider {
        if second.is_none() {
            return Err(CommandError::of("params.invalid", "divider", "`divider` places the line of a split: give `split` too"));
        }
        if !(divider > 0.0 && divider < 1.0) {
            return Err(CommandError::of("params.invalid", "divider", format!("`divider` is above 0 and below 1 ({divider} given)")));
        }
    }
    read_again_if_stale(session);
    let view = &mut session.view;
    let named = named(view, params)?;
    if !is_open(view, &named) {
        let part = named.parameter();
        return Err(CommandError::of("params.invalid", part, format!("`{}` has no tab open: `view.show_file` opens it", named.name())));
    }
    // A type has its form and its text (ide.md 3).
    let views = views_of(&named);
    if let Some(other) = std::iter::once(first).chain(second).find(|kind| !views.contains(kind)) {
        let part = if other == first { "view" } else { "split" };
        let names: Vec<&str> = views.iter().map(|kind| kind.as_str()).collect();
        return Err(CommandError::of("params.invalid", part, format!("`{}` has no view `{}`", named.name(), other.as_str())).expecting(&names));
    }
    let name = match &named {
        Opened::Function(name) => name,
        Opened::Type(file) | Opened::Library(file) => return set_file_view(view, file, first, second.is_some()),
    };
    let name = name.as_str();
    // The same split asked again keeps its line; another split, or one view, starts at the halves.
    let old = tab_of(&view.now, name);
    let kept = if (old.view, old.split) == (first, second) { old.divider } else { HALVES };
    let divider = if second.is_some() { divider.unwrap_or(kept) } else { HALVES };
    let tab = Tab { view: first, split: second, divider };
    // `tabs` holds only the tabs whose view is not the diagram alone.
    // The drawing holds the block alone and the panel only for a tab that shows them: drawn again when the tab comes to one.
    let extras = |view: &View| [ViewKind::Block, ViewKind::Panel].map(|kind| view.shows(name, kind));
    let shown_before = extras(view);
    let before = if tab == Tab::default() { view.now.tabs.remove(name) } else { view.now.tabs.insert(name.to_owned(), tab) }.unwrap_or_default();
    if extras(view).iter().zip(shown_before).any(|(now, before)| *now && !before)
        && let Some(which) = view.which_shows(name)
    {
        draw(view, &which, false);
    } else if before != tab {
        view.publish();
    }
    Ok(
        json!({ "before": { "view": before.view.as_str(), "split": before.split.map(ViewKind::as_str), "divider": before.split.map(|_| before.divider) } }),
    )
}

/// `view.set_view` on the tab of a type or of a library: its form or its page, or its text, never both (ide.md 3), kept while
/// its tab is open.
fn set_file_view(view: &mut View, file: &str, kind: ViewKind, split: bool) -> Result<Value, CommandError> {
    if split {
        return Err(CommandError::of("params.invalid", "split", format!("the tab of a type or of a library shows one view: `{file}`")));
    }
    let before = view_of_file(&view.now, file);
    view.now.file_views.insert(file.to_owned(), kind);
    if before != kind {
        view.publish();
    }
    Ok(json!({ "before": { "view": before.as_str(), "split": null, "divider": null } }))
}

/// `view.select`: the selection of the window that shows the function.
pub fn select(session: &mut Session, params: &Params) -> Result<Value, CommandError> {
    let name = params.text("function")?;
    // Counted before each is read.
    if params.get("wires").and_then(Value::as_array).is_some_and(|given| given.len() > MAX_SELECTED) {
        return Err(CommandError::of("params.invalid", "wires", format!("at most {MAX_SELECTED} items are selected at once")));
    }
    let wires = crate::edits::wire_names(params, "wires")?.unwrap_or_default();
    let mut lists = Vec::new();
    let mut count = wires.len();
    for part in ["nodes", "terminals", "elements"] {
        let given = params.get(part).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
        count = count.saturating_add(given.len());
        if count > MAX_SELECTED {
            return Err(CommandError::of("params.invalid", part, format!("at most {MAX_SELECTED} items are selected at once")));
        }
        let mut names = Vec::with_capacity(given.len());
        for value in given {
            let Some(text) = value.as_str() else {
                return Err(CommandError::of("params.invalid", part, format!("`{part}` is a list of names")));
            };
            names.push(text.to_owned());
        }
        lists.push(names);
    }
    read_again_if_stale(session);
    known(&session.view, name)?;
    // The selection is that of a window, in the function it shows (decisions of the owner, 2026-11-16).
    let Some(which) = session.view.which_shows(name) else {
        let shown = session.view.main.shown.function.as_deref().unwrap_or("none");
        return Err(CommandError::of(
            "params.invalid",
            "function",
            format!("`{name}` is not shown in a window (the window of the project shows `{shown}`): `view.show_function` shows it"),
        ));
    };
    // The wires as the drawing names them, which the canvas finds again (commands.md 9.2).
    let mut wires = wires;
    if let [nodes, terminals, elements] = lists.as_slice() {
        let file = session.view.file_shown(&which).map(str::to_owned);
        wires = crate::edits::selectable(session, file.as_deref(), nodes, &wires, terminals, elements)?;
    }
    let view = &mut session.view;
    let mut lists = lists.into_iter();
    let selection = Selection {
        function: name.to_owned(),
        nodes: lists.next().unwrap_or_default(),
        wires,
        terminals: lists.next().unwrap_or_default(),
        elements: lists.next().unwrap_or_default(),
    };
    let Some(window) = view.window_mut(&which) else { return Err(CommandError::internal("the window of the function went away")) };
    window.shown.selection = selection.or_none();
    let count = window.shown.selection.len();
    view.publish();
    Ok(json!({ "selected": count }))
}

/// `view.get_state`: the window of the project, then each detached window, which has the one tab of its function.
pub fn get_state(session: &Session) -> Value {
    let view = &session.view;
    let now = &view.now;
    let tab_entry = |opened: &Opened| match opened {
        Opened::Function(function) => {
            let tab = tab_of(now, function);
            let file = file_of_tab(now, function);
            json!({ "kind": "function", "function": function, "file": file, "view": tab.view.as_str(), "split": tab.split.map(ViewKind::as_str), "divider": tab.split.map(|_| tab.divider) })
        }
        Opened::Type(file) | Opened::Library(file) => {
            let kind = if opened.library_file().is_some() { "library" } else { "type" };
            json!({ "kind": kind, "function": null, "file": file, "view": view_of_file(now, file).as_str(), "split": null, "divider": null })
        }
    };
    let selected = |list: &[String]| list.iter().take(MAX_SELECTED).cloned().collect::<Vec<_>>();
    // A wire by its name, or with its arm (commands.md 9.2).
    let wires_of = |list: &[labcraft_types::WireName]| list.iter().take(MAX_SELECTED).cloned().collect::<Vec<_>>();
    let selection_of = |window: &Window| {
        let selection = Some(&window.shown.selection).filter(|selection| window.shown.function.as_deref() == Some(selection.function.as_str()));
        let (nodes, wires, terminals, elements) = selection
            .map(|selection| (selected(&selection.nodes), wires_of(&selection.wires), selected(&selection.terminals), selected(&selection.elements)))
            .unwrap_or_default();
        json!({ "nodes": nodes, "wires": wires, "terminals": terminals, "elements": elements })
    };
    let main = &view.main;
    let shown = main.shown.tab().and_then(|tab| now.opened.iter().position(|opened| *opened == tab));
    let mut windows = vec![json!({
        "tabs": now.opened.iter().map(tab_entry).collect::<Vec<_>>(),
        "shown": shown,
        "selection": selection_of(main),
        "zoom": main.shown.function.as_ref().and_then(|function| view.zooms.get(function)),
    })];
    for window in &view.detached {
        let Some(tab) = window.shown.tab() else { continue };
        let zoom = tab.function().and_then(|function| view.zooms.get(function));
        windows.push(json!({ "tabs": [tab_entry(&tab)], "shown": 0, "selection": selection_of(window), "zoom": zoom }));
    }
    let gesture = view.gesture.map(crate::Gesture::as_str);
    let operator = now.operator.as_ref().map(|operator| &operator.function);
    json!({ "windows": windows, "operator": operator, "gesture": gesture, "truncated": false })
}
