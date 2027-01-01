//! The originals of a project (commands.md 9.12; scenario 6 of acceptance-0.10.0.md, points 4 and 6), on a memory. The folders are watched on the
//! disk in `apps/labcraft/tests/linked.rs`.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use super::*;
use crate::{Config, Memory, Shipped, Still};

const HALF: &str = "labcraft 1\n\nfn half(x: f64) -> (y: f64) {\n    y = x\n}\n";
const MEAS: &str = "name = \"meas\"\nversion = \"1.2.0\"\n";
const MAIN: &str = "labcraft 1\n\nuse meas\n\nfn main(x: f64) -> (y: f64) {\n    y = meas.half(x)\n}\n";
const LINK: &str = "[dependencies]\nmeas = { path = \"../bench_a/meas\" }\n";
const HELD: &str = "/p/.labcraft/libraries.toml";

/// [`HALF`] under another name.
fn named(name: &str) -> String {
    HALF.replace("half", name)
}

/// `bench_b` in `/p`, linked to `meas` of `bench_a`.
fn bench() -> Arc<Memory> {
    let memory = Arc::new(Memory::new());
    for (path, text) in [("/p/main.lcf", MAIN), ("/p/labcraft.toml", LINK), ("/bench_a/meas/half.lcf", HALF), ("/bench_a/meas/labcraft.toml", MEAS)] {
        memory.put(path, text);
    }
    memory
}

/// A session that a window shows, its project not open yet.
fn window(memory: &Arc<Memory>) -> Session {
    let config = Config {
        root: PathBuf::from("/p"),
        lib_paths: Vec::new(),
        limits: labcraft_types::Limits::default(),
        shipped: Shipped::default(),
        natives: Vec::new(),
        clock: Arc::new(Still),
        process: 0,
    };
    let ws: Arc<dyn Workspace> = memory.clone();
    let mut session = Session::new(ws, config, false).unwrap();
    session.with_window();
    session
}

fn open(session: &mut Session) -> Value {
    session.execute("view.open", &json!({ "folder": "." })).unwrap()
}

/// The project opened by a new window: the libraries it says changed, `null` for none.
fn opened(memory: &Arc<Memory>) -> Value {
    open(&mut window(memory))["changed_libraries"].clone()
}

/// Scenario 6, point 6.
#[test]
fn a_library_changed_while_the_project_was_closed_is_said_once() {
    let memory = bench();
    assert_eq!(opened(&memory), Value::Null, "the first opening says nothing");
    // The SHA-256 of `<sha256 of the file>  <linked>/meas/<file>` for each file, a line each: worked out with Python's `hashlib`.
    let held = String::from_utf8(memory.get(HELD).unwrap()).unwrap();
    assert_eq!(held, format!("{COMMENT}[libraries]\nmeas = \"sha256:23d65d09b3d12f3407f9fa01bd71e1ef48acb24f4420fc97fa6e53739ca7ba80\"\n"));
    assert_eq!(memory.get("/p/.labcraft/.gitignore").as_deref(), Some(crate::runs::LABCRAFT_GITIGNORE), "git does not see it");
    assert_eq!(opened(&memory), Value::Null, "nothing changed");
    for (file, text) in
        [("half.lcf", HALF.replace("y = x", "y = 0.5")), ("labcraft.toml", MEAS.replace("1.2.0", "1.3.0")), ("more.lcf", named("more"))]
    {
        memory.put(format!("/bench_a/meas/{file}"), text);
        assert_eq!(opened(&memory), json!(["meas"]), "{file}");
        assert_eq!(opened(&memory), Value::Null, "{file}: said once");
    }
    memory.put("/bench_a/meas/README.md", "# meas\n");
    assert_eq!(opened(&memory), Value::Null, "no check reads it");
}

/// A sub-library is read once something uses it: using it is no change of the library, a change in it is one.
#[test]
fn a_change_in_a_sub_library_that_is_used_names_the_library() {
    let memory = bench();
    memory.put("/bench_a/meas/raw/twice.lcf", named("twice"));
    opened(&memory);
    memory.put("/p/more.lcf", MAIN.replace("fn main", "fn more").replace("use meas", "use meas.raw").replace("meas.half", "meas.raw.twice"));
    assert_eq!(opened(&memory), Value::Null);
    memory.put("/bench_a/meas/raw/twice.lcf", named("twice").replace("y = x", "y = 0.5"));
    assert_eq!(opened(&memory), json!(["meas"]));
    assert_eq!(opened(&memory), Value::Null);
}

/// Scenario 6, point 4: seen at once, and no step of the history of the project.
#[test]
fn a_change_seen_while_the_project_is_open_is_not_said_later() {
    let memory = bench();
    let mut session = window(&memory);
    open(&mut session);
    memory.put("/bench_a/meas/half.lcf", HALF.replace("x: f64", "x: bool").replace("y = x", "y = 0.5"));
    session.files_changed();
    assert!(session.view().errors > 0, "`half` takes another type");
    memory.put("/bench_a/meas/half.lcf", HALF);
    memory.put("/bench_a/meas/more.lcf", named("more"));
    session.files_changed();
    assert_eq!(session.view().errors, 0);
    assert_eq!(session.steps_done().count(), 0);
    assert_eq!(opened(&memory), Value::Null);
}

#[test]
fn a_file_that_does_not_read_or_cannot_be_written_says_nothing() {
    let memory = bench();
    opened(&memory);
    for text in ["[libraries", "libraries = 3\n", "[libraries]\nmeas = 3\n", ""] {
        memory.put(HELD, text);
        memory.put("/bench_a/meas/half.lcf", format!("{HALF}# {}\n", text.len()));
        assert_eq!(opened(&memory), Value::Null, "{text:?}: as the first opening");
        assert!(String::from_utf8(memory.get(HELD).unwrap()).unwrap().contains("meas = \"sha256:"), "{text:?}: written again");
    }
    memory.put("/bench_a/meas/half.lcf", HALF.replace("y = x", "y = 0.5"));
    memory.set_read_only(HELD, true);
    let before = memory.get(HELD);
    assert_eq!(opened(&memory), json!(["meas"]));
    assert_eq!(memory.get(HELD), before, "left as it is");
    // Out of the project through a link: neither read nor written.
    let memory = bench();
    memory.put_folder("/away");
    memory.put_link("/p/.labcraft", "/away");
    assert_eq!(opened(&memory), Value::Null);
    assert_eq!(memory.get("/away/libraries.toml"), None);
}

/// A library that is not there, a file of it that does not read, a manifest that does not read now: each is still known after.
#[test]
fn a_library_that_comes_back_is_still_known() {
    let memory = bench();
    opened(&memory);
    let changed = HALF.replace("y = x", "y = 0.5");
    memory.put("/p/labcraft.toml", LINK.replace("bench_a", "bench_z"));
    assert_eq!(opened(&memory), Value::Null, "`LC0109` says it");
    memory.put("/p/labcraft.toml", "[dependencies\n");
    assert_eq!(opened(&memory), Value::Null);
    // An entry that is wrong beside one that reads.
    memory.put("/dsp/fir.lcf", named("fir"));
    let dsp = "dsp = { path = \"../dsp\" }\n";
    memory.put("/p/labcraft.toml", format!("[dependencies]\nmeas = {{ path = 3 }}\n{dsp}"));
    assert_eq!(opened(&memory), Value::Null);
    memory.put("/p/labcraft.toml", format!("{LINK}{dsp}"));
    memory.put("/bench_a/meas/half.lcf", changed.as_str());
    assert_eq!(opened(&memory), json!(["meas"]));
}

/// A library of `dependencies` of another is one too, under its own name; one that no entry names any more is forgotten.
#[test]
fn a_library_that_another_brings_is_named_itself() {
    let memory = bench();
    memory.put("/bench_a/meas/labcraft.toml", format!("{MEAS}\n[dependencies]\ndsp = {{ path = \"../../dsp\" }}\n"));
    memory.put("/dsp/fir.lcf", named("fir"));
    opened(&memory);
    memory.put("/dsp/fir.lcf", named("fir").replace("y = x", "y = 0.5"));
    assert_eq!(opened(&memory), json!(["dsp"]));
    memory.put("/bench_a/meas/labcraft.toml", MEAS);
    assert_eq!(opened(&memory), json!(["meas"]));
    assert!(!String::from_utf8(memory.get(HELD).unwrap()).unwrap().contains("dsp"));
}

/// What an agent or the command line reads, the user has not seen; a library of the project shown alone is not the project.
#[test]
fn only_a_window_on_the_root_keeps_what_the_libraries_held() {
    let memory = bench();
    let mut session = window(&memory);
    session.has_window = false;
    open(&mut session);
    assert_eq!(memory.get(HELD), None);
    memory.put("/p/sub/g.lcf", named("g"));
    session.has_window = true;
    session.execute("view.open", &json!({ "folder": "sub" })).unwrap();
    assert_eq!(memory.get(HELD), None);
    // A path that leads into the project, as on the web page, which downloads `.labcraft`.
    memory.put("/p/libs/meas/half.lcf", HALF);
    memory.put("/p/labcraft.toml", "[dependencies]\nmeas = { path = \"libs/meas\" }\n");
    opened(&memory);
    assert_eq!(memory.get(HELD), None);
}

/// What the app is told, in order: `+` a folder there, `-` one that is not, `=` those to keep.
#[derive(Clone, Default)]
struct Told(Arc<Mutex<Vec<String>>>);

impl Told {
    fn say(&self, line: String) {
        self.0.lock().unwrap().push(line.replace('\\', "/"));
    }

    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

impl Follow for Told {
    fn reads(&self, folder: &Path, there: bool) {
        self.say(format!("{}{}", if there { '+' } else { '-' }, folder.display()));
    }

    fn keeps(&self, folders: &BTreeSet<PathBuf>) {
        let folders: Vec<String> = folders.iter().map(|folder| folder.display().to_string()).collect();
        self.say(format!("={}", folders.join(" ")));
    }
}

#[test]
fn the_app_is_told_every_folder_to_watch_and_follows_the_links() {
    let memory = bench();
    memory.put("/bench_a/meas/labcraft.toml", format!("{MEAS}\n[dependencies]\ndsp = {{ path = \"../../dsp\" }}\n"));
    let mut session = window(&memory);
    let told = Told::default();
    session.follow_linked(Box::new(told.clone()));
    open(&mut session);
    assert_eq!(told.take(), ["+/bench_a/meas", "-/dsp", "=/bench_a/meas /dsp"], "one that is not there can come back");
    memory.put("/dsp/fir.lcf", named("fir"));
    session.files_changed();
    assert_eq!(told.take(), ["+/bench_a/meas", "+/dsp", "=/bench_a/meas /dsp"]);
    session.execute("library.unlink", &json!({ "name": "meas" })).unwrap();
    session.files_changed();
    assert_eq!(told.take(), ["="]);
    session.execute("history.undo", &json!({})).unwrap();
    session.files_changed();
    assert_eq!(told.take(), ["+/bench_a/meas", "+/dsp", "=/bench_a/meas /dsp"]);
}
