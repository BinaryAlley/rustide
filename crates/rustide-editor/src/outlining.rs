//! The [`Outlining`] type.

use std::{mem, ops::Range, sync::Arc};

use rustide_language::{CallingMethod, ReferenceCount};
use rustide_text::{Bias, ByteOffset, LineIndex, TextBuffer, TextSnapshot, TextVersion};

use crate::{ComparedRows, DisplayMap, ReferenceHint, ReferenceHints, RegionIndex, RowRooms, StructureKind, StructureRegion};

/// The collapsible regions of a document, which of them are collapsed, the rows that leaves, and the hints and the gap between them.
#[derive(Debug, Clone, Default)]
pub struct Outlining {
    /// The regions, valid for the buffer's current version, and which of them are collapsed.
    regions: RegionIndex,
    /// The rows shown.
    display: DisplayMap,
    /// The hints above declarations, valid for the buffer's current version.
    hints: ReferenceHints,
    /// Whether the hints are shown.
    are_hints_shown: bool,
    /// The gap below a line: where that line starts in the buffer's current version, and how many heights of a row the gap takes.
    gap: Option<(ByteOffset, usize)>,
    /// Whether the rows are shown without the gap: those of the pane of a split editor that does not have what is in the gap.
    is_gap_hidden: bool,
    /// How the rows are placed beside those of a compared text, for the buffer's current version.
    compared: Option<ComparedRows>,
    /// The room above lines that a feature has put there, for the buffer's current version.
    rooms: RowRooms,
}

impl Outlining {
    /// Returns the regions, collapsible or not, ordered by their headers.
    pub const fn regions(&self) -> &RegionIndex {
        &self.regions
    }

    /// Returns which lines show as which rows.
    pub const fn display_map(&self) -> &DisplayMap {
        &self.display
    }

    /// Returns the hints above declarations, shown or not.
    pub const fn reference_hints(&self) -> &ReferenceHints {
        &self.hints
    }

    /// Returns whether the hints are shown.
    pub const fn shows_reference_hints(&self) -> bool {
        self.are_hints_shown
    }

    /// Returns whether `region` is collapsed.
    pub fn is_collapsed(&self, region: &StructureRegion) -> bool {
        region.is_collapsible() && self.regions.is_collapsed(region.header)
    }

    /// Returns the region whose glyph is on `line`: the largest one with its header there.
    pub fn region_at_header(&self, line: LineIndex, snapshot: &TextSnapshot) -> Option<StructureRegion> {
        let start = snapshot.line_start(line)?;
        let end =
            snapshot.line_start(LineIndex::new(line.get().saturating_add(1))).unwrap_or_else(|| ByteOffset::new(snapshot.length().get().saturating_add(1)));
        self.regions.with_header_in(start..end).filter(|region| region.is_collapsible()).max_by_key(|region| region.close)
    }

    /// Returns the smallest collapsible region from whose header line through whose closing line `line` lies: the one
    /// Toggle Outlining Expansion collapses or expands.
    pub fn innermost_at(&self, line: LineIndex, snapshot: &TextSnapshot) -> Option<StructureRegion> {
        self.regions
            .reaching(snapshot.line_start(line)?..snapshot.line_end(line)?)
            .filter(|region| region.is_collapsible() && region.header_line(snapshot) <= line && line <= region.close_line(snapshot))
            .min_by_key(|region| region.close.get().saturating_sub(region.header.get()))
    }

    /// Returns the text a collapsed `region` hides: from the end of its header line to after its closing brace, or to
    /// the end of its closing line for a statement or a preprocessor block, whose closing line ends after its delimiter.
    pub fn collapsed_range(region: &StructureRegion, snapshot: &TextSnapshot) -> Range<ByteOffset> {
        let start = snapshot.line_end(region.header_line(snapshot)).unwrap_or(region.open);
        let after_close = ByteOffset::new(region.close.get().saturating_add(1));
        let end = match region.kind {
            StructureKind::Block | StructureKind::List => after_close,
            StructureKind::Statement | StructureKind::Directive => snapshot.line_end(region.close_line(snapshot)).unwrap_or(after_close),
        };
        start..end
    }

    /// Returns the hidden text of the collapsed region containing `offset`, if any.
    pub fn collapsed_range_containing(&self, offset: ByteOffset, snapshot: &TextSnapshot) -> Option<Range<ByteOffset>> {
        // A statement or a preprocessor block hides its closing line to the line's end, so a region that closes earlier on the line counts too.
        let line_start = snapshot.line_start(snapshot.line_of(offset)).unwrap_or_default();
        self.regions
            .collapsed_reaching(line_start..offset)
            .map(|region| Self::collapsed_range(&region, snapshot))
            .filter(|range| range.start < offset && offset < range.end)
            .max_by_key(|range| range.end.get().saturating_sub(range.start.get()))
    }

    /// Returns the collapsed regions whose header line is above `line` and whose closing line is not: those that hide it.
    pub(crate) fn collapsed_regions_hiding(&self, line: LineIndex, snapshot: &TextSnapshot) -> impl Iterator<Item = StructureRegion> {
        let range = snapshot.line_start(line).unwrap_or_default()..snapshot.line_end(line).unwrap_or_default();
        self.regions.collapsed_reaching(range).filter(move |region| region.hidden_lines(snapshot).contains(&line))
    }

    /// Replaces the regions with `regions`, found in `snapshot`, keeping the collapsed regions that still exist.
    pub(crate) fn set_regions(&mut self, regions: Vec<StructureRegion>, snapshot: &TextSnapshot) {
        self.set_region_index(RegionIndex::new(regions, snapshot), snapshot);
    }

    /// Replaces the regions with `regions`, an index of `snapshot`, keeping the collapsed regions that still exist.
    pub(crate) fn set_region_index(&mut self, mut regions: RegionIndex, snapshot: &TextSnapshot) {
        regions.collapse_as_in(&self.regions);
        self.regions = regions;
        self.rebuild(snapshot);
    }

    /// Collapses the regions that start where a region is collapsed in `other`, the regions of a text that `snapshot` takes the place of, and expands all
    /// others. While no regions of `snapshot` are known, the collapsed regions of `other` that are valid in it stand in for them.
    pub(crate) fn collapse_as_in(&mut self, other: &RegionIndex, snapshot: &TextSnapshot) {
        if self.regions.is_empty() {
            let mut stand_ins = RegionIndex::new(other.collapsed().collect(), snapshot);
            stand_ins.set_all_collapsed(true);
            self.regions = stand_ins;
        } else {
            self.regions.collapse_as_in(other);
        }
        self.rebuild(snapshot);
    }

    /// Replaces the hints with `hints`, found in `snapshot`, keeping the counts of the declarations that still exist.
    pub(crate) fn set_reference_hints(&mut self, mut hints: ReferenceHints, snapshot: &TextSnapshot) {
        hints.keep_counts_of(&self.hints);
        self.hints = hints;
        self.rebuild(snapshot);
    }

    /// Takes over the hints and the gap of `other`, whose text at `version` became that of `buffer`.
    pub(crate) fn take_reference_hints(&mut self, other: &Self, version: TextVersion, buffer: &TextBuffer) {
        self.hints = other.hints.clone();
        self.are_hints_shown = other.are_hints_shown;
        self.hints.map_forward(buffer, version);
        self.gap = other.gap;
        self.is_gap_hidden = other.is_gap_hidden;
        self.map_gap_forward(buffer, version);
        self.compared = other.compared.as_ref().and_then(|compared| compared.mapped(buffer));
        self.rooms = other.rooms.clone();
        self.rebuild(&buffer.snapshot());
    }

    /// Puts `rooms` above the lines of `snapshot`, in place of those that were there.
    pub(crate) fn set_rooms(&mut self, rooms: RowRooms, snapshot: &TextSnapshot) {
        self.rooms = rooms;
        self.rebuild(snapshot);
    }

    /// Takes the rooms over from `other`, whose text became `snapshot` by the edits that left the ranges `edited` there.
    pub(crate) fn take_rooms(&mut self, other: &Self, edited: &[Range<ByteOffset>], snapshot: &TextSnapshot) {
        if !other.rooms.is_empty() || !self.rooms.is_empty() {
            self.set_rooms(other.rooms_after(edited, snapshot), snapshot);
        }
    }

    /// Returns the rooms for `snapshot`, which this text became by the edits that left the ranges `edited` there.
    fn rooms_after(&self, edited: &[Range<ByteOffset>], snapshot: &TextSnapshot) -> RowRooms {
        let first = edited.first().map_or_else(LineIndex::default, |range| snapshot.line_of(range.start));
        self.rooms.moved(first, self.display.line_count(), snapshot.line_count())
    }

    /// Returns the gap between the rows: the line it stands below and how many heights of a row it takes.
    pub fn gap(&self, snapshot: &TextSnapshot) -> Option<(LineIndex, usize)> {
        self.gap.map(|(line_start, rows)| (snapshot.line_of(line_start), rows))
    }

    /// Puts a gap of some heights of a row below a line of `snapshot`, in place of the one that was there, or takes the gap away. It stays below that line
    /// when text is edited above it.
    pub(crate) fn set_gap(&mut self, gap: Option<(LineIndex, usize)>, snapshot: &TextSnapshot) {
        self.gap = gap.map(|(line, rows)| (snapshot.line_start(line).unwrap_or_else(|| snapshot.length()), rows));
        self.rebuild(snapshot);
    }

    /// Shows the rows of `snapshot` without the gap, or with it again. It keeps its line and its height, and nothing else is worked out anew.
    pub(crate) fn set_gap_hidden(&mut self, is_hidden: bool, snapshot: &TextSnapshot) {
        if self.is_gap_hidden != is_hidden {
            self.is_gap_hidden = is_hidden;
            self.place_gap(snapshot);
        }
    }

    /// Returns whether the rows are shown without the gap.
    pub(crate) const fn is_gap_hidden(&self) -> bool {
        self.is_gap_hidden
    }

    /// Gives the rows of `snapshot` the gap, unless there is none or it is hidden.
    fn place_gap(&mut self, snapshot: &TextSnapshot) {
        let gap = self.gap.filter(|_| !self.is_gap_hidden);
        let (line, rows) = gap.map_or_default(|(line_start, rows)| (snapshot.line_of(line_start.min(snapshot.length())), rows));
        self.display = mem::take(&mut self.display).with_gap(line, rows);
    }

    /// Places the rows of `snapshot` beside those of a text that it is compared with, or by themselves again.
    pub(crate) fn set_compared_rows(&mut self, compared: Option<ComparedRows>, snapshot: &TextSnapshot) {
        self.compared = compared;
        self.rebuild(snapshot);
    }

    /// Returns whether the rows are placed beside those of a compared text.
    pub(crate) const fn has_compared_rows(&self) -> bool {
        self.compared.is_some()
    }

    /// Shows the lines that the summary of a comparison folds around `line`. Returns whether it was one of them.
    pub(crate) fn show_folded_lines(&mut self, line: LineIndex, snapshot: &TextSnapshot) -> bool {
        let Some(shown) = self.compared.as_ref().and_then(|compared| compared.with_shown_line(line)) else { return false };
        self.set_compared_rows(Some(shown), snapshot);
        true
    }

    /// Returns the text that one row stands for in the summary of a comparison and in which `offset` is, from the start of its first line to that of the line
    /// below it.
    pub(crate) fn folded_range_containing(&self, offset: ByteOffset, snapshot: &TextSnapshot) -> Option<Range<ByteOffset>> {
        let folded = self.display.folded_at(snapshot.line_of(offset))?;
        let below = LineIndex::new(folded.first.get().saturating_add(folded.count));
        Some(snapshot.line_start(folded.first)?..snapshot.line_start(below).unwrap_or_else(|| snapshot.length()))
    }

    /// Takes the places of the rows beside a compared text over from `other`, for the text of `buffer`, which knows how that of `other` became it. When it
    /// does not know, the rows stand by themselves until the texts are compared anew.
    pub(crate) fn take_compared_rows(&mut self, other: &Self, buffer: &TextBuffer) {
        if other.compared.is_some() || self.compared.is_some() {
            self.set_compared_rows(other.compared.as_ref().and_then(|compared| compared.mapped(buffer)), &buffer.snapshot());
        }
    }

    /// Moves the gap from version `from` to the buffer's current version. Text put in at the start of its line goes before the line.
    fn map_gap_forward(&mut self, buffer: &TextBuffer, from: TextVersion) {
        if let Some((line_start, _)) = self.gap.as_mut() {
            let snapshot = buffer.snapshot();
            let moved = buffer.map_offset(*line_start, from, Bias::Right).unwrap_or(*line_start).min(snapshot.length());
            *line_start = snapshot.line_start(snapshot.line_of(moved)).unwrap_or(moved);
        }
    }

    /// Notes that the declaration with the name at `name` was counted, as [`ReferenceHints::set_count`] does.
    pub(crate) fn set_reference_count(&mut self, name: ByteOffset, count: Option<ReferenceCount>, counted_at: u64) {
        self.hints.set_count(name, count, counted_at);
    }

    /// Takes over all uses of the declaration with the name at `name`, as [`ReferenceHints::complete_count`] does, and returns whether that changed its hint.
    pub(crate) fn complete_reference_count(&mut self, name: ByteOffset, count: u32) -> bool {
        self.hints.complete_count(name, count)
    }

    /// Notes the callers of the declaration with the name at `name`, as [`ReferenceHints::set_callers`] does.
    pub(crate) fn set_hint_callers(&mut self, name: ByteOffset, callers: Option<Arc<[CallingMethod]>>, found_at: u64) {
        self.hints.set_callers(name, callers, found_at);
    }

    /// Shows the hints above the rows of `snapshot`.
    pub(crate) fn show_reference_hints(&mut self, snapshot: &TextSnapshot) {
        self.are_hints_shown = true;
        self.rebuild(snapshot);
    }

    /// Hides the hints above the rows of `snapshot`.
    pub(crate) fn hide_reference_hints(&mut self, snapshot: &TextSnapshot) {
        self.are_hints_shown = false;
        self.rebuild(snapshot);
    }

    /// Collapses the regions of `snapshot` with `headers`, if no region with the same header hides text for which `may_hide` does not hold, and expands all
    /// others. Returns whether there is a region for every header; when there is none for one, nothing is worked out to its end.
    pub(crate) fn collapse_only(
        &mut self,
        headers: impl IntoIterator<Item = ByteOffset>,
        may_hide: impl Fn(&Range<ByteOffset>) -> bool,
        snapshot: &TextSnapshot,
    ) -> bool {
        if self.regions.has_collapsed() {
            self.regions.set_all_collapsed(false);
        }
        for header in headers {
            let mut is_known = false;
            let may_collapse = {
                let mut regions = self.regions.with_header_in(header..ByteOffset::new(header.get().saturating_add(1)));
                regions.all(|region| {
                    is_known = true;
                    !region.is_collapsible() || may_hide(&Self::collapsed_range(&region, snapshot))
                })
            };
            if !is_known {
                return false;
            }
            if may_collapse {
                self.regions.set_collapsed(header, true);
            }
        }
        self.rebuild(snapshot);
        true
    }

    /// Moves the regions from version `from` to the buffer's current version, as [`Self::map_forward`] does, but leaves collapsed regions collapsed that an
    /// edit reached into.
    pub(crate) fn map_forward_collapsed(&mut self, buffer: &TextBuffer, from: TextVersion, edited: &[Range<ByteOffset>]) {
        self.regions.map_forward(buffer, from, edited);
        self.hints.map_forward(buffer, from);
        self.map_gap_forward(buffer, from);
        self.compared = self.compared.take().and_then(|compared| compared.mapped(buffer));
        self.rooms = self.rooms_after(edited, &buffer.snapshot());
        self.rebuild(&buffer.snapshot());
    }

    /// Moves the regions from version `from` to the buffer's current version, dropping regions the edits broke and
    /// expanding collapsed regions an edit reached into. Each offset names the character after it, so text inserted at
    /// an offset goes before it. `edited` holds the ranges the edits left in the current text, in order.
    pub(crate) fn map_forward(&mut self, buffer: &TextBuffer, from: TextVersion, edited: &[Range<ByteOffset>]) {
        let snapshot = buffer.snapshot();
        self.regions.map_forward(buffer, from, edited);
        self.hints.map_forward(buffer, from);
        self.map_gap_forward(buffer, from);
        self.compared = self.compared.take().and_then(|compared| compared.mapped(buffer));
        self.rooms = self.rooms_after(edited, &snapshot);
        if self.regions.has_collapsed() {
            let reached: Vec<ByteOffset> = edited
                .iter()
                .flat_map(|range| {
                    let line_start = snapshot.line_start(snapshot.line_of(range.start)).unwrap_or_default();
                    self.regions.collapsed_reaching(line_start..range.end).filter(|region| {
                        let hidden = Self::collapsed_range(region, &snapshot);
                        range.start < hidden.end && hidden.start < range.end
                    })
                })
                .map(|region| region.header)
                .collect();
            for header in reached {
                self.regions.set_collapsed(header, false);
            }
        }
        self.rebuild(&snapshot);
    }

    /// Collapses or expands the region whose glyph is on `line`. Returns whether there is one.
    pub(crate) fn toggle_at_header(&mut self, line: LineIndex, snapshot: &TextSnapshot) -> bool {
        let Some(region) = self.region_at_header(line, snapshot) else { return false };
        self.toggle(region.header, snapshot);
        true
    }

    /// Collapses or expands the innermost region containing `line`. Returns whether there is one.
    pub(crate) fn toggle_innermost(&mut self, line: LineIndex, snapshot: &TextSnapshot) -> bool {
        let Some(region) = self.innermost_at(line, snapshot) else { return false };
        self.toggle(region.header, snapshot);
        true
    }

    /// Expands every region when any is collapsed, and otherwise collapses them all (EDITOR-074).
    pub(crate) fn toggle_all(&mut self, snapshot: &TextSnapshot) {
        self.regions.set_all_collapsed(!self.regions.has_collapsed());
        self.rebuild(snapshot);
    }

    /// Expands every region.
    pub(crate) fn expand_all(&mut self, snapshot: &TextSnapshot) {
        self.regions.set_all_collapsed(false);
        self.rebuild(snapshot);
    }

    /// Rebuilds the display map for `snapshot`.
    pub(crate) fn rebuild(&mut self, snapshot: &TextSnapshot) {
        // In a compared text nothing is hidden (COMPARE-038).
        let hidden = self.compared.is_none().then(|| self.regions.hidden_lines(snapshot));
        let display = DisplayMap::new(snapshot.line_count(), hidden.into_iter().flatten());
        let display = self.compared.iter().cloned().fold(display, DisplayMap::with_compared_rows);
        let hints = if self.are_hints_shown { self.hints.all() } else { &[] };
        self.display = display.with_hints(hints.iter().map(|hint: &ReferenceHint| hint.line)).with_rooms(self.rooms.clone());
        self.place_gap(snapshot);
    }

    /// Collapses the region with `header` when it is expanded, and expands it otherwise.
    fn toggle(&mut self, header: ByteOffset, snapshot: &TextSnapshot) {
        self.regions.set_collapsed(header, !self.regions.is_collapsed(header));
        self.rebuild(snapshot);
    }
}

#[cfg(test)]
#[path = "../tests/unit/outlining.rs"]
mod tests;
