//! `cargo xtask release-notes [TAG]`: what the pull requests merged since the tag `TAG` say that a user sees, as a
//! Markdown list to group and rewrite into the note of a release (`docs/architecture.md`, section 8). Each one says it in
//! its description, under the heading that `pr_body` checks. The pull requests are those that the subjects of the commits
//! name, `Title (#12)`, as a squash merge writes them; `gh` gives their descriptions, so that one corrected on GitHub after
//! the merge is read as it is now. It writes nothing: the list goes to the standard output.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

use serde_json::Value;

use crate::pr_body;

/// A pull request merged: its title and its description.
struct Merged {
    title: String,
    body: String,
}

pub fn write(root: &Path, tag: Option<&str>) -> Result<(), String> {
    let tag = match tag {
        Some(tag) => tag.to_owned(),
        None => output(root, "git", &["describe", "--tags", "--abbrev=0", "--match", "v*"])?.trim().to_owned(),
    };
    let subjects = output(root, "git", &["log", "--reverse", "--format=%s", &format!("{tag}..HEAD"), "--"])?;
    let since = output(root, "git", &["log", "-1", "--format=%cI", &tag, "--"])?;
    let search = format!("merged:>={}", since.trim());
    let listed = output(
        root,
        "gh",
        &["pr", "list", "--state", "merged", "--base", "main", "--limit", "1000", "--search", &search, "--json", "number,title,body"],
    )?;
    print!("{}", notes(&tag, &subjects, &merged(&listed)?));
    Ok(())
}

/// What the program `name` writes to its standard output, or why it failed.
fn output(root: &Path, name: &str, args: &[&str]) -> Result<String, String> {
    let what = format!("release-notes: {name} {}", args.join(" "));
    let output = Command::new(name).args(args).current_dir(root).output().map_err(|error| format!("{what}: {error}"))?;
    if !output.status.success() {
        return Err(format!("{what}: {}", String::from_utf8_lossy(&output.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// The pull requests by their number, from the JSON of `gh pr list`.
fn merged(json: &str) -> Result<BTreeMap<u64, Merged>, String> {
    let list: Vec<Value> = serde_json::from_str(json).map_err(|error| format!("release-notes: the answer of gh: {error}"))?;
    let text = |request: &Value, field: &str| request.get(field).and_then(Value::as_str).unwrap_or_default().to_owned();
    Ok(list
        .iter()
        .filter_map(|request| Some((request.get("number")?.as_u64()?, Merged { title: text(request, "title"), body: text(request, "body") })))
        .collect())
}

/// The list, in the order of the commits: the sentences first, then what someone has still to look at, and last what
/// changes nothing for a user.
fn notes(tag: &str, subjects: &str, merged: &BTreeMap<u64, Merged>) -> String {
    let (mut seen, mut unsaid, mut nothing) = (Vec::new(), Vec::new(), Vec::new());
    for subject in subjects.lines().filter(|subject| !subject.trim().is_empty()) {
        let Some(number) = number_of(subject) else {
            unsaid.push(format!("- {subject} (no pull request)"));
            continue;
        };
        let Some(request) = merged.get(&number) else {
            unsaid.push(format!("- {subject} (not found on GitHub)"));
            continue;
        };
        let line = format!("- {} (#{number})", request.title);
        match pr_body::user_sees(&request.body) {
            Some(text) if pr_body::is_nothing(&text) => nothing.push(line),
            Some(text) => seen.push(format!("- {text} (#{number})")),
            None => unsaid.push(line),
        }
    }
    let mut out = format!("# Since {tag}\n");
    for (title, lines) in [("What a user sees", seen), ("Says nothing of it: look at the change", unsaid), ("Nothing for a user", nothing)] {
        out.push_str(&format!("\n## {title} ({})\n", lines.len()));
        if !lines.is_empty() {
            out.push('\n');
        }
        for line in lines {
            out.push_str(&line);
            out.push('\n');
        }
    }
    out
}

/// The number at the end of the subject of a squash merge, `Title (#12)`.
fn number_of(subject: &str) -> Option<u64> {
    subject.trim_end().strip_suffix(')')?.rsplit_once("(#")?.1.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::{merged, notes, number_of};

    #[test]
    fn the_number_is_the_last_of_the_subject() {
        assert_eq!(number_of("Draw a wire (#12)"), Some(12));
        assert_eq!(number_of("Revert \"Draw a wire (#12)\" (#13)"), Some(13));
        assert_eq!(number_of("Draw a wire"), None);
        assert_eq!(number_of("Draw a wire (#12) again"), None);
    }

    // The list expected is written by hand from the three descriptions, the order that of the commits.
    #[test]
    fn each_pull_request_goes_under_what_it_says() -> Result<(), String> {
        let json = r###"[
            {"number": 14, "title": "Third", "body": "Closes #1\r\n\r\n## What a user sees\r\n\r\nA wire can be\r\nleft open.\r\n\r\n## How it was checked\r\n"},
            {"number": 13, "title": "Second", "body": "## What a user sees\n\nNothing: a test changes.\n"},
            {"number": 12, "title": "First", "body": "Closes #2\n"},
            {"number": 11, "title": "Of another release", "body": "## What a user sees\n\nToo old.\n"}
        ]"###;
        let subjects = "First (#12)\nSecond (#13)\nThird (#14)\nBy hand\nLost (#15)\n";
        let expected = "\
# Since v1

## What a user sees (1)

- A wire can be left open. (#14)

## Says nothing of it: look at the change (3)

- First (#12)
- By hand (no pull request)
- Lost (#15) (not found on GitHub)

## Nothing for a user (1)

- Second (#13)
";
        assert_eq!(notes("v1", subjects, &merged(json)?), expected);
        Ok(())
    }

    #[test]
    fn no_commit_since_the_tag_gives_three_empty_lists() -> Result<(), String> {
        let expected = "# Since v1\n\n## What a user sees (0)\n\n## Says nothing of it: look at the change (0)\n\n## Nothing for a user (0)\n";
        assert_eq!(notes("v1", "", &merged("[]")?), expected);
        Ok(())
    }
}
