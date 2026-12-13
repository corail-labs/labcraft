//! A run that replays the settings of an earlier one (`docs/cli.md`, 6.4, `--replay`; `docs/commands.md`, 9.10, `replay`
//! of `run.start`): the trace is read, judged whole (`LC8114`), and each `set` of the top-level call that came from
//! outside becomes a setting at its time.

use labcraft_trace::{HeaderProblem, ReadLimits, Reader, Trace};
use serde_json::Value as Json;

use super::prepare::{Outside, Supplied, diagnostic};
use crate::error::CommandError;
use crate::paths::{self, Wanted};
use crate::session::Session;

/// The code of a trace that cannot be replayed (cli.md 6.6).
const CODE: &str = "LC8114";

/// The trace given to replay, as the command line or `run.start` names it.
pub(crate) enum Given<'a> {
    /// `replay` of `run.start`: a file of the project.
    Project(&'a str),
    /// `--replay TRACE`: a file named from the current folder, anywhere (cli.md 6).
    Outside(&'a Outside),
}

/// A trace read, as the diagnostics show it.
pub(crate) struct Replay {
    shown: String,
    trace: Trace,
}

impl Replay {
    /// The trace, as the diagnostics name it.
    pub(crate) fn shown(&self) -> &str {
        &self.shown
    }
}

/// Reads the trace: a path that breaks the rules of paths is a command error; a file that does not read, a diagnostic
/// (`LC0001`) at the trace, as for `--sim`.
pub(crate) fn read(session: &Session, given: &Given<'_>, function: &str) -> Result<Result<Replay, Json>, CommandError> {
    let (path, shown) = match given {
        Given::Project(given) => {
            let (path, shown, _) = paths::in_project(&*session.ws, &session.root, given, "replay", Wanted::Trace)?;
            (path, shown)
        }
        Given::Outside(outside) => (outside.path.clone(), outside.shown.clone()),
    };
    // A run started from a folder above names the function from there; its file, named as the function is, tells it.
    let expected = labcraft_trace::Expected {
        function: function.to_owned(),
        source: format!("{}.lcf", function.replace('.', "/")),
        sets: true,
        ..labcraft_trace::Expected::default()
    };
    Ok(match crate::drawings::feed_trace(&*session.ws, &path, Reader::new(expected, ReadLimits::default())) {
        Ok(trace) => Ok(Replay { shown, trace }),
        Err(why) => Err(diagnostic("LC0001", &format!("cannot read the trace `{shown}`: {why}"), &shown, None, None)),
    })
}

/// The settings of the trace, in its order, or why it cannot be replayed (`LC8114`): it does not read as a trace, it is
/// of another function, it is cut (an event `truncated`, a line that does not read or passes a bound, no `end`, a value
/// cut), or a file changed, compared by their contents (decision of the owner, 2026-12-09). `files` are those the run
/// reaches, with their SHA-256, as the first line of its trace gives them. The values of the settings together are bounded
/// by `max_bytes` (`--max-file-size`), as the text of a file is: they are held in memory before the run starts.
pub(crate) fn judge(
    replay: &Replay,
    function: &str,
    files: &[(String, String)],
    max_nesting: u32,
    max_bytes: u64,
) -> Result<Vec<(String, Supplied, i64)>, Json> {
    let refuse = |why: String| Err(diagnostic(CODE, &format!("this trace cannot be replayed: {why}"), &replay.shown, None, None));
    let trace = &replay.trace;
    let header = match &trace.header {
        Ok(header) => header,
        Err(HeaderProblem::Cut(_)) => return refuse("its first line is cut".to_owned()),
        Err(_) => return refuse(format!("it does not read as `{}`", labcraft_trace::SCHEMA)),
    };
    if trace.other_function {
        return refuse(format!("it is the trace of `{}`, not of `{function}`", header.function));
    }
    if let Some(stop) = trace.stop {
        return refuse(format!("it is cut: its line {} does not read, or passes a bound of reading", stop.line));
    }
    if trace.truncated || header.truncated {
        return refuse("it is cut: the run shortened it (`truncated`)".to_owned());
    }
    if trace.end.is_none() {
        return refuse("it is cut: it has no `end`, so the run did not finish writing it".to_owned());
    }
    if let Some(file) = labcraft_trace::changed_by_content(header, files) {
        return refuse(format!("`{file}` has changed since its run, or only one of the two runs reads it"));
    }
    let bytes = trace.settings().fold(0_u64, |sum, set| sum.saturating_add(u64::try_from(set.value.len()).unwrap_or(u64::MAX)));
    if bytes > max_bytes {
        return refuse(format!("the values it sets hold {bytes} bytes, more than `--max-file-size` ({max_bytes} bytes)"));
    }
    let mut settings = Vec::new();
    for set in trace.settings() {
        let at = || format!("the value set to `{}` at {} ms", set.element, labcraft_trace::number::millis_text(set.t_ns));
        if set.cut {
            return refuse(format!("it is cut: {} is not whole", at()));
        }
        let Ok(parsed) = super::json_text::parse(set.value, max_nesting) else {
            return refuse(format!("{} does not read as a value", at()));
        };
        settings.push((set.element.to_owned(), Supplied::Json(parsed.value), i64::try_from(set.t_ns).unwrap_or(i64::MAX)));
    }
    Ok(settings)
}
