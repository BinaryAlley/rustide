//! The [`TextComparison`] type.

use std::{
    ops::Range,
    sync::{Arc, atomic::AtomicBool},
};

use crate::{
    ByteOffset, ComparedRow, ComparedSide, ComparisonOrder, LineIndex, TextBuffer, TextDifference, TextSnapshot, WhiteSpaceAtEnds,
    equal_fold::EqualFold,
    found_differences::{FoundDifferences, Stretch},
    mapped_stretch::MappedStretch,
    side_mapping::SideMapping,
};

/// Everything that a view of two versions of a text shows: their lines side by side, the differences, and the changed words in them.
///
/// Lines are beside each other as in a [`crate::LineComparison`], which finds them. Working it out takes about as long as the texts are, so it belongs on a
/// background thread; whatever is asked afterwards takes no longer for long texts than for short ones, so that a view asks for the rows it shows and no others.
/// Cloning it is cheap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextComparison {
    /// What was found in the texts that were compared.
    found: Arc<FoundDifferences>,
    /// What the left text is now.
    left: SideMapping,
    /// What the right text is now.
    right: SideMapping,
    /// The stretches in which lines went or came since the texts were compared.
    changes: Arc<[MappedStretch]>,
    /// For each of these, how many rows the summary saves above the stretch of equal lines right above it.
    folded_above: Arc<[usize]>,
}

impl TextComparison {
    /// Compares `left` with `right`. Returns `None` when `is_stopped` is set before it is done, which it notices soon.
    pub fn try_new(left: &TextSnapshot, right: &TextSnapshot, white_space: WhiteSpaceAtEnds, is_stopped: &AtomicBool) -> Option<Self> {
        let found = Arc::new(FoundDifferences::try_new(left, right, white_space, is_stopped)?);
        let (left, right) = (SideMapping::unchanged(left.clone()), SideMapping::unchanged(right.clone()));
        Some(Self { found, left, right, changes: Arc::default(), folded_above: Arc::default() })
    }

    /// Returns this comparison for the current text of `buffer`, from which the text on `side` came, until a new one is worked out. Returns `None` when the
    /// buffer does not know how the compared text became the current one; the comparison is then of no use any more.
    ///
    /// A line that was edited stays where it was, equal or not. Lines that came are added ones, or removed ones on the left, and those beside lines that went
    /// lose their partner. The time this takes grows with the edits since the texts were compared, not with the texts.
    pub fn mapped(&self, side: ComparedSide, buffer: &TextBuffer) -> Option<Self> {
        let mapping = SideMapping::try_new(self.found.text(side), buffer)?;
        let (left, right) = match side {
            ComparedSide::Left => (mapping, self.right.clone()),
            ComparedSide::Right => (self.left.clone(), mapping),
        };
        let splices = (left.line_splices(&self.found.left), right.line_splices(&self.found.right));
        let changes = MappedStretch::all(&self.found, &splices.0, &splices.1).into();
        let mut mapped = Self { found: Arc::clone(&self.found), left, right, changes, folded_above: Arc::default() };
        mapped.folded_above = mapped.folded_above_changes().into();
        Some(mapped)
    }

    /// Returns the text on `side`, whose version this comparison is for.
    pub fn text(&self, side: ComparedSide) -> &TextSnapshot {
        self.mapping(side).snapshot()
    }

    /// Returns what white space at the ends of lines means in this comparison.
    pub fn white_space(&self) -> WhiteSpaceAtEnds {
        self.found.white_space
    }

    /// Returns whether `other` is this comparison or a clone of it. It takes the same time however long the texts are, which `==` does not when they differ.
    pub fn is_same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.found, &other.found)
            && Arc::ptr_eq(&self.changes, &other.changes)
            && [ComparedSide::Left, ComparedSide::Right].into_iter().all(|side| self.text(side).version() == other.text(side).version())
    }

    /// Returns how many rows there are.
    pub fn row_count(&self) -> usize {
        self.changes.last().map_or(self.found.row_count, |last| last.current.rows.end + (self.found.row_count - last.compared.rows.end))
    }

    /// Returns the row number `index` from the top, or `None` past the last one.
    pub fn row(&self, index: usize) -> Option<ComparedRow> {
        if index >= self.row_count() {
            return None;
        }
        let next = self.first_difference_after(index);
        if let Some(stretch) = self.stretch(next).filter(|stretch| stretch.rows.start <= index) {
            let line_in = |lines: &Range<usize>| Some(lines.start + (index - stretch.rows.start)).filter(|line| *line < lines.end).map(LineIndex::new);
            return Some(ComparedRow { left: line_in(&stretch.left), right: line_in(&stretch.right), is_equal: false });
        }
        let before = self.stretch_before(next);
        let distance = index - before.rows.end;
        Some(ComparedRow { left: Some(LineIndex::new(before.left.end + distance)), right: Some(LineIndex::new(before.right.end + distance)), is_equal: true })
    }

    /// Returns the row that `line` of the text on `side` is in, or `None` past its last line.
    pub fn row_of(&self, side: ComparedSide, line: LineIndex) -> Option<usize> {
        if line.get() >= self.text(side).line_count() {
            return None;
        }
        let next = self.first_difference_where(|stretch| stretch.lines(side).end > line.get());
        if let Some(stretch) = self.stretch(next).filter(|stretch| stretch.lines(side).start <= line.get()) {
            return Some(stretch.rows.start + (line.get() - stretch.lines(side).start));
        }
        let before = self.stretch_before(next);
        Some(before.rows.end + (line.get() - before.lines(side).end))
    }

    /// Returns how many rows there are when both texts are joined to one, in which each line that differs has a row of its own (COMPARE-053).
    pub fn joined_row_count(&self) -> usize {
        self.right.snapshot().line_count() + self.removed_before(self.difference_count())
    }

    /// Returns the row number `index` of the joined texts, or `None` past the last one. In a difference the lines of the left text come first.
    pub fn joined_row(&self, index: usize) -> Option<ComparedRow> {
        if index >= self.joined_row_count() {
            return None;
        }
        let next = self.first_index_where(|number, stretch| stretch.right.end + self.removed_before(number) + stretch.left.len() > index);
        let removed_before = self.removed_before(next);
        if let Some((stretch, distance)) =
            self.stretch(next).and_then(|found| index.checked_sub(found.right.start + removed_before).map(|distance| (found, distance)))
        {
            return Some(match distance.checked_sub(stretch.left.len()) {
                None => ComparedRow { left: Some(LineIndex::new(stretch.left.start + distance)), right: None, is_equal: false },
                Some(added) => ComparedRow { left: None, right: Some(LineIndex::new(stretch.right.start + added)), is_equal: false },
            });
        }
        let before = self.stretch_before(next);
        let right = index - removed_before;
        Some(ComparedRow { left: Some(LineIndex::new(before.left.end + (right - before.right.end))), right: Some(LineIndex::new(right)), is_equal: true })
    }

    /// Returns the row of the joined texts that `line` of the text on `side` is in, or `None` past its last line.
    pub fn joined_row_of(&self, side: ComparedSide, line: LineIndex) -> Option<usize> {
        if line.get() >= self.text(side).line_count() {
            return None;
        }
        let next = self.first_difference_where(|stretch| stretch.lines(side).end > line.get());
        let removed_before = self.removed_before(next);
        if let Some(stretch) = self.stretch(next).filter(|stretch| stretch.lines(side).start <= line.get()) {
            return Some(match side {
                ComparedSide::Left => stretch.right.start + removed_before + (line.get() - stretch.left.start),
                ComparedSide::Right => line.get() + removed_before + stretch.left.len(),
            });
        }
        let before = self.stretch_before(next);
        Some(before.right.end + (line.get() - before.lines(side).end) + removed_before)
    }

    /// Returns whether `line` of the text on `side` is in a difference.
    pub fn is_changed(&self, side: ComparedSide, line: LineIndex) -> bool {
        let next = self.first_difference_where(|stretch| stretch.lines(side).end > line.get());
        self.stretch(next).is_some_and(|stretch| stretch.lines(side).start <= line.get())
    }

    /// Returns how many differences there are.
    pub fn difference_count(&self) -> usize {
        let found_count = self.found.differences.len();
        self.changes.last().map_or(found_count, |last| last.next_index() + (found_count - last.differences.end))
    }

    /// Returns the difference number `index` from the top, or `None` past the last one.
    pub fn difference(&self, index: usize) -> Option<TextDifference> {
        self.stretch(index).map(|stretch| stretch.to_difference())
    }

    /// Returns the number of the first difference that ends below the row `row`, which can be in it; [`Self::difference_count`] when there is none.
    pub fn first_difference_after(&self, row: usize) -> usize {
        self.first_difference_where(|stretch| stretch.rows.end > row)
    }

    /// Returns the number of the first difference from the number `index` on that has lines on `side`, if there is one.
    pub fn first_difference_with_lines(&self, side: ComparedSide, index: usize) -> Option<usize> {
        let mut index = index;
        loop {
            let change_count = self.changes.partition_point(|change| change.first_index <= index);
            let change = change_count.checked_sub(1).and_then(|last| self.changes.get(last));
            if let Some(own) = change.filter(|change| index < change.next_index()) {
                if !own.current.lines(side).is_empty() {
                    return Some(index);
                }
                index += 1;
                continue;
            }
            // The differences up to the next change are those that were found, with other numbers.
            let found = change.map_or(index, |change| change.differences.end + (index - change.next_index()));
            let next_change = self.changes.get(change_count);
            let with_lines = self.found.first_with_lines(side, found).filter(|number| next_change.is_none_or(|next| *number < next.differences.start));
            if let Some(number) = with_lines {
                return Some(index + (number - found));
            }
            index = next_change?.first_index;
        }
    }

    /// Returns how many lines on `side` are in differences: the removed ones or the added ones.
    pub fn changed_line_count(&self, side: ComparedSide) -> usize {
        let taken_in = |change: &MappedStretch| self.found.line_count_in(side, change.differences.clone());
        let (mut gone, mut now) = (0, 0);
        for change in self.changes.iter() {
            gone += taken_in(change);
            now += change.current.lines(side).len();
        }
        self.found.changed_line_count(side) + now - gone
    }

    /// Returns how many lines are equal only because white space at their ends is ignored.
    pub fn hidden_line_count(&self) -> usize {
        let before = |line: usize| self.found.hidden_lines.partition_point(|hidden| *hidden < line);
        let gone: usize = self.changes.iter().map(|change| before(change.compared.left.end) - before(change.compared.left.start)).sum();
        self.found.hidden_lines.len() - gone
    }

    /// Returns the changed words of `line` of the text on `side` in order, counted from the start of the line. A line in a difference has none when
    /// nothing in it was found on the other side, when it lacks only what the other side has more, or when its difference was not compared by word.
    pub fn changed_words(&self, side: ComparedSide, line: LineIndex) -> Vec<Range<ByteOffset>> {
        let text = self.text(side);
        let Some(line_range) = text.line_start(line).zip(text.line_end(line)).map(|(start, end)| start.get()..end.get()) else { return Vec::new() };
        let mapping = self.mapping(side);
        let mut words: Vec<Range<ByteOffset>> = Vec::new();
        for found in self.found.words_in(side, &mapping.to_compared(&line_range)) {
            let word = mapping.to_current(found);
            let in_line = word.start.max(line_range.start)..word.end.min(line_range.end);
            if in_line.is_empty() {
                continue;
            }
            let (start, end) = (ByteOffset::new(in_line.start - line_range.start), ByteOffset::new(in_line.end - line_range.start));
            // Two marks between which everything was replaced have become one.
            match words.last_mut().filter(|last| start <= last.end) {
                Some(last) => last.end = last.end.max(end),
                None => words.push(start..end),
            }
        }
        words
    }

    /// Returns the places in `order` that the difference number `index` has.
    pub(crate) fn difference_places(&self, order: ComparisonOrder, index: usize) -> Range<usize> {
        let stretch = self.stretch(index).unwrap_or_default();
        match order {
            ComparisonOrder::Lines(ComparedSide::Left) => stretch.left,
            ComparisonOrder::Lines(ComparedSide::Right) => stretch.right,
            ComparisonOrder::Rows => stretch.rows,
            ComparisonOrder::JoinedRows => {
                let removed_before = self.removed_before(index);
                stretch.right.start + removed_before..stretch.right.end + removed_before + stretch.left.len()
            }
        }
    }

    /// Returns the number of the first difference that ends below `place` in `order`, which can be in it, or how many there are.
    pub(crate) fn first_difference_below(&self, order: ComparisonOrder, place: usize) -> usize {
        self.first_index_where(|index, _| self.difference_places(order, index).end > place)
    }

    /// Returns where the stretch of equal lines number `index` starts in `order`: the one above the difference with that number, or below the last one.
    pub(crate) fn equal_start(&self, order: ComparisonOrder, index: usize) -> usize {
        index.checked_sub(1).map_or(0, |before| self.difference_places(order, before).end)
    }

    /// Returns what the summary folds in the stretch of equal lines number `index`.
    pub(crate) fn fold(&self, index: usize) -> EqualFold {
        let end = self.stretch(index).map_or_else(|| self.left.snapshot().line_count(), |stretch| stretch.left.start);
        EqualFold::new(end - self.stretch_before(index).left.end, index, self.difference_count())
    }

    /// Returns how many rows the summary saves above the stretch of equal lines number `index`, when nothing is opened.
    pub(crate) fn folded_before(&self, index: usize) -> usize {
        let change = self.changes.partition_point(|change| change.first_index <= index).checked_sub(1);
        let known = change.and_then(|last| self.changes.get(last).zip(self.folded_above.get(last)));
        known.map_or_else(|| self.found.folded_before(index), |(above, folded)| folded + self.folded_from(above, index))
    }

    /// Returns, for each change, how many rows the summary saves above the stretch of equal lines right above it.
    fn folded_above_changes(&self) -> Vec<usize> {
        let mut above: Vec<usize> = Vec::with_capacity(self.changes.len());
        let mut before: Option<(&MappedStretch, usize)> = None;
        for change in self.changes.iter() {
            let folded = before
                .map_or_else(|| self.found.folded_before(change.first_index), |(last, folded_above)| folded_above + self.folded_from(last, change.first_index));
            above.push(folded);
            before = Some((change, folded));
        }
        above
    }

    /// Returns how many rows the summary saves from the stretch of equal lines right above `change` to the one number `index`, which is not taken in. There is
    /// no other change between.
    fn folded_from(&self, change: &MappedStretch, index: usize) -> usize {
        // The stretches right above and below the change are longer or shorter than they were, and all others are as they were found.
        let next = change.next_index();
        let beside: usize = (change.first_index..index.min(next + 1)).map(|stretch| self.fold(stretch).saved()).sum();
        let found = |distance: usize| self.found.folded_before(change.differences.end + distance);
        beside + index.checked_sub(next + 1).map_or(0, |_| found(index - next) - found(1))
    }

    /// Returns what the text on `side` is now.
    const fn mapping(&self, side: ComparedSide) -> &SideMapping {
        match side {
            ComparedSide::Left => &self.left,
            ComparedSide::Right => &self.right,
        }
    }

    /// Returns the difference number `index`.
    fn stretch(&self, index: usize) -> Option<Stretch> {
        let change_count = self.changes.partition_point(|change| change.first_index <= index);
        let Some(change) = change_count.checked_sub(1).and_then(|last| self.changes.get(last)) else {
            return self.found.differences.get(index).cloned();
        };
        match index.checked_sub(change.next_index()) {
            Some(distance) => self.found.differences.get(change.differences.end + distance).map(|found| change.moved(found)),
            None => Some(change.current.clone()),
        }
    }

    /// Returns the difference before the one with the number `index`, or an empty one at the start of the texts.
    fn stretch_before(&self, index: usize) -> Stretch {
        index.checked_sub(1).and_then(|before| self.stretch(before)).unwrap_or_default()
    }

    /// Returns the number of the first difference that `is_wanted` holds for, as it does for all after it, or how many there are.
    fn first_difference_where(&self, is_wanted: impl Fn(&Stretch) -> bool) -> usize {
        self.first_index_where(|_, stretch| is_wanted(stretch))
    }

    /// Returns what [`Self::first_difference_where`] does, for a condition that is told the number of each difference too.
    pub(crate) fn first_index_where(&self, is_wanted: impl Fn(usize, &Stretch) -> bool) -> usize {
        let (mut start, mut end) = (0, self.difference_count());
        while start < end {
            let middle = start.midpoint(end);
            if self.stretch(middle).is_some_and(|stretch| is_wanted(middle, &stretch)) { end = middle } else { start = middle + 1 }
        }
        start
    }

    /// Returns how many lines of the left text are in the differences above the one with the number `index`.
    fn removed_before(&self, index: usize) -> usize {
        let change_count = self.changes.partition_point(|change| change.first_index <= index);
        let Some(change) = change_count.checked_sub(1).and_then(|last| self.changes.get(last)) else { return self.found.removed_before(index) };
        match index.checked_sub(change.next_index()) {
            Some(distance) => change.removed_above(&self.found, change.differences.end + distance),
            None => change.removed_before,
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/text_comparison.rs"]
mod tests;
