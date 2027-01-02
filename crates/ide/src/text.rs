//! The `Text` view (ide.md 7; commands.md 9.1; decisions of the owner, 2026-11-21): the file of the function in the
//! monospace face, edited by hand. Its colours come from the lexer of `format`, so that they never disagree with
//! `check`. The text is written when it parses, after a pause of the keys, when the view loses the focus or at `Save`
//! (`text.save`), one step each; one that does not parse stays here, with a banner, and in the recovery folder, and the
//! diagram of the function cannot be edited until it parses again. The diagnostics of the check, and the error of a text
//! that does not parse, are underlined and follow what is typed; completion, hover and definitions come from the language
//! service of [`crate::service`].

use std::sync::Arc;

use craft_keymap::{CommandRef, Keymap};
use egui::{Color32, FontId, RichText};
use kit_i18n::{Said as Kept, says, tf, tl};
use kit_text::lsp_types::GotoDefinitionResponse;
use kit_text::{Action, Code, Highlighter, LanguageService, Published, Span, position_of};
use labcraft_format::{Lexer, TokenKind};
use labcraft_types::{Interner, Limits, Report};

pub use crate::service::Known;
use crate::service::{self, Scanned, Service};
use serde_json::{Value, json};

use crate::context::entry;
use crate::host::{Host, Reply};
use crate::keys;

/// At most this much text is read for the view *(proposed)*: past it, the view says the rest is cut.
pub const MAX_TEXT: usize = 16 * 1024 * 1024;
/// A text longer than this is shown and not written: what `text.save` takes (commands.md 6.7).
pub const MAX_EDIT: usize = labcraft_engine::text::MAX_SAVE;
/// The pause of the keys after which the text is written, in seconds (commands.md 9.1).
pub const PAUSE: f64 = 0.5;

/// What a token is, for its colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    Plain,
    Keyword,
    Name,
    Number,
    Text,
    Comment,
    Doc,
    Punctuation,
    /// A hole, `?` (spec 5.1).
    Hole,
}

/// Each class, in the order of their numbers in a [`Span`].
const CLASSES: [Class; 9] =
    [Class::Plain, Class::Keyword, Class::Name, Class::Number, Class::Text, Class::Comment, Class::Doc, Class::Punctuation, Class::Hole];

/// The colours of the classes *(proposed)*, light and dark.
pub fn colour(class: Class, dark: bool) -> Color32 {
    let (light, night) = match class {
        Class::Plain => (0x1F2328, 0xE6E8EB),
        Class::Keyword => (0x8250DF, 0xC5A3FF),
        Class::Name => (0x1F2328, 0xE6E8EB),
        Class::Number => (0x0550AE, 0x79C0FF),
        Class::Text => (0x0A6E31, 0x7EE2A8),
        Class::Comment => (0x6E7781, 0x8B949E),
        Class::Doc => (0x57606A, 0xA5AFBA),
        Class::Punctuation => (0x57606A, 0xA5AFBA),
        Class::Hole => (0xBC4C00, 0xFFA657),
    };
    let rgb: u32 = if dark { night } else { light };
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

fn class_of(kind: &TokenKind) -> Class {
    match kind {
        TokenKind::Keyword(_) => Class::Keyword,
        TokenKind::Name(_) | TokenKind::DegreeName(_) => Class::Name,
        TokenKind::Int(_) | TokenKind::Based(_) | TokenKind::Float(_) => Class::Number,
        TokenKind::String(_) => Class::Text,
        TokenKind::Comment(_) => Class::Comment,
        TokenKind::Doc(_) => Class::Doc,
        TokenKind::Newline => Class::Plain,
        TokenKind::Question => Class::Hole,
        _ => Class::Punctuation,
    }
}

/// The classes of the text, as byte ranges in order, every byte covered: what follows a lexical error is plain.
pub fn classes(text: &str) -> Vec<(std::ops::Range<usize>, Class)> {
    let mut cursor = Cursor::new(text);
    let mut names = Interner::new();
    let mut report = Report::new(1);
    let mut ranges = Vec::new();
    let mut at = 0;
    for token in Lexer::new(text, &mut names, &mut report) {
        let Ok(token) = token else { break };
        let Some(start) = cursor.offset(token.span.start.line, token.span.start.column) else { break };
        let Some(end) = cursor.offset(token.span.end.line, token.span.end.column) else { break };
        if start < at || end < start {
            break;
        }
        if start > at {
            ranges.push((at..start, Class::Plain));
        }
        if end > start {
            ranges.push((start..end, class_of(&token.kind)));
        }
        at = end;
    }
    if at < text.len() {
        ranges.push((at..text.len(), Class::Plain));
    }
    ranges
}

/// The highlighter of the language: a token never crosses a line (spec 14), so a line is lexed alone, from no state.
#[derive(Clone, Copy, Debug, Default)]
pub struct Lexed;

impl Highlighter for Lexed {
    type State = ();
    const STATELESS: bool = true;

    fn line(&mut self, _: &(), line: &str, spans: &mut Vec<Span>) {
        for (range, class) in classes(line) {
            if class != Class::Plain {
                let class = CLASSES.iter().position(|each| *each == class).and_then(|at| u16::try_from(at).ok()).unwrap_or(0);
                spans.push(Span { range, class });
            }
        }
    }
}

/// The look of the field in a theme: the waves of the diagnostics in the colours of `Problems`.
pub fn style(dark: bool, select: Color32, found: Color32, visuals: &egui::Visuals) -> kit_text_egui::Style {
    let text = colour(Class::Plain, dark);
    kit_text_egui::Style {
        font: FontId::new(13.0, egui::FontFamily::Monospace),
        text,
        classes: CLASSES.iter().map(|class| colour(*class, dark)).collect(),
        selection: select.gamma_multiply(0.35),
        found,
        cursor: text,
        current_line: text.gamma_multiply(0.05),
        gutter: colour(Class::Comment, dark),
        error: visuals.error_fg_color,
        warning: visuals.warn_fg_color,
        info: visuals.hyperlink_color,
    }
}

/// Turns the positions of the lexer (line and column from 1, in characters) into byte offsets, walking the text forward:
/// the tokens come in order, so a whole text costs one walk, even on one long line.
struct Cursor<'a> {
    text: &'a str,
    /// The byte at which each line starts.
    starts: Vec<usize>,
    /// Where the walk is: a line, a column in it, and its byte.
    line: u32,
    column: u32,
    byte: usize,
}

impl<'a> Cursor<'a> {
    fn new(text: &'a str) -> Cursor<'a> {
        let mut starts = vec![0usize];
        starts.extend(text.char_indices().filter(|(_, c)| *c == '\n').map(|(at, _)| at + 1));
        Cursor { text, starts, line: 1, column: 1, byte: 0 }
    }

    /// The byte of the `column`-th character counted from the start of `line`; the end of the text past it.
    fn offset(&mut self, line: u32, column: u32) -> Option<usize> {
        if line != self.line || column < self.column {
            self.byte = *self.starts.get(usize::try_from(line).ok()?.checked_sub(1)?)?;
            self.line = line;
            self.column = 1;
        }
        while self.column < column {
            let Some(c) = self.text.get(self.byte..).and_then(|rest| rest.chars().next()) else {
                return Some(self.text.len());
            };
            self.byte += c.len_utf8();
            self.column += 1;
        }
        Some(self.byte)
    }
}

/// Where the text of the view stands against its file.
#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    /// Written, or not changed.
    Clean,
    /// It does not parse: the file keeps the last text that did, and the diagram cannot be edited.
    Unparsed { message: String, line: Option<u32> },
    /// The file changed while the text was being typed (decision of the owner, 2026-11-21).
    Stale,
    /// `text.save` failed.
    Failed(String),
}

/// What a banner of the view asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    /// "Show the file": the text typed goes, kept in the recovery folder.
    ShowFile,
    /// "Keep my text": it is written over the file.
    KeepText,
    /// The text of the recovery folder comes back in the view.
    TakeBack,
    /// It is removed from the recovery folder.
    Discard,
}

/// What the window marks in a text, and the room that it takes at its top.
pub struct Marks<'a> {
    /// Lines, from 0, each with its ground.
    pub tints: &'a [(usize, Color32)],
    /// The places that a search found.
    pub found: &'a [std::ops::Range<usize>],
    /// The height left above the text, for the field that finds.
    pub under: f32,
}

/// What the view says after a frame.
#[derive(Default)]
pub struct Said {
    pub asked: Option<Asked>,
    /// Ctrl+click on a name, or F12: where it is defined.
    pub definition: Option<GotoDefinitionResponse>,
    /// A definition was asked, and there is none there.
    pub nowhere: bool,
    /// Its menu asks for the text of the clipboard, which egui gives at a later frame: it goes in [`Editing::act`].
    pub paste: bool,
    /// Its menu asks for [`Editing::format`].
    pub format: bool,
}

/// What an entry of the menu of the view does.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Chosen {
    /// As its key does it in the field.
    Act(Action),
    Paste,
    Definition,
    Format,
}

/// The text of a file, as the view edits it.
pub struct Editing {
    pub file: String,
    pub code: Code<Lexed>,
    /// The text of the file as the view last read or wrote it: the field had it at revision `field`.
    base: Option<Base>,
    reading: Option<Reading>,
    /// The check it was read for (`Published::checks`), so that a new check reads it again.
    checks: Option<u64>,
    saving: Option<Saving>,
    /// The revision of the field last sent to `text.save`.
    sent: Option<u64>,
    /// When the text last changed, and the revision of the field then.
    changed_at: f64,
    seen: u64,
    /// `Save` was pressed: taken at the next frame, once the field holds what was typed in the frame of the key.
    pub save_asked: bool,
    /// The revision of the field that `Save` writes without its pause: one typed since waits for its own.
    hurried: Option<u64>,
    pub status: Status,
    /// The text of the file, read while the view held a text of its own.
    outside: Option<String>,
    /// The next read takes the file, whatever the view holds: "Show the file" with no text read yet.
    adopt: bool,
    /// The last text sent did not parse, and none was written since.
    unparsed: bool,
    /// The file is over [`MAX_EDIT`]: shown, not written.
    pub too_large: bool,
    /// A file of a library that the project only reads (`<labcraft>/visa/open.lcf`, `<linked>/meas/within.lcf`): shown, never written (ide.md 4).
    of_a_library: bool,
    /// The rest was not read: past [`MAX_TEXT`].
    pub cut: bool,
    pub failure: Option<String>,
    /// A text of the recovery folder newer than the file, offered back (architecture 12.6).
    pub recovered: Option<String>,
    /// The widget of the field, once drawn: whether it has the focus decides a write.
    pub field_id: Option<egui::Id>,
    /// The diagnostics to publish into the field, at its next frame.
    published: Vec<Published>,
    /// The report whose diagnostics were published last.
    checked: Option<Arc<Report>>,
    scanned: Scanned,
    /// Show this position of the text, scrolled into view, at the next frame: a click in `Problems`, a definition.
    pub reveal: Option<usize>,
    /// A line to show once the text is read, from 1.
    pub line_asked: Option<u32>,
    /// "Format file" waits for the text typed to be written.
    format_asked: bool,
    /// F12 asks where the name at the cursor is defined, at the next frame of the view.
    pub go_to_definition: bool,
    /// What its menu does to the field, at the next frame of the view, as the key does it.
    pub act: Option<Action>,
    /// Where the field is, under the banners, once drawn.
    pub area: Option<egui::Rect>,
}

struct Base {
    text: String,
    revision: String,
    field: u64,
}

struct Reading {
    text: String,
    reply: Reply,
}

/// How a text is sent to `text.save`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Save {
    /// Against the revision of the file it was made from.
    Write,
    /// Over whatever the file holds: "Keep my text".
    Over,
    /// Against that revision, only to keep it in the recovery folder: the file changed under it.
    Keep,
}

struct Saving {
    reply: Reply,
    text: String,
    field: u64,
    /// Sent only to keep the text in the recovery folder: its answer changes nothing here.
    keep_only: bool,
}

impl Editing {
    pub fn new(file: &str) -> Editing {
        Editing {
            file: file.to_owned(),
            code: Code::new(Lexed),
            base: None,
            reading: None,
            checks: None,
            saving: None,
            sent: None,
            changed_at: 0.0,
            seen: 0,
            save_asked: false,
            hurried: None,
            status: Status::Clean,
            outside: None,
            adopt: false,
            unparsed: false,
            too_large: false,
            of_a_library: labcraft_engine::linked::is_read_only_file(file),
            cut: false,
            failure: None,
            recovered: None,
            field_id: None,
            published: Vec::new(),
            checked: None,
            scanned: Scanned::default(),
            reveal: None,
            line_asked: None,
            format_asked: false,
            go_to_definition: false,
            act: None,
            area: None,
        }
    }

    /// Shown, not written: too large, or of a library read only.
    fn read_only(&self) -> bool {
        self.too_large || self.of_a_library
    }

    fn why_read_only(&self) -> Option<Kept> {
        if self.cut {
            Some(says!("The rest of the file is not shown: past {size} MiB. Read only", size = MAX_TEXT / 1024 / 1024))
        } else if self.too_large {
            let (size, view) = (MAX_EDIT / 1024 / 1024, says!("Text"));
            Some(says!("This file is over {size} MiB: the {view} view shows it, read only", size, view))
        } else if labcraft_engine::linked::is_linked_file(&self.file) {
            Some(says!("A file of a library of another folder: read only"))
        } else {
            self.of_a_library.then(|| says!("A file of a shipped library: read only"))
        }
    }

    pub fn loading(&self) -> bool {
        self.base.is_none()
    }

    /// The text of the file as the view last read or wrote it: what the view `Type` shows (ide.md 3). None while it is read.
    pub fn file_text(&self) -> Option<&str> {
        self.base.as_ref().map(|base| base.text.as_str())
    }

    /// The revision of the file as the view last read or wrote it, which a command made from that text names as its
    /// `expected_revision` (commands.md 9.1). None while it is read.
    pub fn revision(&self) -> Option<&str> {
        self.base.as_ref().map(|base| base.revision.as_str())
    }

    /// The text differs from what the file was when the view read or wrote it.
    pub fn dirty(&self) -> bool {
        self.base.as_ref().is_some_and(|base| base.field != self.code.field.revision())
    }

    /// It holds a text typed and not written to the file: changed since it was read or written, or on its way. A text
    /// that does not parse holds it too, until it is written or the file is shown again (the gesture lock,
    /// architecture 12.5; decision of the owner, 2026-11-21).
    pub fn typing(&self) -> bool {
        self.dirty() || self.saving.is_some()
    }

    /// The text is on its way to the file.
    pub fn saving(&self) -> bool {
        self.saving.is_some()
    }

    /// `Save` (`keys::SAVE`): the text typed is written with no pause, as when the view loses the focus. Whether there is one,
    /// not written yet.
    pub fn hurry(&mut self) -> bool {
        self.hurried = Some(self.code.field.revision());
        self.dirty()
    }

    /// The diagram of the function cannot be edited: its text does not parse (commands.md 9.1).
    pub fn locks_diagram(&self) -> bool {
        matches!(self.status, Status::Unparsed { .. }) || (self.status == Status::Stale && self.unparsed)
    }

    /// Once a frame, shown or not: takes the replies, reads the file again after a check, writes after a pause.
    /// Whether it waits for something: a reply, or a pause to end.
    pub fn update(&mut self, host: &dyn Host, checks: u64, report: Option<&Arc<Report>>, now: f64, focused: bool) -> bool {
        if self.code.field.revision() != self.seen {
            self.seen = self.code.field.revision();
            self.changed_at = now;
        }
        self.take_saved(host);
        self.take_read(host);
        if self.checks != Some(checks) && self.reading.is_none() && self.saving.is_none() {
            self.checks = Some(checks);
            self.reading = Some(Reading { text: String::new(), reply: host.send("file.read", json!({ "path": self.file })) });
        }
        let revision = Some(self.code.field.revision());
        let paused = now - self.changed_at >= PAUSE || !focused || self.hurried == revision;
        let fresh = self.sent != revision;
        if self.dirty() && fresh && paused && !self.read_only() && self.status != Status::Stale && self.saving.is_none() && self.reading.is_none() {
            self.save(host, Save::Write);
        }
        // Under the banner of a file changed elsewhere, what is typed is kept in the recovery folder (decision of the owner,
        // 2026-11-21).
        if self.dirty() && fresh && paused && self.status == Status::Stale && self.saving.is_none() {
            self.save(host, Save::Keep);
        }
        // The diagnostics of a check, once the view holds the file it checked: those of a file changed under a text typed
        // would not fall on that text.
        let settled = self.checks == Some(checks) && self.reading.is_none() && self.status != Status::Stale;
        if let (true, Some(report), Some(base)) = (settled, report, &self.base)
            && !self.checked.as_ref().is_some_and(|checked| Arc::ptr_eq(checked, report))
        {
            self.checked = Some(report.clone());
            self.published.push(Published {
                source: service::CHECKED,
                revision: base.field,
                text: Arc::from(base.text.as_str()),
                diagnostics: service::after_bom(&base.text, service::diagnostics_of(report, &self.file)),
            });
        }
        self.reading.is_some() || self.saving.is_some() || (self.dirty() && fresh && !self.read_only())
    }

    fn save(&mut self, host: &dyn Host, how: Save) {
        let mut text = self.code.field.text();
        // A rename typed here moves its entries of `layout` in the field as in the file (spec 11), so that the field holds
        // what is written, and what is typed meanwhile is never taken for a change of the file under it.
        if how == Save::Write
            && let Some(base) = &self.base
            && let Some(followed) = labcraft_edit::follow_renames(base.text.as_bytes(), text.as_bytes(), &Limits::default())
            && let Ok(followed) = String::from_utf8(followed.bytes)
        {
            self.code.field.replace_all(&followed);
            text = followed;
        }
        let mut params = json!({ "path": self.file, "text": text });
        if let (false, Some(base), Some(object)) = (how == Save::Over, &self.base, params.as_object_mut()) {
            object.insert("expected_revision".to_owned(), json!(base.revision));
        }
        if let (Save::Keep, Some(object)) = (how, params.as_object_mut()) {
            object.insert("keep".to_owned(), json!(true));
        }
        let field = self.code.field.revision();
        self.sent = Some(field);
        self.saving = Some(Saving { reply: host.send("text.save", params), text, field, keep_only: how == Save::Keep });
    }

    fn take_saved(&mut self, host: &dyn Host) {
        let Some(result) = self.saving.as_ref().and_then(|saving| saving.reply.take()) else { return };
        let Some(saving) = self.saving.take() else { return };
        if saving.keep_only {
            return;
        }
        match result {
            Ok(saved) if saved.get("written").and_then(Value::as_bool) == Some(true) => {
                let revision = saved.get("revision").and_then(Value::as_str).unwrap_or_default().to_owned();
                // The file holds another text than the one sent (a rename moved entries of `layout` that the field had not,
                // spec 11): read again, the field follows it.
                if revision != labcraft_engine::revision(saving.text.as_bytes()) {
                    self.checks = None;
                }
                self.code.marks.clear(service::UNPARSED);
                self.base = Some(Base { text: saving.text, revision, field: saving.field });
                self.status = Status::Clean;
                self.unparsed = false;
                self.outside = None;
                // Formatted once the file holds the text of the field: typed since, at the next write.
                if self.format_asked && saving.field == self.code.field.revision() {
                    self.format_asked = false;
                    drop(host.send("file.format", json!({ "path": self.file })));
                }
            }
            Ok(saved) if saved.get("stale").and_then(Value::as_bool) == Some(true) => self.status = Status::Stale,
            Ok(saved) => {
                let error = saved.get("error");
                let message = error.and_then(|error| error.get("message")).and_then(Value::as_str).unwrap_or("the text does not parse").to_owned();
                let line =
                    error.and_then(|error| error.pointer("/span/start/line")).and_then(Value::as_u64).and_then(|line| u32::try_from(line).ok());
                if let Some(diagnostic) = error.and_then(service::diagnostic_of_error) {
                    self.published.push(Published {
                        source: service::UNPARSED,
                        revision: saving.field,
                        text: Arc::from(saving.text.as_str()),
                        diagnostics: service::after_bom(&saving.text, vec![diagnostic]),
                    });
                }
                self.status = Status::Unparsed { message, line };
                self.unparsed = true;
                self.format_asked = false;
            }
            Err(error) => self.status = Status::Failed(error.message),
        }
    }

    fn take_read(&mut self, host: &dyn Host) {
        let Some(result) = self.reading.as_ref().and_then(|reading| reading.reply.take()) else { return };
        let Some(mut reading) = self.reading.take() else { return };
        match result {
            Ok(part) => {
                reading.text.push_str(part.get("text").and_then(Value::as_str).unwrap_or_default());
                let truncated = part.get("truncated").and_then(Value::as_bool).unwrap_or(false);
                let from = part.get("from").and_then(Value::as_u64).unwrap_or(1);
                let lines = part.get("lines").and_then(Value::as_u64).unwrap_or(0);
                // A line longer than a part is cut there: the text is not whole, and is shown read only.
                let line_cut = truncated && !reading.text.ends_with('\n');
                if truncated && !line_cut && reading.text.len() < MAX_TEXT && lines > 0 {
                    reading.reply = host.send("file.read", json!({ "path": self.file, "from": from + lines }));
                    self.reading = Some(reading);
                } else {
                    self.cut = truncated;
                    self.failure = None;
                    // The revision of the bytes of the file, which `expected_revision` names, before CR LF is made LF.
                    let revision = labcraft_engine::revision(reading.text.as_bytes());
                    if self.read(reading.text.replace("\r\n", "\n"), revision) {
                        self.save(host, Save::Keep);
                    }
                }
            }
            Err(error) => self.failure = Some(error.message),
        }
    }

    /// The file as it is now. Whether the text of the view is to be kept in the recovery folder: the file changed under it.
    fn read(&mut self, text: String, revision: String) -> bool {
        // Once cut, the view never writes what it shows: it is not the file.
        self.too_large = self.too_large || self.cut || text.len() > MAX_EDIT;
        let adopt = std::mem::take(&mut self.adopt);
        match &self.base {
            None => {
                self.code.field.reset(&text);
                self.adopt_file(text, revision);
            }
            // "Show the file": the view takes it, whatever it holds.
            _ if adopt => {
                self.code.field.replace_all(&text);
                self.adopt_file(text, revision);
            }
            Some(base) if base.text == text => return false,
            // The view follows the file: one step of the undo of the field (commands.md 9.1).
            _ if !self.dirty() => {
                self.code.field.replace_all(&text);
                self.adopt_file(text, revision);
            }
            // The same text of the file as at the last read: kept already.
            _ if self.outside.as_deref() == Some(text.as_str()) => return false,
            // A text of its own: kept, the banner offers the file.
            _ => {
                self.outside = Some(text);
                self.status = Status::Stale;
                return true;
            }
        }
        false
    }

    fn adopt_file(&mut self, text: String, revision: String) {
        // The error of a text that did not parse goes with it.
        self.code.marks.clear(service::UNPARSED);
        self.base = Some(Base { text, revision, field: self.code.field.revision() });
        self.sent = Some(self.code.field.revision());
        self.seen = self.code.field.revision();
        self.status = Status::Clean;
        self.outside = None;
    }

    /// What a banner asked for.
    pub fn answer(&mut self, host: &dyn Host, asked: Asked) {
        match asked {
            Asked::ShowFile => {
                // Kept in the recovery folder first, if typed since: `text.save` against the revision it was made from.
                if self.sent != Some(self.code.field.revision()) && self.saving.is_none() {
                    self.save(host, Save::Keep);
                }
                match self.outside.take() {
                    Some(text) => {
                        self.code.field.replace_all(&text);
                        let revision = labcraft_engine::revision(text.as_bytes());
                        self.adopt_file(text, revision);
                    }
                    None => {
                        self.adopt = true;
                        self.checks = None;
                    }
                }
            }
            Asked::KeepText => self.save(host, Save::Over),
            Asked::TakeBack => {
                if let Some(text) = self.recovered.take() {
                    self.code.field.replace_all(&text);
                }
            }
            Asked::Discard => {
                self.recovered = None;
                drop(host.send("text.discard", json!({ "path": self.file })));
            }
        }
    }

    /// Whether "Format file" can act now, or why not.
    fn can_format(&self) -> Result<(), Kept> {
        if let Some(why) = self.why_read_only() {
            return Err(why);
        }
        if self.loading() {
            return Err(says!("This text cannot be formatted here"));
        }
        // The text that does not parse is the one sent last: nothing will be written to format.
        if matches!(self.status, Status::Unparsed { .. }) && self.saving.is_none() && self.sent == Some(self.code.field.revision()) {
            return Err(says!("The text does not read: fix it before formatting"));
        }
        if self.status == Status::Stale {
            return Err(says!("The file changed while you typed: choose a text first"));
        }
        Ok(())
    }

    /// The menu of a right click on the field (ide.md 7): what is chosen.
    fn menu(&self, ui: &mut egui::Ui, keymap: &Keymap) -> Option<Chosen> {
        let written = self.why_read_only().map_or(Ok(()), |why| Err(why.to_string()));
        let selected = if self.code.field.selection().is_empty() { Err(tl!("No text is selected").to_owned()) } else { Ok(()) };
        let groups = [
            vec![
                (keys::CUT, written.clone().and(selected.clone()), Chosen::Act(Action::Cut)),
                (keys::COPY, selected, Chosen::Act(Action::Copy)),
                (keys::PASTE, written, Chosen::Paste),
                (keys::SELECT_ALL, Ok(()), Chosen::Act(Action::SelectAll)),
            ],
            vec![(keys::DEFINITION, Ok(()), Chosen::Definition)],
            vec![(keys::FORMAT, self.can_format().map_err(|why| why.to_string()), Chosen::Format)],
        ];
        let mut chosen = None;
        for (rank, group) in groups.into_iter().enumerate() {
            if rank > 0 {
                ui.separator();
            }
            for (id, can, does) in group {
                let key = keys::key_of(keymap, &CommandRef::new(id));
                if entry(ui, id, key.as_deref(), can) {
                    chosen = Some(does);
                }
            }
        }
        chosen
    }

    /// "Format file" (`keys::FORMAT`, `file.format`): at once when the file holds the text, else once the text typed is
    /// written. What to say when it cannot be.
    pub fn format(&mut self, host: &dyn Host) -> Option<Kept> {
        if let Err(why) = self.can_format() {
            return Some(why);
        }
        if self.dirty() || self.saving.is_some() {
            self.format_asked = true;
            if self.saving.is_none() && self.sent != Some(self.code.field.revision()) {
                self.save(host, Save::Write);
            }
            return None;
        }
        drop(host.send("file.format", json!({ "path": self.file })));
        None
    }

    /// Where a place of the file that `check` read is now in the text, lines and columns from 1: the diagnostic that
    /// starts there, as the edits since moved it, else the same line and column.
    pub fn place_of(&self, line: u32, column: u32) -> usize {
        let mut at = kit_text::lsp_types::Position { line: line.saturating_sub(1), character: column.saturating_sub(1) };
        if at.line == 0 && self.base.as_ref().is_some_and(|base| base.text.starts_with('\u{FEFF}')) {
            at.character += 1;
        }
        let marked = self.code.marks.marks().iter().find(|mark| mark.source == service::CHECKED && mark.diagnostic.range.start == at);
        marked.map_or_else(|| kit_text::offset_of(&self.code.field, at), |mark| mark.range.start)
    }

    /// The name under the cursor, with what the text writes before it (`bench.width`); none on a value that the function binds.
    pub fn name_at_cursor(&mut self) -> Option<String> {
        service::name_at(self.scanned.of(&self.code.field), self.code.field.selection().head)
    }

    /// Where the cursor is, its line and its column in characters, from 1, as `check` counts them; none while the text is read.
    pub fn cursor(&self) -> Option<(usize, usize)> {
        if self.loading() || self.failure.is_some() {
            return None;
        }
        let field = &self.code.field;
        let (line, column) = field.line_column(field.selection().head);
        let marked = line == 0 && field.char_at(0) == Some('\u{FEFF}');
        Some((line + 1, if marked { column.max(1) } else { column + 1 }))
    }

    /// The error of the text typed, which does not parse: for `Problems`.
    pub fn unparsed(&self) -> Option<(&str, Option<u32>)> {
        match &self.status {
            Status::Unparsed { message, line } => Some((message.as_str(), *line)),
            _ => None,
        }
    }

    /// The view: its banner, then the field and its menu, with the keys of `keymap`. What a banner asked for, a definition asked by
    /// Ctrl+click, and what the menu asks.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        (dark, select): (bool, Color32),
        Marks { tints, found, under }: Marks<'_>,
        known: &Known<'_>,
        keymap: &Keymap,
    ) -> Said {
        let mut asked = None;
        self.area = None;
        if let Some(failure) = &self.failure {
            ui.label(RichText::new(kit_i18n::message(failure)).color(ui.visuals().warn_fg_color));
            self.go_to_definition = false;
            return Said::default();
        }
        if self.loading() {
            ui.label(RichText::new(tl!("Reading…")).weak());
            self.go_to_definition = false;
            return Said::default();
        }
        let warn = ui.visuals().warn_fg_color;
        if self.recovered.is_some() {
            banner(
                ui,
                warn,
                tl!("A text of this file that did not read was kept, newer than the file"),
                &[(tl!("Take it back"), Asked::TakeBack), (tl!("Discard"), Asked::Discard)],
                &mut asked,
            );
        }
        match &self.status {
            Status::Clean => {}
            Status::Unparsed { message, line } => {
                // The message of a diagnostic stays in English.
                let why = match line {
                    Some(line) => {
                        tf!("The text does not read (line {line}): {message}. The file keeps the last text that read; fix it here", line, message)
                    }
                    None => tf!("The text does not read: {message}. The file keeps the last text that read; fix it here", message),
                };
                banner(ui, warn, &why, &[], &mut asked);
            }
            // The buttons wait for the answer of a save in flight.
            Status::Stale if self.saving.is_some() => banner(ui, warn, tl!("The file changed while you typed"), &[], &mut asked),
            Status::Stale => {
                banner(
                    ui,
                    warn,
                    tl!("The file changed while you typed"),
                    &[(tl!("Show the file"), Asked::ShowFile), (tl!("Keep my text"), Asked::KeepText)],
                    &mut asked,
                );
            }
            Status::Failed(message) => {
                banner(ui, warn, &tf!("The text was not written: {why}", why = kit_i18n::message(message)), &[], &mut asked);
            }
        }
        if let Some(why) = self.why_read_only() {
            ui.label(RichText::new(why.to_string()).weak());
        }
        let style = style(dark, select, kit_shell::theme::Tokens::of(ui.ctx()).found, ui.visuals());
        let label = tf!("Text of {file}", file = self.file);
        if let Some(line) = self.line_asked.take() {
            self.reveal = Some(self.place_of(line, 1));
        }
        let shown =
            kit_text_egui::Shown { read_only: self.read_only(), tints, found, reveal: self.reveal.take(), act: self.act.take(), label: &label };
        self.area = Some(ui.available_rect_before_wrap());
        ui.add_space(under);
        let mut service = Service { file: &self.file, known, published: &mut self.published, scanned: &mut self.scanned };
        let output = kit_text_egui::show(ui, ("ide-text", &self.file), &mut self.code, &mut service, &style, &shown);
        // Ctrl+click there, or F12 at the cursor.
        let asked_at = output.definition.or_else(|| std::mem::take(&mut self.go_to_definition).then(|| self.code.field.selection().head));
        let definition = asked_at.and_then(|at| service.definition(&self.code.field, position_of(&self.code.field, at)));
        let field = output.response;
        self.field_id = Some(field.id);
        let mut chosen = None;
        field.context_menu(|ui| chosen = self.menu(ui, keymap));
        if chosen.is_some() {
            // The click on the entry took the keyboard, and the field does what was chosen at its next frame.
            field.request_focus();
            ui.ctx().request_repaint();
        }
        let (paste, format) = (chosen == Some(Chosen::Paste), chosen == Some(Chosen::Format));
        match chosen {
            Some(Chosen::Act(action)) => self.act = Some(action),
            Some(Chosen::Definition) => self.go_to_definition = true,
            Some(Chosen::Paste | Chosen::Format) | None => {}
        }
        Said { asked, nowhere: asked_at.is_some() && definition.is_none(), definition, paste, format }
    }
}

fn banner(ui: &mut egui::Ui, colour: Color32, text: &str, buttons: &[(&str, Asked)], asked: &mut Option<Asked>) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(text).color(colour));
        for (label, answer) in buttons {
            if ui.button(*label).clicked() {
                *asked = Some(*answer);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn classes_of(text: &str) -> Vec<(&str, Class)> {
        classes(text).into_iter().map(|(range, class)| (text.get(range).unwrap(), class)).collect()
    }

    #[test]
    fn each_token_takes_its_class_and_every_byte_is_covered() {
        let text = "/// Doubles.\nfn double(x: int) -> int {\n  y = core.mul(x, 2) // twice\n}\n";
        let found = classes_of(text);
        assert_eq!(found.iter().map(|(part, _)| *part).collect::<String>(), text);
        assert!(found.contains(&("fn", Class::Keyword)), "{found:?}");
        assert!(found.contains(&("double", Class::Name)), "{found:?}");
        assert!(found.contains(&("2", Class::Number)), "{found:?}");
        assert!(found.iter().any(|(part, class)| *class == Class::Comment && part.contains("twice")), "{found:?}");
        assert!(found.iter().any(|(part, class)| *class == Class::Doc && part.contains("Doubles")), "{found:?}");
    }

    #[test]
    fn what_follows_a_lexical_error_is_plain() {
        let text = "fn main() -> () {\n  x = \"no end\n}\n";
        let found = classes_of(text);
        assert_eq!(found.iter().map(|(part, _)| *part).collect::<String>(), text);
        assert_eq!(found.last().map(|(_, class)| *class), Some(Class::Plain));
    }

    #[test]
    fn a_long_line_is_coloured_in_one_walk() {
        // 200,000 tokens on one line: a walk from the start of the line for each would take minutes.
        let line = "a, ".repeat(100_000);
        let text = format!("fn f() -> () {{ x = core.max({line}b) }}\n");
        let found = classes(&text);
        assert_eq!(found.iter().filter_map(|(range, _)| text.get(range.clone())).collect::<String>(), text);
        assert!(found.iter().any(|(range, class)| *class == Class::Name && text.get(range.clone()) == Some("b")));
    }

    #[test]
    fn a_text_beyond_ascii_is_cut_on_characters() {
        let text = "fn é() -> () { s = \"°C ✓\" }\n";
        let found = classes_of(text);
        assert_eq!(found.iter().map(|(part, _)| *part).collect::<String>(), text);
        assert!(found.iter().any(|(part, class)| *class == Class::Text && part.contains('✓')), "{found:?}");
    }

    /// A line is coloured alone, as the whole text colours it: no token crosses a line.
    #[test]
    fn a_line_alone_is_coloured_as_in_its_text() {
        let text = "fn f() -> () {\n    s = \"a\" // b\n}\n";
        let mut spans = Vec::new();
        Lexed.line(&(), "    s = \"a\" // b", &mut spans);
        let whole: Vec<(String, Class)> = classes_of(text)
            .into_iter()
            .filter(|(_, class)| *class != Class::Plain)
            .skip_while(|(part, _)| *part != "s")
            .take(spans.len())
            .map(|(part, class)| (part.to_owned(), class))
            .collect();
        let line = "    s = \"a\" // b";
        let alone: Vec<(String, Class)> =
            spans.iter().map(|span| (line.get(span.range.clone()).unwrap().to_owned(), CLASSES[usize::from(span.class)])).collect();
        assert_eq!(alone, whole);
    }
}
