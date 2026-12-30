//! The [`NamedRegion`] type.

use std::{borrow::Cow, collections::HashMap};

use rustide_text::{ByteOffset, TextSnapshot};

use crate::{RegionIndex, RegionName, RegionPlace, StructureKind, StructureRegion, region_name::counted_part};

/// What begins a block that the user can name.
const REGION_DIRECTIVE: &str = "#region";

/// A `#region` block of a text (EDITOR-089).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedRegion {
    /// The start of its first line, by which outlining knows it.
    pub header: ByteOffset,
    /// What it is recognized by in a later text of the file.
    pub place: RegionPlace,
}

/// The `#region` blocks directly inside of a block, or of the whole text, while the text is gone through.
struct OpenRegion {
    /// Where the block closes.
    close: ByteOffset,
    /// The names of the block and of those around it.
    names: Vec<RegionName>,
    /// How many blocks inside of it have each name.
    counts: HashMap<String, u32>,
}

impl NamedRegion {
    /// Returns the `#region` blocks among `regions`, the regions of `snapshot`, in the order of the text. One that is too deep inside of others to be told
    /// apart is left out (EDITOR-152). This costs time for the preprocessor blocks and not for the text.
    pub fn all_in(regions: &RegionIndex, snapshot: &TextSnapshot) -> Vec<Self> {
        let mut found = Vec::new();
        let mut text = OpenRegion { close: snapshot.length(), names: Vec::new(), counts: HashMap::new() };
        let mut open: Vec<OpenRegion> = Vec::new();
        for region in regions.iter().filter(|region| region.kind == StructureKind::Directive) {
            let line = first_line(&region, snapshot);
            let Some(name) = region_directive_name(&line) else { continue };
            while open.pop_if(|around| around.close < region.open).is_some() {}
            let around = open.last_mut().unwrap_or(&mut text);
            let count = around.counts.entry(counted_part(name).to_owned()).or_default();
            *count = count.saturating_add(1);
            let names: Vec<RegionName> = around.names.iter().cloned().chain([RegionName::new(name, *count)]).collect();
            // What is inside of a block that is too deep is too deep as well, so nothing needs to be known about it.
            let Some(place) = RegionPlace::try_new(names.clone()) else { continue };
            found.push(Self { header: region.header, place });
            open.push(OpenRegion { close: region.close, names, counts: HashMap::new() });
        }
        found
    }

    /// Returns the `#region` block that begins at `header` among `regions`, the regions of `snapshot`, as [`Self::all_in`] has it, or `None` when none does.
    /// This only looks at the blocks before it that are directly inside of those around it.
    pub fn at(header: ByteOffset, regions: &RegionIndex, snapshot: &TextSnapshot) -> Option<Self> {
        let line_of = |region: &StructureRegion| {
            let line = (region.kind == StructureKind::Directive).then(|| first_line(region, snapshot))?;
            region_directive_name(&line).is_some().then_some(line)
        };
        let mut names = Vec::new();
        // Where the blocks begin that are inside of the last block that was passed.
        let mut inside = ByteOffset::default();
        let mut innermost = None;
        for region in regions.reaching(header..header).filter(|region| region.close > header) {
            let Some(line) = line_of(&region) else { continue };
            let name = region_directive_name(&line)?;
            let mut number: u32 = 1;
            let mut before: Option<StructureRegion> = None;
            for other in regions.with_header_in(inside..region.header) {
                if before.as_ref().is_some_and(|passed| other.open <= passed.close) {
                    continue;
                }
                let Some(other_line) = line_of(&other) else { continue };
                if region_directive_name(&other_line).map(counted_part) == Some(counted_part(name)) {
                    number = number.saturating_add(1);
                }
                before = Some(other);
            }
            names.push(RegionName::new(name, number));
            inside = ByteOffset::new(region.header.get().saturating_add(1));
            innermost = Some(region.header);
        }
        (innermost == Some(header)).then(|| RegionPlace::try_new(names))?.map(|place| Self { header, place })
    }
}

/// Returns the line that `region`, one of `snapshot`, begins on. Finding a line in a long text takes a while, which adds up for many regions, so the text is
/// taken from where the region begins, as long as it is sure where the line ends.
fn first_line<'text>(region: &StructureRegion, snapshot: &'text TextSnapshot) -> Cow<'text, str> {
    let from_header = snapshot.chunk_at(region.header).and_then(|(chunk, start)| {
        let rest = chunk.get(region.header.get().checked_sub(start.get())?..)?;
        rest.split_once(['\r', '\n']).map(|(line, _)| line)
    });
    match from_header {
        // Other characters can end a line as well.
        Some(line) if line.is_ascii() => Cow::Borrowed(line),
        Some(_) | None => snapshot.line_text(region.header_line(snapshot)).unwrap_or_default(),
    }
}

/// Returns the name behind `#region` on `line`, without the white space around it and empty when there is none, or `None` when the line does not begin such a
/// block.
pub fn region_directive_name(line: &str) -> Option<&str> {
    line.trim_start().strip_prefix(REGION_DIRECTIVE).map(str::trim)
}

/// Returns whether `snapshot` can have a `#region` block, which is much quicker than finding its regions. Comments and strings count too.
pub fn may_have_named_regions(snapshot: &TextSnapshot) -> bool {
    // The end of what was passed, for a directive that lies across the pieces that the text is stored in.
    let mut passed = String::new();
    for chunk in snapshot.chunks() {
        passed.extend(chunk.chars().take(REGION_DIRECTIVE.len()));
        if chunk.contains(REGION_DIRECTIVE) || passed.contains(REGION_DIRECTIVE) {
            return true;
        }
        let end = if chunk.len() < REGION_DIRECTIVE.len() { passed.as_str() } else { chunk };
        let start = end.char_indices().rev().nth(REGION_DIRECTIVE.len()).map_or(0, |(index, _)| index);
        passed = end.get(start..).unwrap_or_default().to_owned();
    }
    false
}

#[cfg(test)]
#[path = "../tests/unit/named_region.rs"]
mod tests;
