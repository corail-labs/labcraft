//! A report as text (`docs/cli.md`, section 4.1), the same for every app that prints or shows its diagnostics: the
//! command line, the desktop viewer and the web viewer.

use std::borrow::Cow;

use crate::{Diagnostic, Report};

/// What a path or a text from a file could hide or forge on a terminal: a line feed in a file name would make a
/// second diagnostic, an escape sequence would move the cursor. JSON has its own escapes.
fn printable(text: &str) -> Cow<'_, str> {
    let hidden = |c: char| c.is_control() || matches!(c, '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2066}'..='\u{2069}');
    if !text.contains(hidden) {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if hidden(c) {
            out.extend(c.escape_unicode());
        } else {
            out.push(c);
        }
    }
    Cow::Owned(out)
}

/// A text for one line of a terminal, what it could hide escaped.
pub fn printable_line(text: &str) -> String {
    printable(text).into_owned()
}

pub fn line(out: &mut String, text: &str) {
    push_line(out, text);
}

/// A line of the report, what a file could hide in it escaped.
pub fn push_line(out: &mut String, text: &str) {
    out.push_str(&printable(text));
    out.push('\n');
}

/// `file:line:column: severity[code]: message`, on one line, what a file could hide in it escaped (`docs/cli.md`, section 4.1).
pub fn diagnostic_line(diagnostic: &Diagnostic) -> String {
    let place = match diagnostic.span {
        Some(span) => format!("{}:{}:{}", diagnostic.file, span.start.line, span.start.column),
        None => diagnostic.file.clone(),
    };
    let code = diagnostic.code();
    printable_line(&format!("{place}: {}[{}]: {}", diagnostic.severity().as_str(), code.as_str(), diagnostic.message))
}

/// [`diagnostic_line`], then the details, indented.
pub fn diagnostic_text(out: &mut String, diagnostic: &Diagnostic) {
    out.push_str(&diagnostic_line(diagnostic));
    out.push('\n');
    if let Some(text) = where_it_is(diagnostic) {
        line(out, &format!("  {text}"));
    }
    for wire in &diagnostic.wires {
        let name = wire.value.as_ref().map_or_else(|| "terminal".to_owned(), |value| format!("wire `{value}`"));
        let route = match (&wire.from, &wire.to) {
            (Some(from), Some(to)) => format!("{from} -> {to}"),
            (Some(terminal), None) | (None, Some(terminal)) => terminal.clone(),
            (None, None) => String::new(),
        };
        line(out, &format!("  {name}: {route}"));
    }
    match (&diagnostic.expected, &diagnostic.found) {
        (Some(expected), Some(found)) => line(out, &format!("  expected `{expected}`, found `{found}`")),
        (Some(expected), None) => line(out, &format!("  expected `{expected}`")),
        (None, Some(found)) => line(out, &format!("  found `{found}`")),
        (None, None) => {}
    }
    for fix in &diagnostic.fixes {
        line(out, &format!("  fix: {}", fix.title));
    }
    for related in &diagnostic.related {
        let place = match related.span {
            Some(span) => format!("{}:{}:{}", related.file, span.start.line, span.start.column),
            None => related.file.clone(),
        };
        line(out, &format!("  {place}: {}", related.message));
    }
}

fn where_it_is(diagnostic: &Diagnostic) -> Option<String> {
    let node = diagnostic.node.as_ref().map(|node| match &node.name {
        Some(name) => format!("node `{name}`: {}", node.text),
        None => format!("node: {}", node.text),
    });
    match (&diagnostic.function, node) {
        (Some(function), Some(node)) => Some(format!("in function `{function}`, {node}")),
        (Some(function), None) => Some(format!("in function `{function}`")),
        (None, Some(node)) => Some(format!("in {node}")),
        (None, None) => None,
    }
}

/// One `error` as `string.format` writes it (`docs/language-spec-v0.md`, section 5.4): its category, its code in
/// parentheses when it is neither empty nor `"0"`, and its message after `": "` when it is not empty
/// (`io.timeout (-1073807339): no answer`).
///
/// The code is taken as text because a code beyond ±(2^53−1) arrives as a string in JSON (`docs/commands.md`,
/// section 5).
pub fn error_text(category: &str, code: &str, message: &str) -> String {
    let mut out = category.to_owned();
    if !code.is_empty() && code != "0" {
        out.push_str(" (");
        out.push_str(code);
        out.push(')');
    }
    if !message.is_empty() {
        out.push_str(": ");
        out.push_str(message);
    }
    out
}

/// The diagnostics, each as section 4.1 writes it.
pub fn diagnostics_text(report: &Report) -> String {
    let mut out = String::new();
    for diagnostic in report.diagnostics() {
        diagnostic_text(&mut out, diagnostic);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Code, Fix, Node, Position, Related, Span, Wire};

    fn at(line: u32, column: u32) -> Span {
        Span { start: Position { line, column }, end: Position { line, column: column + 1 } }
    }

    fn text_of(diagnostic: &Diagnostic) -> String {
        let mut out = String::new();
        diagnostic_text(&mut out, diagnostic);
        out
    }

    /// The example of `docs/cli.md`, section 4.1.
    #[test]
    fn a_diagnostic_reads_as_the_documentation_shows() {
        let mut diagnostic =
            Diagnostic::new(Code::Lc3002, "cannot add `f64[V]` and `f64[A]`: different dimensions", "bench/power.lcf").with_span(at(9, 27));
        diagnostic.function = Some("power".to_owned());
        diagnostic.node = Some(Node { name: Some("p".to_owned()), text: "p = core.add(voltage, current)".to_owned() });
        diagnostic.wires = vec![
            Wire { value: Some("voltage".to_owned()), from: Some("fn.voltage".to_owned()), to: Some("p.a".to_owned()) },
            Wire { value: Some("current".to_owned()), from: Some("current.result".to_owned()), to: Some("p.b".to_owned()) },
        ];
        diagnostic.expected = Some("f64[V]".to_owned());
        diagnostic.found = Some("f64[A]".to_owned());
        assert_eq!(
            text_of(&diagnostic),
            "bench/power.lcf:9:27: error[LC3002]: cannot add `f64[V]` and `f64[A]`: different dimensions\n\
             \x20 in function `power`, node `p`: p = core.add(voltage, current)\n\
             \x20 wire `voltage`: fn.voltage -> p.a\n\
             \x20 wire `current`: current.result -> p.b\n\
             \x20 expected `f64[V]`, found `f64[A]`\n"
        );
    }

    #[test]
    fn a_problem_with_no_position_has_the_file_alone() {
        assert_eq!(text_of(&Diagnostic::new(Code::Lc0003, "not valid UTF-8", "a.lcf")), "a.lcf: error[LC0003]: not valid UTF-8\n");
    }

    #[test]
    fn the_rarer_details_have_a_line_each() {
        let mut diagnostic = Diagnostic::new(Code::Lc3005, "m", "a.lcf");
        diagnostic.wires = vec![Wire { to: Some("n.unit".to_owned()), ..Wire::default() }];
        diagnostic.fixes = vec![Fix { title: "Convert".to_owned(), edits: vec![] }];
        diagnostic.related = vec![Related { message: "first here".to_owned(), file: "b.lcf".to_owned(), span: Some(at(5, 5)) }];
        assert_eq!(text_of(&diagnostic), "a.lcf: error[LC3005]: m\n  terminal: n.unit\n  fix: Convert\n  b.lcf:5:5: first here\n");
    }

    #[test]
    fn a_file_name_cannot_forge_a_line_or_drive_a_terminal() {
        let diagnostic = Diagnostic::new(Code::Lc0003, "m", "a\nb.lcf:1:1: error[LC0001]: \u{1B}[2J\u{202E}.lcf");
        let text = text_of(&diagnostic);
        assert_eq!(text.lines().count(), 1);
        assert!(!text.contains('\u{1B}') && !text.contains('\u{202E}'), "{text}");
        assert!(text.contains("\\u{a}") && text.contains("\\u{1b}") && text.contains("\\u{202e}"), "{text}");
    }

    #[test]
    fn line_separators_and_direction_marks_are_escaped_and_other_text_is_not() {
        for hidden in ['\u{0085}', '\u{061C}', '\u{200E}', '\u{200F}', '\u{2028}', '\u{2029}', '\u{202A}', '\u{2066}', '\u{2069}'] {
            assert!(!printable(&format!("a{hidden}b")).contains(hidden), "U+{:04X}", u32::from(hidden));
        }
        for shown in ["\u{00E9}", "\u{03BC}", "\u{2027}", "\u{202F}", "\u{2065}", "\u{206A}"] {
            assert_eq!(printable(shown), shown);
        }
    }

    /// Spec 5.4 (`io.timeout (-1073807339): no answer; dmm.overload`), worked out by hand from the spec.
    #[test]
    fn one_error_writes_category_nonzero_code_and_nonempty_message() {
        assert_eq!(error_text("io.timeout", "-1073807339", "no answer"), "io.timeout (-1073807339): no answer");
        assert_eq!(error_text("dmm.overload", "0", ""), "dmm.overload");
        assert_eq!(error_text("io.timeout", "0", "no answer"), "io.timeout: no answer");
        assert_eq!(error_text("io.timeout", "", "no answer"), "io.timeout: no answer");
        assert_eq!(error_text("io.timeout", "-1073807339", ""), "io.timeout (-1073807339)");
        assert_eq!(error_text("io.error", "9007199254740993", "large"), "io.error (9007199254740993): large");
    }
}
