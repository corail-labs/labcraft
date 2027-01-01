//! `kit-i18n`: the language of the window of an IDE, for any IDE (`docs/ide.md`, section 11). Every text that the window shows
//! goes through it: the code gives the English, and the catalog of the language, in the format of `craft-i18n`, gives the
//! rest. A text with no translation is the English itself.
//!
//! - [`tl!`]: a text. [`tf!`]: a sentence with values in it. [`tn!`]: a sentence with a count. They give what to show now.
//! - [`tc!`]: a word that has another meaning elsewhere in the window, with the one it has here.
//! - [`en!`]: a text of a table, in English, which [`text`] translates where it is shown.
//! - [`says!`] and [`counts!`]: a sentence kept from one frame to the next, a [`Said`]: it follows the language when that
//!   changes, and it still has its English.
//! - [`command`]: the name of a command. [`message`]: a text that came whole, in English, from under the window.
//!
//! Each macro takes its text as a literal and nothing else, so that a reader of the source finds every one of them. A value of a
//! sentence has a name (`{file}`), which a translation may put elsewhere, and both are compared when the program compiles.
//!
//! What a user wrote, a value of a program, a file, an id and what a command answers never go through it.
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable,
    clippy::indexing_slicing,
    clippy::string_slice
)]
#![forbid(unsafe_code)]

mod said;

use std::cell::Cell;
use std::sync::{Arc, LazyLock, OnceLock};

pub use craft_i18n::{Embedded, Lang};
pub use said::{Said, Value};

/// The catalogs that the app gave, once.
static GIVEN: OnceLock<Arc<craft_i18n::I18n>> = OnceLock::new();
/// English alone, until then.
static NONE: LazyLock<Arc<craft_i18n::I18n>> = LazyLock::new(|| Arc::new(craft_i18n::I18n::new(&[], &[]).0));

thread_local! {
    /// The language of the window, which one thread draws.
    static CURRENT: Cell<Lang> = const { Cell::new(Lang::EN) };
}

fn i18n() -> &'static Arc<craft_i18n::I18n> {
    GIVEN.get().unwrap_or(&NONE)
}

/// The catalogs of the app, each language of which it offers. The first ones given stay.
pub fn give(catalogs: &'static Embedded) {
    GIVEN.get_or_init(|| {
        let offered: Vec<&str> = catalogs.iter().map(|(code, ..)| *code).collect();
        Arc::new(craft_i18n::I18n::new(catalogs, &offered).0)
    });
}

/// The catalogs, for the widgets of `craft-ui`, which look up their own words.
pub fn catalogs() -> Arc<craft_i18n::I18n> {
    Arc::clone(i18n())
}

/// The language of `code` (`en`, `fr`), if the app offers it.
pub fn from_code(code: &str) -> Option<Lang> {
    i18n().from_code(code)
}

/// The language offered that the system asks for first, else English.
pub fn of_the_system() -> Lang {
    i18n().system_lang()
}

/// The language that this thread shows.
pub fn language() -> Lang {
    CURRENT.get()
}

/// This thread shows `language` from now on.
pub fn set_language(language: Lang) {
    CURRENT.set(language);
}

/// What `show` gives in English, whatever the language shown: for the id of a widget, which never follows the language.
pub fn in_english<T>(show: impl FnOnce() -> T) -> T {
    let shown = CURRENT.replace(Lang::EN);
    let english = show();
    CURRENT.set(shown);
    english
}

/// `english` in the language shown: for a text of a table, written there with [`en!`].
pub fn text(english: &str) -> &str {
    i18n().t(language(), english)
}

/// `english` in the language shown, in the meaning `context`. [`tc!`] calls it.
#[doc(hidden)]
pub fn text_in<'a>(context: &str, english: &'a str) -> &'a str {
    i18n().tc(language(), context, english)
}

/// The name of the command `id`, `label` in English.
pub fn command<'a>(id: &str, label: &'a str) -> &'a str {
    i18n().tid(language(), id, label)
}

/// A text that came whole, in English, from under the window (the session, a drawing), each of its lines by itself: as a text
/// that the window writes too, else by the template of a message.
pub fn message(english: &str) -> String {
    message_in(language(), english)
}

fn message_in(language: Lang, english: &str) -> String {
    if language == Lang::EN {
        return english.to_owned();
    }
    let line = |line: &str| match i18n().get(language, "", line) {
        _ if line.is_empty() => String::new(),
        Some(text) => text.to_owned(),
        None => i18n().message(language, line),
    };
    english.split('\n').map(line).collect::<Vec<_>>().join("\n")
}

/// The name of a key of the keyboard, as its cap shows it: `Shift`, `Enter`.
pub fn key(english: &str) -> &str {
    i18n().get(language(), "key", english).unwrap_or(english)
}

/// `text` as a search compares it: no capital, no accent, and the apostrophe of the keyboard, so that `reglages` finds `Réglages`.
pub fn searched(text: &str) -> String {
    static FOLDER: LazyLock<craft_i18n::Folder> = LazyLock::new(|| craft_i18n::Folder::new("en"));
    FOLDER.key(text).replace(['\u{2018}', '\u{2019}'], "'")
}

/// The letters of [`searched`], each with the letter of `text` that it comes from, by its place: `œ` gives an `o` and an `e`.
pub fn searched_letters(text: &str) -> Vec<(usize, char)> {
    let mut letters = Vec::with_capacity(text.len());
    for (at, letter) in text.chars().enumerate() {
        if letter.is_ascii() {
            letters.push((at, letter.to_ascii_lowercase()));
        } else {
            letters.extend(searched(letter.encode_utf8(&mut [0; 4])).chars().map(|folded| (at, folded)));
        }
    }
    letters
}

/// `a`, `a and b`, `a, b and c`.
pub fn list(items: Vec<Said>) -> Said {
    let mut items = items.into_iter();
    let Some(mut listed) = items.next() else { return Said::as_it_is(String::new()) };
    let mut items = items.peekable();
    while let Some(next) = items.next() {
        listed = if items.peek().is_some() {
            says!("{list}, {next}", list = listed, next)
        } else {
            says!("{list} and {last}", list = listed, last = next)
        };
    }
    listed
}

/// `text`, already in the language shown, with each `{name}` filled from `values`: for a text of a table. [`tf!`] does both.
///
/// A value goes in as it is. `craft_i18n::fmt` puts marks of direction around one that holds Arabic or Hebrew, and both it and
/// `fmt_plain` take those that it has out: a path would not be copied as it is, and one that hides such a mark would not show it.
pub fn fill(text: &str, values: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('{') {
        out.push_str(before);
        let found = after.split_once('}').and_then(|(name, after)| values.iter().find(|(known, _)| *known == name).map(|(_, value)| (*value, after)));
        rest = match found {
            Some((value, after)) => {
                out.push_str(value);
                after
            }
            // No value of that name: the brace is a letter like another.
            None => {
                out.push('{');
                after
            }
        };
    }
    out.push_str(rest);
    out
}

/// `one` or `other`, as the language counts, with `{n}` as the window writes every number: its digits alone.
fn count_in(language: Lang, n: u64, one: &str, other: &str, values: &[(&str, &str)]) -> String {
    // A singular with no digit ("a hole") is a sentence by itself: a row of a plural has the same values in all its forms.
    let counted = if one.contains("{n}") {
        i18n().trn_plain(language, n, one, other)
    } else if n == 1 {
        i18n().t(language, one).to_owned()
    } else {
        fill(i18n().t(language, other), &[("n", &n.to_string())])
    };
    if values.is_empty() { counted } else { fill(&counted, values) }
}

#[doc(hidden)]
pub fn count(n: u64, one: &str, other: &str, values: &[(&str, &str)]) -> String {
    count_in(language(), n, one, other, values)
}

/// The names between braces of `text` are those of `names`, no more and no less: an error of compilation otherwise.
#[doc(hidden)]
pub const fn same_names(text: &str, names: &[&str]) -> bool {
    let bytes = text.as_bytes();
    let mut used = 0;
    let mut name = 0;
    while name < names.len() {
        if holds(bytes, names, name) {
            used += 1;
        }
        name += 1;
    }
    used == names.len() && known_names(text, names)
}

/// The names between braces of `text` are all in `names`, which may have more: the singular of a count may leave some out.
#[doc(hidden)]
pub const fn known_names(text: &str, names: &[&str]) -> bool {
    let bytes = text.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        if byte(bytes, at) == b'{' && !names_one(bytes, at, names) {
            return false;
        }
        at += 1;
    }
    true
}

const fn byte(bytes: &[u8], at: usize) -> u8 {
    match bytes.split_at_checked(at) {
        Some((_, [first, ..])) => *first,
        _ => 0,
    }
}

const fn name_at<'a>(names: &[&'a str], at: usize) -> &'a [u8] {
    match names.split_at_checked(at) {
        Some((_, [first, ..])) => first.as_bytes(),
        _ => &[],
    }
}

/// `{name}` stands at `at`.
const fn is_at(bytes: &[u8], at: usize, name: &[u8]) -> bool {
    let mut letter = 0;
    while letter < name.len() {
        if byte(bytes, at + 1 + letter) != byte(name, letter) {
            return false;
        }
        letter += 1;
    }
    byte(bytes, at) == b'{' && byte(bytes, at + 1 + name.len()) == b'}'
}

const fn holds(bytes: &[u8], names: &[&str], name: usize) -> bool {
    let mut at = 0;
    while at < bytes.len() {
        if is_at(bytes, at, name_at(names, name)) {
            return true;
        }
        at += 1;
    }
    false
}

const fn names_one(bytes: &[u8], at: usize, names: &[&str]) -> bool {
    let mut name = 0;
    while name < names.len() {
        if is_at(bytes, at, name_at(names, name)) {
            return true;
        }
        name += 1;
    }
    false
}

/// A text of the window, in the language shown: `tl!("Cancel")`.
#[macro_export]
macro_rules! tl {
    ($text:literal) => {
        $crate::text($text)
    };
}

/// A word that has another meaning elsewhere in the window, in the language shown: `tc!("a line of the diagram", "wire")`.
#[macro_export]
macro_rules! tc {
    ($context:literal, $text:literal) => {
        $crate::text_in($context, $text)
    };
}

/// A text of a table, which stays in English there: [`text`] translates it where it is shown.
#[macro_export]
macro_rules! en {
    ($text:literal) => {
        $text
    };
}

/// A sentence with values in it, in the language shown: `tf!("You have {version}.", version)`, or `version = release.version`.
#[macro_export]
macro_rules! tf {
    ($text:literal, $($name:ident $(= $value:expr)?),+ $(,)?) => {{
        const { assert!($crate::same_names($text, &[$(stringify!($name)),+]), "the names between braces are not those of the values") };
        $crate::fill($crate::text($text), &[$((stringify!($name), &*($crate::value!($name $(= $value)?)).to_string())),+])
    }};
}

/// A sentence with a count, in the language shown: `tn!(found, "{n} result", "{n} results")`, then its other values as in [`tf!`].
#[macro_export]
macro_rules! tn {
    ($n:expr, $one:literal, $other:literal $(, $name:ident $(= $value:expr)?)* $(,)?) => {{
        const { assert!($crate::same_names($other, &["n" $(, stringify!($name))*]), "the names between braces are not `n` and those of the values") };
        const { assert!($crate::known_names($one, &["n" $(, stringify!($name))*]), "a name between braces of the singular is not one of the values") };
        $crate::count($n as u64, $one, $other, &[$((stringify!($name), &*($crate::value!($name $(= $value)?)).to_string())),*])
    }};
}

/// A sentence kept, a [`Said`], with or without values: `says!("The file {file} is gone", file)`.
#[macro_export]
macro_rules! says {
    ($text:literal $(,)?) => {
        $crate::Said::of($text, ::std::vec::Vec::new())
    };
    ($text:literal, $($name:ident $(= $value:expr)?),+ $(,)?) => {{
        const { assert!($crate::same_names($text, &[$(stringify!($name)),+]), "the names between braces are not those of the values") };
        $crate::Said::of($text, ::std::vec![$((stringify!($name), $crate::Value::said($crate::value!($name $(= $value)?)))),+])
    }};
}

/// A sentence kept, with a count, as [`tn!`] says it.
#[macro_export]
macro_rules! counts {
    ($n:expr, $one:literal, $other:literal $(, $name:ident $(= $value:expr)?)* $(,)?) => {{
        const { assert!($crate::same_names($other, &["n" $(, stringify!($name))*]), "the names between braces are not `n` and those of the values") };
        const { assert!($crate::known_names($one, &["n" $(, stringify!($name))*]), "a name between braces of the singular is not one of the values") };
        $crate::Said::counted($n as u64, $one, $other, ::std::vec![$((stringify!($name), $crate::Value::said($crate::value!($name $(= $value)?)))),*])
    }};
}

#[doc(hidden)]
#[macro_export]
macro_rules! value {
    ($name:ident) => {
        $name
    };
    ($name:ident = $value:expr) => {
        $value
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `show` gives in the pseudo locale, which marks what it looks up.
    fn marked<T>(show: impl FnOnce() -> T) -> T {
        set_language(Lang::PSEUDO);
        let shown = show();
        set_language(Lang::EN);
        shown
    }

    #[test]
    fn a_text_with_no_translation_is_its_english() {
        let (file, lines) = ("main.lcf", 3);
        assert_eq!(tl!("Cancel"), "Cancel");
        assert_eq!(text(en!("Cancel")), "Cancel");
        assert_eq!(tc!("a line of the diagram", "wire"), "wire");
        assert_eq!(tf!("{file}, line {line}", file, line = lines + 1), "main.lcf, line 4");
        assert_eq!(command("run.start", "Start run"), "Start run");
        assert_eq!(message("one\n\ntwo"), "one\n\ntwo");
    }

    #[test]
    fn a_count_is_written_with_its_digits_alone() {
        assert_eq!(tn!(1, "{n} result", "{n} results"), "1 result");
        assert_eq!(tn!(0, "{n} result", "{n} results"), "0 results");
        // Whatever the region of the system writes between the thousands.
        assert_eq!(tn!(12_345, "{n} result in {file}", "{n} results in {file}", file = "a"), "12345 results in a");
        // One may say it without its digit.
        assert_eq!(tn!(1, "a hole", "{n} holes"), "a hole");
    }

    #[test]
    fn a_value_is_never_read_as_a_text() {
        let name = "{other}";
        assert_eq!(tf!("{name} and {other}", name, other = "b"), "{other} and b");
        assert_eq!(tn!(2, "{n} use of {name}", "{n} uses of {name}", name = "{n}"), "2 uses of {n}");
    }

    /// An Arabic path, and a name that hides a mark of direction (U+2067), go in with no mark more and no mark less.
    #[test]
    fn a_value_goes_in_as_it_is() {
        for file in ["C:/Users/أحمد/settings.toml", "a\u{2067}b.lcf"] {
            assert_eq!(tf!("cannot read `{file}`: {why}", file, why = "gone"), format!("cannot read `{file}`: gone"));
            assert_eq!(says!("cannot read `{file}`", file).english(), format!("cannot read `{file}`"));
            assert_eq!(tn!(2, "{n} use of {file}", "{n} uses of {file}", file), format!("2 uses of {file}"));
        }
    }

    #[cfg(debug_assertions)]
    #[test]
    fn the_pseudo_locale_marks_what_is_looked_up() {
        let name = "a";
        assert_eq!(marked(|| tl!("Cancel").to_owned()), "⟦Cancel⟧");
        assert_eq!(marked(|| tc!("a line of the diagram", "wire").to_owned()), "⟦wire⟧");
        assert_eq!(marked(|| tf!("Rename {name}", name)), "⟦Rename a⟧");
        assert_eq!(marked(|| tn!(2, "{n} result", "{n} results")), "⟦2 results⟧");
        assert_eq!(marked(|| command("run.start", "Start run").to_owned()), "⟦Start run⟧");
        assert_eq!(marked(|| message("one\n\ntwo")), "⟦one⟧\n\n⟦two⟧");
        assert_eq!(marked(|| (in_english(|| tl!("Cancel")), tl!("Cancel").to_owned())), ("Cancel", "⟦Cancel⟧".to_owned()));
        assert_eq!(tl!("Cancel"), "Cancel", "the language is that of now");
    }

    #[cfg(debug_assertions)]
    #[test]
    fn a_sentence_kept_follows_the_language() {
        let inner = says!("the function {name}", name = "main");
        let said = says!("Removed {what}", what = inner);
        let counted = counts!(2, "{n} node of {name}", "{n} nodes of {name}", name = "main");
        assert_eq!(said.to_string(), "Removed the function main");
        assert_eq!(marked(|| said.to_string()), "⟦Removed ⟦the function main⟧⟧");
        assert_eq!(marked(|| said.english()), "Removed the function main", "its English, whatever the language");
        assert_eq!(marked(|| counted.to_string()), "⟦2 nodes of main⟧");
        assert_eq!(marked(|| counted.english()), "2 nodes of main");
        assert_eq!(marked(|| Said::as_it_is("as it is".to_owned()).to_string()), "as it is");
        assert_eq!(marked(|| Said::message("as it came".to_owned()).to_string()), "⟦as it came⟧");
        let command = says!("{command}: later", command = Said::command("run.start".to_owned(), "Start run"));
        assert_eq!((marked(|| command.to_string()), command.to_string()), ("⟦⟦Start run⟧: later⟧".to_owned(), "Start run: later".to_owned()));
    }

    #[test]
    fn a_search_leaves_capitals_and_accents_aside() {
        assert_eq!(searched("Réglages ÉCRITS"), "reglages ecrits");
        assert_eq!(searched("d\u{2019}aperçu"), "d'apercu");
        assert_eq!(searched_letters("\u{152}É"), [(0, 'o'), (0, 'e'), (1, 'e')]);
        // A letter folded alone gives what it gives in its word.
        for name in ["전압", "mise_en_œuvre", "ガス", "Straße"] {
            assert_eq!(searched_letters(name).into_iter().map(|(_, letter)| letter).collect::<String>(), searched(name), "{name}");
        }
    }

    #[test]
    fn a_list_ends_with_and() {
        let of = |items: &[&str]| list(items.iter().map(|item| Said::as_it_is((*item).to_owned())).collect()).to_string();
        assert_eq!([of(&[]), of(&["a"]), of(&["a", "b"]), of(&["a", "b", "c", "d"])], ["", "a", "a and b", "a, b, c and d"]);
    }

    #[test]
    fn the_names_of_a_sentence_are_those_of_its_values() {
        assert!(same_names("no name", &[]));
        assert!(same_names("{a} then {b}, {a}", &["a", "b"]));
        assert!(!same_names("{a}", &["a", "b"]), "a value that the sentence does not have");
        assert!(!same_names("{a} {b}", &["a"]), "a name with no value");
        assert!(known_names("a hole", &["n", "a"]) && known_names("{n} of {a}", &["n", "a"]), "a singular may leave a value out");
        assert!(!known_names("{n} of {b}", &["n", "a"]), "and has no other");
        for left_over in ["{} {a}", "{{a}} {a}", "{a:.1} {a}", "{a"] {
            assert!(!same_names(left_over, &["a"]), "{left_over}");
        }
    }
}
