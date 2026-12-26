//! The [`Found`] and [`Matches`] types.

use std::{
    ops::Range,
    slice,
    sync::{Arc, atomic::AtomicBool},
};

use rustide_editor::TextMarks;
use rustide_text::{ByteOffset, ComparedSide, TextComparison, TextVersion};
use rustide_text_search::{SearchedParts, SnapshotSearch, TextPattern, TextQuery};

use crate::{document_search::SeenText, joined_layout::JoinedLayout};

/// The marks for the text, and those for the removed lines that are shown in it.
pub(crate) type MarksOfTexts = [Option<TextMarks>; 2];

/// What a search of a document, or of an area of it, has ended with.
#[derive(Debug)]
pub(crate) struct Found {
    /// What was looked for.
    pub(crate) query: TextQuery,
    /// The number of the area that was searched, or [`crate::document_area::WHOLE_DOCUMENT`].
    pub(crate) area: u64,
    /// The version of the text that was searched.
    pub(crate) version: TextVersion,
    /// The comparison whose removed lines were searched too, if there was one (COMPARE-053).
    pub(crate) comparison: Option<TextComparison>,
    /// The matches, or why nothing could be looked for.
    pub(crate) matches: Result<Matches, String>,
}

/// The matches of one version of a document, as many as are counted.
#[derive(Debug)]
pub(crate) struct Matches {
    /// Where they are, in order and none over another. When removed lines were searched too, these are places in the joined text.
    ranges: Arc<[Range<ByteOffset>]>,
    /// The marks in the text.
    marks: SideMarks,
    /// What there is besides when removed lines were searched too.
    joined: Option<JoinedMatches>,
    /// The search that finds those after the ones counted, or `None` when there are none.
    rest: Option<Arc<SnapshotSearch>>,
}

/// A search that is ready to run off the user interface thread.
#[derive(Debug)]
pub(crate) struct PreparedSearch {
    /// Finds the matches.
    search: SnapshotSearch,
    /// The version of the text.
    version: TextVersion,
    /// The layout of both texts and the version of the left one, when removed lines are searched too.
    joined: Option<(JoinedLayout, TextVersion)>,
}

/// What the matches in both texts of a comparison have besides.
#[derive(Debug)]
struct JoinedMatches {
    /// Where the lines of both texts are.
    layout: Arc<JoinedLayout>,
    /// The marks in the removed lines.
    marks: SideMarks,
    /// The matches that can be replaced, because nothing of a removed line is in them.
    replaceable: Arc<[Range<ByteOffset>]>,
}

/// The marks in one text, with the places that they share.
#[derive(Debug)]
struct SideMarks {
    /// The places.
    ranges: Arc<[Range<ByteOffset>]>,
    /// The marks.
    marks: TextMarks,
}

impl Found {
    /// Returns whether this is what a search for `query` in the area with the number `area` of the text as it was `seen` finds.
    pub(crate) fn answers(&self, query: &TextQuery, area: u64, seen: &SeenText) -> bool {
        self.version == seen.version && self.area == area && is_same_comparison(self.comparison.as_ref(), seen.comparison()) && self.query == *query
    }
}

impl Matches {
    /// Looks for all matches as `prepared` says. Call it off the user interface thread. It returns `None` when `is_stopped` was set meanwhile.
    pub(crate) fn find(prepared: PreparedSearch, is_stopped: &AtomicBool) -> Option<Result<Self, String>> {
        let PreparedSearch { search, version, joined } = prepared;
        let found = search.matches(is_stopped)?;
        let ranges: Arc<[Range<ByteOffset>]> = found.ranges.into();
        let rest = found.has_more.then(|| Arc::new(search));
        let Some((layout, left_version)) = joined else {
            return Some(SideMarks::new(Arc::clone(&ranges), version).map(|marks| Self { ranges, marks, joined: None, rest }));
        };
        let [left, right] = ranges_of_sides(&layout, &ranges);
        let replaceable = ranges.iter().filter(|range| layout.can_replace(range)).cloned().collect();
        let both = SideMarks::new(right.into(), version).and_then(|marks| Ok((marks, SideMarks::new(left.into(), left_version)?)));
        Some(both.map(|(marks, of_removed)| {
            let of_both = JoinedMatches { layout: Arc::new(layout), marks: of_removed, replaceable };
            Self { ranges, marks, joined: Some(of_both), rest }
        }))
    }

    /// Returns where the matches are that were counted.
    pub(crate) fn ranges(&self) -> &Arc<[Range<ByteOffset>]> {
        &self.ranges
    }

    /// Returns those of them that can be replaced.
    pub(crate) fn replaceable(&self) -> &Arc<[Range<ByteOffset>]> {
        self.joined.as_ref().map_or(&self.ranges, |joined| &joined.replaceable)
    }

    /// Returns where the lines of both texts are, when removed lines were searched too.
    pub(crate) fn layout(&self) -> Option<&Arc<JoinedLayout>> {
        self.joined.as_ref().map(|joined| &joined.layout)
    }

    /// Returns them as marks, without the match with the index `left_out`.
    pub(crate) fn marks(&self, left_out: Option<usize>) -> MarksOfTexts {
        let place = left_out.and_then(|index| self.ranges.get(index));
        let Some(joined) = &self.joined else { return [Some(self.marks.leaving_out(place)), None] };
        // Of a match in both texts one piece is left out in each.
        let piece = |side| place.and_then(|range| joined.layout.pieces_of(range).find(|(of_side, _)| *of_side == side)).map(|(_, range)| range);
        let (left, right) = (piece(ComparedSide::Left), piece(ComparedSide::Right));
        [Some(self.marks.leaving_out(right.as_ref())), Some(joined.marks.leaving_out(left.as_ref()))]
    }

    /// Returns the marks for the match with the index `index` alone, in the text as it was `seen`.
    pub(crate) fn mark_of(&self, index: usize, seen: &SeenText) -> MarksOfTexts {
        let Some(place) = self.ranges.get(index) else { return [None, None] };
        marks_of_sides(slice::from_ref(place), self.layout().map(Arc::as_ref).zip(seen.comparison().map(left_version_of)), seen.version)
    }

    /// Returns the search that finds the matches after those counted, or `None` when there are no more.
    pub(crate) const fn rest(&self) -> Option<&Arc<SnapshotSearch>> {
        self.rest.as_ref()
    }

    /// Returns where what is selected in `seen` is among the places of the matches.
    pub(crate) fn selection(&self, seen: &SeenText) -> Range<ByteOffset> {
        self.layout().map_or_else(|| seen.selected.clone(), |layout| layout.selection(seen))
    }

    /// Returns which of the matches is exactly what is selected in `seen`, counted from 0.
    pub(crate) fn index_of(&self, seen: &SeenText) -> Option<usize> {
        let selected = self.selection(seen);
        let Some(layout) = self.layout() else { return index_in(&self.ranges, &selected) };
        let index = self.ranges.partition_point(|place| place.start < selected.start);
        self.ranges.get(index).filter(|place| layout.ends_of(place) == layout.ends_of(&selected)).map(|_| index)
    }

    /// Returns how many matches with something of a removed line lie on the way down from `origin` to `found`, which begins again at the start when `found` is
    /// above. Without `found` it is how many there are. The one that is `selected` does not count.
    pub(crate) fn passed_over(&self, origin: ByteOffset, found: Option<&Range<ByteOffset>>, selected: &Range<ByteOffset>) -> usize {
        let Some(joined) = &self.joined else { return 0 };
        let begin_before = |ranges: &[Range<ByteOffset>], offset| ranges.partition_point(|range| range.start < offset);
        let removed_before = |offset| begin_before(&self.ranges, offset).saturating_sub(begin_before(&joined.replaceable, offset));
        let all = self.ranges.len().saturating_sub(joined.replaceable.len());
        let (count, is_selected_there) = match found {
            None => (all, true),
            Some(place) if place.start < origin => {
                let count = all.saturating_sub(removed_before(origin)).saturating_add(removed_before(place.start));
                (count, selected.start >= origin || selected.start < place.start)
            }
            Some(place) => (removed_before(place.start).saturating_sub(removed_before(origin)), (origin..place.start).contains(&selected.start)),
        };
        let is_removed_match = index_in(&self.ranges, selected).is_some() && !joined.layout.can_replace(selected);
        count.saturating_sub(usize::from(is_selected_there && is_removed_match))
    }
}

impl PreparedSearch {
    /// Makes `pattern` ready for searching `parts` of the text at `version`, which `text` returns, with the removed lines of `comparison` in it if there is
    /// one. Call it off the user interface thread.
    ///
    /// # Errors
    ///
    /// Returns that the pattern is too large.
    pub(crate) fn new(
        pattern: &TextPattern,
        (version, comparison): (TextVersion, Option<&TextComparison>),
        text: impl FnOnce() -> String,
        parts: Option<SearchedParts>,
    ) -> Result<Self, String> {
        let Some(comparison) = comparison else {
            return Ok(Self { search: SnapshotSearch::of_text(pattern, text())?.within(parts), version, joined: None });
        };
        let (layout, both) = JoinedLayout::new(comparison);
        let search = SnapshotSearch::of_text(pattern, both)?.within(parts.map(|known| layout.parts(&known)));
        Ok(Self { search, version, joined: Some((layout, left_version_of(comparison))) })
    }

    /// Returns the marks of the matches near `visible`, which is a part of the text, or none when `is_stopped` was set.
    pub(crate) fn marks_near(&self, visible: Range<ByteOffset>, is_stopped: &AtomicBool) -> MarksOfTexts {
        let joined = self.joined.as_ref().map(|(layout, left_version)| (layout, *left_version));
        let wanted = joined.map_or_else(|| visible.clone(), |(layout, _)| layout.with_neighbors(&visible));
        self.search.matches_near(wanted, is_stopped).map_or([None, None], |ranges| marks_of_sides(&ranges, joined, self.version))
    }
}

impl SideMarks {
    /// Creates the marks at `ranges` of the text at `version`.
    ///
    /// # Errors
    ///
    /// Returns that the ranges are out of order.
    fn new(ranges: Arc<[Range<ByteOffset>]>, version: TextVersion) -> Result<Self, String> {
        let marks = TextMarks::new(Arc::clone(&ranges), version).map_err(|error| error.to_string())?;
        Ok(Self { ranges, marks })
    }

    /// Returns the marks without the one at `left_out`.
    fn leaving_out(&self, left_out: Option<&Range<ByteOffset>>) -> TextMarks {
        self.marks.leaving_out(left_out.and_then(|place| index_in(&self.ranges, place)))
    }
}

/// Returns whether both are the same comparison, or there is none.
pub(crate) fn is_same_comparison(one: Option<&TextComparison>, other: Option<&TextComparison>) -> bool {
    match (one, other) {
        (Some(known), Some(new)) => known.is_same(new),
        (None, None) => true,
        (Some(_), None) | (None, Some(_)) => false,
    }
}

/// Returns the version of the left text of `comparison`.
fn left_version_of(comparison: &TextComparison) -> TextVersion {
    comparison.text(ComparedSide::Left).version()
}

/// Returns the index of the one of `ranges`, which are in order, that is exactly `place`.
fn index_in(ranges: &[Range<ByteOffset>], place: &Range<ByteOffset>) -> Option<usize> {
    let index = ranges.partition_point(|range| range.start < place.start);
    ranges.get(index).filter(|range| *range == place).map(|_| index)
}

/// Returns `ranges` as marks: in the text at `version`, or with `joined`, the layout and the version of the left text, in both texts.
fn marks_of_sides(ranges: &[Range<ByteOffset>], joined: Option<(&JoinedLayout, TextVersion)>, version: TextVersion) -> MarksOfTexts {
    let Some((layout, left_version)) = joined else { return [TextMarks::new(ranges.into(), version).ok(), None] };
    let [left, right] = ranges_of_sides(layout, ranges);
    [TextMarks::new(right.into(), version).ok(), TextMarks::new(left.into(), left_version).ok()]
}

/// Returns what `ranges` of the joined text have of each text, the left one first.
fn ranges_of_sides(layout: &JoinedLayout, ranges: &[Range<ByteOffset>]) -> [Vec<Range<ByteOffset>>; 2] {
    let [mut left, mut right] = [Vec::new(), Vec::new()];
    for (side, range) in ranges.iter().flat_map(|range| layout.pieces_of(range)) {
        if side == ComparedSide::Left { left.push(range) } else { right.push(range) }
    }
    [left, right]
}
