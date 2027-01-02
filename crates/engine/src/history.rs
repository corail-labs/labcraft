//! The history of a project (commands.md 9.1, architecture 12.5): one per project, held by its session, in memory. A step
//! has its author, its label, its time and, for each file it touched, the bytes before and after (`None` for a file made
//! or removed), shared from one step to the next. It is not kept on disk: closing the project ends it, and git keeps the
//! rest.

use std::path::{Path, PathBuf};
use std::sync::Arc;

/// At most this many steps *(proposed)*: the oldest go.
pub const MAX_STEPS: usize = 1_000;
/// At most this many bytes of texts *(proposed)*: the oldest steps go.
pub const MAX_BYTES: usize = 64 << 20;
/// External writes less than this apart, in nanoseconds, are one step *(proposed)*.
pub const BURST_NS: i64 = 1_000_000_000;
/// The label of a step of external writes.
pub const EXTERNAL_LABEL: &str = "Written outside LabCraft";

/// Who made a step (commands.md 9.5).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Author {
    /// The window of the IDE, or a caller with no other name.
    User,
    /// An MCP client, by its name: two clients are two authors.
    Agent(String),
    /// A file that changed outside LabCraft.
    External,
}

impl Author {
    pub fn name(&self) -> &str {
        match self {
            Author::User => "user",
            Author::Agent(name) => name,
            Author::External => "external",
        }
    }

    pub fn is_agent(&self) -> bool {
        matches!(self, Author::Agent(_))
    }
}

/// What a step did to one file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub path: PathBuf,
    /// The path as commands show it, from the root.
    pub shown: String,
    pub before: Option<Arc<[u8]>>,
    pub after: Option<Arc<[u8]>>,
}

/// A folder of the project: where it is, and how commands show it, from the root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    pub path: PathBuf,
    pub shown: String,
}

/// What a step did to a folder, before it wrote its files: undo takes it back after them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FolderChange {
    /// Folders made, each after the one that holds it: undo removes those that hold nothing.
    Made(Vec<Folder>),
    /// A folder renamed on the disk with all it holds, read by LabCraft or not. The changes of the step name its files under
    /// the new name.
    Renamed { from: Folder, to: Folder },
}

/// `path` once the folder `from` is `to`: `None` when it is neither that folder nor in it.
pub(crate) fn path_moved(path: &Path, from: &Path, to: &Path) -> Option<PathBuf> {
    let rest = path.strip_prefix(from).ok()?;
    Some(if rest.as_os_str().is_empty() { to.to_path_buf() } else { to.join(rest) })
}

/// [`path_moved`] for paths as commands show them.
pub(crate) fn shown_moved(shown: &str, from: &str, to: &str) -> Option<String> {
    let rest = shown.strip_prefix(from)?;
    (rest.is_empty() || rest.starts_with('/')).then(|| format!("{to}{rest}"))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub number: u64,
    pub author: Author,
    pub label: String,
    /// UTC, in nanoseconds since 1970.
    pub time_ns: i64,
    pub changes: Vec<Change>,
    /// The functions and the types renamed or moved by this step (`function.rename`, `type.rename`, `library.move`): what the
    /// tabs and the windows follow when it is undone or done again.
    pub renamed: Vec<Renamed>,
    /// The elements of panels that the step renamed, in their order.
    pub elements: Vec<ElementRenamed>,
    /// What the step did to a folder (`library.create`, `library.rename`, `library.move` into a library that it makes).
    pub folder: Option<FolderChange>,
}

/// A function or a type renamed or moved: its file and its own name (`settle`) before, and after.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Renamed {
    pub from_file: String,
    pub from_name: String,
    pub to_file: String,
    pub to_name: String,
}

/// An element of the panel of the function of `file` renamed (`panel.rename`, `signature.rename`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ElementRenamed {
    pub file: String,
    pub from: String,
    pub to: String,
}

/// What the history keeps of these changes, in bytes, of its [`MAX_BYTES`].
pub(crate) fn bytes_of(changes: &[Change]) -> usize {
    let held = |bytes: &Option<Arc<[u8]>>| bytes.as_ref().map_or(0, |bytes| bytes.len());
    changes.iter().map(|change| held(&change.before) + held(&change.after)).sum()
}

impl Step {
    fn bytes(&self) -> usize {
        bytes_of(&self.changes)
    }
}

#[derive(Debug, Default)]
pub struct History {
    done: Vec<Step>,
    /// What undo took back, the last undone at the end, each with who undid it: an agent redoes only what it undid (9.5).
    undone: Vec<(Step, Author)>,
    /// The number of the last step made.
    last: u64,
    /// The time of the last burst of external writes, by the times of its files: the next burst merges with it when it is
    /// less than [`BURST_NS`] away.
    burst_ns: Option<i64>,
}

impl History {
    /// The step just recorded renamed or moved functions or types.
    pub fn mark_renamed(&mut self, number: u64, renamed: Vec<Renamed>) {
        if let Some(step) = self.done.last_mut().filter(|step| step.number == number) {
            step.renamed = renamed;
        }
    }

    /// The step just recorded renamed these elements of panels.
    pub fn mark_elements(&mut self, number: u64, elements: Vec<ElementRenamed>) {
        if let Some(step) = self.done.last_mut().filter(|step| step.number == number) {
            step.elements = elements;
        }
    }

    /// The step just recorded made or renamed a folder.
    pub fn mark_folder(&mut self, number: u64, folder: FolderChange) {
        if let Some(step) = self.done.last_mut().filter(|step| step.number == number) {
            step.folder = Some(folder);
        }
    }

    /// A new step. It drops what redo would replay. Its number.
    pub fn record(&mut self, author: Author, label: String, time_ns: i64, changes: Vec<Change>) -> u64 {
        self.undone.clear();
        self.last += 1;
        self.done.push(Step { number: self.last, author, label, time_ns, changes, renamed: Vec::new(), elements: Vec::new(), folder: None });
        self.trim();
        self.last
    }

    /// External writes (architecture 12.5): a step signed `external` at `time_ns`, or, when the last step is external, the
    /// last made, nothing undone since and its burst less than [`BURST_NS`] from `burst_ns`, merged into it. A file back to its bytes before the
    /// step leaves it, and a step left with nothing goes. The number of the step, `None` when nothing is left.
    pub fn record_external(&mut self, time_ns: i64, burst_ns: i64, changes: Vec<Change>) -> Option<u64> {
        let merges = self.undone.is_empty()
            && self.done.last().is_some_and(|last| last.number == self.last && last.author == Author::External)
            && self.burst_ns.is_some_and(|last| burst_ns.abs_diff(last) < BURST_NS.unsigned_abs());
        self.burst_ns = Some(burst_ns);
        let last = match self.done.last_mut() {
            Some(last) if merges => last,
            _ => return (!changes.is_empty()).then(|| self.record(Author::External, EXTERNAL_LABEL.to_owned(), time_ns, changes)),
        };
        for change in changes {
            match last.changes.iter_mut().find(|held| held.path == change.path) {
                Some(held) => held.after = change.after,
                None => last.changes.push(change),
            }
        }
        last.changes.retain(|change| change.before != change.after);
        last.time_ns = time_ns;
        if last.changes.is_empty() {
            // Its number is not given again.
            self.done.pop();
            return None;
        }
        let number = last.number;
        self.trim();
        Some(number)
    }

    fn trim(&mut self) {
        let mut bytes: usize = self.done.iter().map(Step::bytes).sum::<usize>() + self.undone.iter().map(|(step, _)| step.bytes()).sum::<usize>();
        while (self.done.len() + self.undone.len() > MAX_STEPS || bytes > MAX_BYTES) && !self.done.is_empty() {
            let oldest = self.done.remove(0);
            bytes = bytes.saturating_sub(oldest.bytes());
        }
    }

    /// The steps that undo would take back, the next one first.
    pub fn done(&self) -> impl Iterator<Item = &Step> {
        self.done.iter().rev()
    }

    /// The step that undo would take back.
    pub fn to_undo(&self) -> Option<&Step> {
        self.done.last()
    }

    /// The step that redo would replay, and who undid it.
    pub fn to_redo(&self) -> Option<&(Step, Author)> {
        self.undone.last()
    }

    /// Moves the last step to what redo replays.
    pub fn undo(&mut self, by: Author) -> Option<&Step> {
        let step = self.done.pop()?;
        self.undone.push((step, by));
        self.undone.last().map(|(step, _)| step)
    }

    /// Moves the last step undone back.
    pub fn redo(&mut self) -> Option<&Step> {
        let (step, _) = self.undone.pop()?;
        self.done.push(step);
        self.done.last()
    }

    /// The steps newest first, those that redo would replay first of all.
    pub fn steps(&self) -> impl Iterator<Item = &Step> {
        self.undone.iter().map(|(step, _)| step).chain(self.done.iter().rev())
    }

    pub fn len(&self) -> usize {
        self.done.len() + self.undone.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(before: &str, after: &str) -> Vec<Change> {
        vec![Change {
            path: PathBuf::from("f.lcf"),
            shown: "f.lcf".to_owned(),
            before: Some(Arc::from(before.as_bytes())),
            after: Some(Arc::from(after.as_bytes())),
        }]
    }

    #[test]
    fn undo_and_redo_move_steps_and_a_new_step_drops_redo() {
        let mut history = History::default();
        assert_eq!(history.record(Author::User, "a".to_owned(), 0, change("0", "1")), 1);
        assert_eq!(history.record(Author::Agent("claude".to_owned()), "b".to_owned(), 0, change("1", "2")), 2);
        assert_eq!(history.undo(Author::User).map(|step| step.number), Some(2));
        assert_eq!(history.to_redo().map(|(step, by)| (step.number, by.clone())), Some((2, Author::User)));
        assert_eq!(history.steps().map(|step| step.number).collect::<Vec<_>>(), [2, 1]);
        assert_eq!(history.redo().map(|step| step.number), Some(2));
        history.undo(Author::User);
        assert_eq!(history.record(Author::User, "c".to_owned(), 0, change("1", "3")), 3, "numbers are never given twice");
        assert!(history.to_redo().is_none());
        assert_eq!(history.len(), 2);
    }

    #[test]
    fn external_writes_of_a_burst_are_one_step() {
        let mut history = History::default();
        assert_eq!(history.record_external(7, 0, change("0", "1")), Some(1));
        assert_eq!(history.record_external(7, BURST_NS - 1, change("1", "2")), Some(1), "less than 1 s after: the same step");
        let step = history.to_undo().cloned().unwrap();
        assert_eq!(
            (step.author, step.changes[0].before.as_deref(), step.changes[0].after.as_deref()),
            (Author::External, Some(&b"0"[..]), Some(&b"2"[..]))
        );
        // The clock of the burst is that of its last write.
        assert_eq!(history.record_external(7, 2 * BURST_NS - 2, change("2", "3")), Some(1));
        assert_eq!(history.record_external(7, 3 * BURST_NS, change("3", "4")), Some(2), "1 s after the last write: a new step");
        assert_eq!(history.record_external(7, 3 * BURST_NS, change("4", "3")), None, "back to the bytes before: the step goes");
        assert_eq!(history.len(), 1);
        assert_eq!(history.record_external(7, 3 * BURST_NS, change("3", "5")), Some(3), "a number is never given twice");
        history.record(Author::User, "a".to_owned(), 3 * BURST_NS, change("5", "6"));
        assert_eq!(history.record_external(7, 3 * BURST_NS, change("6", "7")), Some(5), "after a step of the user: a step of its own");
        history.undo(Author::User);
        assert_eq!(history.record_external(7, 3 * BURST_NS, change("6", "8")), Some(6), "after an undo: a step of its own, which drops redo");
        assert!(history.to_redo().is_none());
    }

    #[test]
    fn the_oldest_steps_go_past_the_bounds() {
        let mut history = History::default();
        for index in 0..MAX_STEPS + 5 {
            history.record(Author::User, index.to_string(), 0, change("x", "y"));
        }
        assert_eq!(history.len(), MAX_STEPS);
        assert_eq!(history.steps().last().map(|step| step.number), Some(6));
        let big = "x".repeat(MAX_BYTES / 3);
        let mut history = History::default();
        for _ in 0..3 {
            history.record(Author::User, "big".to_owned(), 0, change(&big, &big));
        }
        assert_eq!(history.len(), 1);
    }
}
