//! The project as a command would leave it, checked before anything is written and compared with what it is: the commands that move, link
//! and copy libraries ask `check` what their change does, and write none of its rules again.

use std::collections::HashMap;

use labcraft_types::{Code, Diagnostic, Report};

use super::{check_root_after, check_root_over};
use crate::error::CommandError;
use crate::folders::FoldersChecked;
use crate::history::Change;
use crate::session::Session;

/// The most diagnostics compared, before and after *(proposed)*.
pub(super) const MAX_COMPARED: usize = 1_000_000;

pub(super) struct Compared {
    pub after: FoldersChecked,
    /// The check of the root as it is, when the one that the session keeps is cut: reports that are cut do not hold the same part of what
    /// they say.
    whole: Option<FoldersChecked>,
}

/// How many diagnostics of each code each file has.
fn counted(report: &Report) -> HashMap<(&str, Code), usize> {
    let mut counts = HashMap::new();
    for diagnostic in report.diagnostics() {
        *counts.entry((diagnostic.file.as_str(), diagnostic.code())).or_default() += 1;
    }
    counts
}

impl Compared {
    /// The check of the root as it would be with these changes. That of the root as it is was just made.
    pub(super) fn of(session: &Session, changes: &[Change]) -> Result<Compared, CommandError> {
        let ws = &*session.ws;
        let after = check_root_after(session, ws, changes, &session.config.limits);
        if !kept(session)?.truncated() && !after.report.truncated() {
            return Ok(Compared { after, whole: None });
        }
        let mut limits = session.config.limits.clone();
        limits.max_report = MAX_COMPARED;
        Ok(Compared { after: check_root_after(session, ws, changes, &limits), whole: Some(check_root_over(session, ws, &limits)) })
    }

    /// What the project would say that it does not say now, each file of it under the name that `before` gives it there.
    pub(super) fn new_ones(&self, session: &Session, before: impl Fn(&str) -> Option<String>) -> Result<Vec<&Diagnostic>, CommandError> {
        let held = counted(match &self.whole {
            Some(whole) => &whole.report,
            None => kept(session)?,
        });
        let now = counted(&self.after.report);
        let is_new = |diagnostic: &&Diagnostic| {
            let (file, code) = (diagnostic.file.as_str(), diagnostic.code());
            let held = held.get(&(before(file).as_deref().unwrap_or(file), code)).copied().unwrap_or_default();
            now.get(&(file, code)).copied().unwrap_or_default() > held
        };
        Ok(self.after.report.diagnostics().iter().filter(is_new).collect())
    }
}

/// The report of the root that the session keeps.
fn kept(session: &Session) -> Result<&Report, CommandError> {
    let kept = session.kept_root().ok_or_else(|| CommandError::internal("the check of the root is not kept"))?;
    Ok(&kept.checked.report)
}
