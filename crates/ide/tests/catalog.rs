//! The catalogs of `i18n/` are whole (docs/architecture.md, 12.7): each row reads, each text that the window looks up has its row, and each row is
//! still looked up. The list of the texts is read in the source: the macros of `kit_i18n` take their English as a literal and nothing
//! else, and the tables of `engine` that the window shows (the commands, the settings, the kinds of a report) are asked for theirs.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use kit_i18n::{Lang, from_code};
use labcraft_engine::bug_report::Kind;
use labcraft_engine::consent::ConsentAnswer;
use labcraft_engine::view::jumps::Way;
use labcraft_engine::{registry, settings};
use labcraft_types::Bound;

/// What a row is found by: its context, and its English.
type Row = (String, String);

const FRENCH: &str = include_str!("../../../i18n/fr.tsv");

/// Where the window writes its texts, from the root of the repository.
const WINDOW: [&str; 8] = [
    "kit/kit-i18n/src",
    "kit/kit-shell/src",
    "kit/kit-text-egui/src",
    "crates/editor/src",
    "crates/panel/src",
    "crates/ide/src",
    "apps/labcraft/src",
    "apps/labcraft-web/src",
];

/// Where a message that the window shows by [`kit_i18n::message`] is written, apart from those.
const MESSAGES: [&str; 4] = ["crates/diagram/src", "crates/check/src", "crates/edit/src", "crates/engine/src"];

/// The context that no macro writes: the keys of the keyboard.
const KEY: &str = "key";

/// The words that the widgets of `craft-ui` and the menus of `craft-menu` look up by themselves and that the window shows: the last
/// entry of `File`, the buttons of the window, the dock and its tabs. The others that they have are not for a window of LabCraft.
const WIDGETS: &[&str] = &[
    "Exit",
    "Click to show {panel}",
    "Quit",
    "Quit {app}",
    "Minimize",
    "Maximize",
    "Restore",
    "Close {tab}",
    "Close {name}",
    "{tab}, modified",
    "Move tab group",
    "Move panel window",
    "Resize panel window",
    "Close panel window",
    "Move panel column",
    "Resize panels",
    "Close Panel",
    "Close Panel Group",
    "Close Tab Group",
    "Panel Menu",
    "Tab Group",
    "Document Tabs",
    "Panels",
    "Title Bar",
    "Menu bar",
    "Main menu",
    "Expand column",
    "Collapse column to icons",
    "Collapse panel to icon",
    "Show {pane}",
    "Hide {pane}",
    "Move bar",
    "Undock Panel",
    "Undock Panel Group",
    "Float",
    "Pane options",
];

/// A piece of a source: a literal text, or a letter of the code outside the comments.
#[derive(Debug, PartialEq)]
enum Piece {
    Text(String),
    Code(char),
}

/// The pieces of `source`: what a comment or the literal of a letter holds is left out.
fn pieces(source: &str) -> Vec<Piece> {
    let letters: Vec<char> = source.chars().collect();
    let at = |index: usize| letters.get(index).copied().unwrap_or('\0');
    let mut found = Vec::new();
    let mut i = 0;
    while i < letters.len() {
        match at(i) {
            '/' if at(i + 1) == '/' => {
                while i < letters.len() && at(i) != '\n' {
                    i += 1;
                }
            }
            '/' if at(i + 1) == '*' => {
                i += 2;
                while i < letters.len() && !(at(i) == '*' && at(i + 1) == '/') {
                    i += 1;
                }
                i += 2;
            }
            'r' if (at(i + 1) == '"' || at(i + 1) == '#') && !(i > 0 && (at(i - 1).is_alphanumeric() || at(i - 1) == '_')) => {
                let hashes = (i + 1..).take_while(|index| at(*index) == '#').count();
                if at(i + 1 + hashes) != '"' {
                    found.push(Piece::Code('r'));
                    i += 1;
                    continue;
                }
                let start = i + 2 + hashes;
                let ends = |index: usize| at(index) == '"' && (1..=hashes).all(|hash| at(index + hash) == '#');
                let end = (start..letters.len()).find(|index| ends(*index)).unwrap_or(letters.len());
                found.push(Piece::Text(letters[start..end].iter().collect()));
                i = end + 1 + hashes;
            }
            '"' => {
                let mut text = String::new();
                i += 1;
                while i < letters.len() && at(i) != '"' {
                    if at(i) != '\\' {
                        text.push(at(i));
                        i += 1;
                        continue;
                    }
                    i += 2;
                    match at(i - 1) {
                        'n' => text.push('\n'),
                        't' => text.push('\t'),
                        'r' => text.push('\r'),
                        '\n' => {
                            while at(i).is_whitespace() {
                                i += 1;
                            }
                        }
                        'u' => {
                            let code: String = letters[i..].iter().skip(1).take_while(|letter| **letter != '}').collect();
                            i += code.chars().count() + 2;
                            text.extend(u32::from_str_radix(&code, 16).ok().and_then(char::from_u32));
                        }
                        other => text.push(other),
                    }
                }
                found.push(Piece::Text(text));
                i += 1;
            }
            // A letter, and not a lifetime.
            '\'' if at(i + 1) == '\\' => {
                i += 3;
                while i < letters.len() && at(i) != '\'' {
                    i += 1;
                }
                i += 1;
            }
            '\'' if at(i + 2) == '\'' => i += 3,
            letter => {
                found.push(Piece::Code(letter));
                i += 1;
            }
        }
    }
    found
}

/// The code of `source` before the module of its tests, which the crates of the window write last.
fn without_tests(source: &str) -> &str {
    const TESTS: &str = "\n#[cfg(test)]\nmod ";
    // `mod tests;`, a file of its own, may stand anywhere.
    let inline = |at: &usize| source[at + TESTS.len()..].lines().next().is_some_and(|line| line.ends_with('{'));
    source.match_indices(TESTS).map(|(at, _)| at).find(inline).map_or(source, |at| &source[..at])
}

/// The rows that the macros of `source` look up.
fn looked_up(source: &str) -> Vec<Row> {
    let pieces = pieces(source);
    let code = |index: usize| if let Some(Piece::Code(letter)) = pieces.get(index) { *letter } else { '\0' };
    let mut rows = Vec::new();
    for bang in (0..pieces.len()).filter(|index| code(*index) == '!' && code(index + 1) == '(') {
        let name: String = (0..bang).rev().map(code).take_while(|letter| letter.is_ascii_lowercase() || *letter == '_').collect();
        let name: String = name.chars().rev().collect();
        if !["tl", "tc", "en", "tf", "says", "tn", "counts"].contains(&name.as_str()) {
            continue;
        }
        let counts = ["tn", "counts"].contains(&name.as_str());
        // The literals that are arguments by themselves: the first ones, or those after the number.
        let (mut depth, mut alone, mut texts) = (0_i32, !counts, Vec::new());
        for piece in &pieces[bang + 2..] {
            match piece {
                Piece::Text(text) if depth == 0 && alone => texts.push(text.clone()),
                Piece::Code(',') if depth == 0 => alone = true,
                Piece::Code('(' | '[' | '{') => depth += 1,
                Piece::Code(')' | ']' | '}') if depth == 0 => break,
                Piece::Code(')' | ']' | '}') => depth -= 1,
                Piece::Code(letter) if letter.is_whitespace() => {}
                Piece::Code(_) if !counts || !texts.is_empty() => break,
                _ => {}
            }
        }
        // A singular that does not say its number has a row by itself.
        if let [one, other] = texts.as_slice()
            && counts
            && !one.contains("{n}")
        {
            rows.extend([one, other].map(|text| (String::new(), text.clone())));
            continue;
        }
        rows.push(match (name.as_str(), texts.as_slice()) {
            ("tc", [context, text]) => (context.clone(), text.clone()),
            ("tn" | "counts", [one, other]) => ("@plural".to_owned(), format!("{one}|{other}")),
            (_, [text]) if !counts => (String::new(), text.clone()),
            // `$text:literal`, in the macros themselves.
            (_, []) => continue,
            _ => panic!("`{name}!` takes its English as a literal: {texts:?}"),
        });
    }
    rows
}

/// The sources under `folder`, from the root of the repository, without the files of tests.
fn sources(folder: &str) -> Vec<String> {
    let mut folders = vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(folder)];
    let mut found: Vec<PathBuf> = Vec::new();
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap_or_else(|why| panic!("{}: {why}", folder.display())) {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if path.is_dir() && name != "tests" {
                folders.push(path);
            } else if name.ends_with(".rs") && name != "tests.rs" {
                found.push(path);
            }
        }
    }
    found.into_iter().map(|path| std::fs::read_to_string(path).unwrap().replace("\r\n", "\n")).collect()
}

/// Every row that the window looks up, but for those of [`KEY`] and the messages.
fn wanted() -> BTreeSet<Row> {
    let plain = |text: &str| (String::new(), text.to_owned());
    let mut rows: BTreeSet<Row> = WINDOW.iter().flat_map(|folder| sources(folder)).flat_map(|source| looked_up(without_tests(&source))).collect();
    rows.extend(registry::commands().iter().flat_map(|command| [plain(command.label), plain(command.summary)]));
    rows.extend(settings::KEYS.iter().flat_map(|key| [plain(key.title), plain(key.help)]));
    rows.extend(settings::GROUPS.iter().map(|(_, title)| plain(title)));
    rows.extend(WIDGETS.iter().map(|text| plain(text)));
    rows.extend([Way::Back, Way::Forward].map(|way| plain(way.nowhere())));
    rows.insert(plain(labcraft_engine::history::EXTERNAL_LABEL));
    rows.extend(Kind::ALL.iter().map(|kind| plain(kind.title())));
    rows.extend(ConsentAnswer::ALL.iter().map(|answer| plain(answer.label())));
    rows.extend(["Number", "Integer", "Bits"].iter().filter_map(|name| Bound::from_name(name)).map(|bound| plain(bound.described())));
    rows.retain(|(_, text)| text.chars().any(char::is_alphabetic));
    rows
}

/// The rows of the French catalog, each with its translation.
fn french() -> BTreeMap<Row, String> {
    let lines = FRENCH.lines().filter(|line| !line.is_empty() && !line.starts_with('#'));
    let row = |line: &str| {
        let row = columns_of(line);
        ((row[0].clone(), row[1].clone()), row[2].clone())
    };
    lines.map(row).collect()
}

/// The three columns of a line, as a catalog escapes them.
fn columns_of(line: &str) -> Vec<String> {
    let columns: Vec<String> = line.split('\t').map(|text| text.replace("\\n", "\n").replace("\\t", "\t")).collect();
    // The catalog has no backslash of its own, whose escape would be another rule to read here.
    assert!(!columns.iter().any(|text| text.contains('\\')), "{line}");
    assert_eq!(columns.len(), 3, "{line}");
    columns
}

fn said(rows: impl IntoIterator<Item = Row>) -> String {
    rows.into_iter().map(|(context, text)| format!("{context}\t{}\n", text.replace('\n', "\\n"))).collect()
}

#[test]
fn every_row_reads() {
    labcraft_ide::give_languages();
    let language = settings::find(settings::LANGUAGE).unwrap();
    let settings::Kind::Choice(codes, _) = language.kind else { panic!("`{}` is a choice", language.id) };
    for code in codes.iter().filter(|code| **code != "auto") {
        assert_ne!(from_code(code), None, "`{}` offers `{code}`, which has a catalog", language.id);
    }
    assert_eq!(kit_i18n::catalogs().check_all(), Vec::<String>::new());
    kit_i18n::set_language(from_code("fr").unwrap());
    assert_eq!(kit_i18n::text("Cancel"), "Annuler");
    kit_i18n::set_language(Lang::EN);
}

#[test]
fn every_text_looked_up_has_its_row() {
    let rows = french();
    let missing: Vec<Row> = wanted().into_iter().filter(|row| !rows.contains_key(row)).collect();
    assert!(missing.is_empty(), "{} texts have no row in i18n/fr.tsv:\n{}", missing.len(), said(missing));
}

#[test]
fn every_row_is_still_looked_up() {
    let wanted = wanted();
    let texts: Vec<String> = WINDOW
        .iter()
        .chain(&MESSAGES)
        .flat_map(|folder| sources(folder))
        .flat_map(|source| pieces(without_tests(&source)))
        .filter_map(|piece| if let Piece::Text(text) = piece { Some(text) } else { None })
        .collect();
    // A message is written with its values: each piece of it between two of them is in a text of the source.
    let written = |text: &str| {
        let pieces =
            text.split('{').enumerate().map(|(at, piece)| if at == 0 { piece } else { piece.split_once('}').map_or(piece, |(_, after)| after) });
        let longest = pieces.max_by_key(|piece| piece.len()).unwrap_or_default();
        texts.iter().any(|text| text.contains(longest))
    };
    let stale = french().into_keys().filter(|row| {
        let (context, text) = row;
        match context.as_str() {
            "@msg" => !written(text),
            "@msgplural" => !text.split('|').all(&written),
            "@id" => text != "language.name" && !texts.contains(text),
            context => context != KEY && !wanted.contains(row),
        }
    });
    let stale: Vec<Row> = stale.collect();
    assert!(stale.is_empty(), "{} rows of i18n/fr.tsv are looked up no more:\n{}", stale.len(), said(stale));
}

#[test]
fn the_texts_of_a_source_are_found() {
    let source = r##"
        // tl!("in a comment")
        let a = tl!("one"); let b = tc!("menu", "two \"2\"");
        says!("{what}: \
               three", what = tl!("four"));
        tn!(list.iter().map(|it| f(it, "no")).count(), "{n} place", "{n} places", of = "no");
        const X: &str = en!(r#"five"#); let c = '"'; kit_i18n::tf!("six {c}", c);
    "##;
    let found: Vec<(String, String)> = looked_up(source);
    let of = |context: &str, text: &str| (context.to_owned(), text.to_owned());
    assert_eq!(
        found,
        [
            of("", "one"),
            of("menu", "two \"2\""),
            of("", "{what}: three"),
            of("", "four"),
            of("@plural", "{n} place|{n} places"),
            of("", "five"),
            of("", "six {c}")
        ]
    );
}
