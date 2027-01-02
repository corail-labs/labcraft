//! The session of `engine` on the disk, with the libraries shipped with LabCraft and `labcraft-visa`: what its commands
//! give is what the command line gives, and what the documents say. Expected values are written by hand from
//! `libs/visa/sim/*.toml`, `libs/visa/simulation.md` (sections 2, 3, 9) and appendix A of the spec.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use labcraft_cli::disk::Disk;
use labcraft_engine::{Config, Session};
use labcraft_types::{Limits, WireName};
use serde_json::{Value, json};

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").canonicalize().unwrap()
}

/// A session on `examples/`, on a thread as large as the work needs, as the apps run it.
fn on_examples<T: Send>(work: impl FnOnce(&mut Session) -> T + Send) -> T {
    on_examples_with(Limits::default(), work)
}

/// [`on_examples`], with the limits of a user.
fn on_examples_with<T: Send>(limits: Limits, work: impl FnOnce(&mut Session) -> T + Send) -> T {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(labcraft_format::STACK_SIZE)
            .spawn_scoped(scope, || {
                let config = Config {
                    root: repository().join("examples"),
                    lib_paths: Vec::new(),
                    limits,
                    shipped: labcraft_cli::shipped(),
                    natives: labcraft_libs::natives(),
                    clock: Arc::new(labcraft_engine::Still),
                    process: 0,
                };
                let mut session = Session::new(Arc::new(Disk), config, true).unwrap();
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

#[test]
fn library_check_gives_what_labcraft_cli_check_json_gives() {
    let output =
        Command::new(env!("CARGO_BIN_EXE_labcraft-cli")).args(["check", "--json", "."]).current_dir(repository().join("examples")).output().unwrap();
    let from_the_command_line: Value = serde_json::from_slice(&output.stdout).unwrap();
    let from_the_session = on_examples(|session| ok(session, "library.check", json!({})));
    assert_eq!(from_the_session, from_the_command_line);
    assert_eq!(from_the_session["status"], "ok", "{from_the_session}");
}

/// #439: a shipped file is read with the limits that `check` gives it, not those of the user. `libs/visa/open.lcf` is
/// larger than 1 KiB, and `visa.open` is still listed, as `check` still accepts a
/// call to it; the entries of `visa` are those of a session with the default limits.
#[test]
fn functions_list_gives_the_shipped_libraries_whatever_the_limits_of_the_user() {
    let open = std::fs::metadata(repository().join("libs").join("visa").join("open.lcf")).unwrap().len();
    let mut limits = Limits::default();
    limits.max_file_size = 1024;
    assert!(open > limits.max_file_size, "open.lcf is {open} bytes");
    let listed = on_examples_with(limits, |session| ok(session, "functions.list", json!({ "library": "visa" })));
    let names: Vec<&str> = listed["entries"].as_array().unwrap().iter().filter_map(|entry| entry["name"].as_str()).collect();
    assert!(names.contains(&"visa.open"), "{names:?}");
    assert_eq!(listed, on_examples(|session| ok(session, "functions.list", json!({ "library": "visa" }))));
}

#[test]
fn functions_list_writes_visa_and_scpi_as_appendix_a_does() {
    let listed = on_examples(|session| ok(session, "functions.list", json!({ "library": "visa" })));
    let open = listed["entries"].as_array().unwrap().iter().find(|entry| entry["name"] == "visa.open").unwrap();
    assert_eq!(
        open["signature"],
        "fn visa.open(resource: string, timeout: duration = 2 s, err: error = none) -> (session: visa.Session, err: error)"
    );
    // The first line of its documentation comment (`libs/visa/open.lcf`).
    assert_eq!(open["doc"], "Opens a session on the instrument with that name; on any failure, the session is `Closed`.");
    assert_eq!(
        open["categories"],
        json!(["io.closed", "io.invalid_text", "io.timeout", "io.unsupported", "visa.invalid_session", "visa.resource_not_found"]),
        "the categories of its manifest"
    );
    let close = listed["entries"].as_array().unwrap().iter().find(|entry| entry["name"] == "visa.close").unwrap();
    assert_eq!(close.get("always"), None, "written in LabCraft: no function of `visa` is `always`");
    let session = listed["entries"].as_array().unwrap().iter().find(|entry| entry["name"] == "visa.Session").unwrap();
    assert_eq!(
        (session["kind"].as_str(), session["signature"].as_str()),
        (Some("type"), Some("type visa.Session = enum { Closed, Tcp(net.connection), Serial(serial.port), Simulated(visa.sim.instrument) }"))
    );
    let scpi = on_examples(|session| ok(session, "functions.list", json!({ "library": "scpi", "filter": "query_f64" })));
    assert_eq!(
        scpi["entries"][0]["signature"],
        "fn scpi.query_f64(session: visa.Session, command: string, err: error = none) -> (session: visa.Session, value: f64, err: error)"
    );
    let own = on_examples(|session| ok(session, "functions.list", json!({ "library": "dmm_driver" })));
    assert_eq!(
        own["entries"][0]["signature"],
        "fn dmm_driver.read_dc_volts(session: visa.Session, err: error = none) -> (volts: f64[V], session: visa.Session, err: error)"
    );
}

#[test]
fn simulation_describe_says_what_a_shipped_file_defines() {
    let described = on_examples(|session| ok(session, "simulation.describe", json!({ "path": "<labcraft>/visa/sim/dmm-230V.toml" })));
    // `idn` as given, `latency_ms` 0 by default (simulation.md 2); the value at 0 ms is `value`, since `start_ms` and
    // `settle_ms` are 0 (section 3).
    let instrument = json!({
        "resource": "SIM::DMM0",
        "idn": "SIM,DMM,0,1.0",
        "latency_ms": 0.0,
        "queries": [{ "query": "MEAS:VOLT:DC?", "reads": { "quantity": "voltage", "value_at_0_ms": 230.0, "noise": 0.05 } }],
        "set": [],
        "accept": [],
        "faults": { "timeout": [], "error_on": [], "error_queue": [] }
    });
    assert_eq!(
        described,
        json!({ "file": "<labcraft>/visa/sim/dmm-230V.toml", "parts": [{ "library": "visa", "description": { "instruments": [instrument] } }] })
    );
    let faulty = on_examples(|session| ok(session, "simulation.describe", json!({ "path": "<labcraft>/visa/sim/dmm-scpi-error.toml" })));
    let instrument = &faulty["parts"][0]["description"]["instruments"][0];
    assert_eq!(instrument["idn"], "SIM,SIM::DMM0,0,1.0", "the default of `idn`");
    assert_eq!(
        instrument["faults"]["error_queue"],
        json!([{ "code": -221, "message": "Settings conflict" }, { "code": -113, "message": "Undefined header" }])
    );
}

#[test]
fn project_describe_lists_the_shipped_simulation_files_with_their_resources() {
    // Once the first check has ended: until then, the summary says `pending` and no file says what it declares.
    let described = on_examples(|session| {
        ok(session, "library.check", json!({}));
        ok(session, "project.describe", json!({}))
    });
    assert_eq!(described["summary"]["errors"], 0, "{}", described["summary"]);
    let simulations = described["simulations"].as_array().unwrap();
    let bench = simulations.iter().find(|file| file["file"] == "<labcraft>/visa/sim/bench.toml").unwrap();
    assert_eq!(bench["resources"], json!(["SIM::DMM0", "SIM::PSU0", "SIM::RELAY0"]));
    let shipped = simulations.iter().filter(|file| file["file"].as_str().is_some_and(|file| file.starts_with("<labcraft>/visa/sim/"))).count();
    assert_eq!(shipped, 15, "the files of libs/visa/sim");
    // The project's own: the two simulated servers of `examples/modbus_tcp`, one endpoint each.
    for name in ["modbus_tcp/exception.toml", "modbus_tcp/server.toml"] {
        let own = simulations.iter().find(|file| file["file"] == name).unwrap_or_else(|| panic!("{name}: {simulations:?}"));
        assert_eq!(own["resources"], json!(["tcp:10.0.0.7:502"]), "{name}");
    }
    // And the bench of `first_bench`: a server of `net` and a supply of `visa`, in an order that commands.md does not set.
    let bench = simulations.iter().find(|file| file["file"] == "first_bench.toml").unwrap_or_else(|| panic!("{simulations:?}"));
    let mut resources: Vec<&str> = bench["resources"].as_array().unwrap().iter().map(|resource| resource.as_str().unwrap()).collect();
    resources.sort_unstable();
    assert_eq!(resources, ["ASRL3::INSTR", "tcp:10.0.0.7:502"]);
    // And the supply of `soak` (acceptance-0.6.0, common conditions), under the name its program opens.
    let supply = simulations.iter().find(|file| file["file"] == "soak/supply.toml").unwrap_or_else(|| panic!("{simulations:?}"));
    assert_eq!(supply["resources"], json!(["ASRL3::INSTR"]));
    // And the two of `soak_bench` (acceptance-0.7.0, scenarios 1 and 3), on the same name.
    for name in ["soak_bench/supply.toml", "soak_bench/supply_hang.toml"] {
        let supply = simulations.iter().find(|file| file["file"] == name).unwrap_or_else(|| panic!("{name}: {simulations:?}"));
        assert_eq!(supply["resources"], json!(["ASRL3::INSTR"]), "{name}");
    }
    assert_eq!(simulations.len(), 21, "nothing else");
    let root = described["libraries"].as_array().unwrap().iter().find(|library| library["folder"] == ".").unwrap();
    let check_voltage = root["files"].as_array().unwrap().iter().find(|file| file["file"] == "check_voltage.lcf").unwrap();
    assert_eq!(check_voltage["declares"], json!({ "function": "check_voltage" }));
}

/// An endpoint that two libraries describe (cli.md 6.6, `LC8112`): `simulation.describe` gives the diagnostic a run refuses
/// the file with, at the value of the second, line 5 by counting, and `project.describe` says the file is not valid.
#[test]
fn the_descriptions_of_a_file_say_an_endpoint_that_two_libraries_describe() {
    let memory = examples_in_memory();
    memory.put("/p/twice.toml", "[[visa.instrument]]\nresource = \"ASRL3::INSTR\"\n\n[[serial.device]]\nendpoint = \"serial:COM3\"\n");
    let (described, project) = std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(labcraft_format::STACK_SIZE)
            .spawn_scoped(scope, || {
                let config = Config {
                    root: PathBuf::from("/p"),
                    lib_paths: Vec::new(),
                    limits: Limits::default(),
                    shipped: labcraft_cli::shipped(),
                    natives: labcraft_libs::natives(),
                    clock: Arc::new(labcraft_engine::Still),
                    process: 0,
                };
                let workspace: Arc<dyn labcraft_engine::Workspace> = memory.clone();
                let mut session = Session::new(workspace, config, true).unwrap();
                (ok(&mut session, "simulation.describe", json!({ "path": "twice.toml" })), ok(&mut session, "project.describe", json!({})))
            })
            .unwrap()
            .join()
            .unwrap()
    });
    let diagnostics = described["diagnostics"].as_array().unwrap_or_else(|| panic!("{described}"));
    assert_eq!(diagnostics.len(), 1, "{described}");
    assert_eq!((&diagnostics[0]["code"], &diagnostics[0]["span"]["start"]["line"]), (&json!("LC8112"), &json!(5)));
    let simulations = project["simulations"].as_array().unwrap();
    let twice = simulations.iter().find(|file| file["file"] == "twice.toml").unwrap_or_else(|| panic!("{simulations:?}"));
    assert_eq!(twice["valid"], false);
    let server = simulations.iter().find(|file| file["file"] == "modbus_tcp/server.toml").unwrap();
    assert_eq!(server["valid"], true, "a file of one library per endpoint");
}

/// A run on the disk (commands.md 7 and 8), in a folder of its own, out of the repository: the report of scenario 1 on
/// `check_voltage` against `dmm-230V.toml`, whose reading `tests/acceptance/runs/noise.py` gives (`230.071217`), and a
/// second run whose trace replaces the first while a reader holds it open, as the viewer does.
#[test]
fn a_run_on_the_disk_writes_its_trace_and_replaces_one_being_read() {
    let folder = std::env::temp_dir().join(format!("labcraft-cli-run-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    for file in ["check_voltage.lcf", "Verdict.lct"] {
        std::fs::copy(repository().join("examples").join(file), folder.join(file)).unwrap();
    }
    let root = folder.clone();
    let reports = std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(labcraft_format::STACK_SIZE)
            .spawn_scoped(scope, || {
                let config = Config {
                    root,
                    lib_paths: Vec::new(),
                    limits: Limits::default(),
                    shipped: labcraft_cli::shipped(),
                    natives: labcraft_libs::natives(),
                    clock: Arc::new(labcraft_engine::Still),
                    process: std::process::id(),
                };
                let mut session = Session::new(Arc::new(Disk), config, false).unwrap();
                let params = json!({ "function": "check_voltage", "sim": "<labcraft>/visa/sim/dmm-230V.toml", "args": { "resource": "SIM::DMM0" } });
                let first = ok(&mut session, "run.start", params.clone());
                let reader = labcraft_engine::Workspace::open(&Disk, &session.root().join(".labcraft/runs/check_voltage.trace.jsonl"), 0).unwrap();
                let second = ok(&mut session, "run.start", params);
                drop(reader);
                (first, second)
            })
            .unwrap()
            .join()
            .unwrap()
    });
    let (first, second) = reports;
    assert_eq!(first["status"], "ok", "{first}");
    assert_eq!(first["outputs"][1], json!({ "name": "voltage", "type": "f64[V]", "value": "230.071217 V" }));
    assert_eq!(second["trace"]["file"], ".labcraft/runs/check_voltage.trace.jsonl");
    assert!(second["trace"].get("error").is_none(), "renamed over the trace held open: {second}");
    let trace = std::fs::read_to_string(folder.join(".labcraft/runs/check_voltage.trace.jsonl")).unwrap();
    assert!(trace.starts_with("{\"schema\":\"labcraft-trace/1\",\"run\":\"r2\""), "the last run's trace");
    assert_eq!(std::fs::read_to_string(folder.join(".labcraft/.gitignore")).unwrap(), "*\n!.gitignore\n!config.toml\n");
    // The process holds its lock beside the trace until it lets it go, as the command line does as it ends.
    let lock = format!(".{}.lock", std::process::id());
    assert!(folder.join(".labcraft/runs").join(&lock).is_file(), "{lock}");
    labcraft_engine::runs::let_go();
    let left: Vec<_> = std::fs::read_dir(folder.join(".labcraft/runs")).unwrap().map(|entry| entry.unwrap().file_name()).collect();
    assert_eq!(left.len(), 1, "no `.partial` and no lock left: {left:?}");
    std::fs::remove_dir_all(&folder).unwrap();
}

/// `diagram.svg` gives, in `image`, the SVG that `labcraft-cli diagram --svg` writes, and its report less the paths of
/// the files, in the colours of the types, in one ink and in tabs (commands.md 6.5; decision of the owner, 2026-11-11). The
/// expected SVGs are those that the command line wrote, which other tests compare to the snapshots.
#[test]
fn diagram_svg_gives_the_svgs_that_labcraft_cli_diagram_writes() {
    let out = std::env::temp_dir().join(format!("labcraft-diagram-svg-{}", std::process::id()));
    for (options, given) in [(&[][..], json!({})), (&["--one-ink"], json!({ "one_ink": true })), (&["--arms", "tabs"], json!({ "arms": "tabs" }))] {
        let _ = std::fs::remove_dir_all(&out);
        let output = Command::new(env!("CARGO_BIN_EXE_labcraft-cli"))
            .args(["diagram", "--svg", "--json", "--out"])
            .arg(&out)
            .args(options)
            .arg(".")
            .current_dir(repository().join("examples"))
            .output()
            .unwrap();
        let mut from_the_command_line: Value = serde_json::from_slice(&output.stdout).unwrap();
        let mut params = given;
        params["folder"] = json!(".");
        let mut from_the_session = on_examples(|session| ok(session, "diagram.svg", params));
        let written = from_the_command_line["diagrams"].as_array_mut().unwrap();
        let given = from_the_session["diagrams"].as_array_mut().unwrap();
        assert_eq!(written.len(), given.len());
        assert!(given.len() > 10, "{}", given.len());
        for (written, given) in written.iter_mut().zip(given.iter_mut()) {
            let file = out.join(written["file"].as_str().unwrap()).with_extension("svg");
            let svg = std::fs::read_to_string(&file).unwrap();
            assert_eq!(given["image"].as_str(), Some(svg.as_str()), "{}, {options:?}", written["function"]);
            written.as_object_mut().unwrap().remove("svg");
            given.as_object_mut().unwrap().remove("image");
        }
        assert_eq!(from_the_session, from_the_command_line);
    }
    let _ = std::fs::remove_dir_all(&out);
}

/// What the canvas selects on the drawing of each function of `examples/` is a name that `view.select` takes
/// (commands.md 9.2): each node that has a name, each wire that the drawing names, each terminal of the frame of the
/// function. A name of the drawing that the command refused would make a click select nothing.
#[test]
fn view_select_takes_every_name_that_the_drawings_of_the_examples_give() {
    on_examples(|session| {
        session.with_window();
        ok(session, "view.open", json!({ "folder": "." }));
        let functions: Vec<String> = session.view().functions.iter().map(|listed| listed.function.clone()).collect();
        assert!(functions.len() > 10, "{functions:?}");
        let mut counted = (0, 0, 0);
        let mut lines = 0;
        for function in functions {
            ok(session, "view.show_function", json!({ "function": function }));
            let Some(drawing) = session.view().main.drawing.clone() else { continue };
            let nodes: Vec<String> = drawing.placed.iter().map(|placed| placed.name.clone()).filter(|name| !name.is_empty()).collect();
            let wires: Vec<WireName> = drawing.groups.iter().filter_map(|group| group.wire.as_ref()).flat_map(|wire| wire.named.clone()).collect();
            let terminals: Vec<String> = drawing.hints.iter().filter_map(|hint| hint.selects.clone()).collect();
            counted = (counted.0 + nodes.len(), counted.1 + wires.len(), counted.2 + terminals.len());
            lines += nodes.iter().filter(|name| name.starts_with('@')).count();
            for (part, names) in [("nodes", json!(nodes)), ("wires", json!(wires)), ("terminals", json!(terminals))] {
                for name in names.as_array().into_iter().flatten() {
                    if let Err(error) = session.execute("view.select", &json!({ "function": function, part: [name] })) {
                        panic!("{function}: `{name}` in `{part}`: {}", error.to_json());
                    }
                }
            }
            // All the wires at once, given back by `view.get_state` as they were given.
            let some: Vec<&WireName> = wires.iter().take(1000).collect();
            ok(session, "view.select", json!({ "function": function, "wires": some }));
            let state = ok(session, "view.get_state", json!({}));
            assert_eq!(state["windows"][0]["selection"]["wires"], json!(some), "{function}");
        }
        // Each kind is met: the test would pass on drawings that name nothing; and the nodes named by their line, the
        // three `s` of the arms of `station` among them (commands.md 9.2).
        assert!(counted.0 > 50 && counted.1 > 50 && counted.2 > 20, "{counted:?}");
        assert!(lines >= 3, "{lines} nodes named by their line");
        // The notifier of the arm of the HMI of `soak_bench/`, `quit(asked_to_stop)`: `h.source.quit` (9.2), the
        // `events` named by its line, 55, since `halt` names a node of another loop too.
        ok(session, "view.open", json!({ "folder": "soak_bench" }));
        ok(session, "view.show_function", json!({ "function": "soak_bench" }));
        let Some(drawing) = session.view().main.drawing.clone() else { panic!("soak_bench is not drawn") };
        let wires: Vec<WireName> = drawing.groups.iter().filter_map(|group| group.wire.as_ref()).flat_map(|wire| wire.named.clone()).collect();
        let source = WireName::new("quit -> @55.source.quit");
        assert!(wires.contains(&source), "{wires:?}");
        ok(session, "view.select", json!({ "function": "soak_bench", "wires": [source] }));
    });
}

/// Two notifiers that an `events` waits on, and two arms that yield a value of the same name to its output (#666).
const WAITING: &str = "labcraft 1

fn waiting(setpoint: notifier<f64>, level: notifier<f64>) -> (y: f64) {
    kept = events {
        setpoint(got) => yield got
        level(got) => yield got
    }
    y = kept
}
";

/// The wires of the notifiers of the arms and the two `yield` of one name, as the drawing names them, `view.select`
/// takes them and `view.get_state` gives them back (commands.md 9.2; decision of the owner, 2026-12-09, #666). The names
/// are worked out by hand from 9.2: a notifier by `h.source.` and its name, a `yield` by the output of its structure and,
/// since two arms give `got` to `kept`, by its arm, its patterns as the text writes them.
#[test]
fn view_select_takes_the_source_of_an_arm_and_a_yield_by_its_arm() {
    let memory = Arc::new(labcraft_engine::Memory::new());
    memory.put("/p/waiting.lcf", WAITING);
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(labcraft_format::STACK_SIZE)
            .spawn_scoped(scope, || {
                let config = Config {
                    root: PathBuf::from("/p"),
                    lib_paths: Vec::new(),
                    limits: Limits::default(),
                    shipped: labcraft_cli::shipped(),
                    natives: labcraft_libs::natives(),
                    clock: Arc::new(labcraft_engine::Still),
                    process: 0,
                };
                let workspace: Arc<dyn labcraft_engine::Workspace> = memory.clone();
                let mut session = Session::new(workspace, config, true).unwrap();
                session.with_window();
                ok(&mut session, "view.open", json!({ "folder": "." }));
                ok(&mut session, "view.show_function", json!({ "function": "waiting" }));
                let drawing = session.view().main.drawing.clone().unwrap();
                let mut drawn: Vec<WireName> =
                    drawing.groups.iter().filter_map(|group| group.wire.as_ref()).flat_map(|wire| wire.named.clone()).collect();
                drawn.sort();
                let mut expected = vec![
                    WireName::new("setpoint -> kept.source.setpoint"),
                    WireName::new("level -> kept.source.level"),
                    WireName::in_arm("got -> kept", "setpoint(got)"),
                    WireName::in_arm("got -> kept", "level(got)"),
                    WireName::new("kept -> y"),
                ];
                expected.sort();
                assert_eq!(drawn, expected);
                let given = json!(["setpoint -> kept.source.setpoint", { "wire": "got -> kept", "arm": "level(got)" }, "kept -> y"]);
                assert_eq!(ok(&mut session, "view.select", json!({ "function": "waiting", "wires": given })), json!({ "selected": 3 }));
                let state = ok(&mut session, "view.get_state", json!({}));
                assert_eq!(state["windows"][0]["selection"]["wires"], given);
                // Without its arm, the name is two wires.
                let ambiguous = session.execute("view.select", &json!({ "function": "waiting", "wires": ["got -> kept"] })).unwrap_err();
                assert_eq!((ambiguous.code, ambiguous.parameter.as_deref()), ("edit.ambiguous", Some("wires")));
                let malformed = session.execute("view.select", &json!({ "function": "waiting", "wires": [{ "wire": "got -> kept", "arms": "x" }] }));
                assert_eq!(malformed.unwrap_err().code, "params.invalid");
            })
            .unwrap()
            .join()
            .unwrap();
    });
}

/// The program files of `examples/`, in memory under `/p`, so that a test edits them without touching the repository.
fn examples_in_memory() -> Arc<labcraft_engine::Memory> {
    let memory = Arc::new(labcraft_engine::Memory::new());
    put_folder(&memory, &repository().join("examples"), "/p");
    memory
}

/// The examples, and the library `wiring` of the cases that the editor met on an example of 0.5.0 (`tests/wiring`): a
/// `match` then a `for`, a `for` in an arm, an output bound by a labelled node; the fields of templates (#475); nodes that wait for a `match`, by a
/// value that the `match` gives and by its label (#1067); values that a line of a second name reads, or that an
/// input reads after another one; and outputs of the function that its body reads back (#1102).
fn examples_and_wiring_cases() -> Arc<labcraft_engine::Memory> {
    let memory = examples_in_memory();
    put_folder(&memory, &repository().join("apps/labcraft-cli/tests/wiring"), "/p/wiring");
    memory
}

fn put_folder(memory: &labcraft_engine::Memory, root: &std::path::Path, at: &str) {
    let mut pending = vec![root.to_path_buf()];
    while let Some(folder) = pending.pop() {
        for entry in std::fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|extension| extension == "lcf" || extension == "lct" || extension == "toml") {
                let relative = path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
                memory.put(format!("{at}/{relative}"), std::fs::read(&path).unwrap());
            }
        }
    }
}

/// What a diff of lines shows between `before` and `after`, as git counts it: the lines added and the lines removed,
/// outside a longest sequence of lines that both keep in their order.
fn changed_lines(before: &str, after: &str) -> (Vec<String>, Vec<String>) {
    let (old, new): (Vec<&str>, Vec<&str>) = (before.lines().collect(), after.lines().collect());
    // The length of the longest common sequence of each pair of suffixes.
    let mut longest = vec![vec![0usize; new.len() + 1]; old.len() + 1];
    for i in (0..old.len()).rev() {
        for j in (0..new.len()).rev() {
            longest[i][j] = if old[i] == new[j] { longest[i + 1][j + 1] + 1 } else { longest[i + 1][j].max(longest[i][j + 1]) };
        }
    }
    let (mut added, mut removed) = (Vec::new(), Vec::new());
    let (mut i, mut j) = (0, 0);
    while i < old.len() || j < new.len() {
        if i < old.len() && j < new.len() && old[i] == new[j] {
            (i, j) = (i + 1, j + 1);
        } else if j < new.len() && (i == old.len() || longest[i][j + 1] >= longest[i + 1][j]) {
            added.push(new[j].to_owned());
            j += 1;
        } else {
            removed.push(old[i].to_owned());
            i += 1;
        }
    }
    (added, removed)
}

/// One slot of the wires in a channel, in hundredths: 8 (notation 2.2).
const SLOT: i64 = 800;

/// The pairs of nodes of one body whose boxes overlap, leaving out two that the file places. Touching edges are not an
/// overlap.
fn covered_nodes(drawing: &labcraft_diagram::Drawing) -> Vec<(String, String)> {
    let mut found = Vec::new();
    for (index, one) in drawing.placed.iter().enumerate() {
        for other in drawing.placed.iter().skip(index + 1) {
            if one.body != other.body {
                continue;
            }
            let apart =
                one.x + one.width <= other.x || other.x + other.width <= one.x || one.y + one.height <= other.y || other.y + other.height <= one.y;
            if !apart && (one.at.is_none() || other.at.is_none()) {
                found.push((one.key.clone(), other.key.clone()));
            }
        }
    }
    found
}

/// The nodes that a label lifts off the grid in height: the line of text of a label (`#close:`, notation 3.1) is no
/// whole number of steps of the grid, so a node stacked above a node with a label stands off it (notation 2.1: 24 above
/// what is below, its label included), and so does what stacks above that one, or what is straightened on it, the wire
/// into its first input level with one of them (#279). Worked out from those rules over the drawing, to a fixed point.
fn lifted_by_a_label(drawing: &labcraft_diagram::Drawing, text: &str) -> std::collections::HashSet<String> {
    let labelled = |line: u32| text.lines().nth((line as usize).saturating_sub(1)).is_some_and(|found| found.trim_start().starts_with('#'));
    let mut lifted: std::collections::HashSet<String> = std::collections::HashSet::new();
    loop {
        let before = lifted.len();
        for node in &drawing.placed {
            let stands_over = drawing.placed.iter().any(|below| {
                below.body == node.body
                    && (labelled(below.line) || lifted.contains(&below.key))
                    && below.y > node.y
                    && below.x < node.x + node.width
                    && node.x < below.x + below.width
            });
            let fed = drawing
                .groups
                .iter()
                .filter_map(|group| group.wire.as_ref())
                .any(|wire| wire.to_nodes.contains(&node.key) && wire.from_node.as_ref().is_some_and(|from| lifted.contains(from)));
            if stands_over || fed {
                lifted.insert(node.key.clone());
            }
        }
        if lifted.len() == before {
            return lifted;
        }
    }
}

/// Scenario 5 of `docs/acceptance-m1.md`, point 1: moving one node of a function of `examples/` (and of the wiring cases) changes its entry of
/// `layout` alone, or adds it, with the section when the file had none; a node that the section cannot name gets its
/// label first (commands.md 6.7, `node.move`). And where it goes is where it was in its frame, plus the move (spec 11):
/// the place in its frame of the new drawing is the old one, plus `by`. Each move is undone before the next.
#[test]
fn scenario_5_moving_a_node_changes_one_entry_of_layout() {
    let memory = examples_and_wiring_cases();
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(labcraft_format::STACK_SIZE)
            .spawn_scoped(scope, || {
                let config = Config {
                    root: PathBuf::from("/p"),
                    lib_paths: Vec::new(),
                    limits: Limits::default(),
                    shipped: labcraft_cli::shipped(),
                    natives: labcraft_libs::natives(),
                    clock: Arc::new(labcraft_engine::Still),
                    process: 0,
                };
                let workspace: Arc<dyn labcraft_engine::Workspace> = memory.clone();
                let mut session = Session::new(workspace, config, true).unwrap();
                session.with_window();
                ok(&mut session, "view.open", json!({ "folder": "." }));
                let listed: Vec<(String, String)> = session
                    .view()
                    .functions
                    .iter()
                    .filter(|listed| listed.drawable)
                    .map(|listed| (listed.function.clone(), listed.file.clone()))
                    .collect();
                let (mut moved, mut labels, mut frames_moved, mut wiring_cases) = (0, 0, 0, 0);
                // Down and to the right, then up and to the left, past the top of a small frame (the move that brought a
                // node back to its place in an arm, before the decision of the owner of 2026-11-17).
                for ((function, file), by) in listed.iter().flat_map(|listed| [(listed.clone(), (8, 16)), (listed.clone(), (-16, -40))]) {
                    ok(&mut session, "view.show_function", json!({ "function": function }));
                    let Some(before) = session.view().main.drawing.clone() else { continue };
                    wiring_cases += usize::from(function.starts_with("wiring."));
                    let path = format!("/p/{file}");
                    let text = String::from_utf8(memory.get(&path).unwrap()).unwrap();
                    let lifted = lifted_by_a_label(&before, &text);
                    for (at, placed) in before.placed.iter().enumerate().filter(|(_, placed)| !placed.name.is_empty()) {
                        let result = ok(&mut session, "node.move", json!({ "file": file, "nodes": [placed.name], "by": [by.0, by.1] }));
                        let after_text = String::from_utf8(memory.get(&path).unwrap()).unwrap();
                        let (added, removed) = changed_lines(&text, &after_text);
                        let entry = |line: &String| line.trim_start().starts_with("node ") && line.contains(" at (");
                        let labelled = result["renamed"].as_array().is_some_and(|renamed| !renamed.is_empty());
                        let section = !text.contains("\nlayout {");
                        // The entry, and its label on the line of the node; the section, its end, and a blank line before it.
                        let room = 1 + usize::from(labelled) + if section { 3 } else { 0 };
                        assert!(
                            added.iter().filter(|line| entry(line)).count() == 1 && added.len() <= room,
                            "{function}, {}: added {added:?}",
                            placed.name
                        );
                        assert!(removed.len() <= 1 + usize::from(labelled), "{function}, {}: removed {removed:?}", placed.name);
                        assert!(removed.iter().all(|line| entry(line) || labelled), "{function}, {}: removed {removed:?}", placed.name);
                        // Where it went: in its frame, where it was plus the move, on the nearest point of the grid of 8 of
                        // the frame, the larger coordinate on a tie (notation 2.4, #327). The app tells the session of what
                        // it wrote.
                        session.files_changed();
                        let after = session.view().main.drawing.clone().unwrap();
                        // Found by its label when the move gave it one, which can move its line (commands.md 6.7).
                        let name = result["renamed"][0]["to"].as_str().unwrap_or(&placed.name);
                        let named = |found: &labcraft_diagram::Placed| found.name == name || found.key.rsplit('/').next() == Some(name);
                        let now = after.placed.iter().position(|found| found.body == placed.body && named(found)).unwrap();
                        let unit = |hundredths: i64| (hundredths + 50).div_euclid(100);
                        let near = |units: i64| (units + 4).div_euclid(8) * 8;
                        let (x, y) = before.in_frame(at).unwrap();
                        let (x1, y1) = after.in_frame(now).unwrap();
                        let went = (near(unit(x) + by.0), near(unit(y) + by.1));
                        assert_eq!((unit(x1), unit(y1)), went, "{function}, {}", placed.name);
                        assert_eq!(after.placed[now].at, Some((went.0 * 100, went.1 * 100)));
                        // A node placed automatically is on the grid of its frame (notation 2.2): its column across, and
                        // in height the main chain and what stacks on it or is straightened on it, by whole steps. So the
                        // move takes it exactly by `by`, which is on the grid. Left out in height: what a label lifts
                        // (`lifted_by_a_label`).
                        if placed.at.is_none() {
                            assert_eq!(x.rem_euclid(800), 0, "{function}, {}: placed off the grid across", placed.name);
                            if !lifted.contains(&placed.key) {
                                assert_eq!(y.rem_euclid(800), 0, "{function}, {}: placed off the grid in height", placed.name);
                                assert_eq!(went, (unit(x) + by.0, unit(y) + by.1), "{function}, {}", placed.name);
                            }
                        }
                        // No node covers another, the frame that a structure grows upward included (#192), except two that
                        // the file places, which `LC7005` names.
                        let covered = covered_nodes(&after);
                        assert!(covered.is_empty(), "{function}, {}: {covered:?}", placed.name);
                        // And on the screen: the canvas follows `shift_between` (#266), and the frame of the node stays
                        // where it was once that is counted, so the node goes where it is dropped (decisions of the owner,
                        // 2026-11-17 and 2026-12-17, #724, #755), in the frame of the function too, whose axis follows the
                        // first node of its chain (notation 2.1).
                        let was = before.bodies[placed.body].origin;
                        let shift = labcraft_diagram::shift_between(&before, &after);
                        let landed = (after.bodies[placed.body].origin.0 - shift.0, after.bodies[placed.body].origin.1 - shift.1);
                        // The header of an unfolded `match` that rose takes its selector with it (notation 5.2), whose wire
                        // can need one more slot before the structure: across by a slot of 8 at most, counted, not held
                        // (decision of the owner, 2026-11-23, #192).
                        let risen = |drawing: &labcraft_diagram::Drawing| {
                            drawing.bodies[placed.body].owner.and_then(|owner| drawing.placed.get(owner)).map_or(0, |owner| owner.over)
                        };
                        let header_rose = risen(&after) > risen(&before) && was.1 == landed.1 && (landed.0 - was.0).abs() <= SLOT;
                        if header_rose {
                            frames_moved += usize::from(landed != was);
                        } else {
                            assert_eq!(landed, was, "{function}, {}: its frame moved", placed.name);
                        }
                        // What the canvas follows is a structure that grew, never one that the placement put elsewhere: its
                        // frame parts from that of the function by no more than the structures around the node grew.
                        let from_function = |drawing: &labcraft_diagram::Drawing| drawing.bodies[placed.body].origin.1 - drawing.bodies[0].origin.1;
                        let parted = (from_function(&after) - from_function(&before)).abs();
                        let mut grew = 0;
                        let (mut was_in, mut now_in) = (before.bodies[placed.body].owner, after.bodies[placed.body].owner);
                        while let (Some(was), Some(now)) = (was_in, now_in) {
                            let (was, now) = (&before.placed[was], &after.placed[now]);
                            grew = grew.max((now.height - was.height).abs());
                            (was_in, now_in) = (before.bodies[was.body].owner, after.bodies[now.body].owner);
                        }
                        assert!(parted <= grew, "{function}, {}: its frame parted by {parted}, the structures grew by {grew}", placed.name);
                        ok(&mut session, "history.undo", json!({}));
                        session.files_changed();
                        // The undo of a move takes the canvas back where it was.
                        let undone = session.view().main.drawing.clone().unwrap();
                        assert_eq!(labcraft_diagram::shift_between(&after, &undone), (-shift.0, -shift.1), "{function}, {}: its undo", placed.name);
                        assert_eq!(String::from_utf8(memory.get(&path).unwrap()).unwrap(), text, "undo gives the bytes back");
                        moved += 1;
                        labels += usize::from(labelled);
                    }
                }
                // The three `s` of the arms of `station` are named by their line: they get a label (commands.md 9.2).
                assert!(moved > 50 && labels >= 3, "{moved} nodes moved, {labels} labelled");
                // The ten functions of the wiring cases, each moved down then up.
                assert_eq!(wiring_cases, 20, "the wiring cases are drawn");
                eprintln!("scenario 5: {moved} nodes moved, {labels} labelled, {frames_moved} moved their frame across");
            })
            .unwrap()
            .join()
            .unwrap();
    });
}

/// What the canvas says of a wire while it is drawn is what `wire.connect` does at the drop (notation 2.5, 2.6: the
/// filter is the predicate of the command): on each function of `examples/` and of the wiring cases, a wire between two ports, judged on the
/// drawing by `labcraft_diagram::wiring` from its start, an output, and from its end, an input, which must agree, then
/// given to the command with `replace`, which a drop on a wired input passes, and without it when the canvas says the
/// wire replaces something, which the command then refuses (`wire.occupied`). Every pair of a small function, and of a
/// large one a pair in so many, the same each run. A wire that the canvas takes the command writes, and one that it
/// refuses the command refuses with the same code; each wire written is undone before the next. Three cases are left to
/// the command, which judges again at the drop (architecture 12.4), and counted: an input that takes a family whatever
/// its unit or a type that the call settles, the canvas taking it, where `check` alone knows what the new wire changes
/// downstream; a value whose name the reader sees in another body, which the canvas refuses for the port drawn and the
/// command takes for the value that the name gives; and an argument that no parameter nor field names, which both
/// refuse, each with its own code. A field of a template, given or not, is judged like any input (#475).
/// The source of an arm has no name that a command could take: the canvas alone refuses it (#729).
#[test]
fn the_canvas_judges_a_wire_as_wire_connect_does() {
    let memory = examples_and_wiring_cases();
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(labcraft_format::STACK_SIZE)
            .spawn_scoped(scope, || {
                let config = Config {
                    root: PathBuf::from("/p"),
                    lib_paths: Vec::new(),
                    limits: Limits::default(),
                    shipped: labcraft_cli::shipped(),
                    natives: labcraft_libs::natives(),
                    clock: Arc::new(labcraft_engine::Still),
                    process: 0,
                };
                let workspace: Arc<dyn labcraft_engine::Workspace> = memory.clone();
                let mut session = Session::new(workspace, config, true).unwrap();
                session.with_window();
                ok(&mut session, "view.open", json!({ "folder": "." }));
                let listed: Vec<(String, String)> = session
                    .view()
                    .functions
                    .iter()
                    .filter(|listed| listed.drawable)
                    .map(|listed| (listed.function.clone(), listed.file.clone()))
                    .collect();
                let mut counts: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
                let mut wrong = Vec::new();
                let mut wiring_cases = 0;
                let mut sources = 0;
                for (function, file) in listed {
                    ok(&mut session, "view.show_function", json!({ "function": function }));
                    let Some(drawing) = session.view().main.drawing.clone() else { continue };
                    wiring_cases += usize::from(function.starts_with("wiring."));
                    let path = format!("/p/{file}");
                    let text = String::from_utf8(memory.get(&path).unwrap()).unwrap();
                    let mut pairs = Vec::new();
                    let backward: Vec<Vec<Option<labcraft_diagram::Verdict>>> = (0..drawing.ports.len())
                        .map(|at| if drawing.ports[at].input { labcraft_diagram::wiring(&drawing, at) } else { Vec::new() })
                        .collect();
                    for from in (0..drawing.ports.len()).filter(|&at| !drawing.ports[at].input && !drawing.ports[at].name.is_empty()) {
                        for (to, verdict) in labcraft_diagram::wiring(&drawing, from).into_iter().enumerate() {
                            if let Some(verdict) = verdict {
                                // The source of an arm has no name: no wire starts on it, and no command names it.
                                if drawing.ports[to].name.is_empty() {
                                    let labcraft_diagram::Verdict::Refused { refusal, .. } = &verdict else {
                                        panic!("{function}: the source of an arm takes a wire");
                                    };
                                    assert_eq!(refusal.code, "params.invalid", "{function}");
                                    assert!(backward[to].iter().all(Option::is_none), "{function}");
                                    sources += 1;
                                    continue;
                                }
                                // From the input, the same wire is judged the same.
                                let back = backward[to].get(from).cloned().flatten();
                                assert_eq!(
                                    back.as_ref(),
                                    Some(&verdict),
                                    "{function}: from {} back to {}",
                                    drawing.ports[to].name,
                                    drawing.ports[from].name
                                );
                                pairs.push((from, to, verdict));
                            }
                        }
                    }
                    let named_twice = |name: &str| drawing.ports.iter().filter(|port| !port.input && port.name == name).count() > 1;
                    // Every pair of a small function; of a large one, a pair in so many, the same each run.
                    let step = pairs.len().div_ceil(400).max(1);
                    for (rank, (from_port, to_port, verdict)) in pairs.into_iter().step_by(step).enumerate() {
                        let (source, target) = (&drawing.ports[from_port], &drawing.ports[to_port]);
                        let (from, to) = (source.name.clone(), target.name.clone());
                        // A `yield` is named with its arm (commands.md 9.2).
                        let mut params = json!({ "file": file, "from": from, "to": to, "replace": true });
                        if !target.arm.is_empty() {
                            params["arm"] = json!(target.arm);
                        }
                        // Out of loops, each takes the value out: a carry of its last value or a `collect`, by turns, and a
                        // `collect` out of a `for parallel`, which takes no carry.
                        let passages: Vec<&str> =
                            match &verdict {
                                labcraft_diagram::Verdict::Takes { exits, .. } => exits
                                    .iter()
                                    .map(|&body| {
                                        if rank % 2 == 1 || drawing.bodies.get(body).is_some_and(|found| found.parallel) {
                                            "collect"
                                        } else {
                                            "carry"
                                        }
                                    })
                                    .collect(),
                                labcraft_diagram::Verdict::Refused { .. } => Vec::new(),
                            };
                        let exits = passages.len();
                        if exits > 0 {
                            params["through"] = json!(passages);
                        }
                        let mut given = session.execute("wire.connect", &params);
                        // A wire out of a loop that the canvas refuses for what comes after the passages (a cycle) is
                        // judged with them.
                        if exits == 0
                            && given.as_ref().is_err_and(|error| error.code == "wire.out_of_scope" && error.message.contains("inside a loop"))
                        {
                            params["through"] = json!("collect");
                            given = session.execute("wire.connect", &params);
                        }
                        // Out of loops, the canvas judges the type of the passages once they are chosen.
                        let collects = passages.iter().filter(|passage| **passage == "collect").count();
                        let said = match &verdict {
                            labcraft_diagram::Verdict::Takes { .. } if exits > 0 => {
                                match labcraft_diagram::passage_refusal(&drawing, source, target, collects) {
                                    Some(refusal) => refusal.code.to_owned(),
                                    None => "takes".to_owned(),
                                }
                            }
                            labcraft_diagram::Verdict::Takes { .. } => "takes".to_owned(),
                            labcraft_diagram::Verdict::Refused { refusal, .. } => refusal.code.to_owned(),
                        };
                        let did = match &given {
                            Ok(_) => "takes".to_owned(),
                            Err(error) => error.code.to_owned(),
                        };
                        *counts.entry(format!("{said} / {did}")).or_insert(0) += 1;
                        if exits > 0 && did == "takes" {
                            *counts.entry("through".to_owned()).or_insert(0) += 1;
                        }
                        // Without `replace`, a wire that replaces something is refused, and one that does not is written.
                        if let (labcraft_diagram::Verdict::Takes { replaces: true, exits }, Ok(_)) = (&verdict, &given)
                            && exits.is_empty()
                        {
                            if !given.as_ref().is_ok_and(|result| result["step"].is_null()) {
                                ok(&mut session, "history.undo", json!({}));
                            }
                            let mut params = json!({ "file": file, "from": from, "to": to });
                            if !target.arm.is_empty() {
                                params["arm"] = json!(target.arm);
                            }
                            let plain = session.execute("wire.connect", &params);
                            assert_eq!(
                                plain.as_ref().err().map(|error| error.code),
                                Some("wire.occupied"),
                                "{function}: {from} -> {to} without replace"
                            );
                            *counts.entry("replaces".to_owned()).or_insert(0) += 1;
                            assert_eq!(String::from_utf8(memory.get(&path).unwrap()).unwrap(), text, "nothing written");
                            continue;
                        }
                        // An input of a type variable that another settles takes what meets it (spec 3.4): what the wider
                        // type changes downstream, the command judges.
                        let left = (said == "takes" && did == "wire.type_mismatch" && (target.ty.is_none() || target.meets))
                            || (said == "wire.out_of_scope" && named_twice(&from))
                            // A name of several bodies names none of them out of them (9.2): the editor sends `node.output`.
                            || (did == "edit.ambiguous" && named_twice(&from))
                            // A name of several arms is the one that the reader sees, for the command (9.2).
                            || (said == "wire.cycle" && named_twice(&from))
                            // The template of a `string.format` (`node.template`, a name that no field takes: spec 5.4) is refused by the
                            // command too, with the same code; an argument that no parameter nor field names, by the command
                            // with its own (`edit.unknown`), and any other answer is reported.
                            || (!target.never.is_empty() && !target.name.ends_with(".template") && did == "edit.unknown");
                        if left {
                            *counts.entry("left to the command".to_owned()).or_insert(0) += 1;
                        } else if said != did {
                            let message = given.as_ref().err().map(|error| error.message.clone()).unwrap_or_default();
                            wrong.push(format!("{function}: {from} -> {to}: the canvas says {said}, the command {did} ({message})"));
                        }
                        // A wire that is there already changes nothing, and makes no step.
                        if given.as_ref().is_ok_and(|result| !result["step"].is_null()) {
                            ok(&mut session, "history.undo", json!({}));
                            assert_eq!(String::from_utf8(memory.get(&path).unwrap()).unwrap(), text, "undo gives the bytes back");
                        }
                    }
                }
                eprintln!("{counts:?}");
                assert!(wrong.is_empty(), "{} of {}:\n{}", wrong.len(), counts.values().sum::<usize>(), wrong.join("\n"));
                assert_eq!(wiring_cases, 10, "the ten functions of the wiring cases are drawn");
                assert!(sources > 0, "the examples hold the source of an arm");
                // Each verdict is met, agreed on.
                // A wire out of a loop is no longer refused (commands.md 6.7, `through`): the examples hold few other
                // values out of scope.
                for code in ["takes", "wire.cycle", "wire.type_mismatch"] {
                    assert!(counts.get(&format!("{code} / {code}")).is_some_and(|&count| count > 10), "{code}: {counts:?}");
                }
                // Most wires out of a loop of the sample are of another type than their input: a few are written.
                assert!(counts.get("through").is_some_and(|&count| count > 5), "{counts:?}");
                assert!(counts.get("replaces").is_some_and(|&count| count > 10), "{counts:?}");
            })
            .unwrap()
            .join()
            .unwrap();
    });
}

/// What the canvas says of nodes dragged over another frame is what `node.reframe` does at the drop (notation 2.4,
/// "Moving nodes into another frame"; #208): on each function of `examples/` and of the wiring cases, each named node
/// dropped into each other frame that a command names, judged on the drawing by `labcraft_diagram::reframing`, then given
/// to the command with the frame, and for each value that leaves loops a passage per loop (a `last`, or a `collect` by
/// turns). A move that the canvas takes the command writes, and one that it refuses the command refuses with the same
/// code; a move that the canvas refuses is given a `through` for what the command asks of it first, so that it judges
/// the rest. Each move written is undone before the next. Every pair of a small function, and of a large one a pair in so
/// many, the same each run.
#[test]
fn the_canvas_judges_a_move_into_another_frame_as_node_reframe_does() {
    let memory = examples_and_wiring_cases();
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(labcraft_format::STACK_SIZE)
            .spawn_scoped(scope, || {
                let config = Config {
                    root: PathBuf::from("/p"),
                    lib_paths: Vec::new(),
                    limits: Limits::default(),
                    shipped: labcraft_cli::shipped(),
                    natives: labcraft_libs::natives(),
                    clock: Arc::new(labcraft_engine::Still),
                    process: 0,
                };
                let workspace: Arc<dyn labcraft_engine::Workspace> = memory.clone();
                let mut session = Session::new(workspace, config, true).unwrap();
                session.with_window();
                ok(&mut session, "view.open", json!({ "folder": "." }));
                let listed: Vec<(String, String)> = session
                    .view()
                    .functions
                    .iter()
                    .filter(|listed| listed.drawable)
                    .map(|listed| (listed.function.clone(), listed.file.clone()))
                    .collect();
                let mut counts: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
                let mut wrong = Vec::new();
                for (function, file) in listed {
                    ok(&mut session, "view.show_function", json!({ "function": function }));
                    let Some(drawing) = session.view().main.drawing.clone() else { continue };
                    let path = format!("/p/{file}");
                    let text = String::from_utf8(memory.get(&path).unwrap()).unwrap();
                    // The frames that a command names: the body of the function, and each body of a named structure.
                    let frames: Vec<(usize, Value)> = (0..drawing.bodies.len())
                        .filter_map(|body| match drawing.bodies[body].owner {
                            None => Some((body, json!({}))),
                            Some(owner) => {
                                let structure = &drawing.placed[owner].name;
                                let arm = &drawing.bodies[body].arm;
                                match (structure.is_empty(), arm.is_empty()) {
                                    (true, _) => None,
                                    (false, true) => Some((body, json!({ "inside": structure }))),
                                    (false, false) => Some((body, json!({ "inside": structure, "arm": arm }))),
                                }
                            }
                        })
                        .collect();
                    let mut pairs: Vec<(usize, usize, &Value)> = Vec::new();
                    for (node, placed) in drawing.placed.iter().enumerate().filter(|(_, placed)| !placed.name.is_empty()) {
                        pairs.extend(frames.iter().filter(|(body, _)| *body != placed.body).map(|(body, within)| (node, *body, within)));
                    }
                    let step = pairs.len().div_ceil(300).max(1);
                    for (rank, (node, body, within)) in pairs.into_iter().step_by(step).enumerate() {
                        let verdict = labcraft_diagram::reframing(&drawing, &[node], body);
                        let name = drawing.placed[node].name.clone();
                        let mut params = json!({ "file": file, "nodes": [name] });
                        if let (Some(object), Some(frame)) = (params.as_object_mut(), within.as_object()) {
                            object.extend(frame.clone());
                        }
                        let said = match &verdict {
                            labcraft_diagram::Reframing::Takes { leaving } => {
                                if !leaving.is_empty() {
                                    let through: serde_json::Map<String, Value> = leaving
                                        .iter()
                                        .map(|value| {
                                            let passage = if rank % 2 == 1 { "collect" } else { "last" };
                                            (value.value.clone(), json!(vec![passage; value.exits.len()]))
                                        })
                                        .collect();
                                    params["through"] = Value::Object(through);
                                }
                                "takes".to_owned()
                            }
                            labcraft_diagram::Reframing::Refused(refusal) => refusal.code.to_owned(),
                        };
                        let mut given = session.execute("node.reframe", &params);
                        // A move that the canvas refuses gives no `through`: the command, which judges what leaves a loop
                        // before the cycles, asks for it first. Each value it names leaves by its last value, until it
                        // judges the rest.
                        let mut named = 0;
                        while said != "takes"
                            && named < 16
                            && let Err(error) = &given
                            && let Some(value) = error
                                .message
                                .strip_prefix('`')
                                .and_then(|rest| rest.split_once("` would leave a loop"))
                                .map(|(value, _)| value.to_owned())
                        {
                            params["through"][value] = json!("last");
                            given = session.execute("node.reframe", &params);
                            named += 1;
                        }
                        let did = match &given {
                            Ok(_) => "takes".to_owned(),
                            Err(error) => error.code.to_owned(),
                        };
                        *counts.entry(format!("{said} / {did}")).or_insert(0) += 1;
                        if did == "takes" && params.get("through").is_some() {
                            *counts.entry("through".to_owned()).or_insert(0) += 1;
                        }
                        if said != did {
                            let message = given.as_ref().err().map(|error| error.message.clone()).unwrap_or_default();
                            wrong.push(format!("{function}: {name} into {within}: the canvas says {said}, the command {did} ({message})"));
                        }
                        if given.as_ref().is_ok_and(|result| !result["step"].is_null()) {
                            ok(&mut session, "history.undo", json!({}));
                            assert_eq!(String::from_utf8(memory.get(&path).unwrap()).unwrap(), text, "undo gives the bytes back");
                        }
                    }
                }
                eprintln!("{counts:?}");
                assert!(wrong.is_empty(), "{} of {}:\n{}", wrong.len(), counts.values().sum::<usize>(), wrong.join("\n"));
                // Each verdict is met, agreed on.
                for code in ["takes", "wire.cycle", "params.invalid", "name.taken"] {
                    assert!(counts.get(&format!("{code} / {code}")).is_some_and(|&count| count > 3), "{code}: {counts:?}");
                }
                // A few moves take a value out of a loop, as `through` says.
                assert!(counts.get("through").is_some_and(|&count| count > 3), "{counts:?}");
            })
            .unwrap()
            .join()
            .unwrap();
    });
}

/// #474, with the library `serial` delivered with LabCraft, which no file of the project uses: a constant of it brings
/// its `use`, and the value `serial` takes the suffix of N-14 (R-1), so `check` has no error; when the library holds no
/// `Nope`, `serial.Nope.X` reads the value, written as it is (decision of the owner, 2026-12-03). By hand, from
/// commands.md 9.2 and 6.7 (`constant.add`) and `libs/serial/StopBits.lct` (`One`, `Two`).
#[test]
fn a_constant_of_the_serial_delivered_with_labcraft_brings_its_use() {
    let memory = Arc::new(labcraft_engine::Memory::new());
    memory.put("/p/t.lcf", "labcraft 1\n\nfn t(x: f64) -> (y: f64) {\n    serial = x\n    y = serial\n}\n");
    memory.put("/p/s.lcf", "labcraft 1\n\nfn s(x: f64) -> (y: f64) {\n    serial = x\n    y = serial\n}\n");
    memory.put("/p/u.lcf", "labcraft 1\n\nfn u(x: f64, close: f64) -> (y: f64) {\n    y = x\n}\n");
    let (added, as_is) = std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(labcraft_format::STACK_SIZE)
            .spawn_scoped(scope, || {
                let config = Config {
                    root: PathBuf::from("/p"),
                    lib_paths: Vec::new(),
                    limits: Limits::default(),
                    shipped: labcraft_cli::shipped(),
                    natives: labcraft_libs::natives(),
                    clock: Arc::new(labcraft_engine::Still),
                    process: 0,
                };
                let workspace: Arc<dyn labcraft_engine::Workspace> = memory.clone();
                let mut session = Session::new(workspace, config, true).unwrap();
                let added = ok(&mut session, "constant.add", json!({ "file": "t.lcf", "value": "serial.StopBits.Two" }));
                let as_is = ok(&mut session, "constant.add", json!({ "file": "s.lcf", "value": "serial.Nope.X" }));
                // The longest prefix that names a library: the sub-library `visa.sim`, which no file uses, not `visa`.
                ok(&mut session, "signature.set_default", json!({ "file": "u.lcf", "terminal": "input close", "default": "visa.sim.close" }));
                (added, as_is)
            })
            .unwrap()
            .join()
            .unwrap()
    });
    let text = |path: &str| String::from_utf8(memory.get(path).unwrap_or_default()).unwrap();
    assert_eq!(
        text("/p/t.lcf"),
        "labcraft 1\n\nuse serial\n\nfn t(x: f64) -> (y: f64) {\n    constant = serial.StopBits.Two\n    serial2 = x\n    y = serial2\n}\n"
    );
    assert_eq!(added["renamed"], json!([{ "file": "t.lcf", "from": "serial", "to": "serial2" }]));
    assert_eq!(added["summary"]["errors"], 0, "{added}");
    assert_eq!(text("/p/s.lcf"), "labcraft 1\n\nfn s(x: f64) -> (y: f64) {\n    serial = x\n    constant = serial.Nope.X\n    y = serial\n}\n");
    assert_eq!(as_is["renamed"], json!([]));
    assert_eq!(text("/p/u.lcf"), "labcraft 1\n\nuse visa.sim\n\nfn u(x: f64, close: f64 = visa.sim.close) -> (y: f64) {\n    y = x\n}\n");
}
