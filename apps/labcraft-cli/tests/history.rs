//! The history of a session on the disk (commands.md 9.1, architecture 12.5), and the names of its folders: what
//! `Memory`, whose names are compared exactly, cannot show. Expected values are written by hand.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use labcraft_cli::disk::Disk;
use labcraft_engine::{Config, Session};
use labcraft_types::Limits;
use serde_json::{Value, json};

const GAIN: &str = "labcraft 1\n\nfn Gain(x: f64) -> (y: f64) {\n    y = x\n}\n";

/// A folder of its own under the temporary folder of the tests, empty.
fn folder(name: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join("history").join(name);
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    path.canonicalize().unwrap()
}

fn on<T: Send>(root: &Path, work: impl FnOnce(&mut Session) -> T + Send) -> T {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(labcraft_format::STACK_SIZE)
            .spawn_scoped(scope, || {
                let config = Config {
                    root: root.to_path_buf(),
                    lib_paths: Vec::new(),
                    limits: Limits::default(),
                    shipped: labcraft_cli::shipped(),
                    natives: Vec::new(),
                    clock: Arc::new(labcraft_engine::Still),
                    process: 0,
                };
                let mut session = Session::new(Arc::new(Disk), config, false).unwrap();
                work(&mut session)
            })
            .unwrap()
            .join()
            .unwrap()
    })
}

fn ok(session: &mut Session, id: &str, params: Value) -> Value {
    session.execute(id, &params).unwrap_or_else(|error| panic!("{id}: {}", error.to_json()))
}

/// The names in the folder, as the system writes them, but `.labcraft`, that of the journal.
fn names(root: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(root)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name != ".labcraft")
        .collect();
    names.sort();
    names
}

/// On a file system that compares names without their case (Windows, macOS), undo of `file.rename` of `Gain.lcf` to
/// `gain.lcf` gives `Gain.lcf` back, and redo `gain.lcf`. Elsewhere there is nothing to show.
#[test]
fn a_rename_of_the_case_alone_is_undone_and_redone() {
    let root = folder("case");
    fs::write(root.join("Gain.lcf"), GAIN).unwrap();
    if !root.join("gain.lcf").exists() {
        return;
    }
    on(&root, |session| {
        ok(session, "file.rename", json!({ "from": "Gain.lcf", "to": "gain.lcf" }));
        assert_eq!(names(&root), ["gain.lcf"]);
        ok(session, "history.undo", json!({}));
        assert_eq!(names(&root), ["Gain.lcf"]);
        ok(session, "history.redo", json!({}));
        assert_eq!(names(&root), ["gain.lcf"]);
        let listed = ok(session, "history.list", json!({}));
        assert!(listed["steps"].as_array().unwrap().iter().all(|step| step["author"] == "user"), "no external write: {listed}");
    });
    assert_eq!(fs::read_to_string(root.join("gain.lcf")).unwrap(), GAIN);
}

/// On a file system that compares names without their case, `TOOLS/time.lcf` is a file of the library `tools`, whose
/// `a.lcf` imports `time`: `function.create` refuses it with `name.taken` (R-1, commands.md 6.7) and writes nothing.
/// Elsewhere `TOOLS` is another folder, and there is nothing to show.
#[test]
fn a_folder_written_in_another_case_is_the_same_library() {
    let root = folder("library-case");
    fs::create_dir(root.join("tools")).unwrap();
    let waits = "labcraft 1\n\nuse time\n\nfn a(err: error = none) -> (err: error) {\n    err = time.wait(1 s, err: err)\n}\n";
    fs::write(root.join("tools").join("a.lcf"), waits).unwrap();
    if !root.join("TOOLS").exists() {
        return;
    }
    let refused = on(&root, |session| session.execute("function.create", &json!({ "path": "TOOLS/time.lcf" })).unwrap_err());
    assert_eq!((refused.code, refused.parameter.as_deref()), ("name.taken", Some("path")), "{}", refused.message);
    assert_eq!(names(&root.join("tools")), ["a.lcf"]);
}

/// Headless, with no watch of the files: a write by another program is a step at the next command, and undo gives the
/// bytes before it.
#[test]
fn a_write_by_another_program_is_a_step_on_the_disk() {
    let root = folder("outside");
    fs::write(root.join("Gain.lcf"), GAIN).unwrap();
    on(&root, |session| {
        ok(session, "history.list", json!({}));
        fs::write(root.join("Gain.lcf"), "outside").unwrap();
        let listed = ok(session, "history.list", json!({}));
        assert_eq!((listed["steps"][0]["author"].clone(), listed["steps"][0]["files"].clone()), (json!("external"), json!(["Gain.lcf"])));
        ok(session, "history.undo", json!({}));
    });
    assert_eq!(fs::read_to_string(root.join("Gain.lcf")).unwrap(), GAIN);
}

/// Every file under a folder with its bytes, by its path from it, but those of `.labcraft`.
fn held(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() && !path.ends_with(".labcraft") {
                folders.push(path);
            } else if path.is_file() {
                found.insert(path.strip_prefix(root).unwrap().to_path_buf(), fs::read(&path).unwrap());
            }
        }
    }
    found
}

/// A copy of `examples/`, which the tests may change.
fn examples(name: &str) -> PathBuf {
    let root = folder(name);
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("examples");
    for (file, bytes) in held(&from) {
        fs::create_dir_all(root.join(&file).parent().unwrap()).unwrap();
        fs::write(root.join(file), bytes).unwrap();
    }
    root
}

/// Each library of `examples/` renamed: the project still checks, undo gives every byte back, and so does the name before.
#[test]
fn each_library_of_the_examples_takes_another_name_and_back() {
    let root = examples("rename");
    let before = held(&root);
    let libraries: Vec<String> = names(&root).into_iter().filter(|name| root.join(name).is_dir()).collect();
    assert!(libraries.len() >= 7, "{libraries:?}");
    on(&root, |session| {
        for library in &libraries {
            let renamed = ok(session, "library.rename", json!({ "folder": library, "name": "another_name" }));
            assert_eq!(renamed["summary"]["errors"], 0, "{library}: {renamed}");
            assert!(!root.join(library).exists() && root.join("another_name").is_dir(), "{library}");
            ok(session, "history.undo", json!({}));
            assert!(held(&root) == before, "{library}: undo");
            ok(session, "history.redo", json!({}));
            ok(session, "library.rename", json!({ "folder": "another_name", "name": library }));
            assert!(held(&root) == before, "{library}: renamed back");
        }
    });
}

/// Each function and each type of `examples/` moved to a new library, with what must come too: the project still checks, undo gives
/// every byte back, and so does the way home. What cannot move leaves everything as it was, and `needs` says the truth.
#[test]
fn each_file_of_the_examples_moves_to_another_library_and_back() {
    let root = examples("move");
    let programs = |held: &BTreeMap<PathBuf, Vec<u8>>| -> Vec<String> {
        let files = held.keys().filter(|file| file.extension().is_some_and(|extension| extension == "lcf" || extension == "lct"));
        files.map(|file| file.to_string_lossy().replace('\\', "/")).collect()
    };
    let files = programs(&held(&root));
    let (mut moved, mut stuck) = (0, Vec::new());
    on(&root, |session| {
        ok(session, "library.create", json!({ "path": "another_library" }));
        let before = held(&root);
        for file in &files {
            let folder = file.rsplit_once('/').map_or(".", |(folder, _)| folder);
            let mut given = vec![file.clone()];
            let mut result = session.execute("library.move", &json!({ "files": given, "folder": "another_library" }));
            if let Err(error) = &result {
                assert!(held(&root) == before, "{file}: {}", error.message);
                let needs = error.needs.as_ref().map(|needs| needs.files.clone()).unwrap_or_default();
                if needs.is_empty() {
                    stuck.push(format!("{file}: {}: {}", error.code, error.message));
                    continue;
                }
                given.extend(needs);
                result = session.execute("library.move", &json!({ "files": given, "folder": "another_library" }));
            }
            let result = result.unwrap_or_else(|error| panic!("{given:?}: {}", error.message));
            assert_eq!((&result["summary"]["errors"], &result["summary"]["warnings"]), (&json!(0), &json!(0)), "{file}: {result}");
            let after = held(&root);
            ok(session, "history.undo", json!({}));
            assert!(held(&root) == before, "{file}: undo");
            ok(session, "history.redo", json!({}));
            assert!(held(&root) == after, "{file}: redo");
            ok(session, "library.move", json!({ "files": result["names"]["files"], "folder": folder }));
            assert!(held(&root) == before, "{file}: moved back");
            moved += 1;
        }
    });
    assert!(stuck.is_empty(), "{} moved; {stuck:#?}", moved);
}

/// The folder of a library made, renamed by its case alone, and taken back, as the disk shows it.
#[test]
fn the_folder_of_a_library_is_made_renamed_and_removed_on_the_disk() {
    let root = folder("library-folder");
    fs::write(root.join("Gain.lcf"), GAIN).unwrap();
    on(&root, |session| {
        ok(session, "library.create", json!({ "path": "bench/meas" }));
        ok(session, "library.rename", json!({ "folder": "bench/meas", "name": "Meas" }));
        assert_eq!(names(&root.join("bench")), ["Meas"]);
        ok(session, "history.undo", json!({}));
        assert_eq!(names(&root.join("bench")), ["meas"]);
        ok(session, "history.redo", json!({}));
        assert_eq!(names(&root.join("bench")), ["Meas"]);
        ok(session, "history.undo", json!({}));
        ok(session, "history.undo", json!({}));
        assert_eq!(names(&root), ["Gain.lcf"]);
        let listed = ok(session, "history.list", json!({}));
        assert!(listed["steps"].as_array().unwrap().iter().all(|step| step["author"] == "user"), "no external write: {listed}");
    });
}

/// A redo that the system refuses gives back nothing that was not lost: `gain.lcf`, which reaches `Gain.lcf` where names are compared
/// without their case, is no file left over.
#[cfg(windows)]
#[test]
fn a_redo_of_a_change_of_case_that_is_refused_keeps_the_file() {
    use std::os::windows::fs::OpenOptionsExt;
    let root = folder("case-held");
    fs::write(root.join("Gain.lcf"), GAIN).unwrap();
    on(&root, |session| {
        ok(session, "file.rename", json!({ "from": "Gain.lcf", "to": "gain.lcf" }));
        ok(session, "history.undo", json!({}));
        let open = fs::OpenOptions::new().read(true).share_mode(1).open(root.join("Gain.lcf")).unwrap();
        let refused = session.execute("history.redo", &json!({})).unwrap_err();
        assert_eq!(refused.code, "file.unwritable", "{}", refused.message);
        assert!(!refused.message.contains("could not be given back"), "{}", refused.message);
        drop(open);
        assert_eq!((names(&root), fs::read_to_string(root.join("Gain.lcf")).unwrap()), (vec!["Gain.lcf".to_owned()], GAIN.to_owned()));
        ok(session, "history.redo", json!({}));
        assert_eq!(names(&root), ["gain.lcf"]);
    });
}

/// A file that another program holds, on Windows: a rename of the library that must write it changes nothing.
#[cfg(windows)]
#[test]
fn a_file_held_by_another_program_stops_the_rename_and_nothing_changes() {
    use std::os::windows::fs::OpenOptionsExt;
    let root = examples("held");
    let before = held(&root);
    // A caller outside the folder, and a file inside it: the folder itself is then the one that is held.
    for file in ["run_step.lcf", "relays/apply.lcf"] {
        on(&root, |session| {
            ok(session, "library.check", json!({}));
            let open = fs::OpenOptions::new().read(true).share_mode(1).open(root.join(file)).unwrap();
            let refused = session.execute("library.rename", &json!({ "folder": "relays", "name": "switches" })).unwrap_err();
            assert_eq!(refused.code, "file.unwritable", "{}", refused.message);
            drop(open);
            assert!(held(&root) == before, "{file}");
            assert_eq!(ok(session, "history.list", json!({}))["steps"], json!([]), "{file}");
        });
    }
}
