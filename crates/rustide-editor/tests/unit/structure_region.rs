//! Unit tests for [`StructureRegion`].

use rustide_text::{ByteOffset, LineIndex, TextSnapshot, TextVersion};

use crate::{BraceStructureProvider, StructureKind, StructureProvider, StructureRegion};

/// Returns a snapshot of `text` and its first region of `kind`.
fn first_region(text: &str, kind: StructureKind) -> Option<(TextSnapshot, StructureRegion)> {
    let snapshot = TextSnapshot::new(text, TextVersion::default());
    let region = BraceStructureProvider.regions(&snapshot).into_iter().find(|region| region.kind == kind)?;
    Some((snapshot, region))
}

#[test]
fn guide_lines_when_the_closing_brace_starts_its_line_should_stop_before_it() {
    // Arrange
    let (snapshot, region) = first_region("class A\n{\n    x;\n\n    y;\n}\n", StructureKind::Block).expect("the text has a block");

    // Act
    let lines = region.guide_lines(&snapshot);

    // Assert
    assert_eq!(lines, LineIndex::new(2)..=LineIndex::new(4));
    assert_eq!(region.hidden_lines(&snapshot), LineIndex::new(1)..=LineIndex::new(5));
}

#[test]
fn guide_lines_when_the_closing_delimiter_ends_a_line_of_content_should_include_that_line() {
    // Arrange
    let (snapshot, region) = first_region("Call(\n    first,\n    second);\n", StructureKind::List).expect("the text has a list");

    // Act
    let lines = region.guide_lines(&snapshot);

    // Assert
    assert_eq!(lines, LineIndex::new(1)..=LineIndex::new(2));
    assert!(!region.is_collapsible());
}

#[test]
fn guide_lines_when_no_line_lies_between_should_be_empty() {
    // Arrange
    let (snapshot, region) = first_region("a {\n}\n", StructureKind::Block).expect("the text has a block");

    // Act
    let lines = region.guide_lines(&snapshot);

    // Assert
    assert!(lines.is_empty(), "{lines:?}");
}

#[test]
fn is_valid_in_when_the_delimiters_moved_or_the_region_fits_one_line_should_be_false() {
    // Arrange
    let (snapshot, region) = first_region("a {\n}\n", StructureKind::Block).expect("the text has a block");
    let edited = TextSnapshot::new("a {}\n\n", TextVersion::default());
    let as_list = StructureRegion { kind: StructureKind::List, ..region };
    let inverted = StructureRegion { open: region.close, close: region.open, ..region };

    // Act
    let validity = [region.is_valid_in(&snapshot), region.is_valid_in(&edited), as_list.is_valid_in(&snapshot), inverted.is_valid_in(&snapshot)];

    // Assert
    assert_eq!(validity, [true, false, false, false]);
    assert_eq!(region.open, ByteOffset::new(2));
}

#[test]
fn guide_lines_when_the_region_is_a_statement_or_directive_should_be_empty() {
    // Arrange
    let snapshot = TextSnapshot::new("Call(\n    a,\n    b);\n", TextVersion::default());
    let region = StructureRegion {
        header: ByteOffset::new(0),
        start: ByteOffset::new(0),
        open: ByteOffset::new(4),
        close: ByteOffset::new(18),
        kind: StructureKind::Statement,
    };

    // Act
    let guide = region.guide_lines(&snapshot);

    // Assert
    assert!(guide.is_empty(), "EDITOR-088: the statement has no guide of its own");
    assert!(region.is_collapsible());
    assert!(region.is_valid_in(&snapshot));
    assert_eq!(region.mapped(|offset| offset.get().checked_sub(1).map(ByteOffset::new)), None, "the start cannot move before the text");
}
