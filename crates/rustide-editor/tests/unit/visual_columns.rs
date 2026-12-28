//! Unit tests for the columns that characters take.

use std::iter;

use rustide_text::ByteOffset;

use crate::{
    ColumnLayout, InvisibleCharacters, LineLayout, ShownCharacter,
    visual_columns::{next_column, offset_at_column, shown_characters, shown_characters_from, text_columns},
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

/// Covers INVISCHAR-030 and INVISCHAR-031: a placeholder takes a column for each letter, a tab behind it goes on from where it ends, no place inside it can be
/// reached, and of one that is partly in view the letters in view are shown.
#[test]
fn columns_when_a_character_has_a_placeholder_should_go_by_its_letters() {
    // Arrange: the placeholder takes the columns 1 to 7.
    let text = "a\u{202e}\tb";
    let layout = ColumnLayout::new(4, InvisibleCharacters { should_show_bidirectional_controls: true, ..InvisibleCharacters::default() });

    // Act
    let columns = text_columns(text, layout);
    let offsets = [1, 2, 4, 5, 7, 8].map(|column| offset_at_column(text, column, layout));
    let shown: Vec<ShownCharacter> = shown_characters(text, 5..8, layout).collect();

    // Assert
    assert_eq!(columns, 9);
    assert_eq!(offsets, [1, 1, 1, 4, 4, 5]);
    let expected = [
        ShownCharacter { offset: 1, column: 5, glyph: '2', count: 1 },
        ShownCharacter { offset: 1, column: 6, glyph: 'E', count: 1 },
        ShownCharacter { offset: 4, column: 7, glyph: ' ', count: 1 },
    ];
    assert_eq!(shown, expected);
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

/// Covers BRACKET-031: what is shown of a line is the same when only the characters from a place on are given, with the column of that place.
#[test]
fn shown_characters_from_when_the_line_begins_before_should_show_what_the_whole_line_does() {
    // Arrange
    let text = "\ta\u{e9}\tb(c)\u{1}d";
    let layout = ColumnLayout::from(4);

    for (skipped, columns) in [(0, 0..20), (1, 4..20), (3, 6..9), (4, 8..11), (6, 10..10)] {
        // Act
        let from = text.char_indices().skip(skipped);
        let first_column = text_columns(&text.chars().take(skipped).collect::<String>(), layout);
        let shown: Vec<ShownCharacter> = shown_characters_from(from, first_column, columns.clone(), layout).collect();

        // Assert
        assert_eq!(shown, shown_characters(text, columns, layout).collect::<Vec<_>>(), "{skipped} characters left out");
    }
}

/// Covers RENAME-011: the letters of the new name stand at the byte of the old one, and what follows moves along, tabs too.
#[test]
fn shown_characters_when_another_name_is_drawn_should_show_its_letters() {
    let text = "ab\tab;";
    let places = [ByteOffset::new(0)..ByteOffset::new(2), ByteOffset::new(3)..ByteOffset::new(5)];
    let cases = [
        ("longer", 0..99, "longer  longer;", vec![0, 2, 3, 5]),
        ("longer", 3..10, "ger  lo", vec![0, 2, 3]),
        ("", 0..99, "    ;", vec![2, 5]),
        ("x", 0..99, "x   x;", vec![0, 2, 3, 5]),
    ];
    for (name, columns, expected, expected_offsets) in cases {
        // Arrange
        let layout = LineLayout::with_names(ColumnLayout::from(4), ByteOffset::default(), &places, name, name.chars().count());

        // Act
        let shown: Vec<ShownCharacter> = shown_characters(text, columns, layout).collect();

        // Assert
        let drawn: String = shown.iter().flat_map(|character| iter::repeat_n(character.glyph, character.count)).collect();
        let mut offsets: Vec<usize> = shown.iter().map(|character| character.offset).collect();
        offsets.dedup();
        assert_eq!((drawn.as_str(), offsets), (expected, expected_offsets), "{name}");
    }
}
