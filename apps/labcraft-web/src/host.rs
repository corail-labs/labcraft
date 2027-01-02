//! What the worker does with each message of the page (`docs/architecture.md`, 12.9): a session of `engine`, with a
//! window, on the files the page read, in memory, which its commands write; what it publishes, said as [`Seen`]; and the
//! files that each message changed, of which the page keeps a copy. Plain Rust, tested natively and in WASM; the worker
//! only carries the bytes.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use kit_i18n::says;
use labcraft_diagram::Drawing;
use labcraft_engine::view::{self, Published, Shown};
use labcraft_engine::{CommandError, Config, Memory, Session, Still};
use labcraft_types::{Limits, Report};
use serde_json::{Value, json};

use crate::archive::{self, Entry, Refused, Stamp};
use crate::protocol::{Answer, Changed, Failure, File, Folder, Listed, Listing, Problem, Seen, SeenOperator, SeenWindow, ToWorker};

/// Where the folder given lies in the memory of the worker: every path of a report is shown from it.
const ROOT: &str = "/folder";

/// The journal of the session, in the project (architecture 12.5).
const JOURNAL: &str = ".labcraft/journal";

/// What a report names in place of a computer (commands.md 6.8), in the window and in the session of the worker.
pub fn machine() -> labcraft_engine::bug_report::Machine {
    labcraft_engine::bug_report::Machine { system: "The web page".to_owned(), home: None }
}

/// The session of the worker, its files, and what it sent last: the drawing, the report of the listing, the time of
/// change of each file.
#[derive(Default)]
pub struct Host {
    session: Option<Session>,
    memory: Option<Arc<Memory>>,
    before_drawing: Option<fn(&str)>,
    /// Called with the files a message changed, before the session draws again after them.
    on_files: Option<fn(&Changed)>,
    sent: HashMap<String, Arc<Drawing>>,
    listed: Option<Arc<Report>>,
    /// The generation of the panel of the operator window sent last.
    operator_sent: Option<u64>,
    files: HashMap<PathBuf, u128>,
}

impl Host {
    /// `before_drawing`: called with the name of each function just before it is drawn (`engine`, `before_drawing`).
    pub fn new(before_drawing: Option<fn(&str)>) -> Host {
        Host { before_drawing, ..Host::default() }
    }

    /// `on_files`: called with the files each message changed, before the session draws again after them.
    pub fn with_files(mut self, on_files: fn(&Changed)) -> Host {
        self.on_files = Some(on_files);
        self
    }

    /// Answers a message; [`ToWorker::Trap`] is the worker's to do, and is answered here as an unknown command.
    pub fn handle(&mut self, message: ToWorker) -> Answer {
        let mut request = None;
        // A zoom writes no file.
        let writes = !matches!(message, ToWorker::Zoom(..));
        let result = match message {
            ToWorker::Open { folder, user_settings, skipped, show, detached } => self.open(folder, &user_settings, skipped, show, detached),
            ToWorker::UserSettings(keys) => {
                if let Some(session) = &mut self.session {
                    session.set_user_settings(&keys_of(&keys));
                }
                Ok(Value::Null)
            }
            ToWorker::Command { request: asked, id, params } => {
                request = Some(asked);
                match serde_json::from_str::<Value>(&params) {
                    Ok(params) => self.execute(&id, &params),
                    Err(error) => Err(CommandError::new("params.invalid", format!("the parameters are not JSON: {error}"))),
                }
            }
            ToWorker::Zoom(function, zoom) => {
                if let Some(session) = &mut self.session {
                    session.set_zoom(&function, zoom);
                }
                Ok(Value::Null)
            }
            ToWorker::Download(stamp) => {
                // Its answer carries the zip, beside its result.
                return match self.download(stamp) {
                    Ok(zip) => {
                        let result = Ok(json!({ "bytes": zip.len() }));
                        self.answer(None, result, false, Some(zip))
                    }
                    Err(error) => self.answer(None, Err(error), false, None),
                };
            }
            ToWorker::Trap => Err(CommandError::new("command.unknown", "`Trap` is the worker's own")),
        };
        self.answer(request, result, writes, None)
    }

    /// The zip of the files of the session, as the session holds them, not as the page last heard.
    fn download(&self, stamp: Stamp) -> Result<Vec<u8>, CommandError> {
        let Some(memory) = &self.memory else { return Err(CommandError::new("command.not_enabled", says!("open a project first").english())) };
        zip_of(memory, stamp).map_err(|refused| CommandError::new(refused.code, refused.message))
    }

    fn open(
        &mut self,
        folder: Arc<Folder>,
        user_settings: &str,
        skipped: Vec<String>,
        show: Option<String>,
        detached: Vec<String>,
    ) -> Result<Value, CommandError> {
        // The session before goes first, and the bytes move into the memory of the new one: a folder is held once.
        self.session = None;
        self.memory = None;
        let folder = Arc::try_unwrap(folder).unwrap_or_else(|shared| Folder::clone(&shared));
        let memory = Arc::new(memory_of(folder));
        let config = Config {
            root: PathBuf::from(ROOT),
            lib_paths: Vec::new(),
            limits: Limits::default(),
            shipped: labcraft_libs::shipped(),
            natives: Vec::new(),
            clock: Arc::new(Still),
            process: 0,
        };
        let mut session = Session::new(memory.clone(), config, false)?;
        session.with_window();
        session.with_machine(machine());
        session.skip_drawing(skipped.into_iter().collect());
        session.before_drawing(self.before_drawing);
        session.set_user_settings(&keys_of(user_settings));
        // The function shown before a restart, or that the address names, when the folder has it: the only one drawn.
        session.open_on(show.clone());
        let opened = session.execute("view.open", &json!({ "folder": "." }));
        // The detached windows again, each with its function, then the function the window of the project showed: a
        // function that the folder lost, or that trapped, is not drawn, and its window says why (`Supervisor::notices`).
        if opened.is_ok() && !detached.is_empty() {
            for function in &detached {
                let _ = session.execute("view.show_function", &json!({ "function": function }));
                let _ = session.execute("view.detach", &json!({ "function": function }));
            }
            if let Some(show) = &show {
                let _ = session.execute("view.show_function", &json!({ "function": show }));
            }
        }
        self.files = files(&memory);
        self.session = Some(session);
        self.memory = Some(memory);
        self.sent.clear();
        self.listed = None;
        opened
    }

    fn execute(&mut self, id: &str, params: &Value) -> Result<Value, CommandError> {
        match &mut self.session {
            Some(session) => session.execute(id, params),
            None => Err(CommandError::new("command.not_enabled", says!("`{id}` waits for a folder: open one first", id).english())),
        }
    }

    /// The answer to a message; `wrote`: whether it may have changed files (a zoom and a download do not); `zip`: that
    /// of a download.
    fn answer(&mut self, request: Option<u64>, result: Result<Value, CommandError>, wrote: bool, zip: Option<Vec<u8>>) -> Answer {
        let result = result.map(|value| value.to_string()).map_err(|error| Failure { code: error.code.to_owned(), message: error.message });
        let files = if wrote { self.changed() } else { None };
        if let (Some(files), Some(on_files)) = (&files, self.on_files) {
            on_files(files);
        }
        let Some(session) = &mut self.session else {
            return Answer { request, result, seen: Seen::default(), listing: None, drawings: Vec::new(), files, zip };
        };
        // What the watcher of the files does on the desktop: the session reads, checks and draws again.
        if files.is_some() {
            session.files_changed();
        }
        let view = session.view();
        // The functions and the diagnostics go again only with a new report.
        let listing = match &view.report {
            Some(report) if !self.listed.as_ref().is_some_and(|listed| Arc::ptr_eq(listed, report)) => {
                self.listed = Some(report.clone());
                Some(listing(view, report))
            }
            _ => None,
        };
        let mut drawings = Vec::new();
        for shown in view.windows() {
            let (Some(function), Some(drawing)) = (&shown.function, &shown.drawing) else { continue };
            if !self.sent.get(function).is_some_and(|sent| Arc::ptr_eq(sent, drawing)) {
                self.sent.insert(function.clone(), drawing.clone());
                drawings.push((function.clone(), drawing.clone()));
            }
        }
        Answer { request, result, seen: seen(view, &mut self.operator_sent), listing, drawings, files, zip }
    }

    /// The files written, renamed or removed since the last answer; not the journal, which is the session's: a new
    /// worker writes its own.
    fn changed(&mut self) -> Option<Changed> {
        let memory = self.memory.as_ref()?;
        let now = files(memory);
        let mut changed = Changed::default();
        for (path, modified) in &now {
            if self.files.get(path) != Some(modified)
                && let (Some(relative), Some(bytes)) = (relative(path), memory.get(path))
            {
                changed.written.push(File { path: relative, bytes });
            }
        }
        changed.removed = self.files.keys().filter(|path| !now.contains_key(*path)).filter_map(|path| relative(path)).collect();
        changed.written.sort_by(|a, b| a.path.cmp(&b.path));
        changed.removed.sort();
        self.files = now;
        (!changed.written.is_empty() || !changed.removed.is_empty()).then_some(changed)
    }
}

/// The files and the folders of a folder read, in memory, as the session of a worker holds them.
fn memory_of(folder: Folder) -> Memory {
    let memory = Memory::new();
    memory.put_folder(ROOT);
    memory.set_current(ROOT);
    for path in folder.folders.iter().filter_map(|path| inside(path)) {
        memory.put_folder(path);
    }
    for file in folder.files {
        if let Some(path) = inside(&file.path) {
            memory.put(path, file.bytes);
        }
    }
    memory
}

/// The zip of a project in memory (ide.md 12), each file changed at `stamp`: the files that the page keeps a copy of
/// ([`files`]: not the journal), and each empty folder, by path.
fn zip_of(memory: &Memory, stamp: Stamp) -> Result<Vec<u8>, Refused> {
    // The journal is the session's, as in `files`: a folder, which may be empty.
    let journal = Path::new(ROOT).join(JOURNAL);
    let folders = memory.empty_folders(ROOT).into_iter().filter(|path| !path.starts_with(&journal)).filter_map(|path| relative(&path));
    let files = files(memory).into_keys().filter_map(|path| Some(Entry::File { path: relative(&path)?, bytes: memory.get(&path)? }));
    let mut entries: Vec<Entry> = files.chain(folders.map(Entry::Folder)).collect();
    entries.sort_by(|a, b| entry_path(a).cmp(entry_path(b)));
    archive::write(&entries, stamp)
}

/// The zip of the copy that the page holds, when no worker is left to write it: as the worker that opened it would.
pub fn zip_of_copy(folder: &Folder, stamp: Stamp) -> Result<Vec<u8>, Refused> {
    zip_of(&memory_of(folder.clone()), stamp)
}

fn entry_path(entry: &Entry) -> &str {
    match entry {
        Entry::File { path, .. } | Entry::Folder(path) => path,
    }
}

/// The files of the project and when each changed, but the journal, which is the session's: a new worker writes its own.
fn files(memory: &Memory) -> HashMap<PathBuf, u128> {
    let journal = Path::new(ROOT).join(JOURNAL);
    memory.files(ROOT).into_iter().filter(|(path, _)| !path.starts_with(&journal)).collect()
}

/// What the window shows, but the drawing and the listing.
fn seen(view: &Published, operator_sent: &mut Option<u64>) -> Seen {
    let mut tabs: Vec<(String, String, Option<String>, f64)> = view
        .tabs
        .iter()
        .map(|(function, tab)| (function.clone(), tab.view.as_str().to_owned(), tab.split.map(|split| split.as_str().to_owned()), tab.divider))
        .collect();
    tabs.sort_by(|one, other| one.0.cmp(&other.0));
    Seen {
        generation: view.generation,
        checks: view.checks,
        folder: view.folder.clone(),
        main: seen_window(&view.main),
        detached: view.detached.iter().map(seen_window).collect(),
        opened: view.opened.clone(),
        standard_everywhere: view.standard_everywhere,
        constant_names: view.constant_names,
        settings: settings_json(&view.settings).to_string(),
        tabs,
        file_views: file_views(view),
        preview: view.preview.clone(),
        jumps: view.jumps.clone(),
        operator: view.operator.as_ref().map(|operator| {
            let with_panel = operator_sent.replace(operator.generation) != Some(operator.generation);
            SeenOperator {
                function: operator.function.clone(),
                opened: operator.opened,
                panel: if with_panel { operator.panel.as_deref().map(<[_]>::to_vec) } else { None },
                with_panel,
                generation: operator.generation,
                renamed: operator.renamed.clone(),
                raised: operator.raised,
            }
        }),
        shipped: view.shipped.iter().map(listed).collect(),
        shipped_types: view.shipped_types.iter().map(|listed| (listed.name.clone(), listed.file.clone(), listed.reads)).collect(),
    }
}

/// The view chosen for the tab of each type and of each library, by its file, in order.
fn file_views(view: &view::Published) -> Vec<(String, String)> {
    let mut chosen: Vec<(String, String)> = view.file_views.iter().map(|(file, kind)| (file.clone(), kind.as_str().to_owned())).collect();
    chosen.sort();
    chosen
}

/// A function of the session, as the page lists it.
fn listed(listed: &view::Listed) -> Listed {
    Listed {
        function: listed.function.clone(),
        file: listed.file.clone(),
        drawable: listed.drawable,
        errors: listed.errors,
        warnings: listed.warnings,
        defaults: listed.defaults.clone(),
        misread: listed.misread.clone(),
    }
}

/// The keys of the user as the page sends them, a JSON object; what does not read is no key.
fn keys_of(json: &str) -> serde_json::Map<String, Value> {
    serde_json::from_str::<serde_json::Map<String, Value>>(json).unwrap_or_default()
}

/// The settings of the session, as `Seen` carries them.
pub fn settings_json(stores: &labcraft_engine::settings::Stores) -> Value {
    json!({ "user": stores.user, "project": stores.project, "given": stores.given, "unread": stores.unread })
}

fn seen_window(shown: &Shown) -> SeenWindow {
    let mut arms: Vec<(String, usize)> = shown.arms.iter().map(|(key, arm)| (key.clone(), *arm)).collect();
    arms.sort();
    let selection = &shown.selection;
    SeenWindow {
        function: shown.function.clone(),
        type_file: shown.type_file.clone(),
        library: shown.library.clone(),
        glide: shown.glide,
        kept: shown.kept,
        arms,
        selection: (
            selection.function.clone(),
            selection.nodes.clone(),
            selection.wires.clone(),
            selection.terminals.clone(),
            selection.elements.clone(),
        ),
    }
}

fn listing(view: &Published, report: &Report) -> Listing {
    Listing {
        functions: view.functions.iter().map(listed).collect(),
        types: view.types.iter().map(|listed| (listed.name.clone(), listed.file.clone(), listed.reads)).collect(),
        libraries: view.libraries.clone(),
        linked: view.linked.clone(),
        problems: report
            .diagnostics()
            .iter()
            .map(|diagnostic| Problem {
                code: diagnostic.code().as_str().to_owned(),
                message: diagnostic.message.clone(),
                file: diagnostic.file.clone(),
                span: diagnostic.span.map(|span| [span.start.line, span.start.column, span.end.line, span.end.column]),
                function: diagnostic.function.clone(),
            })
            .collect(),
        errors: view.errors,
        warnings: view.warnings,
    }
}

/// The path of a file under the root, or none when it would leave it or names nothing: the page walked a folder, and
/// a path it gives is relative to it.
fn inside(path: &str) -> Option<PathBuf> {
    let relative = Path::new(path);
    let normal = !path.is_empty() && relative.components().all(|component| matches!(component, Component::Normal(_)));
    normal.then(|| Path::new(ROOT).join(relative))
}

/// A path of the memory, from the root, with `/`.
fn relative(path: &Path) -> Option<String> {
    let parts: Option<Vec<&str>> = path.strip_prefix(ROOT).ok()?.components().map(|component| component.as_os_str().to_str()).collect();
    parts.map(|parts| parts.join("/")).filter(|path| !path.is_empty())
}

#[cfg(test)]
mod tests {
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    use super::*;

    const DOUBLE: &str = "labcraft 1\n\nuse core\n\nfn double(x: f64) -> (y: f64) {\n    y = core.add(x, x)\n}\n";

    fn folder() -> Arc<Folder> {
        Arc::new(Folder {
            name: "f".to_owned(),
            files: vec![File { path: "double.lcf".to_owned(), bytes: DOUBLE.as_bytes().to_vec() }],
            folders: Vec::new(),
        })
    }

    fn open(folder: Arc<Folder>) -> ToWorker {
        ToWorker::Open { folder, user_settings: String::new(), skipped: Vec::new(), show: None, detached: Vec::new() }
    }

    fn command(id: &str, params: Value) -> ToWorker {
        ToWorker::Command { request: 1, id: id.to_owned(), params: params.to_string() }
    }

    #[test]
    fn a_path_that_leaves_the_folder_is_dropped() {
        assert_eq!(inside("a/b.lcf"), Some(PathBuf::from("/folder/a/b.lcf")));
        for path in ["", "../x.lcf", "a/../../x.lcf", "/etc/x.lcf", "./x.lcf"] {
            assert_eq!(inside(path), None, "{path}");
        }
        assert_eq!(relative(Path::new("/folder/a/b.lcf")).as_deref(), Some("a/b.lcf"));
        assert_eq!(relative(Path::new("/folder")), None);
    }

    #[test]
    fn a_command_before_a_folder_waits_for_one() {
        let answer = Host::new(None).handle(command("view.show_function", json!({})));
        assert_eq!(answer.request, Some(1));
        assert_eq!(answer.result.map_err(|failure| failure.code), Err("command.not_enabled".to_owned()));
        let answer = Host::new(None).handle(ToWorker::Command { request: 2, id: "view.show_function".to_owned(), params: "{".to_owned() });
        assert_eq!(answer.result.map_err(|failure| failure.code), Err("params.invalid".to_owned()));
    }

    #[test]
    fn a_drawing_is_sent_once() {
        let mut host = Host::new(None);
        let answer = host.handle(open(folder()));
        assert!(answer.result.is_ok(), "{:?}", answer.result);
        assert_eq!((answer.request, answer.seen.main.function.as_deref()), (None, Some("double")));
        assert!(!answer.drawings.is_empty() && answer.listing.is_some() && answer.files.is_none());
        let again = host.handle(command("view.show_function", json!({ "function": "double" })));
        assert!(again.result.is_ok());
        assert!(!again.drawings.is_empty(), "a new drawing of the same function is sent");
        let state = host.handle(command("view.set_standard_view", json!({ "on": false })));
        assert!(state.drawings.is_empty(), "nothing new to draw");
        assert!(state.listing.is_none(), "nothing new to list");
    }

    /// The window's commands work in the worker: it has a window (`view.set_view`), and its files can be written.
    #[test]
    fn the_session_has_a_window_and_its_files_are_written_and_said() {
        let mut host = Host::new(None);
        assert!(host.handle(open(folder())).result.is_ok());
        let view = host.handle(command("view.set_view", json!({ "function": "double", "view": "text", "split": "diagram" })));
        assert!(view.result.is_ok(), "{:?}", view.result);
        assert_eq!(view.seen.tabs, [("double".to_owned(), "text".to_owned(), Some("diagram".to_owned()), 0.5)]);
        let text = DOUBLE.replace("core.add(x, x)", "core.multiply(x, 2.0)");
        let written = host.handle(command("file.write", json!({ "path": "double.lcf", "text": text })));
        assert!(written.result.is_ok(), "{:?}", written.result);
        let files = written.files.unwrap();
        let lcf: Vec<&File> = files.written.iter().filter(|file| !file.path.starts_with(".labcraft/")).collect();
        assert_eq!(lcf, [&File { path: "double.lcf".to_owned(), bytes: text.into_bytes() }]);
        assert!(files.written.iter().all(|file| !file.path.starts_with(".labcraft/journal")), "not the journal");
        assert!(files.removed.is_empty());
        assert!(written.listing.is_some(), "the write checked the folder again");
        let renamed = host.handle(command("file.rename", json!({ "from": "double.lcf", "to": "twice.lcf" })));
        assert!(renamed.result.is_ok(), "{:?}", renamed.result);
        let files = renamed.files.unwrap();
        assert_eq!((files.written.len(), files.removed.as_slice()), (1, ["double.lcf".to_owned()].as_slice()));
        assert!(host.handle(command("view.set_standard_view", json!({ "on": true }))).files.is_none(), "nothing written");
    }

    #[test]
    fn the_listing_carries_the_diagnostics() {
        let broken = Arc::new(Folder {
            name: "f".to_owned(),
            files: vec![File { path: "broken.lcf".to_owned(), bytes: b"labcraft 1\n\nfn broken( -> () {}\n".to_vec() }],
            folders: Vec::new(),
        });
        let listing = Host::new(None).handle(open(broken)).listing.unwrap();
        assert!(listing.errors > 0);
        let problem = listing.problems.first().unwrap();
        assert!(problem.code.starts_with("LC") && problem.file == "broken.lcf" && problem.span.is_some(), "{problem:?}");
    }

    /// Scenario 8 of 0.10.0, point 3: the page reads nothing outside the project, and says what to do.
    #[cfg(target_arch = "wasm32")]
    #[test]
    fn a_library_outside_the_project_says_that_the_page_cannot_read_it() {
        let files = vec![
            File { path: "labcraft.toml".to_owned(), bytes: b"[dependencies]\nmeas = { path = \"../bench_a/meas\" }\n".to_vec() },
            File { path: "double.lcf".to_owned(), bytes: DOUBLE.as_bytes().to_vec() },
        ];
        let listing = Host::new(None).handle(open(Arc::new(Folder { name: "f".to_owned(), files, folders: Vec::new() }))).listing.unwrap();
        let problem = listing.problems.first().unwrap();
        assert_eq!((problem.code.as_str(), problem.file.as_str()), ("LC0109", "labcraft.toml"));
        assert!(problem.message.contains("web page") && problem.message.contains("copy the library into the project"), "{problem:?}");
    }

    /// What the walk of `engine` finds in a whole tree, and in what the page gives of it (`folder::plan`): the same.
    #[test]
    fn the_session_judges_what_the_page_gives_as_it_judges_the_whole_folder() {
        use labcraft_engine::walk::BOUNDS;
        let at = |levels: usize, name: &str| format!("{}{name}", "d/".repeat(levels));
        let function = |name: &str| DOUBLE.replace("double", name).into_bytes();
        let tree = [
            ("top.lcf", function("top")),
            ("notes.txt", b"not a program".to_vec()),
            (".git/hidden.lcf", function("hidden")),
            ("sub/.hidden_file.lcf", function("hidden_file")),
            ("sub/labcraft.toml", b"lisence = 1\n".to_vec()),
            (at(BOUNDS.levels - 1, "deep.lcf").as_str(), function("deep")),
            (at(BOUNDS.levels, "deeper.lcf").as_str(), function("deeper")),
            (at(BOUNDS.levels + 4, "deepest.lcf").as_str(), function("deepest")),
        ]
        .map(|(path, bytes)| File { path: path.to_owned(), bytes });
        let folders = vec!["empty".to_owned(), at(BOUNDS.levels + 6, "")];
        let whole = Folder { name: "f".to_owned(), files: tree.to_vec(), folders: folders.clone() };
        let paths: Vec<String> = tree.iter().map(|file| file.path.clone()).collect();
        let plan = crate::folder::plan(&paths, &folders);
        let given = Folder {
            name: "f".to_owned(),
            files: plan.read.iter().filter_map(|&index| tree.get(index).cloned()).collect(),
            folders: plan.folders.clone(),
        };
        assert!(given.files.len() < whole.files.len(), "{plan:?}");
        let listing = |folder: Folder| Host::new(None).handle(open(Arc::new(folder))).listing.unwrap();
        let (whole, given) = (listing(whole), listing(given));
        assert_eq!(given, whole);
        assert!(whole.problems.iter().any(|problem| problem.code == "LC0010"), "{:?}", whole.problems);
        assert!(whole.problems.iter().any(|problem| problem.code == "LC0110"), "its manifest: {:?}", whole.problems);
        // A function is named by its folders (cli.md 7): the deepest that is read, the hidden file, the top one.
        let names: Vec<&str> = whole.functions.iter().map(|listed| listed.function.rsplit('.').next().unwrap_or_default()).collect();
        assert_eq!(names, ["deep", "hidden_file", "top"]);
    }

    #[test]
    fn a_function_skipped_is_not_drawn() {
        let mut host = Host::new(None);
        let answer = host.handle(ToWorker::Open {
            folder: folder(),
            user_settings: String::new(),
            skipped: vec!["double".to_owned()],
            show: None,
            detached: Vec::new(),
        });
        assert!(answer.result.is_ok());
        assert_eq!(answer.seen.main.function.as_deref(), Some("double"));
        assert!(answer.drawings.is_empty());
    }

    #[test]
    fn a_download_before_a_folder_is_refused() {
        let answer = Host::new(None).handle(ToWorker::Download(Stamp::default()));
        assert_eq!(answer.result.map_err(|failure| failure.code), Err("command.not_enabled".to_owned()));
        assert_eq!(answer.zip, None);
    }

    /// The zip holds what the session holds: the files written, the store of the project and its `.gitignore`, the
    /// empty folders; not the journal. Read back by another reader, the `zip` crate.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_download_holds_the_files_of_the_session() {
        use std::io::Read as _;
        let given = Arc::new(Folder {
            name: "f".to_owned(),
            files: vec![File { path: "double.lcf".to_owned(), bytes: DOUBLE.as_bytes().to_vec() }],
            folders: vec!["empty".to_owned()],
        });
        let mut host = Host::new(None);
        assert!(host.handle(open(given)).result.is_ok());
        let text = DOUBLE.replace("core.add(x, x)", "core.mul(x, 2.0)");
        assert!(host.handle(command("file.write", json!({ "path": "double.lcf", "text": text }))).result.is_ok());
        let set = host.handle(command("settings.set", json!({ "key": "editor.drag_pans", "value": true, "scope": "project" })));
        assert!(set.result.is_ok(), "{:?}", set.result);
        let answer = host.handle(ToWorker::Download(Stamp { year: 2026, month: 11, day: 25, hour: 9, minute: 5, second: 0 }));
        assert!(answer.result.is_ok(), "{:?}", answer.result);
        assert!(answer.files.is_none(), "a download writes nothing");
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(answer.zip.unwrap())).unwrap();
        let names: Vec<String> = zip.file_names().map(|name| name.unwrap().into_owned()).collect();
        assert_eq!(names, [".labcraft/.gitignore", ".labcraft/config.toml", "double.lcf", "empty/"]);
        let mut read = |name: &str| {
            let mut bytes = String::new();
            zip.by_name(name).unwrap().read_to_string(&mut bytes).unwrap();
            bytes
        };
        assert_eq!(read("double.lcf"), text);
        assert!(read(".labcraft/config.toml").contains("drag_pans = true"));
        let modified = zip.by_name("double.lcf").unwrap().last_modified().unwrap();
        assert_eq!((modified.year(), modified.day(), modified.hour(), modified.minute()), (2026, 25, 9, 5));
    }

    /// The journal is a folder of the session: with nothing in it yet, it is no empty folder of the zip either; nor is
    /// `.labcraft`, which holds it. Nothing was edited.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_download_leaves_out_an_empty_journal() {
        let given = Arc::new(Folder {
            name: "f".to_owned(),
            files: vec![File { path: "double.lcf".to_owned(), bytes: DOUBLE.as_bytes().to_vec() }],
            folders: vec![JOURNAL.to_owned(), format!("{JOURNAL}/inside"), "empty".to_owned()],
        });
        let mut host = Host::new(None);
        assert!(host.handle(open(given)).result.is_ok());
        let answer = host.handle(ToWorker::Download(Stamp::default()));
        assert!(answer.result.is_ok(), "{:?}", answer.result);
        let zip = zip::ZipArchive::new(std::io::Cursor::new(answer.zip.unwrap())).unwrap();
        let names: Vec<String> = zip.file_names().map(|name| name.unwrap().into_owned()).collect();
        assert_eq!(names, ["double.lcf", "empty/"]);
    }
}
