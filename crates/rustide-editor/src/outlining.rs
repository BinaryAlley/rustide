//! The [`Outlining`] type.

use std::ops::Range;

use rustide_text::{Bias, ByteOffset, LineIndex, TextBuffer, TextSnapshot, TextVersion};

use crate::{DisplayMap, StructureKind, StructureRegion};

/// The collapsible regions of a document, which of them are collapsed, and the rows that leaves.
#[derive(Debug, Clone, Default)]
pub struct Outlining {
    /// The regions, ordered by where they open, valid for the buffer's current version.
    regions: Vec<StructureRegion>,
    /// The headers of the collapsed regions.
    collapsed: Vec<ByteOffset>,
    /// The rows shown.
    display: DisplayMap,
}

impl Outlining {
    /// Returns the regions, collapsible or not, ordered by where they open.
    pub fn regions(&self) -> &[StructureRegion] {
        &self.regions
    }

    /// Returns which lines show as which rows.
    pub const fn display_map(&self) -> &DisplayMap {
        &self.display
    }

    /// Returns whether `region` is collapsed.
    pub fn is_collapsed(&self, region: &StructureRegion) -> bool {
        region.is_collapsible() && self.collapsed.contains(&region.header)
    }

    /// Returns the region whose glyph is on `line`: the largest one with its header there.
    pub fn region_at_header(&self, line: LineIndex, snapshot: &TextSnapshot) -> Option<StructureRegion> {
        self.regions.iter().filter(|region| region.is_collapsible() && region.header_line(snapshot) == line).max_by_key(|region| region.close).copied()
    }

    /// Returns the smallest collapsible region from whose header line through whose closing line `line` lies: the one
    /// Toggle Outlining Expansion collapses or expands.
    pub fn innermost_at(&self, line: LineIndex, snapshot: &TextSnapshot) -> Option<StructureRegion> {
        self.regions
            .iter()
            .filter(|region| region.is_collapsible() && region.header_line(snapshot) <= line && line <= region.close_line(snapshot))
            .min_by_key(|region| region.close.get().saturating_sub(region.header.get()))
            .copied()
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
        self.regions
            .iter()
            .filter(|region| self.is_collapsed(region))
            .map(|region| Self::collapsed_range(region, snapshot))
            .filter(|range| range.start < offset && offset < range.end)
            .max_by_key(|range| range.end.get().saturating_sub(range.start.get()))
    }

    /// Replaces the regions with `regions`, found in `snapshot`, keeping the collapsed regions that still exist.
    pub(crate) fn set_regions(&mut self, regions: Vec<StructureRegion>, snapshot: &TextSnapshot) {
        self.regions = regions;
        self.regions.retain(|region| region.is_valid_in(snapshot));
        self.collapsed.retain(|header| self.regions.iter().any(|region| region.is_collapsible() && region.header == *header));
        self.rebuild(snapshot);
    }

    /// Moves the regions and collapsed headers from version `from` to the buffer's current version, dropping regions
    /// the edits broke and expanding collapsed regions an edit reached into. Each offset names the character after it,
    /// so text inserted at an offset goes before it. `edited` holds the ranges the edits left in the current text, in
    /// order.
    pub(crate) fn map_forward(&mut self, buffer: &TextBuffer, from: TextVersion, edited: &[Range<ByteOffset>]) {
        let snapshot = buffer.snapshot();
        let map = |offset: ByteOffset| buffer.map_offset(offset, from, Bias::Right).unwrap_or(offset);
        let mut regions: Vec<StructureRegion> = self.regions.iter().filter_map(|region| region.mapped(|offset| Some(map(offset)))).collect();
        // A region no edit reached keeps its delimiters and its lines, so only the regions an edit touched are checked,
        // which keeps typing fast in a file with many regions.
        let is_touched = |region: &StructureRegion| {
            let first = edited.partition_point(|range| range.end < region.header);
            edited.get(first).is_some_and(|range| range.start <= region.close)
        };
        regions.retain(|region| !is_touched(region) || region.is_valid_in(&snapshot));
        regions.dedup();
        let collapsed: Vec<ByteOffset> = self.collapsed.iter().map(|header| map(*header)).collect();
        self.regions = regions;
        self.collapsed = collapsed;
        let reached: Vec<ByteOffset> = self
            .regions
            .iter()
            .filter(|region| self.is_collapsed(region))
            .filter(|region| {
                let hidden = Self::collapsed_range(region, &snapshot);
                edited.iter().any(|range| range.start < hidden.end && hidden.start < range.end)
            })
            .map(|region| region.header)
            .collect();
        self.collapsed.retain(|header| !reached.contains(header) && self.regions.iter().any(|region| region.is_collapsible() && region.header == *header));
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
        if self.collapsed.is_empty() {
            self.collapsed = self.regions.iter().filter(|region| region.is_collapsible()).map(|region| region.header).collect();
            self.collapsed.dedup();
        } else {
            self.collapsed.clear();
        }
        self.rebuild(snapshot);
    }

    /// Expands every region.
    pub(crate) fn expand_all(&mut self, snapshot: &TextSnapshot) {
        self.collapsed.clear();
        self.rebuild(snapshot);
    }

    /// Rebuilds the display map for `snapshot`.
    pub(crate) fn rebuild(&mut self, snapshot: &TextSnapshot) {
        let hidden = self.regions.iter().filter(|region| self.is_collapsed(region)).map(|region| region.hidden_lines(snapshot));
        self.display = DisplayMap::new(snapshot.line_count(), hidden);
    }

    /// Collapses the region with `header` when it is expanded, and expands it otherwise.
    fn toggle(&mut self, header: ByteOffset, snapshot: &TextSnapshot) {
        if let Some(index) = self.collapsed.iter().position(|collapsed| *collapsed == header) {
            self.collapsed.remove(index);
        } else {
            self.collapsed.push(header);
        }
        self.rebuild(snapshot);
    }
}

#[cfg(test)]
#[path = "../tests/unit/outlining.rs"]
mod tests;
