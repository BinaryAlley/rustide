//! The [`Found`] and [`Matches`] types.

use std::{
    ops::Range,
    sync::{Arc, atomic::AtomicBool},
};

use rustide_editor::TextMarks;
use rustide_text::{ByteOffset, TextVersion};
use rustide_text_search::{SnapshotSearch, TextQuery};

/// What a search of a document, or of an area of it, has ended with.
#[derive(Debug)]
pub(crate) struct Found {
    /// What was looked for.
    pub(crate) query: TextQuery,
    /// The number of the area that was searched, or [`crate::document_area::WHOLE_DOCUMENT`].
    pub(crate) area: u64,
    /// The version of the text that was searched.
    pub(crate) version: TextVersion,
    /// The matches, or why nothing could be looked for.
    pub(crate) matches: Result<Matches, String>,
}

/// The matches of one version of a document, as many as are counted.
#[derive(Debug)]
pub(crate) struct Matches {
    /// Where they are, in order and none over another.
    ranges: Arc<[Range<ByteOffset>]>,
    /// The same as marks, which share the ranges.
    marks: TextMarks,
    /// The search that finds those after the ones counted, or `None` when there are none.
    rest: Option<Arc<SnapshotSearch>>,
}

impl Found {
    /// Returns whether this is what a search for `query` in the area with the number `area` of the text at `version` finds.
    pub(crate) fn answers(&self, query: &TextQuery, area: u64, version: TextVersion) -> bool {
        self.version == version && self.area == area && self.query == *query
    }
}

impl Matches {
    /// Looks for all matches with `search`, which holds the text at `version`. Call it off the user interface thread. It returns `None` when `is_stopped` was
    /// set meanwhile.
    pub(crate) fn find(search: SnapshotSearch, version: TextVersion, is_stopped: &AtomicBool) -> Option<Result<Self, String>> {
        let found = search.matches(is_stopped)?;
        let ranges: Arc<[Range<ByteOffset>]> = found.ranges.into();
        let marks = TextMarks::new(Arc::clone(&ranges), version).map_err(|error| error.to_string());
        Some(marks.map(|marks| Self { ranges, marks, rest: found.has_more.then(|| Arc::new(search)) }))
    }

    /// Returns where the matches are that were counted.
    pub(crate) fn ranges(&self) -> &Arc<[Range<ByteOffset>]> {
        &self.ranges
    }

    /// Returns them as marks.
    pub(crate) const fn marks(&self) -> &TextMarks {
        &self.marks
    }

    /// Returns the search that finds the matches after those counted, or `None` when there are no more.
    pub(crate) const fn rest(&self) -> Option<&Arc<SnapshotSearch>> {
        self.rest.as_ref()
    }

    /// Returns which of the matches is exactly `selected`, counted from 0.
    pub(crate) fn index_of(&self, selected: &Range<ByteOffset>) -> Option<usize> {
        let index = self.ranges.partition_point(|place| place.start < selected.start);
        self.ranges.get(index).filter(|place| *place == selected).map(|_| index)
    }
}
