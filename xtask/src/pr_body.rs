//! `cargo xtask pr-body FILE`: the description of a pull request, in `FILE`, keeps every box of the checklist of
//! `.github/pull_request_template.md`, and ticks the two of the clean room. These two boxes are the only place where a
//! change states that nobody used LabVIEW for it (D-23) and that no GPL, LGPL or AGPL code was read or copied for it:
//! `clean-room` and `licences` see files and dependencies, not what a contributor read (`AGENTS.md`, Non-negotiables).
//! The workflow `pr-body` runs it on every pull request, also when its description is edited; it is not part of `ci`,
//! which has no description to read.
//!
//! The boxes are read from the template, so that a change of their wording needs no change here. A box of the
//! description stands for a box of the template when its text starts with what the box states (its text without its
//! final period, nor a parenthesis that ends it, such as the one that names `cargo xtask setup`; the whole text for the
//! two of the clean room), the spaces and line breaks of both taken as one space: a note may follow, such as why
//! `cargo xtask ci` was not run, but a box reworded is missing.

use std::path::Path;

/// The template, from the root of the repository.
const TEMPLATE: &str = ".github/pull_request_template.md";

/// How the two boxes of the clean room start in the template: D-23, then the licences.
const CLEAN_ROOM: &[&str] = &["D-23:", "No GPL"];

pub fn check(root: &Path, file: &Path) -> Result<(), String> {
    let template = std::fs::read_to_string(root.join(TEMPLATE)).map_err(|error| format!("pr-body: {TEMPLATE} cannot be read: {error}"))?;
    let body = std::fs::read_to_string(file).map_err(|error| format!("pr-body: {} cannot be read: {error}", file.display()))?;
    let count = boxes(&template).len();
    crate::report("pr-body", count, "boxes of the template", problems(&template, &body)?)
}

/// What the description lacks, one line each; an error when the template itself has no box or lacks a box of the
/// clean room, since then nothing could be checked.
fn problems(template: &str, body: &str) -> Result<Vec<String>, String> {
    let wanted = boxes(template);
    if wanted.is_empty() {
        return Err(format!("pr-body: {TEMPLATE} has no box `- [ ]`"));
    }
    for start in CLEAN_ROOM {
        if !wanted.iter().any(|item| item.text.starts_with(start)) {
            return Err(format!("pr-body: {TEMPLATE} has no box that starts `{start}`"));
        }
    }
    let given = boxes(body);
    let mut problems = Vec::new();
    for item in &wanted {
        // A box of the clean room is kept whole, its period and any parenthesis included: what it states is the point.
        let clean_room = CLEAN_ROOM.iter().any(|start| item.text.starts_with(start));
        let claim = if clean_room { item.text.as_str() } else { claim(&item.text) };
        let mut found = given.iter().filter(|candidate| candidate.text.starts_with(claim)).peekable();
        if found.peek().is_none() {
            problems.push(format!("the box `{}` is missing: copy it from {TEMPLATE}, its text as it is; a note may follow it", item.text));
        } else if clean_room && !found.any(|candidate| candidate.ticked) {
            problems.push(format!("the box `{}` is not ticked: it is how a change states the clean room (AGENTS.md, Non-negotiables)", item.text));
        }
    }
    Ok(problems)
}

/// What a box of the template states: its text without its final period, nor a parenthesis that ends it, where the
/// template gives advice that a contributor's note often replaces.
fn claim(text: &str) -> &str {
    let text = text.strip_suffix('.').unwrap_or(text);
    if !text.ends_with(')') {
        return text;
    }
    // The `(` that opens the final parenthesis, nested ones counted.
    let mut depth = 0usize;
    for (at, character) in text.char_indices().rev() {
        match character {
            ')' => depth += 1,
            '(' if depth == 1 => return text.get(..at).unwrap_or(text).trim_end(),
            '(' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    text
}

/// A box of a task list: whether it is ticked, and its text with every run of spaces and line breaks as one space.
struct Item {
    ticked: bool,
    text: String,
}

/// The boxes of a Markdown text that GitHub shows, in order: an item of a list (`-`, `*`, `+`, `1.` or `1)`) that
/// starts `[ ]`, `[x]` or `[X]`, and the lines that follow it, which continue its text up to an empty line, another
/// item, a heading or a fence. A box inside an HTML comment or a fenced code block is not shown, so it does not count:
/// a box of the clean room ticked out of sight must not stand for the one the reader sees.
fn boxes(text: &str) -> Vec<Item> {
    let mut items: Vec<Item> = Vec::new();
    let mut open = false;
    let mut fence: Option<char> = None;
    for line in without_comments(text).lines() {
        let trimmed = line.trim_start();
        let fence_mark = ['`', '~'].into_iter().find(|mark| trimmed.starts_with(&mark.to_string().repeat(3)));
        if let Some(mark) = fence {
            if fence_mark == Some(mark) {
                fence = None;
            }
            continue;
        }
        if fence_mark.is_some() {
            fence = fence_mark;
            open = false;
        } else if let Some(item) = start_of_box(trimmed) {
            items.push(item);
            open = true;
        } else if open && !trimmed.is_empty() && !heading(trimmed) && list_item(trimmed).is_none() {
            if let Some(item) = items.last_mut() {
                item.text.push(' ');
                item.text.push_str(&words(line));
            }
        } else {
            open = false;
        }
    }
    items
}

fn heading(line: &str) -> bool {
    line.starts_with('#') && line.trim_start_matches('#').starts_with([' ', '\t'])
}

/// The text with its HTML comments taken out, an unclosed one to the end.
fn without_comments(text: &str) -> String {
    let mut kept = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once("<!--") {
        kept.push_str(before);
        match after.split_once("-->") {
            Some((_, tail)) => rest = tail,
            None => return kept,
        }
    }
    kept.push_str(rest);
    kept
}

/// What follows the marker of an item of a list, `-`, `*`, `+`, `1.` or `1)`, and the space after it.
fn list_item(line: &str) -> Option<&str> {
    let number = line.trim_start_matches(|character: char| character.is_ascii_digit());
    let rest = if number.len() < line.len() { number.strip_prefix(['.', ')'])? } else { line.strip_prefix(['-', '*', '+'])? };
    rest.strip_prefix([' ', '\t'])
}

fn start_of_box(line: &str) -> Option<Item> {
    let rest = list_item(line)?.trim_start().strip_prefix('[')?;
    let mut chars = rest.chars();
    let ticked = match chars.next()? {
        ' ' => false,
        'x' | 'X' => true,
        _ => return None,
    };
    let rest = chars.as_str().strip_prefix(']')?;
    if !rest.is_empty() && !rest.starts_with([' ', '\t']) {
        return None;
    }
    Some(Item { ticked, text: words(rest) })
}

fn words(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::{TEMPLATE, problems};

    // A copy of the checklist of `.github/pull_request_template.md` on 2026-12-03, so that a change of its wording, which
    // a pull request of prose may make without running the tests (architecture.md, section 8), breaks none of them.
    const CHECKLIST: &str = "\
## Checklist

- [ ] It does what the issue asks and nothing it puts out of scope.
- [ ] `cargo xtask ci` passes on my machine (`cargo xtask setup` installs what it needs).
- [ ] An expected value in a test or a corpus was worked out by hand or from the documents, never from the output of
      the program.
- [ ] D-23: I did not run, script, inspect or screenshot LabVIEW for this change, nor read any of its files.
- [ ] No GPL, LGPL or AGPL code was read or copied for it, and no NI material and no detail of a real project is in it.
- [ ] `Changes the language:` is written below when a valid program becomes invalid or changes its meaning.
";

    // The descriptions are written by hand: the template filled in as a contributor does, a box of two lines kept on
    // two lines.
    const FILLED: &str = "\
Closes #1

## What it changes

A thing.

## Checklist

- [x] It does what the issue asks and nothing it puts out of scope.
- [x] `cargo xtask ci` passes on my machine (`cargo xtask setup` installs what it needs).
- [x] An expected value in a test or a corpus was worked out by hand or from the documents, never from the output of
      the program.
- [x] D-23: I did not run, script, inspect or screenshot LabVIEW for this change, nor read any of its files.
- [x] No GPL, LGPL or AGPL code was read or copied for it, and no NI material and no detail of a real project is in it.
- [x] `Changes the language:` is written below when a valid program becomes invalid or changes its meaning.

**AI tool used, if any** (optional; for example Codex, Claude Code, Cursor, Copilot):
";

    const D23: &str = "- [x] D-23: I did not run";
    const CI: &str = "- [x] `cargo xtask ci` passes";

    /// The one problem that `body` has, which starts with `start` and says `what`.
    fn one_problem(body: &str, start: &str, what: &str) {
        let problems = check(body);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].starts_with(start) && problems[0].contains(what), "{problems:?}");
    }

    fn check(body: &str) -> Vec<String> {
        match problems(CHECKLIST, body) {
            Ok(problems) => problems,
            Err(error) => vec![error],
        }
    }

    #[test]
    fn the_template_filled_in_with_every_box_ticked_passes() {
        assert_eq!(check(FILLED), Vec::<String>::new());
    }

    #[test]
    fn the_box_of_ci_may_stay_unticked() {
        let body = FILLED.replace(CI, "- [ ] `cargo xtask ci` passes");
        assert_eq!(check(&body), Vec::<String>::new());
    }

    #[test]
    fn a_box_of_the_clean_room_unticked_fails() {
        one_problem(&FILLED.replace(D23, "- [ ] D-23: I did not run"), "the box `D-23: I did not run,", "not ticked");
        one_problem(&FILLED.replace("- [x] No GPL", "- [ ] No GPL"), "the box `No GPL, LGPL", "not ticked");
    }

    #[test]
    fn a_box_missing_fails() {
        let body = FILLED.replace(
            "- [x] An expected value in a test or a corpus was worked out by hand or from the documents, never from the output of\n      the program.\n",
            "",
        );
        one_problem(&body, "the box `An expected value", "missing");
    }

    #[test]
    fn no_checklist_at_all_fails_on_every_box() {
        let problems = check("Closes #1\n\nIt fixes the thing; `cargo xtask ci` passes.\n");
        assert_eq!(problems.len(), 6, "{problems:?}");
        assert!(problems.iter().all(|problem| problem.contains("missing")), "{problems:?}");
    }

    #[test]
    fn a_box_ticked_with_a_capital_x_passes() {
        let body = FILLED.replace(D23, "- [X] D-23: I did not run");
        assert_eq!(check(&body), Vec::<String>::new());
    }

    // The rule of the owner on #501: a note may follow the text of the template; a box reworded is missing.
    #[test]
    fn a_note_may_follow_a_box_but_a_box_reworded_is_missing() {
        let noted = FILLED
            .replace(CI, "- [ ] `cargo xtask ci` passes")
            .replace("its meaning.\n", "its meaning (it does not\n      change it).\n")
            .replace("out of scope.\n", "out of scope. (No issue: a release.)\n");
        assert_eq!(check(&noted), Vec::<String>::new());
        // The parenthesis that ends the box of `ci` is advice: a note may take its place.
        for note in [" (the step `wasm` without `sccache`, above).", ": not run, prose only."] {
            let body = FILLED.replace(
                "- [x] `cargo xtask ci` passes on my machine (`cargo xtask setup` installs what it needs).",
                &format!("- [ ] `cargo xtask ci` passes on my machine{note}"),
            );
            assert_eq!(check(&body), Vec::<String>::new(), "{note}");
        }
        one_problem(&FILLED.replace(CI, "- [ ] `cargo xtask ci` was not run"), "the box ``cargo xtask ci` passes", "missing");
    }

    // A description edited on GitHub comes with CRLF line breaks.
    #[test]
    fn a_description_with_crlf_line_breaks_passes() {
        assert_eq!(check(&FILLED.replace('\n', "\r\n")), Vec::<String>::new());
    }

    // The template itself, as it is in the repository, read as a description: it has every box, and only the two of
    // the clean room must be ticked.
    #[test]
    fn the_template_of_the_repository_has_its_two_boxes_of_the_clean_room() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(TEMPLATE);
        let unticked = match std::fs::read_to_string(&path) {
            Ok(template) => problems(&template, &template).unwrap_or_else(|error| vec![error]),
            Err(error) => vec![format!("{} cannot be read: {error}", path.display())],
        };
        // In any order: a pull request of prose may reorder the boxes without running this test.
        assert_eq!(unticked.len(), 2, "{unticked:?}");
        for start in ["the box `D-23:", "the box `No GPL"] {
            let found = unticked.iter().any(|problem| problem.starts_with(start) && problem.contains("not ticked"));
            assert!(found, "{start}: {unticked:?}");
        }
    }

    // GitHub shows neither an HTML comment nor a fenced code block: a box there does not count.
    #[test]
    fn a_box_out_of_sight_does_not_count() {
        let unticked = FILLED.replace(D23, "- [ ] D-23: I did not run");
        let hidden = "- [x] D-23: I did not run, script, inspect or screenshot LabVIEW for this change, nor read any of its files.";
        let commented = format!("<!--\n{hidden}\n-->\n{unticked}");
        one_problem(&commented, "the box `D-23:", "not ticked");
        let fenced = format!("~~~\n{hidden}\n~~~\n{unticked}");
        one_problem(&fenced, "the box `D-23:", "not ticked");
        let missing = FILLED.replace("- [x] No GPL", "<!-- - [x] No GPL").replace("is in it.\n", "is in it. -->\n");
        one_problem(&missing, "the box `No GPL", "missing");
    }

    // As GitHub reads them: a second line not indented still continues the box, and an ordered list has boxes too.
    #[test]
    fn a_box_continued_without_indent_or_in_an_ordered_list_passes() {
        assert_eq!(check(&FILLED.replace("\n      the program.", "\nthe program.")), Vec::<String>::new());
        let mut number = 0;
        let ordered: String = FILLED
            .lines()
            .map(|line| match line.strip_prefix("- [x]") {
                Some(rest) => {
                    number += 1;
                    format!("{number}. [x]{rest}\n")
                }
                None => format!("{line}\n"),
            })
            .collect();
        assert_eq!(check(&ordered), Vec::<String>::new());
    }

    // The parenthesis that ends a box is found with the ones it holds.
    #[test]
    fn a_final_parenthesis_with_a_nested_one_is_advice_too() {
        assert_eq!(super::claim("It passes (`setup` installs it (see the guide))."), "It passes");
        assert_eq!(super::claim("It passes."), "It passes");
        assert_eq!(super::claim("It (often) passes"), "It (often) passes");
    }

    // A template that lost a box of the clean room is an error of the template, not of the description.
    #[test]
    fn a_template_without_the_box_of_d23_is_an_error() {
        let template = CHECKLIST.replace("- [ ] D-23:", "- [ ] D23:");
        let result = problems(&template, FILLED);
        assert!(matches!(&result, Err(error) if error.contains("has no box that starts `D-23:`")), "{result:?}");
    }
}
