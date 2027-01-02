//! `project.search` (commands.md 6.2): where the project, and the shipped libraries when asked, say a text: in a name, in a constant
//! as the diagram shows it, in the documentation or in a comment. What a program says, and what holds it, comes from
//! `check` ([`Checked::words`]); each result is written as a use is.

use std::borrow::Cow;
use std::collections::HashMap;
use std::ops::Range;

use labcraft_check::{Checked, Said, User, Wanted, Word, read_escapes};
use labcraft_format::{Keyword, Lexer, TokenKind, is_name_char, write_operand, write_pattern};
use labcraft_graph::Operand;
use labcraft_types::{Interner, MAX_TEXT, Position, Report, normalize, text::shown as signs};
use serde_json::{Value, json};

use super::members::{self, MAX_USES};
use super::uses::{Texts, listed, place_of};
use crate::error::CommandError;
use crate::params::Params;
use crate::runs::Clock;
use crate::session::Session;

/// How long a search looks, once the project is checked *(proposed)*.
const MOST_NS: u64 = 1_000_000_000;
/// How many words go between two looks at the clock.
const WORDS_A_LOOK: u32 = 256;
/// How far into the text of a result what matches can start before the text is cut in front of it.
const FAR: usize = 80;
/// How many words after the start of an item its name is looked for: more than the arguments of an `extern` and its name.
const MOST_TOKENS: usize = 256;
/// The longest text that is looked for, in bytes *(proposed)*.
const MOST_SOUGHT: usize = 1000;

/// The kinds of what is found.
pub(crate) const KINDS: [&str; 3] = ["name", "constant", "documentation"];

fn kind_of(said: Said<'_>) -> &'static str {
    let [name, constant, documentation] = KINDS;
    match said {
        Said::Name(_) | Said::Callee(_) => name,
        Said::Constant(_) | Said::Pattern(_) => constant,
        Said::Comment(_) => documentation,
    }
}

/// `project.search`.
pub(crate) fn project_search(session: &mut Session, params: &Params) -> Result<Value, CommandError> {
    let text = params.text("text")?;
    if text.len() > MOST_SOUGHT {
        return Err(CommandError::of("params.invalid", "text", format!("`text` holds at most {MOST_SOUGHT} bytes")));
    }
    let sought = Sought::new(text, params.bool("match_case"), params.bool("whole_word"))
        .ok_or_else(|| CommandError::of("params.invalid", "text", "`text` is empty: give what to look for"))?;
    let limit = params.u64("limit").and_then(|limit| usize::try_from(limit).ok()).unwrap_or(MAX_USES);
    let kinds: Vec<&str> = params.get("kinds").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
    let only = params.str("file").map(str::to_owned);
    let wanted = |file: &str| only.as_deref().is_none_or(|only| only == file);
    let shipped = match only.as_deref().filter(|file| crate::shipped::is_shipped_file(file)) {
        None => None,
        Some(file) => Some(session.config.shipped.library_of_file(file).map(|library| library.name).ok_or_else(|| no_file(file))?),
    };
    let root = session.root.clone();
    if shipped.is_none() {
        session.checked(&root)?;
    }
    // A file of a library of another folder, which nothing else of the project holds.
    let linked = match only.as_deref().filter(|file| crate::linked::is_linked_file(file)) {
        None => None,
        // By the check of the project as it is now: the view can still show a library whose entry is gone.
        Some(file) if crate::linked::reading::judge_kept(session, file, "file", crate::paths::Wanted::File).is_err() => return Err(no_file(file)),
        Some(file) => Some(crate::view::read_only_of(session, file).ok_or_else(|| no_file(file))?),
    };
    let clock = std::sync::Arc::clone(&session.config.clock);
    let mut search = Search {
        sought,
        kinds,
        limit,
        clock: &*clock,
        until: clock.real_ns().saturating_add(MOST_NS),
        since_look: 0,
        results: Vec::new(),
        found: Vec::new(),
        stopped: None,
    };
    let (unread, cut) = if let Some(loaded) = &linked {
        if let Some(checked) = &loaded.checked {
            search.files(session, checked, &loaded.names, wanted);
        }
        (Vec::new(), false)
    } else if shipped.is_some() {
        (Vec::new(), false)
    } else {
        let session = &*session;
        let kept = session.kept_root().and_then(|kept| kept.checked.checked.first());
        let mut unread = members::unread(session, kept.map(|(checked, _)| checked));
        if let Some(only) = &only {
            unread.retain(|file| file == only);
            let known = kept.is_some_and(|(checked, _)| checked.files.iter().any(|file| file.shown == *only));
            if !known && unread.is_empty() {
                return Err(no_file(only));
            }
        }
        if let Some((checked, names)) = kept {
            search.files(session, checked, names, wanted);
        }
        listed(unread)
    };
    if shipped.is_some() || (params.bool("libraries") && only.is_none()) {
        let libraries: Vec<&'static str> = match shipped {
            Some(library) => vec![library],
            None => session.config.shipped.libraries().iter().map(|library| library.name).collect(),
        };
        for library in libraries {
            if search.is_over() {
                break;
            }
            // Its check is not counted, as that of the project is not.
            let before = clock.real_ns();
            let Some(loaded) = crate::view::check_shipped(session, library) else { continue };
            search.until = search.until.saturating_add(clock.real_ns().saturating_sub(before));
            // Those of the library alone: the check holds the files of each one that it uses.
            let own = |file: &str| loaded.functions.iter().any(|function| function.shown == file) || loaded.type_files.iter().any(|of| of == file);
            if let Some(file) = only.as_deref().filter(|file| !own(file)) {
                return Err(no_file(file));
            }
            if let Some(checked) = &loaded.checked {
                search.files(session, checked, &loaded.names, |file| wanted(file) && own(file));
            }
        }
    }
    let (results, stopped) = (search.results, search.stopped);
    Ok(json!({ "results": results, "unread": unread, "truncated": cut || stopped == Some(Stop::Full), "timed_out": stopped == Some(Stop::Late) }))
}

fn no_file(file: &str) -> CommandError {
    CommandError::of("params.invalid", "file", format!("no program `{file}` in the project or the libraries it reads"))
}

/// Where `text` says `sought`, compared as `project.search` compares, line by line and in code points from its start: the first `most`,
/// none over another.
pub fn places(text: &str, sought: &str, match_case: bool, whole_word: bool, most: usize) -> Vec<Range<usize>> {
    let mut places: Vec<Range<usize>> = Vec::new();
    let Some(sought) = Sought::new(sought, match_case, whole_word) else { return places };
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        if places.len() >= most {
            break;
        }
        sought.each(line, &mut |(at, length)| {
            let at = start + at;
            if places.last().is_none_or(|last| last.end <= at) {
                places.push(at..at + length);
            }
            places.len() >= most
        });
        start += line.chars().count();
    }
    places
}

/// Why a search stopped before its end.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Stop {
    Full,
    Late,
}

/// What a word says, and where what matches is in it, in code points.
type Found = (String, (usize, usize));

/// A result as it is shown: its line, its text, cut as a message is, and where what matches is in it, in code points.
struct Shown {
    line: u32,
    text: String,
    at: (usize, usize),
}

struct Search<'c> {
    sought: Sought,
    /// The kinds looked for; every one when empty.
    kinds: Vec<&'c str>,
    limit: usize,
    clock: &'c dyn Clock,
    until: u64,
    since_look: u32,
    results: Vec<Value>,
    /// What was found in the file being read: a text for each word taken, and where what matches is in it.
    found: Vec<Found>,
    stopped: Option<Stop>,
}

impl Search<'_> {
    /// Whether the search has stopped, or has no time left.
    fn is_over(&mut self) -> bool {
        if self.stopped.is_none() && self.clock.real_ns() >= self.until {
            self.stopped = Some(Stop::Late);
        }
        self.stopped.is_some()
    }

    fn files(&mut self, session: &Session, checked: &Checked, names: &Interner, wanted: impl Fn(&str) -> bool) {
        let mut texts = Texts::default();
        for (index, file) in checked.files.iter().enumerate() {
            if self.is_over() {
                return;
            }
            if !wanted(&file.shown) {
                continue;
            }
            let words = checked.words(names, index, &mut |said| self.judge(said, names));
            let mut comments = None;
            for (word, said) in words.iter().zip(std::mem::take(&mut self.found)) {
                let Some(mut written) = place_of(checked, names, &word.holder) else { continue };
                let Some(Shown { line, text, at }) = shown(session, &file.shown, word, said, &mut texts, &mut comments) else { continue };
                if let Some(arm) = word.arm {
                    written.insert("arm".to_owned(), json!(arm));
                }
                written.insert("line".to_owned(), json!(line));
                written.insert("kind".to_owned(), json!(kind_of(word.said)));
                written.insert("text".to_owned(), json!(text));
                written.insert("match".to_owned(), json!([at.0, at.1]));
                self.results.push(Value::Object(written));
            }
        }
    }

    fn judge(&mut self, said: Said<'_>, names: &Interner) -> Wanted {
        self.since_look += 1;
        if self.since_look >= WORDS_A_LOOK {
            self.since_look = 0;
            if self.is_over() {
                return Wanted::Stop;
            }
        }
        if !self.kinds.is_empty() && !self.kinds.contains(&kind_of(said)) {
            return Wanted::No;
        }
        let Some((text, at)) = self.sought.in_said(said, names) else { return Wanted::No };
        if self.results.len() + self.found.len() >= self.limit {
            self.stopped = Some(Stop::Full);
            return Wanted::Stop;
        }
        self.found.push((text.into_owned(), at));
        Wanted::Yes
    }
}

fn shown(session: &Session, file: &str, word: &Word<'_>, (own, at): Found, texts: &mut Texts, comments: &mut Option<Comments>) -> Option<Shown> {
    if let Said::Comment(_) = word.said {
        let comments = comments.get_or_insert_with(|| Comments::of(texts.whole(session, file).unwrap_or_default()));
        let (text, at) = cut_around(&own, at);
        return Some(Shown { line: comments.next(&own).unwrap_or(word.holder.line), text, at });
    }
    let start = word.at?;
    if let Said::Constant(_) | Said::Pattern(_) = word.said {
        let (text, at) = cut_around(&own, at);
        return Some(Shown { line: start.line, text, at });
    }
    // A name is shown in its line, from the start of what holds it when that is near on it.
    let rest = texts.from(session, file, start)?;
    let named = match word.said {
        Said::Name(_) => name_in(rest, &own, &word.holder.user),
        _ => None,
    };
    let on_file =
        |at: Position| Position { line: start.line + at.line - 1, column: if at.line == 1 { start.column + at.column - 1 } else { at.column } };
    let (item, name) = named.map_or((start, start), |(item, name)| (on_file(item), on_file(name)));
    let near = |from: &Position| from.line == name.line && from.column <= name.column && ((name.column - from.column) as usize) < FAR;
    let holder = word.holder.span.map(|span| span.start);
    let from = [holder, Some(item)].into_iter().flatten().find(near).unwrap_or(name);
    let passed = (name.column - from.column) as usize;
    let line: Vec<char> =
        texts.from(session, file, from)?.chars().take_while(|letter| *letter != '\n').take(passed + at.0 + at.1 + 2 * MAX_TEXT).collect();
    let part = |letters: Option<&[char]>| normalize(&letters.unwrap_or_default().iter().collect::<String>()).into_owned();
    let (mut text, after) = (part(line.get(..passed)), part(line.get(passed..)));
    let before = text.chars().count();
    text.push_str(after.trim_end());
    let (text, at) = cut_around(&text, (before + at.0, at.1));
    Some(Shown { line: name.line, text, at })
}

/// Where `name` is given in `text`, which starts at what gives it, and before it where its line starts: at `fn` for a function,
/// which `extern` puts on another line.
fn name_in(text: &str, name: &str, holder: &User) -> Option<(Position, Position)> {
    let (mut names, mut report) = (Interner::new(), Report::new(0));
    let mut item = Position { line: 1, column: 1 };
    let mut declared = !matches!(holder, User::Function);
    // The first word of an element is `control` or `indicator`.
    let mut skipped = matches!(holder, User::Element(_));
    let mut lexer = Lexer::new(text, &mut names, &mut report);
    for _ in 0..MOST_TOKENS {
        let token = lexer.next()?.ok()?;
        match token.kind {
            TokenKind::Keyword(Keyword::Fn) if !declared => (declared, item) = (true, token.span.start),
            TokenKind::Name(_) if skipped => skipped = false,
            TokenKind::Name(found) if declared && lexer.names().resolve(found) == name => return Some((item, token.span.start)),
            _ => {}
        }
    }
    None
}

/// The comments of a file not given yet, by their text: the line of each, the last first. The walk goes in the order of the text, so
/// those that say the same are met in that order.
struct Comments(HashMap<String, Vec<u32>>);

impl Comments {
    fn of(text: &str) -> Comments {
        let (mut names, mut report) = (Interner::new(), Report::new(0));
        let mut lines: HashMap<String, Vec<u32>> = HashMap::new();
        for token in Lexer::new(text, &mut names, &mut report).map_while(Result::ok) {
            if let TokenKind::Comment(said) | TokenKind::Doc(said) = token.kind {
                lines.entry(normalize(said.trim()).into_owned()).or_default().push(token.span.start.line);
            }
        }
        lines.values_mut().for_each(|lines| lines.reverse());
        Comments(lines)
    }

    fn next(&mut self, said: &str) -> Option<u32> {
        self.0.get_mut(said)?.pop()
    }
}

/// A text cut as a message is, around what matches, and where that is in what is left.
fn cut_around(text: &str, (start, length): (usize, usize)) -> (String, (usize, usize)) {
    let skipped = if start + length < MAX_TEXT { 0 } else { start.saturating_sub(FAR) };
    let mut cut = if skipped > 0 { String::from('\u{2026}') } else { String::new() };
    let before = usize::from(skipped > 0);
    let mut rest = text.chars().skip(skipped);
    cut.extend(rest.by_ref().take(MAX_TEXT - 1 - before));
    // The last one that fits is `…` when there are more.
    if let Some(last) = rest.next() {
        cut.push(if rest.next().is_some() { '\u{2026}' } else { last });
    }
    let start = start - skipped + before;
    (cut, (start, length.min(MAX_TEXT.saturating_sub(start))))
}

/// The text looked for.
struct Sought {
    /// Its letters, small when their case does not matter.
    letters: Vec<char>,
    /// For each of its starts, by its length less one, the length of the longest other start that ends it ([`Sought::walk`]).
    back: Vec<usize>,
    ascii: bool,
    match_case: bool,
    /// Whether what is around it must be no part of a name, on each side where it starts or ends as one.
    alone: (bool, bool),
}

impl Sought {
    /// None for an empty text.
    fn new(text: &str, match_case: bool, whole_word: bool) -> Option<Sought> {
        let text = normalize(text);
        let alone = |letter: Option<char>| whole_word && letter.is_some_and(is_name_char);
        let alone = (alone(text.chars().next()), alone(text.chars().next_back()));
        let letters: Vec<char> = if match_case { text.chars().collect() } else { text.chars().flat_map(char::to_lowercase).collect() };
        let mut back = vec![0];
        for letter in letters.iter().skip(1) {
            let same = longer(&letters, &back, back.last().copied().unwrap_or(0), *letter);
            back.push(same);
        }
        (!letters.is_empty()).then(|| Sought { ascii: letters.iter().all(char::is_ascii), letters, back, match_case, alone })
    }

    /// What `said` says as it is shown, and where this is in it.
    fn in_said<'a>(&self, said: Said<'a>, names: &'a Interner) -> Option<(Cow<'a, str>, (usize, usize))> {
        let found = |text: Cow<'a, str>| self.find(&text).map(|at| (text, at));
        match said {
            Said::Name(name) => found(Cow::Borrowed(names.resolve(name))),
            Said::Callee(path) if path.rest.is_empty() => found(Cow::Borrowed(names.resolve(path.first))),
            Said::Callee(path) => found(Cow::Owned(path.segments().map(|name| names.resolve(name)).collect::<Vec<_>>().join("."))),
            Said::Constant(operand) => {
                let written = write_operand(operand, names, usize::MAX);
                read(operand, names).and_then(|read| found(Cow::Owned(read))).or_else(|| found(normalized(written)))
            }
            Said::Pattern(pattern) => found(normalized(write_pattern(pattern, names, usize::MAX))),
            Said::Comment(comment) => found(normalize(comment.text.trim())),
        }
    }

    /// Where this is first in `text`, and how long it is there, in code points.
    fn find(&self, text: &str) -> Option<(usize, usize)> {
        let mut first = None;
        self.each(text, &mut |at| {
            first = Some(at);
            true
        });
        first
    }

    /// Gives `take` each place of this in `text`, as [`Sought::find`] gives the first, until it says that it has enough. Two can overlap.
    fn each(&self, text: &str, take: &mut dyn FnMut((usize, usize)) -> bool) {
        if text.is_ascii() {
            if !self.ascii {
                return;
            }
            let (bytes, count) = (text.as_bytes(), self.letters.len());
            let letter = |at: Option<usize>| at.and_then(|at| bytes.get(at)).map(|byte| char::from(*byte));
            let alone = |start: usize| self.is_alone(letter(start.checked_sub(1)), letter(Some(start + count)));
            self.walk(bytes.iter().map(|byte| char::from(self.small(*byte))), |start| alone(start) && take((start, count)));
            return;
        }
        // A letter can have several small ones: each is kept with the place of its own.
        let letters: Vec<char> = text.chars().collect();
        let mut small = Vec::with_capacity(letters.len());
        for (at, letter) in letters.iter().enumerate() {
            if self.match_case {
                small.push((*letter, at));
            } else {
                small.extend(letter.to_lowercase().map(|letter| (letter, at)));
            }
        }
        let place = |start: usize| {
            let ((_, first), (_, last)) = (small.get(start)?, small.get(start + self.letters.len() - 1)?);
            Some((*first, last + 1 - first))
        };
        let alone = |(start, length): (usize, usize)| {
            self.is_alone(start.checked_sub(1).and_then(|at| letters.get(at)).copied(), letters.get(start + length).copied())
        };
        self.walk(small.iter().map(|(letter, _)| *letter), |start| place(start).is_some_and(|at| alone(at) && take(at)));
    }

    /// Gives `stops` each start of these letters in `text`, until it says yes. Each letter of the text is read once, whatever this
    /// repeats: after a part that matches, `back` says how much of it can start another one (Knuth, Morris and Pratt).
    fn walk(&self, text: impl Iterator<Item = char>, mut stops: impl FnMut(usize) -> bool) {
        let mut same = 0;
        for (at, letter) in text.enumerate() {
            same = longer(&self.letters, &self.back, same, letter);
            if same == self.letters.len() {
                if stops(at + 1 - same) {
                    return;
                }
                same = self.back.get(same - 1).copied().unwrap_or(0);
            }
        }
    }

    fn small(&self, byte: u8) -> u8 {
        if self.match_case { byte } else { byte.to_ascii_lowercase() }
    }

    fn is_alone(&self, before: Option<char>, after: Option<char>) -> bool {
        !(self.alone.0 && before.is_some_and(is_name_char) || self.alone.1 && after.is_some_and(is_name_char))
    }
}

/// A constant with the escapes of its texts read, as the diagram shows it; none when it has no escape.
fn read(operand: &Operand, names: &Interner) -> Option<String> {
    fn has_escape(operand: &Operand) -> bool {
        match operand {
            Operand::Text(_, text) => text.contains('\\'),
            Operand::Array(_, values) => values.iter().any(has_escape),
            _ => false,
        }
    }
    fn write(operand: &Operand, names: &Interner, read: &mut String) {
        match operand {
            Operand::Text(_, text) => {
                read.push('"');
                read.push_str(&signs(&read_escapes(text)));
                read.push('"');
            }
            Operand::Array(_, values) => {
                read.push('[');
                for (nth, value) in values.iter().enumerate() {
                    if nth > 0 {
                        read.push_str(", ");
                    }
                    write(value, names, read);
                }
                read.push(']');
            }
            _ => read.push_str(&write_operand(operand, names, usize::MAX)),
        }
    }
    has_escape(operand).then(|| {
        let mut read = String::new();
        write(operand, names, &mut read);
        read
    })
}

/// How many of the first `letters` end a text whose end had `same` of them, once `letter` follows.
fn longer(letters: &[char], back: &[usize], mut same: usize, letter: char) -> usize {
    while same > 0 && letters.get(same) != Some(&letter) {
        same = back.get(same - 1).copied().unwrap_or(0);
    }
    same + usize::from(letters.get(same) == Some(&letter))
}

fn normalized(text: String) -> Cow<'static, str> {
    match normalize(&text) {
        Cow::Borrowed(_) => Cow::Owned(text),
        Cow::Owned(composed) => Cow::Owned(composed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find(sought: &str, match_case: bool, whole_word: bool, text: &str) -> Option<(usize, usize)> {
        Sought::new(sought, match_case, whole_word).and_then(|sought| sought.find(text))
    }

    #[test]
    fn small_and_capital_letters_are_the_same_unless_asked() {
        for (sought, text, any, exact) in [
            ("volt", "MEAS:VOLT:DC?", Some((5, 4)), None),
            ("VOLT", "MEAS:VOLT:DC?", Some((5, 4)), Some((5, 4))),
            ("\u{e9}tat", "l'\u{c9}TAT", Some((2, 4)), None),
            // The letter alone, then with its accent apart: one spelling.
            ("e\u{301}tat", "\u{e9}tat", Some((0, 4)), Some((0, 4))),
            // One capital letter that has two small ones.
            ("x", "\u{130}x", Some((1, 1)), Some((1, 1))),
            ("ohm", "volt", None, None),
            ("volts", "volt", None, None),
            // What starts it again in it: the last two of `aab` that fail start the one that matches.
            ("aab", "aaab", Some((1, 3)), Some((1, 3))),
            ("abac", "ababac", Some((2, 4)), Some((2, 4))),
        ] {
            assert_eq!(find(sought, false, false, text), any, "{sought} in {text}");
            assert_eq!(find(sought, true, false, text), exact, "{sought} in {text}, its case");
        }
        assert!(Sought::new("", false, false).is_none());
    }

    #[test]
    fn a_whole_word_has_no_part_of_a_name_around_it() {
        for (sought, text, expected) in [
            ("volt", "voltage volt", Some((8, 4))),
            ("volt", "my_volt", None),
            ("volt", "\"MEAS:VOLT:DC?\"", Some((6, 4))),
            ("\u{e9}t\u{e9}", "\u{e9}t\u{e9}s \u{e9}t\u{e9}", Some((5, 3))),
            // It ends with no part of a name: what follows does not matter.
            ("VOLT:", "MEAS:VOLT:DC?", Some((5, 5))),
            // The first is after a name, and the second starts in it.
            ("a a", "xa a a", Some((3, 3))),
        ] {
            assert_eq!(find(sought, false, true, text), expected, "{sought} in {text}");
        }
    }

    /// Counted by hand, in code points: `\u{e9}` is one, and so is the end of a line.
    #[test]
    fn every_place_of_a_text_is_found_line_by_line() {
        let text = "volt = 1\n// Volt \u{e9}\u{e9} volt\nvoltage\n";
        assert_eq!(places(text, "volt", false, false, 9), [0..4, 12..16, 20..24, 25..29]);
        assert_eq!(places(text, "volt", true, true, 9), [0..4, 20..24]);
        assert_eq!(places(text, "volt", false, false, 2), [0..4, 12..16]);
        assert_eq!(places("aaaaa", "aa", false, false, 9), [0..2, 2..4], "none over another");
        assert_eq!(places(text, "", false, false, 9), []);
    }

    #[test]
    fn a_long_text_is_cut_around_what_matches() {
        let text = format!("{}volt{}", "a".repeat(300), "b".repeat(300));
        let (cut, (start, length)) = cut_around(&text, (300, 4));
        assert_eq!(cut.chars().count(), MAX_TEXT);
        assert!(cut.starts_with('\u{2026}') && cut.ends_with('\u{2026}'));
        assert_eq!(cut.chars().skip(start).take(length).collect::<String>(), "volt");
        let exact = "c".repeat(MAX_TEXT);
        assert_eq!(cut_around(&exact, (0, 1)), (exact.clone(), (0, 1)));
        assert_eq!(cut_around("a volt", (2, 4)), ("a volt".to_owned(), (2, 4)));
    }
}
