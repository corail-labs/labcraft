//! What the page and the worker of its session say to each other (`docs/architecture.md`, 12.9), in `postcard`: the
//! page sends the files it read and the commands of the window, their parameters as JSON, as any caller of `engine`
//! does; the worker says when it listens, names each function just before it draws it, and answers each message with
//! what the session publishes ([`Seen`]), the listing and the drawing when they are new ones, and the files that
//! changed, of which the page keeps a copy.

use std::sync::Arc;

use labcraft_diagram::Drawing;
use labcraft_engine::view::{LinkedLibrary, ListedLibrary, Opened};
use serde::{Deserialize, Serialize};

/// A folder as the page read it: its name, as the window shows it, its program files, and the folders that no file
/// makes (`folder::plan`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Folder {
    pub name: String,
    pub files: Vec<File>,
    /// From the folder, with `/`.
    pub folders: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct File {
    /// From the folder, with `/`.
    pub path: String,
    pub bytes: Vec<u8>,
}

/// From the page to the worker.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ToWorker {
    /// Opens a folder in a new session, with the preference of the window. `skipped`: the functions whose drawing
    /// trapped a worker before, which this one never draws. `show`: the function to show once it is open, the one shown
    /// before a restart. `detached`: the functions in a window of their own before a restart, which have it again.
    /// `user_settings`: the keys of the store of the user (commands.md 9.7), as a JSON object.
    Open { folder: Arc<Folder>, user_settings: String, skipped: Vec<String>, show: Option<String>, detached: Vec<String> },
    /// The keys of the store of the user, as a JSON object, for a session that does not hold them.
    UserSettings(String),
    /// A command of the session (`docs/commands.md`), its parameters as JSON; `request` names its answer.
    Command { request: u64, id: String, params: String },
    /// The zoom of the canvas of the window that shows the function, which `view.get_state` returns: no command.
    Zoom(String, f32),
    /// The files of the session as a zip (`Download`, ide.md 12), each changed at the time the page gives, its local
    /// time: [`Answer::zip`].
    Download(crate::archive::Stamp),
    /// Traps the worker, as a bug would: what the smoke test of the page restarts from.
    Trap,
}

/// From the worker to the page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum FromWorker {
    /// It listens: what the page sent before was lost.
    Ready,
    /// It is about to draw this function: if it traps now, the drawing did.
    Drawing(String),
    /// The files that the message in flight changed, said before the session draws again after them: a trap of that
    /// drawing does not lose them.
    Files(Changed),
    /// The answer to a message.
    Answer(Box<Answer>),
    /// The folder that a zip holds and what the page must say of it, or why it does not open ([`unzip::open`](crate::unzip::open)),
    /// in English: the answer to a zip, which the page sends as the `File` of the browser.
    Unpacked(Result<(Folder, Option<String>), String>),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Answer {
    /// The [`ToWorker::Command`] answered; none for the other messages.
    pub request: Option<u64>,
    /// What the command returned, as JSON, or why it failed.
    pub result: Result<String, Failure>,
    pub seen: Seen,
    /// The functions and the diagnostics, when they are not those the worker sent last: they change with a check, not
    /// with a click.
    pub listing: Option<Listing>,
    /// The drawing of the function of each window, by its function, when it is not the one the worker sent last.
    pub drawings: Vec<(String, Arc<Drawing>)>,
    /// The files that the message changed, when it changed any.
    pub files: Option<Changed>,
    /// The zip that [`ToWorker::Download`] asked for, when it could be written; `result` says why not.
    pub zip: Option<Vec<u8>>,
}

impl Answer {
    /// A message that could not be taken: it answers no command, and changes nothing.
    pub fn failed(code: &str, message: String) -> Answer {
        Answer {
            request: None,
            result: Err(Failure { code: code.to_owned(), message }),
            seen: Seen::default(),
            listing: None,
            drawings: Vec::new(),
            files: None,
            zip: None,
        }
    }
}

/// A command that failed (`docs/commands.md`, 3).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Failure {
    pub code: String,
    pub message: String,
}

/// What the window shows of the session: `engine::view::Published`, without the drawing and the [`Listing`]. No trace
/// and no values: a run needs threads, which the WASM build does not have (D-22).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Seen {
    /// The generation of the publication of the session: what the page counts as a change.
    pub generation: u64,
    /// The checks of the folder that the session made: what the window reads the files again on.
    pub checks: u64,
    pub folder: Option<String>,
    /// What the window of the project shows, and each detached window (ide.md 9).
    pub main: SeenWindow,
    pub detached: Vec<SeenWindow>,
    /// The tabs of the window of the project: a function, or a type by its file.
    pub opened: Vec<Opened>,
    pub standard_everywhere: bool,
    /// `view.constant_names` (visual notation 2.7).
    #[serde(default)]
    pub constant_names: bool,
    /// The settings of the session (`engine::settings::Stores`), as JSON: `{ "user", "project", "given", "unread" }`.
    pub settings: String,
    /// The view of each tab whose view is not the diagram alone: the function, its view, the second view of a split, and
    /// the share of the tab given to the first view of the split (ide.md 3).
    pub tabs: Vec<(String, String, Option<String>, f64)>,
    /// The view chosen for the tab of each type and of each library open: its file and its view (`type`, `page` or `text`).
    #[serde(default)]
    pub file_views: Vec<(String, String)>,
    pub preview: Option<Opened>,
    /// Where Back and Forward go (ide.md 3).
    #[serde(default)]
    pub jumps: labcraft_engine::view::jumps::Jumps,
    /// The operator window, when it is open (ide.md 9): on the page, a floating panel, with `Run` greyed.
    pub operator: Option<SeenOperator>,
    /// The functions of the shipped libraries that a tab asked for, read only (ide.md 4): few, so sent with each answer.
    #[serde(default)]
    pub shipped: Vec<Listed>,
    /// Their types, by name and file, and whether the check read them.
    #[serde(default)]
    pub shipped_types: Vec<(String, String, bool)>,
}

/// The operator window: `engine::view::Operator`, its panel at its starting values.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeenOperator {
    pub function: String,
    pub opened: u64,
    /// Given only with a new `generation`, as a drawing goes only when it changes: else the page keeps the panel it has.
    pub panel: Option<Vec<labcraft_diagram::panel::Element>>,
    /// Whether `panel` is given.
    pub with_panel: bool,
    pub generation: u64,
    pub renamed: Vec<(String, String)>,
    pub raised: u64,
}

/// What one window shows: `engine::view::Shown`, without the drawing, the trace and the values.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeenWindow {
    pub function: Option<String>,
    /// The file of the type it shows, when it shows one.
    pub type_file: Option<String>,
    /// The manifest of the library it shows, when it shows one.
    #[serde(default)]
    pub library: Option<String>,
    pub glide: bool,
    pub kept: bool,
    /// The arm shown of each structure in tabs, by its key.
    pub arms: Vec<(String, usize)>,
    /// The selection: the function, its nodes, wires (with the arm of a `yield`), terminals and panel elements.
    pub selection: (String, Vec<String>, Vec<labcraft_types::WireName>, Vec<String>, Vec<String>),
}

/// The functions of the folder and its diagnostics, from one report.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listing {
    pub functions: Vec<Listed>,
    /// The types of the folder, by name and file, and whether the check read them.
    #[serde(default)]
    pub types: Vec<(String, String, bool)>,
    /// The libraries of the folder that have a page.
    #[serde(default)]
    pub libraries: Vec<ListedLibrary>,
    /// Those of its `dependencies`, which the page does not find.
    #[serde(default)]
    pub linked: Vec<LinkedLibrary>,
    pub problems: Vec<Problem>,
    pub errors: u64,
    pub warnings: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listed {
    pub function: String,
    pub file: String,
    pub drawable: bool,
    pub errors: u64,
    pub warnings: u64,
    /// The default of each input that has one, by its name.
    pub defaults: Vec<(String, String)>,
    /// The input that the body reads as what it is not, and whether it is an element.
    pub misread: Option<(String, bool)>,
}

/// A diagnostic, as `Problems` shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Problem {
    /// `LC0001`.
    pub code: String,
    pub message: String,
    pub file: String,
    /// Its start and end, as lines and columns.
    pub span: Option<[u32; 4]>,
    pub function: Option<String>,
}

/// The files that changed since the worker last said: their new bytes, and those that are gone.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Changed {
    pub written: Vec<File>,
    /// From the folder, with `/`.
    pub removed: Vec<String>,
}

impl Folder {
    /// The folder with the changes the worker said: what a new worker opens after a trap.
    pub fn changed(&mut self, changed: Changed) {
        self.files.retain(|file| !changed.removed.contains(&file.path) && !changed.written.iter().any(|written| written.path == file.path));
        self.files.extend(changed.written);
        self.files.sort_by(|a, b| a.path.cmp(&b.path));
    }
}

/// A message in `postcard`.
pub fn encode<T: Serialize>(message: &T) -> Result<Vec<u8>, String> {
    postcard::to_allocvec(message).map_err(|error| format!("a message of the window could not be written: {error}"))
}

/// A message from `postcard`, and nothing after it.
pub fn decode<'a, T: Deserialize<'a>>(bytes: &'a [u8]) -> Result<T, String> {
    match postcard::take_from_bytes(bytes) {
        Ok((message, [])) => Ok(message),
        Ok((_, rest)) => Err(format!("a message of the window has {} bytes too many", rest.len())),
        Err(error) => Err(format!("a message of the window could not be read: {error}")),
    }
}

#[cfg(test)]
mod tests {
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    use super::*;

    #[test]
    fn a_message_is_read_whole_or_not_at_all() {
        let message = ToWorker::Command { request: 7, id: "view.show_function".to_owned(), params: "{}".to_owned() };
        let mut bytes = encode(&message).unwrap();
        assert_eq!(decode::<ToWorker>(&bytes), Ok(message));
        assert!(decode::<ToWorker>(bytes.get(..bytes.len() - 1).unwrap()).is_err());
        bytes.push(0);
        assert!(decode::<ToWorker>(&bytes).unwrap_err().contains("1 bytes too many"));
    }

    /// The value of a panel element is JSON, which `postcard` cannot read back by itself: it goes as its text, and comes back
    /// the same, a chart with its history and a number with a unit.
    #[test]
    fn a_panel_element_with_its_value_reads_back_the_same() {
        use labcraft_diagram::panel::Element;
        use labcraft_types::panel::{Rect, Size};
        let element = |value: Option<serde_json::Value>, text: Option<&str>| Element {
            name: "limit".to_owned(),
            kind: "numeric".to_owned(),
            control: true,
            arguments: vec![("format".to_owned(), ".1 kV".to_owned())],
            place: Rect { x: 0, y: 8, size: Size { width: 144, height: 48 } },
            value,
            text: text.map(str::to_owned),
            unit: Some("kV".to_owned()),
            variants: Arc::from(["Mode.Fast".to_owned()]),
            kinds: Arc::from(["numeric".to_owned(), "chart".to_owned()]),
            ty: None,
            shows: false,
            heard: false,
            terminal: vec![labcraft_diagram::Shape::Circle { x: -300, y: 0, radius: 300, paint: labcraft_diagram::Paint::fill("wire.data") }],
            fixed: true,
        };
        for element in [
            element(Some(serde_json::json!("230.0 V")), Some("0.2 kV")),
            element(Some(serde_json::json!([0.0, 1.5, [1, 2]])), None),
            element(Some(serde_json::json!({ "category": "io", "code": 3 })), None),
            element(None, None),
        ] {
            let bytes = encode(&element).unwrap();
            assert_eq!(decode::<Element>(&bytes), Ok(element));
        }
    }

    #[test]
    fn a_folder_takes_the_changes_of_the_worker() {
        let file = |path: &str, text: &str| File { path: path.to_owned(), bytes: text.as_bytes().to_vec() };
        let mut folder = Folder { name: "f".to_owned(), files: vec![file("a.lcf", "a"), file("b.lcf", "b")], folders: Vec::new() };
        folder.changed(Changed { written: vec![file("c.lcf", "c"), file("a.lcf", "a2")], removed: vec!["b.lcf".to_owned()] });
        assert_eq!(folder.files, [file("a.lcf", "a2"), file("c.lcf", "c")]);
    }
}
