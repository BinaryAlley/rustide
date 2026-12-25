//! Integration tests for editing a text with placeholders for characters that cannot be seen (specs/editor/invisible-characters.md).

use rustide_editor::{EditorModel, EditorSettings, InvisibleCharacters, Movement, Selection, SelectionMode, visual_column};
use rustide_text::{ByteOffset, LineEnding, LineIndex};

/// Returns a model of `text` that shows the characters that turn the direction of text when `is_shown` says so.
fn model_of(text: &str, is_shown: bool) -> EditorModel {
    let invisible_characters = InvisibleCharacters { should_show_bidirectional_controls: is_shown, ..InvisibleCharacters::default() };
    EditorModel::new(text, LineEnding::LineFeed, EditorSettings { invisible_characters, ..EditorSettings::default() })
}

/// Puts the caret of `model` at the byte `offset`.
fn put_caret(model: &mut EditorModel, offset: usize) {
    model.set_selection(Selection::caret(ByteOffset::new(offset)));
}

/// Returns the byte that the caret of `model` is at.
fn caret(model: &EditorModel) -> usize {
    model.selection().head.get()
}

/// Covers INVISCHAR-030 and INVISCHAR-032: a placeholder is one character for the arrow keys, Backspace, Del and the character number.
#[test]
fn move_caret_when_a_placeholder_is_in_the_way_should_pass_it_in_one_step() {
    // Arrange: the control character is the three bytes from 1 to 4.
    let mut model = model_of("a\u{202e}b", true);
    put_caret(&mut model, 1);

    // Act
    model.move_caret(Movement::Right, SelectionMode::Move);
    let behind = (caret(&model), model.caret_character_column());
    model.move_caret(Movement::Left, SelectionMode::Move);
    let before = caret(&model);
    model.delete_forward().expect("the character can be deleted");
    let deleted_forward = model.snapshot().to_text();
    let mut other = model_of("a\u{202e}b", true);
    put_caret(&mut other, 4);
    other.delete_backward().expect("the character can be deleted");

    // Assert
    assert_eq!((behind, before), ((4, 2), 1));
    assert_eq!((deleted_forward.as_str(), other.snapshot().to_text().as_str()), ("ab", "ab"));
}

/// Covers INVISCHAR-031: up and down keep the column that is drawn, and a rectangle of carets stands where it is drawn.
#[test]
fn move_caret_when_a_line_has_a_placeholder_should_keep_the_drawn_column() {
    // Arrange: the "b" of the first line is drawn at column 7, behind the six letters of the placeholder.
    let mut model = model_of("a\u{202e}b\n0123456789\n", true);
    put_caret(&mut model, 4);
    let layout = model.settings().column_layout();

    // Act
    model.move_caret(Movement::Down, SelectionMode::Move);
    let below = visual_column(&model.snapshot(), model.selection().head, layout);
    model.move_caret(Movement::Up, SelectionMode::Move);
    let back = caret(&model);
    model.select_column_rectangle((LineIndex::new(0), 7), (LineIndex::new(1), 8));

    // Assert
    assert_eq!((below, back), (7, 4));
    let copied: Vec<String> =
        model.selections().all().filter_map(|selection| model.snapshot().text_in(selection.range()).ok().map(|text| text.to_string())).collect();
    assert_eq!(copied, ["b", "7"]);
}

/// Covers INVISCHAR-032: what is copied and what Tab writes are the same with the placeholders as without them.
#[test]
fn copy_and_indent_when_a_line_has_a_placeholder_should_do_the_same_as_without_it() {
    for is_shown in [false, true] {
        // Arrange
        let mut model = model_of("a\u{202e}b", is_shown);

        // Act
        model.select_all();
        let copied = model.copy();
        put_caret(&mut model, 4);
        model.indent().expect("spaces can be inserted");

        // Assert
        assert_eq!(copied.text, "a\u{202e}b", "shown: {is_shown}");
        assert_eq!(model.snapshot().to_text(), "a\u{202e}  b", "shown: {is_shown}");
    }
}

/// Covers INVISCHAR-031 and INVISCHAR-040: the widest line follows the setting, in a short text at once and in a long one when its lines were measured, also
/// after edits.
#[test]
fn show_invisible_characters_when_it_changes_should_measure_the_lines_anew() {
    for filler in [0, 20_000] {
        // Arrange
        let text = format!("{}abc\u{202e}\u{202e}def", "x\n".repeat(filler));
        let shown = |is_on| InvisibleCharacters { should_show_bidirectional_controls: is_on, ..InvisibleCharacters::default() };
        let measure = |model: &mut EditorModel| {
            if let Some(measuring) = model.line_measuring() {
                model.finish_line_measuring(measuring.measure());
            }
            model.widest_columns()
        };
        let mut model = model_of(&text, false);
        let before = measure(&mut model);
        let prepared = model.text_to_change().change(Vec::new()).expect("an empty change can be prepared");

        // Act
        model.show_invisible_characters(shown(true));
        let is_still_taken = model.takes(&prepared);
        let with_placeholders = measure(&mut model);
        put_caret(&mut model, 0);
        model.insert_text("\u{2066}").expect("the text can be inserted");
        let line_of_the_edit = visual_column(&model.snapshot(), ByteOffset::new(3), model.settings().column_layout());
        model.show_invisible_characters(shown(false));
        let after = measure(&mut model);

        // Assert
        assert_eq!((before, with_placeholders), (8, 18), "lines before it: {filler}");
        assert_eq!(line_of_the_edit, 6, "lines before it: {filler}");
        assert_eq!(after, if filler == 0 { 9 } else { 8 }, "lines before it: {filler}");
        assert!(!is_still_taken, "a change that was prepared with the old widths is not put in place");
    }
}

/// Covers INVISCHAR-002: white space that is shown takes no more room than white space that is not, so nothing is measured again.
#[test]
fn show_invisible_characters_when_only_white_space_changes_should_leave_the_columns_alone() {
    // Arrange
    let mut model = model_of(&"a\tb \n".repeat(20_000), true);
    let measuring = model.line_measuring().expect("a long text is measured in the background");
    model.finish_line_measuring(measuring.measure());
    let before = model.widest_columns();

    // Act
    model.show_invisible_characters(InvisibleCharacters { should_show_white_space: true, ..model.settings().invisible_characters });

    // Assert
    assert_eq!(model.widest_columns(), before);
    assert!(model.line_measuring().is_none(), "nothing has to be measured again");
}
