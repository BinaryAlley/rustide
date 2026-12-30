//! The [`IndexPart`] type: lines of a comparison that go into Git's index or out of it (COMPARE-080 to COMPARE-086).

use std::{borrow::Cow, iter, ops::Range, sync::atomic::AtomicBool};

use rustide_text::{
    ComparedSide, EncodingDetection, LineIndex, TextComparison, TextDifference, TextSnapshot, WhiteSpaceAtEnds, apply_edits, edit_with_lines_of,
};

use crate::{RepositoryPath, staged_rows::places_of, taken_parts::MovedLines};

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
    /// What white space at the ends of lines meant in the comparison. With another meaning the same line can be shown at another place.
    pub white_space: WhiteSpaceAtEnds,
    /// How the encoding of the file is found.
    pub detection: EncodingDetection,
    /// Lines of other differences of the same texts that are put in place together with these, all of them or none (GITLINK-046).
    pub further: Vec<PartLines>,
}

/// Lines of one difference that go into the place of others, as [`IndexPart`] has them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartLines {
    /// The lines that go, or an empty range before the line where the others come.
    pub replaced: Range<LineIndex>,
    /// The lines that come.
    pub taken: Range<LineIndex>,
    /// The lines of the text they are from that the whole difference has.
    pub around: Range<LineIndex>,
}

/// Why lines cannot be put into the staged version as it is now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PartProblem {
    /// The lines there are others than the comparison showed.
    Changed,
    /// The lines are there already.
    Done,
    /// Equal lines are there, and between which of them the lines belong cannot be told.
    Uncertain,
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
        let white_space = comparison.white_space();
        Some(Self { path, committed_path, seen, source, replaced, taken, around, white_space, detection, further: Vec::new() })
    }

    /// Returns the part with the lines of all `parts`, which are of the same comparison, or `None` when there are none.
    pub(crate) fn joined(parts: impl IntoIterator<Item = Self>) -> Option<Self> {
        let mut rest = parts.into_iter();
        let mut first = rest.next()?;
        first.further.extend(rest.map(|part| PartLines { replaced: part.replaced, taken: part.taken, around: part.around }));
        Some(first)
    }

    /// Returns the lines of each difference as a part of its own.
    pub(crate) fn each(&self) -> impl Iterator<Item = Self> {
        let own = PartLines { replaced: self.replaced.clone(), taken: self.taken.clone(), around: self.around.clone() };
        iter::once(own).chain(self.further.iter().cloned()).map(|lines| {
            let PartLines { replaced, taken, around } = lines;
            Self { replaced, taken, around, further: Vec::new(), ..self.clone() }
        })
    }

    /// Returns `now`, the staged text as it is, with the lines of every difference in their place. Those that are there already are passed over. `before` are
    /// all lines of the same texts that were taken over until `now`, when that is known.
    ///
    /// # Errors
    ///
    /// Returns why some of the lines have no place there, or that all are there already.
    pub(crate) fn text_with_all_lines(&self, before: Option<&[MovedLines]>, now: &TextSnapshot) -> Result<String, PartProblem> {
        let mut moved = before.map(<[_]>::to_vec).or_else(|| has_same_lines(&self.seen, now).then(Vec::new));
        let mut changed: Option<String> = None;
        for part in self.each() {
            let current = changed.as_ref().map_or_else(|| now.clone(), |text| TextSnapshot::new(text, now.version()));
            let placed = moved.as_ref().map_or_else(|| part.text_with_lines(&current), |known| part.text_with_lines_after(known, &current));
            match placed {
                Ok(text) => {
                    changed = Some(text);
                    // Lines that are partly there already are noted in no simple way, so the next ones are looked for instead.
                    moved = moved.filter(|known| !known.iter().any(|lines| lines.has_some_of(&part)));
                    if let Some(known) = &mut moved {
                        known.push(MovedLines::of(&part));
                    }
                }
                Err(PartProblem::Done) => {}
                Err(problem) => return Err(problem),
            }
        }
        changed.ok_or(PartProblem::Done)
    }

    /// Returns `now`, the staged text as it is, with the lines in their place. Other lines of the same comparison can have been staged since, and lines can
    /// have changed elsewhere.
    ///
    /// # Errors
    ///
    /// Returns why the lines have no place there.
    pub(crate) fn text_with_lines(&self, now: &TextSnapshot) -> Result<String, PartProblem> {
        self.text_with(self.place_in(None, now)?, now)
    }

    /// Does what `text_with_lines` says when `before` are all lines of the same texts that were taken over until `now`. They only count when the comparison
    /// that they are from took white space as this one does.
    ///
    /// # Errors
    ///
    /// Returns why the lines have no place there.
    pub(crate) fn text_with_lines_after(&self, before: &[MovedLines], now: &TextSnapshot) -> Result<String, PartProblem> {
        self.text_with(self.place_in(Some(before), now)?, now)
    }

    /// Returns `now` with the taken lines in the place of its lines `lines`.
    fn text_with(&self, lines: Range<usize>, now: &TextSnapshot) -> Result<String, PartProblem> {
        let edit = edit_with_lines_of(now, LineIndex::new(lines.start)..LineIndex::new(lines.end), &self.source, self.taken.clone());
        apply_edits(&now.to_text(), &[edit]).map_err(|_| PartProblem::Changed)
    }

    /// Returns the lines of `now` that give way to the taken ones.
    fn place_in(&self, before: Option<&[MovedLines]>, now: &TextSnapshot) -> Result<Range<usize>, PartProblem> {
        if has_same_lines(&self.source, now) {
            return Err(PartProblem::Done);
        }
        let of_same_rows = before.filter(|moved| moved.iter().all(|lines| lines.white_space == self.white_space));
        let taken_before = of_same_rows.or_else(|| has_same_lines(&self.seen, now).then_some(&[]));
        if let Some(known) = taken_before.map(|moved| self.place_after(moved, now)).transpose()?.flatten() {
            return Ok(known);
        }
        let [seen, source, there] = [&self.seen, &self.source, now].map(all_lines_of);
        let places = places_of(self, [&seen, &source], &there).ok_or(PartProblem::Uncertain)?;
        if !places.is_empty() {
            return self.agreed_place(places, &there);
        }
        // Where equal lines can be matched in several ways, comparing from the top takes the first ones and comparing from the end the last ones.
        let from_top = self.place_beside_changes(now, &there)?;
        let from_end = self.place_from_the_end(now).ok_or(PartProblem::Uncertain)?;
        self.agreed_place(vec![from_top, from_end], &there)
    }

    /// Returns the lines of `now` that give way when `before` are all lines that were taken over until then, or `None` when these are partly the same.
    fn place_after(&self, before: &[MovedLines], now: &TextSnapshot) -> Result<Option<Range<usize>>, PartProblem> {
        if before.iter().any(|moved| has_all(&moved.gone, &self.replaced) && has_all(&moved.come, &self.taken)) {
            return Err(PartProblem::Done);
        }
        if before.iter().any(|moved| moved.has_some_of(self)) {
            return Ok(None);
        }
        let own = (self.replaced.start, self.taken.start);
        let above = before.iter().filter(|moved| (moved.gone.start, moved.come.start) < own);
        let (gone, come) =
            above.fold((0_usize, 0_usize), |(gone, come), moved| (gone.saturating_add(count_of(&moved.gone)), come.saturating_add(count_of(&moved.come))));
        let start = self.replaced.start.get().saturating_add(come).saturating_sub(gone);
        let place = start..start.saturating_add(count_of(&self.replaced));
        let is_there = lines_of(now, &(LineIndex::new(place.start)..LineIndex::new(place.end))) == lines_of(&self.seen, &self.replaced);
        Ok(is_there.then_some(place))
    }

    /// Returns one of `places`, of which there are some, when it makes no difference which: the text is the same with the taken lines at each. Those where the
    /// lines are already do not count.
    fn agreed_place(&self, places: Vec<Range<usize>>, there: &[Cow<'_, str>]) -> Result<Range<usize>, PartProblem> {
        let taken = lines_of(&self.source, &self.taken);
        let mut open = places.into_iter().filter(|place| there.get(place.clone()) != Some(taken.as_slice()));
        let first = open.next().ok_or(PartProblem::Done)?;
        let is_same = |other: &Range<usize>| {
            let (start, end) = (first.start.min(other.start), first.end.max(other.end));
            let with_lines = |place: &Range<usize>| {
                let [above, below] = [start..place.start, place.end..end].map(|around| there.get(around).unwrap_or_default());
                [above, taken.as_slice(), below].concat()
            };
            with_lines(&first) == with_lines(other)
        };
        if open.all(|other| is_same(&other)) { Ok(first) } else { Err(PartProblem::Uncertain) }
    }

    /// Returns the lines of `now`, which are `there`, that give way when it has other lines than those of the comparison somewhere.
    fn place_beside_changes(&self, now: &TextSnapshot, there: &[Cow<'_, str>]) -> Result<Range<usize>, PartProblem> {
        let changes = changes_between(&self.seen, now).ok_or(PartProblem::Changed)?;
        if let Some(place) = place_past(&changes, &self.replaced) {
            let is_uncertain = changes.iter().any(|change| self.can_be_moved_here(change, now));
            return if is_uncertain { Err(PartProblem::Uncertain) } else { Ok(place) };
        }
        let touching: Vec<&TextDifference> = changes.iter().filter(|change| is_touched(&self.replaced, &change.left_lines)).collect();
        if let ([change], true) = (touching.as_slice(), self.replaced.is_empty()) {
            let places = self.places_among(&lines_of(now, &change.right_lines), change.right_lines.start);
            if !places.is_empty() {
                return self.agreed_place(places, there);
            }
        }
        Err(if self.is_done(&touching, now) { PartProblem::Done } else { PartProblem::Changed })
    }

    /// Returns the lines of `now` that give way when all texts are read from their last line upwards, or `None` when the part has no place then.
    fn place_from_the_end(&self, now: &TextSnapshot) -> Option<Range<usize>> {
        let turned = |lines: &Range<LineIndex>, text: &TextSnapshot| {
            let [start, end] = [lines.end, lines.start].map(|line| LineIndex::new(text.line_count().saturating_sub(line.get())));
            start..end
        };
        let part = Self {
            seen: upside_down(&self.seen),
            source: upside_down(&self.source),
            replaced: turned(&self.replaced, &self.seen),
            taken: turned(&self.taken, &self.source),
            around: turned(&self.around, &self.source),
            ..self.clone()
        };
        let now_turned = upside_down(now);
        let place = part.place_beside_changes(&now_turned, &all_lines_of(&now_turned)).ok()?;
        let lines = turned(&(LineIndex::new(place.start)..LineIndex::new(place.end)), now);
        Some(lines.start.get()..lines.end.get())
    }

    /// Returns whether `change`, by which the staged text `now` differs from the seen one, can just as well be where the part is: lines that came or went can
    /// be moved past lines that are equal to them.
    fn can_be_moved_here(&self, change: &TextDifference, now: &TextSnapshot) -> bool {
        let (text, moved) = if change.left_lines.is_empty() {
            (now, &change.right_lines)
        } else if change.right_lines.is_empty() {
            (&self.seen, &change.left_lines)
        } else {
            return false;
        };
        let (first, end) = (moved.start.get(), moved.end.get());
        let line = |number: usize| text.line_text(LineIndex::new(number));
        // Beside lines that go, it has to be moved over one of them.
        let into = usize::from(!self.replaced.is_empty());
        if change.left_lines.end <= self.replaced.start {
            let distance = count_of(&(change.left_lines.end..self.replaced.start)).saturating_add(into);
            return (0..distance).all(|step| line(first.saturating_add(step)) == line(end.saturating_add(step)));
        }
        let distance = count_of(&(self.replaced.end..change.left_lines.start)).saturating_add(into);
        (1..=distance).all(|step| first.checked_sub(step).is_some_and(|above| line(above) == line(end.saturating_sub(step))))
    }

    /// Returns the places at which the taken lines can come among `there`, the lines from `first` on that are where they go: below those that the source has
    /// above them and above those that it has below them. There are none when others are there.
    fn places_among(&self, there: &[Cow<'_, str>], first: LineIndex) -> Vec<Range<usize>> {
        let above = lines_of(&self.source, &(self.around.start..self.taken.start));
        let below = lines_of(&self.source, &(self.taken.end..self.around.end));
        let fits = |count: &usize| there.split_at_checked(*count).is_some_and(|(before, after)| is_part_of(before, &above) && is_part_of(after, &below));
        (0..=there.len()).filter(fits).map(|count| first.get().saturating_add(count)).map(|line| line..line).collect()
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

/// Returns how many lines `lines` are.
pub(crate) fn count_of(lines: &Range<LineIndex>) -> usize {
    lines.end.get().saturating_sub(lines.start.get())
}

/// Returns whether `lines` has all of `others`.
pub(crate) fn has_all(lines: &Range<LineIndex>, others: &Range<LineIndex>) -> bool {
    others.is_empty() || (lines.start <= others.start && others.end <= lines.end)
}

/// Returns whether a line is in both.
pub(crate) fn have_common(lines: &Range<LineIndex>, others: &Range<LineIndex>) -> bool {
    lines.start.max(others.start) < lines.end.min(others.end)
}

/// Returns the differences by which `now` came from `seen`, or `None` when the texts cannot be compared.
fn changes_between(seen: &TextSnapshot, now: &TextSnapshot) -> Option<Vec<TextDifference>> {
    let comparison = TextComparison::try_new(seen, now, WhiteSpaceAtEnds::Counted, &AtomicBool::new(false))?;
    Some((0..comparison.difference_count()).filter_map(|index| comparison.difference(index)).collect())
}

/// Returns whether the lines `changed` have some of `lines`, or are beside the place of these when there are none.
fn is_touched(lines: &Range<LineIndex>, changed: &Range<LineIndex>) -> bool {
    if lines.is_empty() { changed.start <= lines.start && lines.start <= changed.end } else { changed.start < lines.end && lines.start < changed.end }
}

/// Returns where the lines `lines` of a text are after `changes`, which are in order, or `None` when these touch them.
fn place_past(changes: &[TextDifference], lines: &Range<LineIndex>) -> Option<Range<usize>> {
    if changes.iter().any(|change| is_touched(lines, &change.left_lines)) {
        return None;
    }
    let above = changes.iter().rfind(|change| change.left_lines.end <= lines.start);
    let (seen_end, now_end) = above.map_or_default(|change| (change.left_lines.end.get(), change.right_lines.end.get()));
    let first = lines.start.get().saturating_sub(seen_end).saturating_add(now_end);
    Some(first..first.saturating_add(count_of(lines)))
}

/// Returns `text` with its last line first.
fn upside_down(text: &TextSnapshot) -> TextSnapshot {
    let lines: Vec<Cow<'_, str>> = all_lines_of(text).into_iter().rev().collect();
    TextSnapshot::new(&lines.join("\n"), text.version())
}

/// Returns all lines of `text` without their line breaks.
fn all_lines_of(text: &TextSnapshot) -> Vec<Cow<'_, str>> {
    lines_of(text, &(LineIndex::new(0)..LineIndex::new(text.line_count())))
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
