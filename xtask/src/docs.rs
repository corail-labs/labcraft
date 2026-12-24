//! `cargo xtask docs`: a document says what is true today (`AGENTS.md`), and git keeps when and by whom it was decided. It
//! is part of `lint`, which the job `lint` of the workflow `checks` runs on every pull request, one that changes only
//! prose included.

use std::path::Path;

/// The two phrases that open a mark of history, in lower case and by their words, which a line may part.
const PHRASES: &[&[&str]] = &[&["last", "updated"], &["decision", "of", "the", "owner"], &["decisions", "of", "the", "owner"]];

/// The files of `docs/` that git tracks or would add, but those that are a history: `decisions.md`, the acceptance
/// records, and what is in a folder of `docs/` (the notes of the releases, the RFCs).
pub fn check(root: &Path) -> Result<(), String> {
    let files: Vec<String> = crate::clean_room::repository_files(root, "docs")?.into_iter().filter(|path| is_read(path)).collect();
    if files.is_empty() {
        return Err("docs: no document in docs/".to_owned());
    }
    let mut found = Vec::new();
    for path in &files {
        // A file that git tracks and the working tree no longer has is a removal not yet staged.
        if !root.join(path).exists() {
            continue;
        }
        let text = std::fs::read_to_string(root.join(path)).map_err(|error| format!("docs: {path}: {error}"))?;
        found.extend(marks(&text).into_iter().map(|(line, mark)| {
            format!("{path}:{line}: `{mark}`: a document says what is true today, and git keeps its history (AGENTS.md, Documents); remove it")
        }));
    }
    crate::report("docs", files.len(), "documents", found)
}

fn is_read(path: &str) -> bool {
    let Some(name) = path.strip_prefix("docs/") else {
        return false;
    };
    name.ends_with(".md") && !name.contains('/') && name != "decisions.md" && !name.starts_with("acceptance-")
}

/// The marks of history of a document, each with its line from 1: a date `YYYY-MM-DD` and the [`PHRASES`], outside the
/// fenced blocks and the code spans.
fn marks(text: &str) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    for block in blocks(text) {
        let prose = without_code_spans(&block.text);
        let mut words: Vec<(usize, String)> = Vec::new();
        for (offset, line) in prose.split('\n').enumerate() {
            let number = block.line + offset;
            found.extend(dates(line).into_iter().map(|date| (number, date)));
            // The backtick left by a code span stays a word, which parts the words on its two sides.
            let line = line.replace('`', " ` ");
            let of_line = line.split(|c: char| !(c.is_alphanumeric() || c == '`')).filter(|word| !word.is_empty());
            words.extend(of_line.map(|word| (number, word.to_lowercase())));
        }
        for phrase in PHRASES {
            for window in words.windows(phrase.len()) {
                if let Some((number, _)) = window.first()
                    && window.iter().map(|(_, word)| word.as_str()).eq(phrase.iter().copied())
                {
                    found.push((*number, phrase.join(" ")));
                }
            }
        }
    }
    found.sort();
    found
}

/// Lines that follow each other in one paragraph, item, title or row, where a code span or a phrase can go on from one
/// line to the next. `line` is the number of the first.
struct Block {
    line: usize,
    text: String,
}

/// The blocks of a document, its fenced blocks left out.
fn blocks(text: &str) -> Vec<Block> {
    let mut blocks: Vec<Block> = Vec::new();
    let mut fence: Option<(char, usize)> = None;
    let mut open = false;
    for (index, line) in text.lines().enumerate() {
        let trimmed = line.trim_start();
        if let Some((mark, length)) = fence {
            let (closing, rest) = run_of(trimmed, mark);
            if closing >= length && rest.trim().is_empty() {
                fence = None;
            }
            continue;
        }
        fence = ['`', '~'].into_iter().find_map(|mark| {
            let (length, info) = run_of(trimmed, mark);
            // After backticks, a backtick on the same line makes a code span, not a fence.
            (length >= 3 && !(mark == '`' && info.contains('`'))).then_some((mark, length))
        });
        if fence.is_some() || trimmed.is_empty() {
            open = false;
            continue;
        }
        match blocks.last_mut() {
            Some(block) if open && !starts_a_block(trimmed) => {
                block.text.push('\n');
                block.text.push_str(line);
            }
            _ => blocks.push(Block { line: index + 1, text: line.to_owned() }),
        }
        open = !trimmed.starts_with('#');
    }
    blocks
}

/// The number of `mark` that `text` starts with, and the text after them.
fn run_of(text: &str, mark: char) -> (usize, &str) {
    let rest = text.trim_start_matches(mark);
    ((text.len() - rest.len()) / mark.len_utf8(), rest)
}

/// A title, an item of a list or a row of a table.
fn starts_a_block(trimmed: &str) -> bool {
    let after_number = trimmed.trim_start_matches(|c: char| c.is_ascii_digit());
    ["#", "|", "- ", "* ", "+ "].iter().any(|start| trimmed.starts_with(start))
        || (after_number.len() < trimmed.len() && (after_number.starts_with(". ") || after_number.starts_with(") ")))
}

/// `text` with each code span, from a run of backticks to the next run of the same length, replaced by one backtick and
/// its line ends, so that the lines keep their numbers and the words around it do not meet. A run that nothing closes is
/// text.
fn without_code_spans(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('`') {
        let (before, from) = rest.split_at(start);
        out.push_str(before);
        let (length, after) = run_of(from, '`');
        match closing(after, length) {
            Some((inside, next)) => {
                out.push('`');
                out.extend(inside.chars().filter(|c| *c == '\n'));
                rest = next;
            }
            None => {
                out.extend(std::iter::repeat_n('`', length));
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// What is before the next run of exactly `length` backticks, and what is after it.
fn closing(text: &str, length: usize) -> Option<(&str, &str)> {
    let mut at = 0;
    loop {
        let (_, tail) = text.split_at_checked(at)?;
        let start = at + tail.find('`')?;
        let (inside, from) = text.split_at_checked(start)?;
        let (found, after) = run_of(from, '`');
        if found == length {
            return Some((inside, after));
        }
        at = start + found;
    }
}

/// The dates `YYYY-MM-DD` of a line: four, two and two digits, that no other digit touches.
fn dates(line: &str) -> Vec<String> {
    let runs = line.split(|c: char| !(c.is_ascii_digit() || c == '-'));
    let mut found = Vec::new();
    for run in runs {
        let parts: Vec<&str> = run.split('-').collect();
        for window in parts.windows(3) {
            if let [year, month, day] = window
                && (year.len(), month.len(), day.len()) == (4, 2, 2)
            {
                found.push(window.join("-"));
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::{is_read, marks};

    fn found(text: &str) -> Vec<(usize, String)> {
        marks(text)
    }

    fn one(line: usize, mark: &str) -> Vec<(usize, String)> {
        vec![(line, mark.to_owned())]
    }

    // Every case is written by hand from the rule of AGENTS.md, "Documents", not from the output of `marks`.
    #[test]
    fn a_date_in_prose_is_a_mark() {
        assert_eq!(found("# Title\n\nDecided on 2026-12-24, after a trial.\n"), one(3, "2026-12-24"));
        assert_eq!(found("| `run` | since 2026-12-24 |\n"), one(1, "2026-12-24"));
        assert_eq!(found("## 3. The panel (2026-12-24)\n"), one(1, "2026-12-24"));
        assert_eq!(found("From 2026-12-01 to 2026-12-24.\n"), [(1, "2026-12-01".to_owned()), (1, "2026-12-24".to_owned())]);
    }

    #[test]
    fn a_phrase_is_a_mark_in_any_case_and_over_two_lines() {
        assert_eq!(found("*Last updated: yesterday.*\n"), one(1, "last updated"));
        assert_eq!(found("Text (decision of the owner).\n"), one(1, "decision of the owner"));
        assert_eq!(found("- a rule (Decisions of\n  the owner)\n"), one(1, "decisions of the owner"));
        assert_eq!(found("a rule, by decision of the\nowner\n"), one(1, "decision of the owner"));
    }

    #[test]
    fn code_is_not_read() {
        for text in [
            "```\n2026-12-24 last updated\n```\n",
            "- item\n\n  ```toml\n  day = 2026-12-24\n  ```\n",
            "~~~~\n~~~\n2026-12-24\n~~~~\n",
            "The revision `2025-11-25` of the protocol.\n",
            "The span `2025-11-25\n2025-06-18` goes over a line.\n",
            "A span ``with ` and 2025-11-25`` of two backticks.\n",
        ] {
            assert_eq!(found(text), [], "{text}");
        }
    }

    #[test]
    fn what_follows_code_is_read() {
        assert_eq!(found("```\ncode\n```\n2026-12-24\n"), one(4, "2026-12-24"));
        assert_eq!(found("`a\nb` then 2026-12-24\n"), one(2, "2026-12-24"));
        assert_eq!(found("```not a fence``` 2026-12-24\n"), one(1, "2026-12-24"));
        // The backtick that nothing closes in its item does not hide the next one.
        assert_eq!(found("- a ` alone\n- 2026-12-24 and `code`\n"), one(2, "2026-12-24"));
    }

    #[test]
    fn what_only_looks_like_a_mark_is_not_one() {
        for text in [
            "The version 0.9.0, issue #896, 1,000 nodes, 12-24 bits.\n",
            "The number 12026-12-24 and 2026-12-245.\n",
            "It is updated last. The owner of the decision.\n",
            "The last `x` updated.\n",
            "The last.\n\nUpdated files are read again.\n",
        ] {
            assert_eq!(found(text), [], "{text}");
        }
    }

    #[test]
    fn the_history_and_the_folders_are_left_out() {
        for path in ["docs/architecture.md", "docs/language-spec-v0.md", "docs/roadmap.md"] {
            assert!(is_read(path), "{path}");
        }
        for path in ["docs/decisions.md", "docs/acceptance-m0.md", "docs/releases/v0.8.0.md", "docs/rfc/a.md", "README.md", "docs/images/a.svg"] {
            assert!(!is_read(path), "{path}");
        }
    }
}
