//! Unit tests for [`RegionIndex`].

use std::{collections::HashSet, ops::Range, slice};

use proptest::{collection, prelude::*, sample::select};
use rustide_text::{ByteOffset, LineIndex, TextBuffer, TextEdit, TextSnapshot, TextVersion};

use crate::{BraceStructureProvider, RegionIndex, StructureProvider, StructureRegion};

/// Returns the text of a class with `count` methods, enough of them to fill several chunks.
fn class_of(count: usize) -> String {
    format!("class A\n{{\n{}}}\n", "    void M()\n    {\n        Run();\n    }\n\n".repeat(count))
}

/// Returns the index of the regions of `snapshot`.
fn index_of(snapshot: &TextSnapshot) -> RegionIndex {
    RegionIndex::new(BraceStructureProvider.regions(snapshot), snapshot)
}

/// Returns the range from `start` to `end`.
const fn range(start: usize, end: usize) -> Range<ByteOffset> {
    ByteOffset::new(start)..ByteOffset::new(end)
}

#[test]
fn new_when_regions_are_out_of_order_repeated_or_invalid_should_keep_each_valid_one_once_in_order() {
    // Arrange
    let snapshot = TextSnapshot::new(&class_of(3), TextVersion::default().next());
    let found = BraceStructureProvider.regions(&snapshot);
    let broken = StructureRegion { close: snapshot.length(), ..*found.first().expect("the class is a region") };
    let given = found.iter().rev().chain(&found).copied().chain([broken]).collect();

    // Act
    let index = RegionIndex::new(given, &snapshot);

    // Assert
    assert_eq!(index.iter().collect::<Vec<_>>(), found);
    assert_eq!((index.len(), index.is_empty(), index.version()), (found.len(), false, snapshot.version()));
}

#[test]
fn new_when_there_are_no_regions_should_be_empty() {
    // Arrange
    let snapshot = TextSnapshot::new("", TextVersion::default());

    // Act
    let index = RegionIndex::new(Vec::new(), &snapshot);

    // Assert
    assert_eq!((index.len(), index.is_empty(), index.has_collapsed()), (0, true, false));
    assert_eq!(index.reaching(range(0, 0)).count() + index.with_header_in(range(0, 1)).count(), 0);
}

#[test]
fn set_collapsed_when_a_header_is_given_should_collapse_only_the_regions_that_start_there() {
    // Arrange
    let snapshot = TextSnapshot::new(&class_of(200), TextVersion::default());
    let mut index = index_of(&snapshot);
    let target = index.iter().nth(150).expect("there are more regions than that");

    // Act
    index.set_collapsed(target.header, true);

    // Assert
    let collapsed: Vec<StructureRegion> = index.collapsed_reaching(range(0, snapshot.length().get())).collect();
    assert_eq!(collapsed, [target]);
    assert!(index.is_collapsed(target.header) && index.has_collapsed());
    assert_eq!(index.hidden_lines(&snapshot).collect::<Vec<_>>(), [target.hidden_lines(&snapshot)]);
    index.set_collapsed(target.header, false);
    assert!(!index.is_collapsed(target.header) && !index.has_collapsed());
}

#[test]
fn collapse_as_in_when_some_regions_are_gone_should_collapse_those_still_there() {
    // Arrange
    let snapshot = TextSnapshot::new(&class_of(200), TextVersion::default());
    let mut old = index_of(&snapshot);
    old.set_all_collapsed(true);
    let kept: Vec<StructureRegion> = old.iter().step_by(3).collect();
    old.set_collapsed(kept.first().expect("there are regions").header, false);
    let mut new = RegionIndex::new(kept.clone(), &snapshot);

    // Act
    new.collapse_as_in(&old);

    // Assert
    let collapsed: Vec<StructureRegion> = new.collapsed_reaching(range(0, snapshot.length().get())).collect();
    assert_eq!(Some(collapsed.as_slice()), kept.get(1..));
}

#[test]
fn map_forward_when_every_region_of_a_chunk_is_deleted_should_keep_the_others() {
    // Arrange
    let mut buffer = TextBuffer::new(&class_of(400));
    let before = buffer.snapshot();
    let mut index = index_of(&before);
    let from = before.line_start(LineIndex::new(2 + 5 * 100)).expect("the line exists");
    let to = before.line_start(LineIndex::new(2 + 5 * 300)).expect("the line exists");
    let after = buffer.apply(slice::from_ref(&TextEdit::delete(from..to))).expect("the edit is valid");

    // Act
    index.map_forward(&buffer, before.version(), slice::from_ref(&range(from.get(), from.get() + 1)));

    // Assert
    assert_eq!(index.iter().collect::<Vec<_>>(), BraceStructureProvider.regions(&after));
    assert_eq!(index.version(), after.version());
}

#[test]
fn map_forward_when_an_edit_brings_a_collapsed_header_to_another_should_collapse_both_regions() {
    // Arrange
    let header = "void M()\n";
    let mut buffer = TextBuffer::new(&format!("{header}{{ {{\nx;\n}}\n}}\n"));
    let before = buffer.snapshot();
    let mut index = index_of(&before);
    index.set_collapsed(ByteOffset::new(0), true);
    let collapsed_before = index.collapsed_reaching(range(0, before.length().get())).count();
    buffer.apply(slice::from_ref(&TextEdit::delete(range(0, header.len())))).expect("the edit is valid");

    // Act
    index.map_forward(&buffer, before.version(), slice::from_ref(&range(0, 1)));

    // Assert
    assert_eq!((collapsed_before, index.len()), (1, 2), "two blocks, of which the outer one is collapsed");
    assert_eq!(index.collapsed_reaching(range(0, buffer.snapshot().length().get())).count(), 2);
}

#[test]
fn map_forward_when_an_edit_breaks_a_collapsed_region_and_leaves_its_header_at_another_should_collapse_that_one() {
    // Arrange
    let mut buffer = TextBuffer::new("{\nx;\n}\n{\ny;\n}\n");
    let before = buffer.snapshot();
    let mut index = index_of(&before);
    index.set_collapsed(ByteOffset::new(0), true);
    let second = before.line_start(LineIndex::new(3)).expect("the line exists");
    buffer.apply(slice::from_ref(&TextEdit::delete(ByteOffset::new(0)..second))).expect("the edit is valid");

    // Act
    index.map_forward(&buffer, before.version(), slice::from_ref(&range(0, 1)));

    // Assert
    assert_eq!((index.len(), index.is_collapsed(ByteOffset::new(0))), (1, true));
}

#[test]
fn map_forward_when_an_edit_makes_two_nested_regions_one_should_keep_it_once_wherever_they_are() {
    for count in [0, 62, 63, 64, 127] {
        // Arrange
        let before_them = "{\n}\n".repeat(count);
        let mut buffer = TextBuffer::new(&format!("{before_them}{{{{\nx;\n}}}}\n"));
        let before = buffer.snapshot();
        let mut index = index_of(&before);
        let (open, close) = (before_them.len(), before.length().get() - 3);
        let edits = [TextEdit::delete(range(open, open + 1)), TextEdit::delete(range(close, close + 1))];
        buffer.apply(&edits).expect("the edits are valid");

        // Act
        index.map_forward(&buffer, before.version(), &[range(open, open + 1), range(close - 1, close)]);

        // Assert
        assert_eq!(index.iter().collect::<Vec<_>>(), BraceStructureProvider.regions(&buffer.snapshot()), "case: after {count} regions");
    }
}

proptest! {
    #[test]
    fn reaching_and_with_header_in_when_ranges_are_random_should_find_what_looking_at_every_region_finds(
        lines in collection::vec(select(vec!["void M()", "{", "}", "  Call(1,", "  2);", "#region A", "#endregion", "{ {", "} }", ""]), 0..=600),
        ranges in collection::vec((0_usize..=6_000, 0_usize..=6_000), 1..=8),
    ) {
        // Arrange
        let snapshot = TextSnapshot::new(&lines.join("\n"), TextVersion::default());
        let regions = BraceStructureProvider.regions(&snapshot);
        let index = RegionIndex::new(regions.clone(), &snapshot);

        for (first, second) in ranges {
            let length = snapshot.length().get();
            let searched = range(first.min(second).min(length), first.max(second).min(length));

            // Act
            let reaching: Vec<StructureRegion> = index.reaching(searched.clone()).collect();
            let starting: Vec<StructureRegion> = index.with_header_in(searched.clone()).collect();

            // Assert
            let plain = |is_found: &dyn Fn(&StructureRegion) -> bool| regions.iter().filter(|region| is_found(region)).copied().collect::<Vec<_>>();
            prop_assert_eq!(reaching, plain(&|region| region.start <= searched.end && region.close >= searched.start));
            prop_assert_eq!(starting, plain(&|region| searched.contains(&region.header)));
        }
    }
}

/// Covers EDITOR-150: exactly the regions that are named are collapsed, whatever was before, and the index goes along with a text that gets another version.
#[test]
fn with_collapsed_when_headers_are_given_should_collapse_only_their_regions() {
    // Arrange
    let snapshot = TextSnapshot::new(&class_of(200), TextVersion::default());
    let index = index_of(&snapshot);
    let headers: Vec<ByteOffset> = index.iter().map(|region| region.header).collect();
    let wanted = HashSet::from([headers[1], headers[150]]);
    let version = snapshot.version().next();

    // Act
    let changed = index.with_collapsed(&HashSet::from([headers[7]])).with_collapsed(&wanted).at_version(version);

    // Assert
    let collapsed: HashSet<ByteOffset> = headers.into_iter().filter(|header| changed.is_collapsed(*header)).collect();
    assert_eq!((collapsed, changed.version()), (wanted, version));
}
