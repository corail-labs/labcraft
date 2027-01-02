//! `Project` (ide.md 4): the tree of the folder under its root line, then the libraries of other folders and the shipped ones, a line each
//! (`kit_shell::lines`). The lines are made again when what they show changes, and only those that show are drawn: a
//! project can have thousands of functions.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use craft_keymap::{CommandRef, Keymap};
use egui::{Id, Key, Modifiers, RichText};
use kit_i18n::{Said, counts, en, says, tf, tl};
use kit_shell::icon::Icon;
use kit_shell::lines::{self, Line, Place, Step, Tone};
use labcraft_editor::insertion::Catalog;
use labcraft_editor::own_name;
use labcraft_engine::linked::is_linked_file;
use labcraft_engine::view::{LinkedLibrary, Listed, ListedType, Opened, Published};

use crate::context::{DELETE_KEY, RENAME_KEY, entry, leading, named};
use crate::help_on::{self, On, Topic};
use crate::linking;
use crate::moving::Move;
use crate::pane::Pane;
use crate::panels::{self, Asked, Callable, Callables, Makes, NewFunction, Renaming};
use crate::refused::NoRun;
use crate::search::{self, Sought};
use crate::{keys, table};

/// What the mark at the end of a line means.
const IN_ITS_WINDOW: &str = en!("Open in a window of its own");

/// What the padlock of a line means (spec 4.4).
const PRIVATE: &str = en!("Private: only its library can use it");
/// The entry that opens the page of a library, and its key, which its line reads.
const OPEN_PAGE: &str = en!("Open");
const PAGE_KEY: &str = "Enter";
/// The width of `Move to ▸`, at most: a longer folder is cut, and whole on hover.
const MOVE_TO: f32 = 320.0;

/// The key of the line **Added libraries**, which starts those of the lines that it holds.
const ADDED: &str = "<added>";
/// The name of that group.
pub(crate) const ADDED_LIBRARIES: &str = en!("Added libraries");

/// The key of the line **Shipped libraries**, which starts those of the lines that it holds.
const SHIPPED: &str = "<shipped>";
/// The name of that group.
pub(crate) const SHIPPED_LIBRARIES: &str = en!("Shipped libraries");

/// What a line is.
#[derive(Clone, Debug, PartialEq, Eq)]
enum What {
    /// The folder of the project.
    Root,
    /// This folder of the project, from its root.
    Folder(String),
    /// A function of the project, by its place in `Published::functions`.
    Function(usize),
    /// A type of the project, by its place in `Published::types`.
    Type(usize),
    /// A function or a type of a library that the project only reads, by its place in `Callables::list`.
    Callable(usize),
    /// A library of another folder, by its place in `Published::linked`.
    Linked(usize),
    /// The group of these libraries, or a sub-library of one: its name.
    Added(String),
    /// A title, the group of the shipped libraries, one of them: it opens nothing and has no menu.
    Other,
}

/// A line of the tree.
#[derive(Clone, Debug)]
struct Held {
    what: What,
    /// The same from one making of the lines to the next: whether it is open and has the keyboard follow it.
    key: String,
    place: Place,
    icon: Icon,
    name: Said,
    note: Option<Said>,
    tone: Tone,
    strong: bool,
}

/// What the lines were made from, held so that its address is never that of another.
struct Made {
    view: Arc<Published>,
    catalog: Arc<Catalog>,
    project: Option<String>,
}

/// What a command asks of the lines, done when they are drawn next.
enum Wanted {
    /// Every folder of the project folded.
    Folded,
    /// The line of what this tab shows, with the keyboard.
    Line(Opened),
}

/// The lines of `Project`, which are open, and the one that has the keyboard or had it last.
#[derive(Default)]
pub struct Tree {
    made: Option<Made>,
    held: Vec<Held>,
    /// The lines turned from what they are by default: a folder of the project is open, a shipped library is not.
    turned: BTreeSet<String>,
    at: Option<usize>,
    /// The keyboard went to another line.
    pub moved: bool,
    /// The folder and the name of the line that the field of "Rename" is on: it takes the keyboard back after the field.
    renamed: Option<(String, String)>,
    /// The line whose file was asked to be deleted: once it is gone, the keyboard goes to the one after it.
    deleted: Option<String>,
    /// The file of what moved to another library, where it is now, and the check that the view held then: the keyboard goes along.
    arrived: Option<(String, u64)>,
    wanted: Option<Wanted>,
}

/// Whether something can be done now to a function or a file, or why not.
pub type Can<'a> = &'a dyn Fn(&str) -> Result<(), String>;

/// What the panel is given besides its lines.
pub struct Given<'a> {
    pub view: &'a Arc<Published>,
    /// The folder of the project, as the app shows it.
    pub project: Option<&'a str>,
    /// The function of the window that has focus, marked in the tree.
    pub focused: Option<&'a str>,
    pub preview_tabs: bool,
    /// The setting `view.click_raises_window`.
    pub click_raises_window: bool,
    /// What `functions.list` gives, for the libraries that the project only reads.
    pub callables: &'a Callables,
    /// The field of "New function", "New type" or "New library".
    pub new: &'a mut NewFunction,
    /// The field of "Rename".
    pub renaming: &'a mut Renaming,
    pub keymap: &'a Keymap,
    /// A line of the form of a type has the keyboard: F2 is its own, wherever the pointer rests.
    pub form_has_keys: bool,
    /// Of a function, as `Run` of its tab.
    pub can_run: &'a dyn Fn(&str) -> Result<(), NoRun>,
    /// Of a file.
    pub can_delete: Can<'a>,
    /// Whether the window reads folders of the disk, outside the project, or why not.
    pub reads_folders: Result<(), &'static str>,
}

/// A field in place among the lines.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    New,
    Rename,
}

/// Whether `file` holds one function only, named like it (its last name): it is shown as that function, on one line.
fn alone(file: &str, functions: &[(usize, &Listed)]) -> bool {
    let stem = file.strip_suffix(".lcf").unwrap_or(file);
    matches!(functions, [(_, only)] if own_name(&only.function) == stem)
}

/// The name of the root line of `Project` and its tooltip (#362): the last name of the folder shown, and its whole path.
/// `project`: the folder of the project, as the app shows it (`Snapshot::project`); `folder`: the folder open in it, as
/// the paths of the session show it (`.` for the root).
pub(crate) fn root_of(project: Option<&str>, folder: &str) -> (String, String) {
    let project = project.unwrap_or_default().trim_end_matches(['/', '\\']);
    let path = match (project.is_empty(), folder) {
        (true, folder) => folder.to_owned(),
        (false, ".") => project.to_owned(),
        (false, folder) => format!("{project}/{folder}"),
    };
    let name = path.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).find(|part| !part.is_empty() && *part != ".").unwrap_or(&path);
    (name.to_owned(), path)
}

/// The folder of a file of the project, from its root, and its own name.
pub(crate) fn split_file(file: &str) -> (&str, &str) {
    file.rsplit_once('/').unwrap_or(("", file))
}

/// The names of a folder, one for each level.
fn parts(folder: &str) -> Vec<&str> {
    folder.split('/').filter(|part| !part.is_empty()).collect()
}

/// The key of the line of a folder, in the project whose root line has the key `root`.
fn key_of_folder(root: &str, folder: &str) -> String {
    format!("{root}/{folder}/")
}

fn id_of(key: &str) -> Id {
    Id::unique(("project-line", key))
}

impl Held {
    fn new(what: What, key: String, depth: usize, icon: Icon, name: Said) -> Held {
        let place = Place { depth, open: None, stop: true };
        Held { what, key, place, icon, name, note: None, tone: Tone::Plain, strong: false }
    }

    /// The function of the project that this line is, by the key that [`Tree::function`] gives it.
    fn function(&self) -> Option<&str> {
        matches!(self.what, What::Function(_)).then(|| self.key.rsplit_once('#')).flatten().map(|(_, function)| function)
    }

    /// The file of the project that this line is, the same way.
    fn file(&self) -> Option<&str> {
        match self.what {
            What::Function(_) => self.key.rsplit_once('#').map(|(file, _)| file),
            What::Type(_) => Some(&self.key),
            _ => None,
        }
    }

    /// A line that only says something: the name of a file over its functions, or that there is none.
    fn title(depth: usize, icon: Icon, name: Said) -> Held {
        let mut held = Held::new(What::Other, String::new(), depth, icon, name);
        held.place.stop = false;
        held.tone = Tone::Weak;
        held
    }
}

impl Tree {
    /// Makes the lines again when what they show is no longer what they were made from. Whether the line deleted is gone, and the
    /// one beside it chosen.
    fn follow(&mut self, given: &Given<'_>, folder: &str) -> bool {
        let same = self.made.as_mut().is_some_and(|made| {
            // The session publishes at each selection and each tab too, which change no line.
            if !Arc::ptr_eq(&made.view, given.view)
                && made.view.folder == given.view.folder
                && made.view.functions == given.view.functions
                && made.view.types == given.view.types
                && made.view.libraries == given.view.libraries
                && made.view.linked == given.view.linked
            {
                made.view = given.view.clone();
            }
            Arc::ptr_eq(&made.view, given.view) && Arc::ptr_eq(&made.catalog, &given.callables.catalog) && made.project.as_deref() == given.project
        });
        if same {
            return false;
        }
        let old = std::mem::take(&mut self.held);
        self.of_project(given.view, given.project, folder);
        self.of_added(&given.view.linked, &given.callables.list);
        self.of_shipped(&given.callables.list);
        let before = self.at.and_then(|at| Some((at, old.get(at)?)));
        let place = |held: &Held| self.held.iter().position(|now| now.key == held.key);
        let kept = before.and_then(|(_, held)| place(held));
        let gone = before.filter(|(_, held)| kept.is_none() && self.deleted.as_ref() == Some(&held.key));
        let next = gone.and_then(|(at, _)| beside(&old, at).find_map(place));
        if next.is_some() {
            self.deleted = None;
        }
        self.at = kept.or(next);
        self.made = Some(Made { view: given.view.clone(), catalog: given.callables.catalog.clone(), project: given.project.map(str::to_owned) });
        next.is_some()
    }

    /// The line chosen: the one that has the keyboard, or had it last.
    fn chosen(&self) -> Option<&Held> {
        self.at.and_then(|at| self.held.get(at))
    }

    /// Adds a line that holds others, and says whether it is open.
    fn hold(&mut self, mut held: Held, by_default: bool) -> bool {
        let open = by_default != self.turned.contains(&held.key);
        held.place.open = Some(open);
        self.held.push(held);
        open
    }

    fn of_project(&mut self, view: &Published, project: Option<&str>, folder: &str) {
        // By folder: its files, each with its functions, then its types.
        type Files<'a> = (BTreeMap<&'a str, Vec<(usize, &'a Listed)>>, Vec<(usize, &'a ListedType)>);
        let mut tree: BTreeMap<Vec<&str>, Files<'_>> = BTreeMap::new();
        for (at, listed) in view.functions.iter().enumerate() {
            let (folder, file) = split_file(&listed.file);
            tree.entry(parts(folder)).or_default().0.entry(file).or_default().push((at, listed));
        }
        for (at, listed) in view.types.iter().enumerate() {
            tree.entry(parts(split_file(&listed.file).0)).or_default().1.push((at, listed));
        }
        // A library with no file yet has its line too; the folder open is the root line.
        for listed in view.libraries.iter().filter(|listed| listed.folder != folder) {
            tree.entry(parts(&listed.folder)).or_default();
        }
        let (name, path) = root_of(project, folder);
        // Its own state for each project.
        let root = Held { strong: true, ..Held::new(What::Root, path.clone(), 0, Icon::Folder, Said::as_it_is(name)) };
        if !self.hold(root, true) {
            return;
        }
        for (folders, (files, types)) in tree {
            let depth = if folders.is_empty() {
                1
            } else {
                let joined = folders.join("/");
                let (what, key) = (What::Folder(joined.clone()), key_of_folder(&path, &joined));
                let held = Held { tone: Tone::Holder, ..Held::new(what, key, 1, Icon::Folder, Said::as_it_is(joined)) };
                if !self.hold(held, true) {
                    continue;
                }
                2
            };
            for (file, functions) in files {
                // A file of one function of its name is that function: one line, its file on hover. Else the file, then its
                // functions under it.
                let alone = alone(file, &functions);
                if !alone {
                    self.held.push(Held::title(depth, Icon::File, Said::as_it_is(file.to_owned())));
                }
                for (at, listed) in functions {
                    self.held.push(Self::function(listed, at, if alone { depth } else { depth + 1 }));
                }
            }
            for (at, listed) in types {
                let name = says!("type {name}", name = &listed.name);
                self.held.push(Held::new(What::Type(at), listed.file.clone(), depth, Icon::File, name));
            }
        }
        if view.functions.is_empty() {
            self.held.push(Held::title(1, Icon::Diagram, says!("No function in this folder")));
        }
    }

    /// A function opens on its diagram: the icon of the view `Diagram`. One that does not draw says how many errors it has.
    fn function(listed: &Listed, at: usize, depth: usize) -> Held {
        let name = Said::as_it_is(own_name(&listed.function).to_owned());
        let mut held = Held::new(What::Function(at), format!("{}#{}", listed.file, listed.function), depth, Icon::Diagram, name);
        if !listed.drawable && listed.errors > 0 {
            held.note = Some(counts!(listed.errors, "({n} error)", "({n} errors)"));
            held.tone = Tone::Warn;
        }
        held
    }

    /// The group line **Added libraries** and its lines, when the project has some: open, a line for each library of `dependencies`, open
    /// too, and in each its functions then its types, the private ones included, and its sub-libraries.
    fn of_added(&mut self, linked: &[LinkedLibrary], list: &[Callable]) {
        if linked.is_empty() {
            return;
        }
        let mut libraries: BTreeMap<&str, Vec<(usize, &Callable)>> = BTreeMap::new();
        for (at, callable) in list.iter().enumerate().filter(|(_, callable)| callable.file.as_deref().is_some_and(is_linked_file)) {
            libraries.entry(callable.library.as_str()).or_default().push((at, callable));
        }
        let what = What::Added(ADDED_LIBRARIES.to_owned());
        let name = Said::kept_english(ADDED_LIBRARIES);
        let group = Held { tone: Tone::Holder, strong: true, ..Held::new(what, ADDED.to_owned(), 0, Icon::Folder, name) };
        if !self.hold(group, true) {
            return;
        }
        for (at, library) in linked.iter().enumerate() {
            let name = &library.page.name;
            let held = Held::new(What::Linked(at), key_of_added(name), 1, Icon::Folder, Said::as_it_is(name.clone()));
            if library.place.is_none() {
                let note = if library.refused.is_some() { says!("not linked") } else { says!("not found") };
                self.held.push(Held { tone: Tone::Error, icon: Icon::Warning, note: Some(note), ..held });
                continue;
            }
            let note = library.version.as_ref().map_or_else(|| says!("linked"), |version| says!("{version} · linked", version));
            if !self.hold(Held { tone: Tone::Holder, note: Some(note), ..held }, true) {
                continue;
            }
            self.callables(ADDED, 2, libraries.remove(name.as_str()).unwrap_or_default());
            let below = format!("{name}.");
            let inside: Vec<&str> = libraries.keys().filter(|library| library.starts_with(&below)).copied().collect();
            for library in inside {
                let (what, name) = (What::Added(library.to_owned()), Said::as_it_is(library.to_owned()));
                let held = Held { tone: Tone::Holder, ..Held::new(what, key_of_added(library), 2, Icon::Folder, name) };
                if self.hold(held, true) {
                    self.callables(ADDED, 3, libraries.remove(library).unwrap_or_default());
                }
            }
        }
    }

    /// The functions of a library, then its types, each by name. `group`: the key of the group that holds them.
    fn callables(&mut self, group: &str, depth: usize, mut callables: Vec<(usize, &Callable)>) {
        callables.sort_by_key(|(_, callable)| (callable.kind == "type", callable.name.as_str()));
        for (at, callable) in callables {
            let name = own_name(&callable.name);
            let (icon, name) =
                if callable.kind == "type" { (Icon::File, says!("type {name}", name)) } else { (Icon::Diagram, Said::as_it_is(name.to_owned())) };
            let mut held = Held::new(What::Callable(at), format!("{group}/{}", callable.name), depth, icon, name);
            // A primitive has nothing to open.
            if callable.file.is_none() {
                held.tone = Tone::Holder;
            }
            self.held.push(held);
        }
    }

    /// The group line **Shipped libraries** and its lines (#697): closed by default, a line per library inside, closed by default
    /// too, and in each its functions then its types. Every shipped library is there, whatever the project uses.
    fn of_shipped(&mut self, list: &[Callable]) {
        let mut libraries: BTreeMap<&str, Vec<(usize, &Callable)>> = BTreeMap::new();
        for (at, callable) in list.iter().enumerate().filter(|(_, callable)| callable.shipped()) {
            libraries.entry(callable.library.as_str()).or_default().push((at, callable));
        }
        // A library of the project of the name of a shipped one replaces it (cli.md 3): the tree of the project holds it.
        for callable in list.iter().filter(|callable| !callable.shipped()) {
            libraries.remove(callable.library.as_str());
        }
        if libraries.is_empty() {
            return;
        }
        let name = Said::kept_english(SHIPPED_LIBRARIES);
        let group = Held { tone: Tone::Holder, strong: true, ..Held::new(What::Other, SHIPPED.to_owned(), 0, Icon::Folder, name) };
        if !self.hold(group, false) {
            return;
        }
        for (library, callables) in libraries {
            let (key, name) = (format!("{SHIPPED}/{library}"), Said::as_it_is(library.to_owned()));
            let held = Held { tone: Tone::Holder, ..Held::new(What::Other, key, 1, Icon::Folder, name) };
            if self.hold(held, false) {
                self.callables(SHIPPED, 2, callables);
            }
        }
    }

    /// Opens or closes the line `at`; the lines are made again before they are drawn next.
    fn turn(&mut self, at: usize) {
        let Some(held) = self.held.get(at).filter(|held| held.place.open.is_some()) else { return };
        if !self.turned.remove(&held.key) {
            self.turned.insert(held.key.clone());
        }
        self.made = None;
    }

    /// `view.collapse_project`: folds every folder under the root line.
    pub fn collapse(&mut self) {
        self.wanted = Some(Wanted::Folded);
    }

    /// `view.show_in_project`: opens the folders above the line of `tab`, and gives it the keyboard.
    pub fn find(&mut self, tab: Opened) {
        self.wanted = Some(Wanted::Line(tab));
    }

    /// Does what a command asked. `had`: a line had the keyboard. `true`: the line chosen has it now, and is scrolled to.
    fn answer(&mut self, ui: &egui::Ui, given: &Given<'_>, folder: &str, had: bool) -> bool {
        // In the frame after the palette, which is still in front, no line can take the keyboard.
        if matches!(self.wanted, Some(Wanted::Line(_))) && !ui.memory(|memory| memory.allows_interaction(ui.layer_id())) {
            ui.ctx().request_repaint();
            return false;
        }
        let Some(wanted) = self.wanted.take() else { return false };
        let view = given.view;
        let root = root_of(given.project, folder).1;
        let to = match wanted {
            Wanted::Folded => {
                let files = view.functions.iter().map(|listed| &listed.file).chain(view.types.iter().map(|listed| &listed.file));
                let libraries = view.libraries.iter().filter(|listed| listed.folder != *folder).map(|listed| listed.folder.as_str());
                let folders = files.map(|file| split_file(file).0).chain(libraries).filter(|folder| !folder.is_empty());
                self.turned.extend(folders.map(|folder| key_of_folder(&root, folder)));
                // A line that goes gives way to its folder.
                let above = self.chosen().and_then(Held::file).map(|file| split_file(file).0).filter(|folder| !folder.is_empty());
                let above = above.map(|folder| key_of_folder(&root, folder));
                self.made = None;
                self.follow(given, folder);
                let Some(at) = above.and_then(|key| self.held.iter().position(|held| held.key == key)) else { return false };
                self.at = Some(at);
                if !had {
                    return false;
                }
                at
            }
            Wanted::Line(tab) => {
                let file = match &tab {
                    Opened::Function(function) => view.functions.iter().find(|listed| listed.function == *function).map(|listed| &listed.file),
                    Opened::Type(file) => view.types.iter().find(|listed| listed.file == *file).map(|listed| &listed.file),
                    Opened::Library(_) => None,
                };
                if matches!(&tab, Opened::Library(file) if is_linked_file(file)) {
                    self.turned.remove(ADDED);
                } else if matches!(tab, Opened::Library(_)) {
                    // Its line is that of its folder, or the root line, open or not.
                    self.turned.remove(&root);
                } else if let Some(file) = file {
                    self.unfold_to(&root, file);
                } else {
                    let of_tab = |(at, callable): &(usize, &Callable)| {
                        !callable.of_the_project() && tab_of(&What::Callable(*at), given).as_ref() == Some(&tab)
                    };
                    let Some((_, callable)) = given.callables.list.iter().enumerate().find(of_tab) else { return false };
                    if callable.shipped() {
                        self.turned.extend([SHIPPED.to_owned(), format!("{SHIPPED}/{}", callable.library)]);
                    } else {
                        self.turned.remove(ADDED);
                        // That of a sub-library is under that of its library.
                        let library = &callable.library;
                        let above = library.match_indices('.').filter_map(|(at, _)| library.get(..at)).chain([library.as_str()]);
                        for library in above {
                            self.turned.remove(&key_of_added(library));
                        }
                    }
                }
                self.made = None;
                self.follow(given, folder);
                let Some(at) = self.held.iter().position(|held| tab_of(&held.what, given).as_ref() == Some(&tab)) else { return false };
                at
            }
        };
        if let Some(held) = self.held.get(to) {
            lines::focus(ui, id_of(&held.key));
        }
        self.at = Some(to);
        self.moved = true;
        true
    }

    /// Opens the folder that the field of a new function or type is in, or that field would be hidden in it.
    fn open_for(&mut self, new: &NewFunction) {
        let Some(folder) = new.folder.as_deref() else { return };
        let hides = |held: &Held| held.place.open == Some(false) && (held.what == What::Root || folder_of(&held.what) == Some(folder));
        if let Some(at) = self.held.iter().position(hides) {
            self.turn(at);
        }
    }

    /// The fields to draw, each with its line: a new one comes under the line of its folder, a name in the place of its line.
    fn fields(&self, new: &NewFunction, renaming: &Renaming, view: &Published) -> Vec<(usize, Field)> {
        let mut fields = Vec::new();
        if let Some(folder) = new.folder.as_deref() {
            let of = |held: &Held| folder_of(&held.what) == Some(folder);
            fields.extend(self.held.iter().position(of).map(|at| (at, Field::New)));
        }
        if renaming.file.is_some() {
            let of = |held: &Held| file_of(&held.what, view).is_some_and(|(file, _)| renaming.on(file));
            fields.extend(self.held.iter().position(of).map(|at| (at, Field::Rename)));
        }
        fields.sort_by_key(|(at, _)| *at);
        fields
    }

    /// Whether a line has the keyboard: it takes no text, and leaves the window its keys.
    pub fn has_keyboard(&self, ctx: &egui::Context) -> bool {
        self.chosen().is_some_and(|held| ctx.memory(|memory| memory.has_focus(id_of(&held.key))))
    }

    /// What the help says of the line that has the keyboard, or had it last.
    pub fn topic(&self, view: &Published, callables: &Callables) -> Option<Topic> {
        self.chosen().map(|held| topic_of(held, view, callables))
    }

    /// The function whose line has the keyboard: the one that the key of `Run` runs. As its line says it, not by its place in the
    /// functions, which may have changed since the line was made.
    pub fn function_with_keyboard(&self, ctx: &egui::Context) -> Option<String> {
        self.chosen().filter(|_| self.has_keyboard(ctx))?.function().map(str::to_owned)
    }

    /// The function or the type whose line has the keyboard: the one that the key of `Find every use` looks for.
    pub fn sought(&self, ctx: &egui::Context, callables: &Callables) -> Option<Sought> {
        self.chosen().filter(|_| self.has_keyboard(ctx)).and_then(|held| sought_of(held, callables))
    }

    /// The folder of the line chosen, where the `+` of the header writes; the root for any other line.
    pub fn folder(&self) -> String {
        self.chosen().and_then(|held| folder_of(&held.what).or_else(|| Some(split_file(held.file()?).0))).unwrap_or_default().to_owned()
    }

    /// Another project is open: nothing was deleted in it.
    pub fn new_project(&mut self) {
        (self.deleted, self.arrived) = (None, None);
    }

    /// What `Move to ▸` asked for is done: `file` is where the function or the type is now. `checks`: those of the view then.
    pub fn arrived(&mut self, file: String, checks: u64) {
        self.arrived = Some((file, checks));
    }

    /// Opens what the line of `file`, one of the project, is under.
    fn unfold_to(&mut self, root: &str, file: &str) {
        self.turned.remove(root);
        self.turned.remove(&key_of_folder(root, split_file(file).0));
    }

    /// Shows the line of what moved, once the session lists it, and gives it the keyboard, unless something else than a line took it.
    /// `had`: a line had it. `true`: the line is scrolled to.
    fn after_move(&mut self, ui: &egui::Ui, given: &Given<'_>, folder: &str, had: bool) -> bool {
        // In the frame after a dialog, no line can take the keyboard: the one after is asked for as it closes.
        if self.arrived.is_none() || !ui.memory(|memory| memory.allows_interaction(ui.layer_id())) {
            return false;
        }
        let Some((file, checks)) = self.arrived.take() else { return false };
        let view = given.view;
        let mut listed = view.functions.iter().map(|listed| &listed.file).chain(view.types.iter().map(|listed| &listed.file));
        if !listed.any(|listed| *listed == file) {
            // Not listed by a later check, it is gone since.
            self.arrived = (view.checks == checks).then_some((file, checks));
            return false;
        }
        self.unfold_to(&root_of(given.project, folder).1, &file);
        self.made = None;
        self.follow(given, folder);
        // A dialog gives the keyboard back to the line before, which is there no more.
        let elsewhere = ui.memory(|memory| memory.focused()).filter(|_| !had).and_then(|focused| ui.ctx().read_response(focused));
        let Some((at, held)) = self.held.iter().enumerate().find(|(_, held)| held.file() == Some(&file)).filter(|_| elsewhere.is_none()) else {
            return false;
        };
        lines::focus(ui, id_of(&held.key));
        self.at = Some(at);
        true
    }

    /// Gives the keyboard back to a line once the field of "Rename" on it is closed, unless something else took it. `true`: the
    /// line is scrolled to.
    fn after_field(&mut self, ui: &egui::Ui, renaming: &Renaming, view: &Published) -> bool {
        let Some((folder, name)) = self.renamed.as_ref().filter(|_| renaming.file.is_none()) else { return false };
        if ui.memory(|memory| memory.focused().is_some()) {
            self.renamed = None;
            return false;
        }
        // A new name is there once the session publishes it.
        let of = |held: &Held| file_of(&held.what, view).is_some_and(|(file, own)| split_file(file).0 == folder && own == name);
        let Some(at) = self.held.iter().position(of) else { return false };
        if let Some(held) = self.held.get(at) {
            lines::focus(ui, id_of(&held.key));
        }
        self.at = Some(at);
        self.renamed = None;
        true
    }

    /// The keys, while a line has the keyboard. `true`: that line changed, and is scrolled to.
    fn keys(&mut self, ui: &egui::Ui, given: &mut Given<'_>, asked: &mut Vec<Asked>) -> bool {
        let Some(at) = self.at else { return false };
        let Some(held) = self.held.get(at) else { return false };
        // Nor behind a dialog, where a key would delete what the user does not look at.
        if !ui.memory(|memory| memory.has_focus(id_of(&held.key)) && memory.allows_interaction(ui.layer_id())) {
            return false;
        }
        let page = (ui.clip_rect().height() / lines::HEIGHT) as usize;
        let mut at = at;
        let mut reveal = false;
        while let Some((key, modifiers, repeat)) = lines::next_key(ui, &[Key::Enter, Key::F2, Key::Delete]) {
            let Some(held) = self.held.get(at) else { break };
            let file = file_of(&held.what, given.view);
            match key {
                // A library opens its page, and the arrows fold its line; a folder that is no library folds.
                Key::Enter => {
                    if let Some(tab) = tab_of(&held.what, given) {
                        asked.push(Asked::Enter(tab));
                    } else if held.place.open.is_some() {
                        self.turn(at);
                    }
                    break;
                }
                Key::F2 => {
                    if let Some((file, name)) = file {
                        given.renaming.open(file, name);
                        break;
                    }
                }
                // Once however long it is held, or the lines after it would go too.
                Key::Delete => {
                    if let Some((file, _)) = file.filter(|_| !repeat && modifiers.is_none()) {
                        asked.push(Asked::Delete { file: file.to_owned() });
                        self.deleted = Some(held.key.clone());
                        // The menu of the line, if it is open.
                        egui::Popup::close_all(ui.ctx());
                        break;
                    }
                }
                _ => {
                    let places: Vec<Place> = self.held.iter().map(|held| held.place).collect();
                    match lines::step(&places, at, key, page.saturating_sub(1)) {
                        Some(Step::Go(to)) => {
                            if let Some(held) = self.held.get(to) {
                                lines::focus(ui, id_of(&held.key));
                                self.at = Some(to);
                                self.moved = true;
                                at = to;
                            }
                            reveal = true;
                        }
                        // The lines are made again before the next key.
                        Some(Step::Turn) => {
                            self.turn(at);
                            break;
                        }
                        None => {}
                    }
                }
            }
        }
        reveal
    }

    /// The panel: the files of the folder, as a tree of folders under a root line named after the folder, each file with
    /// its functions; then the shipped libraries, read only, outside the root line.
    pub fn show(&mut self, ui: &mut egui::Ui, mut given: Given<'_>) -> Vec<Asked> {
        let view = given.view;
        let Some(folder) = &view.folder else {
            ui.label(RichText::new(tl!("No folder open")).weak());
            return Vec::new();
        };
        let had = self.has_keyboard(ui.ctx());
        let moved = self.follow(&given, folder) && had;
        let found = self.answer(ui, &given, folder, had) || self.after_move(ui, &given, folder, had);
        // Each thing asked: a click on a line can enter the name typed in the field of another.
        let mut asked = Vec::new();
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let mut back = self.after_field(ui, given.renaming, view);
            if moved && let Some(held) = self.chosen() {
                lines::focus(ui, id_of(&held.key));
                back = true;
            }
            let reveal = self.keys(ui, &mut given, &mut asked) || back || found;
            self.open_for(given.new);
            self.follow(&given, folder);
            let gap = std::mem::take(&mut ui.spacing_mut().item_spacing.y);
            let mut from = 0;
            for (at, field) in self.fields(given.new, given.renaming, view) {
                let under = usize::from(field == Field::New);
                self.some(ui, from..at + under, &mut given, reveal, &mut asked);
                let Some(held) = self.held.get(at) else { continue };
                let depth = held.place.depth + under;
                let margin = egui::Margin { left: lines::indent(depth) as i8 - 1, right: 4, ..egui::Margin::ZERO };
                egui::Frame::new().inner_margin(margin).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = gap;
                    let answer = match field {
                        Field::New => {
                            given.new.judge(view, given.callables);
                            given.new.ui(ui)
                        }
                        Field::Rename => {
                            let old = file_of(&held.what, view).map_or("", |(_, name)| name);
                            given.renaming.ui(ui, held.icon, old)
                        }
                    };
                    asked.extend(answer);
                });
                from = at + 1;
            }
            self.some(ui, from..self.held.len(), &mut given, reveal, &mut asked);
            ui.spacing_mut().item_spacing.y = gap;
            // The room left under the tree: its menu writes at the root.
            let room = egui::Vec2::new(ui.available_width(), ui.available_height().clamp(lines::HEIGHT, 4_000.0));
            ui.allocate_response(room, egui::Sense::click()).context_menu(|ui| {
                new_menu(ui, "", given.new);
                asked.extend(add_entry(ui, given.reads_folders));
            });
        });
        // Now that the field took its keys: the session can answer a new name before the next frame.
        if let Some(file) = &given.renaming.file {
            self.renamed = Some((split_file(file).0.to_owned(), given.renaming.outcome().to_owned()));
        }
        if self.made.is_none() {
            ui.ctx().request_repaint();
        }
        asked
    }

    /// Draws the lines of `range` that show, and the one that has the keyboard.
    fn some(&mut self, ui: &mut egui::Ui, range: std::ops::Range<usize>, given: &mut Given<'_>, reveal: bool, asked: &mut Vec<Asked>) {
        let (room, seen) = lines::room(ui, range.len());
        let keyed = self.at.filter(|at| range.contains(at)).map(|at| at - range.start);
        if let Some(nth) = keyed.filter(|_| reveal) {
            ui.scroll_to_rect(lines::place(room, nth), None);
        }
        let out_of_sight = keyed.filter(|nth| {
            let id = self.held.get(range.start + nth).map(|held| id_of(&held.key));
            !seen.contains(nth) && id.is_some_and(|id| ui.memory(|memory| memory.has_focus(id)))
        });
        for nth in seen.chain(out_of_sight) {
            self.one(ui, range.start + nth, lines::place(room, nth), given, asked);
        }
    }

    fn one(&mut self, ui: &mut egui::Ui, at: usize, rect: egui::Rect, given: &mut Given<'_>, asked: &mut Vec<Asked>) {
        let Some(held) = self.held.get(at) else { return };
        let view = given.view;
        let tab = tab_of(&held.what, given);
        let shown = match &tab {
            Some(Opened::Function(function)) => given.focused == Some(function.as_str()),
            Some(Opened::Type(file)) => view.main.type_file.as_deref() == Some(file.as_str()),
            Some(Opened::Library(file)) => view.main.library.as_deref() == Some(file.as_str()),
            None => false,
        };
        let file = match held.what {
            What::Callable(at) => given.callables.list.get(at).and_then(|callable| callable.file.as_deref()),
            _ => held.file(),
        };
        let private = file.is_some_and(|file| given.callables.is_private(file));
        let means = kit_i18n::text(PRIVATE);
        let detached = tab.as_ref().is_some_and(|tab| view.is_tab_detached(tab));
        let (name, note) = (held.name.to_string(), held.note.as_ref().map(Said::to_string));
        let in_its_window = kit_i18n::text(IN_ITS_WINDOW);
        // The version of a library of another folder; that it is not found, or not linked, is beside its name, in red too.
        let at_the_end = matches!(held.what, What::Linked(_)) && held.tone != Tone::Error;
        let line = Line {
            depth: held.place.depth,
            note: note.as_deref().filter(|_| !at_the_end),
            tail: note.as_deref().filter(|_| at_the_end),
            badge: private.then_some((Icon::Lock, means)),
            tone: if private && held.tone == Tone::Plain { Tone::Weak } else { held.tone },
            strong: held.strong,
            open: held.place.open,
            shown,
            mark: detached.then_some((Icon::DetachedMode, in_its_window)),
            ..Line::new(held.icon, &name)
        };
        if !held.place.stop {
            lines::title(ui, rect, &line);
            return;
        }
        let id = id_of(&held.key);
        let mut response = lines::show(ui, id, rect, &line);
        help_on::note(ui, rect, || On::Topic(topic_of(held, view, given.callables)));
        if response.hovered()
            && let Some(mut says) = says(&held.what, given)
        {
            for more in [private.then_some(means), detached.then_some(in_its_window)].into_iter().flatten() {
                says = format!("{says}\n{more}");
            }
            response = response.on_hover_text(says);
        }
        // Escape closes the menu of the line, and egui takes the keyboard away with it.
        if response.context_menu_opened() && ui.input(|input| input.key_pressed(Key::Escape)) {
            lines::focus(ui, id);
        }
        if response.has_focus() {
            self.at = Some(at);
        }
        // The keyboard stays on the line, for the arrows to go on from it, and for the keys that its menu shows.
        if response.clicked() || (response.secondary_clicked() && !matches!(held.what, What::Other | What::Added(_))) {
            lines::focus(ui, id);
        }
        match &held.what {
            What::Root | What::Folder(_) => {
                let folder = folder_of(&held.what).unwrap_or_default();
                response.context_menu(|ui| {
                    if let Some(tab) = &tab {
                        if named(ui, kit_i18n::text(OPEN_PAGE), Some(PAGE_KEY), Ok(())) {
                            asked.push(Asked::Enter(tab.clone()));
                        }
                        asked.extend(window_entry(ui, tab, detached, view));
                        ui.separator();
                    }
                    new_menu(ui, folder, given.new);
                    if held.what == What::Root {
                        asked.extend(add_entry(ui, given.reads_folders));
                    }
                });
            }
            What::Linked(at) => {
                if let Some((library, tab)) = view.linked.get(*at).zip(tab.as_ref()) {
                    response.context_menu(|ui| {
                        if named(ui, kit_i18n::text(OPEN_PAGE), Some(PAGE_KEY), Ok(())) {
                            asked.push(Asked::Enter(tab.clone()));
                        }
                        asked.extend(window_entry(ui, tab, detached, view));
                        asked.extend(linked_entries(ui, library, given.reads_folders));
                        ui.separator();
                        asked.extend(help_entry(ui, held, given));
                    });
                }
            }
            What::Function(_) | What::Type(_) => {
                if let Some((file, name)) = file_of(&held.what, view) {
                    // The click on the entry took the keyboard: it is back on the line, whose file runs or goes.
                    let mut back = false;
                    response.context_menu(|ui| {
                        if let Some(Opened::Function(function)) = &tab {
                            let key = keys::key_of(given.keymap, &CommandRef::new(keys::RUN));
                            let chosen = match (given.can_run)(function) {
                                Err(NoRun::Error(refusal)) => {
                                    let why = tf!("Run: {why}", why = kit_i18n::message(&refusal.said));
                                    leading(ui, keys::RUN, key.as_deref(), &why)
                                }
                                can => entry(ui, keys::RUN, key.as_deref(), can.map_err(|why| why.said().to_string())),
                            };
                            if chosen {
                                asked.push(Asked::Run { function: function.clone() });
                                back = true;
                            }
                        }
                        if let Some(tab) = &tab {
                            asked.extend(window_entry(ui, tab, detached, view));
                        }
                        if entry(ui, keys::RENAME, Some(RENAME_KEY), Ok(())) {
                            given.renaming.open(file, name);
                        }
                        ui.menu_button(tl!("Move to"), |ui| {
                            back |= move_menu(ui, file, view, given.new, asked);
                        });
                        if entry(ui, keys::DELETE, Some(DELETE_KEY), (given.can_delete)(file)) {
                            asked.push(Asked::Delete { file: file.to_owned() });
                            self.deleted = Some(held.key.clone());
                            back = true;
                        }
                        ui.separator();
                        new_menu(ui, split_file(file).0, given.new);
                        ui.separator();
                        asked.extend(uses_entry(ui, held, given));
                        asked.extend(help_entry(ui, held, given));
                    });
                    if back {
                        lines::focus(ui, id);
                    }
                    if response.hovered() && !given.form_has_keys && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::F2)) {
                        given.renaming.open(file, name);
                    }
                }
            }
            // Read only: nothing that writes. A primitive opens nothing.
            What::Callable(_) => {
                response.context_menu(|ui| {
                    if let Some(tab) = &tab {
                        if ui.button(tl!("Open")).clicked() {
                            asked.push(Asked::show(tab, false));
                            ui.close();
                        }
                        asked.extend(window_entry(ui, tab, detached, view));
                        ui.separator();
                    }
                    asked.extend(uses_entry(ui, held, given));
                    asked.extend(help_entry(ui, held, given));
                });
            }
            What::Other | What::Added(_) => {}
        }
        if let Some(tab) = tab {
            if held.place.open.is_some() {
                // The line of a library: a click folds it, as that of any folder, and two open its page, the fold as it was.
                if response.double_clicked() {
                    asked.push(Asked::Enter(tab));
                }
                if response.clicked() {
                    self.turn(at);
                }
            } else if response.double_clicked() {
                asked.push(Asked::Enter(tab));
            } else if response.clicked() && !detached && !view.in_windows {
                asked.push(Asked::show(&tab, given.preview_tabs));
            } else if response.clicked() && detached && view.in_windows && given.click_raises_window {
                // Its window comes to the front without the keyboard, which would take Delete with it (ide.md 9). While functions
                // open in tabs, a window stays where it is. While each has its window, a click opens none: it chooses the line.
                asked.push(Asked::show(&tab, true));
            }
        } else if response.clicked() {
            self.turn(at);
        }
    }
}

/// `Open in a window`, or `Dock` for what has a window of its own, greyed while every function has one (ide.md 4).
fn window_entry(ui: &mut egui::Ui, tab: &Opened, detached: bool, view: &Published) -> Option<Asked> {
    if !detached {
        return entry(ui, "view.detach", None, Ok(())).then(|| Asked::OpenInWindow(tab.clone()));
    }
    let can = if view.in_windows { Err(kit_i18n::text(crate::catalog::DOCKED_BY_THE_MODE).to_owned()) } else { Ok(()) };
    entry(ui, "view.dock", None, can).then(|| Asked::Command("view.dock".to_owned(), tab.params()))
}

/// What is done with a library of another folder. `reads`: whether the window reads folders of the disk.
fn linked_entries(ui: &mut egui::Ui, library: &LinkedLibrary, reads: Result<(), &'static str>) -> Vec<Asked> {
    let mut asked = Vec::new();
    let name = &library.page.name;
    let reads = reads.map_err(|why| kit_i18n::text(why).to_owned());
    let found = library.place.as_ref().ok_or_else(|| match &library.refused {
        Some(why) => kit_i18n::message(why),
        None => tl!("It is not found: choose its folder first").to_owned(),
    });
    let found = reads.clone().and(found);
    ui.separator();
    if named(ui, kit_i18n::text(table::EDIT_ORIGINAL), None, found.clone().map(|_| ())) {
        asked.extend(library.place.clone().map(|place| Asked::Linked(linking::Asked::Edit(place))));
    }
    ui.separator();
    if entry(ui, "library.copy_into_project", None, found.map(|_| ())) {
        asked.push(Asked::Linked(linking::Asked::Copy(vec![name.clone()])));
    }
    if entry(ui, "library.set_folder", None, reads) {
        asked.push(Asked::Linked(linking::Asked::Choose(name.clone())));
    }
    if entry(ui, "library.unlink", None, Ok(())) {
        asked.push(linking::remove(name));
    }
    asked
}

/// `Find every use` of a line.
fn uses_entry(ui: &mut egui::Ui, held: &Held, given: &Given<'_>) -> Option<Asked> {
    let sought = sought_of(held, given.callables)?;
    search::entry(ui, given.keymap).then(|| sought.asked())
}

/// The function or the type of a line, as `project.uses` names it.
fn sought_of(held: &Held, callables: &Callables) -> Option<Sought> {
    match &held.what {
        What::Function(_) => held.function().map(|function| Sought::Function(function.to_owned())),
        What::Type(_) => held.file().map(|file| Sought::Type(search::type_of_file(file))),
        What::Callable(at) => callables.list.get(*at).and_then(search::of_callable),
        _ => None,
    }
}

/// `Help` of a line, what leads elsewhere last.
fn help_entry(ui: &mut egui::Ui, held: &Held, given: &Given<'_>) -> Option<Asked> {
    let key = keys::key_of(given.keymap, &CommandRef::new(keys::HELP));
    named(ui, kit_i18n::text(table::HELP_HERE), key.as_deref(), Ok(())).then(|| Asked::Help(Box::new(topic_of(held, given.view, given.callables))))
}

/// What the help says of a line: a function or a type, a folder, a shipped library, or the panel itself.
fn topic_of(held: &Held, view: &Published, callables: &Callables) -> Topic {
    let panel = || Topic::Panel(Pane::Project);
    match &held.what {
        What::Root => panel(),
        What::Folder(folder) => Topic::Folder(folder.replace('/', ".")),
        What::Function(at) => {
            view.functions.get(*at).map_or_else(panel, |listed| Topic::Callable { name: listed.function.clone(), file: Some(listed.file.clone()) })
        }
        What::Type(at) => view.types.get(*at).map_or_else(panel, |listed| {
            let known = callables.list.iter().find(|callable| callable.kind == "type" && callable.file.as_deref() == Some(listed.file.as_str()));
            known.map_or_else(|| Topic::Callable { name: listed.name.clone(), file: Some(listed.file.clone()) }, Topic::callable)
        }),
        What::Callable(at) => callables.list.get(*at).map_or_else(panel, Topic::callable),
        What::Linked(at) => view.linked.get(*at).map_or_else(panel, |library| Topic::Linked(library.page.name.clone())),
        What::Added(name) => Topic::Linked(name.clone()),
        What::Other => Topic::Library(held.name.english()),
    }
}

/// `New function…`, `New type ▸` and `New library…`, in `folder`.
pub fn new_menu(ui: &mut egui::Ui, folder: &str, new: &mut NewFunction) {
    if entry(ui, "function.create", None, Ok(())) {
        new.open(folder, Makes::Function);
    }
    ui.menu_button(kit_i18n::text(table::NEW_TYPE), |ui| {
        for (id, makes) in [(keys::NEW_STRUCT, panels::STRUCT), (keys::NEW_ENUM, panels::ENUM), (keys::NEW_ALIAS, Makes::Alias)] {
            if entry(ui, id, None, Ok(())) {
                new.open(folder, makes);
            }
        }
    });
    if entry(ui, "library.create", None, Ok(())) {
        new.open(folder, Makes::Library);
    }
}

/// `Add library…`, greyed where no folder outside the project is read.
pub fn add_entry(ui: &mut egui::Ui, reads: Result<(), &'static str>) -> Option<Asked> {
    let can = reads.map_err(|why| kit_i18n::text(why).to_owned());
    entry(ui, "library.add", None, can).then_some(Asked::Linked(linking::Asked::Add))
}

/// The key of the line of a library of another folder: its `/` tells it from that of a function.
fn key_of_added(library: &str) -> String {
    format!("{ADDED}/{library}/")
}

/// The entries of `Move to ▸` for the function or the type of `file`: the libraries of the project, its root, then `New library…`, whose
/// field opens in the tree. `true`: one of them is chosen.
fn move_menu(ui: &mut egui::Ui, file: &str, view: &Published, new: &mut NewFunction, asked: &mut Vec<Asked>) -> bool {
    let own = Some(split_file(file).0).filter(|folder| !folder.is_empty()).unwrap_or(".");
    let mut chosen = false;
    let libraries = view.libraries.iter().map(|listed| listed.folder.as_str()).filter(|folder| *folder != ".");
    let places: Vec<(&str, &str)> = libraries.map(|folder| (folder, folder)).chain([(".", tl!("The root of the project"))]).collect();
    // Under it, `New library…` stays in sight however many there are.
    let room = (ui.ctx().content_rect().height() / 2.0).min(crate::list::MOST);
    let font = egui::TextStyle::Button.resolve(ui.style());
    let wide = |name: &str| ui.painter().layout_no_wrap(name.to_owned(), font.clone(), egui::Color32::PLACEHOLDER).size().x;
    let names = places.iter().map(|(_, name)| *name).chain([crate::table::short("library.create")]);
    let widest = names.map(wide).fold(0.0, f32::max);
    ui.set_width((widest.ceil() + 2.0 * ui.spacing().button_padding.x).min(MOVE_TO));
    egui::ScrollArea::vertical().max_height(room).show(ui, |ui| {
        for (folder, name) in places {
            let response = ui.add_enabled(folder != own, egui::Button::new(name).truncate());
            let response = response.on_disabled_hover_text(tl!("It is there already"));
            let is_cut = response.intrinsic_size().is_some_and(|size| size.x > response.rect.width() + 0.5);
            let response = if is_cut { response.on_hover_text(folder) } else { response };
            if response.clicked() {
                asked.push(Asked::Move(Move { files: vec![file.to_owned()], folder: folder.to_owned(), create: false }));
                chosen = true;
                ui.close();
            }
        }
    });
    ui.separator();
    if entry(ui, "library.create", None, Ok(())) {
        new.open_to_move(file);
        chosen = true;
    }
    chosen
}

/// The lines of the project where the keyboard can go from the line `at`: those after it, then those before it, the nearest first.
fn beside(lines: &[Held], at: usize) -> impl Iterator<Item = &Held> {
    let (before, after) = (lines.iter().take(at).rev(), lines.iter().skip(at + 1));
    after.chain(before).filter(|held| matches!(held.what, What::Root | What::Folder(_) | What::Function(_) | What::Type(_)))
}

/// The folder of the project that a line is, from its root.
fn folder_of(what: &What) -> Option<&str> {
    match what {
        What::Root => Some(""),
        What::Folder(folder) => Some(folder),
        _ => None,
    }
}

/// The file and the own name of a function or a type of the project, which "Rename" changes.
fn file_of<'a>(what: &What, view: &'a Published) -> Option<(&'a str, &'a str)> {
    match what {
        What::Function(at) => view.functions.get(*at).map(|listed: &Listed| (listed.file.as_str(), own_name(&listed.function))),
        What::Type(at) => view.types.get(*at).map(|listed: &ListedType| (listed.file.as_str(), listed.name.as_str())),
        _ => None,
    }
}

/// The tab that a line opens: that of a folder which is a library is its page.
fn tab_of(what: &What, given: &Given<'_>) -> Option<Opened> {
    let page = |folder: &str| given.view.libraries.iter().find(|listed| listed.folder == folder).map(|listed| Opened::Library(listed.file.clone()));
    match what {
        What::Root => page(given.view.folder.as_deref()?),
        What::Folder(folder) => page(folder),
        What::Function(at) => given.view.functions.get(*at).map(|listed| Opened::Function(listed.function.clone())),
        What::Type(at) => given.view.types.get(*at).map(|listed| Opened::Type(listed.file.clone())),
        What::Linked(at) => given.view.linked.get(*at).map(|library| Opened::Library(library.page.file.clone())),
        What::Callable(at) => {
            let callable = given.callables.list.get(*at)?;
            let file = callable.file.as_ref()?;
            Some(if callable.kind == "type" { Opened::Type(file.clone()) } else { Opened::Function(callable.name.clone()) })
        }
        _ => None,
    }
}

/// What a line says on hover: the whole name and the file, the path of the project, the help of what is shipped.
fn says(what: &What, given: &Given<'_>) -> Option<String> {
    match what {
        What::Root => given.view.folder.as_deref().map(|folder| root_of(given.project, folder).1),
        What::Folder(folder) => Some(folder.clone()),
        What::Function(at) => given.view.functions.get(*at).map(|listed| format!("{}\n{}", listed.function, listed.file)),
        What::Type(at) => given.view.types.get(*at).map(|listed| {
            let name = tf!("type {name}", name = Pane::Type(listed.file.clone()).title());
            format!("{name}\n{}", listed.file)
        }),
        What::Callable(at) => given.callables.list.get(*at).map(Callable::help),
        What::Linked(at) => given.view.linked.get(*at).map(|library| {
            let refused = || library.refused.as_deref().map(kit_i18n::message);
            let place = library.shown_place().or_else(refused).unwrap_or_else(|| tl!("No library is there").to_owned());
            let lines = [Some(library.page.name.as_str()), library.path.as_deref(), Some(place.as_str())];
            lines.into_iter().flatten().collect::<Vec<_>>().join("\n")
        }),
        What::Added(_) | What::Other => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed(function: &str, file: &str) -> Listed {
        Listed {
            function: function.to_owned(),
            file: file.to_owned(),
            drawable: true,
            errors: 0,
            warnings: 0,
            needs: Vec::new(),
            inputs: Vec::new(),
            defaults: Vec::new(),
            misread: None,
            refused: None,
            external: false,
            live: false,
            panel: false,
            sha: None,
        }
    }

    #[test]
    fn a_file_of_one_function_of_its_name_is_one_line_and_any_other_keeps_its_name() {
        let main = listed("main", "main.lcf");
        let helper = listed("helper", "main.lcf");
        let qualified = listed("psu.set_voltage", "psu/set_voltage.lcf");
        assert!(alone("main.lcf", &[(0, &main)]));
        assert!(alone("set_voltage.lcf", &[(2, &qualified)]));
        assert!(!alone("main.lcf", &[(0, &main), (1, &helper)]));
        assert!(!alone("main.lcf", &[(1, &helper)]));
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
}
