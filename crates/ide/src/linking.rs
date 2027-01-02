//! What the window does with the libraries of other folders (ide.md 4, "Libraries"): the dialog that adds one, a copy in the place of a
//! link, another folder for one, and the question of a copy that another library needs too. Each is one command of the session, whose
//! answer comes at a later frame (architecture 12.7).

use std::path::PathBuf;

use egui::RichText;
use kit_i18n::{Said, counts, en, says, tl};
use kit_shell::dialog;
use kit_shell::theme;
use labcraft_engine::CommandError;
use labcraft_engine::view::{Opened, Published};
use serde_json::{Value, json};

use crate::add_library::{self, Dialog};
use crate::host::{Host, Reply};
use crate::{panels, table};

/// What a folder of the disk is asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FolderFor {
    /// The dialog `Add library`.
    Adding,
    /// The library of this name in `dependencies`, which is somewhere else.
    Library(String),
}

/// What a line of `Project`, a page or a problem asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked {
    /// The dialog `Add library`.
    Add,
    /// Copies in the place of the links of these.
    Copy(Vec<String>),
    /// Another folder for this one.
    Choose(String),
    /// This folder, in the window of its project.
    Edit(PathBuf),
}

/// A command sent.
#[derive(Debug)]
enum Sent {
    /// The libraries asked for, and the path that each had.
    Copy(Vec<(String, String)>),
    Folder,
}

/// What the status bar says of an answer.
pub(crate) enum Told {
    Done(Said),
    Refused(Said),
}

/// The question of a copy that libraries still linked need too: those asked for, and the others.
#[derive(Default)]
struct Together {
    asked: Vec<String>,
    with: Vec<String>,
    keyboard: dialog::Keyboard,
    place: dialog::Place,
}

#[derive(Default)]
pub(crate) struct Linking {
    pub adding: Dialog,
    sent: Vec<(Sent, Reply)>,
    together: Together,
    /// The library added last, until the tree has its line.
    added: Option<Opened>,
}

/// What a library that is not found offers, in `Problems` and on its page.
pub(crate) const CHOOSE_ITS_FOLDER: &str = en!("Choose its folder…");

/// What to do for a library that is not found.
pub(crate) fn ask_for(name: &str) -> Said {
    says!("Ask whoever gave you this project for the folder {name}, then choose it here.", name)
}

/// The link of this library removed.
pub(crate) fn remove(name: &str) -> panels::Asked {
    panels::Asked::Command("library.unlink".to_owned(), json!({ "name": name }))
}

/// That these libraries of other folders changed since the project was last open here, and the page to open: none for those that only
/// another library names.
pub(crate) fn changed(libraries: &[String], view: &Published) -> (Said, Option<Opened>) {
    let page = libraries.iter().find_map(|name| view.linked.iter().find(|linked| linked.page.name == *name)).map(|linked| &linked.page);
    let said = says!("{libraries} changed since you last opened this project", libraries = named(libraries.iter().cloned()));
    let said = match page {
        Some(_) if libraries.len() == 1 => says!("{said}. {open}", said, open = says!("Open its page")),
        Some(page) => says!("{said}. {open}", said, open = says!("Open the page of {name}", name = &page.name)),
        None => said,
    };
    (said, page.map(|page| Opened::Library(page.file.clone())))
}

/// The texts of a list of an answer.
pub(crate) fn texts(list: Option<&Value>) -> Vec<&str> {
    list.and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect()
}

/// The names of libraries, as a sentence lists them.
pub(crate) fn named(libraries: impl IntoIterator<Item = impl Into<String>>) -> Said {
    kit_i18n::list(libraries.into_iter().map(|library| Said::as_it_is(library.into())).collect())
}

/// What a copy did: where it came from, and the files that it left out.
fn copied(asked: &[(String, String)], answer: &Value) -> Said {
    let libraries = texts(answer.get("names").and_then(|names| names.get("libraries")));
    let said = match (libraries.as_slice(), asked) {
        ([name], [(_, path)]) => says!("Copied {name} into the project: it no longer follows {path}", name = *name, path),
        ([name], _) => says!("Copied {name} into the project", name = *name),
        _ => says!("Copied {libraries} into the project: they no longer follow their folders", libraries = named(libraries)),
    };
    let left_out = texts(answer.get("left_out"));
    let Some(first) = left_out.first() else { return said };
    let count = left_out.len();
    let files = counts!(count, "{n} file left out, which is no simulation file", "{n} files left out, which are no simulation files");
    says!("{said}. {files}: {first}", said, files, first = *first)
}

/// The end of a question that goes on with more than what was asked: `go`, which has the keyboard, since an undo takes it back, and
/// `Cancel`. `Some(true)`: go on.
pub(crate) fn go_or_cancel(ui: &mut egui::Ui, keyboard: &mut dialog::Keyboard, go: &str) -> Option<bool> {
    let mut chosen = None;
    dialog::end(ui, &[true, false], |ui, goes_on| {
        let button = if goes_on { theme::primary_button(ui, go) } else { ui.button(tl!("Cancel")) };
        if goes_on {
            keyboard.enter(&button);
        }
        dialog::ring(ui, &button);
        if button.clicked() {
            chosen = Some(goes_on);
        }
    });
    chosen
}

impl Linking {
    /// Sends the copies of the libraries `names`.
    pub fn copy(&mut self, host: &dyn Host, view: &Published, names: Vec<String>) {
        if self.sent.iter().any(|(sent, _)| matches!(sent, Sent::Copy(_))) {
            return;
        }
        let path = |name: &String| view.linked.iter().find(|linked| linked.page.name == *name).and_then(|linked| linked.path.clone());
        let asked = names.iter().map(|name| (name.clone(), path(name).unwrap_or_default())).collect();
        self.sent.push((Sent::Copy(asked), host.send("library.copy_into_project", json!({ "names": names }))));
    }

    pub fn set_folder(&mut self, host: &dyn Host, name: &str, folder: &str) {
        self.sent.push((Sent::Folder, host.send("library.set_folder", json!({ "name": name, "from": folder }))));
    }

    /// Another project is open: what was asked of the one before is no longer said.
    pub fn new_project(&mut self) {
        *self = Linking::default();
    }

    /// The answers that came: what the status bar says, and the line that the tree goes to.
    pub fn follow(&mut self, ctx: &egui::Context, view: &Published) -> (Vec<Told>, Option<Opened>) {
        let mut told = Vec::new();
        for (sent, reply) in std::mem::take(&mut self.sent) {
            match (reply.take(), sent) {
                (None, sent) => self.sent.push((sent, reply)),
                (Some(Ok(answer)), Sent::Copy(asked)) => told.push(Told::Done(copied(&asked, &answer))),
                (Some(Ok(_)), Sent::Folder) => {}
                (Some(Err(error)), sent) => told.extend(self.refused(sent, error)),
            }
        }
        if !self.sent.is_empty() {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
        // The keyboard stays in the dialog while it is open again.
        let found = self.added.take_if(|tab| !self.adding.is_open() && view.library_of(tab.name()).is_some());
        (told, found)
    }

    /// Says a refusal, or asks to copy together those that the error names.
    fn refused(&mut self, sent: Sent, error: CommandError) -> Option<Told> {
        if let (Sent::Copy(asked), Some(needs)) = (&sent, error.needs.as_ref().filter(|needs| !needs.files.is_empty())) {
            self.together =
                Together { asked: asked.iter().map(|(name, _)| name.clone()).collect(), with: needs.files.clone(), ..Together::default() };
            self.together.keyboard.open(false);
            return None;
        }
        Some(Told::Refused(Said::message(error.message)))
    }

    /// The library that the dialog added: what the status bar says of a copy, and its line to go to.
    pub fn added(&mut self, was_copied: bool, answer: &Value) -> Option<Said> {
        let name = answer.get("names").and_then(|names| names.get("library")).and_then(Value::as_str)?;
        let folder = if was_copied { name.to_owned() } else { format!("{}{name}", labcraft_engine::linked::LINKED) };
        self.added = Some(Opened::Library(labcraft_engine::manifest_of(&folder)));
        was_copied.then(|| copied(&[], answer))
    }

    /// The dialogs, when one is open; what `Add library` asks of the window.
    pub fn show(&mut self, ctx: &egui::Context, given: &add_library::Given<'_>, view: &Published) -> Vec<add_library::Wanted> {
        if self.ask_together(ctx) {
            let (asked, with) = (std::mem::take(&mut self.together.asked), std::mem::take(&mut self.together.with));
            self.copy(given.host, view, asked.into_iter().chain(with).collect());
        }
        self.adding.show(ctx, given)
    }

    /// The question of a copy that other libraries need too: whether they are all copied.
    fn ask_together(&mut self, ctx: &egui::Context) -> bool {
        let Together { asked, with, keyboard, place } = &mut self.together;
        if with.is_empty() {
            keyboard.give_back(ctx);
            return false;
        }
        keyboard.before(ctx);
        let (mut cancel, mut copy) = (false, false);
        let id = egui::Id::unique("ide-copy-together");
        let title = table::name("library.copy_into_project");
        let modal = egui::Modal::new(id).area(place.area(ctx, id, title)).frame(dialog::frame(ctx));
        let modal = dialog::show(ctx, modal, |ui| {
            let room = dialog::room(ctx, 480.0, 0.85);
            ui.set_width(room.x);
            let bottom = ui.cursor().top() + room.y;
            cancel = dialog::title(ui, title, place);
            dialog::gap(ui, dialog::GROUP);
            let why = says!(
                "A library that comes with {asked} is used by {others} too. One name is one library, so all are copied together, in one step.",
                asked = named(asked.iter().cloned()),
                others = named(with.iter().cloned())
            );
            // Hundreds of names scroll, the buttons always there.
            let most = (bottom - ui.cursor().top() - dialog::FOOTER - ui.spacing().interact_size.y).max(0.0);
            let names = egui::ScrollArea::vertical().id_salt(id.with("names")).max_height(most).min_scrolled_height(most);
            names.auto_shrink([false, true]).show(ui, |ui| ui.add(egui::Label::new(RichText::new(why.to_string())).wrap()));
            dialog::gap(ui, dialog::FOOTER);
            let count = asked.len() + with.len();
            let text = if count == 2 { tl!("Copy both").to_owned() } else { kit_i18n::tf!("Copy all {count}", count) };
            let chosen = go_or_cancel(ui, keyboard, &text);
            (copy, cancel) = (chosen == Some(true), cancel || chosen == Some(false));
        });
        let cancel = !copy && (cancel || modal.should_close());
        if copy || cancel {
            keyboard.close(ctx);
        }
        if cancel {
            with.clear();
        }
        copy
    }
}
