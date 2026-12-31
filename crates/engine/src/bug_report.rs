//! The report of a bug, an idea or a question (`docs/commands.md`, 6.8; `docs/ide.md`, 2): its text, and the link that opens
//! an issue of GitHub filled with it. The form of the window and `diagnostics.bug_report` make both here, so that a person and
//! an agent get the same draft. Nothing here opens a link, copies a text or sends anything.

use std::io::Read as _;
use std::path::Path;

use serde_json::{Value, json};

use crate::error::CommandError;
use crate::files::{bytes_of, text_of};
use crate::params::Params;
use crate::paths::{self, Wanted};
use crate::session::Session;
use crate::workspace::Workspace;

/// Where a new issue is written.
const NEW_ISSUE: &str = "https://github.com/corail-labs/labcraft/issues/new";
/// The issue form of a bug (`.github/ISSUE_TEMPLATE/`), whose fields the link fills by their ids.
const BUG_FORM: &str = "bug.yml";
/// The longest address that a link makes *(proposed)*, once encoded again: GitHub sends who is not signed in to a page whose
/// address holds the link, encoded a second time, and answers an error past about 7,000 bytes.
const MAX_LINK: usize = 6_000;
/// A title holds at most this many characters in a link: GitHub takes 256.
const MAX_TITLE: usize = 200;
/// The largest file that a report holds, in bytes *(proposed)*: an issue of GitHub holds 65,536 characters in all.
pub const MAX_FILE: u64 = 40_000;
/// The lines of the journal that a report holds *(proposed)*, the last ones.
pub const JOURNAL_LINES: usize = 50;
/// Those lines hold at most this many bytes in all *(proposed)*: the oldest are left out first.
const MAX_JOURNAL: usize = 14_000;
/// A line of the journal is cut past this many characters *(proposed)*.
const MAX_LINE: usize = 1_000;
/// How much of the end of the journal is read to find those lines.
const JOURNAL_TAIL: u64 = 1 << 20;

/// What an issue says in place of a report that its link does not hold.
const PASTE: &str = "The report is too long for a link. Paste it here.";

/// What an issue of one text says where the picture goes.
const PASTE_PICTURE: &str = "Paste the picture of the window here, in place of this line.";

/// What a report is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Bug,
    Idea,
    Question,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Bug, Kind::Idea, Kind::Question];

    /// As the form and the first line of the report name it.
    pub fn title(self) -> &'static str {
        match self {
            Kind::Bug => "Bug",
            Kind::Idea => "Idea",
            Kind::Question => "Question",
        }
    }

    fn of(name: &str) -> Kind {
        match name {
            "idea" => Kind::Idea,
            "question" => Kind::Question,
            _ => Kind::Bug,
        }
    }
}

/// The computer that a report names, which the app knows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Machine {
    /// The operating system and its version: `Windows 11 (10.0.22631)`.
    pub system: String,
    /// The folder of the user, which a report writes `~`.
    pub home: Option<String>,
}

impl Default for Machine {
    fn default() -> Machine {
        Machine { system: std::env::consts::OS.to_owned(), home: None }
    }
}

/// What the user wrote.
#[derive(Clone, Copy, Debug, Default)]
pub struct Draft<'a> {
    pub kind: Kind,
    pub title: &'a str,
    pub description: &'a str,
    /// How to answer them.
    pub contact: &'a str,
    /// The size of the picture that they paste themselves, in pixels.
    pub picture: Option<[usize; 2]>,
    /// The parts that they ticked, as [`file_part`] and [`journal_part`] write them.
    pub attached: &'a [&'a str],
}

/// A report, ready to leave by the hand of the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    /// The whole of it, the title on its first line.
    pub text: String,
    /// The page of a new issue, filled with it.
    pub link: String,
    /// The link holds all of the text; else the issue says to paste it.
    pub fits: bool,
}

/// The report of `draft` on this computer.
pub fn report(draft: &Draft<'_>, machine: &Machine) -> Report {
    let clean = |text: &str| without_home(text.trim(), machine.home.as_deref());
    let title = clean(&draft.title.split_whitespace().collect::<Vec<_>>().join(" "));
    let title = format!("[{}] {title}", draft.kind.title()).trim_end().to_owned();
    let description = clean(draft.description);
    let version = concat!("LabCraft ", env!("CARGO_PKG_VERSION"));
    let contact = match clean(draft.contact) {
        contact if contact.is_empty() => contact,
        contact => format!("To answer: {contact}"),
    };
    let attached: Vec<String> = draft.attached.iter().map(|part| clean(part)).collect();
    let body = |about: &str, picture: &str| {
        let parts = [description.as_str(), about, contact.as_str(), picture].into_iter().chain(attached.iter().map(String::as_str));
        parts.filter(|part| !part.is_empty()).collect::<Vec<_>>().join("\n\n")
    };
    let about = format!("{version}\n{}", machine.system);
    let size = draft.picture.map(|[width, height]| format!("[A picture of the window, {width} x {height}]"));
    let text = format!("{title}\n\n{}\n", body(&about, size.as_deref().unwrap_or_default()));
    // The title of an issue is on one line, and short.
    let title: String = title.chars().take(MAX_TITLE).collect();
    let on_a_line = format!("{version}, {}", machine.system);
    let link_of = |filled: &str| match draft.kind {
        // Never the field `more` of the form: GitHub loses a picture pasted in a field that the link filled, and the picture,
        // of LabCraft or of the user, is pasted there.
        Kind::Bug => link(&[("template", BUG_FORM), ("title", &title), ("version", &on_a_line), ("description", filled)]),
        Kind::Idea | Kind::Question => link(&[("title", &title), ("body", filled)]),
    };
    let whole = link_of(&match draft.kind {
        Kind::Bug => body("", ""),
        Kind::Idea | Kind::Question => body(&about, draft.picture.map_or("", |_| PASTE_PICTURE)),
    });
    // A title cut is whole in the text alone.
    let fits = encoded_again(&whole) <= MAX_LINK && text.starts_with(&format!("{title}\n"));
    Report { link: if fits { whole } else { link_of(PASTE) }, text, fits }
}

/// The page of a new issue with these fields, those that are empty left out.
fn link(fields: &[(&str, &str)]) -> String {
    let fields: Vec<String> =
        fields.iter().filter(|(_, value)| !value.is_empty()).map(|(name, value)| format!("{name}={}", encoded(value))).collect();
    format!("{NEW_ISSUE}?{}", fields.join("&"))
}

/// A byte that a query takes as it is.
fn is_plain(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~')
}

/// `text` as the value of a field of a query.
fn encoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if is_plain(byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// The length of a link once encoded again.
fn encoded_again(link: &str) -> usize {
    link.bytes().map(|byte| if is_plain(byte) { 1 } else { 3 }).sum()
}

/// The part of a report that holds the text of a file.
pub fn file_part(shown: &str, text: &str) -> String {
    fenced(&format!("{shown}:"), "text", text)
}

/// The part of a report that holds these lines of the journal, the oldest first.
pub fn journal_part(lines: &[String]) -> String {
    match lines.len() {
        0 => "The journal has no line yet.".to_owned(),
        1 => fenced("The last line of the journal:", "json", &lines.concat()),
        count => fenced(&format!("The last {count} lines of the journal:"), "json", &lines.join("\n")),
    }
}

/// `text` in a block of code of Markdown, which nothing in it closes.
fn fenced(title: &str, language: &str, text: &str) -> String {
    let (mut longest, mut run) = (0, 0);
    for c in text.chars() {
        run = if c == '`' { run + 1 } else { 0 };
        longest = longest.max(run);
    }
    let fence = "`".repeat((longest + 1).max(3));
    format!("{title}\n\n{fence}{language}\n{}\n{fence}", text.trim_end_matches(['\n', '\r']))
}

/// `text` with the folder of the user written `~`, whichever way it is written: `C:\Users\me`, `C:/Users/me`, `C:\\Users\\me` as
/// JSON or a constant has it, doubled again for a constant in the journal, `/c/Users/me` of a Unix shell on Windows, and
/// `J%20Doe` in an address. On Windows, where a path has a drive or starts with two separators, in any case.
pub fn without_home(text: &str, home: Option<&str>) -> String {
    let home = home.unwrap_or_default().trim_end_matches(['/', '\\']);
    let home = home.strip_prefix(r"\\?\").unwrap_or(home);
    let shared = home.starts_with(r"\\");
    // A run of separators is one, here and in the text.
    let mut wanted: Vec<char> = home.chars().map(|c| if is_separator(c) { '/' } else { c }).collect();
    wanted.dedup_by(|a, b| *a == '/' && *b == '/');
    let separators = wanted.iter().filter(|c| **c == '/').count();
    if let [drive, ':', rest @ ..] = wanted.as_slice() {
        // A drive alone is no folder of a user.
        if separators == 0 {
            return text.to_owned();
        }
        let of_shell: Vec<char> = ['/', *drive].into_iter().chain(rest.iter().copied()).collect();
        return replaced(&replaced(text, &wanted, true, true), &of_shell, true, true);
    }
    // Nor is a folder at the root.
    if separators < 2 {
        return text.to_owned();
    }
    replaced(text, &wanted, shared, shared)
}

/// `text` with `home` written `~`. `anywhere`: whatever is before it, which is never the start of a longer path.
fn replaced(text: &str, home: &[char], any_case: bool, anywhere: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut before = [None, None];
    while let Some(c) = rest.chars().next() {
        // `/home/me` in `/mnt/home/me` is another folder; the `n` of `\n` is no letter.
        let starts = match before {
            [Some('\\'), Some('n' | 'r' | 't')] => true,
            [_, last] => anywhere || !last.is_some_and(char::is_alphanumeric),
        };
        if let Some(after) = starts.then(|| after_home(rest, home, any_case)).flatten() {
            out.push('~');
            before = [None, Some('~')];
            rest = after;
            continue;
        }
        out.push(c);
        before = [before[1], Some(c)];
        rest = rest.get(c.len_utf8()..).unwrap_or_default();
    }
    out
}

fn is_separator(c: char) -> bool {
    matches!(c, '/' | '\\')
}

/// What follows `home` at the start of `text`, if it is there, whole.
fn after_home<'a>(text: &'a str, home: &[char], any_case: bool) -> Option<&'a str> {
    let mut rest = text;
    for wanted in home {
        let found = rest.chars().next()?;
        rest = if *wanted == '/' {
            is_separator(found).then(|| rest.trim_start_matches(is_separator))?
        } else if found == *wanted || (any_case && found.to_lowercase().eq(wanted.to_lowercase())) {
            rest.get(found.len_utf8()..)?
        } else {
            // As an address writes it.
            let code = encoded(wanted.encode_utf8(&mut [0; 4]));
            let start = rest.get(..code.len()).filter(|start| start.starts_with('%') && start.eq_ignore_ascii_case(&code))?;
            rest.get(start.len()..)?
        };
    }
    // `C:\Users\me2` is the folder of someone else.
    let more = rest.chars().next().is_some_and(|next| next.is_alphanumeric() || matches!(next, '_' | '-'));
    (!more).then_some(rest)
}

/// The last lines of a journal at `path`, the oldest first; none when it does not read.
pub(crate) fn last_lines(ws: &dyn Workspace, path: &Path) -> Vec<String> {
    let Ok(metadata) = ws.metadata(path) else { return Vec::new() };
    let from = metadata.len.saturating_sub(JOURNAL_TAIL);
    let Ok(reader) = ws.open(path, from) else { return Vec::new() };
    let mut bytes = Vec::new();
    if reader.take(JOURNAL_TAIL).read_to_end(&mut bytes).is_err() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&bytes);
    // The first line read may have lost its start.
    text.lines().skip(usize::from(from > 0)).map(str::to_owned).collect()
}

/// What a report holds of `lines`: the last ones, bounded, `home` written `~` before a line is cut, less the settings that only the user reads when an agent asks.
fn kept(lines: &[String], agent: bool, home: Option<&str>) -> Vec<String> {
    let mut left = MAX_JOURNAL;
    let mut out: Vec<String> = Vec::new();
    for line in lines.iter().rev().map(|line| line.trim()).filter(|line| !line.is_empty() && !(agent && names_private_setting(line))) {
        let line = without_home(line, home);
        let mut cut: String = line.chars().take(MAX_LINE).collect();
        if cut.len() < line.len() {
            cut.push('…');
        }
        if out.len() >= JOURNAL_LINES || cut.len() + 1 > left {
            break;
        }
        left -= cut.len() + 1;
        out.push(cut);
    }
    out.reverse();
    out
}

/// Whether a line of the journal is on a setting that an agent does not read (ide.md 8).
fn names_private_setting(line: &str) -> bool {
    let Ok(read) = serde_json::from_str::<Value>(line) else { return true };
    let key = |params: &Value| params.get("key").and_then(Value::as_str).is_some_and(crate::settings::refused_to_agents);
    let params = read.get("params").unwrap_or(&Value::Null);
    key(params) || params.get("params").is_some_and(key)
}

/// `diagnostics.bug_report`. `agent`: an agent asks.
pub(crate) fn command(session: &Session, params: &Params, agent: bool) -> Result<Value, CommandError> {
    let text = |name: &str| params.str(name).unwrap_or_default();
    let mut attached = Vec::new();
    if let Some(file) = params.str("file") {
        let place = paths::judge(&*session.ws, &session.root, file, "file", Wanted::File, true)?;
        if !Path::new(file).extension().is_some_and(|extension| extension == "lcf" || extension == "lct") {
            return Err(CommandError::of("path.invalid", "file", format!("`{file}` is no `.lcf` nor `.lct` file")));
        }
        let (bytes, shown) = bytes_of(session, &place, "file")?;
        if bytes.len() as u64 > MAX_FILE {
            let message = format!("`{shown}` holds {} bytes, and a report at most {MAX_FILE} bytes of a file", bytes.len());
            return Err(CommandError::of("file.too_large", "file", message));
        }
        attached.push(file_part(&shown, &text_of(bytes, "file", &shown)?));
    }
    if params.bool("journal") {
        attached.push(journal_part(&kept(&session.journal_lines(), agent, session.machine().home.as_deref())));
    }
    let machine = session.machine();
    let parts: Vec<&str> = attached.iter().map(String::as_str).collect();
    let draft = Draft {
        kind: Kind::of(text("kind")),
        title: text("title"),
        description: text("description"),
        contact: text("contact"),
        picture: None,
        attached: &parts,
    };
    let Report { text, link, fits } = report(&draft, machine);
    let attached = without_home(&attached.join("\n\n"), machine.home.as_deref());
    // The text once: what is attached ends it.
    let text = text.trim_end().strip_suffix(attached.as_str()).map_or(text.as_str(), str::trim_end).to_owned();
    Ok(json!({ "text": text, "attached": attached, "link": link, "fits": fits }))
}

#[cfg(test)]
mod tests;
