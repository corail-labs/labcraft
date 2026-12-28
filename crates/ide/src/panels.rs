//! The panels of the window (ide.md 4), as 1a has them, but the tree of `Project` (`project.rs`): its fields; `Palette`, the functions
//! the project can call, searched; `Problems`, the diagnostics by file, error first; `Run`, the trace of the function shown.
//! Each shows the window it is given, the one that has focus. `Inspector` is in `inspect.rs`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, OnceLock};

use egui::RichText;
use kit_shell::behind::{self, Behind};
use kit_shell::icon::{self, Icon};
use kit_shell::icon_bar::Badge;
use kit_shell::lines;
use labcraft_diagram::{CallBlock, Drawing, StructureKind};
use labcraft_editor::Dragged;
use labcraft_editor::insertion::{self, Catalog, EntryKind};
use labcraft_editor::sources::in_front;
use labcraft_engine::drawings::TracePart;
use labcraft_engine::settings::Stores;
use labcraft_engine::view::{Opened, Published, Shown};
use labcraft_types::Severity;
use labcraft_types::listing::Typed;
use labcraft_types::printed::{diagnostic_line, printable_line};
use serde_json::{Value, json};

use crate::console::{Console, RunTab};
use crate::context::{line_clicked, line_from, line_menu};
use crate::grid;
use crate::help_on::{self, On, Said, Topic};
use crate::host::{Host, Reply};
use crate::messages::{Notice, Offer};
use crate::running::RunOn;

/// What a panel asks the window for.
#[derive(Clone, Debug, PartialEq)]
pub enum Asked {
    /// Show this function: in preview after a single click, kept after a double one (ide.md 3).
    Show { function: String, preview: bool },
    /// Show the type of this file in its tab, in the view the tab has (ide.md 3), in preview or not as `Show`.
    ShowFile { file: String, preview: bool },
    /// Bring this tab to the front: a press in it, seen beside the one shown. No jump: the user was there.
    Front(Opened),
    /// Show this tab, kept, and give it the keyboard: Enter or a double click on its line in `Project` (ide.md 4).
    Enter(Opened),
    /// Show the type of this file in its tab, on its view `Text`, and this place of its text, lines and columns from 1: a
    /// click in `Problems`.
    ShowTypeAt { file: String, at: Option<(u32, u32)> },
    /// Show this function, and in its view `Text` this place of its file, lines and columns from 1: a click in
    /// `Problems`.
    ShowAt { function: String, file: String, line: u32, column: u32 },
    /// Show the function or the type of this file on its view `Text`, which offers back the text kept of it.
    ShowText { file: String },
    /// `Open the file` of a line of LabCraft in `Problems`: this file of the disk.
    OpenFile(std::path::PathBuf),
    /// A command of the session.
    Command(String, Value),
    /// A command of the session on what the drawing of `function` shows, from its `Inspector`: refused while the drawing is one
    /// kept, which is not the file (ide.md 3).
    OnDrawing { function: String, id: String, params: Value },
    /// An action of the window (`ide.*`).
    Window(&'static str),
    /// The help of this, shown with the keyboard: `Help` of a context menu (ide.md 4).
    Help(Box<Topic>),
    /// This address, in the browser.
    Link(String),
    /// This panel shown and brought forward: "Show in Problems" of the band of a drawing kept (ide.md 3).
    Reveal(crate::pane::Pane),
    /// Show `Run`, on this function: a click on the message that says its run.
    RevealRun(String),
    /// `function.create` of `path`, then the function shown once the session lists it (ide.md 4).
    NewFunction { path: String },
    /// `type.create` of `path` with `definition` (ide.md 4; decision of the owner, 2026-11-19).
    NewType { path: String, definition: String },
    /// The list of types, for the definition of the new type of `path`: an alias of the type chosen.
    PickDefinition { path: String },
    /// `function.rename` or `type.rename` of `file` to `name` (ide.md 4).
    Rename { file: String, name: String },
    /// `file.delete` of the file of a function or a type, without a question: undo puts it back (ide.md 4).
    Delete { file: String },
    /// This function shown, then run, as `Run` of its tab does (ide.md 4).
    Run { function: String },
    /// The list of types of `terminal` of the function of `file` (notation 2.4): for a new one when `add`, with its default.
    PickType { file: String, terminal: String, default: Option<String>, add: bool },
    /// What the runs of the window run on, chosen in `Run` (ide.md 4).
    RunOn(crate::running::RunOn),
    /// This tab shown, then moved into a window of its own: "Open in a window" of a line of `Project` (ide.md 4).
    OpenInWindow(Opened),
}

impl Asked {
    /// Shows this tab, in preview or kept.
    pub(crate) fn show(tab: &Opened, preview: bool) -> Asked {
        match tab {
            Opened::Function(function) => Asked::Show { function: function.clone(), preview },
            Opened::Type(file) => Asked::ShowFile { file: file.clone(), preview },
        }
    }

    /// Shows a tab in preview, in place of the preview before it.
    pub(crate) fn is_preview(&self) -> bool {
        matches!(self, Asked::Show { preview: true, .. } | Asked::ShowFile { preview: true, .. })
    }
}

/// The field of a name among the lines of `Project`, the last thing drawn in `ui`: as high and as wide as a line, its icon and
/// its text where theirs are.
fn name_field(ui: &mut egui::Ui, glyph: Icon, name: &mut String, hint: &str, enabled: bool) -> egui::text_edit::TextEditOutput {
    ui.spacing_mut().item_spacing.x = 0.0;
    icon::leading(ui, glyph, ui.visuals().text_color());
    corners_of_a_line(ui);
    let field = egui::TextEdit::singleline(name).hint_text(hint).margin(egui::Margin::symmetric(4, 2));
    if !enabled {
        ui.disable();
    }
    field.align(egui::Align2::LEFT_CENTER).desired_width(f32::INFINITY).show(ui)
}

/// The fields drawn next in `ui` have the corners of the lines around them.
fn corners_of_a_line(ui: &mut egui::Ui) {
    let widgets = &mut ui.visuals_mut().widgets;
    for state in [&mut widgets.noninteractive, &mut widgets.inactive, &mut widgets.hovered, &mut widgets.active, &mut widgets.open] {
        state.corner_radius = egui::CornerRadius::same(kit_shell::lines::RADIUS);
    }
}

/// The field of "New function" or "New type" in the tree of `Project` (ide.md 4): the folder it writes in, from the
/// root of the project, the name typed, for a type the choice of what it is once the name is given, and why the last one
/// was refused.
#[derive(Clone, Debug, Default)]
pub struct NewFunction {
    pub folder: Option<String>,
    pub name: String,
    /// A type: none while its name is typed, then the choice of what it is.
    choices: Option<Choices>,
    pub is_type: bool,
    pub error: Option<String>,
    /// Sent, and the answer not back yet.
    pub pending: bool,
    /// `Save` enters it at the next frame that shows it.
    entered: bool,
    focused: bool,
    behind: Behind,
}

/// What a new type is, one of [`CHOICES`], under its name.
#[derive(Clone, Copy, Debug)]
struct Choices {
    /// The one that has the keyboard, or had it last.
    at: usize,
    keyboard: Keyboard,
}

/// Whether [`Choices`] have the keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Keyboard {
    /// They take it once nothing is in front of them.
    Wanted,
    Held,
    /// The user went elsewhere in the window.
    Left,
}

/// The choices of a new type, and the definition that each writes: an alias takes its own in the list of types. The grammar
/// wants a member in a struct and in an enum (spec 14).
const CHOICES: [(&str, Icon, Option<&str>); 3] =
    [("Struct", Icon::Table, Some("struct { value: f64 }")), ("Enum", Icon::Menu, Some("enum { Pass, Fail }")), ("Alias…", Icon::Forward, None)];

/// The keys of [`Choices`]: Escape too, or egui would take the keyboard from them before they read it.
const CHOICE_KEYS: egui::EventFilter = egui::EventFilter { tab: false, horizontal_arrows: true, vertical_arrows: true, escape: true };

impl Choices {
    /// The choices once the name is ended, in the frame that ends it. A click elsewhere ended it for what was clicked, which
    /// keeps the keyboard: its next Enter or Space would write a type.
    fn after_name(ui: &egui::Ui) -> Choices {
        let clicked = ui.input(|input| input.pointer.any_pressed() || input.pointer.any_click());
        Choices { at: 0, keyboard: if clicked { Keyboard::Left } else { Keyboard::Wanted } }
    }

    fn id(at: usize) -> egui::Id {
        egui::Id::unique(("new-type-choice", at))
    }

    /// Follows who has the keyboard: the choices have it again after what came in front of them, a dialog, the command
    /// palette or a list, and not after a click elsewhere. Whether they have it now.
    fn follow(&mut self, ui: &egui::Ui) -> bool {
        if let Some(at) = (0..CHOICES.len()).find(|at| ui.memory(|memory| memory.has_focus(Self::id(*at)))) {
            (self.at, self.keyboard) = (at, Keyboard::Held);
            return in_front(ui.ctx(), ui.layer_id());
        }
        if self.keyboard == Keyboard::Held {
            let covered = !in_front(ui.ctx(), ui.layer_id()) || behind::taken(ui);
            self.keyboard = if covered { Keyboard::Wanted } else { Keyboard::Left };
        }
        false
    }

    /// Gives the keyboard to the choice `at`, from the next frame on.
    fn focus(&mut self, ui: &egui::Ui, at: usize) {
        (self.at, self.keyboard) = (at, Keyboard::Held);
        ui.memory_mut(|memory| memory.request_focus_with_filter(Self::id(at), CHOICE_KEYS));
        ui.ctx().request_repaint();
    }

    /// The keys, while a choice has the keyboard: the choice taken, or `Err` for Escape.
    fn keys(&mut self, ui: &egui::Ui) -> Result<Option<usize>, ()> {
        let places = CHOICES.map(|_| lines::Place { depth: 0, open: None, stop: true });
        while let Some((key, _, repeat)) = lines::next_key(ui, &[egui::Key::Enter, egui::Key::Space, egui::Key::Escape]) {
            match key {
                egui::Key::Escape => return Err(()),
                // Not the Enter still held that ended the name.
                egui::Key::Enter | egui::Key::Space if repeat => {}
                egui::Key::Enter | egui::Key::Space => return Ok(Some(self.at)),
                _ => {
                    if let Some(lines::Step::Go(to)) = lines::step(&places, self.at, key, places.len()) {
                        self.focus(ui, to);
                    }
                }
            }
        }
        Ok(None)
    }
}

impl NewFunction {
    /// It holds a name typed and not written yet (the gesture lock, architecture 12.5). The choice of what a type is waits
    /// for the user, and nothing typed waits with it.
    pub fn typing(&self) -> bool {
        self.folder.is_some() && (self.pending || (self.choices.is_none() && !self.name.trim().is_empty()))
    }

    /// `Save` (ide.md 2): enters the name at the next frame that shows its field, with what is typed by then, as Enter
    /// does; `false` takes that back, when no frame showed it. It makes no choice for a type.
    pub fn enter(&mut self, enter: bool) {
        self.entered = enter && self.folder.is_some() && !self.pending && self.choices.is_none();
    }

    /// Entered, now or at the next frame, and the answer not back yet.
    pub fn waiting(&self) -> bool {
        self.pending || self.entered
    }

    /// Opens the field in `folder` (`""` for the root).
    pub fn open(&mut self, folder: &str) {
        *self = NewFunction { folder: Some(folder.to_owned()), ..NewFunction::default() };
    }

    /// Opens the field of a new type in `folder` (`""` for the root): its name, then what it is.
    pub fn open_type(&mut self, folder: &str) {
        *self = NewFunction { folder: Some(folder.to_owned()), is_type: true, ..NewFunction::default() };
    }

    pub fn close(&mut self) {
        *self = NewFunction::default();
    }

    /// The command refused the name: the field or the choices stay, with the message.
    pub fn refused(&mut self, message: &str) {
        self.pending = false;
        self.focused = false;
        if let Some(choices) = &mut self.choices {
            choices.keyboard = Keyboard::Wanted;
        }
        self.error = Some(message.to_owned());
    }

    /// The path of the file of the name typed, in its folder.
    fn path(&self, folder: &str) -> String {
        let extension = if self.is_type { ".lct" } else { ".lcf" };
        let name = self.name.trim();
        let file = format!("{}{extension}", name.strip_suffix(extension).unwrap_or(name));
        if folder.is_empty() { file } else { format!("{folder}/{file}") }
    }

    /// What a new type is, under its name: a click or Enter takes a choice, Up and Down go from one to the next, Escape
    /// closes them.
    fn choices_ui(&mut self, ui: &mut egui::Ui, folder: &str) -> Option<Asked> {
        let mut choices = self.choices?;
        ui.horizontal(|ui| {
            icon::leading(ui, Icon::File, ui.visuals().text_color());
            ui.label(format!("type {}", self.name.trim()));
        });
        let keyed = choices.follow(ui);
        let mut taken = None;
        if keyed && !self.pending {
            match choices.keys(ui) {
                Ok(chosen) => taken = chosen,
                Err(()) => {
                    self.close();
                    return None;
                }
            }
        }
        let group = egui::UiBuilder::new().accessibility_role(egui::accesskit::Role::Group);
        ui.scope_builder(group, |ui| {
            ui.ctx().accesskit_node_builder(ui.unique_id(), |node| node.set_label(format!("What the type {} is", self.name.trim())));
            if self.pending {
                ui.disable();
            }
            let (room, _) = lines::room(ui, CHOICES.len());
            for (at, (name, icon, _)) in CHOICES.into_iter().enumerate() {
                let (depth, tone) = (0, lines::Tone::Plain);
                let line = lines::Line { depth, icon, name, note: None, tone, strong: false, open: None, shown: false, mark: None };
                let id = Choices::id(at);
                let response = lines::show(ui, id, lines::place(room, at), &line);
                // Not a line of the tree, for the readers of the screen.
                ui.ctx().accesskit_node_builder(id, |node| {
                    node.set_role(egui::accesskit::Role::Button);
                    node.clear_level();
                    node.clear_selected();
                });
                if response.has_focus() {
                    ui.memory_mut(|memory| memory.set_focus_lock_filter(id, CHOICE_KEYS));
                }
                if response.clicked() {
                    taken = Some(at);
                }
            }
            // After they are drawn: the key that ended the name, or closed what was in front, is not for them.
            if choices.keyboard == Keyboard::Wanted && in_front(ui.ctx(), ui.layer_id()) && !behind::taken(ui) && ui.input(|input| input.focused) {
                choices.focus(ui, choices.at);
                ui.scroll_to_rect(room, None);
            }
            // A click gives no keyboard by itself: it is here once the list of types is closed.
            if let Some(at) = taken {
                choices.focus(ui, at);
            }
        });
        self.choices = Some(choices);
        let (_, _, definition) = CHOICES.get(taken?)?;
        let path = self.path(folder);
        self.error = None;
        Some(match definition {
            Some(definition) => {
                self.pending = true;
                Asked::NewType { path, definition: (*definition).to_owned() }
            }
            None => Asked::PickDefinition { path },
        })
    }

    /// The field, in the folder it is for: Enter asks for the function, or goes on to what a type is; Escape
    /// closes it.
    pub(crate) fn ui(&mut self, ui: &mut egui::Ui) -> Option<Asked> {
        let folder = self.folder.clone()?;
        if self.choices.is_some() {
            let waits = |new: &NewFunction| new.choices.is_some_and(|choices| choices.keyboard == Keyboard::Wanted);
            let waited = waits(self);
            let asked = self.choices_ui(ui, &folder);
            if let Some(error) = &self.error {
                let why = ui.label(RichText::new(error.as_str()).small().color(ui.visuals().error_fg_color));
                // In sight with the choices, which take the keyboard back.
                if waited && !waits(self) {
                    why.scroll_to_me(None);
                }
            }
            return asked;
        }
        let mut asked = None;
        ui.horizontal(|ui| {
            let (glyph, hint) = if self.is_type { (Icon::File, "name of the type") } else { (Icon::Diagram, "name of the function") };
            let output = name_field(ui, glyph, &mut self.name, hint, !self.pending);
            let response = &output.response.response;
            // A name refused under the command palette, or a list in use, leaves its search the keyboard.
            if !self.focused && in_front(ui.ctx(), ui.layer_id()) && (self.error.is_none() || !behind::taken(ui)) {
                response.request_focus();
                // Its folder may be out of sight, when the `+` of the header or a menu of the bar opened it.
                response.scroll_to_me(None);
                self.focused = true;
            }
            let left = self.behind.follow(ui, &output);
            let entered = std::mem::take(&mut self.entered);
            if entered {
                response.surrender_focus();
            }
            if (entered || left) && !self.pending {
                let name = self.name.trim();
                if ui.input(|input| input.key_pressed(egui::Key::Escape)) || name.is_empty() {
                    self.close();
                } else if self.is_type {
                    // What it is next, under the name.
                    self.choices = Some(Choices::after_name(ui));
                    self.error = None;
                } else {
                    let path = self.path(&folder);
                    self.pending = true;
                    self.error = None;
                    asked = Some(Asked::NewFunction { path });
                }
            }
        });
        if let Some(error) = &self.error {
            ui.label(RichText::new(error.as_str()).small().color(ui.visuals().error_fg_color));
        }
        asked
    }
}

/// The field in place of a function or a type renamed in the tree of `Project` (ide.md 4): its file, the name typed,
/// and why the last one was refused.
#[derive(Clone, Debug, Default)]
pub struct Renaming {
    pub file: Option<String>,
    pub name: String,
    pub error: Option<String>,
    /// Sent, and the answer not back yet.
    pub pending: bool,
    /// `Save` enters it at the next frame that shows it.
    entered: bool,
    focused: bool,
    behind: Behind,
    /// The name it opened with.
    old: String,
}

impl Renaming {
    /// Opens the field on the line of `file`, with the name it has.
    pub fn open(&mut self, file: &str, name: &str) {
        *self = Renaming { file: Some(file.to_owned()), name: name.to_owned(), old: name.to_owned(), ..Renaming::default() };
    }

    /// It holds a name typed and not written yet (the gesture lock, architecture 12.5).
    pub fn typing(&self) -> bool {
        self.file.is_some() && (self.pending || self.name.trim() != self.old)
    }

    /// `Save` (ide.md 2): enters the field at the next frame that shows it, with what is typed by then, as Enter does.
    /// `false` takes that back, when no frame showed it.
    pub fn enter(&mut self, enter: bool) {
        self.entered = enter && self.file.is_some() && !self.pending;
    }

    /// Entered, now or at the next frame, and the answer not back yet.
    pub fn waiting(&self) -> bool {
        self.pending || self.entered
    }

    pub fn close(&mut self) {
        *self = Renaming::default();
    }

    pub fn refused(&mut self, message: &str) {
        self.pending = false;
        self.focused = false;
        self.error = Some(message.to_owned());
    }

    /// The name that the line has once the field is closed: the one asked for, or else the one it had.
    pub(crate) fn outcome(&self) -> &str {
        if self.pending { self.name.trim() } else { &self.old }
    }

    /// Whether it is open on the line of `file`.
    pub(crate) fn on(&self, file: &str) -> bool {
        self.file.as_deref() == Some(file)
    }

    /// The field on the line: Enter asks for the rename, Escape or a name left as it was closes it.
    pub(crate) fn ui(&mut self, ui: &mut egui::Ui, glyph: Icon, old: &str) -> Option<Asked> {
        let file = self.file.clone()?;
        let mut asked = None;
        ui.horizontal(|ui| {
            let output = name_field(ui, glyph, &mut self.name, "", !self.pending);
            let response = &output.response.response;
            // A name refused under the command palette, or a list in use, leaves its search the keyboard.
            if !self.focused && in_front(ui.ctx(), ui.layer_id()) && (self.error.is_none() || !behind::taken(ui)) {
                response.request_focus();
                self.focused = true;
            }
            let left = self.behind.follow(ui, &output);
            let entered = std::mem::take(&mut self.entered);
            if entered {
                response.surrender_focus();
            }
            if (entered || left) && !self.pending {
                let name = self.name.trim().to_owned();
                if ui.input(|input| input.key_pressed(egui::Key::Escape)) || name.is_empty() || name == old {
                    self.close();
                } else {
                    self.pending = true;
                    self.error = None;
                    asked = Some(Asked::Rename { file, name });
                }
            }
        });
        if let Some(error) = &self.error {
            ui.label(RichText::new(error.as_str()).small().color(ui.visuals().error_fg_color));
        }
        asked
    }
}

/// An entry of `functions.list`.
#[derive(Clone, Debug, PartialEq)]
pub struct Callable {
    /// With its library, as a call from another one writes it: `visa.open`, or `settle` for the project itself.
    pub name: String,
    pub library: String,
    /// `function` or `type`.
    pub kind: String,
    pub signature: String,
    pub doc: Option<String>,
    /// The session left its documentation out of an answer too long: the window does not know it.
    pub doc_left_out: bool,
    /// Its file as reports show it (`<labcraft>/visa/open.lcf` for a shipped one); none for a primitive.
    pub file: Option<String>,
    /// Its inputs and outputs, or the fields, variants or alias of a type.
    pub typed: Typed,
}

impl Callable {
    fn read(entry: &Value) -> Option<Callable> {
        let text = |key: &str| entry.get(key).and_then(Value::as_str).map(str::to_owned);
        Some(Callable {
            name: text("name")?,
            library: text("library").unwrap_or_default(),
            kind: text("kind").unwrap_or_default(),
            signature: text("signature").unwrap_or_default(),
            doc: text("doc"),
            doc_left_out: entry.get("doc").is_some_and(|doc| !doc.is_string()),
            file: text("file"),
            typed: serde_json::from_value(entry.clone()).unwrap_or_default(),
        })
    }

    /// Of a shipped library, read only (ide.md 4): a primitive, which has no file, or a file under `<labcraft>/`.
    pub fn shipped(&self) -> bool {
        !self.library.is_empty() && self.file.as_deref().is_none_or(labcraft_engine::shipped::is_shipped_file)
    }

    /// Its help, as a line of the tree shows it on hover: its signature, then its documentation, then its file.
    pub fn help(&self) -> String {
        let mut help = self.signature.clone();
        for more in [self.doc.as_deref(), self.file.as_deref()].into_iter().flatten().filter(|more| !more.is_empty()) {
            help.push_str("\n\n");
            help.push_str(more);
        }
        help
    }
}

/// What `Palette` keeps: the list of `functions.list`, asked again after each check.
#[derive(Default)]
pub struct Callables {
    pub list: Vec<Callable>,
    pub truncated: bool,
    /// The check it was listed for (`Published::checks`): a new check lists again.
    checks: Option<u64>,
    asked: Option<Reply>,
    pub failure: Option<String>,
    pub search: String,
    /// The catalog of quick insertion and of the palette, read from the list (notation 2.6).
    pub catalog: Arc<Catalog>,
    /// The error categories that the functions listed make, each once, in order: the list of the category of an
    /// `errors.make` (notation 2.7).
    pub categories: Vec<String>,
    /// The block of the function being dragged from the palette, asked of `functions.block` once for the drag: the
    /// canvas draws it as the ghost once the reply comes (notation 2.5), and never waits for it.
    ghost: Option<GhostAsked>,
    /// Why the last block asked for a ghost did not read: the ghost stayed a box. Never shown in the panel, which says
    /// what `functions.list` says.
    pub ghost_unread: Option<String>,
    /// The blocks of the grid of the palette (ide.md 4).
    blocks: Blocks,
}

/// How many times its size on the canvas a block is drawn in the grid of the palette (ide.md 4).
const GRID_ZOOM: f32 = 1.25;
/// The most blocks one `functions.block` of the grid asks for *(proposed)*: about the cells a palette shows at once.
const BATCH: usize = 64;

/// The file, the check and the settings that the drawings of the grid are drawn for.
type DrawnFor = (String, u64, Arc<Stores>);

fn same(one: &DrawnFor, other: &DrawnFor) -> bool {
    one.0 == other.0 && one.1 == other.1 && (Arc::ptr_eq(&one.2, &other.2) || *one.2 == *other.2)
}

/// The drawings of the grid of the palette (ide.md 4), by call, as `functions.block` with `names` draws them in
/// `file`: those of the cells shown, asked at the next frame, a batch at a time, and asked again after a check, a change
/// of the settings or of the file, the drawing before still shown until the new one comes. Until a drawing comes, its
/// cell is a box; the frame never waits for it (architecture 12.7).
#[derive(Default)]
struct Blocks {
    /// The file they are drawn in, as the palette gave it at this frame, or else the list of quick insertion.
    file: Option<String>,
    /// What the drawings of `fresh` were drawn for.
    drawn_for: Option<DrawnFor>,
    /// Each call answered, and its drawing; none for a call that gives no block, whose cell is a neutral box.
    drawn: HashMap<String, Option<Drawing>>,
    /// The calls answered for `drawn_for`.
    fresh: HashSet<String>,
    /// The calls of a batch that failed for `drawn_for`: asked again once it changes, so that a session that keeps failing, as
    /// on a file that does not read, is not asked at every frame.
    failed: HashSet<String>,
    /// The calls whose cells the palette showed at its last frame, each once, in the order shown.
    wanted: Vec<String>,
    /// The batch asked, its calls, and what it was asked for.
    asked: Option<(Reply, Vec<String>, DrawnFor)>,
}

impl Blocks {
    /// The drawing of the block of `entry`: none until it comes, and for a type.
    fn of(&self, entry: &insertion::Entry) -> Option<&Drawing> {
        self.drawn.get(&entry.call).and_then(Option::as_ref).filter(|_| entry.kind == EntryKind::Function)
    }

    /// The reply of the batch asked, once it comes; then the next batch, of the cells shown whose drawing is not fresh.
    fn refresh(&mut self, host: &dyn Host, checks: u64, settings: &Arc<Stores>) {
        let wanted = std::mem::take(&mut self.wanted);
        let Some(file) = self.file.take() else { return };
        let now = (file.clone(), checks, settings.clone());
        if !self.drawn_for.as_ref().is_some_and(|before| same(before, &now)) {
            // The drawings of the cells shown stay until theirs come; the others go.
            self.drawn.retain(|call, _| wanted.contains(call));
            self.fresh.clear();
            self.failed.clear();
            self.drawn_for = Some(now.clone());
        }
        if let Some((reply, calls, asked_for)) = &self.asked {
            let Some(result) = reply.take() else { return };
            // A reply for what is no longer drawn is shown until the new one comes, and asked again.
            let current = same(asked_for, &now);
            match result {
                Ok(value) => {
                    let drawings = value.get("drawings").and_then(Value::as_object);
                    for call in calls {
                        // A drawing that does not read is a neutral box, as one that the session does not give.
                        let drawing = drawings.and_then(|drawings| drawings.get(call)).cloned();
                        self.drawn.insert(call.clone(), drawing.and_then(|drawing| serde_json::from_value(drawing).ok()));
                        if current {
                            self.fresh.insert(call.clone());
                        }
                    }
                }
                Err(_) if current => self.failed.extend(calls.iter().cloned()),
                Err(_) => {}
            }
            self.asked = None;
        }
        let calls: Vec<String> = wanted.into_iter().filter(|call| !self.fresh.contains(call) && !self.failed.contains(call)).take(BATCH).collect();
        if !calls.is_empty() {
            self.asked = Some((host.send("functions.block", json!({ "names": calls, "file": file })), calls, now));
        }
    }

    /// The drawing of `call` is wanted at this frame.
    fn want(&mut self, call: &str) {
        if !self.wanted.iter().any(|wanted| wanted == call) {
            self.wanted.push(call.to_owned());
        }
    }

    /// A call whose cell shows waits for a batch that no frame will ask, unless one comes: the next frame asks it.
    fn waiting(&self) -> bool {
        self.asked.is_none() && self.wanted.iter().any(|call| !self.fresh.contains(call) && !self.failed.contains(call))
    }
}

/// The block that a drag from the palette asks for: the function, the file it would be added to, where its reply goes,
/// and the reply once asked.
struct GhostAsked {
    call: String,
    file: String,
    block: Arc<OnceLock<CallBlock>>,
    reply: Option<Reply>,
}

impl Callables {
    pub fn refresh(&mut self, host: &dyn Host, checks: u64, settings: &Arc<Stores>) {
        self.ask_ghost(host);
        self.blocks.refresh(host, checks, settings);
        if self.checks != Some(checks) && self.asked.is_none() {
            self.checks = Some(checks);
            self.asked = Some(host.send("functions.list", json!({ "docs": true })));
        }
        let Some(result) = self.asked.as_ref().and_then(Reply::take) else { return };
        self.asked = None;
        match result {
            Ok(value) => {
                self.failure = None;
                self.truncated = value.get("truncated").and_then(Value::as_bool).unwrap_or(false);
                let categories: std::collections::BTreeSet<String> = value
                    .get("entries")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|entry| entry.get("categories").and_then(Value::as_array))
                    .flatten()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect();
                self.categories = categories.into_iter().collect();
                self.list = value
                    .get("entries")
                    .and_then(Value::as_array)
                    .map(|entries| entries.iter().filter_map(Callable::read).collect())
                    .unwrap_or_default();
                let listed: Vec<insertion::Listed> = self
                    .list
                    .iter()
                    .map(|callable| insertion::Listed {
                        name: callable.name.clone(),
                        library: callable.library.clone(),
                        kind: callable.kind.clone(),
                        signature: callable.signature.clone(),
                        typed: callable.typed.clone(),
                    })
                    .collect();
                self.catalog = Arc::new(Catalog::new(&listed));
            }
            Err(error) => self.failure = Some(error.message),
        }
    }

    /// The block of the function dragged from the palette: asked at the frame after the drag starts, and given to the drag
    /// at the frame its reply comes; a reply with no block leaves the ghost a box.
    fn ask_ghost(&mut self, host: &dyn Host) {
        let Some(ghost) = self.ghost.as_mut() else { return };
        let Some(reply) = &ghost.reply else {
            ghost.reply = Some(host.send("functions.block", json!({ "name": ghost.call, "file": ghost.file })));
            return;
        };
        let Some(result) = reply.take() else { return };
        // An error of the command, `null`, or a block that does not read leave the box; the last is kept, never shown.
        let block = result.ok().and_then(|mut value| value.get_mut("block").map(Value::take)).filter(|block| !block.is_null());
        match block.map(serde_json::from_value::<CallBlock>) {
            Some(Ok(block)) => {
                let _ = ghost.block.set(block);
            }
            Some(Err(error)) => self.ghost_unread = Some(format!("the block of `{}` does not read: {error}", ghost.call)),
            None => {}
        }
        self.ghost = None;
    }

    /// Paints the block of `entry` in `area`, as large as it holds, as its call draws it in `file` (notation 2.7, a row of the
    /// list of quick insertion): a box until its drawing comes, and for a type.
    pub fn paint_small(&mut self, ui: &egui::Ui, entry: &insertion::Entry, area: egui::Rect, file: &str, theme: labcraft_editor::Theme) {
        let blocks = &mut self.blocks;
        if blocks.file.is_none() {
            blocks.file = Some(file.to_owned());
        }
        let drawing = blocks.of(entry);
        let size = labcraft_editor::call_size(drawing);
        match drawing {
            Some(drawing) => {
                let zoom = (area.width() / size.x).min(area.height() / size.y).min(1.0);
                labcraft_editor::paint_call(ui.painter(), ui.ctx(), theme, zoom, area.center() - size * zoom / 2.0, drawing);
            }
            None => {
                let stroke = egui::Stroke::new(1.0, theme.color("node.stroke"));
                let side = egui::Rect::from_center_size(area.center(), egui::Vec2::splat(area.height() - 4.0));
                ui.painter().rect(side, 2.0, theme.color("node.fill"), stroke, egui::StrokeKind::Inside);
            }
        }
        if entry.kind == EntryKind::Function {
            blocks.want(&entry.call);
        }
        if blocks.waiting() {
            ui.ctx().request_repaint();
        }
    }

    /// Asks for the drawing of the block of `call`, as its call draws it in `file`, for [`Callables::block_of`].
    pub fn want_block(&mut self, ctx: &egui::Context, call: &str, file: &str) {
        let blocks = &mut self.blocks;
        blocks.file.get_or_insert_with(|| file.to_owned());
        blocks.want(call);
        if blocks.waiting() {
            ctx.request_repaint();
        }
    }

    /// The drawing of the block of `call`: none until it comes, and none in it for a call that gives no block, or that the
    /// session refused.
    pub fn block_of(&self, call: &str) -> Option<Option<&Drawing>> {
        self.blocks.drawn.get(call).map(Option::as_ref).or_else(|| self.blocks.failed.contains(call).then_some(None))
    }

    /// Whether the list has come, with every function in it.
    pub fn is_whole(&self) -> bool {
        !self.list.is_empty() && !self.truncated
    }

    /// The size of the block of `entry`, in units: until its drawing comes, that of a primitive, as a cell of the grid holds.
    pub fn size_of(&self, entry: &insertion::Entry) -> egui::Vec2 {
        self.blocks.of(entry).map_or_else(labcraft_editor::primitive_size, |drawing| labcraft_editor::call_size(Some(drawing)))
    }

    /// The entry of the function of `file`, of the project or of a shipped library (ide.md 4). By its file: a copy of a file
    /// (`read - Copy.lcf`) declares a function of the same name.
    pub(crate) fn of_file(&self, file: &str) -> Option<&Callable> {
        self.list.iter().find(|callable| callable.kind == "function" && callable.file.as_deref() == Some(file))
    }

    /// The entry of the function that the call `placed` calls, or of the type that `title` names (ide.md 4). A call names a function
    /// of its own library alone (spec 4), so the drawing says which one it is; one that it does not is a primitive, or a
    /// function that the list has not, never one of the same name at the root. A library of the project of the name of a
    /// shipped one replaces it (cli.md 3), and the list has both: a call in a shipped file (`shipped`) is of the shipped one.
    pub(crate) fn called(&self, placed: &labcraft_diagram::Placed, title: &str, shipped: bool) -> Option<&Callable> {
        let (name, primitive) = match (placed.calls, placed.opens.as_str()) {
            (false, _) => (title, false),
            (true, "") => (placed.what.as_str(), true),
            (true, opens) => (opens, false),
        };
        let named = || self.list.iter().filter(|callable| callable.name == name && (!primitive || callable.file.is_none()));
        named().find(|callable| callable.shipped() == shipped).or_else(|| named().next())
    }
}

/// The room around a tile of a structure, its mark in it, in points *(proposed)*.
const TILE: egui::Vec2 = egui::vec2(48.0, 34.0);
const TILE_MARK: f32 = 18.0;

/// The structures, the first group of `Palette` (notation 2.7, ide.md 4): a click on one gives it back, to draw it by its
/// two corners; a drag places it at its default size where it is dropped.
fn structures(ui: &mut egui::Ui, search: &str, grid: bool, theme: labcraft_editor::Theme) -> Option<StructureKind> {
    let mut taken = None;
    let shown = StructureKind::ALL.into_iter().filter(|kind| Catalog::search(search, kind.keyword(), "").is_some());
    let tiles = |ui: &mut egui::Ui| {
        for kind in shown.clone() {
            let word = kind.keyword();
            let sense = egui::Sense::click_and_drag();
            let response = if grid {
                grid::cell(ui, TILE, word, sense, |painter, corner| {
                    let area = egui::Rect::from_min_size(corner, TILE);
                    painter.rect_stroke(area, 3.0, egui::Stroke::new(1.0, theme.color("node.stroke")), egui::StrokeKind::Inside);
                    labcraft_editor::paint_structure_mark(painter, theme, kind, area.center(), TILE_MARK, 1.0);
                })
            } else {
                ui.add(egui::Label::new(RichText::new(word).monospace()).selectable(false).sense(sense))
            };
            help_on::note(ui, response.rect, || On::Topic(Topic::Structure(kind)));
            if response.drag_started() {
                response.dnd_set_drag_payload(kind);
            }
            if response.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            } else if response.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            }
            if response.clicked() {
                taken = Some(kind);
            }
            response.on_hover_text(format!("`{word}`: click, then draw it from corner to corner; or drag it to the canvas"));
        }
    };
    if !search.is_empty() {
        if grid {
            ui.horizontal_wrapped(tiles)
        } else {
            ui.vertical(tiles)
        };
    } else {
        egui::CollapsingHeader::new("Structures").default_open(true).show(ui, |ui| {
            if grid {
                ui.horizontal_wrapped(tiles)
            } else {
                ui.vertical(tiles)
            };
        });
    }
    taken
}

/// What `Palette` shows the functions with (ide.md 4): `file`, the file of the function shown, which a function dragged
/// would be added to, for its ghost; `drawn_in`, the file the blocks of the grid are drawn in, that one or, with none
/// shown, a file of the project; `list`, the view "list" chosen in the menu …, rather than the grid.
pub struct Shows<'a> {
    pub file: Option<&'a str>,
    pub drawn_in: Option<&'a str>,
    pub theme: labcraft_editor::Theme,
    pub list: &'a mut bool,
}

/// `Palette`: the functions to place, by library, searched as quick insertion searches, in a grid of their blocks, each
/// with its name under it, or in a list, as the menu … after the search field chooses (ide.md 4); each dragged onto the
/// canvas. A drop in a window of its own (ide.md 9) gets the ghost drawn in the file shown all the same: the same block
/// but for a band, accepted. The structures come first (notation 2.7): the one clicked, if any, is given back.
pub fn palette(ui: &mut egui::Ui, callables: &mut Callables, shows: Shows<'_>) -> Option<StructureKind> {
    let Shows { file, drawn_in, theme, list } = shows;
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            grid::views(ui, list);
            ui.add(egui::TextEdit::singleline(&mut callables.search).hint_text("Search a function").desired_width(f32::INFINITY));
        });
    });
    if let Some(failure) = &callables.failure {
        ui.label(RichText::new(failure).color(ui.visuals().warn_fg_color));
    }
    // Ranked as quick insertion ranks (`Catalog::search`): the best match first, then the order of the list.
    let mut ranked: Vec<(i64, usize)> = callables
        .list
        .iter()
        .enumerate()
        .filter_map(|(at, callable)| Catalog::search(callables.search.trim(), &call_of(callable), &callable.library).map(|score| (score, at)))
        .collect();
    ranked.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let catalog = callables.catalog.clone();
    let Callables { list: callables_list, ghost, blocks, search, truncated, .. } = callables;
    blocks.file = drawn_in.map(str::to_owned);
    let grid = !*list;
    // `grouped`: under the title of their library, which the names of the grid leave out.
    let mut shown = |ui: &mut egui::Ui, callables: &mut dyn Iterator<Item = &Callable>, grouped: bool| {
        if grid {
            ui.horizontal_wrapped(|ui| {
                for callable in callables {
                    let response = cell(ui, callable, (grouped, entry_of(&catalog, callable).is_some()), blocks, theme);
                    dragged(ui, response, callable, &catalog, ghost, file);
                }
            });
        } else {
            for callable in callables {
                // Not selectable: the drag of a row would select its text.
                let sense = if entry_of(&catalog, callable).is_some() { egui::Sense::drag() } else { egui::Sense::hover() };
                let call = call_of(callable);
                let response = ui.add(egui::Label::new(RichText::new(&call).monospace()).selectable(false).sense(sense));
                if let Some(operator) = insertion::operator_of(&call) {
                    let beside = response.rect.right_center() + egui::vec2(8.0, 0.0);
                    let font = egui::TextStyle::Monospace.resolve(ui.style());
                    ui.painter().text(beside, egui::Align2::LEFT_CENTER, operator, font, ui.visuals().weak_text_color());
                }
                dragged(ui, response, callable, &catalog, ghost, file);
            }
        }
    };
    let mut taken = None;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        taken = structures(ui, search.trim(), grid, theme);
        if search.trim().is_empty() {
            let mut by_library: BTreeMap<&str, Vec<&Callable>> = BTreeMap::new();
            for callable in callables_list.iter() {
                by_library.entry(callable.library.as_str()).or_default().push(callable);
            }
            for (library, listed) in by_library {
                let title = if library.is_empty() { "This project" } else { library };
                egui::CollapsingHeader::new(title).default_open(library.is_empty()).show(ui, |ui| shown(ui, &mut listed.into_iter(), true));
            }
        } else {
            shown(ui, &mut ranked.iter().filter_map(|&(_, at)| callables_list.get(at)), false);
        }
        if *truncated {
            ui.label(RichText::new("The list is cut: search to narrow it").small().weak());
        }
    });
    // A cell that showed at this frame alone, at the end of a scroll or in a group just opened, is asked at the next.
    if blocks.waiting() {
        ui.ctx().request_repaint();
    }
    taken
}

/// The name of the callable, a function or a type, with its library: `visa.open`, `visa.Session`; `settle` for one of the root.
pub(crate) fn call_of(callable: &Callable) -> String {
    if callable.library.is_empty() || callable.name.contains('.') { callable.name.clone() } else { format!("{}.{}", callable.library, callable.name) }
}

/// A cell of the grid: the block of the function as its call draws it, `GRID_ZOOM` times its size on the canvas, its
/// name under it. Until its drawing comes, a box outlined of the size of the block of a primitive; for a type or a call
/// that gives no block, a neutral box of that size, never asked again (decisions of the owner, 2026-12-06 and
/// 2026-12-07). The name is the call (`core.add`), or, `grouped` under the title of its library, the name without it
/// (`add`). A cell that a drag cannot add, `draggable` false, senses only the pointer over it, as a row of the list. A
/// function whose cell shows and has no drawing for what is drawn now is wanted.
fn cell(
    ui: &mut egui::Ui,
    callable: &Callable,
    (grouped, draggable): (bool, bool),
    blocks: &mut Blocks,
    theme: labcraft_editor::Theme,
) -> egui::Response {
    let name = call_of(callable);
    let library = format!("{}.", callable.library);
    let shown = if grouped && !callable.library.is_empty() { name.strip_prefix(&library).unwrap_or(&name) } else { &name };
    let function = callable.kind == "function";
    // Some drawing, a block or none; nothing yet.
    let drawn = if function { blocks.drawn.get(&name).map(Option::as_ref) } else { Some(None) };
    let size = drawn.flatten().map_or_else(labcraft_editor::primitive_size, |drawing| labcraft_editor::call_size(Some(drawing))) * GRID_ZOOM;
    let ctx = ui.ctx().clone();
    let weak = ui.visuals().widgets.noninteractive.bg_stroke;
    let sense = if draggable { egui::Sense::drag() } else { egui::Sense::hover() };
    let response = grid::cell(ui, size, shown, sense, |painter, corner| {
        let area = egui::Rect::from_min_size(corner, size);
        match drawn {
            Some(Some(drawing)) => labcraft_editor::paint_call(painter, &ctx, theme, GRID_ZOOM, corner, drawing),
            Some(None) => {
                let stroke = egui::Stroke::new(1.0, theme.color("node.stroke"));
                painter.rect(area, 3.0, theme.color("node.fill"), stroke, egui::StrokeKind::Inside);
            }
            None => {
                painter.rect_stroke(area, 3.0, weak, egui::StrokeKind::Inside);
            }
        }
    });
    if function && ui.is_rect_visible(response.rect) {
        blocks.want(&name);
    }
    response
}

/// The entry of the catalog that a drag of `callable` adds: none for a constant, which is no node.
fn entry_of(catalog: &Catalog, callable: &Callable) -> Option<usize> {
    catalog.index_of(&call_of(callable)).filter(|&at| catalog.entries.get(at).is_some_and(|entry| entry.kind != EntryKind::Constant))
}

/// A cell of the grid or a row of the list, dragged onto the canvas: its function is a node added there, or into the
/// wire it is dropped on (`node.add`, notation 2.5); the drag asks for its block in `file`, for the ghost.
fn dragged(ui: &egui::Ui, response: egui::Response, callable: &Callable, catalog: &Arc<Catalog>, ghost: &mut Option<GhostAsked>, file: Option<&str>) {
    help_on::note(ui, response.rect, || On::Topic(Topic::callable(callable)));
    let name = call_of(callable);
    if let Some(entry) = entry_of(catalog, callable) {
        if response.drag_started() {
            let dragged = Dragged::new(catalog.clone(), entry);
            *ghost = file.map(|file| GhostAsked { call: name.clone(), file: file.to_owned(), block: dragged.block.clone(), reply: None });
            response.dnd_set_drag_payload(dragged);
        }
        if response.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }
    }
    let hover = match &callable.doc {
        Some(doc) => format!("{}\n\n{doc}", callable.signature),
        None => callable.signature.clone(),
    };
    response.on_hover_text(hover);
}

/// What `Problems` filters.
#[derive(Clone, Debug, Default)]
pub struct ProblemsFilter {
    pub errors_only: bool,
    pub shown_only: bool,
}

/// The error of a text typed in the view `Text` that does not parse, which the file does not have: its file, its message
/// and its line.
pub struct Unparsed<'a> {
    pub file: &'a str,
    pub message: &'a str,
    pub line: Option<u32>,
}

/// The badge of `Problems` (ide.md 2): the errors of the project and the problems of LabCraft, in the warning colour when
/// there is no error; none when there is nothing to count.
pub fn badge(errors: u64, lasting: usize) -> Option<Badge> {
    let lasting = u64::try_from(lasting).unwrap_or(u64::MAX);
    let said = match (errors, lasting) {
        (0, 0) => return None,
        (_, 0) => counted(errors, "error"),
        (0, _) => counted(lasting, "LabCraft problem"),
        _ => format!("{}, {}", counted(errors, "error"), counted(lasting, "LabCraft problem")),
    };
    Some(Badge { count: errors.saturating_add(lasting), warn: errors == 0, said })
}

/// The problems of LabCraft itself, at the top of `Problems` whatever its filters (ide.md 4): each with what it offers.
fn of_labcraft(ui: &mut egui::Ui, lasting: &[Notice], clicked: &mut Option<(String, Option<Topic>)>) -> Option<Asked> {
    let mut asked = None;
    ui.label(RichText::new("LabCraft").strong().small());
    for notice in lasting {
        let top = ui.cursor().top();
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(&notice.text).color(ui.visuals().warn_fg_color));
            match &notice.offer {
                Some(Offer::OpenFile(path)) if ui.button("Open the file").on_hover_text(path.display().to_string()).clicked() => {
                    asked = Some(Asked::OpenFile(path.clone()));
                }
                Some(Offer::ShowText(file)) if ui.button("Show the text").clicked() => asked = Some(Asked::ShowText { file: file.clone() }),
                _ => {}
            }
        });
        let about = || Topic::said(Said::LabCraft, &notice.text);
        help_on::note(ui, line_from(ui, top), || On::Topic(about()));
        if line_clicked(ui, top) {
            *clicked = Some((notice.to_copy(), Some(about())));
        }
    }
    asked
}

/// `Problems`: the problems of LabCraft that last, then the diagnostics of the project, by file, error first, with the
/// error of a text typed that does not parse before those of its file; a click shows the function, and in its view `Text`
/// the place. `help`: the key of `Help`, which the menu of a line shows.
pub fn problems(
    ui: &mut egui::Ui,
    published: &Published,
    shown: &Shown,
    filter: &mut ProblemsFilter,
    lasting: &[Notice],
    unparsed: &[Unparsed<'_>],
    help: Option<&str>,
) -> Option<Asked> {
    let mut asked = None;
    // On two lines in a narrow window.
    ui.horizontal_wrapped(|ui| {
        let (errors, warnings) = (counted(published.errors, "error"), counted(published.warnings, "warning"));
        let count = match lasting.len() {
            0 => format!("{errors}, {warnings}"),
            lasting => format!("{errors}, {warnings}, {}", counted(lasting as u64, "LabCraft problem")),
        };
        ui.label(RichText::new(count).strong());
        ui.checkbox(&mut filter.errors_only, "Errors only");
        ui.checkbox(&mut filter.shown_only, "Function shown only");
    });
    if shown.kept {
        ui.label(RichText::new("This function does not draw now: its last drawing stays, with the diagnostics of its file.").weak());
    }
    let shown_file = shown
        .function
        .as_ref()
        .and_then(|function| published.functions.iter().find(|listed| listed.function == *function))
        .map(|listed| listed.file.as_str());
    let function_of = |file: &str| published.functions.iter().find(|listed| listed.file == file).map(|listed| listed.function.clone());
    let diagnostics: &[labcraft_types::Diagnostic] = published.report.as_ref().map_or(&[], |report| report.diagnostics());
    let mut clicked = None;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        if !lasting.is_empty() {
            asked = of_labcraft(ui, lasting, &mut clicked);
        }
        let mut by_file: BTreeMap<&str, Vec<&labcraft_types::Diagnostic>> = BTreeMap::new();
        let typed: Vec<&Unparsed<'_>> = unparsed.iter().filter(|text| !filter.shown_only || shown_file == Some(text.file)).collect();
        for text in &typed {
            by_file.entry(text.file).or_default();
        }
        for diagnostic in diagnostics {
            if filter.errors_only && diagnostic.severity() != Severity::Error {
                continue;
            }
            if filter.shown_only && shown_file != Some(diagnostic.file.as_str()) {
                continue;
            }
            by_file.entry(diagnostic.file.as_str()).or_default().push(diagnostic);
        }
        for (file, mut diagnostics) in by_file {
            diagnostics.sort_by_key(|diagnostic| diagnostic.severity() != Severity::Error);
            ui.label(RichText::new(if file.is_empty() { "(the project)" } else { file }).strong().small());
            for text in typed.iter().filter(|text| text.file == file) {
                let at = text.line.map(|line| format!(":{line}")).unwrap_or_default();
                let top = ui.cursor().top();
                let message = format!("The text typed does not read: {}", text.message);
                let said = format!("error, not written{at}  {message}");
                let response = ui.add(egui::Label::new(RichText::new(said).color(ui.visuals().error_fg_color)).sense(egui::Sense::click()).wrap());
                if response.clicked()
                    && let Some(function) = function_of(file)
                {
                    asked = Some(Asked::ShowAt { function, file: file.to_owned(), line: text.line.unwrap_or(1), column: 1 });
                }
                let about = || Topic::said(Said::Unwritten, text.message);
                help_on::note(ui, line_from(ui, top), || On::Topic(about()));
                if line_clicked(ui, top) {
                    clicked = Some((printable_line(&format!("{file}{at}: error: {message}")), Some(about())));
                }
            }
            for diagnostic in diagnostics {
                let colour = if diagnostic.severity() == Severity::Error { ui.visuals().error_fg_color } else { ui.visuals().warn_fg_color };
                let at = diagnostic.span.map(|span| format!(":{}:{}", span.start.line, span.start.column)).unwrap_or_default();
                let text = RichText::new(format!("{} {}{at}  {}", diagnostic.severity().as_str(), diagnostic.code().as_str(), diagnostic.message))
                    .color(colour);
                let top = ui.cursor().top();
                let response = ui.add(egui::Label::new(text).sense(egui::Sense::click()).wrap());
                if response.clicked() {
                    let function = diagnostic.function.clone().or_else(|| function_of(&diagnostic.file));
                    if let Some(function) = function.filter(|function| published.functions.iter().any(|listed| listed.function == *function)) {
                        asked = Some(match diagnostic.span {
                            Some(span) => Asked::ShowAt { function, file: diagnostic.file.clone(), line: span.start.line, column: span.start.column },
                            None => Asked::Show { function, preview: false },
                        });
                    } else if published.types.iter().any(|listed| listed.file == diagnostic.file) {
                        // A problem of a type: its tab, at its place.
                        let at = diagnostic.span.map(|span| (span.start.line, span.start.column));
                        asked = Some(Asked::ShowTypeAt { file: diagnostic.file.clone(), at });
                    }
                }
                help_on::note(ui, line_from(ui, top), || On::Topic(Topic::diagnostic(diagnostic)));
                if line_clicked(ui, top) {
                    clicked = Some((diagnostic_line(diagnostic), Some(Topic::diagnostic(diagnostic))));
                }
            }
        }
        if diagnostics.is_empty() && typed.is_empty() && lasting.is_empty() {
            ui.label(RichText::new("No problem").weak());
        }
    });
    line_menu(ui, "problems", clicked, help).map(|about| Asked::Help(Box::new(about))).or(asked)
}

/// What the `Run` panel says of the run of a function that the window started.
pub struct RunSaid {
    /// Going, or how it ended and its outputs.
    pub said: String,
    /// It ran and wrote no trace (`Record values` off): a trace shown is of an earlier run.
    pub unrecorded: bool,
}

/// What the panel `Run` is given besides the window shown.
pub struct RunPanel<'a> {
    /// The run of the function shown that the window started, going or ended.
    pub said: Option<&'a RunSaid>,
    /// The bench the runs of the window run on, among `simulations`.
    pub on: &'a RunOn,
    pub simulations: &'a [String],
    pub hardware: bool,
    /// The clock of the toolbar: Real hardware is said so only in real time (#578).
    pub real_time: bool,
    /// The lines of that run, for the tab `Console`.
    pub console: &'a Console,
}

/// `Run` (ide.md 4): its two tabs, `Run` and `Console`. `Console` lists the lines that the run of the function shown writes with
/// `console.write_line` as they come, each with its time on the clock of the run; running the function again starts it again
/// (io.md 5).
pub fn run(ui: &mut egui::Ui, shown: &Shown, values_shown: bool, panel: &RunPanel<'_>, tab: &mut RunTab) -> Option<Asked> {
    ui.horizontal(|ui| {
        ui.selectable_value(tab, RunTab::Run, "Run");
        let lines = panel.console.lines.len();
        let label = if lines == 0 { "Console".to_owned() } else { format!("Console ({lines})") };
        ui.selectable_value(tab, RunTab::Console, label);
    });
    ui.separator();
    match tab {
        // A place of its own for each function, and not that of `Console`.
        RunTab::Run => {
            egui::ScrollArea::vertical()
                .id_salt(("ide-run", &shown.function))
                .auto_shrink([false, false])
                // As low as the panel: 64 points at least otherwise, whose end passes the bottom of a low panel.
                .min_scrolled_height(0.0)
                .show(ui, |ui| run_body(ui, shown, values_shown, panel))
                .inner
        }
        RunTab::Console => {
            console(ui, shown.function.is_some(), panel.said.is_some(), panel.console);
            None
        }
    }
}

/// The tab `Console`: a row for each line where it is shown, its time then its text, in the font of code, and what the run did not
/// keep. `Copy` of a row takes the whole text that the program wrote with it, without its time.
fn console(ui: &mut egui::Ui, function: bool, ran: bool, console: &Console) {
    if !function {
        ui.label(RichText::new("No function shown").weak());
        return;
    }
    if console.is_empty() {
        let said = if ran { "This run wrote no line with console.write_line" } else { "No run of this function yet" };
        ui.label(RichText::new(said).weak());
        return;
    }
    // Up to 10,000 lines: only the rows in view are laid out, each frame.
    let count = console.row_count();
    let height = ui.text_style_height(&egui::TextStyle::Monospace);
    let mut copied = None;
    let scroll = egui::ScrollArea::vertical().auto_shrink([false, false]).stick_to_bottom(true);
    scroll.show_rows(ui, height, count + usize::from(console.more > 0), |ui, shown| {
        let spacing = ui.spacing().item_spacing.y;
        egui::Grid::new("ide-console").num_columns(2).spacing([12.0, spacing]).show(ui, |ui| {
            for index in shown.start..shown.end.min(count) {
                let Some((time, text)) = console.row(index) else { continue };
                let time = time.map(crate::console::time_text).unwrap_or_default();
                let top = ui.cursor().top();
                ui.label(RichText::new(time).monospace().weak());
                ui.label(RichText::new(text).monospace());
                ui.end_row();
                if line_clicked(ui, top)
                    && let Some(line) = console.line_of(index)
                {
                    copied = Some(line.text.clone());
                }
            }
        });
        if console.more > 0 && shown.end > count {
            let more = format!("{} more line{} not kept", console.more, if console.more == 1 { "" } else { "s" });
            ui.label(RichText::new(more).color(ui.visuals().warn_fg_color));
        }
    });
    line_menu(ui, "console", copied.map(|text| (text, None)), None);
}

/// `Run`: the bench the runs of the window run on, a simulation file among `simulations` or Real hardware (ide.md 4), the trace of the function shown and how its
/// run ended (the bar of the viewer of M0v, as a panel); `said`, the run of that function that the window started, going
/// or ended.
fn run_body(ui: &mut egui::Ui, shown: &Shown, values_shown: bool, panel: &RunPanel<'_>) -> Option<Asked> {
    let &RunPanel { said, on, simulations, hardware, real_time, .. } = panel;
    let mut asked = None;
    ui.horizontal(|ui| {
        ui.label("Run on");
        let mut chosen = on.clone();
        egui::ComboBox::from_id_salt("ide-run-on").selected_text(on.label(real_time, hardware)).show_ui(ui, |ui| {
            for file in simulations {
                ui.selectable_value(&mut chosen, RunOn::File(file.clone()), file.as_str());
            }
            if !simulations.is_empty() {
                ui.separator();
            }
            // No simulation file: Real hardware in real time; on the simulated clock, a computation that no real name reaches.
            let hover = if real_time && hardware {
                "No simulation file, in real time: real names reach the instruments and devices"
            } else if hardware {
                "No simulation file, on the simulated clock: a real name is not reached (io.needs_real_time); Real hardware in real time"
            } else {
                "No simulation file: this window runs no native library"
            };
            ui.selectable_value(&mut chosen, RunOn::RealHardware, RunOn::RealHardware.label(real_time, hardware)).on_hover_text(hover);
        });
        if chosen != *on {
            asked = Some(Asked::RunOn(chosen));
        }
    });
    if on.reaches(real_time, hardware) {
        ui.label(RichText::new("Real hardware: real time, no simulation file; a SIM:: name is not found").color(ui.visuals().warn_fg_color));
    }
    let Some(function) = &shown.function else {
        ui.label(RichText::new("No function shown").weak());
        return None;
    };
    if let Some(said) = said {
        ui.label(RichText::new(&said.said).strong());
    }
    let unrecorded = said.is_some_and(|said| said.unrecorded);
    match &shown.trace {
        Some(trace) => {
            ui.horizontal(|ui| {
                ui.label(format!("{}: {}", if shown.trace_opened { "Trace" } else { "Last run" }, trace.file));
                if shown.trace_opened
                    && kit_shell::icon::button(ui, kit_shell::icon::Icon::Close, true, crate::table::name("view.open_trace")).clicked()
                {
                    asked = Some(Asked::Command("view.open_trace".to_owned(), json!({ "function": function })));
                }
            });
            ui.label(trace_status(trace));
            if unrecorded {
                let stale = "This run wrote no trace (Record values off): this trace, and the values on the wires, are of an earlier run";
                ui.label(RichText::new(stale).color(ui.visuals().warn_fg_color));
            }
        }
        // A run without `Record values` wrote no trace: its outputs are above.
        None if unrecorded => {
            ui.label(RichText::new("No trace: Record values was off for this run").weak());
        }
        // Going, refused or failed: what is above says it.
        None if said.is_some() => {}
        None => {
            ui.label(RichText::new("No run of this function yet").weak());
        }
    }
    // Under one another in a narrow area.
    ui.horizontal_wrapped(|ui| {
        let mut on_wires = values_shown;
        if ui.checkbox(&mut on_wires, crate::table::name(crate::keys::VALUES)).changed() {
            asked = Some(Asked::Window(crate::keys::VALUES));
        }
        // Back from a trace opened by hand: the values of the last run show by themselves otherwise.
        let last = ui.add_enabled(shown.trace_opened, egui::Button::new(crate::table::name("view.open_trace")));
        if last.clicked() {
            asked = Some(Asked::Command("view.open_trace".to_owned(), json!({ "function": function })));
        }
        last.on_disabled_hover_text(if shown.trace.is_some() {
            "The values shown are those of the last run recorded: this goes back to them from a trace opened by hand"
        } else {
            "No trace of a run of this function: a run writes one with Record values on"
        });
        if ui.button(crate::table::name(crate::keys::OPEN_TRACE)).clicked() {
            asked = Some(Asked::Window(crate::keys::OPEN_TRACE));
        }
    });
    asked
}

/// `1 error`, `2 errors`.
pub(crate) fn counted(count: u64, what: &str) -> String {
    format!("{count} {what}{}", if count == 1 { "" } else { "s" })
}

/// How the run of a trace ended, in a few words.
pub fn trace_status(trace: &TracePart) -> String {
    let mut said = vec![format!("{} event{}", trace.events, if trace.events == 1 { "" } else { "s" })];
    if let Some(status) = &trace.status {
        said.push(status.clone());
    } else if !trace.cut {
        said.push("no end".to_owned());
    }
    if trace.cut {
        said.push("cut".to_owned());
    }
    if !trace.stale.is_empty() {
        said.push("the files have changed since".to_owned());
    }
    said.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ide.md 2: the badge of `Problems` counts both, and is in the warning colour while the project has no error.
    #[test]
    fn the_badge_of_problems_warns_when_only_labcraft_has_problems() {
        let of = |errors, lasting| badge(errors, lasting).map(|badge| (badge.count, badge.warn, badge.said));
        assert_eq!(of(0, 0), None);
        assert_eq!(of(2, 0), Some((2, false, "2 errors".to_owned())));
        assert_eq!(of(0, 1), Some((1, true, "1 LabCraft problem".to_owned())));
        assert_eq!(of(1, 2), Some((3, false, "1 error, 2 LabCraft problems".to_owned())));
    }

    /// An answer of the session past its bound gives a long text as `{ "$len", "$head" }` (commands.md 5): that documentation
    /// is not known, which is not the same as none.
    #[test]
    fn a_documentation_left_out_of_the_list_is_not_an_empty_one() {
        let read = |doc: Value| {
            let callable = Callable::read(&json!({ "name": "main", "library": "", "kind": "function", "doc": doc })).unwrap();
            (callable.doc, callable.doc_left_out)
        };
        assert_eq!(read(json!({ "$len": 9000, "$head": "Scales" })), (None, true));
        assert_eq!(read(json!("Scales.")), (Some("Scales.".to_owned()), false));
        let none = Callable::read(&json!({ "name": "main", "library": "", "kind": "function" })).unwrap();
        assert_eq!((none.doc, none.doc_left_out), (None, false));
    }
}
