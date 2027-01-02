//! The files of a library of another folder, which the project reads as `<linked>/meas/…` and never writes (commands.md 9.12; scenario 6 of
//! acceptance-0.10.0.md, points 3 to 5): `file.read`, `view.show_function`, `view.show_file` and `functions.list`. The library is that of
//! `linking.rs`, whose `to_volts` is private.

use super::library::refused_with;
use super::linking::{CHECK_SUPPLY, LINK, READ_VOLTS, TWICE, WITHIN, bench_b, caller, chain, leaf, outside};
use super::members::project;
use super::*;
use crate::view::Opened;

fn linked() -> (Session, Arc<Memory>) {
    bench_b(&[("labcraft.toml", LINK)])
}

/// The names that `functions.list` gives with a file of a library of another folder, each with its file.
fn listed(session: &mut Session) -> Vec<(String, String)> {
    let listed = ok(session, "functions.list", json!({}));
    let entries = listed["entries"].as_array().unwrap().iter();
    let of_linked = entries.filter_map(|entry| Some((entry["name"].as_str()?.to_owned(), entry["file"].as_str()?.to_owned())));
    of_linked.filter(|(_, file)| file.starts_with("<linked>/")).collect()
}

fn named(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs.iter().map(|(name, file)| ((*name).to_owned(), (*file).to_owned())).collect()
}

#[test]
fn a_file_of_a_linked_library_is_read_under_its_name_by_an_agent_too() {
    let (mut session, memory) = linked();
    let there = outside(&memory);
    let agent = Author::Agent("claude".to_owned());
    for author in [&Author::User, &agent] {
        for (file, held) in [("read_volts.lcf", READ_VOLTS), ("within.lcf", WITHIN), ("raw/twice.lcf", TWICE), ("sim/empty.toml", "")] {
            let path = format!("<linked>/meas/{file}");
            let read = session.execute_as(author, "file.read", &json!({ "path": path })).unwrap_or_else(|error| panic!("{error:?}"));
            assert_eq!((&read["file"], &read["text"]), (&json!(path), &json!(held)));
        }
    }
    for (path, code) in [
        ("<linked>/meas/none.lcf", "path.not_found"),
        ("<linked>/other/f.lcf", "path.not_found"),
        ("<linked>/meas", "path.invalid"),
        ("<linked>/meas/", "path.invalid"),
        ("<linked>/meas/raw", "path.invalid"),
        ("<linked>/meas/../other.lcf", "path.invalid"),
        ("<linked>/meas/./within.lcf", "path.invalid"),
        ("<linked>/meas/README.md", "path.invalid"),
        ("<linked>/meas/nul.lcf", "path.invalid"),
        ("<linked>/meas/labcraft.toml", "path.outside_project"),
        ("<linked>/meas/.hidden.toml", "path.outside_project"),
        ("<linked>/meas/.git/f.lcf", "path.outside_project"),
        // A link that leads out of the library.
        ("<linked>/meas/linked.lcf", "path.outside_project"),
        // It reads, and is no simulation file.
        ("<linked>/meas/sim/notes.toml", "file.not_simulation"),
    ] {
        refused_with(&mut session, &memory, "file.read", json!({ "path": path }), code);
    }
    // The link gone, so is the way in.
    ok(&mut session, "library.unlink", json!({ "name": "meas" }));
    refused_with(&mut session, &memory, "file.read", json!({ "path": "<linked>/meas/within.lcf" }), "path.not_found");
    assert_eq!(outside(&memory), there);
}

/// Point 3: every command that writes refuses such a file.
#[test]
fn no_command_writes_a_file_of_a_linked_library() {
    let (mut session, memory) = linked();
    let there = outside(&memory);
    let file = "<linked>/meas/within.lcf";
    for (id, params) in [
        ("file.write", json!({ "path": file, "text": TWICE })),
        ("file.write", json!({ "path": "<linked>/meas/more.lcf", "text": TWICE })),
        ("file.rename", json!({ "from": file, "to": "within.lcf" })),
        ("file.rename", json!({ "from": "check_supply.lcf", "to": file })),
        ("file.delete", json!({ "path": file })),
        ("file.format", json!({ "path": file })),
        ("node.add", json!({ "file": file, "call": "core.abs" })),
        ("node.delete", json!({ "file": file, "nodes": ["y"] })),
        ("function.rename", json!({ "file": file, "name": "inside" })),
        ("library.set_manifest", json!({ "folder": "<linked>/meas", "version": "2.0.0" })),
        ("library.set_private", json!({ "folder": "<linked>/meas", "name": "within", "private": true })),
        ("library.rename", json!({ "folder": "<linked>/meas", "name": "volts" })),
        ("library.move", json!({ "files": [file], "folder": "." })),
    ] {
        refused_with(&mut session, &memory, id, params, "path.outside_project");
    }
    assert_eq!(outside(&memory), there);
}

#[test]
fn a_function_and_a_type_of_a_linked_library_open_read_only() {
    let (mut session, memory) = linked();
    memory.put("/bench_a/meas/Range.lct", "labcraft 1\n\ntype Range = enum { Low, High }\n");
    session.with_window();
    ok(&mut session, "view.open", json!({ "folder": "." }));
    let (errors, there) = (session.view().errors, outside(&memory));
    let entry = ok(&mut session, "view.show_function", json!({ "function": "meas.read_volts" }));
    assert_eq!((&entry["function"], &entry["file"]), (&json!("meas.read_volts"), &json!("<linked>/meas/read_volts.lcf")));
    assert_eq!(entry["drawn"], json!(true), "{entry}");
    assert!(session.view().is_shipped("meas.read_volts"), "read only");
    assert!(session.view().main.drawing.is_some());
    // By its file, its type, and a function of its sub-library, which the project does not use.
    assert_eq!(ok(&mut session, "view.show_file", json!({ "file": "<linked>/meas/within.lcf" }))["function"], "meas.within");
    let range = "<linked>/meas/Range.lct";
    assert_eq!(ok(&mut session, "view.show_file", json!({ "file": range })), json!({ "type": "meas.Range", "file": range }));
    let entry = ok(&mut session, "view.show_function", json!({ "function": "meas.raw.twice" }));
    assert_eq!((&entry["file"], &entry["drawn"]), (&json!("<linked>/meas/raw/twice.lcf"), &json!(true)));
    // What its canvas asks.
    let node = json!({ "function": "meas.read_volts", "nodes": ["twice"] });
    ok(&mut session, "view.show_function", json!({ "function": "meas.read_volts" }));
    assert_eq!(ok(&mut session, "view.select", node), json!({ "selected": 1 }));
    let copied = ok(&mut session, "fragment.copy", json!({ "file": "<linked>/meas/read_volts.lcf", "nodes": ["volts"] }));
    assert!(copied["text"].as_str().unwrap().contains("meas.to_volts("), "what the library declares is named by it elsewhere: {copied}");
    assert_eq!(error_code(&mut session, "view.operator_window", json!({ "function": "meas.within" })), "params.invalid");
    for name in ["meas.none", "other.f", "meas.raw"] {
        assert_eq!(error_code(&mut session, "view.show_function", json!({ "function": name })), "params.invalid", "{name}");
    }
    assert_eq!(session.view().errors, errors);
    assert_eq!(outside(&memory), there);
}

fn error_code(session: &mut Session, id: &str, params: Value) -> &'static str {
    refused(session, &Author::User, id, params).code
}

/// Points 4 and 5: a change in the original is shown, and a library that goes away takes its tabs.
#[test]
fn a_function_shown_follows_its_original() {
    let (mut session, memory) = linked();
    session.with_window();
    ok(&mut session, "view.open", json!({ "folder": "." }));
    ok(&mut session, "view.show_function", json!({ "function": "meas.within" }));
    let first = session.view().main.drawing.clone().unwrap();
    // A change of the project draws it again from the same check.
    memory.put("/p/more.lcf", leaf("more"));
    session.files_changed();
    assert!(session.view().is_shipped("meas.within"));
    memory.put("/bench_a/meas/within.lcf", "labcraft 1\n\nfn within(x: f64) -> (y: f64) {\n    half = core.mul(x, 0.5)\n    y = half\n}\n");
    session.files_changed();
    let now = session.view().main.drawing.clone().unwrap();
    assert!(now.placed.len() > first.placed.len(), "the function has one more node");
    // One whose value is defined twice (`LC2012`) is not drawn (cli.md 7.1): its last drawing stays.
    memory.put("/bench_a/meas/within.lcf", "labcraft 1\n\nfn within(x: f64) -> (y: f64) {\n    y = x\n    x = 1.0\n}\n");
    session.files_changed();
    let view = session.view();
    let of_it = view.shipped.iter().find(|listed| listed.function == "meas.within").unwrap();
    assert_eq!((of_it.drawable, of_it.errors, view.main.kept), (false, 1, true));
    // One that does not read either, as while it is being written.
    memory.put("/bench_a/meas/within.lcf", "labcraft 1\n\nfn within(");
    session.files_changed();
    let view = session.view();
    assert_eq!((view.main.function.as_deref(), view.main.kept), (Some("meas.within"), true));
    ok(&mut session, "library.unlink", json!({ "name": "meas" }));
    session.files_changed();
    assert!(!session.view().opened.contains(&Opened::Function("meas.within".to_owned())));
    assert!(session.view().shipped.is_empty());
}

/// A library that holds the project itself: what it offers is not the project over again.
#[test]
fn a_library_that_holds_the_project_offers_what_is_its_own() {
    let memory = Arc::new(Memory::new());
    memory.put("/all/near.lcf", leaf("near"));
    memory.put("/all/bench/main.lcf", caller("main", "all", "near"));
    memory.put("/all/bench/labcraft.toml", "[dependencies]\nall = { path = \"..\" }\n");
    let ws: Arc<dyn Workspace> = memory.clone();
    let config = Config { root: PathBuf::from("/all/bench"), ..config(Vec::new()) };
    let mut session = Session::new(ws, config, false).unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(listed(&mut session), named(&[("all.near", "<linked>/all/near.lcf")]));
}

#[test]
fn functions_list_gives_what_a_linked_library_offers() {
    let (mut session, memory) = linked();
    // The private one is the last.
    let all = [
        ("meas.raw.twice", "<linked>/meas/raw/twice.lcf"),
        ("meas.read_volts", "<linked>/meas/read_volts.lcf"),
        ("meas.within", "<linked>/meas/within.lcf"),
        ("meas.to_volts", "<linked>/meas/to_volts.lcf"),
    ];
    assert_eq!(listed(&mut session), named(&all));
    let listed_all = ok(&mut session, "functions.list", json!({ "library": "meas" }));
    let private = listed_all["entries"].as_array().unwrap().iter().filter(|entry| entry["private"] == true);
    assert_eq!(private.map(|entry| &entry["name"]).collect::<Vec<_>>(), [&json!("meas.to_volts")]);
    let only = ok(&mut session, "functions.list", json!({ "library": "meas", "filter": "within" }));
    assert_eq!(only["entries"][0]["signature"], "fn meas.within(x: f64) -> (y: f64)");
    // A change in a sub-library that nothing uses is seen too, and a file that does not read gives nothing.
    memory.put("/bench_a/meas/raw/thrice.lcf", leaf("thrice"));
    memory.put("/bench_a/meas/within.lcf", "labcraft 1\n\nfn within(");
    assert_eq!(listed(&mut session), named(&[("meas.raw.thrice", "<linked>/meas/raw/thrice.lcf"), all[0], all[1], all[3]]));
    ok(&mut session, "library.unlink", json!({ "name": "meas" }));
    assert_eq!(listed(&mut session), []);
}

/// What the tab of a type and `Find` ask of a file of a linked library.
#[test]
fn a_file_of_a_linked_library_is_searched_and_its_types_have_their_uses() {
    let (mut session, memory) = linked();
    memory.put("/bench_a/meas/Range.lct", "labcraft 1\n\ntype Range = enum { Low, High }\n");
    memory.put("/p/pick.lcf", "labcraft 1\n\nuse meas\n\nfn pick() -> (range: meas.Range) {\n    range = meas.Range.Low\n}\n");
    let file = "<linked>/meas/Range.lct";
    // The type and its variant are both of the output `range`, a terminal that comes once, by the line where it starts (commands.md 6.7).
    for (member, lines) in [(None, json!([5])), (Some("Low"), json!([5])), (Some("High"), json!([]))] {
        let params = member.map_or_else(|| json!({ "file": file }), |member| json!({ "file": file, "member": member }));
        let uses = ok(&mut session, "type.uses", params)["uses"].clone();
        let at: Vec<Value> = uses.as_array().unwrap().iter().map(|found| found["line"].clone()).collect();
        assert_eq!(json!(at), lines, "{member:?}: {uses}");
    }
    // `raw` is the input of `read_volts`, and what its body reads is not a name given.
    let found = ok(&mut session, "project.search", json!({ "text": "twice", "file": "<linked>/meas/read_volts.lcf" }))["results"].clone();
    assert!(
        found.as_array().is_some_and(|found| !found.is_empty() && found.iter().all(|found| found["file"] == "<linked>/meas/read_volts.lcf")),
        "{found}"
    );
    assert_eq!(ok(&mut session, "project.search", json!({ "text": "Range", "file": file }))["results"][0]["type"], "meas.Range");
    for gone in ["<linked>/meas/none.lcf", "<linked>/other/f.lcf"] {
        assert_eq!(error_code(&mut session, "project.search", json!({ "text": "x", "file": gone })), "params.invalid");
    }
    // With no window, a change is seen at the next answer.
    memory.put("/bench_a/meas/within.lcf", leaf("within").replace("y = x", "changed = x\n    y = changed"));
    let changed = json!({ "text": "changed", "file": "<linked>/meas/within.lcf" });
    assert_eq!(ok(&mut session, "project.search", changed.clone())["results"].as_array().unwrap().len(), 1);
    memory.put("/bench_a/meas/within.lcf", WITHIN);
    assert_eq!(ok(&mut session, "project.search", changed)["results"], json!([]));
}

/// A library whose tab is closed is kept only while Back leads to it.
#[test]
fn a_library_that_nothing_shows_is_not_kept() {
    let (mut session, memory) = linked();
    session.with_window();
    ok(&mut session, "view.open", json!({ "folder": "." }));
    ok(&mut session, "view.show_function", json!({ "function": "meas.within" }));
    ok(&mut session, "view.close_function", json!({ "function": "meas.within" }));
    memory.put("/p/more.lcf", leaf("more"));
    session.files_changed();
    assert!(session.view().shipped.is_empty());
    ok(&mut session, "view.show_function", json!({ "function": "meas.within" }));
    ok(&mut session, "view.show_function", json!({ "function": "more", "jump": {} }));
    ok(&mut session, "view.close_function", json!({ "function": "meas.within" }));
    session.files_changed();
    assert!(session.view().is_shipped("meas.within"));
    ok(&mut session, "view.back", json!({}));
    assert_eq!(session.view().main.function.as_deref(), Some("meas.within"));
}

/// A library whose manifest gives no `name` is listed by its entry: renamed, or named twice.
#[test]
fn functions_list_follows_the_names_of_the_entries() {
    let (mut session, memory) = project(&[("labcraft.toml", "[dependencies]\na = { path = \"../x\" }\nb = { path = \"../x\" }\n")]);
    memory.put("/x/near.lcf", leaf("near"));
    let both = named(&[("a.near", "<linked>/a/near.lcf"), ("b.near", "<linked>/b/near.lcf")]);
    assert_eq!((listed(&mut session), listed(&mut session)), (both.clone(), both), "the second time as the first");
    memory.put("/p/labcraft.toml", "[dependencies]\nc = { path = \"../x\" }\n");
    assert_eq!(listed(&mut session), named(&[("c.near", "<linked>/c/near.lcf")]));
    // An entry can lead to a folder of the project.
    memory.put("/p/vendor/kit/near.lcf", leaf("near"));
    memory.put("/p/labcraft.toml", "[dependencies]\nc = { path = \"vendor/kit\" }\n");
    assert_eq!(listed(&mut session), named(&[("c.near", "<linked>/c/near.lcf")]));
}

/// Entries that lead to one large folder do not multiply what is read of it: 5,000 files in all.
#[test]
fn functions_list_is_bounded_over_all_the_linked_libraries() {
    let entries: String = (0..8).map(|at| format!("l{at} = {{ path = \"../x\" }}\n")).collect();
    let (mut session, memory) = project(&[("labcraft.toml", &format!("[dependencies]\n{entries}"))]);
    memory.put("/x/near.lcf", leaf("near"));
    for at in 0..900 {
        memory.put(format!("/x/sub/f{at}.lcf"), leaf(&format!("f{at}")));
    }
    assert_eq!(ok(&mut session, "functions.list", json!({ "library": "l0.sub" }))["entries"].as_array().unwrap().len(), 900);
    let last = ok(&mut session, "functions.list", json!({ "library": "l7.sub" }));
    assert_eq!((&last["entries"], &last["truncated"]), (&json!([]), &json!(true)));
}

/// The private functions of a library never take the room of the public ones of another.
#[test]
fn functions_list_leaves_out_the_private_ones_first() {
    let (mut session, memory) = project(&[("labcraft.toml", "[dependencies]\na = { path = \"../a\" }\nb = { path = \"../b\" }\n")]);
    let names: Vec<String> = (0..1000).map(|at| format!("\"f{at}\"")).collect();
    memory.put("/a/labcraft.toml", format!("private = [{}]\n", names.join(", ")));
    for at in 0..1000 {
        memory.put(format!("/a/f{at}.lcf"), leaf(&format!("f{at}")));
    }
    memory.put("/b/near.lcf", leaf("near"));
    let all = ok(&mut session, "functions.list", json!({}));
    let of = |library: &str| all["entries"].as_array().unwrap().iter().filter(|entry| entry["library"] == library).count();
    assert_eq!((of("b"), &all["truncated"]), (1, &json!(true)));
    assert!(of("a") > 0, "the rest of the room is theirs");
}

/// A command that reads a file goes by the library as it is now, whatever the view still shows.
#[test]
fn a_file_is_read_with_its_check_of_now() {
    let (mut session, memory) = linked();
    session.with_window();
    ok(&mut session, "view.open", json!({ "folder": "." }));
    ok(&mut session, "view.show_function", json!({ "function": "meas.within" }));
    memory.put("/bench_a/meas/within.lcf", leaf("within").replace("y = x", "added = core.abs(x)\n    y = added"));
    let file = "<linked>/meas/within.lcf";
    assert!(ok(&mut session, "fragment.copy", json!({ "file": file, "nodes": ["added"] }))["text"].as_str().unwrap().contains("added = core.abs("));
    assert_eq!(ok(&mut session, "view.select", json!({ "function": "meas.within", "nodes": ["added"] })), json!({ "selected": 1 }));
    ok(&mut session, "library.unlink", json!({ "name": "meas" }));
    assert_eq!(error_code(&mut session, "project.search", json!({ "text": "added", "file": file })), "params.invalid");
    assert_eq!(error_code(&mut session, "fragment.copy", json!({ "file": file, "nodes": ["added"] })), "path.not_found");
}

/// What nothing of the project uses has no use, and is no unknown name.
#[test]
fn a_function_that_nothing_uses_has_no_use() {
    let (mut session, memory) = chain();
    memory.put("/shared/dsp/Gain.lct", "labcraft 1\n\ntype Gain = enum { Low, High }\n");
    ok(&mut session, "library.add", json!({ "from": "../bench_a/meas" }));
    for params in [json!({ "function": "meas.raw.twice" }), json!({ "function": "dsp.gain" }), json!({ "type": "dsp.Gain" })] {
        assert_eq!(ok(&mut session, "project.uses", params.clone())["uses"], json!([]), "{params}");
    }
    assert_eq!(error_code(&mut session, "project.uses", json!({ "function": "dsp.none" })), "params.invalid");
}

/// A library of `dependencies` takes the place of a shipped one of its name (spec 4.3), even when that one was shown first.
#[test]
fn a_linked_library_is_shown_before_a_shipped_one_of_its_name() {
    let memory = Arc::new(Memory::new());
    memory.put("/p/labcraft.toml", "[dependencies]\ntool = { path = \"../tool\" }\n");
    memory.put("/tool/probe.lcf", leaf("probe"));
    let files = vec![crate::ShippedFile { name: "probe.lcf", bytes: b"labcraft 1\n\nfn probe(x: f64) -> (y: f64) {\n    y = x\n}\n" }];
    let shipped = Shipped::new(vec![crate::ShippedLibrary { name: "tool", manifest: "name = \"tool\"\n", files, simulations: Vec::new() }]);
    let ws: Arc<dyn Workspace> = memory.clone();
    let mut session = Session::new(ws, Config { shipped, ..config(Vec::new()) }, false).unwrap_or_else(|error| panic!("{error:?}"));
    ok(&mut session, "view.open", json!({ "folder": "." }));
    ok(&mut session, "view.show_file", json!({ "file": "<labcraft>/tool/probe.lcf" }));
    assert_eq!(ok(&mut session, "view.show_function", json!({ "function": "tool.probe" }))["file"], "<linked>/tool/probe.lcf");
}

/// Point 8: `dsp`, which only `meas` names, is no library of the project; its files are still those that reports name.
#[test]
fn a_library_that_another_one_brings_is_read_and_not_offered() {
    let (mut session, memory) = chain();
    ok(&mut session, "library.add", json!({ "from": "../bench_a/meas" }));
    assert!(listed(&mut session).iter().all(|(name, _)| !name.starts_with("dsp.")));
    assert_eq!(ok(&mut session, "file.read", json!({ "path": "<linked>/dsp/gain.lcf" }))["text"], leaf("gain"));
    session.with_window();
    ok(&mut session, "view.open", json!({ "folder": "." }));
    assert_eq!(ok(&mut session, "view.show_function", json!({ "function": "dsp.gain" }))["drawn"], json!(true));
    assert_eq!(ok(&mut session, "view.show_function", json!({ "function": "meas.smooth" }))["drawn"], json!(true));
    // What the project gives a library by an entry of its own is there too.
    ok(&mut session, "library.add", json!({ "from": "../shared/tools" }));
    ok(&mut session, "library.add", json!({ "from": "../shared/lacks" }));
    assert_eq!(ok(&mut session, "view.show_function", json!({ "function": "lacks.f" }))["drawn"], json!(true));
    assert!(memory.get("/p/dsp/gain.lcf").is_none());
}

/// A library that the manifest of a folder below names, in a project whose root has none.
#[test]
fn a_library_that_a_folder_below_names_is_shown() {
    let (mut session, _) = bench_b(&[
        ("check_supply.lcf", &leaf("check_supply")),
        ("sub/labcraft.toml", &LINK.replace("../", "../../")),
        ("sub/f.lcf", &caller("f", "meas", "within")),
    ]);
    ok(&mut session, "view.open", json!({ "folder": "." }));
    assert_eq!(session.view().errors, 0);
    assert_eq!(ok(&mut session, "view.show_function", json!({ "function": "meas.within" }))["drawn"], json!(true));
}

/// A library of `dependencies` takes the place of a shipped one of its name (spec 4.3); and the block of a call of a sub-library that
/// nothing uses yet is drawn for the grid of the `Palette`.
#[test]
fn the_block_of_a_function_of_a_linked_library_is_drawn() {
    let (mut session, _) = linked();
    ok(&mut session, "view.open", json!({ "folder": "." }));
    let names = json!({ "names": ["meas.within", "meas.raw.twice", "meas.none"], "file": "check_supply.lcf" });
    let drawn = ok(&mut session, "functions.block", names)["drawings"].clone();
    assert!(drawn["meas.within"].is_object() && drawn["meas.raw.twice"].is_object(), "{drawn}");
    assert_eq!(drawn["meas.none"], Value::Null);
    assert_eq!(text_of_check(&mut session), CHECK_SUPPLY);
}

fn text_of_check(session: &mut Session) -> String {
    ok(session, "file.read", json!({ "path": "check_supply.lcf" }))["text"].as_str().unwrap().to_owned()
}
