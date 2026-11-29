//! The tab `Console` of the panel `Run` (`docs/ide.md`, section 4; `docs/io.md`, section 5): the lines that the run of the function
//! shown writes with `console.write_line`, each with its time on the clock of the run. The window reads them in the field
//! `console` of the report that `run.status` gives while the run goes, then in the last one (`docs/commands.md`, section 7), so
//! it needs no sink of its own. A run starts the tab again: the lines are those of the run last started.

use serde_json::Value;

/// A line the run wrote, as the report keeps it: its time in milliseconds on the clock of the run, and its text as given.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub t_ms: f64,
    pub text: String,
}

/// What the tab shows of one run.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Console {
    pub lines: Vec<Line>,
    /// Lines the report counted and did not keep (commands.md 7: past 10,000, or past what the report holds).
    pub more: u64,
    /// Each row the tab lists: its line, and where its text lies in the text of that line. Found once, not at each frame.
    rows: Vec<(usize, std::ops::Range<usize>)>,
}

impl Console {
    /// One row for each line where it is shown, a `\n` in a text starting another row (io.md 5).
    pub fn of(lines: Vec<Line>, more: u64) -> Console {
        let mut rows = Vec::new();
        for (index, line) in lines.iter().enumerate() {
            let mut start = 0;
            for part in line.text.split('\n') {
                rows.push((index, start..start + part.len()));
                start += part.len() + 1;
            }
        }
        Console { lines, more, rows }
    }

    /// The lines of a report, going or ended: none when its field `console` is absent (the run wrote none).
    pub fn of_report(report: &Value) -> Console {
        let Some(console) = report.get("console") else { return Console::default() };
        let lines = console
            .get("lines")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|line| Line { t_ms: line.get("t_ms").and_then(Value::as_f64).unwrap_or_default(), text: text_of(line.get("text")) })
            .collect();
        Console::of(lines, console.get("more").and_then(Value::as_u64).unwrap_or_default())
    }

    /// How many rows the tab lists.
    pub fn row_count(&self) -> usize {
        self.rows.len()
    }

    /// A row the tab lists: the time on the first row of a line alone, and its text.
    pub fn row(&self, index: usize) -> Option<(Option<f64>, &str)> {
        let (line, range) = self.rows.get(index)?;
        let first = range.start == 0;
        let line = self.lines.get(*line)?;
        Some((first.then_some(line.t_ms), line.text.get(range.clone())?))
    }

    /// Every row, in order.
    #[cfg(test)]
    pub fn rows(&self) -> Vec<(Option<f64>, &str)> {
        (0..self.row_count()).filter_map(|index| self.row(index)).collect()
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty() && self.more == 0
    }
}

/// The text of a line: a string, or, when the report cut it as a string is (commands.md 5), its head.
fn text_of(text: Option<&Value>) -> String {
    match text {
        Some(Value::String(text)) => text.clone(),
        Some(cut) => cut.get("$head").and_then(Value::as_str).unwrap_or_default().to_owned(),
        None => String::new(),
    }
}

/// A time as the tab writes it, in milliseconds, the digits that matter: `12.5 ms`, `0 ms`, `5 ms`.
pub fn time_text(t_ms: f64) -> String {
    let text = format!("{t_ms:.3}");
    let trimmed = text.trim_end_matches('0').trim_end_matches('.');
    format!("{} ms", if trimmed.is_empty() { "0" } else { trimmed })
}

/// The tabs of the panel `Run`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RunTab {
    /// The status, the trace and the choice of the simulation file.
    #[default]
    Run,
    /// The lines of the run.
    Console,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// commands.md 7: `{ "lines": [{ "t_ms": 12.5, "text": "T = 23.5" }], "truncated": false }`, absent when the run wrote none.
    #[test]
    fn the_lines_are_those_of_the_field_console_of_the_report() {
        assert_eq!(Console::of_report(&json!({ "status": "ok" })), Console::default());
        let report =
            json!({ "console": { "lines": [{ "t_ms": 0.0, "text": "a" }, { "t_ms": 12.5, "text": "T = 23.5" }], "truncated": true, "more": 4 } });
        let console = Console::of_report(&report);
        assert_eq!(console.lines, [Line { t_ms: 0.0, text: "a".to_owned() }, Line { t_ms: 12.5, text: "T = 23.5".to_owned() }]);
        assert_eq!(console.more, 4);
        // A text the report cut gives its head.
        let cut = json!({ "console": { "lines": [{ "t_ms": 1.0, "text": { "$len": 1500, "$head": "abc" } }], "truncated": false } });
        assert_eq!(Console::of_report(&cut).lines[0].text, "abc");
    }

    /// io.md 5: a `\n` starts another line where it is shown, and the report keeps one entry: two rows, the time on the first.
    #[test]
    fn a_line_feed_starts_another_row() {
        let console = Console::of(vec![Line { t_ms: 2.0, text: "x\ny".to_owned() }, Line { t_ms: 3.0, text: "z".to_owned() }], 0);
        assert_eq!(console.rows(), [(Some(2.0), "x"), (None, "y"), (Some(3.0), "z")]);
    }

    #[test]
    fn a_time_shows_the_digits_that_matter() {
        assert_eq!(time_text(0.0), "0 ms");
        assert_eq!(time_text(12.5), "12.5 ms");
        assert_eq!(time_text(5.0), "5 ms");
        assert_eq!(time_text(100.0), "100 ms");
        assert_eq!(time_text(0.000_001), "0 ms");
        assert_eq!(time_text(1234.5678), "1234.568 ms");
    }
}
