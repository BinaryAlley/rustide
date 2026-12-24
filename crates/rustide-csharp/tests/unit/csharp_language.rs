//! Unit tests for [`register_csharp`].

use std::{fs, time::Duration};

use gpui::{Entity, TestAppContext};
use rustide_editor::Selection;
use rustide_editor_view::{EditorView, new_file_contents_for};
use rustide_host_protocol::MessageToHost;
use rustide_language::NewFilePlace;
use rustide_text::{ByteOffset, LineIndex};
use rustide_theme::Theme;
use rustide_user_interface::{ActiveTheme, LanguageHost, SettingsRegistry, StatusMessage, fixtures::expect_other_threads};
use rustide_workspace::fixtures::FakeLanguageHost;

use crate::{
    namespace_declarations::{NAMESPACE_DECLARATIONS, NamespaceDeclarations},
    register_csharp,
};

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
    expect_other_threads(&context);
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

/// Covers EDITOR-124.
#[test]
fn register_csharp_when_called_should_pair_brackets_and_quotes_in_csharp_files_and_no_others() {
    // Arrange
    let context = TestAppContext::single();
    context.update(|app| {
        app.set_global(ActiveTheme(Theme::dark()));
        app.set_global(StatusMessage::default());
    });
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    for name in ["Shelf.cs", "notes.txt"] {
        fs::write(folder.path().join(name), "x = ;\n").expect("the file can be written");
    }
    let cases = [
        ("a parenthesis in a C# file", "Shelf.cs", "(", "x = ();\n"),
        ("a bracket in a C# file", "Shelf.cs", "[", "x = [];\n"),
        ("a brace in a C# file", "Shelf.cs", "{", "x = {};\n"),
        ("a double quote in a C# file", "Shelf.cs", "\"", "x = \"\";\n"),
        ("an apostrophe in a C# file", "Shelf.cs", "'", "x = '';\n"),
        ("a parenthesis in a text file", "notes.txt", "(", "x = (;\n"),
    ];

    // Act
    let registered = context.update(register_csharp);

    // Assert
    assert_eq!(registered, Ok(()));
    for (case, name, typed, expected) in cases {
        let view = context.update(|app| EditorView::open(folder.path().join(name), app));
        context.executor().advance_clock(CLASSIFICATION_WAIT);
        context.run_until_parked();
        let mut model = context.read(|app| view.read(app).model().cloned()).expect("the file is open");
        model.set_selection(Selection::caret(ByteOffset::new(4)));
        model.insert_text(typed).expect("the edit applies");
        assert_eq!(model.snapshot().to_text(), expected, "case: {case}");
    }
}

/// A method of our own whose `switch` section holds an empty line, line 8 counted from 1, under a label 12 columns deep, in a body
/// whose brace is 8 columns deep.
const SWITCH_SECTION_SAMPLE: &str =
    "class Shelf\n{\n    void Fill(int kind)\n    {\n        switch (kind)\n        {\n            case 1:\n\n                break;\n        }\n    }\n}\n";

/// Covers EDITOR-129 and EDITOR-130.
#[test]
fn register_csharp_when_called_should_indent_an_empty_line_of_a_switch_section_one_level_deeper_than_its_label() {
    // Arrange
    let context = TestAppContext::single();
    context.update(|app| {
        app.set_global(ActiveTheme(Theme::dark()));
        app.set_global(StatusMessage::default());
    });
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Shelf.cs");
    fs::write(&path, SWITCH_SECTION_SAMPLE).expect("the file can be written");

    // Act
    let registered = context.update(register_csharp);

    // Assert
    assert_eq!(registered, Ok(()));
    let view = context.update(|app| EditorView::open(path, app));
    context.executor().advance_clock(CLASSIFICATION_WAIT);
    context.run_until_parked();
    let mut model = context.read(|app| view.read(app).model().cloned()).expect("the file is open");
    let empty_line_start = model.snapshot().line_start(LineIndex::new(7)).expect("the sample has an eighth line");
    model.set_selection(Selection::caret(empty_line_start));
    assert_eq!(model.selections().primary_virtual_space().head, 16);
}

/// A method of our own whose body holds `if (true) {}` at column 8, with the caret's place between the braces at byte 55.
const BRACES_AFTER_STATEMENT_SAMPLE: &str = "class Shelf\n{\n    void Fill()\n    {\n        if (true) {}\n    }\n}\n";

/// Covers EDITOR-127.
#[test]
fn register_csharp_when_called_should_put_an_opening_brace_after_a_statement_on_a_line_of_its_own_in_csharp_files() {
    // Arrange
    let context = TestAppContext::single();
    context.update(|app| {
        app.set_global(ActiveTheme(Theme::dark()));
        app.set_global(StatusMessage::default());
    });
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Shelf.cs");
    fs::write(&path, BRACES_AFTER_STATEMENT_SAMPLE).expect("the file can be written");

    // Act
    let registered = context.update(register_csharp);

    // Assert
    assert_eq!(registered, Ok(()));
    let view = context.update(|app| EditorView::open(path, app));
    context.executor().advance_clock(CLASSIFICATION_WAIT);
    context.run_until_parked();
    let mut model = context.read(|app| view.read(app).model().cloned()).expect("the file is open");
    model.set_selection(Selection::caret(ByteOffset::new(55)));
    model.insert_newline().expect("the edit applies");
    assert_eq!(model.snapshot().to_text(), "class Shelf\n{\n    void Fill()\n    {\n        if (true)\n        {\n\n        }\n    }\n}\n");
    assert_eq!(model.selections().primary_virtual_space().head, 12);
}

/// Returns what a new file `file_name` in a project `Sample` of the C# version `language_version` gets in `context`.
fn new_file_text(context: &TestAppContext, file_name: &str, language_version: Option<&str>) -> String {
    let place = NewFilePlace {
        file_name: file_name.to_owned(),
        folders: Vec::new(),
        root_namespace: Some("Sample".to_owned()),
        language_version: language_version.map(str::to_owned),
    };
    context.read(|app| new_file_contents_for(app, &place))
}

/// Covers FILEOP-027 and FILEOP-029: a new file gets what its language writes into it; a script has no namespace, and other files are another language's.
#[test]
fn register_csharp_when_called_should_give_new_csharp_files_their_contents() {
    // Arrange
    let context = TestAppContext::single();

    // Act
    let registered = context.update(register_csharp);

    // Assert
    assert_eq!(registered, Ok(()));
    assert_eq!(new_file_text(&context, "Shelf.cs", None), "namespace Sample;\n\ninternal class Shelf\n{\n}\n");
    assert_eq!(new_file_text(&context, "Shelf.CS", Some("7.3")), "namespace Sample\n{\n    internal class Shelf\n    {\n    }\n}\n");
    assert_eq!(["Script.csx", "notes.txt", "README", "Shelf.cs.bak"].map(|name| new_file_text(&context, name, None)), [""; 4]);
}

/// Covers OPTCSHARP-005 and FILEOP-029: the setting "Namespace declarations" is file-scoped until the user chooses, and the next new file follows each choice.
#[test]
fn register_csharp_when_the_namespace_setting_changes_should_write_the_next_new_file_that_way() {
    // Arrange
    let context = TestAppContext::single();
    context.update(register_csharp).expect("the C# grammar is valid");
    let file_scoped = "namespace Sample;\n\ninternal class Shelf\n{\n}\n";
    let block_scoped = "namespace Sample\n{\n    internal class Shelf\n    {\n    }\n}\n";
    let before = new_file_text(&context, "Shelf.cs", Some("14.0"));

    // Act
    let texts = [NamespaceDeclarations::BlockScoped, NamespaceDeclarations::FileScoped].map(|chosen| {
        context.update(|app| SettingsRegistry::set(app, &NAMESPACE_DECLARATIONS, chosen));
        new_file_text(&context, "Shelf.cs", Some("14.0"))
    });

    // Assert
    assert_eq!(before, file_scoped);
    assert_eq!(texts, [block_scoped, file_scoped]);
    let names: Vec<&str> = context.read(SettingsRegistry::settings).into_iter().map(|(name, _)| name).collect();
    assert_eq!(names, ["csharp.namespace-declarations"]);
}
