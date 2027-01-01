//! The originals of a project followed on the disk, through the watchers and the thread of the session, without a window (commands.md 9.12;
//! scenario 6 of acceptance-0.10.0.md, points 4 and 6). What is kept from one opening to the next is in `crates/engine/src/linked/tests.rs`.

use std::path::Path;
use std::time::{Duration, Instant};

use labcraft::session::Handle;
use labcraft_ide::{Host, Snapshot};
use serde_json::{Value, json};

mod common;
use common::{Folder, spawn};

const HALF: &str = "labcraft 1\n\nfn half(x: f64) -> (y: f64) {\n    y = x\n}\n";
/// The same with another type, which is an error in `main`.
const WRONG: &str = "labcraft 1\n\nfn half(x: bool) -> (y: f64) {\n    y = 0.5\n}\n";
const MAIN: &str = "labcraft 1\n\nuse meas\n\nfn main(x: f64) -> (y: f64) {\n    y = meas.half(x)\n}\n";
const LINK: &str = "[dependencies]\nmeas = { path = \"../bench_a/meas\" }\n";
const MEAS: &str = "name = \"meas\"\nversion = \"1.2.0\"\n";

fn put(folder: &Folder, file: &str, text: &str) {
    let path = folder.0.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// `bench_b`, linked to `meas` of `bench_a` beside it.
fn benches() -> Folder {
    let folder = Folder::new(&[]);
    for (file, text) in
        [("bench_b/main.lcf", MAIN), ("bench_b/labcraft.toml", LINK), ("bench_a/meas/half.lcf", HALF), ("bench_a/meas/labcraft.toml", MEAS)]
    {
        put(&folder, file, text);
    }
    folder
}

/// The project open, its watchers settled.
fn open(folder: &Folder) -> Handle {
    let session = spawn(&folder.0.join("bench_b"), false, None);
    std::thread::sleep(Duration::from_millis(300));
    session
}

/// Waits for the check that gives this many errors, `what` having changed.
#[track_caller]
#[expect(clippy::disallowed_methods, reason = "a native test, never built for WASM, where the clock traps")]
fn errors(session: &Handle, count: u64, what: &str) -> Snapshot {
    let start = Instant::now();
    loop {
        let snapshot = session.snapshot();
        if snapshot.view.errors == count {
            return snapshot;
        }
        assert!(start.elapsed() < Duration::from_secs(20), "{what}: {} errors, not {count}", snapshot.view.errors);
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Renames a folder, which Windows refuses for a moment while a check reads in it.
fn rename(from: &Path, to: &Path) {
    for _ in 0..100 {
        if std::fs::rename(from, to).is_ok() {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    std::fs::rename(from, to).unwrap();
}

fn command(session: &Handle, id: &str, params: Value) {
    session.send(id, params).wait(Duration::from_secs(30)).unwrap().unwrap();
}

#[test]
fn a_change_in_the_original_is_checked_and_is_no_step() {
    let folder = benches();
    let session = open(&folder);
    assert_eq!(common::said(&errors(&session, 0, "opened")), "");
    put(&folder, "bench_a/meas/half.lcf", WRONG);
    errors(&session, 1, "a program file");
    put(&folder, "bench_a/meas/half.lcf", HALF);
    errors(&session, 0, "a program file, back");
    put(&folder, "bench_a/meas/labcraft.toml", &format!("{MEAS}private = [\"half\"]\n"));
    errors(&session, 1, "the manifest of the original alone");
    put(&folder, "bench_a/meas/labcraft.toml", MEAS);
    let snapshot = errors(&session, 0, "the manifest, back");
    assert!(snapshot.steps.is_empty(), "{:?}", snapshot.steps);
}

#[test]
fn an_original_that_goes_comes_back_or_is_replaced_is_followed() {
    let folder = benches();
    let (meas, away) = (folder.0.join("bench_a/meas"), folder.0.join("bench_a/away"));
    let session = open(&folder);
    errors(&session, 0, "opened");
    rename(&meas, &away);
    errors(&session, 1, "renamed: `LC0109`");
    rename(&away, &meas);
    errors(&session, 0, "back");
    // Another folder in its place at once: the one watched before is not the one that the path names.
    put(&folder, "bench_a/next/half.lcf", HALF);
    rename(&meas, &away);
    rename(&folder.0.join("bench_a/next"), &meas);
    std::thread::sleep(Duration::from_millis(500));
    errors(&session, 0, "replaced");
    put(&folder, "bench_a/meas/half.lcf", WRONG);
    errors(&session, 1, "a file of the folder that took its place");
    // The folders above go too: the look of every second sees them come back.
    std::fs::remove_dir_all(&meas).unwrap();
    std::fs::remove_dir_all(folder.0.join("bench_a")).unwrap();
    put(&folder, "bench_a/meas/half.lcf", HALF);
    errors(&session, 0, "made again, the folder above too");
}

#[test]
fn the_watch_follows_the_links_of_the_manifest() {
    let folder = benches();
    put(&folder, "other/meas/half.lcf", HALF);
    let session = open(&folder);
    errors(&session, 0, "opened");
    command(&session, "library.set_folder", json!({ "name": "meas", "from": "../other/meas" }));
    std::thread::sleep(Duration::from_millis(500));
    put(&folder, "other/meas/half.lcf", WRONG);
    errors(&session, 1, "the new folder");
    // The one left is not watched any more, once what came late is checked.
    std::thread::sleep(Duration::from_millis(500));
    let checks = session.snapshot().view.checks;
    put(&folder, "bench_a/meas/half.lcf", &HALF.replace("y = x", "y = 0.5"));
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(session.snapshot().view.checks, checks, "no check for a folder that the project does not use");
    // The manifest of the project written by another program: read again, and its link followed.
    put(&folder, "bench_b/labcraft.toml", LINK);
    errors(&session, 0, "the manifest of the project");
    put(&folder, "bench_a/meas/half.lcf", WRONG);
    errors(&session, 1, "the folder that it names");
}
