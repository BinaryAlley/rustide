//! Integration tests for the encodings of the files that the editor opens and saves (specs/editor/file-encodings.md). The system of these tests has a code
//! page of their choice, on every computer.

use std::{fs, path::Path, slice};

use rustide_text::TextEncoding;
use rustide_user_interface::{DETECT_UTF8, StateRegistry, StatusMessage, SystemEncoding, follow_changed_files};
use rustide_workspace::{SettingsFile, SolutionFile};
use serde_json::{Value, json};

use crate::{
    editor_fixture::EditorFixture,
    peek_definition::{peek, peeking_fixture_on, run_peek},
};

/// A case of saving: what it is about, whether the option is on, what the file holds before, the name of its encoding, and what it holds after "ü" was typed.
type SavedFile = (&'static str, bool, &'static [u8], &'static str, &'static [u8]);

/// Returns a fixture whose system has the code page `number`, with the option set to `detects_utf8`.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn fixture_with(number: u32, detects_utf8: bool) -> Result<EditorFixture, String> {
    let fixture = EditorFixture::new()?;
    fixture.context.update(|app| SystemEncoding::set(app, TextEncoding::of_code_page(number)));
    fixture.choose_setting(DETECT_UTF8.name, json!(detects_utf8));
    Ok(fixture)
}

/// Opens the file at `path`.
fn open(fixture: &EditorFixture, path: &Path) {
    fixture.run("file.open-file", &[("path", &path.to_string_lossy())]);
}

/// Returns the encoding that the state of the active document gives.
fn encoding(fixture: &EditorFixture) -> String {
    fixture.state().get("encoding").and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// Covers ENCODING-001 to ENCODING-003, ENCODING-010 and ENCODING-030: the file is found in its encoding, and what is typed is written in it.
#[test]
fn save_when_the_file_has_an_encoding_should_keep_it() {
    let cases: [SavedFile; 6] = [
        ("the code page", true, b"caf\xE9", "windows-1252", b"\xFCcaf\xE9"),
        ("UTF-8", true, b"caf\xC3\xA9", "UTF-8", b"\xC3\xBCcaf\xC3\xA9"),
        ("plain", true, b"cafe", "UTF-8", b"\xC3\xBCcafe"),
        ("plain without detection", false, b"cafe", "windows-1252", b"\xFCcafe"),
        ("UTF-8 without detection", false, b"caf\xC3\xA9", "windows-1252", b"\xFCcaf\xC3\xA9"),
        ("a signature without detection", false, b"\xEF\xBB\xBFcaf\xC3\xA9", "UTF-8 with BOM", b"\xEF\xBB\xBF\xC3\xBCcaf\xC3\xA9"),
    ];
    for (case, detects_utf8, before, name, after) in cases {
        // Arrange
        let fixture = fixture_with(1252, detects_utf8).expect("the shell can be set up");
        let path = fixture.file("notes.txt", before).expect("the file can be written");
        open(&fixture, &path);

        // Act
        fixture.run("editor.insert-text", &[("text", "\u{fc}")]);
        fixture.run("file.save", &[]);

        // Assert
        assert_eq!(encoding(&fixture), name, "{case}");
        assert_eq!(fs::read(&path).ok().as_deref(), Some(after), "{case}");
        assert_eq!(fixture.state().get("isModified"), Some(&json!(false)), "{case}");
    }
}

/// Covers ENCODING-011: nothing is written, the edits stay, and the status bar says which character is in the way.
#[test]
fn save_when_the_encoding_lacks_a_character_should_refuse_and_keep_the_edits() {
    // Arrange
    let fixture = fixture_with(1252, true).expect("the shell can be set up");
    let path = fixture.file("notes.txt", b"caf\xE9").expect("the file can be written");
    open(&fixture, &path);
    fixture.run("editor.insert-text", &[("text", "\u{4e2d}")]);

    // Act
    fixture.run("file.save", &[]);

    // Assert
    assert_eq!(fs::read(&path).ok().as_deref(), Some(b"caf\xE9".as_slice()));
    assert_eq!((fixture.text().as_str(), fixture.state().get("isModified")), ("\u{4e2d}caf\u{e9}", Some(&json!(true))));
    let status = fixture.context.read(StatusMessage::text);
    assert!(status.contains("notes.txt") && status.contains("windows-1252 has no character '\u{4e2d}', which is in line 1"), "{status}");
}

/// Covers ENCODING-004 and ENCODING-005.
#[test]
fn open_file_when_the_file_cannot_be_read_without_a_loss_should_say_so_and_leave_it() {
    let cases: [(&[u8], &str); 2] = [(b"a\xFF", "neither UTF-8 nor windows-1255"), (b"a\xE0\x00", "not UTF-8 text")];
    for (bytes, reason) in cases {
        // Arrange
        let fixture = fixture_with(1255, true).expect("the shell can be set up");
        let path = fixture.file("notes.txt", bytes).expect("the file can be written");

        // Act
        open(&fixture, &path);
        fixture.run("editor.insert-text", &[("text", "x")]);
        fixture.run("file.save", &[]);

        // Assert
        let state = fixture.state();
        assert_eq!(state.get("status"), Some(&json!("failed")), "{state}");
        assert!(state.get("error").and_then(Value::as_str).is_some_and(|error| error.contains(reason)), "{state}");
        assert_eq!(fs::read(&path).ok().as_deref(), Some(bytes));
    }
}

/// Covers ENCODING-006: a document goes on with the choice that it was opened with when its file changes, and the next one that opens gets the new choice.
#[test]
fn choose_setting_when_a_document_is_open_should_count_for_the_next_one_only() {
    // Arrange
    let fixture = fixture_with(1252, true).expect("the shell can be set up");
    let path = fixture.file("notes.txt", b"caf\xC3\xA9").expect("the file can be written");
    open(&fixture, &path);

    // Act
    fixture.choose_setting(DETECT_UTF8.name, json!(false));
    let after_switching = fixture.text();
    fs::write(&path, b"t\xC3\xA9").expect("the file can be written");
    fixture.context.update(|app| follow_changed_files(&fixture.documents, slice::from_ref(&path), app));
    fixture.settle();
    let after_change = (fixture.text(), encoding(&fixture));
    fixture.run("window.close-document", &[("path", &path.to_string_lossy())]);
    open(&fixture, &path);

    // Assert
    assert_eq!(after_switching, "caf\u{e9}");
    assert_eq!(after_change, ("t\u{e9}".to_owned(), "UTF-8".to_owned()));
    assert_eq!((fixture.text(), encoding(&fixture)), ("t\u{c3}\u{a9}".to_owned(), "windows-1252".to_owned()));
}

/// Covers ENCODING-020: the text that another program writes is read in the code page too, and one that cannot be read leaves the document as it is.
#[test]
fn follow_changed_files_when_the_file_is_in_the_code_page_should_read_it_as_opening_does() {
    // Arrange
    let fixture = fixture_with(1255, true).expect("the shell can be set up");
    let path = fixture.file("notes.txt", b"one").expect("the file can be written");
    open(&fixture, &path);
    let change_to = |bytes: &[u8]| {
        fs::write(&path, bytes).expect("the file can be written");
        fixture.context.update(|app| follow_changed_files(&fixture.documents, slice::from_ref(&path), app));
        fixture.settle();
        (fixture.text(), encoding(&fixture))
    };

    // Act
    let (hebrew, unreadable) = (change_to(b"\xE0"), change_to(b"\xFF"));

    // Assert
    assert_eq!(hebrew, ("\u{5d0}".to_owned(), "windows-1255".to_owned()));
    assert_eq!(unreadable, hebrew);
    let status = fixture.context.read(StatusMessage::text);
    assert!(status.contains("neither UTF-8 nor windows-1255"), "{status}");
}

/// Covers OUTSIDE-017 and OUTSIDE-022 with ENCODING-004: the versions differ when the new one cannot be read, whether the document was edited before or not.
#[test]
fn follow_changed_files_when_the_file_became_unreadable_should_say_that_the_versions_differ() {
    let mut states = Vec::new();
    for is_edited in [false, true] {
        // Arrange
        let fixture = fixture_with(1255, true).expect("the shell can be set up");
        let path = fixture.file("notes.txt", b"one").expect("the file can be written");
        open(&fixture, &path);
        if is_edited {
            fixture.run("editor.insert-text", &[("text", "x")]);
        }

        // Act
        fs::write(&path, b"\xFF").expect("the file can be written");
        fixture.context.update(|app| follow_changed_files(&fixture.documents, slice::from_ref(&path), app));
        fixture.settle();

        let listed = fixture.context.read(|app| StateRegistry::read(app, "shell.documents")).unwrap_or_default();
        states.push((is_edited, listed.pointer("/documents/0/diskState").cloned()));
    }

    // Assert
    assert_eq!(states, [(false, Some(json!("differs"))), (true, Some(json!("differs")))]);
}
/// Covers ENCODING-010 and ENCODING-020: when another program writes the same text in another encoding, that is the one the file is saved in.
#[test]
fn save_when_only_the_encoding_of_the_file_changed_should_keep_the_new_one() {
    // Arrange
    let fixture = fixture_with(1252, true).expect("the shell can be set up");
    let path = fixture.file("notes.txt", b"caf\xE9").expect("the file can be written");
    open(&fixture, &path);
    fs::write(&path, b"caf\xC3\xA9").expect("the file can be written");
    fixture.context.update(|app| follow_changed_files(&fixture.documents, slice::from_ref(&path), app));
    fixture.settle();

    // Act
    fixture.run("editor.insert-text", &[("text", "\u{4e2d}")]);
    fixture.run("file.save", &[]);

    // Assert
    assert_eq!(encoding(&fixture), "UTF-8");
    assert_eq!(fs::read(&path).ok().as_deref(), Some("\u{4e2d}caf\u{e9}".as_bytes()));
}

/// Covers ENCODING-021: solutions and settings are UTF-8, whatever the option and the code page of the system say.
#[test]
fn read_when_a_format_says_its_encoding_should_not_use_that_of_the_system() {
    // Arrange
    let fixture = fixture_with(1252, false).expect("the shell can be set up");
    let solution = fixture.file("Caf.slnx", "<Solution><Project Path=\"Caf\u{e9}.csproj\" /></Solution>").expect("the file can be written");
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let settings = SettingsFile::new(folder.path());
    fs::write(settings.path(), "{\"notes.name\": \"caf\u{e9}\"}").expect("the file can be written");

    // Act
    let (solution, settings) = (SolutionFile::read(&solution), settings.read());

    // Assert
    let names: Vec<_> = solution.expect("the solution can be read").project_paths().iter().filter_map(|path| path.file_name().map(ToOwned::to_owned)).collect();
    assert_eq!(names, ["Caf\u{e9}.csproj"]);
    assert_eq!(settings.expect("the settings can be read").get("notes.name"), Some(&json!("caf\u{e9}")));
}

/// Covers ENCODING-020: the peek view reads the file as its document would.
#[test]
fn peek_definition_when_the_file_is_in_the_code_page_should_show_its_text() {
    // Arrange
    let (fixture, _service, target) = peeking_fixture_on("class Use { Target target; }\n").expect("the fixture can be set up");
    fixture.context.update(|app| SystemEncoding::set(app, TextEncoding::of_code_page(1252)));
    fs::write(&target, b"// caf\xE9\n//\nclass Target {}\n").expect("the file can be written");

    // Act
    run_peek(&fixture);

    // Assert
    let shown = peek(&fixture);
    let text = shown.pointer("/editor/visibleText").and_then(Value::as_str).unwrap_or_default();
    assert!(text.contains("class Target {}"), "{shown}");
    assert_eq!(shown.pointer("/editor/status"), Some(&json!("ready")), "{shown}");
}

/// Covers ENCODING-021: a document in a format that says its encoding is read in that, whatever the system and the option are.
#[test]
fn open_file_when_the_format_says_the_encoding_should_not_take_that_of_the_system() {
    let cases: [(&str, &[u8], &str, &str); 7] = [
        ("notes.json", b"\"caf\xC3\xA9\"", "\"caf\u{e9}\"", "UTF-8"),
        ("notes.xml", b"<a>\xC3\xA9</a>", "<a>\u{e9}</a>", "UTF-8"),
        ("Shop.csproj", b"<Project>\xC3\xA9</Project>", "<Project>\u{e9}</Project>", "UTF-8"),
        ("Shop.sln", b"# \xC3\xA9", "# \u{e9}", "UTF-8"),
        ("western.xml", b"<?xml version=\"1.0\" encoding=\"windows-1252\"?>\xE9", "<?xml version=\"1.0\" encoding=\"windows-1252\"?>\u{e9}", "windows-1252"),
        ("signed.json", b"\xEF\xBB\xBF\"\xC3\xA9\"", "\"\u{e9}\"", "UTF-8 with BOM"),
        ("notes.txt", b"\xC3\xA9", "\u{413}\u{a9}", "windows-1251"),
    ];
    for (name, bytes, text, encoding_name) in cases {
        // Arrange
        let fixture = fixture_with(1251, false).expect("the shell can be set up");
        let path = fixture.file(name, bytes).expect("the file can be written");

        // Act
        open(&fixture, &path);

        // Assert
        assert_eq!((fixture.text().as_str(), encoding(&fixture).as_str()), (text, encoding_name), "{name}");
    }
}
