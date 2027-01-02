//! The panels of the window (ide.md 4), as 1a has them, but the tree of `Project` (`project.rs`) and `Problems` (`problems.rs`): the
//! fields of `Project`; `Palette`, the functions the project can call, searched; `Run`, the trace of the function shown.
//! Each shows the window it is given, the one that has focus. `Inspector` is in `inspect.rs`.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, OnceLock};

use craft_keymap::{CommandRef, Keymap};
use egui::RichText;
use kit_i18n::{Said, tf, tl, tn};
use kit_shell::behind::{self, Behind};
use kit_shell::icon::{self, Icon};
use kit_shell::icon_bar::Badge;
use labcraft_diagram::{CallBlock, Drawing, StructureKind};
use labcraft_editor::insertion::{self, Catalog, EntryKind};
use labcraft_editor::sources::in_front;
use labcraft_editor::{ConstantKind, Dragged, own_name};
use labcraft_engine::drawings::TracePart;
use labcraft_engine::settings::Stores;
use labcraft_engine::view::{Opened, Published, Shown};
use labcraft_types::listing::Typed;
use labcraft_types::normalize;
use serde_json::{Value, json};

use crate::console::Console;
use crate::context::{line_clicked, line_menu, menu_of_clicked, named, right_clicked};
use crate::grid;
use crate::help_on::{self, On, Topic};
use crate::host::{Host, Reply};
use crate::project::split_file;
use crate::refused::{Fault, NotRun};
use crate::running::{Lost, RunOn};
use crate::search::{self, of_callable};
use crate::structures::library_of;
use crate::{keys, table};

/// What a panel asks the window for.
#[derive(Clone, Debug, PartialEq)]
pub enum Asked {
    /// Show this function: in preview after a single click, kept after a double one (ide.md 3).
    Show { function: String, preview: bool },
    /// Show this type or this library in its tab, in the view the tab has (ide.md 3), in preview or not as `Show`.
    ShowFile { tab: Opened, preview: bool },
    /// Bring this tab to the front: a press in it, seen beside the one shown. No jump: the user was there.
    Front(Opened),
    /// Show this tab, kept, and give it the keyboard: Enter or a double click on its line in `Project` (ide.md 4).
    Enter(Opened),
    /// Show the type of this file in its tab, on its view `Text`, and this place of its text, lines and columns from 1: a
    /// click in `Problems`.
    ShowTypeAt { file: String, at: Option<(u32, u32)> },
    /// Show this function, and in its view `Text` this place of its file, lines and columns from 1: a click in
    /// `Problems`. `node`: the one that the problem names, selected on the diagram.
    ShowAt { function: String, file: String, line: u32, column: u32, node: Option<labcraft_types::Node> },
    /// Go to this error, as a click on its line in `Problems` does: a click on "Not run" in the panel `Run` (ide.md 4).
    ToFault(Box<Fault>),
    /// Select this on the canvas of this function, which a window shows.
    Select(String, labcraft_editor::Selection),
    /// A use of the list of `Search`: its function shown, its node selected in the middle of the canvas; `keep`, in a tab that stays and
    /// takes the keyboard.
    ShowUse { found: Box<crate::search::Use>, keep: bool },
    /// Show the function or the type of this file on its view `Text`, which offers back the text kept of it.
    ShowText { file: String },
    /// `Open the file` of a line of LabCraft in `Problems`: this file of the disk.
    OpenFile(std::path::PathBuf),
    /// A command of the session.
    Command(String, Value),
    /// A command of the session on what the drawing of `function` shows, from its `Inspector`: refused while the drawing is one
    /// kept, which is not the file, but for what `inspect::edits_an_input` says (ide.md 3).
    OnDrawing { function: String, id: String, params: Value },
    /// An action of the window (`ide.*`).
    Window(&'static str),
    /// The help of this, shown with the keyboard: `Help` of a context menu (ide.md 4).
    Help(Box<Topic>),
    /// The form of a report, on this error: `Report a bug…` of a line of `Problems`, whose `file` it offers, or a click on the
    /// message of a bug (ide.md 2).
    Report { error: String, file: Option<String> },
    /// This address, in the browser.
    Link(String),
    /// This panel shown and brought forward: "Show in Problems" of the band of a drawing kept (ide.md 3).
    Reveal(crate::pane::Pane),
    /// Show `Run`, on this function: a click on the message that says its run.
    RevealRun(String),
    /// `function.create` of `path`, then the function shown once the session lists it (ide.md 4).
    NewFunction { path: String },
    /// Show the page of this library on its view `Text`.
    ShowManifest { tab: Opened },
    /// `library.create` of the folder `path`, then its page shown once the session lists it (ide.md 4).
    NewLibrary { path: String },
    /// `type.create` of `path` with `definition` (ide.md 4; decision of the owner, 2026-11-19).
    NewType { path: String, definition: String },
    /// The list of types, for the definition of the new type of `path`: an alias of the type chosen.
    PickDefinition { path: String },
    /// `library.move`, into a library of the project or a new one: `Move to ▸` (ide.md 4).
    Move(crate::moving::Move),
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
    /// What is done with a library of another folder (ide.md 4).
    Linked(crate::linking::Asked),
}

impl Asked {
    /// Shows this tab, in preview or kept.
    pub(crate) fn show(tab: &Opened, preview: bool) -> Asked {
        match tab {
            Opened::Function(function) => Asked::Show { function: function.clone(), preview },
            Opened::Type(_) | Opened::Library(_) => Asked::ShowFile { tab: tab.clone(), preview },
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

/// The field of "New function", "New type" or "New library" in the tree of `Project` (ide.md 4): the folder it writes in, from the
/// root of the project, the name typed, what it makes, and why the last one was refused.
#[derive(Clone, Debug, Default)]
pub struct NewFunction {
    pub folder: Option<String>,
    pub name: String,
    makes: Makes,
    /// The file that goes in the library it makes: `New library…` of `Move to ▸`.
    moves: Option<String>,
    pub error: Option<Said>,
    /// Sent, and the answer not back yet; for an alias, from the list of types on.
    pub pending: bool,
    /// `Save` enters it at the next frame that shows it.
    entered: bool,
    focused: bool,
    behind: Behind,
    /// Why the name typed cannot be that of a library, and the name that this is about.
    wrong: Option<Said>,
    judged: String,
}

/// What the field of a name makes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Makes {
    #[default]
    Function,
    /// A type with this definition, which its form then changes.
    Type(&'static str),
    /// An alias of a type, chosen in the list of types once the name is given.
    Alias,
    /// A library: a folder with its manifest.
    Library,
}

/// The first definition of a struct and of an enum: the grammar wants a member in each (spec 14).
pub const STRUCT: Makes = Makes::Type("struct { value: f64 }");
pub const ENUM: Makes = Makes::Type("enum { Pass, Fail }");

impl NewFunction {
    /// It holds a name typed and not written yet (the gesture lock, architecture 12.5).
    pub fn typing(&self) -> bool {
        self.folder.is_some() && (self.pending || !self.name.trim().is_empty())
    }

    /// `Save` (ide.md 2): enters the field at the next frame that shows it, with what is typed by then, as Enter does;
    /// `false` takes that back, when no frame showed it.
    pub fn enter(&mut self, enter: bool) {
        self.entered = enter && self.folder.is_some() && !self.pending;
    }

    /// Entered, now or at the next frame, and the answer not back yet.
    pub fn waiting(&self) -> bool {
        self.pending || self.entered
    }

    /// The name of an alias is entered, and its type is not written yet.
    pub fn picks(&self) -> bool {
        self.pending && self.makes == Makes::Alias
    }

    /// Opens the field in `folder` (`""` for the root), for the name of what it `makes`.
    pub fn open(&mut self, folder: &str, makes: Makes) {
        *self = NewFunction { folder: Some(folder.to_owned()), makes, ..NewFunction::default() };
    }

    /// Opens the field for the name of a library at the root, where the function or the type of `file` then goes, in the same step.
    pub fn open_to_move(&mut self, file: &str) {
        *self = NewFunction { folder: Some(String::new()), makes: Makes::Library, moves: Some(file.to_owned()), ..NewFunction::default() };
    }

    /// It waits for the answer to this move, into the library that it names.
    pub fn waits_for(&self, asked: &crate::moving::Move) -> bool {
        self.pending && asked.create && self.moves.as_ref().is_some_and(|file| asked.files == [file.as_str()])
    }

    pub fn close(&mut self) {
        *self = NewFunction::default();
    }

    /// The command refused the name: the field stays, with the message.
    pub fn refused(&mut self, message: Said) {
        self.pending = false;
        self.focused = false;
        self.error = Some(message);
    }

    /// Says under the field, as it is typed, why the name of a library cannot be that one.
    pub(crate) fn judge(&mut self, view: &Published, callables: &Callables) {
        let Some(folder) = self.folder.as_deref().filter(|_| self.makes == Makes::Library && self.judged != self.name) else { return };
        let files = view.functions.iter().map(|listed| &listed.file).chain(view.types.iter().map(|listed| &listed.file));
        let files = files.chain(view.libraries.iter().map(|listed| &listed.file)).map(String::as_str);
        let shipped = callables.list.iter().filter(|callable| callable.shipped()).map(|callable| callable.library.as_str());
        let typed = !self.name.trim().is_empty();
        let wrong = typed.then(|| labcraft_engine::new_library_refused(&self.path(folder), files, shipped)).flatten();
        self.wrong = wrong.map(Said::message);
        self.judged.clone_from(&self.name);
        self.error = None;
    }

    /// The path of the file of the name typed, in its folder.
    fn path(&self, folder: &str) -> String {
        let extension = match self.makes {
            Makes::Function => ".lcf",
            Makes::Type(_) | Makes::Alias => ".lct",
            Makes::Library => "",
        };
        let name = self.name.trim();
        let file = format!("{}{extension}", name.strip_suffix(extension).unwrap_or(name));
        if folder.is_empty() { file } else { format!("{folder}/{file}") }
    }

    /// The field, in the folder it is for: Enter asks for the function or the type, or for the type that an alias stands for;
    /// Escape closes it.
    pub(crate) fn ui(&mut self, ui: &mut egui::Ui) -> Option<Asked> {
        let folder = self.folder.clone()?;
        let mut asked = None;
        ui.horizontal(|ui| {
            let (glyph, hint) = match self.makes {
                Makes::Function => (Icon::Diagram, tl!("name of the function")),
                Makes::Type(_) | Makes::Alias => (Icon::File, tl!("name of the type")),
                Makes::Library => (Icon::Folder, tl!("name of the library")),
            };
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
                } else if let Some(wrong) = self.wrong.clone() {
                    self.refused(wrong);
                } else if entered || self.makes != Makes::Alias || ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                    // A click elsewhere, or the command palette, opens no list of types over itself: the name of an alias waits.
                    let path = self.path(&folder);
                    self.pending = true;
                    self.error = None;
                    asked = Some(match self.makes {
                        Makes::Function => Asked::NewFunction { path },
                        Makes::Type(definition) => Asked::NewType { path, definition: definition.to_owned() },
                        Makes::Alias => Asked::PickDefinition { path },
                        Makes::Library => match self.moves.clone() {
                            Some(file) => Asked::Move(crate::moving::Move { files: vec![file], folder: path, create: true }),
                            None => Asked::NewLibrary { path },
                        },
                    });
                }
            }
        });
        if let Some(error) = self.error.as_ref().or(self.wrong.as_ref()) {
            ui.label(RichText::new(error.to_string()).small().color(ui.visuals().error_fg_color));
        } else if let Some(file) = &self.moves {
            // The line of what moves may be far under the field.
            ui.label(RichText::new(tf!("{name} goes there", name = crate::moving::named(file).to_string())).small().weak());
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
    pub error: Option<Said>,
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

    pub fn refused(&mut self, message: Said) {
        self.pending = false;
        self.focused = false;
        self.error = Some(message);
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
            ui.label(RichText::new(error.to_string()).small().color(ui.visuals().error_fg_color));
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
    /// Its file as reports show it (`<labcraft>/visa/open.lcf` for a shipped one, `<linked>/meas/within.lcf` for one of another folder); none
    /// for a primitive.
    pub file: Option<String>,
    /// Only the files directly in the folder of its library can name it (spec 4.4).
    pub private: bool,
    /// Its inputs and outputs, or the fields, variants or alias of a type.
    pub typed: Typed,
}

impl Callable {
    /// Whether `file`, that of the function shown, can name it (ide.md 4): a private one only from the folder of its library.
    pub fn seen_from(&self, file: Option<&str>) -> bool {
        !self.private || file.zip(self.file.as_deref()).is_some_and(|(file, own)| split_file(file).0 == split_file(own).0)
    }

    /// Whether a drawing, and the tab of a function, name it `name`: by its folder, where the list names its library as a `use`
    /// does, `meas.raw` for the folder `raw` of a project that its manifest names `meas` (spec 4.2). One of a library that the project only
    /// reads is drawn by the name that a `use` gives it.
    pub(crate) fn is_drawn_as(&self, name: &str) -> bool {
        let Some(file) = self.file.as_deref().filter(|_| self.of_the_project()) else { return self.name == name };
        let (library, own) = name.rsplit_once('.').unwrap_or(("", name));
        own_name(&self.name) == own && normalize(&library_of(file)) == library
    }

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
            private: entry.get("private").and_then(Value::as_bool).unwrap_or(false),
            typed: serde_json::from_value(entry.clone()).unwrap_or_default(),
        })
    }

    /// Of a shipped library, read only (ide.md 4): a primitive, which has no file, or a file under `<labcraft>/`.
    pub fn shipped(&self) -> bool {
        !self.library.is_empty() && self.file.as_deref().is_none_or(labcraft_engine::shipped::is_shipped_file)
    }

    /// In a file of the project, not of a library that it only reads.
    pub fn of_the_project(&self) -> bool {
        self.file.as_deref().is_some_and(|file| !labcraft_engine::linked::is_read_only_file(file))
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
    /// The files of the functions and of the types of the list that their library keeps private, and the folders of these
    /// libraries.
    private: HashSet<String>,
    keepers: HashSet<String>,
    /// [`Callables::seen_from`] by folder of `keepers`, and for all the others together, made as they are asked for.
    seen: RefCell<HashMap<Option<String>, Arc<Catalog>>>,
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

/// The drawings of the grid of the palette (ide.md 4), or of the page of a library, by call, as `functions.block` with `names` draws them in
/// `file`: those of the cells shown, asked at the next frame, a batch at a time, and asked again after a check, a change
/// of the settings or of the file, the drawing before still shown until the new one comes. Until a drawing comes, its
/// cell is a box; the frame never waits for it (architecture 12.7).
#[derive(Default)]
pub(crate) struct Blocks {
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
    /// Drawn as another library than that of the file draws them: with their bands.
    outside: bool,
}

impl Blocks {
    /// The blocks of a library as the others see them, drawn in a file of its own.
    pub(crate) fn from_outside() -> Blocks {
        Blocks { outside: true, ..Blocks::default() }
    }

    fn drawing(&self, call: &str, function: bool) -> Option<&Drawing> {
        self.drawn.get(call).and_then(Option::as_ref).filter(|_| function)
    }

    /// The drawing of the block of `entry`: none until it comes, and for a type.
    fn of(&self, entry: &insertion::Entry) -> Option<&Drawing> {
        self.drawing(&entry.call, entry.kind == EntryKind::Function)
    }

    /// The reply of the batch asked, once it comes; then the next batch, of the cells shown whose drawing is not fresh.
    pub(crate) fn refresh(&mut self, host: &dyn Host, checks: u64, settings: &Arc<Stores>) {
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
            let params = json!({ "names": calls, "file": file, "outside": self.outside });
            self.asked = Some((host.send("functions.block", params), calls, now));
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

    /// Paints the block of `call` in `area`, as large as it holds, as its call draws it in `file`: a box until its drawing comes,
    /// for what is no function, and with no file to draw it in.
    pub(crate) fn paint(&mut self, ui: &egui::Ui, call: &str, function: bool, area: egui::Rect, file: Option<&str>, theme: labcraft_editor::Theme) {
        if let Some(file) = file.filter(|_| self.file.is_none()) {
            self.file = Some(file.to_owned());
        }
        let drawing = self.drawing(call, function);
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
        if function && file.is_some() {
            self.want(call);
        }
        if self.waiting() {
            ui.ctx().request_repaint();
        }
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
                self.catalog = Arc::new(Catalog::new(&self.listed()));
                self.private = self.list.iter().filter(|callable| callable.private).filter_map(|callable| callable.file.clone()).collect();
                self.keepers = self.private.iter().map(|file| split_file(file).0.to_owned()).collect();
                self.seen.get_mut().clear();
            }
            Err(error) => self.failure = Some(error.message),
        }
    }

    fn listed(&self) -> Vec<insertion::Listed> {
        let listed = |callable: &Callable| insertion::Listed {
            name: callable.name.clone(),
            library: callable.library.clone(),
            kind: callable.kind.clone(),
            signature: callable.signature.clone(),
            file: callable.file.clone(),
            typed: callable.typed.clone(),
        };
        self.list.iter().map(listed).collect()
    }

    /// The catalog of what `file`, that of the function shown, can name: what is offered to it. The whole one in a project that
    /// keeps nothing private.
    pub fn seen_from(&self, file: Option<&str>) -> Arc<Catalog> {
        if self.keepers.is_empty() {
            return self.catalog.clone();
        }
        let make = || {
            let hidden: HashSet<&str> =
                self.list.iter().filter(|callable| !callable.seen_from(file)).map(|callable| callable.name.as_str()).collect();
            Arc::new(Catalog::seen(&self.listed(), &|listed| !hidden.contains(listed.name.as_str())))
        };
        let folder = file.map(|file| split_file(file).0).filter(|folder| self.keepers.contains(*folder)).map(str::to_owned);
        self.seen.borrow_mut().entry(folder).or_insert_with(make).clone()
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
        self.blocks.paint(ui, &entry.call, entry.kind == EntryKind::Function, area, Some(file), theme);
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

    /// Whether the library of this file keeps what it declares private (spec 4.4).
    pub fn is_private(&self, file: &str) -> bool {
        self.private.contains(file)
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
        let is_named = |callable: &Callable| if placed.calls { callable.is_drawn_as(name) } else { callable.name == name };
        let named = || self.list.iter().filter(|callable| is_named(callable) && (!primitive || callable.file.is_none()));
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
    let query = search.trim();
    let mut shown: Vec<(i64, usize, StructureKind)> = StructureKind::ALL
        .into_iter()
        .enumerate()
        .filter_map(|(at, kind)| Catalog::search_structure(query, kind).map(|score| (score, at, kind)))
        .collect();
    if !query.is_empty() {
        shown.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    }
    let tiles = |ui: &mut egui::Ui| {
        for &(_, _, kind) in &shown {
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
            response.on_hover_text(tf!("`{word}`: click, then draw it from corner to corner; or drag it to the canvas", word));
        }
    };
    if !search.is_empty() {
        if grid {
            ui.horizontal_wrapped(tiles)
        } else {
            ui.vertical(tiles)
        };
    } else {
        egui::CollapsingHeader::new(tl!("Structures")).id_salt("Structures").default_open(true).show(ui, |ui| {
            if grid {
                ui.horizontal_wrapped(tiles)
            } else {
                ui.vertical(tiles)
            };
        });
    }
    taken
}

/// The group `Constants` of the palette: a drag of a tile to the canvas adds a named constant there.
fn constants(ui: &mut egui::Ui, search: &str, grid: bool, theme: labcraft_editor::Theme) {
    let query = search.trim();
    let mut shown: Vec<(i64, usize, ConstantKind)> = ConstantKind::ALL
        .into_iter()
        .enumerate()
        .filter_map(|(at, kind)| Catalog::search_constant(query, kind).map(|score| (score, at, kind)))
        .collect();
    if !query.is_empty() {
        shown.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    }
    let tiles = |ui: &mut egui::Ui| {
        for &(_, _, kind) in &shown {
            let word = kind.word();
            let sense = egui::Sense::drag();
            let response = if grid {
                let color = ui.visuals().text_color();
                grid::cell(ui, TILE, word, sense, |painter, corner| {
                    let area = egui::Rect::from_min_size(corner, TILE);
                    let stroke = egui::Stroke::new(1.0, theme.color("node.stroke"));
                    painter.rect_stroke(area, 3.0, stroke, egui::StrokeKind::Inside);
                    let font = egui::FontId::monospace(12.0);
                    painter.text(area.center(), egui::Align2::CENTER_CENTER, kind.first_value(), font, color);
                })
            } else {
                ui.add(egui::Label::new(word).selectable(false).sense(sense))
            };
            if response.drag_started() {
                response.dnd_set_drag_payload(kind);
            }
            if response.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            } else if response.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            }
            response.on_hover_text(tf!("`{word}`: drag it to the canvas", word));
        }
    };
    if !search.is_empty() {
        if grid {
            ui.horizontal_wrapped(tiles)
        } else {
            ui.vertical(tiles)
        };
    } else {
        egui::CollapsingHeader::new(tl!("Constants")).id_salt("Constants").default_open(true).show(ui, |ui| {
            if grid {
                ui.horizontal_wrapped(tiles)
            } else {
                ui.vertical(tiles)
            };
        });
    }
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
/// With the structure taken, what the menu of a function or of a type asks.
pub fn palette(ui: &mut egui::Ui, callables: &mut Callables, shows: Shows<'_>, keymap: &Keymap) -> (Option<StructureKind>, Option<Asked>) {
    let Shows { file, drawn_in, theme, list } = shows;
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            grid::views(ui, list);
            ui.add(egui::TextEdit::singleline(&mut callables.search).hint_text(tl!("Search a function")).desired_width(f32::INFINITY));
        });
    });
    if let Some(failure) = &callables.failure {
        ui.label(RichText::new(kit_i18n::message(failure)).color(ui.visuals().warn_fg_color));
    }
    // Ranked as quick insertion ranks (`Catalog::search`): the best match first, then the order of the list.
    let mut ranked: Vec<(i64, usize)> = callables
        .list
        .iter()
        .enumerate()
        .filter(|(_, callable)| callable.seen_from(file))
        .filter_map(|(at, callable)| Catalog::search(callables.search.trim(), &call_of(callable), &callable.library).map(|score| (score, at)))
        .collect();
    ranked.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let catalog = callables.seen_from(file);
    let Callables { list: callables_list, ghost, blocks, search, truncated, .. } = callables;
    blocks.file = drawn_in.map(str::to_owned);
    let grid = !*list;
    let mut clicked = None;
    // `grouped`: under the title of their library, which the names of the grid leave out.
    let mut shown = |ui: &mut egui::Ui, callables: &mut dyn Iterator<Item = &Callable>, grouped: bool| {
        if grid {
            ui.horizontal_wrapped(|ui| {
                for callable in callables {
                    let response = cell(ui, callable, (grouped, entry_of(&catalog, callable).is_some()), blocks, theme);
                    if right_clicked(ui, response.rect) {
                        clicked = Some(callable.clone());
                    }
                    dragged(ui, response, callable, &catalog, ghost, file);
                }
            });
        } else {
            for callable in callables {
                // Not selectable: the drag of a row would select its text.
                let sense = if entry_of(&catalog, callable).is_some() { egui::Sense::drag() } else { egui::Sense::hover() };
                let call = call_of(callable);
                let response = ui.add(egui::Label::new(RichText::new(&call).monospace()).selectable(false).sense(sense));
                if right_clicked(ui, response.rect) {
                    clicked = Some(callable.clone());
                }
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
        constants(ui, search.trim(), grid, theme);
        if search.trim().is_empty() {
            let mut by_library: BTreeMap<&str, Vec<&Callable>> = BTreeMap::new();
            for callable in callables_list.iter().filter(|callable| callable.seen_from(file)) {
                by_library.entry(callable.library.as_str()).or_default().push(callable);
            }
            for (library, listed) in by_library {
                // The id is the same in every language.
                let (id, title) = if library.is_empty() { ("This project", tl!("This project")) } else { (library, library) };
                let header = egui::CollapsingHeader::new(title).id_salt(id).default_open(library.is_empty());
                header.show(ui, |ui| shown(ui, &mut listed.into_iter(), true));
            }
        } else {
            shown(ui, &mut ranked.iter().filter_map(|&(_, at)| callables_list.get(at)), false);
        }
        if *truncated {
            ui.label(RichText::new(tl!("The list is cut: search to narrow it")).small().weak());
        }
    });
    // A cell that showed at this frame alone, at the end of a scroll or in a group just opened, is asked at the next.
    if blocks.waiting() {
        ui.ctx().request_repaint();
    }
    (taken, callable_menu(ui, clicked, keymap))
}

/// The menu of a function or of a type of the Palette, `clicked` in this frame: `Find every use`, and `Help`.
fn callable_menu(ui: &egui::Ui, clicked: Option<Callable>, keymap: &Keymap) -> Option<Asked> {
    let mut asked = None;
    menu_of_clicked(ui, egui::Id::unique("labcraft-callable-menu"), clicked, |ui, callable| {
        if let Some(sought) = of_callable(&callable)
            && search::entry(ui, keymap)
        {
            asked = Some(sought.asked());
        }
        let key = keys::key_of(keymap, &CommandRef::new(keys::HELP));
        if named(ui, kit_i18n::text(table::HELP_HERE), key.as_deref(), Ok(())) {
            asked = Some(Asked::Help(Box::new(Topic::callable(&callable))));
        }
    });
    asked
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

/// The badge of `Problems` (ide.md 2): the errors of the project and the problems of LabCraft, in the warning colour when
/// there is no error; none when there is nothing to count.
pub fn badge(errors: u64, lasting: usize) -> Option<Badge> {
    let lasting = u64::try_from(lasting).unwrap_or(u64::MAX);
    let said = match (errors, lasting) {
        (0, 0) => return None,
        (_, 0) => counted(errors, "error"),
        (0, _) => counted(lasting, "LabCraft problem"),
        _ => tf!("{errors}, {problems}", errors = counted(errors, "error"), problems = counted(lasting, "LabCraft problem")),
    };
    Some(Badge { count: errors.saturating_add(lasting), warn: errors == 0, said })
}

/// What the `Run` panel says of the run of a function that the window started.
pub struct RunSaid {
    /// Going, or how it ended and its outputs.
    pub said: Said,
    /// It did not run, for this error, which the panel says instead.
    pub not_run: Option<NotRun>,
    /// A click on that error goes to it.
    pub leads: bool,
    /// It ran and wrote no trace (`Record values` off): a trace shown is of an earlier run.
    pub unrecorded: bool,
    /// While it goes, how full each of its queues is, a line each.
    pub queues: Vec<Said>,
    /// Once it ended, the errors it lost, a line each, and how many besides.
    pub lost: Vec<Lost>,
    pub lost_more: u64,
}

/// Nothing to say.
impl Default for RunSaid {
    fn default() -> RunSaid {
        RunSaid {
            said: Said::as_it_is(String::new()),
            not_run: None,
            leads: false,
            unrecorded: false,
            queues: Vec::new(),
            lost: Vec::new(),
            lost_more: 0,
        }
    }
}

/// The node that lost an error, shown where it is.
pub(crate) fn to_lost(lost: &Lost) -> Asked {
    // As a diagnostic writes it: a label without its `#`, and no name for a line that has none, `@7` (commands.md 8).
    let name = Some(lost.node.trim_start_matches('#').to_owned()).filter(|name| !name.starts_with('@'));
    let node = labcraft_types::Node { name, text: String::new() };
    Asked::ShowAt { function: lost.function.clone(), file: lost.file.clone(), line: lost.line, column: lost.column, node: Some(node) }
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
}

/// `Run` (ide.md 4).
pub fn run(ui: &mut egui::Ui, shown: &Shown, values_shown: bool, panel: &RunPanel<'_>) -> Option<Asked> {
    egui::ScrollArea::vertical()
        // A place of its own for each function.
        .id_salt(("ide-run", &shown.function))
        .auto_shrink([false, false])
        // As low as the panel: 64 points at least otherwise, whose end passes the bottom of a low panel.
        .min_scrolled_height(0.0)
        .show(ui, |ui| run_body(ui, shown, values_shown, panel))
        .inner
}

/// `Console` (ide.md 4): the lines that the run of the function shown writes with `console.write_line` as they come; running the
/// function again starts it again (io.md 5). A row for each line where it is shown, its time then its text, in the font of code, and what the run did not
/// keep. `Copy` of a row takes the whole text that the program wrote with it, without its time. `none`, what it says without a line, in the language
/// shown.
pub fn console(ui: &mut egui::Ui, none: &str, console: &Console) {
    if console.is_empty() {
        ui.label(RichText::new(none).weak());
        return;
    }
    // Up to 10,000 lines: only the rows in view are laid out, each frame.
    let count = console.row_count();
    let height = ui.text_style_height(&egui::TextStyle::Monospace);
    let mut copied = None;
    ui.spacing_mut().item_spacing.y = 0.0;
    let scroll = egui::ScrollArea::vertical().auto_shrink([false, false]).stick_to_bottom(true);
    scroll.show_rows(ui, height, count + usize::from(console.more > 0), |ui, shown| {
        egui::Grid::new("ide-console").num_columns(2).spacing([12.0, 0.0]).min_row_height(height).show(ui, |ui| {
            for index in shown.start..shown.end.min(count) {
                let Some((time, text)) = console.row(index) else { continue };
                let time = time.map(crate::console::time_text).unwrap_or_default();
                let top = ui.cursor().top();
                ui.label(RichText::new(time).monospace().weak());
                // Whole on hover when it is cut.
                ui.add(egui::Label::new(RichText::new(text).monospace()).truncate());
                ui.end_row();
                if line_clicked(ui, top)
                    && let Some(line) = console.line_of(index)
                {
                    copied = Some(line.text.clone());
                }
            }
        });
        if console.more > 0 && shown.end > count {
            let more = tn!(console.more, "{n} more line not kept", "{n} more lines not kept");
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
        ui.label(tl!("Run on"));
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
                tl!("No simulation file, in real time: real names reach the instruments and devices")
            } else if hardware {
                tl!("No simulation file, on the simulated clock: a real name is not reached (io.needs_real_time); Real hardware in real time")
            } else {
                tl!("No simulation file: this window runs no native library")
            };
            ui.selectable_value(&mut chosen, RunOn::RealHardware, RunOn::RealHardware.label(real_time, hardware)).on_hover_text(hover);
        });
        if chosen != *on {
            asked = Some(Asked::RunOn(chosen));
        }
    });
    if on.reaches(real_time, hardware) {
        ui.label(RichText::new(tl!("Real hardware: real time, no simulation file; a SIM:: name is not found")).color(ui.visuals().warn_fg_color));
    }
    let Some(function) = &shown.function else {
        ui.label(RichText::new(tl!("No function shown")).weak());
        return None;
    };
    if let Some(said) = said {
        match &said.not_run {
            Some(not_run) => {
                if not_run.show(ui, said.leads) {
                    asked = not_run.fault.clone().map(|fault| Asked::ToFault(Box::new(fault)));
                }
                // What is under it is of an earlier run.
                let ended = not_run.greyed && !said.said.is_empty();
                if ended || shown.trace.is_some() {
                    ui.separator();
                }
                if ended {
                    ui.label(tf!("Last run: {said}", said = said.said));
                }
            }
            None => {
                ui.label(RichText::new(said.said.to_string()).strong());
            }
        }
        for queue in &said.queues {
            ui.label(queue.to_string());
        }
        for lost in &said.lost {
            let line = egui::Label::new(RichText::new(lost.said.to_string()).color(ui.visuals().warn_fg_color)).sense(egui::Sense::click());
            let line = ui.add(line).on_hover_cursor(egui::CursorIcon::PointingHand);
            if line.on_hover_text(tf!("{file}:{line}: click to go to the node", file = lost.file, line = lost.line)).clicked() {
                asked = Some(to_lost(lost));
            }
        }
        if said.lost_more > 0 {
            let more = tn!(said.lost_more, "{n} error more lost", "{n} errors more lost");
            ui.label(RichText::new(more).color(ui.visuals().warn_fg_color));
        }
    }
    let unrecorded = said.is_some_and(|said| said.unrecorded);
    match &shown.trace {
        Some(trace) => {
            ui.horizontal(|ui| {
                let file = &trace.file;
                ui.label(if shown.trace_opened { tf!("Trace: {file}", file) } else { tf!("Last run: {file}", file) });
                if shown.trace_opened
                    && kit_shell::icon::button(ui, kit_shell::icon::Icon::Close, true, crate::table::name("view.open_trace")).clicked()
                {
                    asked = Some(Asked::Command("view.open_trace".to_owned(), json!({ "function": function })));
                }
            });
            ui.label(trace_status(trace));
            if unrecorded {
                let stale = tf!(
                    "This run wrote no trace ({record} off): this trace, and the values on the wires, are of an earlier run",
                    record = table::name(keys::RECORD)
                );
                ui.label(RichText::new(stale).color(ui.visuals().warn_fg_color));
            }
        }
        // A run without `Record values` wrote no trace: its outputs are above.
        None if unrecorded => {
            let none = tf!("No trace: {record} was off for this run", record = table::name(keys::RECORD));
            ui.label(RichText::new(none).weak());
        }
        // Going, refused or failed: what is above says it.
        None if said.is_some() => {}
        None => {
            ui.label(RichText::new(tl!("No run of this function yet")).weak());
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
            tl!("The values shown are those of the last run recorded: this goes back to them from a trace opened by hand").to_owned()
        } else {
            tf!("No trace of a run of this function: a run writes one with {record} on", record = table::name(keys::RECORD))
        });
        if ui.button(crate::table::name(crate::keys::OPEN_TRACE)).clicked() {
            asked = Some(Asked::Window(crate::keys::OPEN_TRACE));
        }
    });
    asked
}

/// `1 error`, `2 errors`, in the language shown. `what`: the noun in English, one of those below.
pub(crate) fn counted(count: u64, what: &str) -> String {
    match what {
        "error" => tn!(count, "{n} error", "{n} errors"),
        "warning" => tn!(count, "{n} warning", "{n} warnings"),
        "problem" => tn!(count, "{n} problem", "{n} problems"),
        "LabCraft problem" => tn!(count, "{n} LabCraft problem", "{n} LabCraft problems"),
        _ => format!("{count} {what}"),
    }
}

/// How the run of a trace ended, in a few words.
pub fn trace_status(trace: &TracePart) -> String {
    let mut said = vec![tn!(trace.events, "{n} event", "{n} events")];
    if let Some(status) = &trace.status {
        said.push(status.clone());
    } else if !trace.cut {
        said.push(tl!("no end").to_owned());
    }
    if trace.cut {
        said.push(tl!("cut").to_owned());
    }
    if !trace.stale.is_empty() {
        said.push(tl!("the files have changed since").to_owned());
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

    #[test]
    fn each_noun_counted_has_its_singular_and_its_plural() {
        for noun in ["error", "warning", "problem", "LabCraft problem"] {
            assert_eq!((counted(1, noun), counted(2, noun)), (format!("1 {noun}"), format!("2 {noun}s")));
        }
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
