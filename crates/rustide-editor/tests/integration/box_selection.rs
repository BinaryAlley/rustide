//! Integration tests for rectangles that are edited as one box instead of with a caret for each line (EDITOR-144).

use rustide_editor::{CopiedText, EditorModel, EditorSettings, Movement, PaneCarets, RectangleEditing, Selection, SelectionMode};
use rustide_text::{ByteOffset, LineEnding, LineIndex};

/// Returns a model of `text` whose rectangles are edited as `editing` says.
fn model(text: &str, editing: RectangleEditing) -> EditorModel {
    let mut model = EditorModel::new(text, LineEnding::LineFeed, EditorSettings::default());
    model.set_rectangle_editing(editing);
    model
}

/// Selects the rectangle from the line and column `anchor` to `head`.
fn select(model: &mut EditorModel, anchor: (usize, usize), head: (usize, usize)) {
    model.select_column_rectangle((LineIndex::new(anchor.0), anchor.1), (LineIndex::new(head.0), head.1));
}

/// Returns the text of `model`.
fn text_of(model: &EditorModel) -> String {
    model.snapshot().to_text()
}

/// Puts the one caret of `model` at `offset`.
fn put_caret(model: &mut EditorModel, offset: usize) {
    model.set_selection(Selection::caret(ByteOffset::new(offset)));
}

/// Covers EDITOR-144: every movement of the caret leaves the box and goes on with one caret; without the setting the carets all move.
#[test]
fn move_caret_when_a_box_is_selected_should_leave_a_single_caret() {
    for (movement, mode) in [
        (Movement::Left, SelectionMode::Move),
        (Movement::Down, SelectionMode::Move),
        (Movement::LineEnd, SelectionMode::Move),
        (Movement::Right, SelectionMode::Extend),
    ] {
        // Arrange
        let [mut boxed, mut with_carets] = [RectangleEditing::Box, RectangleEditing::Carets].map(|editing| model("abcd\nabcd\nabcd\nabcd", editing));
        select(&mut boxed, (0, 1), (2, 3));
        select(&mut with_carets, (0, 1), (2, 3));

        // Act
        let (was_box, was_box_without) = (boxed.has_box(), with_carets.has_box());
        boxed.move_caret(movement, mode);
        with_carets.move_caret(movement, mode);

        // Assert
        assert_eq!((was_box, was_box_without), (true, false), "{movement:?}");
        assert_eq!((boxed.selections().count(), boxed.has_box()), (1, false), "{movement:?}");
        assert_eq!(with_carets.selections().count(), 3, "{movement:?}");
    }
}

/// Covers EDITOR-144: what is typed goes on every line of the box, which stays one, and is one step to undo.
#[test]
fn insert_text_when_a_box_is_selected_should_type_on_every_line_and_keep_the_box() {
    // Arrange
    let mut editor = model("abcd\nabcd\nabcd", RectangleEditing::Box);
    select(&mut editor, (0, 1), (2, 3));

    // Act
    editor.insert_text("x").expect("the edit applies");
    let (typed, is_box) = (text_of(&editor), editor.has_box());
    editor.move_caret(Movement::Right, SelectionMode::Move);
    let count = editor.selections().count();
    editor.undo().expect("the edit is undone");

    // Assert
    assert_eq!((typed.as_str(), is_box, count), ("axd\naxd\naxd", true, 1));
    assert_eq!(text_of(&editor), "abcd\nabcd\nabcd");
}

/// Covers EDITOR-144 and EDITOR-101: a box is copied with a line for each of its rows, also for those behind the end of their line, which several carets leave
/// out.
#[test]
fn copy_when_a_row_of_the_box_is_empty_should_keep_its_line() {
    for (editing, expected) in [(RectangleEditing::Box, "bc\n\nbc"), (RectangleEditing::Carets, "bc\nbc")] {
        // Arrange
        let mut editor = model("abcd\n\nabcd", editing);
        select(&mut editor, (0, 1), (2, 3));

        // Act
        let copied = editor.copy();

        // Assert
        assert_eq!(copied, CopiedText { text: expected.to_owned(), is_whole_line: false }, "{editing:?}");
    }
}

/// Covers EDITOR-144: a copied box is pasted as a box, from the caret down: into the lines below, which are filled up with spaces, and into new lines when the
/// text ends. What stands behind the caret stays in one column. It is one step to undo, with one caret behind the box after it.
#[test]
fn paste_box_when_there_is_one_caret_should_put_each_row_on_a_line_of_its_own() {
    let cases = [
        ("into the lines below", "abcd\nabcd\nabcd", 1, "12\n34", "a12bcd\na34bcd\nabcd"),
        ("shorter lines", "abcd\n\nab", 3, "12\n34\n56", "abc12d\n   34\nab 56"),
        ("a shorter row", "abcd\nabcd", 1, "123\n4", "a123bcd\na4  bcd"),
        ("the end of the text", "abcd", 2, "12\n34\n56", "ab12cd\n  34\n  56"),
        ("the end of the text at its last character", "ab", 2, "12\n34", "ab12\n  34"),
        ("behind a tab", "\tx\n\tx", 1, "12\n34", "\t12x\n\t34x"),
        ("characters of several bytes", "äöü\näöü", 2, "ß\nß", "äßöü\näßöü"),
        ("one row", "abcd\nabcd", 1, "12", "a12bcd\nabcd"),
    ];
    for (case, text, offset, copied, expected) in cases {
        // Arrange
        let mut editor = model(text, RectangleEditing::Box);
        put_caret(&mut editor, offset);

        // Act
        editor.paste_box(&CopiedText { text: copied.to_owned(), is_whole_line: false }).expect("the edit applies");
        let (pasted, count) = (text_of(&editor), editor.selections().count());
        editor.undo().expect("the edit is undone");

        // Assert
        assert_eq!((pasted.as_str(), count), (expected, 1), "{case}");
        assert_eq!(text_of(&editor), text, "{case}: one step to undo");
    }
}

/// Covers EDITOR-144: the caret stands behind the last row of what was pasted.
#[test]
fn paste_box_when_it_is_done_should_leave_the_caret_behind_the_last_row() {
    // Arrange
    let mut editor = model("abcd\nabcd", RectangleEditing::Box);
    put_caret(&mut editor, 1);

    // Act
    editor.paste_box(&CopiedText { text: "12\n34".to_owned(), is_whole_line: false }).expect("the edit applies");

    // Assert
    assert_eq!((text_of(&editor).as_str(), editor.selection()), ("a12bcd\na34bcd", Selection::caret(ByteOffset::new(10))));
}

/// Covers EDITOR-144: a copied box takes the place of the box that is selected, also of one with fewer or more lines.
#[test]
fn paste_box_when_a_box_is_selected_should_take_its_place() {
    for (copied, expected) in [("1\n2", "a1d\na2d\nabcd"), ("1\n2\n3", "a1d\na2d\na3bcd"), ("1", "a1d\nad\nabcd")] {
        // Arrange
        let mut editor = model("abcd\nabcd\nabcd", RectangleEditing::Box);
        select(&mut editor, (0, 1), (1, 3));

        // Act
        editor.paste_box(&CopiedText { text: copied.to_owned(), is_whole_line: false }).expect("the edit applies");

        // Assert
        assert_eq!(text_of(&editor), expected, "{copied:?}");
    }
}

/// Covers EDITOR-144 and EDITOR-101: carets that are no box get what several carets always get.
#[test]
fn paste_box_when_there_are_several_carets_should_paste_at_each_of_them() {
    // Arrange
    let mut editor = model("a\nb", RectangleEditing::Box);
    put_caret(&mut editor, 1);
    editor.add_selection(Selection::caret(ByteOffset::new(3)));

    // Act
    editor.paste_box(&CopiedText { text: "1\n2\n3".to_owned(), is_whole_line: false }).expect("the edit applies");

    // Assert
    assert_eq!(text_of(&editor), "a1\n2\n3\nb1\n2\n3");
}

/// Covers EDITOR-144: a rectangle that is selected follows the setting at once, in both directions.
#[test]
fn set_rectangle_editing_when_a_rectangle_is_selected_should_count_for_it() {
    // Arrange
    let mut editor = model("abcd\nabcd", RectangleEditing::Carets);
    select(&mut editor, (0, 1), (1, 3));

    // Act
    let seen = [RectangleEditing::Box, RectangleEditing::Carets, RectangleEditing::Box].map(|editing| {
        editor.set_rectangle_editing(editing);
        editor.has_box()
    });

    // Assert
    assert_eq!(seen, [true, false, true]);
}

/// Covers EDITOR-144 and SPLIT-012: a box stays with its pane.
#[test]
fn exchange_carets_when_a_pane_has_a_box_should_keep_it_with_the_pane() {
    // Arrange
    let mut editor = model("abcd\nabcd", RectangleEditing::Box);
    select(&mut editor, (0, 1), (1, 3));
    let mut other = PaneCarets::at_start(editor.version());

    // Act
    editor.exchange_carets(&mut other);
    editor.add_selection(Selection::caret(ByteOffset::new(3)));
    let in_the_other_pane = editor.has_box();
    editor.exchange_carets(&mut other);

    // Assert
    assert_eq!((in_the_other_pane, editor.has_box()), (false, true));
}
