//! Integration tests for the coding conventions that the editor follows (specs/editor/coding-conventions.md).

use std::{
    fs,
    path::{Path, PathBuf},
    slice,
};

use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_text::TextEncoding;
use rustide_user_interface::{
    CommandDispatcher, ConventionFileChanges, DETECT_UTF8, FileRename, GlobalActions, StateRegistry, SystemEncoding, follow_changed_files,
};
use serde_json::{Value, json};

use crate::{
    comparison_document::compare,
    editor_fixture::EditorFixture,
    peek_definition::{peek, peeking_fixture_on, run_peek},
    rename::CART,
    rename_box::RenameShell,
};

/// The name of the option.
const OPTION: &str = "editor.follow-project-coding-conventions";

/// What a document of these tests is called.
const NAME: &str = "notes.txt";

/// A case of saving: what it is about, the pairs, the text, where the caret is, and the text that the file has afterwards.
type SavedText = (&'static str, &'static str, &'static str, usize, &'static str);

/// A case of an encoding: what it is about, the charset, whether UTF-8 is detected, and the bytes of the file before and after it is saved.
type EncodedText = (&'static str, &'static str, bool, &'static [u8], &'static [u8]);

/// Writes the pairs `pairs` for all files into the convention file of the folder of `fixture`, and returns its path.
///
/// # Errors
///
/// Returns why the file could not be written.
fn write_conventions(fixture: &EditorFixture, pairs: &str) -> Result<PathBuf, String> {
    fixture.file(".editorconfig", format!("root = true\n[*]\n{pairs}\n"))
}

/// Returns a fixture whose folder has the conventions `pairs`.
///
/// # Errors
///
/// Returns why the shell could not be set up or the file not be written.
fn fixture_with(pairs: &str) -> Result<EditorFixture, String> {
    let fixture = EditorFixture::new()?;
    write_conventions(&fixture, pairs)?;
    Ok(fixture)
}

/// Returns the field `name` of the state of the active document.
fn field(fixture: &EditorFixture, name: &str) -> Value {
    fixture.state().get(name).cloned().unwrap_or(Value::Null)
}

/// Returns what the state of the active document says about how it is indented and which line breaks it gets.
fn used(fixture: &EditorFixture) -> [Value; 4] {
    ["indentation", "tabSize", "indentSize", "lineEnding"].map(|name| field(fixture, name))
}

/// Puts the caret of the active document at `offset`.
fn go_to(fixture: &EditorFixture, offset: usize) {
    fixture.run("editor.set-selection", &[("anchor", &offset.to_string())]);
}

/// Returns what the steps to undo are called, the newest first.
fn steps(fixture: &EditorFixture) -> Vec<String> {
    let state = fixture.context.read(|app| StateRegistry::read(app, "shell.undo-steps")).unwrap_or_default();
    let listed = state.get("steps").and_then(Value::as_array).cloned().unwrap_or_default();
    listed.iter().filter_map(|step| step.get("name")?.as_str().map(str::to_owned)).collect()
}

/// Returns the text in the file at `path`, which is empty when there is none.
fn on_disk(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

/// Covers CONVENTION-001, CONVENTION-030 to CONVENTION-034: what is typed follows the conventions, and the text of the file stays.
#[test]
fn open_file_when_there_are_conventions_should_type_as_they_say_and_leave_the_text() {
    // Arrange
    let fixture = fixture_with("indent_style = tab\nindent_size = 3\ntab_width = 6\nend_of_line = lf").expect("the shell can be set up");
    let text = "    a\r\n";

    // Act
    fixture.open(NAME, text).expect("the file opens");
    let opened = (fixture.text(), field(&fixture, "isModified"), used(&fixture));
    go_to(&fixture, 5);
    fixture.run("editor.new-line", &[]);
    fixture.run("editor.insert-text", &[("text", "b")]);
    go_to(&fixture, 0);
    fixture.run("editor.indent", &[]);
    fixture.run("editor.indent", &[]);

    // Assert
    assert_eq!(opened, (text.to_owned(), json!(false), [json!("TAB"), json!(6), json!(3), json!("LF")]));
    assert_eq!(fixture.text(), "\t    a\n    b\r\n");
}

/// Covers CONVENTION-002: without the option nothing is followed, and a document gets back what its file showed.
#[test]
fn choose_setting_when_the_option_is_switched_should_count_at_once_without_changing_the_text() {
    // Arrange
    let fixture = fixture_with("indent_style = space\nindent_size = 2\nend_of_line = lf").expect("the shell can be set up");
    fixture.open(NAME, "\ta\r\n").expect("the file opens");
    let read = |on: bool| {
        fixture.choose_setting(OPTION, json!(on));
        (used(&fixture), field(&fixture, "codingConventions"))
    };

    // Act
    let followed = (used(&fixture), field(&fixture, "codingConventions"));
    let off = read(false);
    let on_again = read(true);

    // Assert
    let conventions = json!({ "indentStyle": "space", "indentSize": 2, "endOfLine": "lf" });
    assert_eq!(followed, ([json!("SPC"), json!(2), json!(2), json!("LF")], conventions));
    assert_eq!(off, ([json!("TAB"), json!(4), json!(4), json!("CRLF")], Value::Null));
    assert_eq!(on_again, followed);
    assert_eq!((fixture.text().as_str(), field(&fixture, "isModified")), ("\ta\r\n", json!(false)));
}

/// Covers CONVENTION-002: a document that is opened while the option is off reads nothing, and saving it changes nothing.
#[test]
fn open_file_when_the_option_is_off_should_ignore_the_conventions() {
    // Arrange
    let fixture = fixture_with("indent_size = 2\ntrim_trailing_whitespace = true\ninsert_final_newline = true").expect("the shell can be set up");
    fixture.choose_setting(OPTION, json!(false));

    // Act
    let path = fixture.open(NAME, "a  \nb").expect("the file opens");
    fixture.run("editor.insert-text", &[("text", "x")]);
    fixture.run("file.save", &[]);

    // Assert
    assert_eq!((field(&fixture, "indentSize"), field(&fixture, "codingConventions")), (json!(4), Value::Null));
    assert_eq!(on_disk(&path), "xa  \nb");
}

/// Covers CONVENTION-060: a convention file that is saved in Rustide counts at once for every open document.
#[test]
fn save_when_the_document_is_a_convention_file_should_count_for_open_documents() {
    // Arrange
    let fixture = fixture_with("indent_size = 2").expect("the shell can be set up");
    let path = fixture.open(NAME, "a\n").expect("the file opens");
    let conventions = "root = true\n[*]\nindent_size = 7\n";
    fixture.open(".editorconfig", "").expect("the file opens");
    fixture.run("editor.insert-text", &[("text", conventions)]);
    fixture.run("file.save", &[]);

    // Act
    let documents = fixture.context.read(|app| StateRegistry::read(app, "shell.documents")).unwrap_or_default();

    // Assert
    let name = json!(path.display().to_string());
    let document = documents["documents"].as_array().into_iter().flatten().find(|document| document["path"] == name).cloned().unwrap_or_default();
    assert_eq!(document["state"]["indentSize"], json!(7));
}

/// Covers CONVENTION-060: what other programs change counts when it is reported, when the document is shown, and when a window becomes active.
#[test]
fn follow_when_a_convention_file_changes_on_the_disk_should_count_after_each_occasion() {
    for occasion in ["reported", "shown", "activated"] {
        // Arrange
        let mut fixture = fixture_with("indent_size = 2").expect("the shell can be set up");
        let path = fixture.open(NAME, "a\n").expect("the file opens");
        let mut window = fixture.open_main_window();
        if occasion == "shown" {
            fixture.open("other.txt", "b\n").expect("the file opens");
            window.run_until_parked();
        }
        window.deactivate_window();
        write_conventions(&fixture, "indent_size = 5").expect("the file can be written");

        // Act
        match occasion {
            "reported" => fixture.context.update(ConventionFileChanges::report),
            "shown" => {
                fixture.run("file.open-file", &[("path", &path.to_string_lossy())]);
            }
            _ => window.update(|active, _| active.activate_window()),
        }
        window.run_until_parked();

        // Assert
        assert_eq!(field(&fixture, "indentSize"), json!(5), "{occasion}");
    }
}

/// Covers CONVENTION-040 to CONVENTION-043: what goes, what comes, and what stays because of the caret.
#[test]
fn save_when_the_conventions_ask_for_it_should_tidy_the_text() {
    const TRIM: &str = "trim_trailing_whitespace = true";
    const FINAL: &str = "insert_final_newline = true";
    let cases: [SavedText; 6] = [
        ("spaces go", TRIM, "a \t\n  \nb  ", 0, "a\n\nb"),
        ("the line of the caret stays up to it", TRIM, "a\n    \nb ", 6, "a\n    \nb"),
        ("a line break comes", FINAL, "a", 0, "a\n"),
        ("there is one", FINAL, "a\n", 0, "a\n"),
        ("none is wanted", "insert_final_newline = false", "a\n\n", 0, "a"),
        ("nothing is asked for", "trim_trailing_whitespace = false", "a  ", 0, "a  "),
    ];
    for (case, pairs, text, caret, expected) in cases {
        // Arrange
        let fixture = fixture_with(&format!("end_of_line = lf\n{pairs}")).expect("the shell can be set up");
        let path = fixture.open(NAME, text).expect("the file opens");
        // Only a document with edits is written (FILECMD-024).
        fixture.run("editor.insert-text", &[("text", "z")]);
        let (caret, expected) = (caret + 1, format!("z{expected}"));
        go_to(&fixture, caret);
        let steps_before = steps(&fixture).len();

        // Act
        let outcome = fixture.run("file.save", &[]);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{case}");
        assert_eq!((on_disk(&path).as_str(), fixture.text().as_str()), (expected.as_str(), expected.as_str()), "{case}");
        assert_eq!((field(&fixture, "isModified"), fixture.selection().1), (json!(false), caret as u64), "{case}");
        let names = steps(&fixture);
        assert_eq!(names.len() - steps_before, usize::from(format!("z{text}") != expected), "{case}");
        assert!(format!("z{text}") == expected || names.first().is_some_and(|name| name == "Apply Coding Conventions"), "{case}: {names:?}");
    }
}

/// Covers CONVENTION-043: Undo takes the whole step back, and the next save makes it again.
#[test]
fn save_when_the_tidying_was_undone_should_do_it_again() {
    // Arrange
    let fixture = fixture_with("trim_trailing_whitespace = true\ninsert_final_newline = true\nend_of_line = crlf").expect("the shell can be set up");
    let path = fixture.open(NAME, " \nb ").expect("the file opens");
    fixture.run("editor.insert-text", &[("text", "a")]);
    fixture.run("file.save", &[]);

    // Act
    fixture.run("edit.undo", &[]);
    let undone = (fixture.text(), field(&fixture, "isModified"), on_disk(&path));
    fixture.run("file.save", &[]);

    // Assert
    assert_eq!(undone, ("a \nb ".to_owned(), json!(true), "a\nb\r\n".to_owned()));
    assert_eq!((on_disk(&path).as_str(), field(&fixture, "isModified")), ("a\nb\r\n", json!(false)));
}

/// Covers CONVENTION-044: a long text is tidied in the background, and what is typed meanwhile is in the document and in the file.
#[test]
fn save_when_the_text_is_long_should_keep_and_save_what_is_typed_meanwhile() {
    // Arrange
    let fixture = fixture_with("trim_trailing_whitespace = true").expect("the shell can be set up");
    let path = fixture.open(NAME, &"line \n".repeat(40_000)).expect("the file opens");
    let run = |id: &'static str, arguments: &CommandArguments| {
        fixture.context.update(|app| CommandDispatcher::run(CommandId::new(id), arguments, app));
    };

    fixture.run("editor.insert-text", &[("text", "z")]);

    // Act
    run("file.save", &CommandArguments::default());
    let at_once = fixture.text().starts_with("zline \n");
    run("editor.insert-text", &CommandArguments::default().with("text", "typed "));
    fixture.settle();

    // Assert
    assert!(at_once, "the text is worked out in the background");
    let expected = format!("ztyped {}", "line\n".repeat(40_000));
    assert!(fixture.text() == expected && on_disk(&path) == expected);
    assert_eq!(field(&fixture, "isModified"), json!(false));
}

/// Covers CONVENTION-044: a document without edits stays as it is, however its file looks.
#[test]
fn save_when_the_document_has_no_edits_should_leave_the_text_and_the_file() {
    // Arrange
    let fixture = fixture_with("trim_trailing_whitespace = true\ninsert_final_newline = true").expect("the shell can be set up");
    let path = fixture.open(NAME, "a  \nb").expect("the file opens");

    // Act
    fixture.run("file.save", &[]);

    // Assert
    assert_eq!((fixture.text().as_str(), on_disk(&path).as_str()), ("a  \nb", "a  \nb"));
    assert_eq!((steps(&fixture), field(&fixture, "isModified")), (Vec::new(), json!(false)));
}

/// Covers CONVENTION-045: the new file gets the tidied text, the old one stays as it is, and the conventions of the new place count from then on.
#[test]
fn save_as_when_the_new_place_has_other_conventions_should_tidy_by_the_old_ones_and_follow_the_new_ones() {
    // Arrange
    let fixture = fixture_with("trim_trailing_whitespace = true\nindent_size = 2").expect("the shell can be set up");
    let old = fixture.open(NAME, "a  \nb").expect("the file opens");
    let folder = old.with_file_name("inner");
    fs::create_dir_all(&folder).expect("the folder can be made");
    fs::write(folder.join(".editorconfig"), "[*]\nindent_size = 6\n").expect("the file can be written");
    let new = folder.join(NAME);
    fixture.run("editor.insert-text", &[("text", "z")]);

    // Act
    fixture.run("file.save-as", &[]);
    fixture.context.simulate_new_path_selection(|_| Some(new.clone()));
    fixture.settle();

    // Assert
    assert_eq!((on_disk(&old).as_str(), on_disk(&new).as_str()), ("a  \nb", "za\nb"));
    assert_eq!((fixture.text().as_str(), field(&fixture, "isModified"), field(&fixture, "indentSize")), ("za\nb", json!(false), json!(6)));
}

/// Covers CONVENTION-060: a document whose file gets another name has the conventions for that one.
#[test]
fn change_files_and_rename_when_the_conventions_differ_by_name_should_follow_those_of_the_new_name() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.file(".editorconfig", "root = true\n[*.txt]\nindent_size = 2\n[*.md]\nindent_size = 5\n").expect("the file can be written");
    let old = fixture.open(NAME, "a\n").expect("the file opens");
    let before = field(&fixture, "indentSize");
    let rename = FileRename::new(old.clone(), old.with_file_name("notes.md"));

    // Act
    let renaming = fixture.context.update(|app| GlobalActions::change_files_and_rename(app, "Rename".into(), Vec::new(), rename));
    let outcome = fixture.context.foreground_executor().block_test(renaming);
    fixture.settle();

    // Assert
    assert_eq!((outcome, before, field(&fixture, "indentSize")), (Ok(()), json!(2), json!(5)));
}

/// Covers CONVENTION-042 for a comparison: what stands before the caret in it stays, and the document has the text without the rest.
#[test]
fn save_when_the_caret_is_in_a_comparison_should_leave_what_stands_before_it() {
    // Arrange
    let fixture = fixture_with("trim_trailing_whitespace = true").expect("the shell can be set up");
    let (path, _comparison) = compare(&fixture, "x\n", "a \nb  \n").expect("the comparison opens");
    fixture.run("editor.set-selection", &[("anchor", "0"), ("head", "0")]);
    fixture.run("editor.insert-text", &[("text", "z")]);
    fixture.run("editor.set-selection", &[("anchor", "6"), ("head", "6")]);

    // Act
    let outcome = fixture.run("file.save", &[]);

    // Assert
    assert_eq!((outcome, on_disk(&path).as_str()), (CommandOutcome::Completed, "za\nb \n"));
}

/// Covers CONVENTION-046: saving goes on without tidying while a new name is being typed, which stays open.
#[test]
fn save_when_a_rename_is_open_should_leave_the_text_and_the_rename() {
    // Arrange
    let mut shell = RenameShell::new().expect("the window can be set up");
    let end = CART.len().to_string();
    shell.run_for(CommandOrigin::User, "editor.set-selection", &[("anchor", &end), ("head", &end)]);
    shell.run_for(CommandOrigin::User, "editor.insert-text", &[("text", "// a note  ")]);
    shell.run_for(CommandOrigin::User, "editor.set-selection", &[("anchor", "6"), ("head", "6")]);
    write_conventions(&shell.renaming.fixture, "trim_trailing_whitespace = true\ninsert_final_newline = true").expect("the file can be written");
    shell.renaming.fixture.context.update(ConventionFileChanges::report);
    shell.press("f2");
    shell.renaming.answer_all_places(0);
    shell.draw();
    let before = shell.state();

    // Act
    shell.run_for(CommandOrigin::User, "file.save", &[]);

    // Assert
    assert!(!before.is_null(), "no rename is open");
    assert_eq!(shell.state(), before);
    assert_eq!(on_disk(&shell.renaming.cart), format!("{CART}// a note  "));
}

/// Covers CONVENTION-030 and EDITOR-143: a convention goes before adaptive formatting, whether that is on or off, and without one the setting counts.
#[test]
fn choose_setting_when_adaptive_formatting_is_switched_should_leave_what_a_convention_says() {
    let cases =
        [("indent_style = tab", "    a\n", ["TAB", "TAB"]), ("indent_style = space", "\ta\n", ["SPC", "SPC"]), ("tab_width = 4", "\ta\n", ["TAB", "SPC"])];
    for (pairs, text, expected) in cases {
        // Arrange
        let fixture = fixture_with(pairs).expect("the shell can be set up");
        fixture.open(NAME, text).expect("the file opens");
        let adaptive = field(&fixture, "indentation");

        // Act
        fixture.choose_setting("editor.adaptive-formatting", json!(false));

        // Assert
        assert_eq!([adaptive, field(&fixture, "indentation")], expected.map(|name| json!(name)), "{pairs}");
    }
}

/// Covers CONVENTION-051 and ENCODING-021: a file whose format is always UTF-8 gets no code page, which opening it again would not look for.
#[test]
fn save_when_the_format_says_its_encoding_should_not_use_the_code_page_of_a_convention() {
    // Arrange
    let fixture = fixture_with("charset = latin1").expect("the shell can be set up");
    fixture.context.update(|app| SystemEncoding::set(app, TextEncoding::of_code_page(1252)));
    let path = fixture.open("data.json", "").expect("the file opens");
    fixture.run("editor.insert-text", &[("text", "\u{e9}")]);

    // Act
    fixture.run("file.save", &[]);

    // Assert
    assert_eq!(fs::read(&path).ok().as_deref(), Some(b"\xC3\xA9".as_slice()));
}

/// Covers CONVENTION-050 and CONVENTION-051: only an empty file gets the encoding, and only one that is found again.
#[test]
fn save_when_the_conventions_name_an_encoding_should_use_it_for_a_file_that_was_empty() {
    let accent = "\u{e9}";
    let cases: [EncodedText; 6] = [
        ("an empty file", "utf-8-bom", true, b"", b"\xEF\xBB\xBF\xC3\xA9"),
        ("the code page", "latin1", true, b"", b"\xE9"),
        ("UTF-8 that is found", "utf-8", true, b"", b"\xC3\xA9"),
        ("UTF-8 that is not found", "utf-8", false, b"", b"\xE9"),
        ("a file with text", "utf-8-bom", true, b"a", b"\xC3\xA9a"),
        ("a file with a signature", "utf-8", true, b"\xFF\xFE", b"\xFF\xFE\xE9\x00"),
    ];
    for (case, charset, detects_utf8, before, after) in cases {
        // Arrange
        let fixture = fixture_with(&format!("charset = {charset}")).expect("the shell can be set up");
        fixture.context.update(|app| SystemEncoding::set(app, TextEncoding::of_code_page(1252)));
        fixture.choose_setting(DETECT_UTF8.name, json!(detects_utf8));
        let path = fixture.file(NAME, before).expect("the file can be written");
        fixture.run("file.open-file", &[("path", &path.to_string_lossy())]);

        // Act
        fixture.run("editor.insert-text", &[("text", accent)]);
        fixture.run("file.save", &[]);

        // Assert
        assert_eq!(fs::read(&path).ok().as_deref(), Some(after), "{case}");
    }
}

/// Covers CONVENTION-050: once it is saved, the file keeps its encoding whatever the conventions say later.
#[test]
fn save_when_the_encoding_changes_after_the_first_save_should_keep_that_of_the_file() {
    // Arrange
    let fixture = fixture_with("charset = utf-8-bom").expect("the shell can be set up");
    let path = fixture.open(NAME, "").expect("the file opens");
    fixture.run("editor.insert-text", &[("text", "a")]);
    fixture.run("file.save", &[]);
    write_conventions(&fixture, "charset = utf-16le").expect("the file can be written");
    fixture.context.update(ConventionFileChanges::report);
    fixture.settle();

    // Act
    fixture.run("editor.insert-text", &[("text", "b")]);
    fixture.run("file.save", &[]);

    // Assert
    assert_eq!(fs::read(&path).ok().as_deref(), Some(b"\xEF\xBB\xBFab".as_slice()));
}

/// Covers CONVENTION-032 and OUTSIDE-016: the text of the disk and Undo bring their own line breaks, and the convention goes on to count before them.
#[test]
fn follow_changed_files_when_there_is_a_convention_should_keep_to_it_and_remember_what_the_file_has() {
    // Arrange
    let fixture = fixture_with("end_of_line = cr").expect("the shell can be set up");
    let path = fixture.open(NAME, "a\nb\n").expect("the file opens");
    fs::write(&path, "a\r\nb\r\n").expect("the file can be written");

    // Act
    fixture.context.update(|app| follow_changed_files(&fixture.documents, slice::from_ref(&path), app));
    fixture.settle();
    let loaded = field(&fixture, "lineEnding");
    fixture.choose_setting(OPTION, json!(false));
    let without_option = field(&fixture, "lineEnding");
    fixture.run("edit.undo", &[]);

    // Assert
    assert_eq!((loaded, without_option, field(&fixture, "lineEnding")), (json!("CR"), json!("CRLF"), json!("LF")));
}

/// Covers CONVENTION-080 and CONVENTION-081: the state tells the conventions that Rustide knows and nothing else of the files.
#[test]
fn state_when_there_are_conventions_should_tell_the_known_ones_only() {
    // Arrange
    let fixture = fixture_with(
        "indent_style = tab\nindent_size = tab\ntab_width = 8\nend_of_line = crlf\ncharset = utf-8\ntrim_trailing_whitespace = true\n\
         insert_final_newline = false\nsecret_pair = hunter2",
    )
    .expect("the shell can be set up");

    // Act
    fixture.open(NAME, "a").expect("the file opens");

    // Assert
    let expected = json!({
        "indentStyle": "tab", "indentSize": "tab", "tabWidth": 8, "endOfLine": "crlf", "charset": "utf-8", "trimTrailingWhitespace": true,
        "insertFinalNewline": false,
    });
    assert_eq!(field(&fixture, "codingConventions"), expected);
    let state = fixture.state().to_string();
    assert!(!state.contains("secret") && !state.contains("hunter2") && !state.contains("editorconfig"), "{state}");
}

/// Covers CONVENTION-081: a value that Rustide does not know is not told.
#[test]
fn state_when_a_value_is_not_known_should_not_tell_it() {
    // Arrange
    let fixture = fixture_with("indent_style = hunter2\nend_of_line = hunter2\ncharset = hunter2").expect("the shell can be set up");

    // Act
    fixture.open(NAME, "a").expect("the file opens");

    // Assert
    assert_eq!(field(&fixture, "codingConventions"), json!({}));
}

/// Covers CONVENTION-030 for a peek view: the text of another file shows with the tabs of its conventions.
#[test]
fn peek_definition_when_there_are_conventions_should_follow_them_inside() {
    // Arrange
    let (fixture, _service, _target) = peeking_fixture_on("class Use { Target target; }\n").expect("the fixture can be set up");
    write_conventions(&fixture, "indent_style = tab\ntab_width = 7").expect("the file can be written");

    // Act
    run_peek(&fixture);

    // Assert
    let inside = peek(&fixture).get("editor").cloned().unwrap_or_default();
    assert_eq!((inside.get("tabSize"), inside.get("indentation")), (Some(&json!(7)), Some(&json!("TAB"))), "{inside}");
}

/// Covers CONVENTION-070 and CONVENTION-071: whatever is in the file, the document opens and is edited as always.
#[test]
fn open_file_when_the_convention_file_is_hostile_should_open_it_all_the_same() {
    let costly = format!("[{}b]\nindent_size = 3\n", "**a".repeat(300)).repeat(1_000);
    let cases: [(&str, Vec<u8>); 4] = [
        ("no text", vec![0xFF; 5_000]),
        ("too large", b"root = true\n[*]\nindent_size = 3\n".repeat(40_000)),
        ("braces", format!("[{}]\nindent_size = 3\n[{{1..99999999999999999999}}]\nindent_size = 3\n", "{".repeat(1_000)).into_bytes()),
        ("costly patterns", costly.into_bytes()),
    ];
    for (case, bytes) in cases {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");
        fixture.file(".editorconfig", bytes).expect("the file can be written");

        // Act
        let path = fixture.open(NAME, "a").expect("the file opens");
        fixture.run("editor.insert-text", &[("text", "x")]);
        fixture.run("file.save", &[]);

        // Assert
        assert_eq!((field(&fixture, "indentSize"), on_disk(&path).as_str()), (json!(4), "xa"), "{case}");
    }
}

/// Covers CONVENTION-061: what is typed and saved while changed conventions are being read goes on with those known last, and the new ones count afterwards.
#[test]
fn run_when_changed_conventions_are_being_read_should_go_on_with_those_known_last() {
    // Arrange
    let fixture = fixture_with("indent_style = space\nindent_size = 2").expect("the shell can be set up");
    let path = fixture.open(NAME, "a\n").expect("the file opens");
    go_to(&fixture, 0);
    write_conventions(&fixture, "indent_style = space\nindent_size = 5").expect("the file can be written");
    fixture.context.update(ConventionFileChanges::report);

    // Act
    let outcomes =
        ["editor.indent", "file.save"].map(|id| fixture.context.update(|app| CommandDispatcher::run(CommandId::new(id), &CommandArguments::default(), app)));
    let while_reading = (fixture.text(), field(&fixture, "indentSize"));
    fixture.settle();

    // Assert
    assert!(!outcomes.iter().any(|outcome| matches!(outcome, CommandOutcome::Failed { .. })), "{outcomes:?}");
    assert_eq!(while_reading, ("  a\n".to_owned(), json!(2)));
    assert_eq!((on_disk(&path), field(&fixture, "indentSize")), ("  a\n".to_owned(), json!(5)));
}
