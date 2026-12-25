//! Integration tests for putting the text of the disk into an open document: what stays where it is, and what comes back with Undo
//! (specs/shell/changes-outside.md).

use gpui::Entity;
use rustide_commands::CommandOutcome;
use rustide_editor_view::EditorView;
use rustide_text::{LineComparison, LineEnding, LineIndex, TextEncoding, TextSnapshot, TextVersion, edits_between};
use rustide_user_interface::{DocumentView, TextFromDisk, UndoDirection};
use serde_json::{Value, json};

use crate::editor_fixture::EditorFixture;

/// Returns the document that is open in `fixture`.
fn editor(fixture: &EditorFixture) -> Option<Entity<EditorView>> {
    fixture.context.read(|app| fixture.documents.read(app).active()?.view().clone().downcast().ok())
}

/// Returns what makes the text of the open document into `text`, as a file holds it in `encoding`.
fn text_of_disk(fixture: &EditorFixture, editor: &Entity<EditorView>, text: &str, encoding: TextEncoding) -> Option<TextFromDisk> {
    let before = fixture.context.read(|app| editor.read(app).text_to_change())?;
    let after = TextSnapshot::new(text, TextVersion::default());
    let comparison = LineComparison::new(before.snapshot(), &after);
    let now_at = |line: usize| comparison.rows().iter().find(|row| row.is_equal && row.left == Some(LineIndex::new(line))).and_then(|row| row.right);
    let kept_lines = (0..before.snapshot().line_count()).map(now_at).collect();
    let edits = edits_between(before.snapshot(), &after, &comparison);
    let change = before.change(edits).ok()?;
    Some(TextFromDisk { change, encoding, line_ending: LineEnding::detect(text), kept_lines })
}

/// Puts `text` in place.
///
/// # Errors
///
/// Returns why the document did not take it.
pub(crate) fn load(fixture: &EditorFixture, text: &str, encoding: TextEncoding) -> Result<(), String> {
    let editor = editor(fixture).ok_or("no document is open")?;
    let loaded = text_of_disk(fixture, &editor, text, encoding).ok_or("the edits do not fit")?;
    fixture.context.update(|app| editor.update(app, |view, context| view.take_from_disk(loaded, context)))
}

/// Returns the parts of the state of the open document that `names` name.
fn shown<const COUNT: usize>(fixture: &EditorFixture, names: [&str; COUNT]) -> [Value; COUNT] {
    let state = editor(fixture).map_or_default(|editor| fixture.context.read(|app| editor.read(app).state(app)));
    names.map(|name| state.get(name).cloned().unwrap_or_default())
}

/// Covers OUTSIDE-013, OUTSIDE-014 and OUTSIDE-016: encoding and line breaks come with the text, and go and come again with the step.
#[test]
fn take_from_disk_when_undone_and_redone_should_bring_the_encoding_and_the_line_breaks_along() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Shelf.txt", "one\r\ntwo\r\n").expect("the file opens");
    let kind = |opened: &EditorFixture| shown(opened, ["encoding", "lineEnding"]);
    let is_dirty = |opened: &EditorFixture| editor(opened).is_some_and(|view| opened.context.read(|app| view.read(app).is_dirty()));
    let before = kind(&fixture);

    // Act
    let loaded = load(&fixture, "one\nthree\n", TextEncoding::Utf16LittleEndian);

    // Assert
    let after = [json!("UTF-16 LE"), json!("LF")];
    assert_eq!((loaded, fixture.text().as_str(), is_dirty(&fixture)), (Ok(()), "one\nthree\n", false));
    assert_eq!((kind(&fixture), before.clone()), (after.clone(), [json!("UTF-8"), json!("CRLF")]));
    let names = editor(&fixture).map(|view| fixture.context.read(|app| view.read(app).step_names(UndoDirection::Undo, 0..9)));
    assert_eq!(names, Some(vec!["Load from Disk".into()]));
    assert_eq!(fixture.run("edit.undo", &[]), CommandOutcome::Completed);
    assert_eq!((kind(&fixture), fixture.text().as_str(), is_dirty(&fixture)), (before, "one\r\ntwo\r\n", true));
    assert_eq!(fixture.run("edit.redo", &[]), CommandOutcome::Completed);
    assert_eq!((kind(&fixture), is_dirty(&fixture)), (after, false));
}

/// Covers OUTSIDE-012: the first line in view that is still there stays at its place, and without one the number of the line at the top counts.
#[test]
fn take_from_disk_when_the_view_is_scrolled_should_leave_the_lines_where_they_are() {
    let lines = |word: &str, count: usize| (1..=count).flat_map(|number| [word.to_owned(), format!(" {number}\n")]).collect::<String>();
    let old = lines("line", 200);
    let cases = [
        ("lines above", format!("{}{old}", lines("new", 10)), 31),
        ("lines at the end", format!("{old}{}", lines("new", 300)), 21),
        ("the first line in view goes", old.replace("line 21\n", ""), 20),
        ("no line is left", lines("other", 200), 21),
    ];
    for (case, text, expected) in cases {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");
        fixture.open("Shelf.txt", &old).expect("the file opens");
        for _ in 0..20 {
            fixture.run("editor.scroll-line-down", &[]);
        }

        // Act
        let loaded = load(&fixture, &text, TextEncoding::Utf8);

        // Assert
        assert_eq!((loaded, shown(&fixture, ["firstVisibleLine"])), (Ok(()), [json!(expected)]), "{case}");
    }
}

/// Covers OUTSIDE-026: what was worked out for an older text is not put over what was typed since.
#[test]
fn take_from_disk_when_the_text_was_edited_since_should_change_nothing() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Shelf.txt", "one\n").expect("the file opens");
    let view = editor(&fixture).expect("a document is open");
    let loaded = text_of_disk(&fixture, &view, "two\n", TextEncoding::Utf16BigEndian).expect("the edits fit");
    fixture.type_text("x");

    // Act
    let taken = fixture.context.update(|app| view.update(app, |document, context| document.take_from_disk(loaded, context)));

    // Assert
    assert!(taken.is_err());
    assert_eq!((fixture.text().as_str(), shown(&fixture, ["encoding"])), ("xone\n", [json!("UTF-8")]));
}

/// Covers OUTSIDE-030: a document whose file is gone from the disk keeps its text and counts as changed, so that saving writes it again.
#[test]
fn mark_file_missing_when_called_should_keep_the_text_and_count_as_changed() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Shelf.txt", "one\ntwo\n").expect("the file opens");
    let editor = editor(&fixture).expect("the document is open");
    let before = (fixture.text(), fixture.context.read(|app| editor.read(app).is_dirty()));

    // Act
    fixture.context.update(|app| editor.update(app, DocumentView::mark_file_missing));
    let after = (fixture.text(), fixture.context.read(|app| editor.read(app).is_dirty()));

    // Assert
    assert_eq!(before, ("one\ntwo\n".to_owned(), false));
    assert_eq!(after, ("one\ntwo\n".to_owned(), true), "the text stays and the document counts as changed");
}
