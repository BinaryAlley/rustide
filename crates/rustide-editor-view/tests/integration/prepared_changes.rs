//! Integration tests for changes of very many places in an open document, which are worked out in the background and put in place at once (AGENTS.md rule 24).

use rustide_commands::CommandOutcome;
use rustide_editor::PreparedChange;
use rustide_text::{ByteOffset, TextEdit};
use rustide_user_interface::{DocumentEntry, UndoDirection};

use crate::editor_fixture::EditorFixture;

/// What every line of the text is.
const LINE: &str = "cart rolls\n";

/// How many lines the text has: so many that the step keeps what is on its other side.
const LINE_COUNT: usize = 8_000;

/// Returns the document that is open in `fixture`.
pub(crate) fn entry(fixture: &EditorFixture) -> Option<DocumentEntry> {
    fixture.context.read(|app| fixture.documents.read(app).active().cloned())
}

/// Returns the change that puts `text` in the place of every "cart" in the document `entry` as it is now.
pub(crate) fn replacing_all(fixture: &EditorFixture, entry: &DocumentEntry, text: &str) -> Option<PreparedChange> {
    let document = fixture.context.read(|app| entry.text_to_change(app))?;
    let found = document.snapshot().to_text();
    let edits = found.match_indices("cart").map(|(start, word)| TextEdit::new(ByteOffset::new(start)..ByteOffset::new(start + word.len()), text));
    document.change(edits.collect()).ok()
}

#[test]
fn put_change_when_the_document_is_the_same_should_be_one_step() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let text = LINE.repeat(LINE_COUNT);
    fixture.open("Shelf.txt", &text).expect("the file opens");
    let document = entry(&fixture).expect("a document is open");
    let change = replacing_all(&fixture, &document, "wagon").expect("the edits fit");
    let is_taken = fixture.context.read(|app| document.takes_change(&change, app));

    // Act
    let made = fixture.context.update(|app| document.put_change(change, "Replace All".into(), app));

    // Assert
    let changed = text.replace("cart", "wagon");
    assert!(is_taken && made.is_ok_and(|step| step.is_some()));
    assert_eq!(fixture.text(), changed);
    assert_eq!(fixture.context.read(|app| document.step_names(UndoDirection::Undo, 0..9, app)), ["Replace All"]);
    assert_eq!(fixture.run("edit.undo", &[]), CommandOutcome::Completed);
    assert_eq!(fixture.text(), text);
    assert_eq!(fixture.run("edit.redo", &[]), CommandOutcome::Completed);
    assert_eq!(fixture.text(), changed);
}

#[test]
fn put_change_when_the_document_was_edited_meanwhile_should_change_nothing() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Shelf.txt", LINE).expect("the file opens");
    let document = entry(&fixture).expect("a document is open");
    let change = replacing_all(&fixture, &document, "wagon").expect("the edits fit");
    fixture.type_text("a ");

    // Act
    let is_taken = fixture.context.read(|app| document.takes_change(&change, app));
    let made = fixture.context.update(|app| document.put_change(change, "Replace All".into(), app));

    // Assert
    assert!(!is_taken && made.is_err());
    assert_eq!(fixture.text(), format!("a {LINE}"));
}
