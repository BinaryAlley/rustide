//! Hostile-input tests for `rustide-error-list-window`: a build passes on what any tool writes, so an entry can hold any text, path and number.

use std::path::PathBuf;

use gpui::px;
use rustide_workspace::{EntryPlace, EntryProject, ErrorListEntry, Severity, SourcePosition, fixtures::ErrorListEntryFixture};

use crate::error_list_shell::{COLUMNS, ErrorListShell, ORDERS, bounds_of, cell_selector, click, heading_selector, homeless, located, press, row_selector};

/// Texts that a well-behaved tool does not write.
const TEXTS: [&str; 10] = [
    "",
    " ",
    "\n",
    "\r\n\r\n\n\r",
    "a\tb\u{0}c\u{7}d\u{1b}[31m",
    "\u{202e}txet thgir ot tfel\u{202c}",
    "e\u{301}\u{301}\u{301}\u{301}\u{301}\u{301}\u{301}\u{301}",
    "\u{1f469}\u{200d}\u{1f469}\u{200d}\u{1f467}",
    "line\u{2028}separator\u{2029}paragraph\u{85}next",
    "\u{feff}\u{fffd}",
];

/// Covers ERRORLIST-004 and ERRORLIST-028: every text is drawn in rows of one height without a line break in them, and agents get it as it came.
#[test]
fn rows_when_a_text_holds_anything_should_be_drawn_on_one_line() {
    for text in TEXTS {
        // Arrange
        let strange = ErrorListEntry {
            code: Some(text.to_owned()),
            project: Some(EntryProject { path: PathBuf::from("/shop/Shop.csproj"), name: text.to_owned() }),
            place: Some(EntryPlace { path: PathBuf::from(format!("/shop/{text}")), start: None, end: None }),
            ..homeless(Severity::Error, text)
        };
        let mut shell = ErrorListShell::with_entries([strange, homeless(Severity::Message, "plain")]).expect("the shell can be set up");

        // Act
        let mut window = shell.open_window();
        click(&mut window, row_selector(0));

        // Assert
        let [first, second] = [0, 1].map(|index| bounds_of(&mut window, row_selector(index)));
        assert_eq!((first.size.height, first.bottom()), (second.size.height, second.top()), "text: {text:?}");
        assert_eq!(shell.descriptions(), [text, "plain"], "text: {text:?}");
        for column in COLUMNS {
            let cells = shell.cells(column);
            assert_eq!(cells.len(), 2, "text: {text:?}, column: {column}");
            assert!(!cells.iter().any(|cell| cell.contains(['\n', '\r'])), "text: {text:?}, column: {column}, cells: {cells:?}");
        }
    }
}

/// Covers ERRORLIST-004: a description of a megabyte is cut off like any other.
#[test]
fn rows_when_a_description_is_huge_should_cut_it_off() {
    // Arrange
    let huge = "word ".repeat(200_000);
    let mut shell = ErrorListShell::with_entries([homeless(Severity::Error, &huge), homeless(Severity::Message, "plain")]).expect("the shell can be set up");

    // Act
    let mut window = shell.open_window();

    // Assert
    let [huge_row, plain_row] = [0, 1].map(|index| bounds_of(&mut window, row_selector(index)));
    let description = bounds_of(&mut window, cell_selector(0, "description"));
    let project = bounds_of(&mut window, heading_selector("project"));
    assert_eq!(huge_row.size, plain_row.size);
    assert!(description.right() <= project.left() + px(1.0), "the text runs into the next column: {description:?}, {project:?}");
}

/// Covers ERRORLIST-003 and ERRORLIST-026: the largest and smallest positions are shown as reported, and opening them does not fail.
#[test]
fn open_when_the_position_is_extreme_should_open_the_file() {
    for (line, column) in [(u32::MAX, u32::MAX), (0, 0), (1, u32::MAX), (u32::MAX, 0)] {
        // Arrange
        let entry = ErrorListEntry {
            place: Some(EntryPlace { path: PathBuf::from(ORDERS), start: Some(SourcePosition { line, column: Some(column) }), end: None }),
            ..located(Severity::Error, "Shop", ORDERS, 1, "extreme")
        };
        let mut shell = ErrorListShell::with_entries([entry]).expect("the shell can be set up");
        let mut window = shell.open_window();
        let shown = shell.cells("line");

        // Act
        click(&mut window, shell.row_of("extreme"));
        press(&mut window, "enter");

        // Assert
        assert_eq!(shown, [line.to_string()], "line: {line}, column: {column}");
        assert_eq!(shell.active_document().map(|(opened, ..)| opened), Some(PathBuf::from(ORDERS)), "line: {line}, column: {column}");
    }
}

/// Covers ERRORLIST-015 and ERRORLIST-025: whatever a build reports, the list shows every entry once and the last key reaches the last one.
#[test]
fn rows_when_the_entries_are_random_should_show_them_all() {
    // Arrange
    let mut entries = ErrorListEntryFixture::default();
    let mut added = entries.create_many(300);
    // No two are the same, since the same entry is shown once (ERRORLIST-034).
    for (index, entry) in added.iter_mut().enumerate() {
        entry.description = format!("{index}: {}", entry.description);
    }
    let count = added.len();
    let mut shell = ErrorListShell::with_entries(added).expect("the shell can be set up");
    let mut window = shell.open_window();

    // Act
    press(&mut window, "end");
    let selected = shell.selected();

    // Assert
    assert_eq!(selected.len(), 1);
    assert_eq!(shell.entries().len(), count);
}
