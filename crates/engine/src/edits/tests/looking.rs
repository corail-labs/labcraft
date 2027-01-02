//! `library.look` (commands.md 6.7 and 9.12; scenario 6 of acceptance-0.10.0.md, points 1, 7 and 9): what the dialog `Add library` says before
//! the click. What it says of each mode is what `library.add` then does.

use super::library::{all, refused_with};
use super::linking::{bench_b, caller, chain, leaf, outside};
use super::*;

fn look(session: &mut Session, from: &str) -> Value {
    ok(session, "library.look", json!({ "from": from }))
}

/// `bench_a` names `meas` as the root of a project does: once it is a library, that one has to be there first.
#[test]
fn a_project_used_as_a_library_says_what_to_add_first() {
    let (mut session, memory) = bench_b(&[]);
    memory.put("/bench_a/check_charger.lcf", caller("check_charger", "meas", "within"));
    remove_other(&memory);
    let error = &look(&mut session, "../bench_a")["link"]["error"];
    assert_eq!(error["code"], "library.missing");
    let said = "a file of `bench_a` uses the library `meas`, which it does not find here: add `../bench_a/meas` first";
    assert_eq!(error["message"], said);
    ok(&mut session, "library.add", json!({ "from": "../bench_a/meas" }));
    assert!(look(&mut session, "../bench_a")["link"].get("error").is_none());
}

/// A file beside `meas` that other tests use, whose name is not that of its function.
fn remove_other(memory: &Memory) {
    memory.remove_file(std::path::Path::new("/bench_a/other.lcf")).unwrap();
}

/// Point 1.
#[test]
fn a_library_is_described_before_it_is_added() {
    let (mut session, memory) = bench_b(&[]);
    memory.put(
        "/bench_a/meas/within.lcf",
        "labcraft 1\n\n/// Whether a value is near.\n///\n/// More.\nfn within(x: f64) -> (y: f64) {\n    y = x\n}\n",
    );
    memory.put("/bench_a/meas/Range.lct", "labcraft 1\n\ntype Range = enum { Low, High }\n");
    memory.put("/bench_a/meas/torn.lcf", "labcraft 1\n\nfn torn(");
    memory.put("/bench_a/meas/raw/beep.lcf", caller("beep", "tone", "play"));
    memory.put("/p/tone/play.lcf", leaf("play"));
    let (before, there) = (all(&memory), outside(&memory));
    let said = look(&mut session, "../bench_a/meas");
    let entry = |name: &str, file: &str, doc: Value, private: bool, reads: bool| json!({ "name": name, "file": file, "doc": doc, "private": private, "reads": reads });
    assert_eq!(
        (&said["name"], &said["folder"], &said["version"], &said["description"]),
        (&json!("meas"), &json!("../bench_a/meas"), &json!("1.2.0"), &json!("Readings"))
    );
    assert_eq!(
        said["functions"],
        json!([
            entry("read_volts", "read_volts.lcf", Value::Null, false, true),
            entry("to_volts", "to_volts.lcf", Value::Null, true, true),
            entry("torn", "torn.lcf", Value::Null, false, false),
            entry("within", "within.lcf", json!("Whether a value is near."), false, true),
        ])
    );
    assert_eq!(said["types"], json!([entry("Range", "Range.lct", Value::Null, false, true)]));
    // Its own sub-library is part of it; what the project holds is there for a copy alone.
    assert_eq!(said["uses"], json!([{ "library": "tone", "from": "project", "folder": "tone" }]));
    assert_eq!(said["truncated"], json!(false));
    assert_eq!(said["link"]["error"]["code"], "library.missing");
    assert_eq!(said["copy"], json!({ "folder": "meas", "libraries": ["meas"], "left_out": ["meas/sim/notes.toml"] }));
    assert_eq!((all(&memory), outside(&memory)), (before, there));
    assert_eq!(session.history.len(), 0);
    memory.put("/bench_a/meas/raw/beep.lcf", leaf("beep"));
    assert_eq!(look(&mut session, "/bench_a/meas")["link"], json!({ "path": "../bench_a/meas" }));
}

/// What it says of each mode is what the command then says or does.
#[test]
fn it_says_what_add_would_answer() {
    let (mut session, memory) = chain();
    memory.put("/p/held/f.lcf", leaf("f"));
    memory.put("/shared/held/f.lcf", leaf("f"));
    memory.put("/shared/core/f.lcf", leaf("f"));
    memory.put("/shared/nobody/f.lcf", caller("f", "unheard", "g"));
    memory.put("/shared/nowhere/labcraft.toml", "[dependencies]\ngone = { path = \"../gone\" }\n");
    memory.put("/other/dsp/gain.lcf", leaf("gain"));
    ok(&mut session, "library.add", json!({ "from": "../shared/filters" }));
    let mut codes = Vec::new();
    for from in [
        "../bench_a/meas",
        "../shared/held",
        "../shared/core",
        "../shared/nobody",
        "../shared/nowhere",
        "../other/dsp",
        "../shared/filters",
        "../shared/tools",
        "../shared/lacks",
    ] {
        let said = look(&mut session, from);
        for mode in ["link", "copy"] {
            let params = json!({ "from": from, "mode": mode });
            match session.execute("library.add", &params) {
                Ok(added) => {
                    let names = if mode == "link" {
                        json!({ "path": added["names"]["path"] })
                    } else {
                        json!({ "folder": added["names"]["folder"], "libraries": added["names"]["libraries"] })
                    };
                    assert_eq!(said[mode], names, "{params}");
                    ok(&mut session, "history.undo", json!({}));
                }
                Err(error) => {
                    assert_eq!(said[mode], error.to_json(), "{params}");
                    codes.push((from, mode, error.code));
                }
            }
        }
    }
    let both = |from, code| [(from, "link", code), (from, "copy", code)];
    let wanted = [
        vec![("../bench_a/meas", "copy", "name.taken")],
        both("../shared/held", "name.taken").to_vec(),
        both("../shared/core", "name.taken").to_vec(),
        both("../shared/nobody", "library.missing").to_vec(),
        both("../shared/nowhere", "library.missing").to_vec(),
        both("../other/dsp", "name.taken").to_vec(),
        both("../shared/filters", "name.taken").to_vec(),
        both("../shared/lacks", "library.missing").to_vec(),
    ];
    assert_eq!(codes, wanted.concat());
}

/// Point 7: what says nothing of a library is an error, as for `library.add`.
#[test]
fn a_folder_that_is_no_library_is_an_error() {
    let (mut session, memory) = bench_b(&[("held/f.lcf", &leaf("f"))]);
    memory.put_folder("/shared/empty/deep");
    memory.put("/shared/broken/labcraft.toml", "name = ");
    memory.put("/shared/two words/f.lcf", leaf("f"));
    for (from, code) in [
        ("../shared/empty", "params.invalid"),
        ("held", "params.invalid"),
        ("<linked>/meas", "params.invalid"),
        ("../shared/broken", "file.unparsed"),
        ("../shared/two words", "name.invalid"),
        ("../shared/gone", "path.not_found"),
        ("../bench_a/meas/within.lcf", "path.invalid"),
        ("//server/share/meas", "path.invalid"),
    ] {
        let error = refused_with(&mut session, &memory, "library.look", json!({ "from": from }), code);
        assert_eq!(error, refused(&mut session, &Author::User, "library.add", json!({ "from": from })));
    }
}

#[test]
fn what_it_uses_says_where_it_comes_from() {
    let (mut session, _) = chain();
    let uses = |session: &mut Session, from: &str| look(session, from)["uses"].clone();
    assert_eq!(uses(&mut session, "../bench_a/meas"), json!([{ "library": "dsp", "from": "linked", "folder": "../shared/dsp" }]));
    assert_eq!(uses(&mut session, "../shared/lacks"), json!([{ "library": "tools", "from": "missing", "folder": null }]));
    ok(&mut session, "library.add", json!({ "from": "../shared/tools" }));
    assert_eq!(uses(&mut session, "../shared/lacks"), json!([{ "library": "tools", "from": "linked", "folder": "../shared/tools" }]));
}

/// A sub-library is there only when its folder is, as the link then says too.
#[test]
fn a_sub_library_that_the_project_lacks_is_missing() {
    let (mut session, memory) = chain();
    memory.put("/shared/deep/f.lcf", caller("f", "tools.raw", "turn"));
    ok(&mut session, "library.add", json!({ "from": "../shared/tools" }));
    let said = look(&mut session, "../shared/deep");
    assert_eq!(said["uses"], json!([{ "library": "tools.raw", "from": "missing", "folder": null }]));
    assert_eq!(said["link"]["error"]["code"], "library.missing");
    memory.put("/shared/tools/raw/turn.lcf", leaf("turn"));
    let said = look(&mut session, "../shared/deep");
    assert_eq!(said["uses"], json!([{ "library": "tools.raw", "from": "linked", "folder": "../shared/tools/raw" }]));
    assert_eq!(said["link"], json!({ "path": "../shared/deep" }));
}

#[test]
fn the_blocks_of_its_public_functions_are_drawn_when_asked() {
    let (mut session, _) = bench_b(&[]);
    let said = ok(&mut session, "library.look", json!({ "from": "../bench_a/meas", "blocks": true }));
    let blocks: Vec<(&str, bool)> =
        said["functions"].as_array().unwrap().iter().map(|of| (of["name"].as_str().unwrap(), of["block"].is_object())).collect();
    assert_eq!(blocks, [("read_volts", true), ("to_volts", false), ("within", true)]);
    assert!(look(&mut session, "../bench_a/meas")["functions"][0].get("block").is_none());
}

/// What is drawn is bounded by what it has, not by the number of functions alone.
#[test]
fn a_block_of_too_many_terminals_is_not_drawn() {
    let (mut session, memory) = bench_b(&[]);
    let inputs: Vec<String> = (0..5000).map(|at| format!("i{at}: f64")).collect();
    memory.put("/shared/wide/a.lcf", format!("labcraft 1\n\nfn a({}) -> () {{}}\n", inputs.join(", ")));
    memory.put("/shared/wide/b.lcf", leaf("b"));
    let said = ok(&mut session, "library.look", json!({ "from": "../shared/wide", "blocks": true }));
    assert_eq!((&said["functions"][0]["block"], said["functions"][1]["block"].is_object()), (&Value::Null, true));
}

/// Point 9.
#[test]
fn only_the_user_looks_outside() {
    let (mut session, memory) = bench_b(&[]);
    let agent = Author::Agent("claude".to_owned());
    let params = json!({ "from": "../bench_a/meas" });
    let carried = json!({ "id": "library.look", "params": params });
    let before = all(&memory);
    assert_eq!(refused(&mut session, &agent, "library.look", params).code, "agent.not_allowed");
    assert_eq!(refused(&mut session, &agent, "commands.execute", carried.clone()).code, "agent.not_allowed");
    assert_eq!(refused(&mut session, &Author::User, "commands.batch", json!({ "commands": [carried] })).code, "params.invalid");
    assert_eq!(all(&memory), before);
}
