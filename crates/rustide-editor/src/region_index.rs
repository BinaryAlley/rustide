//! The [`RegionIndex`] type.

use std::{
    collections::HashSet,
    ops::{Range, RangeInclusive},
    sync::Arc,
};

use rustide_text::{Bias, ByteOffset, LineIndex, TextBuffer, TextSnapshot, TextVersion};

use crate::StructureRegion;

/// How many regions a chunk holds at most. Larger chunks make an edit inside one dearer, smaller ones make every lookup pass more of them.
const CHUNK_SIZE: usize = 64;

/// The regions of a text, and which of them are collapsed, ordered by their headers.
///
/// Asking which regions reach some text, or start on a line, costs time for the regions found and a short step per chunk of them, and an edit changes only the
/// regions around it, so a frame, a caret movement and a typed character cost about the same in a document with 40,000 regions as in one with 40 (AGENTS.md
/// rule 24). Building the index reads the text around every region, so it belongs on a background thread.
///
/// The regions are kept in chunks whose offsets and lines count from the chunk's start: an edit before a chunk moves the whole chunk by changing that start.
#[derive(Debug, Clone, Default)]
pub struct RegionIndex {
    /// The regions, in order, in chunks that are never empty.
    chunks: Vec<RegionChunk>,
    /// The version of the text the regions are in.
    version: TextVersion,
}

impl RegionIndex {
    /// Creates the index of `regions`, found in `snapshot`, all expanded. Regions that are not valid there are left out, and so is a region that repeats the
    /// one before it.
    pub fn new(mut regions: Vec<StructureRegion>, snapshot: &TextSnapshot) -> Self {
        regions.retain(|region| region.is_valid_in(snapshot));
        regions.sort_by_key(|region| region.header);
        regions.dedup();
        let chunks = regions.chunks(CHUNK_SIZE).filter_map(|chunk| RegionChunk::new(chunk.iter().map(|region| (*region, false)).collect(), snapshot)).collect();
        Self { chunks, version: snapshot.version() }
    }

    /// Returns the version of the text the regions are in.
    pub const fn version(&self) -> TextVersion {
        self.version
    }

    /// Returns the index for the same text at `version`.
    #[must_use]
    pub fn at_version(self, version: TextVersion) -> Self {
        Self { version, ..self }
    }

    /// Returns the index with the collapsible regions collapsed that have one of `headers`, and the others expanded.
    #[must_use]
    pub fn with_collapsed(mut self, headers: &HashSet<ByteOffset>) -> Self {
        for chunk in &mut self.chunks {
            let start = chunk.start;
            chunk.collapse_where(|region, _| headers.contains(&absolute(start, region.header)));
        }
        self
    }

    /// Returns the number of regions.
    pub fn len(&self) -> usize {
        self.chunks.iter().map(|chunk| chunk.regions.len()).sum()
    }

    /// Returns whether there are no regions.
    pub fn is_empty(&self) -> bool {
        self.chunks.is_empty()
    }

    /// Returns every region, ordered by its header.
    pub fn iter(&self) -> impl Iterator<Item = StructureRegion> + '_ {
        self.chunks.iter().flat_map(|chunk| chunk.regions.iter().map(|indexed| chunk.region(indexed)))
    }

    /// Returns the regions that begin at or before the end of `range` and close at or after its start, ordered by their headers.
    pub fn reaching(&self, range: Range<ByteOffset>) -> impl Iterator<Item = StructureRegion> + '_ {
        self.indexed_reaching(range).map(|(region, _)| region)
    }

    /// Returns the regions of [`Self::reaching`] that are collapsed.
    pub(crate) fn collapsed_reaching(&self, range: Range<ByteOffset>) -> impl Iterator<Item = StructureRegion> + '_ {
        self.indexed_reaching(range).filter(|(_, is_collapsed)| *is_collapsed).map(|(region, _)| region)
    }

    /// Returns the regions whose headers are in `range`.
    pub(crate) fn with_header_in(&self, range: Range<ByteOffset>) -> impl Iterator<Item = StructureRegion> + '_ {
        let first = self.chunks.partition_point(|chunk| chunk.absolute(chunk.last_header) < range.start);
        let end = range.end;
        self.chunks
            .iter()
            .skip(first)
            .take_while(move |chunk| chunk.first_header() < end)
            .flat_map(|chunk| chunk.regions.iter().map(|indexed| chunk.region(indexed)))
            .filter(move |region| range.contains(&region.header))
    }

    /// Returns the regions that are collapsed, ordered by their headers.
    pub(crate) fn collapsed(&self) -> impl Iterator<Item = StructureRegion> {
        let chunks = self.chunks.iter().filter(|chunk| chunk.has_collapsed);
        chunks.flat_map(|chunk| chunk.regions.iter().filter(|indexed| indexed.is_collapsed).map(|indexed| chunk.region(indexed)))
    }

    /// Returns whether any region is collapsed.
    pub(crate) fn has_collapsed(&self) -> bool {
        self.chunks.iter().any(|chunk| chunk.has_collapsed)
    }

    /// Returns whether the collapsible regions with `header` are collapsed: regions with the same header collapse together, as they share one glyph.
    pub fn is_collapsed(&self, header: ByteOffset) -> bool {
        let first = self.chunks.partition_point(|chunk| chunk.absolute(chunk.last_header) < header);
        let mut chunks = self.chunks.iter().skip(first).take_while(|chunk| chunk.first_header() <= header);
        chunks.any(|chunk| chunk.has_collapsed && chunk.regions.iter().any(|indexed| indexed.is_collapsed && chunk.absolute(indexed.region.header) == header))
    }

    /// Returns the lines the collapsed regions hide in `snapshot`, the text the regions are in.
    pub(crate) fn hidden_lines(&self, snapshot: &TextSnapshot) -> impl Iterator<Item = RangeInclusive<LineIndex>> {
        self.chunks.iter().filter(|chunk| chunk.has_collapsed).flat_map(|chunk| {
            let first_line = snapshot.line_of(chunk.start).get();
            chunk.regions.iter().filter(|indexed| indexed.is_collapsed).map(move |indexed| {
                let line = |from_start: usize| LineIndex::new(first_line.saturating_add(from_start));
                line(indexed.header_line.saturating_add(1))..=line(indexed.close_line)
            })
        })
    }

    /// Collapses the collapsible regions with `header`, or expands them, as `should_collapse` says.
    pub(crate) fn set_collapsed(&mut self, header: ByteOffset, should_collapse: bool) {
        let first = self.chunks.partition_point(|chunk| chunk.absolute(chunk.last_header) < header);
        for chunk in self.chunks.iter_mut().skip(first).take_while(|chunk| chunk.first_header() <= header) {
            let start = chunk.start;
            chunk.collapse_where(|indexed, was_collapsed| if absolute(start, indexed.header) == header { should_collapse } else { was_collapsed });
        }
    }

    /// Collapses every collapsible region, or expands them all, as `should_collapse` says.
    pub(crate) fn set_all_collapsed(&mut self, should_collapse: bool) {
        for chunk in &mut self.chunks {
            chunk.collapse_where(|_, _| should_collapse);
        }
    }

    /// Collapses the collapsible regions that start at the header of a region collapsed in `other`, an index of the same text, and expands the others.
    pub(crate) fn collapse_as_in(&mut self, other: &Self) {
        let mut headers = other.collapsed().map(|region| region.header).peekable();
        for chunk in &mut self.chunks {
            let start = chunk.start;
            chunk.collapse_where(|region, _| {
                let header = absolute(start, region.header);
                while headers.next_if(|collapsed_header| *collapsed_header < header).is_some() {}
                headers.peek() == Some(&header)
            });
        }
    }

    /// Moves the regions from version `from` to `buffer`'s current version. Each offset names the character after it, so text inserted at an offset goes
    /// before it. `edited` holds the ranges the edits left in the current text, in order; a region one of them touched goes when the edit broke it.
    pub(crate) fn map_forward(&mut self, buffer: &TextBuffer, from: TextVersion, edited: &[Range<ByteOffset>]) {
        let snapshot = buffer.snapshot();
        let map = |offset: ByteOffset| buffer.map_offset(offset, from, Bias::Right).unwrap_or(offset);
        let is_edited = |range: RangeInclusive<ByteOffset>| {
            let first = edited.partition_point(|edit| edit.end < *range.start());
            edited.get(first).is_some_and(|edit| edit.start <= *range.end())
        };
        let mut collapsed_headers = Vec::new();
        for chunk in &mut self.chunks {
            let start = map(chunk.start);
            if !is_edited(start..=map(chunk.absolute(chunk.last_close))) {
                chunk.start = start;
                continue;
            }
            let mut regions: Vec<(StructureRegion, bool)> =
                chunk.regions.iter().filter_map(|indexed| Some((chunk.region(indexed).mapped(|offset| Some(map(offset)))?, indexed.is_collapsed))).collect();
            collapsed_headers.extend(regions.iter().filter(|(_, is_collapsed)| *is_collapsed).map(|(region, _)| region.header));
            regions.retain(|(region, _)| !is_edited(region.header..=region.close) || region.is_valid_in(&snapshot));
            regions.dedup_by_key(|(region, _)| *region);
            *chunk = RegionChunk::new(regions, &snapshot).unwrap_or_default();
        }
        // An edit can make two regions one, such as by deleting one of two nested pairs of braces.
        let mut previous = None;
        for chunk in self.chunks.iter_mut().filter(|chunk| !chunk.regions.is_empty()) {
            if previous.is_some() && chunk.regions.first().map(|indexed| chunk.region(indexed)) == previous {
                chunk.regions = chunk.regions.iter().skip(1).copied().collect();
            }
            previous = chunk.regions.last().map(|indexed| chunk.region(indexed)).or(previous);
        }
        self.chunks.retain(|chunk| !chunk.regions.is_empty());
        self.version = snapshot.version();
        // An edit can bring two headers together, and regions that share a header collapse together, also when the edit broke the collapsed one of them.
        for header in collapsed_headers {
            self.set_collapsed(header, true);
        }
    }

    /// Returns the regions of [`Self::reaching`], each with whether it is collapsed.
    fn indexed_reaching(&self, range: Range<ByteOffset>) -> impl Iterator<Item = (StructureRegion, bool)> + '_ {
        let Range { start, end } = range;
        self.chunks
            .iter()
            .filter(move |chunk| chunk.start <= end && chunk.absolute(chunk.last_close) >= start)
            .flat_map(|chunk| chunk.regions.iter().map(|indexed| (chunk.region(indexed), indexed.is_collapsed)))
            .filter(move |(region, _)| region.start <= end && region.close >= start)
    }
}

/// Regions that follow each other, with their offsets counted from one place and their lines from its line.
#[derive(Debug, Clone, Default)]
struct RegionChunk {
    /// Where the first construct of the chunk begins, which everything else in it counts from.
    start: ByteOffset,
    /// The header of the last region, from the chunk's start.
    last_header: ByteOffset,
    /// Where the last of the regions closes, from the chunk's start.
    last_close: ByteOffset,
    /// Whether any of the regions is collapsed.
    has_collapsed: bool,
    /// The regions, ordered by their headers. Copies of the index share them until one of them changes.
    regions: Arc<[IndexedRegion]>,
}

impl RegionChunk {
    /// Creates the chunk of `regions`, regions of `snapshot` ordered by their headers, each with whether it is collapsed; `None` when there are none.
    fn new(regions: Vec<(StructureRegion, bool)>, snapshot: &TextSnapshot) -> Option<Self> {
        let start = regions.iter().map(|(region, _)| region.start).min()?;
        let first_line = snapshot.line_of(start).get();
        let relative = |offset: ByteOffset| ByteOffset::new(offset.get().saturating_sub(start.get()));
        Some(Self {
            start,
            last_header: relative(regions.last()?.0.header),
            last_close: relative(regions.iter().map(|(region, _)| region.close).max()?),
            has_collapsed: regions.iter().any(|(_, is_collapsed)| *is_collapsed),
            regions: regions
                .into_iter()
                .filter_map(|(region, is_collapsed)| {
                    Some(IndexedRegion {
                        region: region.mapped(|offset| Some(relative(offset)))?,
                        header_line: region.header_line(snapshot).get().saturating_sub(first_line),
                        close_line: region.close_line(snapshot).get().saturating_sub(first_line),
                        is_collapsed,
                    })
                })
                .collect(),
        })
    }

    /// Returns where `offset`, counted from the chunk's start, is in the text.
    const fn absolute(&self, offset: ByteOffset) -> ByteOffset {
        absolute(self.start, offset)
    }

    /// Returns `indexed`, a region of the chunk, with its offsets in the text.
    fn region(&self, indexed: &IndexedRegion) -> StructureRegion {
        let IndexedRegion { region, .. } = indexed;
        StructureRegion {
            header: self.absolute(region.header),
            start: self.absolute(region.start),
            open: self.absolute(region.open),
            close: self.absolute(region.close),
            kind: region.kind,
        }
    }

    /// Returns the header of the chunk's first region.
    fn first_header(&self) -> ByteOffset {
        self.regions.first().map_or(self.start, |indexed| self.absolute(indexed.region.header))
    }

    /// Collapses the collapsible regions for which `should_collapse`, given the region with its offsets from the chunk's start and whether it was collapsed,
    /// returns `true`, and expands the others.
    fn collapse_where(&mut self, mut should_collapse: impl FnMut(&StructureRegion, bool) -> bool) {
        for indexed in Arc::make_mut(&mut self.regions).iter_mut().filter(|indexed| indexed.region.is_collapsible()) {
            indexed.is_collapsed = should_collapse(&indexed.region, indexed.is_collapsed);
        }
        self.has_collapsed = self.regions.iter().any(|indexed| indexed.is_collapsed);
    }
}

/// A region in a chunk.
#[derive(Debug, Clone, Copy)]
struct IndexedRegion {
    /// The region, with its offsets counted from the chunk's start.
    region: StructureRegion,
    /// Its header line, counted from the line of the chunk's start.
    header_line: usize,
    /// The line it closes on, counted from the line of the chunk's start.
    close_line: usize,
    /// Whether it is collapsed.
    is_collapsed: bool,
}

/// Returns where `offset`, counted from `start`, is in the text.
const fn absolute(start: ByteOffset, offset: ByteOffset) -> ByteOffset {
    ByteOffset::new(start.get().saturating_add(offset.get()))
}

#[cfg(test)]
#[path = "../tests/unit/region_index.rs"]
mod tests;
