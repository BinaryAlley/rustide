//! Unit tests for the columns that characters take.

use crate::{
    ShownCharacter,
    visual_columns::{next_column, offset_at_column, shown_characters, text_columns},
};

#[test]
fn text_columns_when_there_are_tabs_should_go_to_the_next_stop() {
    for (text, tab_size, expected) in
        [("", 4, 0), ("abc", 4, 3), ("\t", 4, 4), ("abc\td", 4, 5), ("abcd\t", 4, 8), ("a\tb", 8, 9), ("é𝄞", 4, 2), ("\t\t", 0, 2)]
    {
        // Act
        let columns = text_columns(text, tab_size);

        // Assert
        assert_eq!(columns, expected, "text: {text:?}, tab size: {tab_size}");
    }
}

#[test]
fn next_column_when_the_column_is_the_last_possible_should_stay_there() {
    // Act
    let next = ['a', '\t'].map(|character| next_column(usize::MAX, character, 4));

    // Assert
    assert_eq!(next.first(), Some(&usize::MAX));
    assert!(next.iter().all(|column| *column >= usize::MAX - 3), "columns: {next:?}");
}

#[test]
fn offset_at_column_when_a_column_is_inside_a_tab_should_give_the_nearer_side() {
    for (column, expected) in [(0, 0), (1, 1), (2, 1), (3, 2), (4, 2), (5, 3), (50, 3)] {
        // Act
        let offset = offset_at_column("a\tb", column, 4);

        // Assert
        assert_eq!(offset, expected, "column: {column}");
    }
}

#[test]
fn shown_characters_when_columns_start_inside_a_tab_should_show_the_rest_of_it() {
    // Act
    let shown: Vec<ShownCharacter> = shown_characters("a\tb\u{1}c", 2..6, 4).collect();

    // Assert
    let expected = [
        ShownCharacter { offset: 1, column: 2, glyph: ' ', count: 2 },
        ShownCharacter { offset: 2, column: 4, glyph: 'b', count: 1 },
        ShownCharacter { offset: 3, column: 5, glyph: '\u{fffd}', count: 1 },
    ];
    assert_eq!(shown, expected);
}
