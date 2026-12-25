//! Unit tests for [`Brackets`](crate::Brackets).

use std::ops::Range;

use proptest::{collection, prelude::*, sample};
use rustide_syntax::{Classification, ClassificationUpdate, ClassifiedSpan};
use rustide_text::{ByteOffset, LineEnding, LineIndex, TextEdit};

use crate::{EditorModel, EditorSettings, Selection};

/// The brackets in the order of their kinds, the opening one of each first.
const BRACKETS: &str = "()[]{}<>";

/// Returns an update that gives every bracket of `text` the color of punctuation, except those between two quotes.
fn update_of(text: &str) -> ClassificationUpdate {
    let mut is_quoted = false;
    let mut spans = Vec::new();
    for (start, character) in text.char_indices() {
        is_quoted ^= character == '"';
        let classification = if is_quoted { Classification::STRING } else { Classification::PUNCTUATION };
        if BRACKETS.contains(character) {
            spans.push(ClassifiedSpan { range: ByteOffset::new(start)..ByteOffset::new(start + 1), classification });
        }
    }
    ClassificationUpdate { range: ByteOffset::default()..ByteOffset::new(text.len()), spans }
}

/// Colors the brackets of `editor`.
fn color(editor: &mut EditorModel) {
    editor.apply_classification_update(update_of(&editor.snapshot().to_text()), editor.version());
}

/// Returns a document with `text`, whose brackets are colored.
fn document(text: &str) -> EditorModel {
    let mut editor = EditorModel::new(text, LineEnding::LineFeed, EditorSettings::default());
    color(&mut editor);
    editor
}

/// Returns where the two brackets are that belong to `caret`.
fn pair_at(editor: &EditorModel, caret: usize) -> Option<(usize, usize)> {
    let [open, close] = editor.brackets().pair_at(ByteOffset::new(caret))?;
    assert_eq!((open.end.get(), close.end.get()), (open.start.get() + 1, close.start.get() + 1), "a bracket is one byte long");
    Some((open.start.get(), close.start.get()))
}

/// Returns the pairs of `text`, found with a stack for each kind.
fn pairs_of(text: &str) -> Vec<(usize, usize)> {
    let mut open: [Vec<usize>; 4] = Default::default();
    let mut pairs = Vec::new();
    for (offset, character) in text.char_indices() {
        let Some(place) = BRACKETS.find(character) else { continue };
        if place % 2 == 0 {
            open[place / 2].push(offset);
        } else if let Some(partner) = open[place / 2].pop() {
            pairs.push((partner, offset));
        }
    }
    pairs
}

/// Returns the brackets with a level on `lines` of `editor`, each as its line, its place there and its level.
fn levels_on(editor: &EditorModel, lines: &[usize]) -> Vec<(usize, usize, usize)> {
    let whole_lines: Vec<(LineIndex, Range<usize>)> = lines.iter().map(|line| (LineIndex::new(*line), 0..usize::MAX)).collect();
    editor.brackets().levels_on(&whole_lines).into_iter().map(|bracket| (bracket.line.get(), bracket.offset, bracket.level)).collect()
}

/// Returns the brackets with a level in the whole of `text`, as [`levels_on`] does, by counting the pairs around each.
fn levels_of(text: &str) -> Vec<(usize, usize, usize)> {
    let is_leveled = |offset: &usize| text.as_bytes().get(*offset) != Some(&b'<');
    let pairs: Vec<(usize, usize)> = pairs_of(text).into_iter().filter(|(open, _)| is_leveled(open)).collect();
    let mut offsets: Vec<usize> = pairs.iter().flat_map(|(open, close)| [*open, *close]).collect();
    offsets.sort_unstable();
    let level_of = |offset: usize| pairs.iter().filter(|(open, close)| *open < offset && offset < *close).count();
    let place_of = |offset: usize| {
        let line_starts = text.match_indices('\n').map(|(line_break, _)| line_break + 1).filter(|start| *start <= offset);
        (line_starts.clone().count(), offset - line_starts.max().unwrap_or(0))
    };
    offsets.into_iter().map(|offset| (place_of(offset).0, place_of(offset).1, level_of(offset))).collect()
}

/// Checks that `editor` finds what a stack finds, for a caret before and behind every bracket of its text.
fn check_all_places(editor: &EditorModel) {
    let text = editor.snapshot().to_text();
    let pairs = pairs_of(&text);
    for caret in text.char_indices().filter(|(_, character)| BRACKETS.contains(*character)).flat_map(|(offset, _)| [offset, offset + 1]) {
        let behind = pairs.iter().find(|(_, close)| close + 1 == caret);
        let expected = behind.or_else(|| pairs.iter().find(|(open, _)| *open == caret));
        assert_eq!(pair_at(editor, caret), expected.copied(), "caret {caret}");
    }
}

/// Covers BRACKET-001, BRACKET-003, BRACKET-010 and BRACKET-011.
#[test]
fn pair_at_when_the_caret_is_at_a_bracket_should_find_both() {
    // Arrange
    let cases = [
        ("before an opening one", "a(b)", 1, Some((1, 3))),
        ("behind a closing one", "a(b)", 4, Some((1, 3))),
        ("behind an opening one", "a(b)", 2, None),
        ("before a closing one", "a(b)", 3, None),
        ("between the two of an empty pair", "()", 1, None),
        ("between two pairs", "(a)[b]", 3, Some((0, 2))),
        ("behind a closing one without a partner", ")(a)", 1, Some((1, 3))),
        ("before an opening one without a partner", "((a)", 0, None),
        ("inner brackets", "{[(<>)]}", 0, Some((0, 7))),
        ("angle brackets", "List<int>", 9, Some((4, 8))),
        ("pairs that cross each other", "([)]", 0, Some((0, 2))),
        ("on other lines", "{\n\n}\n", 0, Some((0, 3))),
        ("at the start of the line behind one", "{}\n(", 3, None),
        ("a bracket in a string", "(\")\")", 0, Some((0, 4))),
        ("in a string", "\"()\"", 1, None),
        ("behind characters of several bytes", "é𝄞(中)", 6, Some((6, 10))),
        ("past the end", "()", 9, Some((0, 1))),
        ("an empty text", "", 0, None),
    ];

    for (case, text, caret, expected) in cases {
        // Act
        let pair = pair_at(&document(text), caret);

        // Assert
        assert_eq!(pair, expected, "case: {case}");
    }
}

/// Covers BRACKET-004: without colors there are no brackets.
#[test]
fn pair_at_when_the_text_is_not_classified_should_find_nothing() {
    // Arrange
    let editor = EditorModel::new("()", LineEnding::LineFeed, EditorSettings::default());

    // Act
    let pair = pair_at(&editor, 0);

    // Assert
    assert_eq!(pair, None);
}

/// Covers BRACKET-015: the pair is found where it is after an edit far from it, between it and at it.
#[test]
fn pair_at_when_the_text_was_edited_should_find_the_pair_where_it_is_now() {
    // Arrange
    let lines = "int a;\n".repeat(2_000);
    let text = format!("{{\n{lines}}}\n");
    let closing = text.len() - 2;
    let mut editor = document(&text);
    assert_eq!(pair_at(&editor, 0), Some((0, closing)));

    // Act
    let edits = vec![TextEdit::new(ByteOffset::new(9)..ByteOffset::new(9), "new\n".to_owned())];
    editor.replace_text(edits, None).expect("the edit applies");
    let moved = pair_at(&editor, 0);
    let deletion = vec![TextEdit::new(ByteOffset::new(closing + 4)..ByteOffset::new(closing + 5), String::new())];
    editor.replace_text(deletion, None).expect("the edit applies");

    // Assert
    assert_eq!((moved, pair_at(&editor, 0)), (Some((0, closing + 4)), None));
}

/// Covers BRACKET-031: a change that is worked out in the background knows its brackets before the document takes it.
#[test]
fn pair_at_when_a_change_was_prepared_should_find_the_brackets_of_the_new_text() {
    // Arrange
    let mut editor = document("{ a }\n{ a }\n");
    let edits = vec![TextEdit::new(ByteOffset::new(2)..ByteOffset::new(3), "long".to_owned())];

    // Act
    let change = editor.text_to_change().change(edits).expect("the edit is in the text");
    editor.put_change(change, "Replace").expect("the change applies");

    // Assert
    assert_eq!((pair_at(&editor, 0), pair_at(&editor, 9)), (Some((0, 7)), Some((9, 13))));
}

/// Returns the text of `pieces`, each a bracket and how many line breaks follow it.
fn text_of(pieces: &[(char, usize)]) -> String {
    let mut text = String::new();
    for (bracket, breaks) in pieces {
        text.push(*bracket);
        text.push_str(&"\n".repeat(*breaks));
    }
    text
}

/// Covers BRACKET-020, BRACKET-021 and BRACKET-022.
#[test]
fn levels_on_when_brackets_are_nested_should_count_the_pairs_around_them() {
    // Arrange
    let cases = [
        ("beside each other", "()[]{}", vec![0, 0, 0, 0, 0, 0]),
        ("inside each other", "{[()]}", vec![0, 1, 2, 2, 1, 0]),
        ("several inside one", "{()()}", vec![0, 1, 1, 1, 1, 0]),
        ("angle brackets", "(<[]>)", vec![0, 1, 1, 0]),
        ("an opening one without a partner", "({})(", vec![0, 1, 1, 0]),
        ("inside one without a partner", "([]", vec![0, 0]),
        ("behind a closing one without a partner", "])()", vec![0, 0]),
        ("pairs that cross each other", "([)]", vec![0, 1, 1, 0]),
        ("none", "a", vec![]),
    ];

    for (case, text, expected) in cases {
        // Act
        let levels: Vec<usize> = levels_on(&document(text), &[0]).into_iter().map(|(_, _, level)| level).collect();

        // Assert
        assert_eq!(levels, expected, "case: {case}");
    }
}

/// Covers BRACKET-020 and BRACKET-031: a part of the lines, with others between them, has the levels that it has in the whole text.
#[test]
fn levels_on_when_only_some_lines_are_asked_for_should_give_what_these_have_in_the_whole_text() {
    // Arrange
    let text = format!("{{\n{}}}\n", "(\n[\n]\n)\n".repeat(1_000));
    let editor = document(&text);
    let whole = levels_of(&text);

    for lines in [vec![0], vec![4_001], vec![1, 2, 3, 4], vec![0, 900, 1_030, 3_999, 4_000, 4_001, 4_002], vec![9_999], vec![]] {
        // Act
        let levels = levels_on(&editor, &lines);

        // Assert
        let expected: Vec<_> = whole.iter().copied().filter(|(line, ..)| lines.contains(line)).collect();
        assert_eq!(levels, expected, "lines {lines:?}");
    }
}

proptest! {
    /// Covers BRACKET-020 to BRACKET-022, in texts of many blocks of lines.
    #[test]
    fn levels_on_when_the_text_is_any_should_count_the_pairs_around_each_bracket(
        pieces in collection::vec((sample::select(BRACKETS.chars().collect::<Vec<_>>()), sample::select(vec![0_usize, 0, 1, 200])), 0..40),
    ) {
        // Arrange
        let text = text_of(&pieces);
        let editor = document(&text);
        let lines: Vec<usize> = (0..editor.snapshot().line_count()).collect();

        // Act
        let levels = levels_on(&editor, &lines);

        // Assert
        prop_assert_eq!(levels, levels_of(&text));
    }

    /// Covers BRACKET-003, in texts of many blocks of lines.
    #[test]
    fn pair_at_when_the_text_is_any_should_find_what_a_stack_finds(
        pieces in collection::vec((sample::select(BRACKETS.chars().collect::<Vec<_>>()), sample::select(vec![0_usize, 0, 1, 200])), 0..40),
        replaced in (0_usize..40, 0_usize..40),
        inserted in "[()\\[\\]{}<>\n]{0,6}",
    ) {
        // Arrange
        let text = text_of(&pieces);
        let mut editor = document(&text);
        check_all_places(&editor);
        let place = |piece: usize| pieces.iter().take(piece).map(|(_, breaks)| breaks + 1).sum::<usize>();
        let (first, second) = (place(replaced.0), place(replaced.1));

        // Act
        let edit = TextEdit::new(ByteOffset::new(first.min(second))..ByteOffset::new(first.max(second)), inserted);
        editor.replace_text(vec![edit], None).expect("the edit is in the text");
        color(&mut editor);

        // Assert
        check_all_places(&editor);
    }
}

/// Returns a line of more than a million characters with brackets inside each other and beside each other.
fn very_long_line() -> String {
    format!("{{{}}}", "f(a[0], (b)); ".repeat(80_000))
}

/// Returns the brackets with a level at the bytes `offsets` of the first line of `editor`, each as its place and its level.
fn levels_in_line(editor: &EditorModel, offsets: Range<usize>) -> Vec<(usize, usize)> {
    let levels = editor.brackets().levels_on(&[(LineIndex::new(0), offsets.clone())]);
    levels.into_iter().map(|bracket| (bracket.offset, bracket.level)).filter(|(offset, _)| offsets.contains(offset)).collect()
}

/// Returns `editor` after the brackets were found in the background.
fn with_found_brackets(editor: &EditorModel) {
    if let Some(classification) = editor.brackets_to_find() {
        classification.find_brackets();
    }
}

/// Covers BRACKET-020 and BRACKET-031: a part of a line has the levels that it has in the whole text.
#[test]
fn levels_on_when_only_a_part_of_a_line_is_asked_for_should_give_what_it_has_in_the_whole_text() {
    // Arrange
    let line = format!("{{{}{}]", "([<>)] ".repeat(60), "(".repeat(150));
    let text = format!("({line}\n)");
    let editor = document(&text);
    let whole: Vec<(usize, usize)> = levels_of(&text).into_iter().filter(|(index, ..)| *index == 0).map(|(_, offset, level)| (offset, level)).collect();

    for offsets in [0..text.len(), 0..1, 100..101, 63..190, 400..600, 500..usize::MAX, 9..9, 10_000..10_001] {
        // Act
        let levels = levels_in_line(&editor, offsets.clone());

        // Assert
        let expected: Vec<(usize, usize)> = whole.iter().copied().filter(|(offset, _)| offsets.contains(offset)).collect();
        assert_eq!(levels, expected, "bytes {offsets:?}");
    }
}

/// Covers BRACKET-031: the brackets of a very long line are not looked for when they are asked for, but in the background, and the document has them then.
#[test]
fn levels_on_when_a_line_is_very_long_should_wait_for_the_background() {
    // Arrange
    let text = very_long_line();
    let editor = document(&text);
    let at_first = (levels_in_line(&editor, 0..100), pair_at(&editor, 0), editor.brackets_to_find().is_some());

    // Act
    with_found_brackets(&editor);

    // Assert
    assert_eq!(at_first, (Vec::new(), None, true));
    let middle = 1 + 14 * 40_000;
    assert_eq!(
        levels_in_line(&editor, middle..middle + 14),
        [(1, 1), (3, 2), (5, 2), (8, 2), (10, 2), (11, 1)].map(|(offset, level)| (middle + offset, level))
    );
    assert_eq!((pair_at(&editor, 0), pair_at(&editor, middle + 1)), (Some((0, text.len() - 1)), Some((middle + 1, middle + 11))));
    assert!(editor.brackets_to_find().is_none(), "all are found");
}

/// Covers BRACKET-031: while a very long line is typed in, the brackets keep what was found before, where they are now.
#[test]
fn levels_on_when_a_very_long_line_is_edited_should_keep_the_levels_until_the_brackets_are_found_again() {
    // Arrange
    let text = very_long_line();
    let mut editor = document(&text);
    with_found_brackets(&editor);
    let middle = 1 + 14 * 40_000;
    editor.set_selection(Selection::caret(ByteOffset::new(middle)));

    // Act: a letter is typed, then the inner pair behind it is deleted.
    editor.insert_text("x").expect("the letter can be typed");
    let typed = (levels_in_line(&editor, middle..middle + 15), pair_at(&editor, 0), pair_at(&editor, middle + 2));
    let deletion = vec![TextEdit::new(ByteOffset::new(middle + 4)..ByteOffset::new(middle + 7), String::new())];
    editor.replace_text(deletion, None).expect("the edit applies");
    let deleted = levels_in_line(&editor, middle..middle + 12);

    // Assert
    let expected = [(2, 1), (4, 2), (6, 2), (9, 2), (11, 2), (12, 1)].map(|(offset, level)| (middle + offset, level));
    assert_eq!(typed, (expected.to_vec(), Some((0, text.len())), Some((middle + 2, middle + 12))));
    assert_eq!(deleted, [(2, 1), (6, 2), (8, 2), (9, 1)].map(|(offset, level)| (middle + offset, level)));
    assert!(editor.brackets_to_find().is_some(), "they are looked for again");
}

/// Covers BRACKET-031: an update of the colors of a very long line leaves its levels as they are until the brackets are found again.
#[test]
fn levels_on_when_a_very_long_line_is_classified_again_should_keep_the_levels_meanwhile() {
    // Arrange
    let mut editor = document(&very_long_line());
    with_found_brackets(&editor);
    let before = levels_in_line(&editor, 0..100);

    // Act
    color(&mut editor);

    // Assert
    assert!(before.len() > 5, "the brackets were found: {before:?}");
    assert_eq!((levels_in_line(&editor, 0..100), editor.brackets_to_find().is_some()), (before, true));
}

/// Covers BRACKET-031: a line break in a very long line makes other lines, whose brackets are only known when they were found.
#[test]
fn levels_on_when_a_very_long_line_is_broken_should_wait_for_the_background() {
    // Arrange
    let mut editor = document(&very_long_line());
    with_found_brackets(&editor);
    editor.set_selection(Selection::caret(ByteOffset::new(15)));

    // Act
    editor.replace_text(vec![TextEdit::new(ByteOffset::new(15)..ByteOffset::new(15), "\n".to_owned())], None).expect("the edit applies");
    let at_first = levels_in_line(&editor, 0..15);
    with_found_brackets(&editor);

    // Assert
    assert_eq!((at_first.len(), levels_in_line(&editor, 0..15).len()), (0, 7));
}
