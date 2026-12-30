//! The report of a bug (commands.md 6.8). The texts expected are written by hand; a link is read back by a reader of its own,
//! not by what encoded it.

use std::path::PathBuf;
use std::sync::Arc;

use labcraft_types::Limits;
use serde_json::{Value, json};

use super::{Draft, Kind, MAX_FILE, Machine, journal_part, report, without_home};
use crate::history::Author;
use crate::{Config, Memory, Patient, Session, Shipped, Still, Workspace};

const START: &str = "labcraft 1\n\nfn f(x: f64) -> (y: f64) {\n    y = x\n}\n";

fn machine() -> Machine {
    Machine { system: "Windows 11 (10.0.22631)".to_owned(), home: Some(r"C:\Users\me".to_owned()) }
}

fn session(memory: &Arc<Memory>) -> Session {
    let config = Config {
        root: PathBuf::from("/p"),
        lib_paths: Vec::new(),
        limits: Limits::default(),
        shipped: Shipped::default(),
        natives: Vec::new(),
        clock: Arc::new(Still),
        process: 7,
    };
    let ws: Arc<dyn Workspace> = memory.clone();
    let mut session = Session::new(ws, config, false).unwrap_or_else(|error| panic!("{error:?}"));
    session.with_machine(machine());
    session
}

fn project() -> Arc<Memory> {
    let memory = Arc::new(Memory::new());
    memory.put("/p/f.lcf", START);
    memory
}

/// The fields of a link, as a browser reads them.
fn fields(link: &str) -> Vec<(String, String)> {
    let (page, query) = link.split_once('?').unwrap_or_default();
    assert_eq!(page, "https://github.com/corail-labs/labcraft/issues/new");
    let read = |value: &str| {
        let bytes = value.as_bytes();
        let (mut out, mut at) = (Vec::new(), 0);
        while at < bytes.len() {
            if bytes[at] == b'%' {
                out.push(u8::from_str_radix(value.get(at + 1..at + 3).unwrap(), 16).unwrap());
                at += 3;
            } else {
                out.push(bytes[at]);
                at += 1;
            }
        }
        String::from_utf8(out).unwrap()
    };
    query.split('&').filter_map(|field| field.split_once('=')).map(|(name, value)| (name.to_owned(), read(value))).collect()
}

fn version() -> String {
    format!("LabCraft {}", env!("CARGO_PKG_VERSION"))
}

fn field<'a>(fields: &'a [(String, String)], name: &str) -> &'a str {
    fields.iter().find(|(found, _)| found == name).map_or("", |(_, value)| value)
}

#[test]
fn a_report_has_what_was_written_the_version_and_the_system() {
    let draft = Draft { title: " A wire\nmoves ", description: "J'ai tiré le fil.\n\n50 % & plus\n", contact: "@me", ..Draft::default() };
    let made = report(&draft, &machine());
    let version = version();
    assert_eq!(
        made.text,
        format!("[Bug] A wire moves\n\nJ'ai tiré le fil.\n\n50 % & plus\n\n{version}\nWindows 11 (10.0.22631)\n\nTo answer: @me\n")
    );
    assert!(made.fits);
    let expected = [
        ("template", "bug.yml"),
        ("title", "[Bug] A wire moves"),
        ("version", &format!("{version}, Windows 11 (10.0.22631)")),
        ("description", "J'ai tiré le fil.\n\n50 % & plus\n\nTo answer: @me"),
    ];
    assert_eq!(fields(&made.link), expected.map(|(name, value)| (name.to_owned(), value.to_owned())));
}

#[test]
fn an_idea_and_a_question_fill_an_issue_with_no_form() {
    for (kind, title) in [(Kind::Idea, "[Idea] Zoom"), (Kind::Question, "[Question] Zoom")] {
        let made = report(&Draft { kind, title: "Zoom", description: "With two fingers.", ..Draft::default() }, &machine());
        let body = format!("With two fingers.\n\n{}\nWindows 11 (10.0.22631)", version());
        assert_eq!(fields(&made.link), [("title".to_owned(), title.to_owned()), ("body".to_owned(), body.clone())]);
        assert_eq!(made.text, format!("{title}\n\n{body}\n"));
    }
}

/// GitHub loses a picture pasted in a field of the form that the link filled (tried): the link of a bug leaves `more` empty.
#[test]
fn the_link_leaves_a_place_to_paste_the_picture() {
    let attached = ["f.lcf:\n\n```text\nx\n```", "The journal has no line yet."];
    let draft = Draft { title: "T", description: "It moves.", contact: "@me", picture: Some([1400, 860]), attached: &attached, ..Draft::default() };
    let end = "To answer: @me\n\n[A picture of the window, 1400 x 860]\n\nf.lcf:\n\n```text\nx\n```\n\nThe journal has no line yet.\n";
    let about = format!("{}\nWindows 11 (10.0.22631)", version());

    let bug = report(&draft, &machine());
    assert_eq!(bug.text, format!("[Bug] T\n\nIt moves.\n\n{about}\n\n{end}"));
    let filled = fields(&bug.link);
    assert_eq!(filled.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["template", "title", "version", "description"]);
    let description = "It moves.\n\nTo answer: @me\n\nf.lcf:\n\n```text\nx\n```\n\nThe journal has no line yet.";
    assert_eq!(field(&filled, "description"), description);

    for (kind, name) in [(Kind::Idea, "Idea"), (Kind::Question, "Question")] {
        let made = report(&Draft { kind, ..draft }, &machine());
        assert_eq!(made.text, format!("[{name}] T\n\nIt moves.\n\n{about}\n\n{end}"));
        let body = format!(
            "It moves.\n\n{about}\n\nTo answer: @me\n\nPaste the picture of the window here, in place of this line.\n\n\
             f.lcf:\n\n```text\nx\n```\n\nThe journal has no line yet."
        );
        assert_eq!(field(&fields(&made.link), "body"), body);
    }
}

/// GitHub answered an error for a link of 1,400 letters `é`, each with an end of line, and none for 450 (tried signed out).
#[test]
fn a_report_too_long_for_a_link_says_to_paste_it_and_its_text_is_whole() {
    for (count, fits) in [(300, true), (1_400, false)] {
        let long = "é\n".repeat(count);
        let made = report(&Draft { title: "Long", description: &long, ..Draft::default() }, &machine());
        assert_eq!(made.fits, fits, "{count}");
        assert!(made.text.contains(long.trim_end()));
        let fields = fields(&made.link);
        assert_eq!(field(&fields, "title"), "[Bug] Long");
        assert_eq!(field(&fields, "description").contains("Paste it here"), !fits);
        // Each byte that is not plain takes three in the link, and `%` three more in the page that asks to sign in.
        let again: usize = made.link.bytes().map(|byte| if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) { 1 } else { 3 }).sum();
        assert!(again <= 6_000, "{again}");
    }
    // A title alone, as long as can be: cut in the link, whole in the text.
    let title = "界".repeat(3_000);
    let made = report(&Draft { title: &title, ..Draft::default() }, &machine());
    assert!(!made.fits && made.text.contains(&title) && made.link.len() < 6_000);
}

#[test]
fn the_folder_of_the_user_is_a_tilde() {
    let windows = Some(r"C:\Users\me");
    for (text, expected) in [
        (r"C:\Users\me\bench\a.lcf", r"~\bench\a.lcf"),
        ("c:/users/ME/bench", "~/bench"),
        (r#"{"path":"C:\\Users\\me\\bench"}"#, r#"{"path":"~\\bench"}"#),
        (r"\\?\C:\Users\me\a", r"\\?\~\a"),
        (r"in C:\Users\me.", "in ~."),
        (r"C:\Users\me2\a", r"C:\Users\me2\a"),
        (r"C:\Users\me-old\a", r"C:\Users\me-old\a"),
        ("é C:/Users/me, C:/Users/me", "é ~, ~"),
        // A constant that holds a path, in a line of the journal.
        (r#"v = \"C:\\\\Users\\\\me\\\\data\""#, r#"v = \"~\\\\data\""#),
        (r"see\nC:\\Users\\me", r"see\n~"),
        ("file:///C:/Users/me/a", "file:///~/a"),
        ("/c/Users/me/a, /mnt/c/users/me", "~/a, /mnt~"),
    ] {
        assert_eq!(without_home(text, windows), expected);
    }
    assert_eq!(without_home("file:///C:/Users/J%20Do%c3%a9/a", Some(r"C:\Users\J Doé")), "file:///~/a");
    assert_eq!(without_home(r"\\server\users\me\a and \\\\SERVER\\users\\me", Some(r"\\server\users\me")), r"~\a and ~");
    assert_eq!(without_home(r"D:\me\a D:\men", Some(r"D:\me")), r"~\a D:\men");
    let unix = Some("/home/me/");
    assert_eq!(without_home(r"a\n/home/me/b", unix), r"a\n~/b");
    assert_eq!(without_home("/home/me/a /mnt/home/me/a /home/ME/a", unix), "~/a /mnt/home/me/a /home/ME/a");
    for none in [None, Some(""), Some("/"), Some("/root"), Some(r"C:\")] {
        assert_eq!(without_home("/root/a C:\\ /", none), "/root/a C:\\ /");
    }
}

#[test]
fn a_block_of_code_is_not_closed_by_what_it_holds() {
    let part = journal_part(&["a ```` b".to_owned()]);
    assert_eq!(part, "The last line of the journal:\n\n`````json\na ```` b\n`````");
}

#[test]
fn the_command_gives_the_draft_and_what_is_asked_for_alone() {
    let memory = project();
    let mut session = session(&memory);
    let plain = session.execute("diagnostics.bug_report", &json!({ "title": "T", "description": r"In C:\Users\me\p" })).unwrap();
    assert_eq!(plain["text"], json!(format!("[Bug] T\n\nIn ~\\p\n\n{}\nWindows 11 (10.0.22631)", version())));
    assert_eq!((&plain["attached"], &plain["fits"]), (&json!(""), &json!(true)));
    // No line of the journal: it changes nothing.
    assert_eq!(memory.get("/p/.labcraft/.gitignore"), None);

    let params = json!({ "path": "C:/Users/me/x.lcf", "text": "x" });
    let _ = session.execute("file.write", &params);
    let both = session.execute("diagnostics.bug_report", &json!({ "title": "T", "file": "f.lcf", "journal": true })).unwrap();
    let attached = both["attached"].as_str().unwrap();
    let file = format!("f.lcf:\n\n```text\n{START}```\n\nThe last line of the journal:\n\n```json\n");
    assert!(attached.starts_with(&file), "{attached}");
    assert!(attached.contains("\"file.write\"") && attached.contains("~/x.lcf") && !attached.contains("Users"), "{attached}");
    assert_eq!(both["text"], json!(format!("[Bug] T\n\n{}\nWindows 11 (10.0.22631)", version())), "the attached parts are given once");
    let link = both["link"].as_str().unwrap();
    assert_eq!(field(&fields(link), "description"), attached);
}

#[test]
fn a_file_out_of_the_project_too_large_or_of_another_kind_is_refused() {
    let memory = project();
    memory.put("/p/big.lcf", "x".repeat(MAX_FILE as usize + 1));
    memory.put("/p/sim.toml", "");
    memory.put("/secret.lcf", START);
    let mut session = session(&memory);
    for (file, code) in
        [("../secret.lcf", "path.outside_project"), ("gone.lcf", "path.not_found"), ("big.lcf", "file.too_large"), ("sim.toml", "path.invalid")]
    {
        let refused = session.execute("diagnostics.bug_report", &json!({ "file": file })).unwrap_err();
        assert_eq!(refused.code, code, "{file}: {}", refused.message);
    }
}

#[test]
fn the_journal_gives_its_last_lines_bounded_and_an_agent_none_of_the_settings_it_does_not_read() {
    let memory = project();
    let mut session = session(&memory);
    for at in 0..60 {
        let _ = session.execute("file.write", &json!({ "path": "g.lcf", "text": format!("n{at};"), "check": false }));
    }
    let _ = session.execute("settings.set", &json!({ "key": "ai.enabled", "value": true }));
    let mut lines = |author: &Author| -> Vec<Value> {
        let asked = session.execute_waiting_as(author, "diagnostics.bug_report", &json!({ "journal": true }), &Patient).unwrap();
        let attached = asked["attached"].as_str().unwrap().to_owned();
        assert!(attached.len() < 15_000);
        attached.lines().filter(|line| line.starts_with('{')).map(|line| serde_json::from_str(line).unwrap()).collect()
    };
    let user = lines(&Author::User);
    let agent = lines(&Author::Agent("claude".to_owned()));
    assert!((20..=50).contains(&user.len()), "{}", user.len());
    let last = |lines: &[Value]| lines.last().map(|line| (line["id"].clone(), line["params"]["text"].clone()));
    assert_eq!(last(&agent), Some((json!("file.write"), json!("n59;"))), "the newest are kept");
    assert!(agent.iter().all(|line| line["id"] != json!("settings.set")));
}

#[test]
fn a_line_of_the_journal_is_cut() {
    let memory = project();
    let mut session = session(&memory);
    let _ = session.execute("file.write", &json!({ "path": "g.lcf", "text": "é".repeat(5_000), "check": false }));
    let asked = session.execute("diagnostics.bug_report", &json!({ "journal": true })).unwrap();
    let line = asked["attached"].as_str().unwrap().lines().find(|line| line.starts_with('{')).unwrap().to_owned();
    assert_eq!((line.chars().count(), line.ends_with('…')), (1_001, true));
}
