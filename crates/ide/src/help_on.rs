//! What F1 is on (ide.md 4, "The help"): what the user touched last. The pointer, once it moved since the last key and the last
//! click, says what is under it in a panel; else the line clicked last, or the one that has the keyboard; else the selection, which
//! the help follows by itself. What F1 made the help speak of stays until the selection changes.
//!
//! Each panel notes what the pointer is on as it is drawn ([`note`]): F1 reads it at the next frame, as the window reads its keys.

use std::sync::Arc;

use egui::{Context, Event, Id, Key, Pos2, Rect, Ui};
use labcraft_diagram::StructureKind;
use labcraft_editor::OfNode;
use labcraft_engine::view::{Selection, Shown, ViewKind};
use labcraft_types::{Code, Diagnostic};

use crate::help::panel_id;
use crate::pane::Pane;
use crate::panels::Callable;

/// What the help can speak of besides the selection of its window.
#[derive(Clone, Debug, PartialEq)]
pub enum Topic {
    Panel(Pane),
    View(ViewKind),
    /// A folder of the project.
    Folder(String),
    /// A shipped library, or the group of them all.
    Library(String),
    /// A function or a type, as `functions.list` names it; `file`: none for a primitive.
    Callable {
        name: String,
        file: Option<String>,
    },
    Structure(StructureKind),
    Problem(Problem),
    /// What a menu of the canvas was opened on, when it is not what is selected.
    Selected(Selection),
    /// A terminal of a node: the help is that of the node, the terminal marked. It is an input or an output of its name. On the edge of a
    /// loop, the help is that of the `part` that crosses there (`carry x`).
    Terminal {
        node: Selection,
        terminal: String,
        input: bool,
        part: Option<String>,
    },
    /// A wire that goes nowhere yet.
    OpenWire,
}

/// A line of `Problems`.
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub of: Said,
    pub message: kit_i18n::Said,
    /// The titles of its fixes.
    pub fixes: Vec<String>,
}

/// What says a problem.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Said {
    Check(Code),
    /// A text typed that does not read, which the file does not have.
    Unwritten,
    LabCraft,
}

impl Topic {
    /// The terminal `of` a node of `function`.
    pub fn terminal(function: &str, of: OfNode) -> Topic {
        let node = Selection { function: function.to_owned(), nodes: of.node.nodes, ..Selection::default() };
        Topic::Terminal { node, terminal: of.terminal, input: of.input, part: of.part }
    }

    pub fn callable(callable: &Callable) -> Topic {
        Topic::Callable { name: callable.name.clone(), file: callable.file.clone() }
    }

    pub fn diagnostic(diagnostic: &Diagnostic) -> Topic {
        let fixes = diagnostic.fixes.iter().map(|fix| fix.title.clone()).collect();
        Topic::Problem(Problem { of: Said::Check(diagnostic.code()), message: kit_i18n::Said::as_it_is(diagnostic.message.clone()), fixes })
    }

    /// What tells it from another topic of its name: two problems can have one code.
    pub fn apart(&self) -> String {
        match self {
            Topic::Problem(problem) => problem.message.english(),
            _ => String::new(),
        }
    }

    /// A line of `Problems` that has no code.
    pub fn said(of: Said, message: kit_i18n::Said) -> Topic {
        Topic::Problem(Problem { of, message, fixes: Vec::new() })
    }
}

/// What the pointer can be on.
#[derive(Clone, Debug)]
pub enum On {
    Topic(Topic),
    /// A canvas, or another view of a tab: what is selected there.
    Selection,
    /// The help itself: what it says already.
    Help,
}

/// What the pointer was on at a frame of its window.
#[derive(Clone, Debug)]
struct Note {
    frame: u64,
    on: On,
    pressed: bool,
}

fn note_id(ctx: &Context) -> Id {
    Id::unique(("labcraft-help-on", ctx.viewport_id()))
}

/// Notes that `area`, drawn in `ui`, is `on`, when the pointer is on it. What is drawn after, inside it, says more and is noted in its
/// place.
pub fn note(ui: &Ui, area: Rect, on: impl FnOnce() -> On) {
    if !ui.rect_contains_pointer(area) {
        return;
    }
    let note = Note { frame: ui.ctx().cumulative_frame_nr(), on: on(), pressed: ui.input(|input| input.pointer.any_pressed()) };
    // Its name asks the context, which is locked inside `data_mut`.
    let id = note_id(ui.ctx());
    ui.data_mut(|data| data.insert_temp(id, Arc::new(note)));
}

/// What a key asks of the help, read with the key.
#[derive(Clone, Debug)]
pub struct Wanted {
    pub topic: Option<Topic>,
    /// The help has the keyboard already.
    pub has_it: bool,
    /// Asked by a menu or the command palette, which take the keyboard first: with no topic, the help keeps what it speaks of.
    pub by_menu: bool,
}

/// What F1 made the help of a window speak of, and what that window showed then.
#[derive(Debug)]
struct Pin {
    /// The window, as [`panel_id`] takes it.
    window: Option<String>,
    topic: Arc<Topic>,
    function: Option<String>,
    type_file: Option<String>,
    selection: Selection,
    /// The terminal of a node that had the focus, which no selection names.
    terminal: Option<Topic>,
}

/// What the user touched last, and what the help speaks of since F1.
#[derive(Debug, Default)]
pub struct Follow {
    /// The pointer moved since the last key and the last click.
    moved: bool,
    at: Option<Pos2>,
    /// What the last click was on.
    clicked: Option<Topic>,
    /// What the keys of this frame made it forget.
    forgot: Option<Topic>,
    /// The list, `Project` or `Problems`, of which a line has the keyboard.
    pub on_line: Option<Pane>,
    wanted: Option<Wanted>,
    pin: Option<Pin>,
}

impl Follow {
    /// Reads what the user did in the viewport of `ctx`, before its keys run. `on_line`: the list of which a line has the keyboard there;
    /// `palette`: the command palette takes the keys.
    pub fn follow(&mut self, ctx: &Context, on_line: Option<Pane>, palette: bool) {
        // The press of the last frame, whose panels said what it was on.
        if let Some(note) = last_note(ctx).filter(|note| note.pressed) {
            self.clicked = match &note.on {
                On::Topic(topic) => Some(topic.clone()),
                On::Selection => {
                    self.pin = None;
                    None
                }
                On::Help => self.said(),
            };
        }
        self.on_line = on_line;
        self.forgot = None;
        for event in ctx.input(|input| input.events.clone()) {
            match event {
                Event::PointerMoved(at) => {
                    self.moved |= self.at != Some(at);
                    self.at = Some(at);
                }
                // What it is on is noted at the next frame; on a bar or in a menu, nothing is, and the click before stands.
                Event::PointerButton { pressed: true, .. } => self.moved = false,
                Event::Key { key, pressed: true, .. } if key != Key::F1 && !palette => {
                    self.moved = false;
                    self.forgot = self.clicked.take().or(self.forgot.take());
                }
                _ => {}
            }
        }
    }

    /// The keys of this frame opened the command palette, which can ask for the help: what was touched before them stands. `line`: the line
    /// that had the keyboard.
    pub fn palette_opened(&mut self, line: Option<Topic>) {
        self.clicked = self.forgot.take().or(line);
    }

    /// What the help says since F1, in whichever window.
    fn said(&self) -> Option<Topic> {
        self.pin.as_ref().map(|pin| Topic::clone(&pin.topic))
    }

    /// F1 was pressed in the viewport of `ctx`, whose help is that of `window`. `line`: the line that has the keyboard.
    pub fn ask(&mut self, ctx: &Context, window: Option<&str>, line: Option<Topic>) {
        let under = last_note(ctx).filter(|_| self.moved).and_then(|note| match &note.on {
            On::Topic(topic) => Some(topic.clone()),
            On::Selection => None,
            On::Help => self.said(),
        });
        let focused = ctx.memory(|memory| memory.focused());
        let has_it = focused.is_some_and(|focused| focused == panel_id(window) || focused == panel_id(None));
        self.wanted = Some(Wanted { topic: under.or_else(|| self.clicked.clone()).or(line), has_it, by_menu: false });
    }

    /// The window where F1 was pressed has no help: nothing runs its command.
    pub fn forget_wanted(&mut self) {
        self.wanted = None;
    }

    /// What the command is on: what its key read, or, from a menu or the command palette, what was touched last before it.
    pub fn take_wanted(&mut self, line: Option<Topic>) -> Wanted {
        self.wanted.take().unwrap_or_else(|| Wanted { topic: self.clicked.clone().or(line), has_it: false, by_menu: true })
    }

    /// The help of `window`, which shows `shown`, speaks of `topic` until the selection changes; of the selection for none.
    /// `terminal`: the terminal of a node in focus on its canvas.
    pub fn pin(&mut self, window: Option<&str>, topic: Option<Topic>, shown: &Shown, terminal: Option<Topic>) {
        self.pin = topic.map(|topic| Pin {
            window: window.map(str::to_owned),
            topic: Arc::new(topic),
            function: shown.function.clone(),
            type_file: shown.type_file.clone(),
            selection: shown.selection.clone(),
            terminal,
        });
    }

    /// What the help of `window` speaks of besides the selection of `shown`, which ends it when it changed, or the `terminal`
    /// in focus did.
    pub fn pinned(&mut self, window: Option<&str>, shown: &Shown, terminal: Option<&Topic>) -> Option<Arc<Topic>> {
        let of_window = |pin: &Pin| pin.window.as_deref() == window;
        if self.pin.as_ref().is_some_and(|pin| {
            let same = pin.function == shown.function && pin.type_file == shown.type_file && pin.selection == shown.selection;
            of_window(pin) && !(same && pin.terminal.as_ref() == terminal)
        }) {
            self.pin = None;
        }
        self.pin.as_ref().filter(|pin| of_window(pin)).map(|pin| pin.topic.clone())
    }
}

/// What the pointer was on at the last frame of the viewport of `ctx`.
fn last_note(ctx: &Context) -> Option<Arc<Note>> {
    let id = note_id(ctx);
    let note: Arc<Note> = ctx.data(|data| data.get_temp(id))?;
    (note.frame + 1 >= ctx.cumulative_frame_nr()).then_some(note)
}
