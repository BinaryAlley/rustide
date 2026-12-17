//! Unit tests for [`Outlining`].

use rustide_text::{ByteOffset, LineIndex, TextBuffer, TextEdit, TextSnapshot};

use crate::{BraceStructureProvider, DisplayRow, Outlining, StructureProvider};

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
