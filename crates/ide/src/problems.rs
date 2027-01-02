//! `Problems` (ide.md 4): the problems of LabCraft that last, then those of the project, a line for each file and under it a line
//! for each of its problems (`kit_shell::lines`). Only the lines that show are drawn: a project can have thousands of problems.

use std::collections::{BTreeMap, BTreeSet};

use egui::{Id, Key, RichText};
use kit_i18n::{says, tf, tl};
use kit_shell::icon::Icon;
use kit_shell::lines::{self, Line, Place, Step, Tone};
use labcraft_engine::linked::is_linked_file;
use labcraft_engine::view::{ListedLibrary, Opened, Published, Shown};
use labcraft_types::printed::{diagnostic_line, printable_line};
use labcraft_types::{Diagnostic, Node, Severity};
use serde_json::json;

use crate::context::{OfLine, line_clicked, line_from, line_menu, right_clicked};
use crate::help_on::{self, On, Said, Topic};
use crate::linking;
use crate::messages::{Notice, Offer};
use crate::pane::Pane;
use crate::panels::{Asked, counted};
use crate::refused::Fault;
use crate::search::{self, Sought};

/// As wide as a code in the font of code: the messages of a file start at one place.
const NO_CODE: &str = "      ";

/// The error of a text typed in the view `Text` that does not parse, which the file does not have: its file, its message
/// and its line.
pub struct Unparsed<'a> {
    pub file: &'a str,
    pub message: &'a str,
    pub line: Option<u32>,
}

/// What a line is.
#[derive(Clone, Copy)]
enum What<'a> {
    /// A file, with so many problems.
    File(usize),
    Typed(&'a Unparsed<'a>),
    Found(&'a Diagnostic),
    /// Under an `LC2027`, what makes its name public, in a library of the project.
    Public {
        name: &'a str,
        library: &'a ListedLibrary,
    },
    /// Under an `LC0109` of the manifest of the project, what to do for the library of this name.
    Lost(&'a str, Lost),
}

/// A line under an `LC0109`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Lost {
    /// Who has it.
    Ask,
    /// The buttons: another folder, the link removed, or both where the line has the room.
    Act { choose: bool, remove: bool },
}

/// A line of the list.
#[derive(Clone, Copy)]
struct Held<'a> {
    file: &'a str,
    /// Its place under its file; none for the file itself.
    nth: Option<usize>,
    what: What<'a>,
}

/// The files that have problems to list, each with them, errors first.
type Files<'a> = BTreeMap<&'a str, Vec<What<'a>>>;

/// The list: its filters, the files folded, and the line that has the keyboard or had it last.
#[derive(Default)]
pub struct Problems {
    errors_only: bool,
    shown_only: bool,
    folded: BTreeSet<String>,
    /// By its file and its place there: once a problem is solved, the keyboard is on the one after it.
    at: Option<(String, Option<usize>)>,
    /// What the help says of that line.
    about: Option<Topic>,
    /// The node that it names: with `about`, which problem it is, wherever its line goes in the file.
    names: Option<Node>,
    /// An error gone to whose line the filter by function hides until its function shows: it is lit then.
    wanted: Option<Fault>,
    /// F8 went to that line: the panel, once it shows, scrolls to it.
    stepped: bool,
    /// The window reads folders of the disk: a library that is not found can be chosen elsewhere.
    pub reads_folders: bool,
    /// The two buttons of a library that is not found fit on one line.
    one_line: bool,
    /// The function or the type of the line whose menu is open: a report of that line offers its text.
    menu_of: Option<String>,
}

fn id_of(file: &str, nth: Option<usize>) -> Id {
    Id::unique(("problem-line", file, nth))
}

/// The function that `file` holds first.
fn function_of(published: &Published, file: &str) -> Option<String> {
    published.functions.iter().find(|listed| listed.file == file).map(|listed| listed.function.clone())
}

/// The line of `fault` in the list.
fn line_of<'a>(files: &Files<'a>, fault: &Fault) -> Option<Held<'a>> {
    let (&file, problems) = files.get_key_value(fault.file.as_str())?;
    let nth = problems.iter().position(|what| matches!(what, What::Found(diagnostic) if fault.is(diagnostic)))?;
    Some(Held { file, nth: Some(nth), what: *problems.get(nth)? })
}

/// The page of the library of this manifest, on its text.
fn text_of(published: &Published, manifest: &str) -> Option<Asked> {
    let listed = published.library_of(manifest)?;
    Some(Asked::ShowManifest { tab: Opened::Library(listed.file.clone()) })
}

/// Where an error leads by its file and its place, as a click on its line does; none when its file is that of no function, type or
/// library of the project.
fn leads_to(published: &Published, fault: &Fault) -> Option<Asked> {
    if let Some(function) = function_of(published, &fault.file) {
        return Some(match fault.place {
            Some((line, column)) => Asked::ShowAt { function, file: fault.file.clone(), line, column, node: fault.node.clone() },
            None => Asked::Show { function, preview: false },
        });
    }
    let of_a_type = published.types.iter().any(|listed| listed.file == fault.file);
    of_a_type.then(|| Asked::ShowTypeAt { file: fault.file.clone(), at: fault.place }).or_else(|| text_of(published, &fault.file))
}

/// Whether the window can go to `fault`: that of a manifest goes to the function that it names.
pub fn leads(published: &Published, fault: &Fault) -> bool {
    let listed = || published.report.iter().flat_map(|report| report.diagnostics()).find(|diagnostic| fault.is(diagnostic));
    leads_to(published, fault).is_some() || listed().is_some_and(|diagnostic| of_manifest(diagnostic, published).is_some())
}

/// Whether the function or the type of `fault` has a window of its own.
pub fn is_detached(published: &Published, fault: &Fault) -> bool {
    published.tab_of_file(&fault.file).is_some_and(|tab| published.is_tab_detached(&tab))
}

/// The function that a problem of the manifest of a library names, one of that library.
fn of_manifest(diagnostic: &Diagnostic, published: &Published) -> Option<String> {
    match search::named(diagnostic.function.as_deref()?, &diagnostic.file, published, &[])? {
        Sought::Function(function) => Some(function),
        _ => None,
    }
}

impl<'a> Held<'a> {
    fn id(&self) -> Id {
        id_of(self.file, self.nth)
    }

    /// A problem or its file: what the keyboard goes through, and not what a problem offers under it.
    fn is_line(&self) -> bool {
        !matches!(self.what, What::Public { .. } | What::Lost(..))
    }

    /// Where a click or Enter on it goes.
    fn leads(&self, published: &Published) -> Option<Asked> {
        match self.what {
            What::File(_) | What::Public { .. } | What::Lost(..) => None,
            What::Typed(text) => {
                let function = function_of(published, self.file)?;
                Some(Asked::ShowAt { function, file: self.file.to_owned(), line: text.line.unwrap_or(1), column: 1, node: None })
            }
            What::Found(diagnostic) => {
                // By its file: `Diagnostic::function` is a short name, which another function can have.
                let function = function_of(published, self.file).or_else(|| of_manifest(diagnostic, published));
                if let Some(function) = function {
                    return Some(match diagnostic.span {
                        Some(span) => Asked::ShowAt {
                            function,
                            file: self.file.to_owned(),
                            line: span.start.line,
                            column: span.start.column,
                            node: self.names().cloned(),
                        },
                        None => Asked::Show { function, preview: false },
                    });
                }
                // A problem of a type: its tab, at its place.
                let at = diagnostic.span.map(|span| (span.start.line, span.start.column));
                let of_a_type = published.types.iter().any(|listed| listed.file == self.file);
                // That of a manifest: its text, where the user reads the line that it names.
                of_a_type.then(|| Asked::ShowTypeAt { file: self.file.to_owned(), at }).or_else(|| text_of(published, self.file))
            }
        }
    }

    /// Its place in its file; for a file, how many problems it has.
    fn tail(&self) -> Option<String> {
        match self.what {
            What::File(count) => Some(count.to_string()),
            What::Typed(text) => text.line.map(|line| line.to_string()),
            What::Found(diagnostic) => diagnostic.span.map(|span| format!("{}:{}", span.start.line, span.start.column)),
            What::Public { .. } | What::Lost(..) => None,
        }
    }

    fn message(&self) -> kit_i18n::Said {
        match self.what {
            What::File(_) if self.file.is_empty() => says!("(the project)"),
            What::File(_) => kit_i18n::Said::as_it_is(self.file.rsplit_once('/').map_or(self.file, |(_, own)| own).to_owned()),
            What::Typed(text) => says!("The text typed does not read: {why}", why = text.message),
            // The message of a diagnostic stays in English.
            What::Found(diagnostic) => kit_i18n::Said::as_it_is(diagnostic.message.clone()),
            What::Public { name, library } => says!("Make {name} public in {library}", name, library = &library.name),
            What::Lost(name, Lost::Ask) => linking::ask_for(name),
            What::Lost(_, Lost::Act { .. }) => crate::table::name_kept("library.unlink"),
        }
    }

    /// The whole of it on one line, which its hover says and `Copy` takes; for a file, its path.
    fn whole(&self) -> String {
        match self.what {
            What::File(_) => self.file.to_owned(),
            What::Typed(text) => {
                let at = text.line.map(|line| format!(":{line}")).unwrap_or_default();
                printable_line(&format!("{}{at}: error: {}", self.file, self.message().english()))
            }
            What::Found(diagnostic) => diagnostic_line(diagnostic),
            What::Public { .. } | What::Lost(..) => self.message().english(),
        }
    }

    fn names(&self) -> Option<&'a Node> {
        match self.what {
            What::Found(diagnostic) => diagnostic.node.as_ref(),
            What::File(_) | What::Typed(_) | What::Public { .. } | What::Lost(..) => None,
        }
    }

    fn topic(&self) -> Topic {
        match self.what {
            What::File(_) | What::Public { .. } | What::Lost(..) => Topic::Panel(Pane::Problems),
            What::Typed(text) => Topic::said(Said::Unwritten, kit_i18n::Said::as_it_is(text.message.to_owned())),
            What::Found(diagnostic) => Topic::diagnostic(diagnostic),
        }
    }
}

impl Problems {
    /// Whether a line has the keyboard: it takes no text, and leaves the window its keys.
    pub fn has_keyboard(&self, ctx: &egui::Context) -> bool {
        self.at.as_ref().is_some_and(|(file, nth)| ctx.memory(|memory| memory.has_focus(id_of(file, *nth))))
    }

    /// What the help says of the line that has the keyboard, or had it last.
    pub fn topic(&self) -> Option<Topic> {
        self.about.clone()
    }

    /// Another project is open: its files are others.
    pub fn new_project(&mut self) {
        self.folded.clear();
        self.at = None;
        self.about = None;
        self.names = None;
        self.wanted = None;
        self.menu_of = None;
    }

    /// F8, or Shift+F8 when `back` (notation 2.6): goes to the problem of `file` after the one gone to last, or before it, around the
    /// end, as the list has them. Where it leads, as a click on it; none when the list has none of that file.
    pub fn step(&mut self, published: &Published, shown: &Shown, unparsed: &[Unparsed<'_>], file: &str, back: bool) -> Option<Asked> {
        let diagnostics: &[Diagnostic] = published.report.as_ref().map_or(&[], |report| report.diagnostics());
        let files = self.files(published, shown, diagnostics, unparsed);
        let (&file, problems) = files.get_key_value(file)?;
        let held = |nth: usize| problems.get(nth).map(|what| Held { file, nth: Some(nth), what: *what });
        let at = self.at.as_ref().filter(|(of, _)| of == file).and_then(|(_, nth)| *nth);
        let last = problems.len().saturating_sub(1);
        let to = if back {
            at.unwrap_or(0).checked_sub(1).unwrap_or(last).min(last)
        } else {
            // Solved, the problem gone to last leaves its place to the next one.
            let still = |line: &Held<'_>| self.about.as_ref() == Some(&line.topic()) && self.names.as_ref() == line.names();
            let next = at.map_or(0, |nth| nth + usize::from(held(nth).is_some_and(|line| still(&line))));
            if next > last { 0 } else { next }
        };
        let line = held(to)?;
        self.folded.remove(file);
        self.go(&line);
        self.stepped = true;
        line.leads(published)
    }

    /// Goes to `fault`, which refuses a run: its line lit, whatever hides it, and F8 goes on from it. Where it leads, as a click on
    /// it; for one that the list does not have, as an argument of the run, its function.
    pub fn go_to(&mut self, published: &Published, shown: &Shown, unparsed: &[Unparsed<'_>], fault: &Fault) -> Option<Asked> {
        let diagnostics: &[Diagnostic] = published.report.as_ref().map_or(&[], |report| report.diagnostics());
        // The filter by function hides whole files: the place of a line in its own does not change.
        let shown_only = std::mem::take(&mut self.shown_only);
        let files = self.files(published, shown, diagnostics, unparsed);
        self.shown_only = shown_only;
        // The list can be cut (`max_report`): the place of the error is known all the same.
        let Some(line) = line_of(&files, fault) else { return leads_to(published, fault) };
        self.folded.remove(line.file);
        self.go(&line);
        self.stepped = true;
        self.wanted = Some(fault.clone());
        line.leads(published).or_else(|| leads_to(published, fault))
    }

    /// The panel. `help`: the key of `Help`, which the menu of a line shows.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        published: &Published,
        shown: &Shown,
        lasting: &[Notice],
        unparsed: &[Unparsed<'_>],
        help: Option<&str>,
    ) -> Option<Asked> {
        // On two lines in a narrow window.
        ui.horizontal_wrapped(|ui| {
            let (errors, warnings) = (counted(published.errors, "error"), counted(published.warnings, "warning"));
            let count = match lasting.len() {
                0 => tf!("{errors}, {warnings}", errors, warnings),
                lasting => tf!("{errors}, {warnings}, {problems}", errors, warnings, problems = counted(lasting as u64, "LabCraft problem")),
            };
            ui.label(RichText::new(count).strong());
            ui.checkbox(&mut self.errors_only, tl!("Errors only"));
            ui.checkbox(&mut self.shown_only, tl!("Function shown only"));
        });
        if shown.kept {
            ui.label(RichText::new(tl!("This function does not draw now: its last drawing stays, with the diagnostics of its file.")).weak());
        }
        let diagnostics: &[Diagnostic] = published.report.as_ref().map_or(&[], |report| report.diagnostics());
        let files = self.files(published, shown, diagnostics, unparsed);
        if let Some(line) = self.wanted.as_ref().and_then(|fault| line_of(&files, fault)) {
            self.go(&line);
            self.stepped = true;
        }
        let mut asked = None;
        let mut clicked = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            if !lasting.is_empty() {
                asked = of_labcraft(ui, lasting, &mut clicked);
            }
            if diagnostics.is_empty() && files.is_empty() && lasting.is_empty() {
                ui.label(RichText::new(tl!("No problem")).weak());
            }
            self.one_line = both_fit(ui);
            let mut held = self.lines(&files, published);
            let mut reveal = self.follow(ui, &held);
            if std::mem::take(&mut self.stepped) {
                reveal = true;
                // A line that has the keyboard gives it to the one gone to, until the function takes it.
                let focused = ui.memory(|memory| memory.focused());
                if held.iter().any(|line| focused == Some(line.id()))
                    && let Some(line) = held.iter().find(|line| self.is_at(line))
                {
                    lines::focus(ui, line.id());
                }
            }
            reveal |= self.keys(ui, published, &files, &mut held, &mut asked);
            let (room, seen) = lines::room(ui, held.len());
            let at = held.iter().position(|line| self.is_at(line));
            if let Some(nth) = at.filter(|_| reveal) {
                ui.scroll_to_rect(lines::place(room, nth), None);
            }
            // The one that has the keyboard is drawn out of sight too, or it loses it.
            let out_of_sight = at.filter(|nth| !seen.contains(nth) && self.has_keyboard(ui.ctx()));
            for nth in seen.chain(out_of_sight) {
                let Some(line) = held.get(nth) else { continue };
                let rect = lines::place(room, nth);
                if let What::Public { name, library } = line.what {
                    if offered(&mut under(ui, rect, line, None), &line.message().to_string()) {
                        let params = json!({ "folder": library.folder, "name": name, "private": false });
                        asked = Some(Asked::Command("library.set_private".to_owned(), params));
                    }
                    continue;
                }
                if let What::Lost(name, what) = line.what {
                    asked = lost_line(ui, rect, line, name, what).or(asked.take());
                    continue;
                }
                if self.one(ui, rect, line)
                    && let Some(to) = line.leads(published)
                {
                    asked = Some(to);
                }
                if line.nth.is_some() && right_clicked(ui, rect) {
                    clicked = Some((line.whole(), Some(line.topic())));
                    let written = std::path::Path::new(line.file).extension().is_some_and(|extension| extension == "lcf" || extension == "lct");
                    self.menu_of = written.then(|| line.file.to_owned());
                }
            }
        });
        let of_line = line_menu(ui, "problems", clicked, help).map(|chosen| match chosen {
            OfLine::Help(about) => Asked::Help(Box::new(about)),
            OfLine::Report(error) => Asked::Report { error, file: self.menu_of.take() },
        });
        of_line.or(asked)
    }

    /// What the filters let through: under each file the error of the text typed, then its errors, then its warnings.
    fn files<'a>(&self, published: &'a Published, shown: &Shown, diagnostics: &'a [Diagnostic], unparsed: &'a [Unparsed<'a>]) -> Files<'a> {
        let shown_file = shown
            .function
            .as_ref()
            .and_then(|function| published.functions.iter().find(|listed| listed.function == *function))
            .map(|listed| listed.file.as_str());
        let listed = |file: &str| !self.shown_only || shown_file == Some(file);
        let mut files = Files::new();
        for text in unparsed.iter().filter(|text| listed(text.file)) {
            files.entry(text.file).or_default().push(What::Typed(text));
        }
        let (errors, warnings): (Vec<&Diagnostic>, Vec<&Diagnostic>) =
            diagnostics.iter().filter(|diagnostic| listed(&diagnostic.file)).partition(|diagnostic| diagnostic.severity() == Severity::Error);
        let warnings = warnings.into_iter().filter(|_| !self.errors_only);
        for diagnostic in errors.into_iter().chain(warnings) {
            files.entry(diagnostic.file.as_str()).or_default().push(What::Found(diagnostic));
        }
        files
    }

    /// The lines of `files`, without those of a file folded, and what a problem offers under it.
    fn lines<'a>(&self, files: &Files<'a>, published: &'a Published) -> Vec<Held<'a>> {
        let mut lines = Vec::new();
        for (&file, problems) in files {
            lines.push(Held { file, nth: None, what: What::File(problems.len()) });
            if !self.folded.contains(file) {
                for (nth, what) in problems.iter().enumerate() {
                    lines.push(Held { file, nth: Some(nth), what: *what });
                    if let What::Found(diagnostic) = *what
                        && let Some((name, manifest)) = labcraft_engine::kept_by(diagnostic)
                        && let Some(library) = published.library_of(manifest).filter(|library| !is_linked_file(&library.file))
                    {
                        lines.push(Held { file, nth: Some(nth), what: What::Public { name, library } });
                    }
                    if let What::Found(diagnostic) = *what
                        && let Some(name) = labcraft_engine::lost_by(diagnostic)
                        && published.linked.iter().any(|linked| linked.page.name == name && linked.place.is_none())
                        && file == labcraft_engine::walk::MANIFEST
                    {
                        // The page of the web reads no folder of the disk: the problem itself says what to do.
                        let (choose, remove) = (Lost::Act { choose: true, remove: false }, Lost::Act { choose: false, remove: true });
                        let under: &[Lost] = match (self.reads_folders, self.one_line) {
                            (false, _) => &[remove],
                            (true, true) => &[Lost::Ask, Lost::Act { choose: true, remove: true }],
                            (true, false) => &[Lost::Ask, choose, remove],
                        };
                        lines.extend(under.iter().copied().map(|lost| Held { file, nth: Some(nth), what: What::Lost(name, lost) }));
                    }
                }
            }
        }
        lines
    }

    fn is_at(&self, line: &Held<'_>) -> bool {
        line.is_line() && self.at.as_ref().is_some_and(|(file, nth)| file == line.file && *nth == line.nth)
    }

    /// The keyboard is on `line` from now on.
    fn go(&mut self, line: &Held<'_>) {
        self.at = Some((line.file.to_owned(), line.nth));
        self.about = Some(line.topic());
        self.names = line.names().cloned();
        self.wanted = None;
    }

    /// When the line that had the keyboard is gone: the last one of its file, else the next file, else the last line. `true`: it
    /// still had it, and the new one is scrolled to.
    fn follow(&mut self, ui: &egui::Ui, lines: &[Held<'_>]) -> bool {
        let Some((file, _)) = self.at.as_ref().filter(|_| !lines.iter().any(|line| self.is_at(line))) else { return false };
        let had = self.has_keyboard(ui.ctx());
        let of_file = lines.iter().rfind(|line| line.file == file && line.is_line());
        let next = of_file.or_else(|| lines.iter().find(|line| line.file > file.as_str())).or(lines.iter().rfind(|line| line.is_line()));
        self.at = None;
        self.about = None;
        self.names = None;
        let Some(next) = next else { return false };
        // The line wanted comes with its function.
        let wanted = self.wanted.take();
        self.go(next);
        self.wanted = wanted;
        if had {
            lines::focus(ui, next.id());
        }
        had
    }

    fn turn(&mut self, file: &str) {
        if !self.folded.remove(file) {
            self.folded.insert(file.to_owned());
        }
    }

    /// The keys, while a line has the keyboard. `true`: that line changed, and is scrolled to.
    fn keys<'a>(&mut self, ui: &egui::Ui, published: &'a Published, files: &Files<'a>, held: &mut Vec<Held<'a>>, asked: &mut Option<Asked>) -> bool {
        let Some(mut at) = held.iter().position(|line| self.is_at(line)) else { return false };
        // Nor behind a dialog.
        if !self.has_keyboard(ui.ctx()) || !ui.memory(|memory| memory.allows_interaction(ui.layer_id())) {
            return false;
        }
        let page = (ui.clip_rect().height() / lines::HEIGHT) as usize;
        let mut reveal = false;
        while let Some((key, _, _)) = lines::next_key(ui, &[Key::Enter]) {
            let Some(line) = held.get(at).copied() else { break };
            let step = match key {
                Key::Enter if line.nth.is_none() => Some(Step::Turn),
                Key::Enter => {
                    *asked = line.leads(published).or(asked.take());
                    None
                }
                _ => {
                    let places: Vec<Place> = held.iter().map(|line| self.place(line)).collect();
                    lines::step(&places, at, key, page.saturating_sub(1))
                }
            };
            match step {
                Some(Step::Go(to)) => {
                    if let Some(line) = held.get(to) {
                        lines::focus(ui, line.id());
                        self.go(line);
                        at = to;
                    }
                    reveal = true;
                }
                Some(Step::Turn) => {
                    self.turn(line.file);
                    *held = self.lines(files, published);
                }
                None => {}
            }
        }
        reveal
    }

    fn place(&self, line: &Held<'_>) -> Place {
        let holds = line.nth.is_none();
        Place { depth: usize::from(!holds), open: holds.then(|| !self.folded.contains(line.file)), stop: line.is_line() }
    }

    /// Draws a line. Whether it is a problem that was clicked: a file folds or unfolds.
    fn one(&mut self, ui: &mut egui::Ui, rect: egui::Rect, held: &Held<'_>) -> bool {
        let (message, tail) = (held.message().to_string(), held.tail());
        let place = self.place(held);
        let at = tail.as_ref().map(|at| format!(":{at}")).unwrap_or_default();
        // The problem gone to last, whether the keyboard stayed on it or went to its node.
        let shown = held.nth.is_some() && self.is_at(held);
        let line = Line { depth: place.depth, open: place.open, tail: tail.as_deref(), shown, ..Line::new(Icon::Problems, &message) };
        let says;
        let line = match held.what {
            What::File(count) => {
                let folder = held.file.rsplit_once('/').map(|(folder, _)| folder);
                let of = folder.map(|folder| format!("  {folder}")).unwrap_or_default();
                says = format!("{message}{of}  ({})", counted(count as u64, "problem"));
                Line { icon: Icon::File, aside: folder, tone: Tone::Holder, says: Some(&says), ..line }
            }
            What::Typed(_) => {
                says = tf!("error, not written{at}  {message}", at, message);
                Line { code: Some(NO_CODE), tone: Tone::ErrorIcon, says: Some(&says), ..line }
            }
            What::Found(diagnostic) => {
                let (severity, code) = (diagnostic.severity(), diagnostic.code().as_str());
                says = format!("{} {code}{at}  {message}", severity.as_str());
                let (icon, tone) = if severity == Severity::Error { (Icon::Problems, Tone::ErrorIcon) } else { (Icon::Warning, Tone::WarningIcon) };
                Line { icon, code: Some(code), tone, says: Some(&says), ..line }
            }
            What::Public { .. } | What::Lost(..) => line,
        };
        let id = held.id();
        let mut response = lines::show(ui, id, rect, &line);
        if held.nth.is_some() {
            help_on::note(ui, rect, || On::Topic(held.topic()));
        }
        if response.hovered() {
            response = response.on_hover_text(held.whole());
        }
        // The keyboard stays on the line, for the arrows to go on from it.
        if response.clicked() {
            lines::focus(ui, id);
        }
        if response.has_focus() {
            self.go(held);
        }
        if response.clicked() && held.nth.is_none() {
            self.turn(held.file);
            ui.ctx().request_repaint();
            return false;
        }
        response.clicked()
    }
}

/// The room of a line under a problem, where its message starts. `of`: which of them it is.
fn under(ui: &mut egui::Ui, rect: egui::Rect, held: &Held<'_>, of: Option<Lost>) -> egui::Ui {
    // A button alone on its line, in a narrow panel, has all the room that there is.
    let alone = matches!(of, Some(Lost::Act { choose, remove }) if choose != remove);
    let from = egui::pos2(rect.left() + lines::indent(if alone { 1 } else { 2 }), rect.top());
    let builder = egui::UiBuilder::new().id_salt(("problem-offer", held.file, held.nth, of)).max_rect(egui::Rect::from_min_max(from, rect.max));
    ui.new_child(builder.layout(egui::Layout::left_to_right(egui::Align::Center)))
}

/// What a problem offers, as a button under it; whether it is pressed.
fn offered(ui: &mut egui::Ui, text: &str) -> bool {
    ui.add(egui::Button::new(text).small().truncate()).clicked()
}

/// Whether the two buttons of [`lost_line`] fit on one line.
fn both_fit(ui: &egui::Ui) -> bool {
    let button = |text: &str| {
        let text = egui::WidgetText::from(text).into_galley(ui, None, f32::INFINITY, egui::TextStyle::Button);
        text.size().x + 2.0 * ui.spacing().button_padding.x
    };
    let both = button(kit_i18n::text(linking::CHOOSE_ITS_FOLDER)) + ui.spacing().item_spacing.x + button(crate::table::name("library.unlink"));
    lines::indent(2) + both + 2.0 <= ui.available_width()
}

/// A line under a library that is not found: what to do, or the buttons that do it.
fn lost_line(ui: &mut egui::Ui, rect: egui::Rect, held: &Held<'_>, name: &str, what: Lost) -> Option<Asked> {
    let mut ui = under(ui, rect, held, Some(what));
    match what {
        Lost::Ask => {
            ui.add(egui::Label::new(RichText::new(held.message().to_string()).weak()).truncate());
            None
        }
        Lost::Act { choose, remove } => {
            let chosen = choose && offered(&mut ui, kit_i18n::text(linking::CHOOSE_ITS_FOLDER));
            let removed = remove && offered(&mut ui, &held.message().to_string());
            chosen.then(|| Asked::Linked(linking::Asked::Choose(name.to_owned()))).or_else(|| removed.then(|| linking::remove(name)))
        }
    }
}

/// The problems of LabCraft itself, at the top of `Problems` whatever its filters (ide.md 4): each with what it offers.
fn of_labcraft(ui: &mut egui::Ui, lasting: &[Notice], clicked: &mut Option<(String, Option<Topic>)>) -> Option<Asked> {
    let mut asked = None;
    ui.label(RichText::new("LabCraft").strong().small());
    for notice in lasting {
        let top = ui.cursor().top();
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(notice.text.to_string()).color(ui.visuals().warn_fg_color));
            match &notice.offer {
                Some(Offer::OpenFile(path)) if ui.button(tl!("Open the file")).on_hover_text(path.display().to_string()).clicked() => {
                    asked = Some(Asked::OpenFile(path.clone()));
                }
                Some(Offer::ShowText(file)) if ui.button(tl!("Show the text")).clicked() => asked = Some(Asked::ShowText { file: file.clone() }),
                _ => {}
            }
        });
        let about = || Topic::said(Said::LabCraft, notice.text.clone());
        help_on::note(ui, line_from(ui, top), || On::Topic(about()));
        if line_clicked(ui, top) {
            *clicked = Some((notice.to_copy(), Some(about())));
        }
    }
    asked
}
