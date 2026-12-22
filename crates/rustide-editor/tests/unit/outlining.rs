//! Unit tests for [`Outlining`].

use std::ops::Range;

use proptest::{collection, prelude::*, sample::select};
use rustide_text::{Bias, ByteOffset, LineIndex, TextBuffer, TextEdit, TextSnapshot, TextVersion};

use crate::{BraceStructureProvider, DisplayMap, DisplayRow, Outlining, StructureProvider, StructureRegion};

/// The text the tests outline: a class with two methods, and a call whose arguments span lines.
const TEXT: &str = "class A\n{\n    void B()\n    {\n        C(1,\n          2);\n    }\n    void D()\n    {\n    }\n}\n";

/// Returns the outlining of `snapshot` with its regions found.
fn outlined(snapshot: &TextSnapshot) -> Outlining {
    let mut outlining = Outlining::default();
    outlining.set_regions(BraceStructureProvider.regions(snapshot), snapshot);
    outlining
}

#[test]
fn toggle_at_header_when_the_line_has_a_glyph_should_hide_the_region_until_toggled_again() {
    // Arrange
    let buffer = TextBuffer::new(TEXT);
    let snapshot = buffer.snapshot();
    let mut outlining = outlined(&snapshot);

    // Act
    let collapsed = outlining.toggle_at_header(LineIndex::new(2), &snapshot);
    let rows_collapsed = outlining.display_map().row_count();
    let expanded = outlining.toggle_at_header(LineIndex::new(2), &snapshot);

    // Assert
    assert!(collapsed && expanded);
    assert_eq!(rows_collapsed, snapshot.line_count() - 4);
    assert_eq!(outlining.display_map().row_count(), snapshot.line_count());
    assert!(!outlining.toggle_at_header(LineIndex::new(5), &snapshot), "a line where no region starts has no glyph");
}

#[test]
fn toggle_innermost_when_inside_nested_blocks_should_collapse_the_smallest() {
    // Arrange
    let snapshot = TextBuffer::new(TEXT).snapshot();
    let mut outlining = outlined(&snapshot);

    // Act
    let toggled = outlining.toggle_innermost(LineIndex::new(7), &snapshot);

    // Assert
    assert!(toggled);
    let collapsed: Vec<usize> =
        outlining.regions().iter().filter(|region| outlining.is_collapsed(region)).map(|region| region.header_line(&snapshot).get()).collect();
    assert_eq!(collapsed, [7]);
    assert_eq!(outlining.display_map().line_of_row(DisplayRow::new(8)), LineIndex::new(10));
    assert!(!outlining.toggle_innermost(LineIndex::new(20), &snapshot));
}

#[test]
fn toggle_all_when_some_are_collapsed_should_expand_all_and_otherwise_collapse_all() {
    // Arrange
    let snapshot = TextBuffer::new(TEXT).snapshot();
    let mut outlining = outlined(&snapshot);
    let collapsible = outlining.regions().iter().filter(|region| region.is_collapsible()).count();
    outlining.toggle_at_header(LineIndex::new(7), &snapshot);

    // Act
    outlining.toggle_all(&snapshot);
    let after_mixed = outlining.regions().iter().filter(|region| outlining.is_collapsed(region)).count();
    outlining.toggle_all(&snapshot);
    let after_expanded = outlining.regions().iter().filter(|region| outlining.is_collapsed(region)).count();

    // Assert
    assert_eq!(after_mixed, 0);
    assert_eq!(after_expanded, collapsible);
    assert_eq!(outlining.display_map().row_count(), 2, "the class's header and the empty last line");
}

#[test]
fn collapsed_range_containing_when_an_offset_is_hidden_should_give_the_hidden_text() {
    // Arrange
    let snapshot = TextBuffer::new(TEXT).snapshot();
    let mut outlining = outlined(&snapshot);
    outlining.toggle_at_header(LineIndex::new(7), &snapshot);
    let inside = snapshot.line_start(LineIndex::new(8)).expect("line 8 exists");

    // Act
    let hidden = outlining.collapsed_range_containing(inside, &snapshot);

    // Assert
    let header_end = snapshot.line_end(LineIndex::new(7)).expect("line 7 exists");
    let after_close = snapshot.line_end(LineIndex::new(9)).expect("line 9 exists");
    assert_eq!(hidden, Some(header_end..after_close));
    assert_eq!(outlining.collapsed_range_containing(header_end, &snapshot), None, "the end of the header line is visible");
}

#[test]
fn map_forward_when_an_edit_reaches_into_a_collapsed_region_should_expand_it() {
    // Arrange
    let mut buffer = TextBuffer::new(TEXT);
    let snapshot = buffer.snapshot();
    let mut outlining = outlined(&snapshot);
    outlining.toggle_at_header(LineIndex::new(2), &snapshot);
    outlining.toggle_at_header(LineIndex::new(7), &snapshot);
    let from = buffer.version();
    let inside_d = snapshot.line_start(LineIndex::new(9)).expect("line 9 exists");
    let edit = TextEdit::insert(inside_d, "x");
    buffer.apply(&[edit]).expect("the edit applies");

    // Act
    outlining.map_forward(&buffer, from, &[inside_d..ByteOffset::new(inside_d.get() + 1)]);

    // Assert
    let current = buffer.snapshot();
    let collapsed: Vec<usize> =
        outlining.regions().iter().filter(|region| outlining.is_collapsed(region)).map(|region| region.header_line(&current).get()).collect();
    assert_eq!(collapsed, [2]);
}

#[test]
fn map_forward_when_an_edit_removes_a_brace_should_drop_the_region() {
    // Arrange
    let mut buffer = TextBuffer::new(TEXT);
    let snapshot = buffer.snapshot();
    let mut outlining = outlined(&snapshot);
    let before = outlining.regions().len();
    let from = buffer.version();
    let brace = snapshot.line_end(LineIndex::new(9)).expect("line 9 exists");
    let range = ByteOffset::new(brace.get() - 1)..brace;
    buffer.apply(&[TextEdit::delete(range.clone())]).expect("the edit applies");

    // Act
    outlining.map_forward(&buffer, from, &[range]);

    // Assert
    assert_eq!(outlining.regions().len(), before - 1);
    assert!(outlining.regions().iter().all(|region| region.is_valid_in(&buffer.snapshot())));
}

#[test]
fn set_regions_when_a_collapsed_region_still_exists_should_keep_it_collapsed() {
    // Arrange
    let snapshot = TextBuffer::new(TEXT).snapshot();
    let mut outlining = outlined(&snapshot);
    outlining.toggle_at_header(LineIndex::new(2), &snapshot);

    // Act
    outlining.set_regions(BraceStructureProvider.regions(&snapshot), &snapshot);

    // Assert
    assert_eq!(outlining.regions().iter().filter(|region| outlining.is_collapsed(region)).count(), 1);
    assert_eq!(outlining.region_at_header(LineIndex::new(0), &snapshot).map(|region| region.close_line(&snapshot)), Some(LineIndex::new(10)));
}

/// The outlining worked out the plain way, looking at every region for every question, which [`Outlining`] must agree with.
#[derive(Debug, Default)]
struct PlainOutlining {
    /// The regions, ordered by their headers.
    regions: Vec<StructureRegion>,
    /// The headers of the collapsed regions.
    collapsed: Vec<ByteOffset>,
}

impl PlainOutlining {
    /// Returns whether `region` is collapsed.
    fn is_collapsed(&self, region: &StructureRegion) -> bool {
        region.is_collapsible() && self.collapsed.contains(&region.header)
    }

    /// Returns which lines show as which rows.
    fn display_map(&self, snapshot: &TextSnapshot) -> DisplayMap {
        let hidden = self.regions.iter().filter(|region| self.is_collapsed(region)).map(|region| region.hidden_lines(snapshot));
        DisplayMap::new(snapshot.line_count(), hidden)
    }

    /// Returns the largest collapsible region with its header on `line`.
    fn region_at_header(&self, line: LineIndex, snapshot: &TextSnapshot) -> Option<StructureRegion> {
        self.regions.iter().filter(|region| region.is_collapsible() && region.header_line(snapshot) == line).max_by_key(|region| region.close).copied()
    }

    /// Returns the smallest collapsible region around `line`.
    fn innermost_at(&self, line: LineIndex, snapshot: &TextSnapshot) -> Option<StructureRegion> {
        let around = |region: &&StructureRegion| region.is_collapsible() && region.header_line(snapshot) <= line && line <= region.close_line(snapshot);
        self.regions.iter().filter(around).min_by_key(|region| region.close.get() - region.header.get()).copied()
    }

    /// Returns the largest hidden range with `offset` inside it.
    fn collapsed_range_containing(&self, offset: ByteOffset, snapshot: &TextSnapshot) -> Option<Range<ByteOffset>> {
        self.regions
            .iter()
            .filter(|region| self.is_collapsed(region))
            .map(|region| Outlining::collapsed_range(region, snapshot))
            .filter(|range| range.start < offset && offset < range.end)
            .max_by_key(|range| range.end.get() - range.start.get())
    }

    /// Takes new regions, keeping the collapsed ones that still exist.
    fn set_regions(&mut self, regions: Vec<StructureRegion>) {
        self.regions = regions;
        self.keep_collapsed(|_| true);
    }

    /// Moves the regions from version `from` to the buffer's current version.
    fn map_forward(&mut self, buffer: &TextBuffer, from: TextVersion, edited: &[Range<ByteOffset>]) {
        let snapshot = buffer.snapshot();
        let map = |offset: ByteOffset| buffer.map_offset(offset, from, Bias::Right).expect("the version is known");
        self.regions =
            self.regions.iter().filter_map(|region| region.mapped(|offset| Some(map(offset)))).filter(|region| region.is_valid_in(&snapshot)).collect();
        self.regions.dedup();
        self.collapsed = self.collapsed.iter().map(|header| map(*header)).collect();
        let reached: Vec<ByteOffset> = self
            .regions
            .iter()
            .filter(|region| self.is_collapsed(region))
            .filter(|region| {
                let hidden = Outlining::collapsed_range(region, &snapshot);
                edited.iter().any(|range| range.start < hidden.end && hidden.start < range.end)
            })
            .map(|region| region.header)
            .collect();
        self.keep_collapsed(|header| !reached.contains(&header));
    }

    /// Collapses or expands the region with `header`.
    fn toggle(&mut self, header: ByteOffset) {
        if self.collapsed.contains(&header) {
            self.keep_collapsed(|collapsed| collapsed != header);
        } else {
            self.collapsed.push(header);
        }
    }

    /// Expands the regions whose header `is_kept` turns down or which no collapsible region has any more.
    fn keep_collapsed(&mut self, is_kept: impl Fn(ByteOffset) -> bool) {
        self.collapsed.retain(|header| is_kept(*header) && self.regions.iter().any(|region| region.is_collapsible() && region.header == *header));
    }
}

/// Something that happens to a document's outlining. The numbers are taken modulo what there is to choose from.
#[derive(Debug, Clone)]
enum Step {
    /// The ranges with these ends are replaced by these texts, all at once.
    Edit(Vec<(usize, usize, &'static str)>),
    /// The region whose glyph is on a line is collapsed or expanded.
    ToggleAtHeader(usize),
    /// The innermost region around a line is collapsed or expanded.
    ToggleInnermost(usize),
    /// Every region is collapsed or expanded.
    ToggleAll,
    /// The text's regions are found again.
    FindRegions,
}

/// Returns a strategy for a [`Step`] on a text of some thousand bytes.
fn step() -> impl Strategy<Value = Step> {
    let new_text = select(vec!["", "", "x", "\n", "{", "}", "{\n", "}\n", "\n#endregion\n", "a(\n)"]);
    prop_oneof![
        4 => collection::vec((0_usize..=6_000, 0_usize..=12, new_text), 1..=4).prop_map(Step::Edit),
        2 => (0_usize..=600).prop_map(Step::ToggleAtHeader),
        1 => (0_usize..=600).prop_map(Step::ToggleInnermost),
        1 => Just(Step::ToggleAll),
        1 => Just(Step::FindRegions),
    ]
}

/// Returns `replacements`, each a place, a length and a new text, as edits of a text of `length` bytes, in order and apart.
fn edits_of(replacements: &[(usize, usize, &str)], length: usize) -> Vec<TextEdit> {
    let mut places: Vec<(usize, usize, &str)> = replacements.iter().map(|(place, removed, text)| (place % (length + 1), *removed, *text)).collect();
    places.sort_unstable();
    let mut previous_end = 0;
    places
        .into_iter()
        .map(|(place, removed, text)| {
            let start = place.max(previous_end);
            previous_end = (start + removed).min(length);
            TextEdit::new(ByteOffset::new(start)..ByteOffset::new(previous_end), text)
        })
        .collect()
}

/// Returns the ranges `edits` left in the new text, at least a byte each, as the editor model gives them.
fn edited_ranges(edits: &[TextEdit]) -> Vec<Range<ByteOffset>> {
    let (mut removed, mut inserted) = (0, 0);
    edits
        .iter()
        .map(|edit| {
            let start = edit.range.start.get() - removed + inserted;
            removed += edit.range.end.get() - edit.range.start.get();
            inserted += edit.text.len();
            ByteOffset::new(start)..ByteOffset::new((start + edit.text.len()).max(start + 1))
        })
        .collect()
}

/// Does `step` to `outlining` and to `plain`, the outlinings of `buffer`'s text.
fn take(step: &Step, buffer: &mut TextBuffer, outlining: &mut Outlining, plain: &mut PlainOutlining) {
    let snapshot = buffer.snapshot();
    let line_of = |number: usize| LineIndex::new(number % snapshot.line_count());
    match step {
        Step::Edit(replacements) => {
            let edits = edits_of(replacements, snapshot.length().get());
            buffer.apply(&edits).expect("the edits are in order and inside the text");
            let edited = edited_ranges(&edits);
            outlining.map_forward(buffer, snapshot.version(), &edited);
            plain.map_forward(buffer, snapshot.version(), &edited);
        }
        Step::ToggleAtHeader(number) => {
            outlining.toggle_at_header(line_of(*number), &snapshot);
            plain.region_at_header(line_of(*number), &snapshot).into_iter().for_each(|region| plain.toggle(region.header));
        }
        Step::ToggleInnermost(number) => {
            outlining.toggle_innermost(line_of(*number), &snapshot);
            plain.innermost_at(line_of(*number), &snapshot).into_iter().for_each(|region| plain.toggle(region.header));
        }
        Step::ToggleAll => {
            outlining.toggle_all(&snapshot);
            let collapsible = plain.regions.iter().filter(|region| region.is_collapsible());
            plain.collapsed = if plain.collapsed.is_empty() { collapsible.map(|region| region.header).collect() } else { Vec::new() };
        }
        Step::FindRegions => {
            outlining.set_regions(BraceStructureProvider.regions(&snapshot), &snapshot);
            plain.set_regions(BraceStructureProvider.regions(&snapshot));
        }
    }
}

proptest! {
    #[test]
    fn map_forward_and_toggle_when_steps_are_random_should_leave_what_looking_at_every_region_leaves(
        lines in collection::vec(select(vec!["void M()", "{", "}", "  Call(1,", "  2);", "#region A", "#endregion", "{ {", "} }", "x;", ""]), 0..=300),
        steps in collection::vec(step(), 1..=6),
        probes in collection::vec(0_usize..=6_000, 2),
    ) {
        // Arrange
        let mut buffer = TextBuffer::new(&lines.join("\n"));
        let mut outlining = outlined(&buffer.snapshot());
        let mut plain = PlainOutlining { regions: BraceStructureProvider.regions(&buffer.snapshot()), ..PlainOutlining::default() };

        for step in steps {
            // Act
            take(&step, &mut buffer, &mut outlining, &mut plain);

            // Assert
            let snapshot = buffer.snapshot();
            let collapsed: Vec<(StructureRegion, bool)> = outlining.regions().iter().map(|region| (region, outlining.is_collapsed(&region))).collect();
            prop_assert_eq!(collapsed, plain.regions.iter().map(|region| (*region, plain.is_collapsed(region))).collect::<Vec<_>>(), "after {:?}", step);
            prop_assert_eq!(outlining.display_map(), &plain.display_map(&snapshot), "after {:?}", step);
            for probe in &probes {
                let offset = ByteOffset::new(probe % (snapshot.length().get() + 1));
                let line = snapshot.line_of(offset);
                prop_assert_eq!(outlining.region_at_header(line, &snapshot), plain.region_at_header(line, &snapshot));
                prop_assert_eq!(outlining.innermost_at(line, &snapshot), plain.innermost_at(line, &snapshot));
                prop_assert_eq!(outlining.collapsed_range_containing(offset, &snapshot), plain.collapsed_range_containing(offset, &snapshot));
            }
        }
    }
}

/// Covers PEEK-004.
#[test]
fn set_gap_when_text_is_inserted_above_should_keep_the_gap_below_its_line() {
    // Arrange
    let mut buffer = TextBuffer::new(TEXT);
    let mut outlining = outlined(&buffer.snapshot());
    outlining.set_gap(Some((LineIndex::new(4), 6)), &buffer.snapshot());
    let from = buffer.version();

    // Act
    buffer.apply(&[TextEdit::insert(ByteOffset::new(0), "// one\n// two\n")]).expect("the edit applies");
    outlining.map_forward(&buffer, from, &[ByteOffset::new(0)..ByteOffset::new(14)]);

    // Assert
    assert_eq!(outlining.gap(&buffer.snapshot()), Some((LineIndex::new(6), 6)));
    assert_eq!(outlining.display_map().gap().map(|gap| (gap.row, gap.rows)), Some((DisplayRow::new(6), 6)));
}

/// Covers PEEK-004.
#[test]
fn set_gap_when_its_line_is_collapsed_away_should_stand_below_the_header_and_go_when_cleared() {
    // Arrange
    let buffer = TextBuffer::new(TEXT);
    let snapshot = buffer.snapshot();
    let mut outlining = outlined(&snapshot);
    outlining.set_gap(Some((LineIndex::new(4), 6)), &snapshot);

    // Act
    outlining.toggle_at_header(LineIndex::new(2), &snapshot);
    let collapsed = outlining.display_map().gap();
    outlining.set_gap(None, &snapshot);

    // Assert
    assert_eq!(collapsed.map(|gap| gap.row), Some(DisplayRow::new(2)), "the header of the collapsed region stands for line 4");
    assert_eq!(outlining.gap(&snapshot), None);
    assert_eq!(outlining.display_map().gap(), None);
}
