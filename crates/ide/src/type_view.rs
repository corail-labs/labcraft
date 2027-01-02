//! The view `Type` (ide.md 3, #277; decisions of the owner, 2026-12-16): a `.lct` as a form, in the tab of the type. The
//! head says `struct`, `enum` or `alias` and holds the documentation in a field; a struct is a table of its fields
//! (`Name`, `Type`, `Unit`, `Used`), an enumeration of its variants (`Variant`, `Value`, `Used`), an alias one picker of
//! type. Each gesture is one command of `type.*` (commands.md 6.7), one step. What the form shows is asked of `edit`
//! (`labcraft_edit::type_form`) on the text that the view `Text` reads of the file, and the uses of each member of the
//! session (`type.uses`), once a check: the window never waits for either (architecture 12.7).

use std::collections::BTreeMap;
use std::rc::Rc;

use craft_keymap::Keymap;
use egui::{Key, Modifiers, RichText};
use kit_i18n::{Said, counts, says, tf, tl};
use kit_shell::behind::{self, Behind};
use kit_shell::lines;
use labcraft_edit::{Form, FormKind};
use labcraft_editor::sources::{ARROWS, in_front};
use labcraft_types::Limits;
use serde_json::{Value, json};

use crate::context::{DELETE_KEY, RENAME_KEY, entry, menu_at_pointer, named, right_clicked};
use crate::host::{Host, Reply};
use crate::text::Editing;
use crate::types::Purpose;
use crate::{keys, search, table};

/// How long the close of LabCraft waits for the session to read a file *(proposed)*.
pub(crate) const READ_WAIT: std::time::Duration = std::time::Duration::from_secs(5);
/// The width of the grip at the head of a line.
const GRIP: f32 = 18.0;

/// What the uses of a member are, as the session last said them; a member without one is asked, never answered yet.
#[derive(Clone, Debug, PartialEq)]
enum Used {
    Known {
        uses: Vec<Use>,
        more: bool,
    },
    /// The session cannot tell them: the type, or one it holds, has an error.
    Unknown(String),
}

/// One use of a member, as `type.uses` names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Use {
    /// The function that uses it; none for another type that names it.
    pub function: Option<String>,
    pub file: String,
    /// What the drawing selects of it: `nodes` or `terminals`, and its name; none for a line that draws nothing.
    pub select: Option<(&'static str, String)>,
    /// How the list of the uses says it.
    pub label: Said,
}

impl Use {
    fn of(found: &Value) -> Option<Use> {
        let text = |key: &str| found.get(key).and_then(Value::as_str).map(str::to_owned);
        let file = text("file")?;
        let line = found.get("line").and_then(Value::as_u64);
        if let Some(ty) = text("type") {
            let label = match line {
                Some(line) => says!("type {ty}, line {line}", ty, line),
                None => says!("type {ty}", ty),
            };
            return Some(Use { function: None, file, select: None, label });
        }
        let function = text("function")?;
        let (select, what) = if let Some(node) = text("node") {
            (Some(("nodes", node.clone())), Said::as_it_is(node))
        } else if let Some(terminal) = text("terminal") {
            (Some(("terminals", terminal.clone())), Said::as_it_is(terminal))
        } else if let Some(value) = text("value") {
            (None, Said::as_it_is(value))
        } else if let Some(element) = text("element") {
            (None, says!("element {element}", element))
        } else {
            (None, Said::as_it_is(String::new()))
        };
        let label = match line {
            Some(line) => says!("{function} · {what}, line {line}", function = &function, what, line),
            None => says!("{function} · {what}", function = &function, what),
        };
        Some(Use { label, function: Some(function), file, select })
    }
}

/// A command sent, and what its answer brings.
enum Sent {
    /// `type.remove_member` of a member that had this many uses (and more); none when they were not known.
    Removed {
        member: String,
        uses: Option<usize>,
        more: bool,
    },
    /// `type.set_doc` of a documentation typed whose edit the window ended. `overtaken`: the file holds another one than when the edit
    /// started, and the command is sent to be refused, so that the journal keeps the text.
    Left {
        overtaken: bool,
    },
    /// `type.rename_member` of a member.
    Renamed {
        member: String,
    },
    Other,
}

/// The documentation typed.
#[derive(Clone, Default)]
struct Doc {
    text: String,
    behind: Behind,
    /// The last revision that the field was drawn with whose documentation is the one that the edit started from.
    revision: Option<String>,
}

impl Doc {
    /// The user changed it.
    fn is_changed(&self) -> bool {
        !self.behind.started_from(&self.text)
    }
}

/// A documentation typed whose edit the window ended, not the user: it waits for the file as the session reads it, to be written only
/// if nobody wrote another one meanwhile.
struct Leaving {
    doc: Doc,
    read: Reply,
}

/// A name typed in place: a member renamed, or the name of a new one.
struct Typed {
    /// The member renamed; none for a new one.
    member: Option<String>,
    text: String,
    focused: bool,
    /// `Save` enters it at the next frame that shows it.
    entered: bool,
    behind: Behind,
}

impl Typed {
    /// `member` renamed, its name in the field; none for the name of a new member.
    fn of(member: Option<String>) -> Option<Typed> {
        let text = member.clone().unwrap_or_default();
        Some(Typed { member, text, focused: false, entered: false, behind: Behind::default() })
    }
}

/// What the view asks of the window after a frame.
pub(crate) enum Wanted {
    /// The list of types, or of the units, for this purpose, on the file of the type, at this place.
    Types { purpose: Purpose, at: egui::Pos2 },
    /// This use shown: its function, and what the drawing selects of it, or the type that names it.
    Go(Use),
    /// The view `Text` of the tab: the file does not read.
    ShowText,
    /// "Find every use" of the type.
    Uses,
}

/// The view `Type` of the tab of one `.lct`.
pub(crate) struct TypeView {
    file: String,
    /// A type of a library that the project only reads: shown, read only (ide.md 3).
    read_only: bool,
    /// The view `Text` holds a text not written yet: the form shows the file as it was, read only until it is written.
    unwritten: bool,
    /// The revision of the file the form was made from, which each command is made against (`expected_revision`), and
    /// the form, or why there is none.
    revision: Option<String>,
    form: Option<Result<Rc<Form>, String>>,
    /// The uses of each member, by its name, and the check they were asked for.
    uses: BTreeMap<String, Used>,
    uses_for: Option<u64>,
    asking: Vec<(String, Reply)>,
    sent: Vec<(Sent, Reply)>,
    /// The member of the line selected.
    selected: Option<String>,
    /// The line selected takes the keyboard back once a field, a list or a dialog that took it is closed.
    back: bool,
    typed: Option<Typed>,
    /// The documentation typed, while its edit goes on ([`Behind::goes_on`]), and while no frame draws its field.
    doc: Option<Doc>,
    leaving: Vec<Leaving>,
    /// The member whose uses are listed, and where the list opens.
    listed: Option<(String, egui::Pos2)>,
    /// The member whose grip is dragged.
    dragged: Option<String>,
    /// The pass of egui that drew the field of the documentation last.
    field_drawn: Option<u64>,
}

impl TypeView {
    pub fn new(file: &str) -> TypeView {
        TypeView {
            file: file.to_owned(),
            read_only: labcraft_engine::linked::is_read_only_file(file),
            unwritten: false,
            revision: None,
            form: None,
            uses: BTreeMap::new(),
            uses_for: None,
            asking: Vec::new(),
            sent: Vec::new(),
            selected: None,
            back: false,
            typed: None,
            doc: None,
            leaving: Vec::new(),
            listed: None,
            dragged: None,
            field_drawn: None,
        }
    }

    /// The form of the file as `editing` last read or wrote it, made again at each new revision.
    fn read(&mut self, editing: &Editing) {
        let (Some(text), Some(revision)) = (editing.file_text(), editing.revision()) else { return };
        if self.revision.as_deref() == Some(revision) {
            return;
        }
        self.revision = Some(revision.to_owned());
        // Its members are asked again: a check may have come before this revision, for the members of the one before.
        self.uses_for = None;
        self.form = Some(labcraft_edit::type_form(&self.file, text, &Limits::default()).map(Rc::new).map_err(|error| error.message));
        let names = self.names();
        self.uses.retain(|member, _| names.contains(member));
        if self.selected.as_ref().is_some_and(|selected| !names.contains(selected)) {
            self.selected = None;
        }
        // The name of a member that is gone, renamed by an agent for instance: its field goes with its line. A file that does not
        // read says nothing of its members: the field comes back with the form.
        if matches!(self.form, Some(Ok(_)))
            && self.typed.as_ref().and_then(|typed| typed.member.as_ref()).is_some_and(|member| !names.contains(member))
        {
            self.typed = None;
        }
    }

    /// Nothing is changed from the form: a type of a library read only, or a text of `Text` not written yet.
    fn fixed(&self) -> bool {
        self.read_only || self.unwritten
    }

    fn names(&self) -> Vec<String> {
        self.members().iter().map(|member| member.name.clone()).collect()
    }

    fn members(&self) -> &[labcraft_edit::Member] {
        match &self.form {
            Some(Ok(form)) => &form.members,
            _ => &[],
        }
    }

    /// Once a frame, shown or not: the answers that came. What the status bar is to say, in order: what a
    /// command that was done broke, or why one was refused.
    pub fn follow(&mut self, host: &dyn Host) -> Vec<Result<Said, Said>> {
        for Leaving { doc, read } in std::mem::take(&mut self.leaving) {
            match read.take() {
                None => self.leaving.push(Leaving { doc, read }),
                Some(read) => self.write_left(host, doc, read.ok()),
            }
        }
        let mut said = Vec::new();
        let uses = &mut self.uses;
        self.asking.retain(|(member, reply)| match reply.take() {
            None => true,
            Some(answer) => {
                let used = match answer {
                    Ok(found) => Used::Known {
                        uses: found.get("uses").and_then(Value::as_array).into_iter().flatten().filter_map(Use::of).collect(),
                        more: found.get("truncated").and_then(Value::as_bool).unwrap_or(false),
                    },
                    Err(error) => Used::Unknown(error.message),
                };
                uses.insert(member.clone(), used);
                false
            }
        });
        self.sent.retain(|(sent, reply)| match reply.take() {
            None => true,
            Some(Ok(_)) => {
                if let Sent::Removed { member, uses, more } = sent {
                    said.push(Ok(removed(member, *uses, *more)));
                }
                false
            }
            Some(Err(error)) => {
                // The line keeps its name, and the selection.
                if let Sent::Renamed { member } = sent {
                    self.selected = Some(member.clone());
                }
                said.push(Err(match (sent, error.code) {
                    // The documentation typed, when the file holds another one than when its edit started.
                    (Sent::Left { overtaken: true }, "file.stale") => {
                        says!("the documentation typed is not written, since that of the file changed meanwhile")
                    }
                    // When its file is renamed, moved or deleted.
                    (Sent::Left { .. }, "path.not_found") => {
                        says!("the documentation typed is not written, since the file is no longer in the project")
                    }
                    _ => Said::as_it_is(error.message),
                }));
                false
            }
        });
        said
    }

    /// Whether it waits for an answer.
    pub fn waiting(&self) -> bool {
        !self.asking.is_empty() || !self.sent.is_empty() || !self.leaving.is_empty()
    }

    /// `Save` (ide.md 2): enters the field of a name at the next frame that shows it, with what is typed by then, as Enter
    /// does; `false` takes that back, when no frame showed it.
    pub fn enter_name(&mut self, enter: bool) {
        if let Some(typed) = &mut self.typed {
            typed.entered = enter;
        }
    }

    /// The field of a name, or that of the documentation, holds a text not written yet.
    pub fn typing(&self) -> bool {
        self.typed.as_ref().is_some_and(|typed| typed.text.trim() != typed.member.as_deref().unwrap_or_default())
            || self.doc.as_ref().is_some_and(|doc| doc.is_changed() && !self.shows(doc))
            || !self.leaving.is_empty()
    }

    /// The file held this very documentation when the window read it last.
    fn shows(&self, doc: &Doc) -> bool {
        matches!(&self.form, Some(Ok(form)) if form.doc == doc.text.trim_end())
    }

    /// The window ends the edit of the documentation, not the user: what they typed is written once the session has read the file
    /// ([`TypeView::write_left`]). The text that the window has may be old: it reads no file while it is minimized.
    pub fn leave_doc(&mut self, host: &dyn Host) {
        if let Some(doc) = self.doc.take().filter(Doc::is_changed) {
            self.leaving.push(Leaving { doc, read: host.send("file.read", json!({ "path": self.file })) });
        }
    }

    /// Its tab is closed: drops the name typed. Whether `Save` was about to enter it.
    pub fn drop_name(&mut self) -> bool {
        self.typed.take().is_some_and(|typed| typed.entered)
    }

    /// Before the app ends, when no frame comes any more: [`TypeView::leave_doc`], and waits for each read. For the desktop: on the web
    /// a thread cannot wait.
    pub fn finish(&mut self, host: &dyn Host) {
        self.leave_doc(host);
        for Leaving { doc, read } in std::mem::take(&mut self.leaving) {
            let read = read.wait(READ_WAIT).and_then(Result::ok);
            self.write_left(host, doc, read);
        }
    }

    /// Sends `doc` once its file is `read`, none when it could not be. The command names the revision of that text, if it still holds the
    /// documentation that the edit started from, so that the session refuses a write that comes in between. Else it names
    /// [`Doc::revision`], and the session writes over that text alone, or refuses, as when the file is gone.
    fn write_left(&mut self, host: &dyn Host, doc: Doc, read: Option<Value>) {
        let (mut revision, mut overtaken) = (doc.revision.clone(), false);
        // A text cut (`file.read` gives 1 MiB at most) is not the file.
        let whole = read.as_ref().filter(|read| read.get("truncated").and_then(Value::as_bool) == Some(false));
        if let Some(text) = whole.and_then(|read| read.get("text")).and_then(Value::as_str) {
            // As the view `Text` reads it: the revision is that of the bytes, before CR LF is made LF.
            match labcraft_edit::type_form(&self.file, &text.replace("\r\n", "\n"), &Limits::default()) {
                Ok(form) if form.doc == doc.text.trim_end() => return,
                Ok(form) if !doc.behind.started_from(&form.doc) => overtaken = true,
                // The session refuses a file that does not read, and says why.
                _ => revision = Some(labcraft_engine::revision(text.as_bytes())),
            }
        } else if self.shows(&doc) {
            return;
        }
        self.send_against(host, "type.set_doc", json!({ "doc": doc.text }), Sent::Left { overtaken }, revision);
    }

    /// The field of a name is about to be entered, or a text typed or a command sent has no answer yet.
    pub fn writing(&self) -> bool {
        !self.sent.is_empty() || !self.leaving.is_empty() || self.typed.as_ref().is_some_and(|typed| typed.entered)
    }

    /// Sends a command made on the form.
    fn send(&mut self, host: &dyn Host, id: &str, params: Value, sent: Sent) {
        self.send_against(host, id, params, sent, self.revision.clone());
    }

    fn send_against(&mut self, host: &dyn Host, id: &str, mut params: Value, sent: Sent, revision: Option<String>) {
        if let Some(object) = params.as_object_mut() {
            object.insert("file".to_owned(), json!(self.file));
            if let Some(revision) = revision {
                object.insert("expected_revision".to_owned(), json!({ (self.file.clone()): revision }));
            }
        }
        self.sent.push((sent, host.send(id, params)));
    }

    /// Asks the uses of each member, once for each check.
    fn ask_uses(&mut self, host: &dyn Host, checks: u64) {
        if self.uses_for == Some(checks) || !self.asking.is_empty() {
            return;
        }
        self.uses_for = Some(checks);
        for member in self.names() {
            let reply = host.send("type.uses", json!({ "file": self.file, "member": member }));
            self.asking.push((member, reply));
        }
    }

    /// `type.remove_member` of `member`, which the status bar says once it is done.
    fn remove(&mut self, ui: &egui::Ui, host: &dyn Host, member: &str) {
        let (uses, more) = match self.uses.get(member) {
            Some(Used::Known { uses, more }) => (Some(uses.len()), *more),
            _ => (None, false),
        };
        self.send(host, "type.remove_member", json!({ "member": member }), Sent::Removed { member: member.to_owned(), uses, more });
        // The line is drawn until the file is written, and takes no more keys.
        ui.memory_mut(|memory| memory.surrender_focus(self.line_id(member)));
        self.selected = None;
    }

    /// `type.move_member` of `member` to `position`, when it moves.
    fn move_to(&mut self, host: &dyn Host, member: &str, position: usize) {
        let now = self.members().iter().position(|found| found.name == member);
        if now.is_some_and(|now| now != position) && position < self.members().len() {
            self.send(host, "type.move_member", json!({ "member": member, "position": position }), Sent::Other);
        }
    }

    /// The widget of the line of `member`.
    fn line_id(&self, member: &str) -> egui::Id {
        egui::Id::unique(("labcraft-type-line", &self.file, member))
    }

    /// The line that takes the keyboard when it is given to the tab: the one selected, else the first. None in a form with no
    /// line that takes the keys.
    pub fn line_for_keys(&self) -> Option<egui::Id> {
        let members = self.members();
        let selected = members.iter().find(|member| self.selected.as_ref() == Some(&member.name));
        selected.or(members.first()).filter(|_| !self.fixed()).map(|member| self.line_id(&member.name))
    }

    /// The file is not read yet.
    pub fn is_reading(&self) -> bool {
        self.form.is_none()
    }

    /// Whether a line has the keyboard: it takes no text, and leaves the window its keys.
    pub fn has_keyboard(&self, ctx: &egui::Context) -> bool {
        ctx.memory(|memory| self.members().iter().any(|member| memory.has_focus(self.line_id(&member.name))))
    }

    /// Gives the keyboard back to the line selected ([`TypeView::back`]), unless another widget took it meanwhile. `list_open`:
    /// a list opened from the form is still there.
    fn take_back(&mut self, ui: &egui::Ui, list_open: bool) {
        let waits = list_open || self.typed.is_some() || self.doc.is_some() || !in_front(ui.ctx(), ui.layer_id()) || behind::taken(ui);
        if !self.back || waits {
            return;
        }
        let free = ui.memory(|memory| memory.focused().is_none());
        let Some(member) = self.selected.as_ref().filter(|_| free) else {
            self.back = false;
            return;
        };
        // A new name is there once the session has written it.
        if self.names().contains(member) {
            lines::focus(ui, self.line_id(member));
            self.back = false;
        }
    }

    /// The view, in `ui`, of the file as `editing` last read or wrote it (nothing while it is read), for the check
    /// `checks`. `list_open`: the list of types, or of the units, is open.
    pub fn show(&mut self, ui: &mut egui::Ui, host: &dyn Host, editing: &Editing, (checks, list_open): (u64, bool), keymap: &Keymap) -> Vec<Wanted> {
        self.read(editing);
        self.unwritten = editing.dirty();
        let mut wanted = Vec::new();
        let form = match &self.form {
            None => {
                self.doc = None;
                ui.label(RichText::new(tl!("Reading…")).weak());
                return wanted;
            }
            Some(Err(why)) => {
                ui.add_space(8.0);
                ui.label(RichText::new(tl!("This file does not read, so its form cannot be shown:")).strong());
                ui.label(RichText::new(kit_i18n::message(why)).weak());
                if ui.button(tl!("Show the text")).clicked() {
                    wanted.push(Wanted::ShowText);
                }
                return wanted;
            }
            Some(Ok(form)) => Rc::clone(form),
        };
        self.ask_uses(host, checks);
        let area = egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(6.0);
            wanted.extend(self.head(ui, host, &form, keymap));
            ui.add_space(8.0);
            match form.kind {
                FormKind::Struct | FormKind::Enum => self.table(ui, host, &form, &mut wanted),
                FormKind::Alias => self.alias(ui, &form, &mut wanted),
                FormKind::Opaque => {
                    ui.label(RichText::new(tl!("An opaque type: only the functions of its library make one")).weak());
                }
            }
        });
        // A click elsewhere in the window leaves the keyboard there; one in a list in front is the list's.
        let pressed = ui.input(|input| input.pointer.any_pressed().then(|| input.pointer.interact_pos()).flatten());
        if !list_open && pressed.is_some_and(|at| !area.inner_rect.contains(at)) && in_front(ui.ctx(), ui.layer_id()) {
            self.back = false;
        }
        // A list asked for in this frame opens after it, and takes the keyboard then.
        let list_open = list_open || wanted.iter().any(|wanted| matches!(wanted, Wanted::Types { .. }));
        self.take_back(ui, list_open);
        if self.has_keyboard(ui.ctx()) && in_front(ui.ctx(), ui.layer_id()) && !self.fixed() && self.typed.is_none() {
            self.keys(ui, host);
        }
        self.uses_list(ui.ctx(), &mut wanted);
        wanted
    }

    /// `struct Step`, whose menu lists the uses of the type, and its documentation in a field (`type.set_doc`).
    fn head(&mut self, ui: &mut egui::Ui, host: &dyn Host, form: &Form, keymap: &Keymap) -> Option<Wanted> {
        let row = ui.horizontal(|ui| {
            ui.label(RichText::new(form.kind.word()).monospace().weak());
            ui.label(RichText::new(&form.name).heading().strong());
            if labcraft_engine::linked::is_linked_file(&self.file) {
                ui.label(RichText::new(tl!("A type of a library of another folder: read only")).weak());
            } else if self.read_only {
                ui.label(RichText::new(tl!("A type of a shipped library: read only")).weak());
            } else if self.unwritten {
                let view = tl!("Text");
                ui.label(RichText::new(tf!("{view} holds changes not written yet: read only until they are", view)).weak());
            }
        });
        let mut wanted = None;
        let line = egui::Rect::from_x_y_ranges(ui.max_rect().x_range(), row.response.rect.y_range());
        menu_at_pointer(ui, ui.scope_id().with(("type-menu", &self.file)), right_clicked(ui, line), |ui| {
            if search::entry(ui, keymap) {
                wanted = Some(Wanted::Uses);
            }
        });
        self.documentation(ui, host, form);
        wanted
    }

    fn documentation(&mut self, ui: &mut egui::Ui, host: &dyn Host, form: &Form) {
        if self.fixed() {
            if !form.doc.is_empty() {
                ui.label(&form.doc);
            }
            return;
        }
        let pass = ui.ctx().cumulative_pass_nr();
        let again = self.field_drawn.replace(pass).is_some_and(|drawn| drawn + 1 < pass);
        let mut doc = self.doc.clone().unwrap_or_else(|| Doc { text: form.doc.clone(), ..Doc::default() });
        let label = tf!("Documentation of {name}", name = form.name);
        let output = egui::TextEdit::multiline(&mut doc.text).desired_rows(1).desired_width(f32::INFINITY).hint_text(tl!("Documentation")).show(ui);
        let field = &output.response.response;
        field.widget_info(|| egui::WidgetInfo::labeled(egui::Role::MultilineTextInput, true, &label));
        let left = doc.behind.follow(ui, &output);
        doc.behind.take_value(ui, field.id, &mut doc.text, &form.doc);
        if doc.behind.started_from(&form.doc) {
            doc.revision.clone_from(&self.revision);
        }
        if doc.behind.goes_on(ui, field.id) {
            self.doc = Some(doc);
            return;
        }
        if self.doc.take().is_none() {
            return;
        }
        if again || !left {
            // The user did not leave the field: its tab went to another window, or some passes did not draw it (another tab, a file that
            // did not read, changes of `Text` not written). After a single pass without it, egui still says that it lost the keyboard, as
            // when the user leaves it: `again` tells the two apart.
            self.doc = Some(doc);
            self.leave_doc(host);
        } else if doc.text.trim_end() != form.doc && !ui.input(|input| input.key_pressed(Key::Escape)) {
            // Written when the field gives the keyboard back, and not on Escape, nor when a dialog or another window takes it.
            self.send(host, "type.set_doc", json!({ "doc": doc.text }), Sent::Other);
        }
    }

    /// The type that an alias names: one picker (`type.set_alias`).
    fn alias(&mut self, ui: &mut egui::Ui, form: &Form, wanted: &mut Vec<Wanted>) {
        let ty = form.alias.clone().unwrap_or_default();
        ui.horizontal(|ui| {
            ui.label(tl!("Names the type"));
            let button = ui.add_enabled(!self.fixed(), egui::Button::new(RichText::new(&ty).monospace()));
            button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, !self.fixed(), tf!("Type of {name}: {ty}", name = form.name, ty)));
            if button.clicked() {
                wanted.push(Wanted::Types { purpose: Purpose::Alias { name: form.name.clone() }, at: button.rect.left_bottom() });
            }
        });
    }

    /// The table of the members: a line each, with its grip, and "Add field" or "Add variant" under the last.
    fn table(&mut self, ui: &mut egui::Ui, host: &dyn Host, form: &Form, wanted: &mut Vec<Wanted>) {
        let is_struct = form.kind == FormKind::Struct;
        let headers = if is_struct {
            vec!["", tl!("Name"), tl!("Type"), tl!("Unit"), tl!("Used")]
        } else {
            vec!["", tl!("Variant"), tl!("Value"), tl!("Used")]
        };
        let mut lines: Vec<egui::Rect> = Vec::new();
        let mut asked: Vec<Line> = Vec::new();
        egui::Grid::new(("labcraft-type-form", &self.file)).num_columns(headers.len()).spacing([14.0, 6.0]).striped(true).show(ui, |ui| {
            for header in &headers {
                ui.label(RichText::new(*header).small().strong());
            }
            ui.end_row();
            for (at, member) in form.members.iter().enumerate() {
                let selected = self.selected.as_deref() == Some(member.name.as_str());
                let (place, mut grip) = ui.allocate_exact_size(egui::vec2(GRIP, 18.0), egui::Sense::click_and_drag());
                let colour = if grip.hovered() && !self.fixed() { ui.visuals().text_color() } else { ui.visuals().weak_text_color() };
                kit_shell::icon::paint(
                    ui,
                    egui::Rect::from_center_size(place.center(), egui::Vec2::splat(14.0)),
                    kit_shell::icon::Icon::Grip,
                    colour,
                );
                if !self.fixed() {
                    grip = grip.on_hover_cursor(egui::CursorIcon::Grab);
                }
                grip.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, !self.fixed(), tf!("Move {name}", name = member.name)));
                let mut row = grip.rect;
                if grip.clicked() || grip.drag_started() {
                    asked.push(Line::Select(member.name.clone()));
                }
                if grip.drag_started() && !self.fixed() {
                    self.dragged = Some(member.name.clone());
                }
                // The name, or its field while it is renamed.
                let renaming = self.typed.as_ref().is_some_and(|typed| typed.member.as_deref() == Some(member.name.as_str()));
                let name = if renaming { self.name_field(ui, &tf!("New name of {name}", name = member.name)) } else { None };
                let name_cell = match name {
                    Some((response, done)) => {
                        if let Some(done) = done {
                            asked.push(done);
                        }
                        response
                    }
                    None => cell(ui, selected, &member.name, &tf!("Name of {name}", name = member.name), true),
                };
                row = row.union(name_cell.rect);
                if name_cell.clicked() && !renaming {
                    asked.push(Line::Select(member.name.clone()));
                    if !self.fixed() {
                        asked.push(Line::Rename(member.name.clone()));
                    }
                }
                let on_value = if is_struct {
                    let ty = cell(ui, selected, &member.base, &tf!("Type of {name}: {ty}", name = member.name, ty = member.ty), false);
                    if ty.clicked() {
                        asked.push(Line::Select(member.name.clone()));
                        if !self.fixed() {
                            wanted.push(Wanted::Types {
                                purpose: Purpose::Member { member: member.name.clone(), unit: member.unit.clone() },
                                at: ty.rect.left_bottom(),
                            });
                        }
                    }
                    let unit = member.unit.clone().unwrap_or_else(|| "—".to_owned());
                    let unit_cell = if member.takes_unit {
                        let said = member.unit.as_deref().unwrap_or(tl!("none"));
                        cell(ui, selected, &unit, &tf!("Unit of {name}: {unit}", name = member.name, unit = said), false)
                    } else {
                        ui.label("")
                    };
                    if unit_cell.clicked() && member.takes_unit {
                        asked.push(Line::Select(member.name.clone()));
                        if !self.fixed() {
                            let purpose = Purpose::MemberUnit { member: member.name.clone(), ty: member.ty.clone() };
                            wanted.push(Wanted::Types { purpose, at: unit_cell.rect.left_bottom() });
                        }
                    }
                    row = row.union(ty.rect).union(unit_cell.rect);
                    false
                } else {
                    let (values, on_value) = self.values(ui, member, selected, wanted, &mut asked);
                    row = row.union(values);
                    on_value
                };
                let used = self.used_cell(ui, &member.name, selected);
                row = row.union(used.rect);
                if used.clicked() {
                    asked.push(Line::Select(member.name.clone()));
                    self.listed = Some((member.name.clone(), used.rect.left_bottom()));
                }
                // The context menu of a line, on all its cells, the empty ones too, with the keys that the line reads (`keys`); a value has its own.
                if !self.fixed() {
                    let clicked = !on_value && right_clicked(ui, row);
                    if clicked {
                        asked.push(Line::Select(member.name.clone()));
                    }
                    let menu = grip.id.with("menu");
                    // Escape closes the menu, and egui takes the keyboard away with it.
                    self.back |= egui::Popup::is_id_open(ui.ctx(), menu);
                    menu_at_pointer(ui, menu, clicked, |ui| {
                        let up = if at > 0 { Ok(()) } else { Err(tl!("It is the first line").to_owned()) };
                        if named(ui, kit_i18n::text(table::MOVE_UP), Some("Alt+Up"), up) {
                            asked.push(Line::Move(member.name.clone(), at.saturating_sub(1)));
                        }
                        let down = if at + 1 < form.members.len() { Ok(()) } else { Err(tl!("It is the last line").to_owned()) };
                        if named(ui, kit_i18n::text(table::MOVE_DOWN), Some("Alt+Down"), down) {
                            asked.push(Line::Move(member.name.clone(), at + 1));
                        }
                        if entry(ui, keys::RENAME, Some(RENAME_KEY), Ok(())) {
                            asked.push(Line::Rename(member.name.clone()));
                        }
                        if entry(ui, keys::DELETE, Some(DELETE_KEY), Ok(())) {
                            asked.push(Line::Remove(member.name.clone()));
                        }
                    });
                }
                self.line(ui, row, &member.name, is_struct);
                lines.push(row);
                ui.end_row();
            }
        });
        self.drag(ui, host, &lines, form);
        if !self.fixed() {
            ui.add_space(6.0);
            let adding = self.typed.as_ref().is_some_and(|typed| typed.member.is_none());
            let add = if is_struct { tl!("Add field") } else { tl!("Add variant") };
            if adding {
                let hint = if is_struct { tl!("Name of the new field") } else { tl!("Name of the new variant") };
                if let Some((_, Some(done))) = self.name_field(ui, hint) {
                    asked.push(done);
                }
            } else if ui.button(add).clicked() {
                self.typed = Typed::of(None);
            }
        }
        for line in asked {
            self.line_asked(host, line, is_struct, ui, wanted);
        }
        self.back |= wanted.iter().any(|wanted| matches!(wanted, Wanted::Types { .. }));
    }

    /// The widget of a whole line, just drawn over `row`, which takes the keyboard for its keys. A line that has it is the one selected.
    fn line(&mut self, ui: &egui::Ui, row: egui::Rect, member: &str, is_struct: bool) {
        if self.fixed() {
            return;
        }
        let id = self.line_id(member);
        let line = ui.interact(row, id, egui::Sense::focusable_noninteractive());
        line.widget_info(|| {
            let name = if is_struct { tf!("Field {member}", member) } else { tf!("Variant {member}", member) };
            egui::WidgetInfo::labeled(egui::Role::Row, true, name)
        });
        self.back |= behind::shut_out(ui, id);
        if ui.memory(|memory| memory.has_focus(id)) {
            ui.memory_mut(|memory| memory.set_focus_lock_filter(id, ARROWS));
            self.selected = Some(member.to_owned());
        }
    }

    /// The types of the values of a variant, each a button that changes it, then `+` that adds one.
    fn values(
        &mut self,
        ui: &mut egui::Ui,
        member: &labcraft_edit::Member,
        selected: bool,
        wanted: &mut Vec<Wanted>,
        asked: &mut Vec<Line>,
    ) -> (egui::Rect, bool) {
        let mut on_value = false;
        let inner = ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let mut rect = egui::Rect::NOTHING;
            for (index, value) in member.values.iter().enumerate() {
                let label = tf!("Value {index} of {member}: {value}", index = index + 1, member = member.name, value);
                let button = cell(ui, selected, value, &label, false);
                rect = rect.union(button.rect);
                if button.clicked() {
                    asked.push(Line::Select(member.name.clone()));
                    if !self.fixed() {
                        let purpose = Purpose::Values { member: member.name.clone(), values: member.values.clone(), at: Some(index) };
                        wanted.push(Wanted::Types { purpose, at: button.rect.left_bottom() });
                    }
                }
                if !self.fixed() {
                    on_value |= button.secondary_clicked();
                    button.context_menu(|ui| {
                        if named(ui, kit_i18n::text(table::REMOVE_THE_VALUE), None, Ok(())) {
                            let mut values = member.values.clone();
                            values.remove(index);
                            asked.push(Line::Values(member.name.clone(), values));
                        }
                    });
                }
            }
            if member.values.is_empty() {
                let none = ui.label(RichText::new("—").weak());
                none.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, tf!("Value of {member}: none", member = member.name)));
                rect = rect.union(none.rect);
            }
            if !self.fixed() {
                let add = ui.small_button("+");
                add.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tf!("Add a value to {member}", member = member.name)));
                rect = rect.union(add.rect);
                if add.clicked() {
                    asked.push(Line::Select(member.name.clone()));
                    let purpose = Purpose::Values { member: member.name.clone(), values: member.values.clone(), at: None };
                    wanted.push(Wanted::Types { purpose, at: add.rect.left_bottom() });
                }
            }
            rect
        });
        (inner.inner.union(inner.response.rect), on_value)
    }

    /// `Used`: how many uses, `new` for none, `…` while asked.
    fn used_cell(&self, ui: &mut egui::Ui, member: &str, selected: bool) -> egui::Response {
        let (text, hover) = match self.uses.get(member) {
            None => ("…".to_owned(), None),
            Some(Used::Known { uses, more: false }) if uses.is_empty() => (tl!("new").to_owned(), None),
            Some(Used::Known { uses, more }) => (if *more { format!("{}+", uses.len()) } else { uses.len().to_string() }, None),
            Some(Used::Unknown(why)) => ("?".to_owned(), Some(why.clone())),
        };
        let response = cell(ui, selected, &text, &tf!("Used of {member}: {text}", member, text), false);
        match hover {
            Some(why) => response.on_hover_text(kit_i18n::message(&why)),
            None => response,
        }
    }

    /// The field of a name typed in place: its response, and what it asks once it gives the keyboard back, as the fields of
    /// `Project` do: the name typed, or to close it after Escape or with nothing typed.
    fn name_field(&mut self, ui: &mut egui::Ui, label: &str) -> Option<(egui::Response, Option<Line>)> {
        let typed = self.typed.as_mut()?;
        let output = egui::TextEdit::singleline(&mut typed.text).desired_width(140.0).hint_text(label).show(ui);
        let field = output.response.response.clone();
        field.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, label));
        if !typed.focused {
            // It opens with its name selected, so that what is typed replaces it.
            typed.behind.select_all(ui, field.id, &typed.text);
            field.request_focus();
            typed.focused = true;
            return Some((field, None));
        }
        let left = typed.behind.follow(ui, &output);
        let entered = std::mem::take(&mut typed.entered);
        if entered {
            field.surrender_focus();
        }
        let left = entered || left;
        // The Enter that gives the name is the field's: the list of types that it opens does not take it too.
        if left {
            ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter));
        }
        // Escape takes the keyboard from a field that has it: one that has it here took it in this frame, and the key was for what was
        // in front.
        let escape = left && ui.input(|input| input.key_pressed(Key::Escape));
        let done = if left && !escape && !typed.text.trim().is_empty() {
            Some(Line::Named(typed.member.clone(), typed.text.trim().to_owned()))
        } else if left {
            Some(Line::Unnamed)
        } else {
            None
        };
        Some((field, done))
    }

    /// The grip dragged: a line drawn where the member would go, and `type.move_member` when it is dropped.
    fn drag(&mut self, ui: &mut egui::Ui, host: &dyn Host, lines: &[egui::Rect], form: &Form) {
        let Some(member) = self.dragged.clone() else { return };
        let pointer = ui.ctx().pointer_interact_pos();
        let target = pointer.map(|at| lines.iter().filter(|line| at.y > line.center().y).count());
        let from = form.members.iter().position(|found| found.name == member);
        // The place after the move: past its own line, one less.
        let position = match (target, from) {
            (Some(target), Some(from)) if target > from => Some(target - 1),
            (target, _) => target,
        };
        if let (Some(target), Some(first)) = (target, lines.first()) {
            let y = lines.get(target).map_or_else(|| lines.last().map_or(first.bottom(), |last| last.bottom()), |line| line.top()) - 3.0;
            let stroke = egui::Stroke::new(2.0, ui.visuals().selection.stroke.color);
            ui.painter().hline(first.left()..=lines.iter().fold(first.right(), |right, line| right.max(line.right())), y, stroke);
        }
        if ui.input(|input| input.pointer.any_released()) {
            self.dragged = None;
            if let Some(position) = position {
                self.move_to(host, &member, position);
            }
        }
    }

    /// Delete removes the line selected, Alt+Up and Alt+Down move it, F2 renames it.
    fn keys(&mut self, ui: &mut egui::Ui, host: &dyn Host) {
        let Some(member) = self.selected.clone() else { return };
        let Some(at) = self.members().iter().position(|found| found.name == member) else { return };
        let (delete, up, down, rename) = ui.input_mut(|input| {
            (
                input.consume_key(Modifiers::NONE, Key::Delete) || input.consume_key(Modifiers::NONE, Key::Backspace),
                input.consume_key(Modifiers::ALT, Key::ArrowUp),
                input.consume_key(Modifiers::ALT, Key::ArrowDown),
                input.consume_key(Modifiers::NONE, Key::F2),
            )
        });
        if delete {
            self.remove(ui, host, &member);
        } else if up && at > 0 {
            self.move_to(host, &member, at - 1);
        } else if down {
            self.move_to(host, &member, at + 1);
        } else if rename {
            self.typed = Typed::of(Some(member));
        }
    }

    /// What a line asked during the frame.
    fn line_asked(&mut self, host: &dyn Host, line: Line, is_struct: bool, ui: &egui::Ui, wanted: &mut Vec<Wanted>) {
        match line {
            Line::Select(member) => {
                if !self.fixed() {
                    lines::focus(ui, self.line_id(&member));
                }
                self.selected = Some(member);
            }
            Line::Rename(member) => self.typed = Typed::of(Some(member)),
            Line::Move(member, position) => self.move_to(host, &member, position),
            Line::Remove(member) => self.remove(ui, host, &member),
            Line::Values(member, values) => self.send(host, "type.set_member", json!({ "member": member, "values": values }), Sent::Other),
            Line::Unnamed => (self.typed, self.back) = (None, true),
            Line::Named(member, name) => {
                (self.typed, self.back) = (None, true);
                match member {
                    Some(member) if member != name && !name.is_empty() => {
                        let params = json!({ "member": member, "name": name });
                        self.send(host, "type.rename_member", params, Sent::Renamed { member });
                        self.selected = Some(name);
                    }
                    Some(_) => {}
                    // A field then takes its type, from the list; a variant is added at once, holding nothing.
                    None if name.is_empty() => {}
                    None if is_struct => {
                        let at = ui.min_rect().left_bottom();
                        wanted.push(Wanted::Types { purpose: Purpose::AddField { name }, at });
                    }
                    None => self.send(host, "type.add_member", json!({ "name": name }), Sent::Other),
                }
            }
        }
    }

    /// The uses of the member whose `Used` was clicked, in a list over the view: a click on one shows it.
    fn uses_list(&mut self, ctx: &egui::Context, wanted: &mut Vec<Wanted>) {
        let Some((member, at)) = self.listed.clone() else { return };
        let mut chosen = None;
        let area =
            egui::Area::new(egui::Id::unique(("labcraft-type-uses", &self.file))).order(egui::Order::Foreground).fixed_pos(at).show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_min_width(220.0);
                    ui.label(RichText::new(tf!("The uses of {member}", member)).small().weak());
                    match self.uses.get(&member) {
                        None => {
                            ui.label(RichText::new(tl!("Asking…")).weak());
                        }
                        Some(Used::Unknown(why)) => {
                            ui.label(RichText::new(kit_i18n::message(why)).weak());
                        }
                        Some(Used::Known { uses, more }) => {
                            if uses.is_empty() {
                                ui.label(RichText::new(tl!("Nothing uses it yet")).weak());
                            }
                            for found in uses {
                                if ui.selectable_label(false, RichText::new(found.label.to_string()).monospace()).clicked() {
                                    chosen = Some(found.clone());
                                }
                            }
                            if *more {
                                ui.label(RichText::new(tl!("And more: the first 200 are listed")).weak());
                            }
                        }
                    }
                });
            });
        let escape = ctx.input(|input| input.key_pressed(Key::Escape));
        let clicked_elsewhere = ctx.input(|input| input.pointer.any_pressed().then(|| input.pointer.interact_pos()).flatten());
        // Behind a dialog, its keys and its clicks are the dialog's (ide.md 2).
        let front = in_front(ctx, area.response.layer_id);
        let opened_now = area.response.rect.min == at && ctx.input(|input| input.pointer.any_released());
        // Escape takes the keyboard from the line, as from any widget.
        self.back |= front && escape;
        if let Some(found) = chosen {
            self.listed = None;
            wanted.push(Wanted::Go(found));
        } else if front && (escape || (!opened_now && clicked_elsewhere.is_some_and(|pressed| !area.response.rect.contains(pressed)))) {
            self.listed = None;
        }
    }
}

/// What a line asks, taken once the table is drawn.
enum Line {
    Select(String),
    Rename(String),
    Move(String, usize),
    Remove(String),
    /// The types of the values of a variant, in place of those it holds.
    Values(String, Vec<String>),
    /// The name typed: of a member renamed, or of a new one.
    Named(Option<String>, String),
    /// The field of the name closed without one.
    Unnamed,
}

/// A cell of the table: its text, selectable as its line is, named for AccessKit by `label`.
fn cell(ui: &mut egui::Ui, selected: bool, text: &str, label: &str, strong: bool) -> egui::Response {
    let rich = if strong { RichText::new(text).monospace().strong() } else { RichText::new(text).monospace() };
    let response = ui.selectable_label(selected, rich);
    let label = label.to_owned();
    response.widget_info(move || egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
    response
}

/// What the status bar says once a member is removed (ide.md 3): how many uses are now unknown, and that undo puts it back.
/// Uses that were not known (`type.uses` refused, or had not answered) are not counted: `Problems` lists what broke.
fn removed(member: &str, uses: Option<usize>, more: bool) -> Said {
    let ctrl = labcraft_editor::CTRL;
    match (uses, more) {
        (None, _) => {
            says!("Removed `{member}`: {problems} lists the uses now unknown. {ctrl}+Z puts it back.", member, problems = says!("Problems"), ctrl)
        }
        (Some(0), false) => says!("Removed `{member}`: nothing used it. {ctrl}+Z puts it back.", member, ctrl),
        (Some(count), false) => counts!(
            count,
            "Removed `{member}`: {n} use is now unknown. {ctrl}+Z puts it back.",
            "Removed `{member}`: {n} uses are now unknown. {ctrl}+Z puts it back.",
            member,
            ctrl
        ),
        (Some(count), true) => counts!(
            count,
            "Removed `{member}`: more than {n} uses are now unknown. {ctrl}+Z puts it back.",
            "Removed `{member}`: more than {n} uses are now unknown. {ctrl}+Z puts it back.",
            member,
            ctrl
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The words of ide.md 3: "Removed `low`: 2 uses are now unknown. Ctrl+Z puts it back."
    #[test]
    fn the_status_bar_counts_the_uses_now_unknown() {
        let ctrl = labcraft_editor::CTRL;
        assert_eq!(removed("low", Some(2), false).english(), format!("Removed `low`: 2 uses are now unknown. {ctrl}+Z puts it back."));
        assert_eq!(removed("low", Some(1), false).english(), format!("Removed `low`: 1 use is now unknown. {ctrl}+Z puts it back."));
        assert_eq!(removed("low", Some(0), false).english(), format!("Removed `low`: nothing used it. {ctrl}+Z puts it back."));
        assert_eq!(removed("low", Some(200), true).english(), format!("Removed `low`: more than 200 uses are now unknown. {ctrl}+Z puts it back."));
        // Uses not known are never counted as none.
        assert_eq!(removed("low", None, false).english(), format!("Removed `low`: Problems lists the uses now unknown. {ctrl}+Z puts it back."));
    }

    /// A use as `type.uses` gives it (commands.md 6.7): a node and a terminal are selected, a line that reads a field and
    /// another type are shown.
    #[test]
    fn a_use_says_its_function_and_what_the_drawing_selects() {
        let node = Use::of(&json!({ "function": "judge", "file": "judge.lcf", "node": "ok", "line": 7 })).unwrap();
        assert_eq!(
            (node.function.as_deref(), node.select, node.label.english().as_str()),
            (Some("judge"), Some(("nodes", "ok".to_owned())), "judge · ok, line 7")
        );
        let terminal = Use::of(&json!({ "function": "judge", "file": "judge.lcf", "terminal": "output verdict", "line": 6 })).unwrap();
        assert_eq!(terminal.select, Some(("terminals", "output verdict".to_owned())));
        let value = Use::of(&json!({ "function": "f", "file": "f.lcf", "value": "k", "line": 3 })).unwrap();
        assert_eq!((value.select, value.label.english().as_str()), (None, "f · k, line 3"));
        let ty = Use::of(&json!({ "type": "Plan", "file": "Plan.lct", "line": 5 })).unwrap();
        assert_eq!((ty.function, ty.label.english().as_str()), (None, "type Plan, line 5"));
    }
}
