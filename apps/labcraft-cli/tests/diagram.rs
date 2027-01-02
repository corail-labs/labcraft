//! `labcraft-cli diagram --svg` as a user runs it (`docs/cli.md`, section 7): the SVG of each function at the path of its
//! file, the SVG of the diagnostics of a function that is not drawn, the marks of the errors of one that is, the codes
//! `LC7001` to `LC7004`, and the report.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

/// A folder of its own for a test, removed at its end.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("diagram-{name}"));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Folder(path)
    }

    fn file(&self, relative: &str, bytes: impl AsRef<[u8]>) -> &Self {
        let path = self.0.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, bytes).unwrap();
        self
    }

    fn run(&self, args: &[&str]) -> Output {
        run_in(&self.0, args)
    }

    fn json(&self, args: &[&str]) -> (i32, Value) {
        let output = self.run(&[&["--json"], args].concat());
        assert!(output.stderr.is_empty(), "{}", String::from_utf8_lossy(&output.stderr));
        (output.status.code().unwrap(), serde_json::from_slice(&output.stdout).unwrap())
    }

    fn read(&self, relative: &str) -> String {
        fs::read_to_string(self.0.join(relative)).unwrap_or_else(|error| panic!("{relative}: {error}"))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run_in(folder: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_labcraft-cli")).current_dir(folder).arg("diagram").args(args).output().expect("the program starts")
}

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

fn codes(document: &Value) -> Vec<String> {
    document["check"]["diagnostics"].as_array().unwrap().iter().map(|diagnostic| diagnostic["code"].as_str().unwrap().to_owned()).collect()
}

/// The `.lcf` files under a folder, as a walk finds them: not in a folder whose name starts with `.`.
fn walk_lcf(folder: &Path) -> usize {
    let mut count = 0;
    let mut stack = vec![folder.to_path_buf()];
    while let Some(folder) = stack.pop() {
        for entry in fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            let hidden = path.file_name().is_some_and(|name| name.to_string_lossy().starts_with('.'));
            if path.is_dir() && !hidden {
                stack.push(path);
            } else if path.extension().is_some_and(|extension| extension == "lcf") {
                count += 1;
            }
        }
    }
    count
}

fn svgs_under(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut stack = vec![folder.to_path_buf()];
    while let Some(folder) = stack.pop() {
        for entry in fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|extension| extension == "svg") {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

const BROKEN: &str = "labcraft 1\n\nuse core\n\nfn broken(a: f64) -> (y: f64) {\n    y = core.neg(a)\n    a = 1.0\n}\n";
const POWER: &str = "labcraft 1\n\nuse core\n\nfn power(voltage: f64[V], current: f64[A]) -> (p: f64[V]) {\n    p = core.add(voltage, current)\n}\n";

/// Scenario 6, point 2: the SVG of each function of the repository, as `diagram --svg --one-ink` writes it, is its
/// snapshot, which the harness also draws from the `diagram` crate, natively and in WASM.
#[test]
fn every_function_of_the_repository_is_drawn_as_its_snapshot() {
    let repository = repository();
    let out = Folder::new("snapshots");
    for root in ["examples", "libs", "docs/rfc"] {
        let target = out.0.join(root);
        let output = run_in(&repository, &["--svg", "--one-ink", "--out", target.to_str().unwrap(), root]);
        assert_eq!(output.status.code(), Some(0), "{root}: {}", String::from_utf8_lossy(&output.stdout));
        let written = svgs_under(&target);
        // The folders of `FILES` (`libs/core`, `libs/string`…) give the blocks of the primitives and no program (spec A.1,
        // A.2, A.5): nothing is drawn of them.
        let folders: std::collections::BTreeSet<&str> =
            labcraft_check::primitive_blocks::FILES.iter().map(|&(library, _, _)| library.as_str()).collect();
        let blocks = if root == "libs" { folders.iter().map(|name| walk_lcf(&repository.join("libs").join(name))).sum::<usize>() } else { 0 };
        let functions = walk_lcf(&repository.join(root)) - blocks;
        assert_eq!(written.len(), functions, "{root}: one SVG per function");
        for svg in written {
            let relative = svg.strip_prefix(&target).unwrap();
            let snapshot = repository.join("tests/harness/snapshots/diagram").join(root).join(relative);
            assert!(fs::read(&svg).unwrap() == fs::read(&snapshot).unwrap(), "{root}/{} differs from its snapshot", relative.display());
        }
    }
}

/// `--one-ink` (`docs/cli.md`, 7.2): without it, a data wire has the colour of its type, `type.number` for the `f64` of
/// `power`, with the values of the table of the notation (4.3) in each theme that the SVG holds; with it, no colour of a
/// type is drawn or defined.
#[test]
fn the_data_wires_have_the_colours_of_their_types_or_one_ink() {
    let folder = Folder::new("colours");
    folder.file("lib/power.lcf", POWER);
    let (light, dark) = ("--type-number: #034E41;", "--type-number: #7DA695;");
    for (theme, defined) in [(&[][..], [true, true]), (&["--theme", "light"][..], [true, false]), (&["--theme", "dark"][..], [false, true])] {
        let draw = |ink: &[&str]| {
            let output = folder.run(&[&["--svg", "--out", "d"], theme, ink, &["lib"]].concat());
            assert_eq!(output.status.code(), Some(0), "{theme:?}: {}", String::from_utf8_lossy(&output.stdout));
            folder.read("d/power.svg")
        };
        let coloured = draw(&[]);
        let (_, wire) = coloured.split_once("<g data-wire=\"voltage\"").unwrap();
        let (wire, _) = wire.split_once("</g>").unwrap();
        assert!(wire.contains("stroke: var(--type-number)") && !wire.contains("wire-data"), "{theme:?}: {wire}");
        assert_eq!([coloured.contains(light), coloured.contains(dark)], defined, "{theme:?}: {coloured}");
        let one_ink = draw(&["--one-ink"]);
        assert!(one_ink.contains("stroke: var(--wire-data)") && !one_ink.contains("--type-"), "{theme:?}: {one_ink}");
    }
}

/// `--arms tabs` (`docs/cli.md`, 7.2): the titles of both arms and the nodes of the first; with the trace of a run that took
/// the second, 7 being no 0, the nodes of that one. Without the option, as with `--arms all`, the nodes of both.
#[test]
fn a_structure_has_every_arm_or_its_tabs_with_one() {
    let folder = Folder::new("arms");
    folder.file(
        "lib/pick.lcf",
        "labcraft 1\n\nuse core\n\nfn pick(n: i32 = 7, x: f64 = 2.0) -> (y: f64) {\n    y = match n {\n        0 => {\n            a = core.neg(x)\n            yield a\n        }\n        _ => {\n            b = core.abs(x)\n            yield b\n        }\n    }\n}\n",
    );
    let ran = Command::new(env!("CARGO_BIN_EXE_labcraft-cli")).current_dir(&folder.0).args(["run", "lib", "pick"]).output().unwrap();
    assert_eq!(ran.status.code(), Some(0), "{}", String::from_utf8_lossy(&ran.stderr));
    let trace = &["--trace", "lib/.labcraft/runs/pick.trace.jsonl"][..];
    for (options, nodes) in [
        (vec![], [true, true]),
        (vec!["--arms", "all"], [true, true]),
        (vec!["--arms", "tabs"], [true, false]),
        ([&["--arms", "tabs"], trace].concat(), [false, true]),
        (trace.to_vec(), [true, true]),
    ] {
        let output = folder.run(&[&["--svg", "--out", "d"], &options[..], &["lib", "pick"]].concat());
        assert_eq!(output.status.code(), Some(0), "{options:?}: {}", String::from_utf8_lossy(&output.stdout));
        let svg = folder.read("d/pick.svg");
        assert_eq!(["a", "b"].map(|node| svg.contains(&format!("<g data-node=\"{node}\">"))), nodes, "{options:?}: {svg}");
        assert!(svg.contains(">0</text>") && svg.contains(">other</text>"), "{options:?}: {svg}");
    }
}

/// Notation 3.2 (0.8.0): a block of `file`, `console`, `net` and `serial` is 40 high, and 40 wide but for the settings of
/// `serial.configure` (72) and `serial.open` (88), with the band of its mask and its icon. The second place of the right
/// side, 16 below the top, holds the text or the bytes that a function reads, and the folders of `file.list`, after its
/// files on the first: the terminal of a text or of bytes, 6 × 4.2, has its corner 3 left of the edge and 2.1 higher.
#[test]
fn the_blocks_of_the_shipped_libraries_have_their_bands() {
    // Each function, what its call binds and takes, its width, and whether its second place holds texts or bytes.
    type Block = (&'static str, &'static str, &'static str, u32, bool);
    const FILE: &[Block] = &[
        ("append_bytes", "_", "path, data", 40, false),
        ("append_text", "_", "path, path", 40, false),
        ("create_folder", "_", "path", 40, false),
        ("delete", "_", "path", 40, false),
        ("exists", "_, _, _", "path", 40, false),
        ("list", "_, _, _", "path", 40, true),
        ("read_bytes", "_, _", "path", 40, true),
        ("read_text", "_, _", "path", 40, true),
        ("rename", "_", "path, path", 40, false),
        ("write_bytes", "_", "path, data", 40, false),
        ("write_text", "_", "path, path", 40, false),
    ];
    const CONSOLE: &[Block] = &[("write_line", "_", "path", 40, false)];
    const NET: &[Block] = &[
        ("close", "_", "connection", 40, false),
        ("close_udp", "_", "socket", 40, false),
        ("connect", "_, _", "path, 502", 40, false),
        ("open_udp", "_, _", "path, 502", 40, false),
        ("read", "_, _, _", "connection, 8", 40, true),
        ("read_available", "_, _, _", "connection", 40, true),
        ("read_line", "_, _, _", "connection", 40, true),
        ("read_until", "_, _, _", "connection, data", 40, true),
        ("receive", "_, _, _", "socket", 40, true),
        ("send", "_, _", "socket, data", 40, false),
        ("write", "_, _", "connection, data", 40, false),
        ("write_line", "_, _", "connection, path", 40, false),
    ];
    const SERIAL: &[Block] = &[
        ("close", "_", "port", 40, false),
        ("configure", "_, _", "port", 72, false),
        ("list", "_, _", "", 40, false),
        ("open", "_, _", "path", 88, false),
        ("read", "_, _, _", "port, 8", 40, true),
        ("read_available", "_, _, _", "port", 40, true),
        ("read_line", "_, _, _", "port", 40, true),
        ("read_until", "_, _, _", "port, data", 40, true),
        ("write", "_, _", "port, data", 40, false),
        ("write_line", "_, _", "port, path", 40, false),
    ];
    let libraries = [("console", "CONS", CONSOLE), ("file", "FILE", FILE), ("net", "NET", NET), ("serial", "SER", SERIAL)];
    let mut program = String::from(
        "labcraft 1\n\nuse console\nuse file\nuse net\nuse serial\n\nfn blocks(\n    path: string,\n    data: bytes,\n    connection: net.connection,\n    socket: net.udp_socket,\n    port: serial.port,\n) -> () {\n",
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../libs");
    for (library, _, blocks) in libraries {
        // No function of the library is left out.
        let files = std::fs::read_dir(root.join(library)).unwrap().map(|entry| entry.unwrap().path());
        let mut found: Vec<String> = files
            .filter(|path| path.extension().is_some_and(|extension| extension == "lcf"))
            .map(|path| path.file_stem().unwrap().to_str().unwrap().to_string())
            .collect();
        found.sort();
        assert_eq!(found, blocks.iter().map(|block| block.0).collect::<Vec<_>>(), "{library}");
        for (name, outputs, inputs, _, _) in blocks {
            let bound = if outputs.is_empty() { String::new() } else { format!("{outputs} = ") };
            program.push_str(&format!("    {bound}{library}.{name}({inputs})\n"));
        }
    }
    program.push_str("}\n");
    let folder = Folder::new("library_blocks");
    folder.file("lib/blocks.lcf", &program);
    let output = folder.run(&["--svg", "--out", "diagrams", "lib"]);
    assert_eq!(output.status.code(), Some(0), "{}", String::from_utf8_lossy(&output.stdout));
    let svg = folder.read("diagrams/blocks.svg");
    for (library, band, blocks) in libraries {
        for &(name, _, _, width, gives) in blocks {
            let title = format!("{library}.{name}");
            let (_, block) = svg.split_once(&format!("<title>{title}</title>\n")).unwrap();
            let (block, _) = block.split_once("</g>").unwrap();
            // Its body, the first shape: `<rect x="83" y="152" width="40" height="40" …`.
            let mut parts = block.split('"');
            let (x, y): (f64, f64) = (parts.nth(1).unwrap().parse().unwrap(), parts.nth(1).unwrap().parse().unwrap());
            assert!(block.starts_with(&format!("<rect x=\"{x}\" y=\"{y}\" width=\"{width}\" height=\"40\"")), "{title}: {block}");
            assert!(block.contains(&format!(">{band}</text>")) && block.contains("<use href=\"#icon-"), "{title}: {block}");
            let value = format!("<rect x=\"{}\" y=\"{:.1}\" width=\"6\" height=\"4.2\"", x + f64::from(width) - 3.0, y + 13.9);
            assert_eq!(block.contains(&value), gives, "{title}: {value} in {block}");
        }
    }
}

/// The example of `docs/cli.md`, 7.5: a function that is not drawn, one drawn with its errors marked, and the report.
#[test]
fn a_function_that_is_not_drawable_shows_its_diagnostics_and_the_others_their_marks() {
    let folder = Folder::new("report");
    folder.file("lib/broken.lcf", BROKEN).file("lib/power.lcf", POWER);
    let output = folder.run(&["--svg", "--out", "diagrams", "lib"]);
    assert_eq!(output.status.code(), Some(1));
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("lib/broken.lcf:7:5: error[LC2012]: `a` is defined twice in this body"), "{text}");
    assert!(text.contains("\nnot drawn broken: diagrams/broken.svg, its diagnostics\n"), "{text}");
    assert!(text.contains("\ndrawn power: diagrams/power.svg, 1 node\n"), "{text}");
    assert!(text.ends_with("\ndiagram: 2 functions, 1 drawn, 1 not drawn: 2 errors, 0 warnings\n"), "{text}");
    // Not drawn: its frame, its name, its diagnostics placed from the folder, each with its code.
    let broken = folder.read("diagrams/broken.svg");
    assert!(broken.contains(" data-function=\"broken\" data-drawn=\"false\">"), "{broken}");
    assert!(broken.contains("<g data-code=\"LC2012\">") && broken.contains(">broken.lcf:7:5: </tspan>"), "{broken}");
    assert!(!broken.contains("data-node"), "{broken}");
    // Drawn, with the wires of its type error in `mark.invalid`.
    let power = folder.read("diagrams/power.svg");
    assert!(!power.contains("data-drawn") && power.contains("data-node=\"p\""), "{power}");
    assert!(power.contains("<g data-code=\"LC3002\">\n<path") && power.contains("stroke: var(--mark-invalid)"), "{power}");
    // The same in JSON, and the same bytes again.
    let (exit, document) = folder.json(&["--svg", "--out", "diagrams", "lib"]);
    assert_eq!(exit, 1);
    assert_eq!((document["schema"].as_str(), document["status"].as_str()), (Some("labcraft-diagram/1"), Some("error")));
    assert_eq!(document["summary"], serde_json::json!({ "functions": 2, "drawn": 1, "not_drawn": 1 }));
    assert_eq!(
        document["diagrams"],
        serde_json::json!([
            { "function": "broken", "file": "lib/broken.lcf", "svg": "diagrams/broken.svg", "drawn": false, "nodes": 2, "codes": ["LC2012"] },
            { "function": "power", "file": "lib/power.lcf", "svg": "diagrams/power.svg", "drawn": true, "nodes": 1 }
        ])
    );
    assert_eq!(codes(&document), ["LC2012", "LC3002"]);
    assert_eq!(document["check"]["summary"]["errors"], 2);
    assert_eq!(folder.read("diagrams/broken.svg"), broken);
}

/// Exit 0 with an error marked, the path of a sub-library, `--theme`, a folder that holds `DIR`, and from another
/// current folder the same bytes (`docs/cli.md`, 7.2).
#[test]
fn an_svg_is_at_the_path_of_its_file_and_the_same_from_anywhere() {
    let folder = Folder::new("paths");
    folder.file("bench/power.lcf", POWER).file("bench/dmm/measure.lcf", "labcraft 1\n\nfn measure() -> () {}\n");
    let output = folder.run(&["--svg", "--out", "bench/diagrams", "--theme", "light", "bench"]);
    assert_eq!(output.status.code(), Some(0), "{}", String::from_utf8_lossy(&output.stdout));
    let measure = folder.read("bench/diagrams/dmm/measure.svg");
    assert!(measure.contains("data-function=\"dmm.measure\"") && !measure.contains("@media"), "{measure}");
    // Again, from inside the folder: the SVG names its files from the folder, not from the current one.
    let again = run_in(&folder.0.join("bench"), &["--svg", "--out", "../again", "--theme", "light", "."]);
    assert_eq!(again.status.code(), Some(0), "{}", String::from_utf8_lossy(&again.stdout));
    for svg in ["power.svg", "dmm/measure.svg"] {
        assert_eq!(folder.read(&format!("again/{svg}")), folder.read(&format!("bench/diagrams/{svg}")), "{svg}");
    }
    // Both themes by default.
    let both = folder.run(&["--svg", "--out", "both", "bench"]);
    assert_eq!(both.status.code(), Some(0));
    assert!(folder.read("both/power.svg").contains("@media (prefers-color-scheme: dark)"));
}

/// `LC7001` with the nearest names, `LC7003`, `LC7004`, and what `diagram` never touches in `DIR`.
#[test]
fn what_cannot_be_drawn_or_written_has_its_code() {
    let folder = Folder::new("codes");
    folder.file("lib/power.lcf", POWER).file("types/t.lct", "labcraft 1\n\ntype t = f64\n");
    let (exit, document) = folder.json(&["--svg", "--out", "d", "lib", "powr", "power"]);
    assert_eq!(exit, 1);
    assert_eq!(codes(&document), ["LC7001", "LC3002"]);
    let unknown = &document["check"]["diagnostics"][0];
    assert_eq!((unknown["file"].as_str(), unknown["fixes"][0]["title"].as_str()), (Some("lib"), Some("did you mean `power`?")));
    assert_eq!(document["diagrams"][1], serde_json::json!({ "function": "powr", "drawn": false, "codes": ["LC7001"] }));
    // A folder of types only.
    let (exit, document) = folder.json(&["--svg", "--out", "d", "types"]);
    assert_eq!((exit, codes(&document)), (1, vec!["LC7003".to_owned()]));
    // `DIR` is a file: each function gets `LC7004`.
    folder.file("plain", "x");
    let (exit, document) = folder.json(&["--svg", "--out", "plain", "lib"]);
    assert_eq!(exit, 1);
    assert!(codes(&document).contains(&"LC7004".to_owned()), "{document}");
    assert!(document["diagrams"][0].get("svg").is_none(), "{document}");
    // What else is in `DIR` stays: another file, and the SVG of a function that is gone.
    folder.file("d/notes.txt", "mine").file("d/gone.svg", "<svg/>");
    let (exit, _) = folder.json(&["--svg", "--out", "d", "lib"]);
    assert_eq!(exit, 0);
    assert_eq!((folder.read("d/notes.txt"), folder.read("d/gone.svg")), ("mine".to_owned(), "<svg/>".to_owned()));
    assert_eq!(fs::read_dir(folder.0.join("d")).unwrap().count(), 3, "no temporary file is left");
}

/// Wrong usage: exit 2, a message on stderr, nothing written (`docs/cli.md`, 7.1).
#[test]
fn wrong_usage_writes_nothing() {
    let folder = Folder::new("usage");
    folder.file("lib/power.lcf", POWER);
    for args in [
        &["--out", "d", "lib"][..],
        &["--svg", "lib"],
        &["--svg", "--out", "d", "--trace", "t.jsonl", "lib"],
        &["--svg", "--out", "d", "--theme", "sepia", "lib"],
        &["--svg", "--out", "d", "lib", "a..b"],
        &["--svg", "--out", "d", "lib/power.lcf"],
    ] {
        let output = folder.run(args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(output.stdout.is_empty() && !output.stderr.is_empty(), "{args:?}");
        assert!(!folder.0.join("d").exists(), "{args:?}");
    }
}

/// What an SVG shows and what decides the exit code never depend on `--max-report`, which only shortens the report
/// (`docs/cli.md`, section 1 and 7.2).
#[test]
fn the_svgs_and_the_exit_code_do_not_depend_on_the_report() {
    let folder = Folder::new("max-report");
    folder.file("lib/broken.lcf", BROKEN).file("lib/power.lcf", POWER);
    let (exit, full) = folder.json(&["--svg", "--out", "full", "lib"]);
    let (exit_cut, cut) = folder.json(&["--svg", "--out", "cut", "lib", "--max-report", "0"]);
    assert_eq!((exit, exit_cut), (1, 1));
    assert_eq!(cut["check"]["diagnostics"], serde_json::json!([]));
    assert_eq!(cut["check"]["summary"]["truncated"], true);
    assert_eq!(full["diagrams"][0]["codes"], cut["diagrams"][0]["codes"]);
    for svg in ["broken.svg", "power.svg"] {
        assert_eq!(folder.read(&format!("full/{svg}")), folder.read(&format!("cut/{svg}")), "{svg}");
    }
    // An SVG that cannot be written fails the run, however short the list.
    folder
        .file(
            "ok/good.lcf",
            "labcraft 1

fn good() -> () {}
",
        )
        .file(
            "ok/other.lcf",
            "labcraft 1

fn other() -> () {}
",
        );
    fs::create_dir_all(folder.0.join("o/good.svg")).unwrap();
    let (exit, document) = folder.json(&["--svg", "--out", "o", "ok", "--max-report", "0"]);
    assert_eq!((exit, document["status"].as_str()), (1, Some("error")));
    assert!(document["diagrams"][0].get("svg").is_none() && document["diagrams"][1]["svg"] == "o/other.svg", "{document}");
}

/// A function that is not drawn lists at most 32 diagnostics, then how many are left out; its places are those of the
/// folder, whatever the current folder.
#[test]
fn a_function_that_is_not_drawn_lists_its_first_diagnostics_from_its_folder() {
    let folder = Folder::new("lines");
    let lines: String = (0..40)
        .map(|index| {
            format!(
                "    v = core.neg({index}.0)
"
            )
        })
        .collect();
    folder.file(
        "lib/sub/many.lcf",
        format!(
            "labcraft 1

use core

fn many() -> () {{
{lines}}}
"
        ),
    );
    let output = folder.run(&["--svg", "--out", "d", "lib"]);
    assert_eq!(output.status.code(), Some(1));
    let many = folder.read("d/sub/many.svg");
    assert_eq!(many.matches("<g data-code=\"LC2012\">").count(), 32, "{many}");
    assert!(many.contains(">7 more</text>") && many.contains(">sub/many.lcf:7:") && many.contains(" data-function=\"sub.many\""), "{many}");
    let again = run_in(&folder.0.join("lib/sub"), &["--svg", "--out", "../../again", ".."]);
    assert_eq!(again.status.code(), Some(1));
    assert_eq!(folder.read("again/sub/many.svg"), many);
}

/// A mark draws the path of the reader it names, not every path of its value: an SVG grows with its errors and its
/// readers, not with their product.
#[test]
fn a_mark_draws_one_path_and_the_svg_stays_small() {
    let folder = Folder::new("fan");
    let lines: String = (0..400)
        .map(|index| {
            format!(
                "    n{index} = core.add(a, c)
"
            )
        })
        .collect();
    folder.file(
        "fan/fan.lcf",
        format!(
            "labcraft 1

use core

fn fan(a: f64[V], c: f64[A]) -> () {{
{lines}}}
"
        ),
    );
    let output = folder.run(&["--svg", "--out", "d", "fan"]);
    assert_eq!(output.status.code(), Some(0), "{}", String::from_utf8_lossy(&output.stdout));
    let fan = folder.read("d/fan.svg");
    // The first 32 errors are marked, each with its two wires.
    assert_eq!(fan.matches("<g data-code=\"LC3002\">").count(), 32);
    let marks = &fan[fan.find("<g data-code").unwrap()..];
    assert_eq!(marks.matches("<path").count(), 64, "{}", &marks[..2000.min(marks.len())]);
}

/// Two files of one name, a name that is not one of the language, and an error that no drawing marks.
#[test]
fn every_function_found_is_drawn_and_every_error_counts() {
    let folder = Folder::new("names");
    folder
        .file(
            "lib/a/b.lcf",
            "labcraft 1

fn b() -> () {}
",
        )
        .file(
            "lib/a.b.lcf",
            "labcraft 1

fn b() -> () {}
",
        );
    folder.file(
        "lib/my-lib/f.lcf",
        "labcraft 1

fn f() -> () {}
",
    );
    let (_, document) = folder.json(&["--svg", "--out", "d", "lib"]);
    let drawn: Vec<(&str, &str)> =
        document["diagrams"].as_array().unwrap().iter().map(|entry| (entry["function"].as_str().unwrap(), entry["svg"].as_str().unwrap())).collect();
    assert_eq!(drawn, [("a.b", "d/a.b.svg"), ("a.b", "d/a/b.svg"), ("my-lib.f", "d/my-lib/f.svg")]);
    let (_, document) = folder.json(&["--svg", "--out", "e", "lib", "my-lib.f", "a.b"]);
    assert_eq!(document["summary"]["functions"], 3, "{document}");
    // Every function drawn, and an error in a file of types that no drawing marks: exit 1.
    let good = Folder::new("unmarked");
    good.file(
        "lib/f.lcf",
        "labcraft 1

fn f() -> () {}
",
    )
    .file(
        "lib/t.lct",
        "labcraft 1

type t = 
",
    );
    let (exit, document) = good.json(&["--svg", "--out", "d", "lib"]);
    assert_eq!((exit, document["summary"]["not_drawn"].as_u64(), document["status"].as_str()), (1, Some(0), Some("error")), "{document}");
}

/// `LC7005` (notation 2.1, cli.md 5): `y` placed over `ab` and `cd`, which do not touch each other. `core.add` is a
/// D of 16 × 32 (spec A.1): `y` spans 100 to 116 across and 40 to 72 down, `ab` 110 to 126 and 20 to 52, `cd` 110 to
/// 126 and 60 to 92. From the left, `y` comes first; `ab` overlaps it, and so does `cd` (60 is above 72), and neither
/// overlaps the other (52 is above 60): two warnings, at the entries of `ab` and `cd`, lines 12 and 13 (1 `labcraft`,
/// 3 `use`, 5 `fn`, 6 to 8 the body, 9 `}`, 11 `layout {`, 12 `ab`, 13 `cd`, 14 `y`). Warnings: the function is drawn,
/// exit 0.
#[test]
fn nodes_that_the_file_places_one_over_the_other_are_drawn_and_warned() {
    let folder = Folder::new("overlap");
    folder.file(
        "lib/sum4.lcf",
        "labcraft 1\n\nuse core\n\nfn sum4(a: f64, b: f64, c: f64, d: f64) -> (y: f64) {\n    ab = core.add(a, b)\n    cd = core.add(c, d)\n    \
         y = core.add(ab, cd)\n}\n\nlayout {\n    node ab at (110, 20)\n    node cd at (110, 60)\n    node y at (100, 40)\n}\n",
    );
    let output = folder.run(&["--svg", "--out", "diagrams", "lib"]);
    assert_eq!(output.status.code(), Some(0));
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("lib/sum4.lcf:12:5: warning[LC7005]: node `ab` overlaps node `y`"), "{text}");
    assert!(text.contains("lib/sum4.lcf:13:5: warning[LC7005]: node `cd` overlaps node `y`"), "{text}");
    assert_eq!(text.matches("LC7005").count(), 2, "{text}");
    assert!(text.ends_with("\ndiagram: 1 function, 1 drawn, 0 not drawn: 0 errors, 2 warnings\n"), "{text}");
}

/// #284: a value read first as an order (`after:`), then as a value, shows its value after a run. By hand: `a` is
/// 2.0 + 1.0 = 3.0.
#[test]
fn a_value_read_first_as_an_order_shows_its_value() {
    let folder = Folder::new("trace-order");
    folder.file(
        "lib/ordered.lcf",
        "labcraft 1\n\nuse core\n\nfn ordered(x: f64 = 2.0, w: f64 = 3.0) -> (y: f64, z: f64) {\n    a = core.add(x, 1.0)\n    \
         y = core.mul(w, 2.0, after: a)\n    z = core.neg(a)\n}\n",
    );
    let ran = Command::new(env!("CARGO_BIN_EXE_labcraft-cli")).current_dir(&folder.0).args(["run", "lib", "ordered"]).output().unwrap();
    assert_eq!(ran.status.code(), Some(0), "{}", String::from_utf8_lossy(&ran.stderr));
    let (exit, document) = folder.json(&["--svg", "--out", "d", "--trace", "lib/.labcraft/runs/ordered.trace.jsonl", "lib", "ordered"]);
    assert_eq!(exit, 0, "{document}");
    let svg = folder.read("d/ordered.svg");
    assert!(svg.contains("<g data-value=\"a\"><title>3.0</title>"), "{svg}");
}

const DOUBLE: &str = "labcraft 1\n\nuse core\n\nfn double(x: f64 = 2.0) -> (y: f64) {\n    y = core.add(x, x)\n}\n";
const HALF: &str = "labcraft 1\n\nuse core\n\nfn half(x: f64 = 3.0) -> (y: f64) {\n    y = core.div(x, 2.0)\n}\n";

/// `--trace` (`docs/cli.md`, 7.3 to 7.5): the values of the last run on the wires, each in a `<g data-value>` whose
/// `<title>` holds the value as the trace gives it; the `trace` part of the report; a trace that no longer matches its
/// files, a trace file that is missing, and the trace of another function, none of which changes the exit code. By hand:
/// `double` with its default, 2.0, gives 2.0 + 2.0 = 4.0.
#[test]
fn the_values_of_a_run_are_drawn_on_the_wires() {
    let folder = Folder::new("trace");
    folder.file("lib/double.lcf", DOUBLE).file("lib/half.lcf", HALF);
    let ran = Command::new(env!("CARGO_BIN_EXE_labcraft-cli")).current_dir(&folder.0).args(["run", "lib", "double"]).output().unwrap();
    assert_eq!(ran.status.code(), Some(0), "{}", String::from_utf8_lossy(&ran.stderr));
    let trace = "lib/.labcraft/runs/double.trace.jsonl";
    let (exit, document) = folder.json(&["--svg", "--out", "d", "--trace", trace, "lib", "double"]);
    assert_eq!(exit, 0, "{document}");
    assert_eq!(
        document["trace"],
        serde_json::json!({ "file": trace, "events": 3, "status": "ok", "cut": false, "stale": [], "ignored": 0 }),
        "{document}"
    );
    let svg = folder.read("d/double.svg");
    assert!(svg.contains("<g data-value=\"y\"><title>4.0</title>"), "{svg}");
    assert!(svg.contains("<g data-value=\"x\"><title>2.0</title>"), "{svg}");
    // The image grows by no banner: the run ended well and its files are the same.
    assert!(svg.contains("viewBox=\"0 0 "), "{svg}");
    // The same SVG from the folder itself, though the run named its files from the folder above (cli.md 7.2).
    let inside = Command::new(env!("CARGO_BIN_EXE_labcraft-cli"))
        .current_dir(folder.0.join("lib"))
        .args(["diagram", "--svg", "--out", "../e", "--trace", ".labcraft/runs/double.trace.jsonl", ".", "double"])
        .output()
        .unwrap();
    assert_eq!(inside.status.code(), Some(0), "{}", String::from_utf8_lossy(&inside.stdout));
    assert_eq!(folder.read("e/double.svg"), svg);
    // The line of the trace in the human-readable report (cli.md 7.5).
    let text = String::from_utf8(folder.run(&["--svg", "--out", "d", "--trace", trace, "lib", "double"]).stdout).unwrap();
    assert!(text.contains(&format!("trace: {trace}, 3 events, ok\n")), "{text}");

    // The file changed since the run: its values are muted, and the banner names it, from the folder.
    folder.file("lib/double.lcf", DOUBLE.replace("2.0", "3.0"));
    let (exit, document) = folder.json(&["--svg", "--out", "d", "--trace", trace, "lib", "double"]);
    assert_eq!((exit, &document["trace"]["stale"]), (0, &serde_json::json!(["double.lcf"])), "{document}");
    let svg = folder.read("d/double.svg");
    assert!(svg.contains("`double.lcf` has changed since this run") && svg.contains("stroke-dasharray: 3 2"), "{svg}");

    // A missing file, and the trace of another function: a warning each, the function drawn without values.
    let (exit, document) = folder.json(&["--svg", "--out", "d", "--trace", "lib/none.jsonl", "lib", "double"]);
    assert_eq!((exit, codes(&document)), (0, vec!["LC7101".to_owned()]), "{document}");
    let (exit, document) = folder.json(&["--svg", "--out", "d", "--trace", trace, "lib", "half"]);
    assert_eq!((exit, codes(&document)), (0, vec!["LC7102".to_owned()]), "{document}");
    assert!(!folder.read("d/half.svg").contains("data-value"));
    // A function that is not drawn: no values, but its trace is still read and judged.
    folder.file("lib/double.lcf", "labcraft 1\n\nfn double(x: f64 = 2.0) -> (y: f64) {\n    y = x\n    y = x\n}\n");
    let (_, document) = folder.json(&["--svg", "--out", "d", "--trace", trace, "lib", "double"]);
    assert_eq!(
        (&document["trace"]["events"], &document["trace"]["stale"]),
        (&serde_json::json!(3), &serde_json::json!(["double.lcf"])),
        "{document}"
    );
}
