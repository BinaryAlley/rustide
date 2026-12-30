//! Integration tests for Restore Closed Tab with a real editor (DOCWELL-060).

use rustide_commands::CommandOutcome;

use crate::editor_fixture::EditorFixture;

/// Covers DOCWELL-060: the file that comes back has its caret where it was.
#[test]
fn run_when_a_closed_file_is_restored_should_put_the_caret_where_it_was() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell starts");
    fixture.open("notes.txt", "alpha\nbeta\ngamma\n").expect("the file opens");
    fixture.run("editor.set-selection", &[("anchor", "8"), ("head", "8")]);
    let before = fixture.selection();
    fixture.run("window.close-document", &[]);

    // Act
    let outcome = fixture.run("window.restore-closed-tab", &[]);

    // Assert
    assert_eq!((outcome, fixture.selection()), (CommandOutcome::Completed, before));
}
