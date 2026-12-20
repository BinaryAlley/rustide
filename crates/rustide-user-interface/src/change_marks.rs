//! The change marks extension point: [`ChangeMarkProvider`], [`ChangeMarks`] and the [`LineChange`] ranges that features such as Git give the editor
//! (GITLINK-001, GITLINK-031).

use std::{fmt, ops::Range, path::Path, sync::Arc};

use gpui::{App, Global};
use rustide_text::{ByteOffset, LineComparison, LineIndex, TextSnapshot, TextVersion};

/// The most bytes a text may have for the editor to show its change marks (GITLINK-034).
pub const MAXIMUM_CHANGE_MARK_BYTES: usize = 2 * 1024 * 1024;

/// What happened to a run of lines (EDITOR-133).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChangeMarkKind {
    /// Lines that the other text does not have.
    Added,
    /// Lines that differ from the lines of the other text.
    Changed,
    /// Lines that the other text has and this text does not.
    Deleted,
}

/// One run of lines whose change a provider found, in the text at the version it was computed for (GITLINK-031).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineChange {
    /// What happened to the lines.
    pub kind: ChangeMarkKind,
    /// The bytes the lines cover in the text the reading belongs to: for added and changed lines, from the start of the first line to the start of the line
    /// after the last, or the end of the text; for deleted lines, an empty range at the place where they stood, before the line at that offset.
    pub range: Range<ByteOffset>,
}

/// What a provider of change marks says about one file (GITLINK-031).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChangeMarksReading {
    /// The marks of the file, computed for the text at `version`.
    Marks {
        /// The version of the text that `changes` were worked out for.
        version: TextVersion,
        /// The lines that differ from the committed version, in order and without overlapping.
        changes: Vec<LineChange>,
    },
    /// The file has no committed version, so the editor shows the marks of "File changes" instead (EDITOR-134).
    NoCommittedVersion,
}

/// A source of change marks for open files that compares them with a version kept elsewhere, such as their last commit (GITLINK-001, GITLINK-031).
///
/// This is the change marks extension point on the provider's side. Its contract:
///
/// - A feature registers a provider with [`ChangeMarks::register_provider`] while Rustide runs. The one registered last answers.
/// - While the change-tracking mode is `git`, the editor asks [`ChangeMarkProvider::change_marks`] away from the user interface thread when the text of an open
///   file changes, when the mode changes to `git` and whenever the provider calls [`ChangeMarks::mark_changed`]. The call may read the repository and block,
///   and must compute what it returns for the `snapshot` it is given without keeping it.
/// - The provider calls [`ChangeMarks::mark_changed`] when what it compares files with changes, such as after a branch switch, so that every editor drops its
///   old marks and asks again.
/// - Without a provider, every file gets the marks of "File changes" (EDITOR-134).
pub trait ChangeMarkProvider: fmt::Debug + Send + Sync {
    /// Returns the marks of the file at `path`, whose text is `snapshot`, compared with its committed version, or says that it has none.
    ///
    /// This runs away from the user interface thread (AGENTS.md rule 24), so it may block on reading the repository. It must return marks for
    /// `snapshot.version()`, never for another version.
    fn change_marks(&self, path: &Path, snapshot: &TextSnapshot) -> ChangeMarksReading;
}

/// The registered change mark provider, and how often it or what it compares files with has changed (GITLINK-002).
#[derive(Debug, Default)]
pub struct ChangeMarks {
    /// What answers for open files, or `None` when no feature registered one.
    provider: Option<Arc<dyn ChangeMarkProvider>>,
    /// How often the provider or the version it compares files with has changed.
    change_count: u64,
}

impl Global for ChangeMarks {}

impl ChangeMarks {
    /// Registers `provider`, which answers for open files from now on in place of the one before, and tells every editor to ask again.
    pub fn register_provider(app: &mut App, provider: Arc<dyn ChangeMarkProvider>) {
        let marks = app.default_global::<Self>();
        marks.provider = Some(provider);
        marks.change_count = marks.change_count.saturating_add(1);
    }

    /// Returns the registered provider, or `None` when there is none.
    pub fn provider(app: &App) -> Option<Arc<dyn ChangeMarkProvider>> {
        app.try_global::<Self>()?.provider.clone()
    }

    /// Tells every editor that what the provider compares files with has changed, such as after a branch switch: it drops its marks and asks again.
    pub fn mark_changed(app: &mut App) {
        let marks = app.default_global::<Self>();
        marks.change_count = marks.change_count.saturating_add(1);
    }

    /// Returns how often the provider or what it compares files with has changed.
    pub fn change_count(app: &App) -> u64 {
        app.try_global::<Self>().map_or(0, |marks| marks.change_count)
    }
}

/// Returns the runs of lines in `right` that differ from `left`, in order (GITLINK-031, EDITOR-133).
///
/// Upper and lower case and spaces count, line breaks do not. Lines of `left` that `right` does not have at the same place make a [`ChangeMarkKind::Deleted`]
/// range at the place in `right` where they stood. Where deleted lines meet changed ones, the changed lines stand for both and count as changed.
pub fn line_changes(left: &TextSnapshot, right: &TextSnapshot) -> Vec<LineChange> {
    let comparison = LineComparison::new(left, right);
    let rows = comparison.rows();
    let mut result = Vec::new();
    for run in comparison.differences() {
        let rows_in_run = rows.get(run.clone()).unwrap_or_default();
        let mut changed_lines: Option<Range<usize>> = None;
        let mut added_lines: Option<Range<usize>> = None;
        let mut has_deleted = false;
        for row in rows_in_run {
            match (row.left, row.right) {
                (Some(_), Some(line)) => changed_lines = Some(extend_lines(changed_lines, line)),
                (None, Some(line)) => added_lines = Some(extend_lines(added_lines, line)),
                (Some(_), None) => has_deleted = true,
                (None, None) => {}
            }
        }
        if let Some(lines) = changed_lines {
            result.push(LineChange { kind: ChangeMarkKind::Changed, range: byte_range_of(right, lines) });
            if let Some(added) = added_lines {
                result.push(LineChange { kind: ChangeMarkKind::Added, range: byte_range_of(right, added) });
            }
        } else if let Some(lines) = added_lines {
            result.push(LineChange { kind: ChangeMarkKind::Added, range: byte_range_of(right, lines) });
        } else if has_deleted {
            let boundary = rows.get(run.end).and_then(|row| row.right).map_or_else(|| right.length(), |line| line_offset(right, line));
            result.push(LineChange { kind: ChangeMarkKind::Deleted, range: boundary..boundary });
        }
    }
    result
}

/// Returns `range` with `line` included as the last line, or the range of `line` alone when there is none yet.
fn extend_lines(range: Option<Range<usize>>, line: LineIndex) -> Range<usize> {
    let one = line.get()..line.get().saturating_add(1);
    match range {
        None => one,
        Some(current) => current.start.min(one.start)..current.end.max(one.end),
    }
}

/// Returns the bytes that `lines` cover in `snapshot`: from the start of its first line to the start of the line after its last, or the end of the text.
fn byte_range_of(snapshot: &TextSnapshot, lines: Range<usize>) -> Range<ByteOffset> {
    let start = line_offset(snapshot, LineIndex::new(lines.start));
    let end = line_offset(snapshot, LineIndex::new(lines.end)).max(start);
    start..end
}

/// Returns where `line` starts in `snapshot`, or the end of the text for a line past the last.
fn line_offset(snapshot: &TextSnapshot, line: LineIndex) -> ByteOffset {
    if line.get() >= snapshot.line_count() { snapshot.length() } else { snapshot.line_start(line).unwrap_or_else(|| snapshot.length()) }
}

#[cfg(test)]
#[path = "../tests/unit/change_marks.rs"]
mod tests;
