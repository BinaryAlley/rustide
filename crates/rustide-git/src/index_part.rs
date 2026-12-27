//! The [`IndexPart`] type: lines of a comparison that go into Git's index or out of it (COMPARE-080 to COMPARE-086).

use std::{borrow::Cow, ops::Range, sync::atomic::AtomicBool};

use rustide_text::{
    ComparedSide, EncodingDetection, LineIndex, TextComparison, TextDifference, TextSnapshot, WhiteSpaceAtEnds, apply_edits, edit_with_lines_of,
};

use crate::RepositoryPath;

/// Lines that a comparison showed and that are put in the place of others in the staged version of a file: lines of the file when they are staged, and lines of
/// the last commit when they are unstaged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexPart {
    /// The file.
    pub path: RepositoryPath,
    /// What the file is called in the last commit, which differs when it was renamed since.
    pub committed_path: RepositoryPath,
    /// The text that the lines are put into, as the comparison showed it: that of the last commit or the staged one.
    pub seen: TextSnapshot,
    /// The text that the lines are from, as the comparison showed it.
    pub source: TextSnapshot,
    /// The lines of `seen` that go. When there are none, both ends are the line before which the others come.
    pub replaced: Range<LineIndex>,
    /// The lines of `source` that come.
    pub taken: Range<LineIndex>,
    /// The lines of `source` that the whole difference has. Those beside the taken ones can have been staged before.
    pub around: Range<LineIndex>,
    /// How the encoding of the file is found.
    pub detection: EncodingDetection,
}

/// Why lines cannot be put into the staged version as it is now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PartProblem {
    /// The lines there are others than the comparison showed.
    Changed,
    /// The lines are there already.
    Done,
}

impl IndexPart {
    /// Creates the part of the file `path` that puts `part` of the difference number `index` of `comparison` from the text on the other side into the one on
    /// `into`. In the last commit the file is called `committed_path`. Returns `None` when there is no such difference.
    pub(crate) fn new(
        (path, committed_path): (RepositoryPath, RepositoryPath),
        comparison: &TextComparison,
        (index, part): (usize, &TextDifference),
        into: ComparedSide,
        detection: EncodingDetection,
    ) -> Option<Self> {
        let whole = comparison.difference(index)?;
        let (replaced, taken, around) = match into {
            ComparedSide::Left => (part.left_lines.clone(), part.right_lines.clone(), whole.right_lines),
            ComparedSide::Right => (part.right_lines.clone(), part.left_lines.clone(), whole.left_lines),
        };
        let (seen, source) = (comparison.text(into).clone(), comparison.text(into.other()).clone());
        Some(Self { path, committed_path, seen, source, replaced, taken, around, detection })
    }

    /// Returns `now`, the staged text as it is, with the lines in their place. Other lines of the same comparison can have been staged since, and lines can
    /// have changed elsewhere.
    ///
    /// # Errors
    ///
    /// Returns why the lines have no place there.
    pub(crate) fn text_with_lines(&self, now: &TextSnapshot) -> Result<String, PartProblem> {
        let lines = self.place_in(now)?;
        let edit = edit_with_lines_of(now, lines, &self.source, self.taken.clone());
        apply_edits(&now.to_text(), &[edit]).map_err(|_| PartProblem::Changed)
    }

    /// Returns the lines of `now` that give way to the taken ones.
    fn place_in(&self, now: &TextSnapshot) -> Result<Range<LineIndex>, PartProblem> {
        let comparison = TextComparison::try_new(&self.seen, now, WhiteSpaceAtEnds::Counted, &AtomicBool::new(false)).ok_or(PartProblem::Changed)?;
        let (start, end) = (self.replaced.start, self.replaced.end);
        let is_touched = |lines: &Range<LineIndex>| {
            if start == end { lines.start <= start && start <= lines.end } else { lines.start < end && start < lines.end }
        };
        let changes = (0..comparison.difference_count()).filter_map(|index| comparison.difference(index));
        let near: Vec<TextDifference> = changes.take_while(|change| change.left_lines.start <= end).collect();
        let touching: Vec<&TextDifference> = near.iter().filter(|change| is_touched(&change.left_lines)).collect();
        if touching.is_empty() {
            let above = near.iter().rfind(|change| change.left_lines.end <= start);
            let (seen_end, now_end) = above.map_or_default(|change| (change.left_lines.end.get(), change.right_lines.end.get()));
            let first = start.get().saturating_sub(seen_end).saturating_add(now_end);
            return Ok(LineIndex::new(first)..LineIndex::new(first.saturating_add(end.get().saturating_sub(start.get()))));
        }
        if let ([change], true) = (touching.as_slice(), start == end)
            && let Some(line) = self.place_among(&lines_of(now, &change.right_lines), change.right_lines.start)
        {
            return Ok(line..line);
        }
        Err(if self.is_done(&touching, now) { PartProblem::Done } else { PartProblem::Changed })
    }

    /// Returns the line at which the taken lines come among `there`, the lines from `first` on that are where they go: below those that the source has above
    /// them and above those that it has below them. Returns `None` when others are there.
    fn place_among(&self, there: &[Cow<'_, str>], first: LineIndex) -> Option<LineIndex> {
        let above = lines_of(&self.source, &(self.around.start..self.taken.start));
        let below = lines_of(&self.source, &(self.taken.end..self.around.end));
        let fits = |count: &usize| there.split_at_checked(*count).is_some_and(|(before, after)| is_part_of(before, &above) && is_part_of(after, &below));
        (0..=there.len()).rev().find(fits).map(|count| LineIndex::new(first.get().saturating_add(count)))
    }

    /// Returns whether `changes`, those that the staged text `now` has at the lines, are what the part would do.
    fn is_done(&self, changes: &[&TextDifference], now: &TextSnapshot) -> bool {
        let around = lines_of(&self.source, &self.around);
        if self.taken.is_empty() {
            let is_gone = |line: usize| changes.iter().any(|change| change.left_lines.contains(&LineIndex::new(line)));
            return (self.replaced.start.get()..self.replaced.end.get()).all(is_gone)
                && changes.iter().all(|change| is_part_of(&lines_of(now, &change.right_lines), &around));
        }
        let taken = lines_of(&self.source, &self.taken);
        changes.iter().any(|change| lines_of(now, &change.right_lines).windows(taken.len()).any(|lines| lines == taken))
    }
}

/// Returns the lines `lines` of `text` without their line breaks.
fn lines_of<'text>(text: &'text TextSnapshot, lines: &Range<LineIndex>) -> Vec<Cow<'text, str>> {
    (lines.start.get()..lines.end.get()).map_while(|line| text.line_text(LineIndex::new(line))).collect()
}

/// Returns whether `lines` are all in `all`, in the same order, with or without others between them.
fn is_part_of(lines: &[Cow<'_, str>], all: &[Cow<'_, str>]) -> bool {
    let mut rest = all.iter();
    lines.iter().all(|line| rest.any(|known| known == line))
}

/// Returns whether both texts have the same lines, whatever line breaks stand between them.
pub(crate) fn has_same_lines(one: &TextSnapshot, other: &TextSnapshot) -> bool {
    let count = one.line_count();
    count == other.line_count() && (0..count).map(LineIndex::new).all(|line| one.line_text(line) == other.line_text(line))
}

#[cfg(test)]
#[path = "../tests/unit/index_part.rs"]
mod tests;
