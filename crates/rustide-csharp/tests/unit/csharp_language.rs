//! Unit tests for [`register_csharp`].

use std::{fs, time::Duration};

use gpui::{Entity, TestAppContext};
use rustide_editor_view::EditorView;
use rustide_host_protocol::MessageToHost;
use rustide_text::LineIndex;
use rustide_theme::Theme;
use rustide_user_interface::{ActiveTheme, LanguageHost, StatusMessage};
use rustide_workspace::fixtures::FakeLanguageHost;

use crate::register_csharp;

/// How long the test lets the editor load and classify an opened file.
const CLASSIFICATION_WAIT: Duration = Duration::from_millis(500);

/// A line of C# of our own, which a C# classifier always classifies.
const CSHARP_LINE: &str = "class Shelf { int count = 1; }\n";

/// Returns whether the first line of the file open in `view` has been classified.
fn is_first_line_classified(context: &TestAppContext, view: &Entity<EditorView>) -> bool {
    context.read(|app| view.read(app).model().is_some_and(|model| !model.classifications().spans_on_line(LineIndex::new(0)).is_empty()))
}

#[test]
fn register_csharp_when_called_should_classify_csharp_files_in_any_case_and_no_others() {
    // Arrange
    let context = TestAppContext::single();
    context.update(|app| {
        app.set_global(ActiveTheme(Theme::dark()));
        app.set_global(StatusMessage::default());
    });
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let cases = [
        ("a `.cs` file", "Shelf.cs", true),
        ("a `.csx` script", "Script.csx", true),
        ("a `.CS` file", "Upper.CS", true),
        ("a `.Csx` script", "Mixed.Csx", true),
        ("a text file", "notes.txt", false),
        ("a file without an extension", "Makefile", false),
        ("a file whose name only contains `.cs`", "Shelf.cs.bak", false),
        ("a file of another brace language", "shelf.rs", false),
    ];
    for (_, name, _) in cases {
        fs::write(folder.path().join(name), CSHARP_LINE).expect("the file can be written");
    }

    // Act
    let registered = context.update(register_csharp);

    // Assert
    assert_eq!(registered, Ok(()));
    for (case, name, is_csharp) in cases {
        let view = context.update(|app| EditorView::open(folder.path().join(name), app));
        context.executor().advance_clock(CLASSIFICATION_WAIT);
        context.run_until_parked();
        assert!(context.read(|app| view.read(app).model().is_some()), "case: {case}: the file is open");
        assert_eq!(is_first_line_classified(&context, &view), is_csharp, "case: {case}");
    }
}

/// Covers SYNTAX-003.
#[test]
fn register_csharp_when_a_language_host_is_set_should_mirror_opened_csharp_files_to_it() {
    // Arrange
    let context = TestAppContext::single();
    let fake_host = FakeLanguageHost::default();
    context.update(|app| {
        app.set_global(ActiveTheme(Theme::dark()));
        app.set_global(StatusMessage::default());
        LanguageHost::set(app, fake_host.client());
    });
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Shelf.cs");
    fs::write(&path, CSHARP_LINE).expect("the file can be written");

    // Act
    let registered = context.update(register_csharp);

    // Assert
    assert_eq!(registered, Ok(()));
    let _view = context.update(|app| EditorView::open(path.clone(), app));
    context.executor().advance_clock(CLASSIFICATION_WAIT);
    context.run_until_parked();
    let mut host = fake_host.next_start().expect("opening a C# file sends the language host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let message = host.receive_until(|message| matches!(message, MessageToHost::DocumentOpenedNotification(_)));
    assert!(
        matches!(&message, Some(MessageToHost::DocumentOpenedNotification(opened)) if opened.path == path.to_string_lossy() && opened.text == CSHARP_LINE),
        "received: {message:?}"
    );
}
