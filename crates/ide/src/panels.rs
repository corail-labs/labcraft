//! The panels of the window (ide.md 4), as 1a has them: `Project`, the tree of the folder; `Palette`, the functions
//! the project can call, searched; `Inspector`, what the selection is, or the function itself;
//! `Problems`, the diagnostics by file, error first; `Run`, the trace of the function shown. Each shows the
//! window it is given: the one that has focus, or for the inspector of a detached window, that window (ide.md 9).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, OnceLock};

use egui::RichText;
use kit_shell::icon::{self, Icon};
use kit_shell::icon_bar::Badge;
use kit_shell::inspector::{self, Field, Section};
use labcraft_diagram::{CallBlock, Drawing, Overlay, StructureKind};
use labcraft_editor::insertion::{self, Catalog, EntryKind};
use labcraft_editor::{Dragged, own_name};
use labcraft_engine::drawings::TracePart;
use labcraft_engine::settings::Stores;
use labcraft_engine::view::{Listed, ListedType, Opened, Published, Shown};
use labcraft_types::Severity;
use labcraft_types::listing::{Slot, Typed};
use serde_json::{Value, json};

use crate::console::{Console, RunTab};
use crate::grid;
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
    /// An action of the window (`ide.*`).
    Window(&'static str),
    /// This panel shown and brought forward: "Show in Problems" of the band of a drawing kept (ide.md 3).
    Reveal(crate::pane::Pane),
    /// `function.create` of `path`, then the function shown once the session lists it (ide.md 4).
    NewFunction { path: String },
    /// `type.create` of `path` with `definition` (ide.md 4; decision of the owner, 2026-11-19).
    NewType { path: String, definition: String },
    /// The list of types, for the definition of the new type of `path`: an alias of the type chosen.
    PickDefinition { path: String },
    /// `function.rename` or `type.rename` of `file` to `name` (ide.md 4).
    Rename { file: String, name: String },
    /// The list of types of `terminal` of the function of `file` (notation 2.4): for a new one when `add`, with its default.
    PickType { file: String, terminal: String, default: Option<String>, add: bool },
    /// What the runs of the window run on, chosen in `Run` (ide.md 4).
    RunOn(crate::running::RunOn),
    /// This tab shown, then moved into a window of its own: "Open in a window" of a line of the shipped libraries in
    /// `Project` (ide.md 4).
    OpenInWindow(Opened),
}

/// The field of "New function" or "New type" in the tree of `Project` (ide.md 4): the folder it writes in, from the
/// root of the project, the name typed, for a type its definition once the name is given, and why the last one was
/// refused.
#[derive(Clone, Debug, Default)]
pub struct NewFunction {
    pub folder: Option<String>,
    pub name: String,
    /// A type: none while its name is typed, then its definition.
    pub definition: Option<String>,
    pub is_type: bool,
    pub error: Option<String>,
    /// Sent, and the answer not back yet.
    pub pending: bool,
    /// `Save` enters it at the next frame that shows it.
    entered: bool,
    focused: bool,
}

impl NewFunction {
    /// It holds a name or a definition typed and not written yet (the gesture lock, architecture 12.5).
    pub fn typing(&self) -> bool {
        self.folder.is_some()
            && (self.pending || !self.name.trim().is_empty() || self.definition.as_ref().is_some_and(|text| !text.trim().is_empty()))
    }

    /// `Save` (ide.md 2): enters the field at the next frame that shows it, with what is typed by then, as Enter does, or
    /// Ctrl+Enter the definition of a type; `false` takes that back, when no frame showed it.
    pub fn enter(&mut self, enter: bool) {
        self.entered = enter && self.folder.is_some() && !self.pending;
    }

    /// Entered, now or at the next frame, and the answer not back yet.
    pub fn waiting(&self) -> bool {
        self.pending || self.entered
    }

    /// Opens the field in `folder` (`""` for the root).
    pub fn open(&mut self, folder: &str) {
        *self = NewFunction { folder: Some(folder.to_owned()), ..NewFunction::default() };
    }

    /// Opens the field of a new type in `folder` (`""` for the root): its name, then its definition.
    pub fn open_type(&mut self, folder: &str) {
        *self = NewFunction { folder: Some(folder.to_owned()), is_type: true, ..NewFunction::default() };
    }

    pub fn close(&mut self) {
        *self = NewFunction::default();
    }

    /// The command refused the name: the field stays, with the message.
    pub fn refused(&mut self, message: &str) {
        self.pending = false;
        self.focused = false;
        self.error = Some(message.to_owned());
    }

    /// The path of the file of the name typed, in its folder.
    fn path(&self, folder: &str) -> String {
        let extension = if self.is_type { ".lct" } else { ".lcf" };
        let name = self.name.trim();
        let file = format!("{}{extension}", name.strip_suffix(extension).unwrap_or(name));
        if folder.is_empty() { file } else { format!("{folder}/{file}") }
    }

    /// The definition of a new type, under its name: Ctrl+Enter or "Create" asks for it, "Pick a type…" makes it an
    /// alias of a type of the list, Escape closes it.
    fn definition_ui(&mut self, ui: &mut egui::Ui, folder: &str) -> Option<Asked> {
        let mut asked = None;
        let path = self.path(folder);
        ui.horizontal(|ui| {
            icon::leading(ui, Icon::File, ui.visuals().text_color());
            ui.label(format!("type {} =", self.name.trim()));
        });
        let definition = self.definition.get_or_insert_with(String::new);
        let response = ui.add_enabled(
            !self.pending,
            egui::TextEdit::multiline(definition)
                .hint_text("struct { value: f64, ok: bool }\nenum { Pass, Fail }")
                .desired_rows(2)
                .desired_width(220.0),
        );
        if !self.focused {
            response.request_focus();
            self.focused = true;
        }
        let written = definition.trim().to_owned();
        let entered = std::mem::take(&mut self.entered);
        let (escape, create) =
            ui.input(|input| (input.key_pressed(egui::Key::Escape), input.key_pressed(egui::Key::Enter) && input.modifiers.command));
        if escape && (response.has_focus() || response.lost_focus()) {
            self.close();
            return None;
        }
        ui.horizontal(|ui| {
            let ready = !self.pending && !written.is_empty();
            if ui.add_enabled(ready, egui::Button::new("Create")).clicked() || (ready && (entered || (create && response.has_focus()))) {
                asked = Some(Asked::NewType { path: path.clone(), definition: written.clone() });
            }
            if ui.add_enabled(!self.pending, egui::Button::new("Pick a type…")).clicked() {
                asked = Some(Asked::PickDefinition { path: path.clone() });
            }
        });
        if matches!(asked, Some(Asked::NewType { .. })) {
            self.pending = true;
            self.error = None;
        }
        asked
    }

    /// The field, in the folder it is for: Enter asks for the function, or goes on to the definition of a type; Escape
    /// closes it.
    fn ui(&mut self, ui: &mut egui::Ui) -> Option<Asked> {
        let folder = self.folder.clone()?;
        if self.definition.is_some() {
            let asked = self.definition_ui(ui, &folder);
            if let Some(error) = &self.error {
                ui.label(RichText::new(error.as_str()).small().color(ui.visuals().error_fg_color));
            }
            return asked;
        }
        let mut asked = None;
        ui.horizontal(|ui| {
            let (glyph, hint) = if self.is_type { (Icon::File, "name of the type") } else { (Icon::Diagram, "name of the function") };
            icon::leading(ui, glyph, ui.visuals().text_color());
            let response = ui.add_enabled(!self.pending, egui::TextEdit::singleline(&mut self.name).hint_text(hint).desired_width(140.0));
            if !self.focused {
                response.request_focus();
                self.focused = true;
            }
            let entered = std::mem::take(&mut self.entered);
            if entered {
                response.surrender_focus();
            }
            if (entered || response.lost_focus()) && !self.pending {
                let name = self.name.trim();
                if ui.input(|input| input.key_pressed(egui::Key::Escape)) || name.is_empty() {
                    self.close();
                } else if self.is_type {
                    // The definition next, under the name (decision of the owner, 2026-11-19).
                    self.definition = Some(String::new());
                    self.focused = false;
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

    /// Whether it is open on the line of `file`.
    fn on(&self, file: &str) -> bool {
        self.file.as_deref() == Some(file)
    }

    /// The field on the line: Enter asks for the rename, Escape or a name left as it was closes it.
    fn ui(&mut self, ui: &mut egui::Ui, glyph: Icon, old: &str) -> Option<Asked> {
        let file = self.file.clone()?;
        let mut asked = None;
        ui.horizontal(|ui| {
            icon::leading(ui, glyph, ui.visuals().text_color());
            let response = ui.add_enabled(!self.pending, egui::TextEdit::singleline(&mut self.name).desired_width(140.0));
            if !self.focused {
                response.request_focus();
                self.focused = true;
            }
            let entered = std::mem::take(&mut self.entered);
            if entered {
                response.surrender_focus();
            }
            if (entered || response.lost_focus()) && !self.pending {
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

/// Whether `file` holds one function only, named like it (its last name): it is shown as that function, on one line.
fn alone(file: &str, functions: &[&Listed]) -> bool {
    let stem = file.strip_suffix(".lcf").unwrap_or(file);
    matches!(functions, [only] if only.function.rsplit('.').next() == Some(stem))
}

/// The name of the root line of `Project` and its tooltip (#362): the last name of the folder shown, and its whole path.
/// `project`: the folder of the project, as the app shows it (`Snapshot::project`); `folder`: the folder open in it, as
/// the paths of the session show it (`.` for the root).
fn root_of(project: Option<&str>, folder: &str) -> (String, String) {
    let project = project.unwrap_or_default().trim_end_matches(['/', '\\']);
    let path = match (project.is_empty(), folder) {
        (true, folder) => folder.to_owned(),
        (false, ".") => project.to_owned(),
        (false, folder) => format!("{project}/{folder}"),
    };
    let name = path.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).find(|part| !part.is_empty() && *part != ".").unwrap_or(&path);
    (name.to_owned(), path)
}

/// `Project`: the files of the folder, as a tree of folders under a root line named after the folder, each file with
/// its functions. `project`: the folder of the project, as the app shows it.
/// `focused`: the function of the window that has focus, marked in the tree.
/// `new`: the field of "New function" or "New type", which a right-click on a folder, or on the tree, opens; `renaming`:
/// the field of "Rename", from the menu of a function or a type, or F2 on its line (ide.md 4). `callables`: what
/// `functions.list` gives, for the shipped libraries after the root line.
#[allow(clippy::too_many_arguments)]
pub fn project(
    ui: &mut egui::Ui,
    published: &Published,
    project: Option<&str>,
    focused: Option<&str>,
    preview_tabs: bool,
    callables: &Callables,
    new: &mut NewFunction,
    renaming: &mut Renaming,
) -> Option<Asked> {
    let Some(folder) = &published.folder else {
        ui.label(RichText::new("No folder open").weak());
        return None;
    };
    let mut asked = None;
    let menu = |ui: &mut egui::Ui, folder: &str, new: &mut NewFunction| {
        if ui.button("New function").clicked() {
            new.open(folder);
            ui.close();
        }
        if ui.button("New type").clicked() {
            new.open_type(folder);
            ui.close();
        }
    };
    // The menu of a function or a type: "Rename" first (ide.md 4).
    let line_menu = |ui: &mut egui::Ui, folder: &str, file: &str, name: &str, new: &mut NewFunction, renaming: &mut Renaming| {
        if ui.button("Rename").clicked() {
            renaming.open(file, name);
            ui.close();
        }
        ui.separator();
        menu(ui, folder, new);
    };
    // The types of each folder, after its functions.
    let mut types: BTreeMap<Vec<&str>, Vec<&ListedType>> = BTreeMap::new();
    for listed in &published.types {
        let mut parts: Vec<&str> = listed.file.split('/').collect();
        parts.pop();
        types.entry(parts).or_default().push(listed);
    }
    // By folder, then by file.
    let mut tree: BTreeMap<Vec<&str>, BTreeMap<&str, Vec<&Listed>>> = BTreeMap::new();
    for listed in &published.functions {
        let mut parts: Vec<&str> = listed.file.split('/').collect();
        let file = parts.pop().unwrap_or_default();
        tree.entry(parts).or_default().entry(file).or_default().push(listed);
    }
    // A folder of types alone is in the tree too.
    for folders in types.keys() {
        tree.entry(folders.clone()).or_default();
    }
    let (name, path) = root_of(project, folder);
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        // A folder whose header asked for "New function" or "New type": its body holds the field from the next frame.
        let mut open_in: Option<(String, bool)> = None;
        // The root line: the folder of the project, open by default, which holds its functions, its types and its
        // folders; its menu writes at the root (#362).
        // Its own state for each project; it opens when the field of a new function or type at the root is open, or that
        // field would be hidden in it.
        let mut root =
            egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), ui.make_persistent_id(("project-root", &path)), true);
        if new.folder.as_deref() == Some("") && !root.is_open() {
            root.set_open(true);
            root.store(ui.ctx());
        }
        root.show_header(ui, |ui| {
            icon::leading(ui, Icon::Folder, ui.visuals().text_color());
            ui.label(RichText::new(name).strong()).on_hover_text(path.as_str()).context_menu(|ui| {
                if ui.button("New function").clicked() {
                    open_in = Some((String::new(), false));
                    ui.close();
                }
                if ui.button("New type").clicked() {
                    open_in = Some((String::new(), true));
                    ui.close();
                }
            });
        })
        .body(|ui| {
            if new.folder.as_deref() == Some("") {
                asked = asked.take().or(new.ui(ui));
            }
            for (folders, files) in &tree {
                let joined = folders.join("/");
                let mut body = |ui: &mut egui::Ui| {
                    if !joined.is_empty() && new.folder.as_deref() == Some(joined.as_str()) {
                        asked = asked.take().or(new.ui(ui));
                    }
                    for (file, functions) in files {
                        // A file of one function of its name is that function: one line, its file on hover. Else the
                        // file, then its functions under it.
                        let alone = alone(file, functions);
                        if !alone {
                            ui.horizontal(|ui| {
                                icon::leading(ui, Icon::File, ui.visuals().weak_text_color());
                                ui.label(RichText::new(*file).small().weak());
                            });
                        }
                        for listed in functions {
                            if renaming.on(&listed.file) {
                                asked = asked.take().or(renaming.ui(ui, Icon::Diagram, own_name(&listed.function)));
                                continue;
                            }
                            let shown = focused == Some(listed.function.as_str());
                            let warned = !listed.drawable && listed.errors > 0;
                            let text = if warned {
                                RichText::new(format!("{}  ({} error{})", listed.function, listed.errors, if listed.errors == 1 { "" } else { "s" }))
                                    .color(ui.visuals().warn_fg_color)
                            } else {
                                RichText::new(&listed.function)
                            };
                            // A function opens on its diagram: the icon of the view `Diagram`, in the colour of its text.
                            let line = |ui: &mut egui::Ui| {
                                ui.horizontal(|ui| {
                                    let colour = if warned { ui.visuals().warn_fg_color } else { ui.visuals().text_color() };
                                    icon::leading(ui, Icon::Diagram, colour);
                                    ui.selectable_label(shown, text)
                                })
                                .inner
                            };
                            let response = if alone { line(ui) } else { ui.indent(("project", &listed.file, &listed.function), line).inner };
                            let response = response.on_hover_text(&listed.file);
                            response.context_menu(|ui| line_menu(ui, &joined, &listed.file, own_name(&listed.function), new, renaming));
                            if (response.hovered() || response.has_focus())
                                && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::F2))
                            {
                                renaming.open(&listed.file, own_name(&listed.function));
                            }
                            if response.double_clicked() {
                                asked = Some(Asked::Show { function: listed.function.clone(), preview: false });
                            } else if response.clicked() {
                                asked = Some(Asked::Show { function: listed.function.clone(), preview: preview_tabs });
                            }
                        }
                    }
                    // Its types: a line each, its file on hover; a click opens it in its tab, in the view `Text`, as a
                    // function opens.
                    for listed in types.get(folders).map_or(&[][..], Vec::as_slice) {
                        if renaming.on(&listed.file) {
                            asked = asked.take().or(renaming.ui(ui, Icon::File, &listed.name));
                            continue;
                        }
                        let shown = published.main.type_file.as_deref() == Some(listed.file.as_str());
                        let response = ui
                            .horizontal(|ui| {
                                icon::leading(ui, Icon::File, ui.visuals().text_color());
                                ui.selectable_label(shown, RichText::new(format!("type {}", listed.name)))
                            })
                            .inner
                            .on_hover_text(&listed.file);
                        response.context_menu(|ui| line_menu(ui, &joined, &listed.file, &listed.name, new, renaming));
                        if (response.hovered() || response.has_focus())
                            && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::F2))
                        {
                            renaming.open(&listed.file, &listed.name);
                        }
                        if response.double_clicked() {
                            asked = Some(Asked::ShowFile { file: listed.file.clone(), preview: false });
                        } else if response.clicked() {
                            asked = Some(Asked::ShowFile { file: listed.file.clone(), preview: preview_tabs });
                        }
                    }
                };
                if folders.is_empty() {
                    body(ui);
                } else {
                    let id = ui.make_persistent_id(("project-folder", folders));
                    egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, true)
                        .show_header(ui, |ui| {
                            icon::leading(ui, Icon::Folder, ui.visuals().weak_text_color());
                            ui.label(joined.as_str()).context_menu(|ui| {
                                if ui.button("New function").clicked() {
                                    open_in = Some((joined.clone(), false));
                                    ui.close();
                                }
                                if ui.button("New type").clicked() {
                                    open_in = Some((joined.clone(), true));
                                    ui.close();
                                }
                            });
                        })
                        .body(body);
                }
            }
            if published.functions.is_empty() {
                ui.label(RichText::new("No function in this folder").weak());
            }
        });
        // The shipped libraries, read only, after the root line, outside it (ide.md 4).
        asked = asked.take().or(shipped(ui, published, callables, focused, preview_tabs));
        match open_in {
            Some((folder, true)) => new.open_type(&folder),
            Some((folder, false)) => new.open(&folder),
            None => {}
        }
        // The room left under the tree: its menu writes at the root.
        let room = egui::Vec2::new(ui.available_width(), ui.available_height().clamp(24.0, 4_000.0));
        let rest = ui.allocate_response(room, egui::Sense::click());
        rest.context_menu(|ui| menu(ui, "", new));
    });
    asked
}

/// The group line **Shipped libraries** of `Project` and its lines (ide.md 4; decisions of the owner, 2026-12-11, #697):
/// closed by default, a line per library inside, closed by default too, and in each its functions then its types
/// (`type Address`), each with its help on hover. A click opens a function or a type of the library read only in its
/// tab; its right click has Open and Open in a window. A primitive has no file to open: its line gives its help only.
/// Every shipped library is there, as `functions.list` gives them, whatever the project uses.
fn shipped(ui: &mut egui::Ui, published: &Published, callables: &Callables, focused: Option<&str>, preview_tabs: bool) -> Option<Asked> {
    let mut libraries: BTreeMap<&str, Vec<&Callable>> = BTreeMap::new();
    for callable in callables.list.iter().filter(|callable| callable.shipped()) {
        libraries.entry(callable.library.as_str()).or_default().push(callable);
    }
    // A library of the project of the name of a shipped one replaces it (cli.md 3): the tree of the project holds it.
    for callable in callables.list.iter().filter(|callable| !callable.shipped()) {
        libraries.remove(callable.library.as_str());
    }
    if libraries.is_empty() {
        return None;
    }
    let mut asked = None;
    let header = |text: RichText| {
        move |ui: &mut egui::Ui| {
            icon::leading(ui, Icon::Folder, ui.visuals().weak_text_color());
            ui.add(egui::Label::new(text).sense(egui::Sense::click()))
        }
    };
    closed_group(ui, ui.make_persistent_id("project-shipped"), header(RichText::new("Shipped libraries").strong()), |ui| {
        for (library, mut callables) in libraries {
            // Its functions, then its types, each by name.
            callables.sort_by_key(|callable| (callable.kind == "type", callable.name.as_str()));
            closed_group(ui, ui.make_persistent_id(("project-shipped", library)), header(RichText::new(library)), |ui| {
                for callable in callables {
                    asked = asked.take().or(shipped_line(ui, published, callable, focused, preview_tabs));
                }
            });
        }
    });
    asked
}

/// A line that opens and closes what it holds, closed by default: by its arrow, or by a click on its header.
fn closed_group(ui: &mut egui::Ui, id: egui::Id, header: impl FnOnce(&mut egui::Ui) -> egui::Response, body: impl FnOnce(&mut egui::Ui)) {
    let state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false);
    let (_, clicked, _) = state.show_header(ui, header).body(body);
    if clicked.inner.clicked() {
        let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false);
        state.toggle(ui);
        state.store(ui.ctx());
    }
}

/// A line of a shipped library: a function or a type, which opens read only, or a primitive, which gives its help only.
fn shipped_line(ui: &mut egui::Ui, published: &Published, callable: &Callable, focused: Option<&str>, preview_tabs: bool) -> Option<Asked> {
    let is_type = callable.kind == "type";
    let name = own_name(&callable.name);
    let (icon, text) = if is_type { (Icon::File, format!("type {name}")) } else { (Icon::Diagram, name.to_owned()) };
    // Its help, worked out only while the pointer is on it.
    let hover = |response: egui::Response| if response.hovered() { response.on_hover_text(callable.help()) } else { response };
    let Some(file) = &callable.file else {
        // A primitive: its help, and nothing to open.
        hover(
            ui.horizontal(|ui| {
                icon::leading(ui, icon, ui.visuals().weak_text_color());
                ui.label(text)
            })
            .inner,
        );
        return None;
    };
    let (tab, shown) = if is_type {
        (Opened::Type(file.clone()), published.main.type_file.as_deref() == Some(file.as_str()))
    } else {
        (Opened::Function(callable.name.clone()), focused == Some(callable.name.as_str()))
    };
    let response = hover(
        ui.horizontal(|ui| {
            icon::leading(ui, icon, ui.visuals().text_color());
            ui.selectable_label(shown, text)
        })
        .inner,
    );
    let show = |preview: bool| match &tab {
        Opened::Function(function) => Asked::Show { function: function.clone(), preview },
        Opened::Type(file) => Asked::ShowFile { file: file.clone(), preview },
    };
    let mut asked = None;
    response.context_menu(|ui| {
        if ui.button("Open").clicked() {
            asked = Some(show(false));
            ui.close();
        }
        if ui.button("Open in a window").clicked() {
            asked = Some(Asked::OpenInWindow(tab.clone()));
            ui.close();
        }
    });
    if response.double_clicked() {
        asked = Some(show(false));
    } else if response.clicked() {
        asked = Some(show(preview_tabs));
    }
    asked
}

/// An entry of `functions.list`.
#[derive(Clone, Debug, PartialEq)]
pub struct Callable {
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
    /// The calls of a batch that failed for `drawn_for`: asked again at the next frame that comes, never at one asked
    /// for them, so that a session that keeps failing is not asked at every frame.
    failed: HashSet<String>,
    /// The calls whose cells the palette showed at its last frame, each once, in the order shown.
    wanted: Vec<String>,
    /// The batch asked, its calls, and what it was asked for.
    asked: Option<(Reply, Vec<String>, DrawnFor)>,
}

impl Blocks {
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
        let calls: Vec<String> = wanted.into_iter().filter(|call| !self.fresh.contains(call)).take(BATCH).collect();
        if !calls.is_empty() {
            self.asked = Some((host.send("functions.block", json!({ "names": calls, "file": file })), calls, now));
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
        let function = entry.kind == EntryKind::Function;
        let drawing = blocks.drawn.get(&entry.call).and_then(Option::as_ref).filter(|_| function);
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
        if function && !blocks.wanted.contains(&entry.call) {
            blocks.wanted.push(entry.call.clone());
        }
        if blocks.waiting() {
            ui.ctx().request_repaint();
        }
    }

    /// The entry of the function of `file`, of the project or of a shipped library (ide.md 4). By its file: a copy of a file
    /// (`read - Copy.lcf`) declares a function of the same name.
    fn of_file(&self, file: &str) -> Option<&Callable> {
        self.list.iter().find(|callable| callable.kind == "function" && callable.file.as_deref() == Some(file))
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
                let response = ui.add(egui::Label::new(RichText::new(call_of(callable)).monospace()).selectable(false).sense(sense));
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

/// How a call names the callable: `visa.open`, `settle`.
fn call_of(callable: &Callable) -> String {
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
    if function && ui.is_rect_visible(response.rect) && !blocks.wanted.contains(&name) {
        blocks.wanted.push(name);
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

/// `Inspector`: what the selection is (ide.md 4; decision of the owner, 2026-11-14): one node, one wire (its whole value),
/// one terminal of the frame, several; nothing selected, the function itself, its signature, its documentation and its
/// frame (decisions of the owner, 2026-11-16). From step 2b, a node's place (`node.place`), its view (`node.set_view`)
/// and "Remove the fixed position" (`layout.arrange`) change there, each the command of the same gesture (decision of
/// the owner, 2026-11-17); its name and its constants come with step 4. `editable_panel`: whether the elements of the
/// panel can be edited, outside a run and a lock (ide.md 3).
pub fn inspector(ui: &mut egui::Ui, published: &Published, shown: &Shown, callables: &Callables, editable_panel: bool) -> Option<Asked> {
    // A function of a shipped library shows what it is, and nothing of it is edited (ide.md 4).
    let shipped = shown.function.as_deref().is_some_and(|function| published.is_shipped(function));
    // The fields of each function keep their own typed text: a text typed for one never goes to the next shown.
    let asked = ui.push_id(("function", &shown.function), |ui| {
        ui.add_enabled_ui(!shipped, |ui| inspector_of(ui, published, shown, callables, editable_panel && !shipped)).inner
    });
    asked.inner.filter(|_| !shipped)
}

/// [`inspector`], of a window whose function can be edited.
fn inspector_of(ui: &mut egui::Ui, published: &Published, shown: &Shown, callables: &Callables, editable_panel: bool) -> Option<Asked> {
    let Some(function) = &shown.function else {
        inspector::show(ui, "Nothing shown", &[]);
        return None;
    };
    // One of a shipped library, opened read only, has its file too.
    let listed = published.functions.iter().chain(&published.shipped).find(|listed| listed.function == *function);
    let own = listed.and_then(|listed| callables.of_file(&listed.file));
    let selection = &shown.selection;
    // Elements of the panel selected (ide.md 3).
    if selection.function == *function && !selection.elements.is_empty() {
        return ui.add_enabled_ui(editable_panel, |ui| crate::panel_edit::of_selection(ui, published, shown, function)).inner;
    }
    let drawing = shown.drawing.as_deref();
    let (Some(drawing), true) = (drawing, selection.function == *function && !selection.is_empty()) else {
        let answer = of_function(ui, listed, shown, function, own)?;
        let file = published.functions.iter().find(|listed| listed.function == *function).map(|listed| listed.file.clone())?;
        return function_asked(answer, &file);
    };
    let file = published.functions.iter().find(|listed| listed.function == *function).map(|listed| listed.file.clone());
    // The values that the selection names, by one branch or by every wire of the value.
    let values: std::collections::BTreeSet<usize> = selection
        .wires
        .iter()
        .filter_map(|name| drawing.groups.iter().position(|group| group.wire.as_ref().is_some_and(|wire| wire.named.contains(name))))
        .collect();
    let overlay = shown.overlay.as_deref();
    let answer = match (selection.nodes.as_slice(), values.len(), selection.terminals.as_slice()) {
        ([node], 0, []) => of_node(ui, drawing, overlay, (own, node), callables),
        ([], 1, []) => {
            let group = values.first().copied()?;
            // "Arrange this wire" (notation 2.4): every wire of the value that the file routes.
            of_wire(ui, drawing, overlay, group)?;
            let wire = drawing.groups.get(group).and_then(|group| group.wire.as_ref())?;
            let wires: Vec<&String> = wire.entries.iter().zip(&wire.vias).filter(|(_, via)| **via).filter_map(|(entry, _)| entry.as_ref()).collect();
            // No wire named would arrange the whole function.
            if wires.is_empty() {
                return None;
            }
            return Some(Asked::Command("layout.arrange".to_owned(), json!({ "file": file?, "wires": wires })));
        }
        ([], 0, [terminal]) => {
            let slot = own.and_then(|own| own_terminal(own, terminal));
            let answer = of_terminal(ui, drawing, terminal, slot)?;
            let had_default = !labcraft_editor::frame_default(drawing, terminal).is_empty();
            return terminal_asked(answer, &file?, terminal, slot.map(|slot| slot.ty.as_str()), had_default);
        }
        (nodes, values, terminals) => {
            let mut fields = Vec::new();
            for (count, label, what) in [(nodes.len(), "Nodes", "node"), (values, "Wires", "wire"), (terminals.len(), "Terminals", "terminal")] {
                if count > 0 {
                    fields.push(Field::new(label, counted(count as u64, what)));
                }
            }
            let placed: Vec<&labcraft_diagram::Placed> =
                nodes.iter().filter_map(|name| drawing.placed.iter().find(|placed| placed.name == *name)).collect();
            fields.extend(layout_fields(&placed));
            inspector::show(ui, "Selection", &[Section { title: None, fields, text: None }])
        }
    };
    let file = file?;
    asked_of(answer?, &file, &selection.nodes, drawing)
}

/// The views a node can have, in the order of the inspector: `node.set_view` takes them so.
const VIEWS: [&str; 3] = ["default", "standard", "compact"];

/// The fields of the place and the view of nodes, which edit: one node, its place too (notation 2.4).
fn layout_fields(placed: &[&labcraft_diagram::Placed]) -> Vec<Field> {
    let mut fields = Vec::new();
    let Some(first) = placed.first() else { return fields };
    // The view that every node has, or none chosen when they differ.
    let view =
        |placed: &labcraft_diagram::Placed| VIEWS.iter().position(|view| *view == placed.view || (view == &"default" && placed.view.is_empty()));
    let chosen = view(first).filter(|chosen| placed.iter().all(|other| view(other) == Some(*chosen))).unwrap_or(usize::MAX);
    fields.push(Field::choice("View", "view", &["Default", "Standard", "Compact"], chosen));
    if placed.iter().any(|placed| placed.at.is_some()) {
        fields.push(Field::button("Fixed position", "arrange", "Remove the fixed position"));
    }
    fields
}

/// The command that a field edited asks for, on the nodes selected.
fn asked_of(answer: inspector::Answer, file: &str, nodes: &[String], drawing: &Drawing) -> Option<Asked> {
    match answer {
        inspector::Answer::Integer { key, value } => {
            // One node: its place in its frame, the other coordinate as it is (spec 11).
            let [node] = nodes else { return None };
            let at = drawing.placed.iter().position(|placed| placed.name == *node)?;
            let (x, y) = place_in_frame(drawing, at)?;
            let at = if key == "x" { [value, y] } else { [x, value] };
            Some(Asked::Command("node.place".to_owned(), json!({ "file": file, "node": node, "at": at })))
        }
        inspector::Answer::Choice { chosen, .. } => {
            let view = VIEWS.get(chosen)?;
            Some(Asked::Command("node.set_view".to_owned(), json!({ "file": file, "nodes": nodes, "view": view })))
        }
        inspector::Answer::Pressed { .. } => Some(Asked::Command("layout.arrange".to_owned(), json!({ "file": file, "nodes": nodes }))),
        // The name of a value that the node gives.
        inspector::Answer::Text { key, value: name } => {
            let value = key.strip_prefix(VALUE).filter(|_| !name.trim().is_empty())?;
            Some(Asked::Command("value.rename".to_owned(), json!({ "file": file, "value": value, "name": name.trim() })))
        }
    }
}

/// What the key of the field of the name of a value starts with, before the value.
const VALUE: &str = "value ";

/// The names of the values that a node gives, each a field (ide.md 4; #741): "Node" for its only one, the name of its
/// output otherwise. That of an output of the function is not edited there: `signature.rename` changes it. A node that
/// gives no value with a name, a structure with its label, shows how commands name it.
fn name_fields(drawing: &Drawing, placed: usize, name: &str, own: Option<&Callable>) -> Vec<Field> {
    let given: Vec<&labcraft_diagram::Port> = labcraft_editor::values_of(drawing, placed).collect();
    let field = |label: &str, value: &str| {
        if own.is_some_and(|own| own.typed.outputs.iter().any(|output| output.name == value)) {
            Field::code(label, value)
        } else {
            Field::text(label, format!("{VALUE}{value}"), value, "a name")
        }
    };
    match given.as_slice() {
        [] => vec![Field::code("Node", name)],
        [only] => vec![field("Node", &only.value)],
        // Each under the name of its output, `value` and `err` of `string.to_f64`.
        several => several.iter().map(|port| field(if port.caption.is_empty() { "Value" } else { &port.caption }, &port.value)).collect(),
    }
}

/// Where a node is in its frame, in units: where `layout` fixes it, else where the automatic placement puts it.
fn place_in_frame(drawing: &Drawing, at: usize) -> Option<(i64, i64)> {
    let (x, y) = drawing.in_frame(at)?;
    Some(((x + 50).div_euclid(100), (y + 50).div_euclid(100)))
}

/// The command of a field of the inspector of the function (notation 2.4): its documentation, a new terminal.
fn function_asked(answer: inspector::Answer, file: &str) -> Option<Asked> {
    match answer {
        inspector::Answer::Text { key, value } if key == "doc" => {
            Some(Asked::Command("function.set_doc".to_owned(), json!({ "file": file, "doc": value })))
        }
        // A name with no type: the list of types (decision of the owner, 2026-11-19).
        inspector::Answer::Text { key, value } if !value.trim().is_empty() && !crate::types::has_type(&value) => {
            let (name, default) = crate::types::name_and_default(&value);
            let side = if key == "add input" { "input" } else { "output" };
            Some(Asked::PickType { file: file.to_owned(), terminal: format!("{side} {name}"), default, add: true })
        }
        inspector::Answer::Text { key, value } if !value.trim().is_empty() => {
            let params = crate::terminal_params(file, key == "add input", &value);
            Some(Asked::Command("signature.add".to_owned(), params))
        }
        _ => None,
    }
}

/// The type of a terminal of the function of `file` (`input stop`) as its signature writes it: `element bool` for an element
/// parameter (spec 10.1).
pub(crate) fn own_slot<'a>(callables: &'a Callables, file: &str, terminal: &str) -> Option<&'a str> {
    own_terminal(callables.of_file(file)?, terminal).map(|slot| slot.ty.as_str())
}

/// A terminal of a function (`input stop`), as `functions.list` gives it.
fn own_terminal<'a>(own: &'a Callable, terminal: &str) -> Option<&'a Slot> {
    let (side, name) = terminal.split_once(' ')?;
    let typed = &own.typed;
    let slots = if side == "input" { &typed.inputs } else { &typed.outputs };
    slots.iter().find(|slot| slot.name == name)
}

/// The type of an element parameter without its `element` (`element bool` gives `bool`); none for a value parameter.
pub(crate) fn element_type(slot: &str) -> Option<&str> {
    slot.strip_prefix("element ")
}

/// The field "Kind" of an input of the function: a value, or an element of the caller (spec 10.1, #525).
const PARAMETER_KINDS: [&str; 2] = ["Value", "Element"];

/// The command of a field of the inspector of a terminal of the frame of the function (ide.md 4). `slot`: its type as
/// the signature writes it; `had_default`: whether it has a default, which an element parameter cannot keep.
fn terminal_asked(answer: inspector::Answer, file: &str, terminal: &str, slot: Option<&str>, had_default: bool) -> Option<Asked> {
    let command = |id: &str, mut params: Value| {
        if let Some(object) = params.as_object_mut() {
            object.insert("file".to_owned(), json!(file));
            object.insert("terminal".to_owned(), json!(terminal));
        }
        Some(Asked::Command(id.to_owned(), params))
    };
    match answer {
        inspector::Answer::Text { key, value } => match key.as_str() {
            "name" if !value.trim().is_empty() => command("signature.rename", json!({ "name": value.trim() })),
            // An empty default makes the input required.
            "default" => {
                let default = if value.trim().is_empty() { Value::Null } else { json!(value.trim()) };
                command("signature.set_default", json!({ "default": default }))
            }
            // An empty text removes the description.
            "description" => command("signature.set_doc", json!({ "doc": value })),
            _ => None,
        },
        inspector::Answer::Pressed { key } if key == "remove" => command("signature.remove", json!({})),
        inspector::Answer::Integer { key, value } if key == "y" => command("terminal.move", json!({ "y": value })),
        inspector::Answer::Pressed { key } if key == "unfix" => {
            Some(Asked::Command("layout.arrange".to_owned(), json!({ "file": file, "terminals": [terminal] })))
        }
        // Value or element (#525): the type stays, `element` before it or not; an input with a default loses it in the same
        // step, since an element parameter has none (spec 14.2; decision of the owner, 2026-12-05).
        inspector::Answer::Choice { key, chosen } if key == "kind" => {
            let slot = slot.filter(|slot| !slot.is_empty())?;
            let element = PARAMETER_KINDS.get(chosen) == Some(&"Element");
            let bare = match element_type(slot) {
                Some(_) if element => return None,
                Some(bare) => bare,
                None if element => slot,
                None => return None,
            };
            let ty = if element { format!("element {bare}") } else { bare.to_owned() };
            let set_type = json!({ "file": file, "terminal": terminal, "type": ty });
            if !(element && had_default) {
                return Some(Asked::Command("signature.set_type".to_owned(), set_type));
            }
            let clear = json!({ "file": file, "terminal": terminal, "default": null });
            let commands = json!([{ "id": "signature.set_default", "params": clear }, { "id": "signature.set_type", "params": set_type }]);
            Some(Asked::Command("commands.batch".to_owned(), json!({ "commands": commands, "label": "Make an element parameter" })))
        }
        inspector::Answer::Pressed { key } if key == "pick type" => {
            Some(Asked::PickType { file: file.to_owned(), terminal: terminal.to_owned(), default: None, add: false })
        }
        _ => None,
    }
}

/// The inspector of the function itself: its documentation, which edits, and "Add input", "Add output" under its
/// signature (decision of the owner, 2026-11-19).
fn of_function(ui: &mut egui::Ui, listed: Option<&Listed>, shown: &Shown, function: &str, own: Option<&Callable>) -> Option<inspector::Answer> {
    let mut sections = Vec::new();
    let mut fields = vec![Field::code("Function", function)];
    if let Some(listed) = listed {
        fields.push(Field::code("File", listed.file.as_str()));
        if listed.errors + listed.warnings > 0 {
            fields.push(Field::new("Problems", format!("{}, {}", counted(listed.errors, "error"), counted(listed.warnings, "warning"))));
        }
    }
    if let Some(callable) = own {
        fields.push(Field::code("Signature", callable.signature.as_str()));
    }
    if let Some(drawing) = &shown.drawing {
        // In units of the notation, as `layout` writes `frame size` (spec 11); the drawing counts hundredths.
        fields.push(Field::new("Frame", format!("{} × {}", drawing.width / 100, drawing.height / 100)));
        fields.push(Field::new("Nodes", drawing.placed.len().to_string()));
    }
    sections.push(Section { title: None, fields, text: None });
    // The signature, then a terminal to add on each side (notation 2.4).
    if let Some(callable) = own {
        let mut terminals = Vec::new();
        for (side, slots) in [("input", &callable.typed.inputs), ("output", &callable.typed.outputs)] {
            for slot in slots {
                terminals.push(Field::code(format!("{side} {}", slot.name), slot.ty.as_str()));
            }
        }
        terminals.push(Field::text("Add input", "add input", "", "name, then Enter"));
        terminals.push(Field::text("Add output", "add output", "", "name, then Enter"));
        sections.push(Section { title: Some("Terminals".to_owned()), fields: terminals, text: None });
        // Not before the window knows it: an empty field would write over the documentation of the file.
        if !callable.doc_left_out {
            let doc = callable.doc.as_deref().unwrap_or_default();
            sections.push(doc_section(ui, "Documentation", ("doc", doc), "What the function does (Ctrl+Enter writes it)", CUT_DOCUMENTATION));
        }
    }
    inspector::show(ui, "Function", &sections)
}

/// A documentation, or a description, in a field of several lines. One with a line that `functions.list` cut is shown, not
/// edited, since the field would write it cut: `cut` says where it is edited, unless nothing of it is (a shipped library).
fn doc_section(ui: &egui::Ui, title: &str, (key, doc): (&str, &str), hint: impl Into<String>, cut: &str) -> Section {
    let (fields, text) = match doc.lines().any(labcraft_types::is_cut) {
        true if ui.is_enabled() => (Vec::new(), Some(format!("{doc}\n\n{cut}"))),
        true => (Vec::new(), Some(doc.to_owned())),
        false => (vec![Field::text_lines("", key, doc, hint)], None),
    };
    Section { title: Some(title.to_owned()), fields, text }
}

/// The inspector of one node: the names of its values, which edit, what it calls, its signature and documentation, where it is, the values of the last run
/// on the wires it gives (ide.md 4).
fn of_node(
    ui: &mut egui::Ui,
    drawing: &Drawing,
    overlay: Option<&Overlay>,
    (own, name): (Option<&Callable>, &str),
    callables: &Callables,
) -> Option<inspector::Answer> {
    let Some((placed_at, placed)) = drawing.placed.iter().enumerate().find(|(_, placed)| placed.name == name) else {
        inspector::show(ui, "Node", &[Section { title: None, fields: vec![Field::code("Node", name)], text: None }]);
        return None;
    };
    let calls =
        drawing.groups.iter().find(|group| group.placed == Some(placed_at) && group.is_node()).map(|group| group.title.as_str()).unwrap_or_default();
    let callable = callables.list.iter().find(|callable| {
        let full = if callable.library.is_empty() { callable.name.clone() } else { format!("{}.{}", callable.library, callable.name) };
        !calls.is_empty() && full == calls
    });
    let mut fields = name_fields(drawing, placed_at, name, own);
    if !calls.is_empty() {
        fields.push(Field::code("Calls", calls));
    }
    if let Some(callable) = callable {
        fields.push(Field::code("Signature", callable.signature.as_str()));
    }
    // In units of the notation, from the corner of its frame, as `layout` writes it (spec 11); a value typed fixes it.
    let position = if placed.at.is_some() { "Fixed" } else { "Placed automatically" };
    fields.push(Field::new("Position", position));
    if let Some((x, y)) = place_in_frame(drawing, placed_at) {
        fields.push(Field::integer("X", "x", x));
        fields.push(Field::integer("Y", "y", y));
    }
    fields.extend(layout_fields(&[placed]));
    if placed.line > 0 {
        fields.push(Field::new("Line", placed.line.to_string()));
    }
    let mut sections = vec![Section { title: None, fields, text: None }];
    // The values of the last run on the wires that the node gives.
    if let Some(overlay) = overlay {
        let given: Vec<Field> = drawing
            .groups
            .iter()
            .enumerate()
            .filter_map(|(group, found)| Some((group, found.wire.as_ref()?)))
            .filter(|(_, wire)| wire.from_node.as_deref() == Some(placed.key.as_str()))
            .filter_map(|(group, wire)| Some(Field::code(wire.value.clone(), overlay.wires.get(&group)?.title.clone())))
            .collect();
        if !given.is_empty() {
            sections.push(Section { title: Some("Last run".to_owned()), fields: given, text: None });
        }
    }
    if let Some(doc) = callable.and_then(|callable| callable.doc.as_ref()) {
        sections.push(Section { title: Some("Documentation".to_owned()), fields: Vec::new(), text: Some(doc.clone()) });
    }
    inspector::show(ui, "Node", &sections)
}

/// The inspector of one wire, its whole value: its type, where it comes from and goes, its route, its value of the last
/// run (ide.md 4).
fn of_wire(ui: &mut egui::Ui, drawing: &Drawing, overlay: Option<&Overlay>, group: usize) -> Option<inspector::Answer> {
    let wire = drawing.groups.get(group).and_then(|group| group.wire.as_ref())?;
    let mut fields = vec![Field::code("Value", wire.value.as_str())];
    if !wire.ty.is_empty() {
        fields.push(Field::code("Type", wire.ty.as_str()));
    }
    if let Some(from) = &wire.from {
        fields.push(Field::code("From", from.as_str()));
    }
    if !wire.to.is_empty() {
        fields.push(Field::code("To", wire.to.join(", ")));
    }
    if wire.via {
        fields.push(Field::button("Route", "arrange", "Arrange this wire"));
    } else {
        fields.push(Field::new("Route", "Automatic"));
    }
    if let Some(valued) = overlay.and_then(|overlay| overlay.wires.get(&group)) {
        fields.push(Field::code("Last run", valued.title.as_str()));
    }
    inspector::show(ui, "Wire", &[Section { title: None, fields, text: None }])
}

/// What the inspector says of a documentation, or of a description, with a line too long to edit there.
const CUT_DOCUMENTATION: &str = "A line of this documentation is too long to edit here: edit it in the Text view";
const CUT_DESCRIPTION: &str = "A line of this description is too long to edit here: edit it in the Text view";

/// The inspector of one terminal of the frame: its name, its type and its default, as its tooltip gives them, its
/// height on its edge, which moves it (`terminal.move`), with "Remove the fixed position" when `layout` fixes it, and its
/// description, once `functions.list` gives the terminal (`slot`).
fn of_terminal(ui: &mut egui::Ui, drawing: &Drawing, name: &str, slot: Option<&Slot>) -> Option<inspector::Answer> {
    let (side, caption) = name.split_once(' ').unwrap_or(("", name));
    let mut fields = vec![Field::code("Terminal", name), Field::text("Name", "name", caption, "a name")];
    let element = slot.and_then(|slot| element_type(&slot.ty)).is_some();
    // An input takes a value or an element of the caller (spec 10.1, #525), once its signature is known.
    if side == "input" && slot.is_some() {
        fields.push(Field::choice("Kind", "kind", &PARAMETER_KINDS, usize::from(element)));
    }
    let mut ty = String::new();
    if let Some(hint) = drawing.hints.iter().find(|hint| hint.selects.as_deref() == Some(name)) {
        let mut lines = hint.text.lines();
        if let Some((_, written)) = lines.next().and_then(|line| line.split_once(": ")) {
            ty = written.to_owned();
        }
        fields.push(Field::button("Type", "pick type", format!("{} ▾", if ty.is_empty() { "choose" } else { ty.as_str() })));
        for line in lines {
            if let Some((label, value)) = line.split_once(": ") {
                let mut chars = label.chars();
                let label: String = chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default();
                // The default edits, below.
                if label != "Default" {
                    fields.push(Field::code(label, value));
                }
            }
        }
    } else {
        fields.push(Field::button("Type", "pick type", "choose ▾"));
    }
    // An input of the function: its default, which an empty field removes (spec 4); an element parameter has none (14.2).
    if side == "input" && !element {
        let default = labcraft_editor::frame_default(drawing, name);
        // A default cut by the drawing is shown, not edited: the field would write it cut.
        if labcraft_editor::default_is_cut(&default) {
            fields.push(Field::code("Default", default));
        } else {
            fields.push(Field::text("Default", "default", default, "required"));
        }
    }
    // Its height from the origin of the frame (spec 11), where it is drawn.
    let port = drawing.ports.iter().find(|port| labcraft_editor::frame_terminal(port).as_deref() == Some(name));
    if let Some((port, y)) = port.and_then(|port| Some((port, labcraft_editor::frame_height(drawing, port)?))) {
        fields.push(Field::new("Position", if port.fixed { "Fixed" } else { "Placed automatically" }));
        fields.push(Field::integer("Y", "y", y));
        if port.fixed {
            fields.push(Field::button("Fixed position", "unfix", "Remove the fixed position"));
        }
    }
    fields.push(Field::button("Terminal", "remove", "Remove"));
    let mut sections = vec![Section { title: None, fields, text: None }];
    if let Some(slot) = slot {
        let hint = format!("What this {side} is (Ctrl+Enter writes it)");
        sections.push(doc_section(ui, "Description", ("description", &slot.doc), hint, CUT_DESCRIPTION));
    }
    // The fields of each terminal keep their own typed text: a text typed for one never goes to the next selected.
    ui.push_id(("terminal", name), |ui| inspector::show(ui, "Terminal", &sections)).inner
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
fn of_labcraft(ui: &mut egui::Ui, lasting: &[Notice]) -> Option<Asked> {
    let mut asked = None;
    ui.label(RichText::new("LabCraft").strong().small());
    for notice in lasting {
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
    }
    asked
}

/// `Problems`: the problems of LabCraft that last, then the diagnostics of the project, by file, error first, with the
/// error of a text typed that does not parse before those of its file; a click shows the function, and in its view `Text`
/// the place.
pub fn problems(
    ui: &mut egui::Ui,
    published: &Published,
    shown: &Shown,
    filter: &mut ProblemsFilter,
    lasting: &[Notice],
    unparsed: &[Unparsed<'_>],
) -> Option<Asked> {
    let mut asked = None;
    ui.horizontal(|ui| {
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
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        if !lasting.is_empty() {
            asked = of_labcraft(ui, lasting);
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
                let said = format!("error, not written{at}  The text typed does not read: {}", text.message);
                let response = ui.add(egui::Label::new(RichText::new(said).color(ui.visuals().error_fg_color)).sense(egui::Sense::click()).wrap());
                if response.clicked()
                    && let Some(function) = function_of(file)
                {
                    asked = Some(Asked::ShowAt { function, file: file.to_owned(), line: text.line.unwrap_or(1), column: 1 });
                }
            }
            for diagnostic in diagnostics {
                let colour = if diagnostic.severity() == Severity::Error { ui.visuals().error_fg_color } else { ui.visuals().warn_fg_color };
                let at = diagnostic.span.map(|span| format!(":{}:{}", span.start.line, span.start.column)).unwrap_or_default();
                let text = RichText::new(format!("{} {}{at}  {}", diagnostic.severity().as_str(), diagnostic.code().as_str(), diagnostic.message))
                    .color(colour);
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
            }
        }
        if diagnostics.is_empty() && typed.is_empty() && lasting.is_empty() {
            ui.label(RichText::new("No problem").weak());
        }
    });
    asked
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
        RunTab::Run => run_body(ui, shown, values_shown, panel),
        RunTab::Console => {
            console(ui, shown.function.is_some(), panel.said.is_some(), panel.console);
            None
        }
    }
}

/// The tab `Console`: a row for each line where it is shown, its time then its text, in the font of code, and what the run did not
/// keep.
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
    let scroll = egui::ScrollArea::vertical().auto_shrink([false, false]).stick_to_bottom(true);
    scroll.show_rows(ui, height, count + usize::from(console.more > 0), |ui, shown| {
        let spacing = ui.spacing().item_spacing.y;
        egui::Grid::new("ide-console").num_columns(2).spacing([12.0, spacing]).show(ui, |ui| {
            for (time, text) in (shown.start..shown.end.min(count)).filter_map(|index| console.row(index)) {
                let time = time.map(crate::console::time_text).unwrap_or_default();
                ui.label(RichText::new(time).monospace().weak());
                ui.label(RichText::new(text).monospace());
                ui.end_row();
            }
        });
        if console.more > 0 && shown.end > count {
            let more = format!("{} more line{} not kept", console.more, if console.more == 1 { "" } else { "s" });
            ui.label(RichText::new(more).color(ui.visuals().warn_fg_color));
        }
    });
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
                if shown.trace_opened && kit_shell::icon::button(ui, kit_shell::icon::Icon::Close, true, "Back to the last run").clicked() {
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
    ui.horizontal(|ui| {
        let mut shown = values_shown;
        if ui.checkbox(&mut shown, crate::table::name(crate::keys::VALUES)).changed() {
            asked = Some(Asked::Window(crate::keys::VALUES));
        }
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

    fn listed(function: &str, file: &str) -> Listed {
        Listed {
            function: function.to_owned(),
            file: file.to_owned(),
            drawable: true,
            errors: 0,
            warnings: 0,
            needs: Vec::new(),
            inputs: Vec::new(),
            external: false,
            live: false,
        }
    }

    #[test]
    fn a_file_of_one_function_of_its_name_is_one_line_and_any_other_keeps_its_name() {
        let main = listed("main", "main.lcf");
        let helper = listed("helper", "main.lcf");
        let qualified = listed("psu.set_voltage", "psu/set_voltage.lcf");
        assert!(alone("main.lcf", &[&main]));
        assert!(alone("set_voltage.lcf", &[&qualified]));
        assert!(!alone("main.lcf", &[&main, &helper]));
        assert!(!alone("main.lcf", &[&helper]));
        assert!(!alone("main.lcf", &[]));
    }

    /// The root line of `Project` (#362): the last name of the folder, the whole path on hover; the desktop gives the path
    /// of the project, the web its name alone.
    #[test]
    fn the_root_line_is_named_after_the_last_folder_of_its_path() {
        let named = |project: Option<&str>, folder: &str| root_of(project, folder);
        assert_eq!(named(Some("/home/me/bench"), "."), ("bench".to_owned(), "/home/me/bench".to_owned()));
        assert_eq!(named(Some(r"C:\work\bench\"), "."), ("bench".to_owned(), r"C:\work\bench".to_owned()));
        assert_eq!(named(Some("bench"), "."), ("bench".to_owned(), "bench".to_owned()));
        assert_eq!(named(Some("/p"), "drivers/psu"), ("psu".to_owned(), "/p/drivers/psu".to_owned()));
        assert_eq!(named(None, "."), (".".to_owned(), ".".to_owned()));
    }

    /// The field "Kind" of an input (#525), its commands written by hand from commands.md 9.4 and the decision of the owner
    /// (2026-12-05): to an element, `signature.set_type` with `element T`, and with a default, `signature.set_default`
    /// null first, in one step; back to a value, the bare type; the kind it has already, nothing.
    #[test]
    fn the_kind_of_an_input_turns_it_into_an_element_parameter_and_back() {
        let kind = |chosen: usize| inspector::Answer::Choice { key: "kind".to_owned(), chosen };
        let asked = terminal_asked(kind(1), "f.lcf", "input stop", Some("bool"), false);
        let set = json!({ "file": "f.lcf", "terminal": "input stop", "type": "element bool" });
        assert_eq!(asked, Some(Asked::Command("signature.set_type".to_owned(), set)));
        let asked = terminal_asked(kind(1), "f.lcf", "input stop", Some("bool"), true);
        let batch = json!({ "commands": [
            { "id": "signature.set_default", "params": { "file": "f.lcf", "terminal": "input stop", "default": null } },
            { "id": "signature.set_type", "params": { "file": "f.lcf", "terminal": "input stop", "type": "element bool" } },
        ], "label": "Make an element parameter" });
        assert_eq!(asked, Some(Asked::Command("commands.batch".to_owned(), batch)));
        let asked = terminal_asked(kind(0), "f.lcf", "input stop", Some("element f64[V]"), false);
        let back = json!({ "file": "f.lcf", "terminal": "input stop", "type": "f64[V]" });
        assert_eq!(asked, Some(Asked::Command("signature.set_type".to_owned(), back)));
        assert_eq!(terminal_asked(kind(1), "f.lcf", "input stop", Some("element bool"), false), None);
        assert_eq!(terminal_asked(kind(1), "f.lcf", "input stop", None, false), None);
    }
}
