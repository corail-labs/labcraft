//! `Move to ▸` of a line of `Project` (ide.md 4): `library.move`, and the dialog that names what would stay behind and offers to move it
//! too. The session alone says what has to come, and judges again what the dialog sends: the files may have changed since.

use kit_i18n::{Said, counts, says, tf, tl};
use kit_shell::dialog;
use labcraft_engine::error::CommandError;
use labcraft_types::normalize;
use serde_json::{Value, json};

use crate::host::{Host, Reply};
use crate::project::split_file;

/// The width of the dialog.
const WIDTH: f32 = 480.0;
/// The height of its list, at most.
const LIST: f32 = 200.0;
/// The share of the height of the window that it takes at most.
const SHARE: f32 = 0.85;
/// A sentence names at most this many functions and types, then how many others there are.
const NAMED: usize = 3;

/// Files that go to a library of the project, `.` for its root; `create`: one made by the same step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Move {
    pub files: Vec<String>,
    pub folder: String,
    pub create: bool,
}

impl Move {
    fn place(&self) -> Said {
        place(&self.folder)
    }
}

/// A library of the project by its folder, as its line of `Project` names it.
pub fn place(folder: &str) -> Said {
    if folder == "." { says!("the root of the project") } else { Said::as_it_is(format!("`{folder}`")) }
}

/// What the session answered.
pub enum Answer {
    /// Done: where the first file is now, and what the status bar says.
    Moved { file: Option<String>, said: Said },
    /// Something would stay behind: the dialog asks.
    Asks,
    /// Refused, nothing written.
    Refused(CommandError),
}

/// What would stay behind, and why.
struct Question {
    asked: Move,
    why: Said,
    needs: Vec<String>,
    /// It was drawn: it waits behind no other dialog.
    shown: bool,
}

/// The moves that have no answer yet, and the dialog.
#[derive(Default)]
pub struct Moving {
    sent: Vec<(Move, Reply)>,
    /// The first one is shown.
    questions: Vec<Question>,
    keyboard: dialog::Keyboard,
    place: dialog::Place,
}

impl Moving {
    /// Another project is open: what was asked of the one before goes.
    pub fn new_project(&mut self) {
        self.sent.clear();
        self.questions.clear();
    }

    /// Sends the move, but for a file whose move has no answer yet: whether it was sent.
    pub fn send(&mut self, host: &dyn Host, asked: Move) -> bool {
        if self.sent.iter().any(|(sent, _)| sent.files.iter().any(|file| asked.files.contains(file))) {
            return false;
        }
        let reply = host.send("library.move", json!({ "files": asked.files, "folder": asked.folder, "create": asked.create }));
        self.sent.push((asked, reply));
        true
    }

    /// The answers that came. `undo`: the key of `Undo`, or its name.
    pub fn answers(&mut self, undo: &Said) -> Vec<(Move, Answer)> {
        let (mut answers, mut waiting) = (Vec::new(), Vec::new());
        for (asked, reply) in std::mem::take(&mut self.sent) {
            let answer = match reply.take() {
                None => {
                    waiting.push((asked, reply));
                    continue;
                }
                Some(Ok(result)) => moved(&asked, &result, undo),
                Some(Err(error)) => match error.needs.as_ref().map(|needs| needs.files.clone()).filter(|files| !files.is_empty()) {
                    Some(needs) => {
                        if self.questions.is_empty() {
                            self.keyboard.open(false);
                            self.place = dialog::Place::default();
                        }
                        self.questions.push(Question { asked: asked.clone(), why: Said::message(error.message), needs, shown: false });
                        Answer::Asks
                    }
                    None => Answer::Refused(error),
                },
            };
            answers.push((asked, answer));
        }
        self.sent = waiting;
        answers
    }

    /// Shows the dialog while there is something to ask: the move with all that has to come, once the user wants it.
    pub fn show(&mut self, ctx: &egui::Context) -> Option<Move> {
        let id = egui::Id::unique("ide-move");
        // One dialog at a time: it waits for the one that is open.
        let behind = ctx.memory(egui::Memory::top_modal_layer).is_some_and(|layer| layer.id != id);
        let Some(question) = self.questions.first_mut().filter(|question| question.shown || !behind) else {
            self.keyboard.give_back(ctx);
            return None;
        };
        question.shown = true;
        self.keyboard.before(ctx);
        let (mut cancel, mut all) = (false, false);
        let title = tf!("Move to {place}", place = question.asked.place().to_string());
        let modal = egui::Modal::new(id).area(self.place.area(ctx, id, &title)).frame(dialog::frame(ctx));
        let modal = dialog::show(ctx, modal, |ui| {
            let room = dialog::room(ctx, WIDTH, SHARE);
            ui.set_width(room.x);
            cancel = dialog::title(ui, &title, &mut self.place);
            dialog::gap(ui, dialog::GROUP);
            ui.label(question.why.to_string());
            dialog::gap(ui, dialog::GROUP);
            let needs = &question.needs;
            ui.label(counts!(needs.len(), "{names} has to move too.", "{n} more have to move too: {names}.", names = names(needs)).to_string());
            if is_cut(needs) {
                dialog::gap(ui, dialog::ROW);
                egui::ScrollArea::vertical().max_height(LIST.min(room.y / 2.0)).auto_shrink([false, true]).show(ui, |ui| {
                    for file in needs {
                        ui.add(egui::Label::new(file).truncate());
                    }
                });
            }
            dialog::gap(ui, dialog::FOOTER);
            let count = question.asked.files.len() + needs.len();
            dialog::end(ui, &[true, false], |ui, moves| {
                if moves {
                    let button = if count == 2 { tl!("Move both").to_owned() } else { tf!("Move all {count}", count) };
                    let button = kit_shell::theme::primary_button(ui, &button);
                    // An undo takes it back: Enter goes on.
                    self.keyboard.enter(&button);
                    dialog::ring(ui, &button);
                    all = button.clicked();
                } else {
                    let button = ui.button(tl!("Cancel"));
                    dialog::ring(ui, &button);
                    cancel |= button.clicked();
                }
            });
        });
        if !all && !cancel && !modal.should_close() {
            return None;
        }
        let question = self.questions.remove(0);
        self.keyboard.close(ctx);
        if !self.questions.is_empty() {
            self.keyboard.open(true);
            ctx.request_repaint();
        }
        all.then(|| {
            let Question { asked, needs, .. } = question;
            Move { files: asked.files.into_iter().chain(needs).collect(), ..asked }
        })
    }
}

/// A function or a type of the project, by its file.
pub fn named(file: &str) -> Said {
    let own = split_file(file).1;
    let (name, is_type) = own.strip_suffix(".lct").map_or((own.strip_suffix(".lcf").unwrap_or(own), false), |name| (name, true));
    let name = format!("`{}`", normalize(name));
    if is_type { says!("type {name}", name) } else { Said::as_it_is(name) }
}

/// Whether [`names`] leaves some of them out.
fn is_cut(files: &[String]) -> bool {
    // `and 1 other` would be longer than its name.
    files.len() > NAMED + 1
}

/// Their names, in a sentence.
pub fn names(files: &[String]) -> Said {
    let named = files.iter().map(|file| named(file));
    if !is_cut(files) {
        return kit_i18n::list(named.collect());
    }
    kit_i18n::list(named.take(NAMED).chain([says!("{count} others", count = files.len() - NAMED)]).collect())
}

/// What the status bar says of a move that is done.
fn moved(asked: &Move, result: &Value, undo: &Said) -> Answer {
    let texts = |list: Option<&Value>| -> Vec<String> {
        list.and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect()
    };
    let (what, place) = (names(&asked.files), asked.place());
    let public = texts(result.get("made_public"));
    let said = if public.is_empty() {
        says!("Moved {what} to {place}. {undo} puts it back", what, place, undo)
    } else {
        counts!(
            public.len(),
            "Moved {what} to {place}. {names} was private, and is public there. {undo} puts it back",
            "Moved {what} to {place}. {n} were private, and are public there: {names}. {undo} puts it back",
            what,
            place,
            names = names(&public),
            undo
        )
    };
    // The order of the files of the answer is not that of the question.
    let own = asked.files.first().map(|file| split_file(file).1);
    let files = texts(result.get("names").and_then(|names| names.get("files")));
    Answer::Moved { file: files.into_iter().find(|file| Some(split_file(file).1) == own), said }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sentence_names_the_first_ones_and_counts_the_others() {
        let files = |count: usize| (1..=count).map(|at| format!("meas/f{at}.lcf")).collect::<Vec<_>>();
        for (count, expected) in
            [(1, "`f1`"), (2, "`f1` and `f2`"), (4, "`f1`, `f2`, `f3` and `f4`"), (5, "`f1`, `f2`, `f3` and 2 others"), (256, "`f1`, `f2`, `f3` and 253 others")]
        {
            assert_eq!(names(&files(count)).english(), expected);
        }
        assert_eq!(named("meas/Range.lct").english(), "type `Range`");
    }
}
