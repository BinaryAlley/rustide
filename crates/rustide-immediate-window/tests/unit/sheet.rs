//! Unit tests for [`Sheet`].

use super::*;

/// An input of a person.
const TYPED: InputMark = InputMark { number: 1, is_from_agent: false };

/// An input of an agent.
const SENT: InputMark = InputMark { number: 2, is_from_agent: true };

/// Covers IMMEDIATE-014: at most 10,000 lines are kept, the newest ones, also when one answer has more. The numbers of the lines that stay do not change, and
/// the last line keeps its own.
#[test]
fn write_when_there_are_too_many_lines_should_remove_the_oldest() {
    // Arrange
    let mut sheet = Sheet::default();
    sheet.set_last_line("typed".to_owned());
    sheet.write("first", LineKind::Input, TYPED);

    // Act
    sheet.write(&"a\n".repeat(MAXIMUM_LINES), LineKind::Answer, TYPED);
    let after_many = (sheet.last_index(), sheet.removed_count(), sheet.line_text(0).map(str::to_owned));
    let (number, last_number) = (sheet.number_of(5), sheet.number_of(sheet.last_index()));
    sheet.write(&format!("{}last", "b\n".repeat(MAXIMUM_LINES)), LineKind::Answer, TYPED);

    // Assert
    assert_eq!(after_many, (MAXIMUM_LINES, 1, Some("a".to_owned())));
    assert_eq!((sheet.last_index(), sheet.removed_count()), (MAXIMUM_LINES, u64::try_from(MAXIMUM_LINES).unwrap_or_default() + 2));
    assert_eq!((sheet.index_of(number), sheet.index_of(last_number)), (None, Some(MAXIMUM_LINES)));
    assert_eq!((sheet.line_text(MAXIMUM_LINES - 1), sheet.line_text(MAXIMUM_LINES)), (Some("last"), Some("typed")));
}

/// Covers IMMEDIATE-014 with DEBUGRUN-026: long answers do not fill the memory, and the newest one stays, however long it is.
#[test]
fn write_when_the_lines_are_long_should_keep_the_newest() {
    // Arrange
    let mut sheet = Sheet::default();
    let long = "9".repeat(MAXIMUM_BYTES / 2 + 1);

    // Act
    let counts = [&long, &long, &"9".repeat(MAXIMUM_BYTES + 1)].map(|text| {
        sheet.write(text, LineKind::Answer, TYPED);
        sheet.last_index()
    });

    // Assert
    assert_eq!((counts, sheet.removed_count()), ([1, 1, 1], 2));
}

/// Covers IMMEDIATE-009 and IMMEDIATE-026: the widest line decides how far the sheet scrolls, with the remark behind an agent's input, and is forgotten with
/// the lines. Clearing leaves the last line.
#[test]
fn widest_columns_when_lines_come_and_go_should_follow_them() {
    // Arrange
    let mut sheet = Sheet::default();
    let empty = sheet.widest_columns();

    // Act
    sheet.write("depth", LineKind::Input, TYPED);
    let of_person = sheet.widest_columns();
    sheet.write("depth", LineKind::Input, SENT);
    let of_agent = sheet.widest_columns();
    sheet.set_last_line("\tab".to_owned());
    sheet.clear();

    // Assert
    assert_eq!((empty, of_person, sheet.widest_columns()), (0, 5, 6));
    assert!(of_agent > of_person + AGENT_REMARK.len(), "{of_agent}");
    assert_eq!((sheet.last_index(), sheet.last_line(), sheet.removed_count(), sheet.emptied_count()), (0, "\tab", 0, 1));
}
