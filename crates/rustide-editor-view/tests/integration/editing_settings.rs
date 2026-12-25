//! Integration tests for the settings of the page Text Editor > General that say how the text is selected, copied and typed over (OPTEDITOR-001).

use std::path::Path;

use gpui::{ClipboardItem, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point, point, px};
use rustide_commands::CommandOutcome;
use rustide_editor::BracketPair;
use serde_json::json;

use crate::{
    editor_fixture::EditorFixture,
    text_surface_shell::{SurfaceShell, place_of},
};

/// Whether Cut and Copy take the line of the caret when nothing is selected.
const CUT_OR_COPY_LINE: &str = "editor.cut-or-copy-line-without-selection";

/// Whether a quote or bracket typed over a selection goes around it.
const SURROUND_SELECTIONS: &str = "editor.surround-selections";

/// Whether a double click selects a part of a name.
const SELECT_SUBWORD: &str = "editor.select-subword-on-double-click";

/// The pairs of the files in these tests.
const PAIRS: &[BracketPair] = &[BracketPair { open: '(', close: ')' }, BracketPair { open: '"', close: '"' }];

/// Returns whether `path` is a C# file.
fn is_csharp_file(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension == "cs")
}

/// Returns the text of the clipboard.
fn clipboard(fixture: &EditorFixture) -> Option<String> {
    fixture.context.read_from_clipboard().and_then(|item| item.text())
}

/// Selects the text from `anchor` to `head`.
fn select(fixture: &EditorFixture, anchor: usize, head: usize) {
    fixture.run("editor.set-selection", &[("anchor", &anchor.to_string()), ("head", &head.to_string())]);
}

/// Double-clicks at `position`, and returns the text that is selected then.
fn double_click(shell: &mut SurfaceShell, position: Point<Pixels>) -> String {
    let modifiers = Modifiers::default();
    for click_count in 1..=2 {
        shell.window.simulate_event(MouseDownEvent { button: MouseButton::Left, position, modifiers, click_count, first_mouse: false });
        shell.window.simulate_event(MouseUpEvent { button: MouseButton::Left, position, modifiers, click_count });
    }
    shell.draw();
    let (anchor, head) = shell.fixture.selection();
    let offset = |place: u64| usize::try_from(place).unwrap_or(usize::MAX);
    shell.fixture.text().get(offset(anchor)..offset(head)).unwrap_or_default().to_owned()
}

/// Covers EDITOR-071: without the setting, Cut and Copy with nothing selected refuse, and leave the text and the clipboard as they are.
#[test]
fn cut_and_copy_when_nothing_is_selected_and_the_setting_is_off_should_refuse_and_change_nothing() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Note.txt", "one\ntwo\n").expect("the file opens");
    fixture.choose_setting(CUT_OR_COPY_LINE, json!(false));
    fixture.context.write_to_clipboard(ClipboardItem::new_string("before".to_owned()));

    for id in ["edit.cut", "edit.copy"] {
        // Act
        let outcome = fixture.run(id, &[]);

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if !message.is_empty()), "{id}: {outcome:?}");
        assert_eq!((fixture.text(), clipboard(&fixture)), ("one\ntwo\n".to_owned(), Some("before".to_owned())), "{id}");
    }
}

/// Covers EDITOR-071: the setting changes nothing for text that is selected, and it takes the line again as soon as it is back on.
#[test]
fn cut_and_copy_when_the_setting_changes_should_still_take_the_selection_and_take_the_line_only_with_it() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Note.txt", "one\ntwo\n").expect("the file opens");
    fixture.choose_setting(CUT_OR_COPY_LINE, json!(false));

    // Act
    select(&fixture, 0, 2);
    let copied = (fixture.run("edit.copy", &[]), clipboard(&fixture));
    let cut = (fixture.run("edit.cut", &[]), clipboard(&fixture), fixture.text());
    fixture.choose_setting(CUT_OR_COPY_LINE, json!(true));
    let line = (fixture.run("edit.cut", &[]), clipboard(&fixture), fixture.text());

    // Assert
    assert_eq!(copied, (CommandOutcome::Completed, Some("on".to_owned())));
    assert_eq!(cut, (CommandOutcome::Completed, Some("on".to_owned()), "e\ntwo\n".to_owned()));
    assert_eq!(line, (CommandOutcome::Completed, Some("e\n".to_owned()), "two\n".to_owned()));
}

/// Covers EDITOR-071 and EDITOR-072: Line Cut is about the line, so it takes it whatever the setting says.
#[test]
fn line_cut_when_the_setting_is_off_should_take_the_line() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Note.txt", "one\ntwo\n").expect("the file opens");
    fixture.choose_setting(CUT_OR_COPY_LINE, json!(false));

    // Act
    let outcome = fixture.run("edit.line-cut", &[]);

    // Assert
    assert_eq!((outcome, clipboard(&fixture), fixture.text()), (CommandOutcome::Completed, Some("one\n".to_owned()), "two\n".to_owned()));
}

/// Covers EDITOR-124: a quote or bracket typed over a selection goes around it with the setting and takes its place without it, also in a document that
/// opens later, while a pair is still inserted where nothing is selected.
#[test]
fn insert_text_when_a_selection_is_typed_over_should_surround_it_only_with_the_setting() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.register_editing(is_csharp_file, None, Some(PAIRS));
    fixture.open("First.cs", "name").expect("the file opens");
    let type_over = |typed: &str| {
        select(&fixture, 0, 4);
        fixture.run("editor.insert-text", &[("text", typed)]);
        let text = fixture.text();
        fixture.run("edit.undo", &[]);
        text
    };

    // Act
    let with = [type_over("("), type_over("\"")];
    fixture.choose_setting(SURROUND_SELECTIONS, json!(false));
    let without = [type_over("("), type_over("\"")];
    fixture.open("Second.cs", "name").expect("the file opens");
    let in_a_later_one = type_over("(");
    select(&fixture, 4, 4);
    fixture.run("editor.insert-text", &[("text", "(")]);
    let pair = fixture.text();
    fixture.run("edit.undo", &[]);
    fixture.run("edit.undo", &[]);
    fixture.choose_setting(SURROUND_SELECTIONS, json!(true));

    // Assert
    assert_eq!(with, ["(name)", "\"name\""]);
    assert_eq!(without, ["(", "\""]);
    assert_eq!((in_a_later_one.as_str(), pair.as_str()), ("(", "name()"));
    assert_eq!(type_over("("), "(name)", "the setting holds at once when it is back on");
}

/// Covers EDITOR-060: a double click selects the word, and with the setting only the part of it under the pointer, wherever on the character that is.
#[test]
fn double_click_when_the_name_has_parts_should_select_the_part_under_the_pointer_only_with_the_setting() {
    // Arrange
    let text = "var ReadXMLFile_name2 = 1;\n";
    let cases = [
        ("a part in the middle", "XML", "XML"),
        ("the first letter of a part", "File_", "File"),
        ("the last letter before another part", "dXML", "Read"),
        ("the line between two parts", "_name", "_"),
        ("a part with a digit", "me2 ", "name2"),
        ("a word without parts", "ar Read", "var"),
        ("punctuation", "= 1", "="),
    ];
    let mut shell = SurfaceShell::new("Names.txt", text).expect("the document opens");

    for (case, at, part) in cases {
        let start = text.find(at).expect("the text has the place");
        let middle = place_of(&mut shell, start..start + 1);
        // Less than half of a character, so that all three places are on the same one.
        let aside = px(2.0);

        // Act
        shell.fixture.choose_setting(SELECT_SUBWORD, json!(false));
        let word = double_click(&mut shell, point(middle.x - aside, middle.y));
        shell.fixture.choose_setting(SELECT_SUBWORD, json!(true));
        let parts = [-aside, px(0.0), aside].map(|shift| double_click(&mut shell, point(middle.x + shift, middle.y)));

        // Assert
        assert!(word.contains(part) && word == word.trim(), "{case}: {word:?}");
        assert_eq!(parts, [part, part, part], "{case}");
    }
}
