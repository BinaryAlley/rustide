//! Integration tests for [`EarlierText`]: what a comparison shows of a version that has no text to show, or one in another encoding (COMPARE-061 to
//! COMPARE-064, COMPARE-101).

use std::{
    fs,
    path::{Path, PathBuf},
    slice,
    time::{Duration, SystemTime},
};

use rustide_commands::{CommandId, CommandOutcome};
use rustide_editor_view::{ComparisonDocument, ComparisonWithFile, EarlierText, SameVersionCheck, VersionReading, VersionWithoutText};
use rustide_text::{ComparedSide, TextEncoding};
use rustide_user_interface::{CommandDispatcher, StateRegistry, follow_changed_files};
use rustide_workspace::TextFile;
use serde_json::{Value, json};

use crate::editor_fixture::EditorFixture;

/// Bytes that are no text in UTF-8.
const NO_TEXT: &[u8] = b"\x89PNG\r\n\x1A\n\0\0\0\rIHDR";

/// Returns `text` as a file in `encoding`.
fn text_in(text: &str, encoding: TextEncoding) -> EarlierText {
    TextFile { text: text.to_owned(), encoding, line_ending: None }.into()
}

/// Returns a version without a text, which `is_same` compares with the file.
fn without_text(is_same: impl Fn(&Path) -> Option<bool> + Send + Sync + 'static) -> EarlierText {
    EarlierText::NotShown(VersionWithoutText {
        reason: "It is a picture.".into(),
        size: Some(81_234),
        date: SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(1_000)),
        check: SameVersionCheck::new(is_same),
    })
}

/// Opens the comparison of `earlier` with the file at `file`, and lets everything be found out.
///
/// # Errors
///
/// Returns why it did not open.
fn open(fixture: &EditorFixture, file: &Path, earlier: EarlierText) -> Result<(), String> {
    let comparison = ComparisonWithFile {
        file: file.to_path_buf(),
        earlier_path: file.to_path_buf(),
        earlier_version: "a1b2c3d4".into(),
        earlier_text: earlier,
        version: "Working tree".into(),
    };
    fixture.context.update(|app| comparison.open(app))?;
    fixture.wait_for_structure();
    Ok(())
}

/// Returns the state of the active comparison as the user reads it.
fn state(fixture: &EditorFixture) -> Value {
    fixture.context.read(|app| StateRegistry::read(app, "comparison.active")).unwrap_or_default()
}

/// Returns what the upper line says in place of the number of differences.
fn upper_line(fixture: &EditorFixture) -> Option<String> {
    fixture.context.read(|app| {
        let entry = fixture.documents.read(app).active()?.clone();
        let comparison = entry.view().clone().downcast::<ComparisonDocument>().ok()?;
        Some(comparison.read(app).counts_text(app).to_string())
    })
}

/// Returns the text at the right.
fn right_text(fixture: &EditorFixture) -> Option<String> {
    fixture.context.read(|app| {
        let entry = fixture.documents.read(app).active()?.clone();
        let comparison = entry.view().clone().downcast::<ComparisonDocument>().ok()?;
        Some(comparison.read(app).editor(ComparedSide::Right).read(app).model()?.snapshot().to_text())
    })
}

/// Covers COMPARE-062 and COMPARE-101: a version without a text is told with its reason, size and date, and the upper line says whether the versions differ.
#[test]
fn open_when_the_earlier_version_has_no_text_should_tell_what_it_is_and_whether_it_differs() {
    for (is_same, expected) in [(Some(true), "The versions are the same."), (Some(false), "The versions differ."), (None, "Not compared")] {
        // Arrange
        let mut fixture = EditorFixture::new().expect("the shell can be set up");
        let file = fixture.file("Sample.cs", b"one\ntwo\n").expect("the file can be written");

        // Act
        let opened = open(&fixture, &file, without_text(move |_| is_same));

        // Assert
        let told = state(&fixture);
        assert_eq!((opened, upper_line(&fixture).as_deref()), (Ok(()), Some(expected)));
        assert_eq!(told["message"], json!(expected), "{told}");
        assert_eq!(told["left"]["withoutText"], json!({ "reason": "It is a picture.", "size": 81_234, "date": 1_000 }), "{told}");
        assert_eq!((&told["right"]["withoutText"], &told["left"]["encoding"]), (&Value::Null, &Value::Null), "{told}");
        assert_eq!((&told["differenceCount"], &told["isComputing"]), (&Value::Null, &json!(false)), "{told}");
        assert_eq!(right_text(&fixture).as_deref(), Some("one\ntwo\n"), "the other side stays readable");
        let mut window = fixture.open_window();
        assert!(window.debug_bounds("comparison-without-text-left").is_some(), "the side says what the version is");
        assert!(window.debug_bounds("comparison.read-again-button").is_none(), "there is nothing to try again");
    }
}

/// Covers COMPARE-062 and COMPARE-063: in Inline Mode a side without a text shows beside the other one, which stays readable.
#[test]
fn open_when_the_mode_is_inline_and_a_side_has_no_text_should_show_both_sides() {
    let unreadable = || EarlierText::Unreadable { reason: "It cannot be read.".into(), reading: VersionReading::new(|| EarlierText::Missing) };
    for (case, earlier) in [("no text", without_text(|_| Some(false))), ("unreadable", unreadable())] {
        // Arrange
        let mut fixture = EditorFixture::new().expect("the shell can be set up");
        let file = fixture.file("Sample.cs", b"one\n").expect("the file can be written");
        open(&fixture, &file, earlier).expect("the comparison opens");

        // Act
        let outcome = fixture.run("comparison.set-view-mode", &[("mode", "inline")]);

        // Assert
        let mut window = fixture.open_window();
        let drawn = ["comparison-text-left", "comparison-text-right"].map(|side| window.debug_bounds(side).is_some());
        assert_eq!((outcome, drawn), (CommandOutcome::Completed, [true; 2]), "case: {case}");
    }
}

/// Covers COMPARE-062: whether the versions are the same is asked again when a file without a text changes on the disk while it is compared.
#[test]
fn follow_changed_files_when_the_file_without_text_changes_should_ask_again_whether_the_versions_differ() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let file = fixture.file("Sample.png", NO_TEXT).expect("the file can be written");
    let is_same = |compared: &Path| fs::read(compared).ok().map(|bytes| bytes == NO_TEXT);
    open(&fixture, &file, without_text(is_same)).expect("the comparison opens");
    let before = upper_line(&fixture);
    let changed = [NO_TEXT, b"\0more"].concat();
    fs::write(&file, &changed).expect("the file can be written");

    // Act
    fixture.context.update(|app| follow_changed_files(&fixture.documents, slice::from_ref(&file), app));
    fixture.wait_for_structure();

    // Assert
    assert_eq!(before.as_deref(), Some("The versions are the same."));
    assert_eq!(upper_line(&fixture).as_deref(), Some("The versions differ."));
    assert_eq!(state(&fixture)["right"]["withoutText"]["size"], json!(changed.len()));

    // Act
    fs::write(&file, "text\n").expect("the file can be written");
    fixture.context.update(|app| follow_changed_files(&fixture.documents, slice::from_ref(&file), app));
    fixture.wait_for_structure();

    // Assert
    assert_eq!(right_text(&fixture).as_deref(), Some("text\n"), "a file that is a text now shows it");
}

/// Covers COMPARE-062: a file that is no text now is told with its size and date, and differs from every version that is a text or does not exist.
#[test]
fn open_when_the_file_is_no_text_should_tell_what_it_is() {
    for (case, earlier) in [("a text", text_in("one\n", TextEncoding::Utf8)), ("no file", EarlierText::Missing)] {
        // Arrange
        let mut fixture = EditorFixture::new().expect("the shell can be set up");
        let file = fixture.file("Sample.cs", NO_TEXT).expect("the file can be written");

        // Act
        open(&fixture, &file, earlier).expect("the comparison opens");

        // Assert
        let told = state(&fixture);
        let without = &told["right"]["withoutText"];
        assert_eq!(told["message"], json!("The versions differ."), "case: {case}, {told}");
        assert_eq!(without["size"], json!(NO_TEXT.len()), "case: {case}, {told}");
        assert!(without["date"].is_u64() && without["reason"].as_str().is_some_and(|reason| reason.contains("UTF-8")), "case: {case}, {told}");
        assert_eq!(told["left"]["withoutText"], Value::Null, "case: {case}, {told}");
        let mut window = fixture.open_window();
        assert!(window.debug_bounds("comparison-without-text-right").is_some(), "case: {case}");
    }
}

/// Covers COMPARE-062: two versions without a text are compared as a whole, by the file as it is on the disk.
#[test]
fn open_when_neither_version_is_a_text_should_compare_them_as_a_whole() {
    for (earlier, expected) in [(NO_TEXT, "The versions are the same."), (b"\xFFother".as_slice(), "The versions differ.")] {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");
        let file = fixture.file("Sample.cs", NO_TEXT).expect("the file can be written");

        // Act
        open(&fixture, &file, without_text(move |path| Some(fs::read(path).ok()? == earlier))).expect("the comparison opens");

        // Assert
        assert_eq!(upper_line(&fixture).as_deref(), Some(expected));
    }
}

/// Covers COMPARE-062: an unsaved text differs from every version, and once it is saved the file is compared again.
#[test]
fn typing_when_the_earlier_version_has_no_text_should_differ_until_the_file_is_the_same_again() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let file = fixture.file("Sample.cs", b"two\n").expect("the file can be written");
    open(&fixture, &file, without_text(|path| Some(fs::read(path).ok()? == b"one two\n"))).expect("the comparison opens");
    let before = upper_line(&fixture);

    // Act
    let typed = fixture.run("editor.insert-text", &[("text", "one ")]);

    // Assert
    let unsaved = upper_line(&fixture);
    let saved = fixture.run("file.save", &[]);
    fixture.wait_for_structure();
    assert_eq!((typed, saved), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!([before.as_deref(), unsaved.as_deref()], [Some("The versions differ."); 2]);
    assert_eq!(upper_line(&fixture).as_deref(), Some("The versions are the same."));
}

/// Covers COMPARE-063: an earlier version that cannot be read says why, and "Try Again" reads it until there is a text, which is compared then.
#[test]
fn read_again_when_the_earlier_version_can_be_read_now_should_compare_it() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let file = fixture.file("Sample.cs", b"one\nnew\n").expect("the file can be written");
    let source = fixture.file("Earlier.txt", "").expect("the file can be written");
    fs::remove_file(&source).expect("the file is there");
    open(&fixture, &file, reading_of(source.clone())).expect("the comparison opens");
    let failed = (state(&fixture), upper_line(&fixture));
    let is_link_drawn = fixture.open_window().debug_bounds("comparison.read-again-button").is_some();
    let in_vain = fixture.run("comparison.read-again", &[]);
    fixture.wait_for_structure();
    let still_failed = upper_line(&fixture);
    fs::write(&source, "one\nold\n").expect("the file can be written");

    // Act
    let outcome = fixture.run("comparison.read-again", &[]);

    // Assert
    fixture.wait_for_structure();
    assert_eq!((&failed.0["message"], failed.1.as_deref(), is_link_drawn), (&json!("Earlier.txt is not there."), Some("Not compared"), true));
    assert_eq!((in_vain, still_failed.as_deref()), (CommandOutcome::Completed, Some("Not compared")));
    assert_eq!((outcome, upper_line(&fixture).as_deref()), (CommandOutcome::Completed, Some("1 change")));
    assert_eq!(state(&fixture)["left"]["encoding"], json!("UTF-8"));
    assert!(!fixture.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new("comparison.read-again"))));
}

/// Returns what reading the earlier version from the file at `source` finds.
fn reading_of(source: PathBuf) -> EarlierText {
    match fs::read_to_string(&source) {
        Ok(text) => text_in(&text, TextEncoding::Utf8),
        Err(_) => EarlierText::Unreadable { reason: "Earlier.txt is not there.".into(), reading: VersionReading::new(move || reading_of(source.clone())) },
    }
}

/// Covers COMPARE-062 and COMPARE-051: a version without a text takes the place of a text, whose differences are gone from the other side, and the other way
/// around.
#[test]
fn open_when_the_tab_is_there_should_change_between_a_text_and_none() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let file = fixture.file("Sample.cs", b"one\nnew\n").expect("the file can be written");
    let old = || text_in("one\nold\n", TextEncoding::Utf8);
    open(&fixture, &file, old()).expect("the comparison opens");
    let first = state(&fixture);

    // Act
    open(&fixture, &file, without_text(|_| Some(false))).expect("the tab takes it");

    // Assert
    let second = state(&fixture);
    let has_rows = fixture.context.read(|app| {
        let entry = fixture.documents.read(app).active()?.clone();
        let comparison = entry.view().clone().downcast::<ComparisonDocument>().ok()?;
        Some(comparison.read(app).editor(ComparedSide::Right).read(app).model()?.outlining().display_map().compared_rows().is_some())
    });
    open(&fixture, &file, old()).expect("the tab takes it");
    assert_eq!((&first["differenceCount"], &second["differenceCount"], has_rows), (&json!(1), &Value::Null, Some(false)));
    assert_eq!((&second["message"], &second["differences"]), (&json!("The versions differ."), &json!([])));
    assert_eq!(state(&fixture)["differenceCount"], json!(1));
}

/// Covers COMPARE-061: equal texts in another encoding say so, with a byte order mark told by itself only for UTF-8, and several things in one sentence.
#[test]
fn message_when_the_encoding_of_equal_texts_differs_should_name_it() {
    let marked = |text: &str| [b"\xEF\xBB\xBF", text.as_bytes()].concat();
    let cases = [
        ("one\ntwo\n", TextEncoding::Utf8, b"one\ntwo\n".to_vec(), None),
        ("one\ntwo\n", TextEncoding::Utf16LittleEndian, b"one\ntwo\n".to_vec(), Some("Only the encoding differs: UTF-16 LE and UTF-8.")),
        ("one\ntwo\n", TextEncoding::Utf8WithByteOrderMark, b"one\ntwo\n".to_vec(), Some("Only the byte order mark differs: the left text has one.")),
        ("one\ntwo\n", TextEncoding::Utf8, marked("one\ntwo\n"), Some("Only the byte order mark differs: the right text has one.")),
        (
            "one\r\ntwo\r\n",
            TextEncoding::Utf16BigEndian,
            b"one\ntwo\n".to_vec(),
            Some("Only the line endings, CRLF and LF, and the encoding, UTF-16 BE and UTF-8, differ."),
        ),
        (
            "one\r\ntwo \r\n",
            TextEncoding::Utf8,
            marked("one\ntwo\n"),
            Some("Only the line endings, CRLF and LF, the byte order mark, which the right text has, and white space at the start or end of 1 line differ."),
        ),
        ("one\nother\n", TextEncoding::Utf16LittleEndian, b"one\ntwo\n".to_vec(), None),
    ];
    for (earlier, encoding, now, expected) in cases {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");
        let file = fixture.file("Sample.cs", &now).expect("the file can be written");

        // Act
        open(&fixture, &file, text_in(earlier, encoding)).expect("the comparison opens");

        // Assert
        let told = state(&fixture);
        assert_eq!(told["message"], json!(expected.map(|only| format!("The texts are the same. {only}"))), "case: {earlier:?}, {encoding:?}");
        assert_eq!(told["left"]["encoding"], json!(encoding.name()), "case: {earlier:?}, {encoding:?}");
    }
}

/// Covers COMPARE-061 and COMPARE-064: a version that does not exist has no encoding that could differ from that of an empty file.
#[test]
fn message_when_there_is_no_earlier_version_should_say_nothing() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let file = fixture.file("Sample.cs", b"\xEF\xBB\xBF").expect("the file can be written");

    // Act
    open(&fixture, &file, EarlierText::Missing).expect("the comparison opens");

    // Assert
    let told = state(&fixture);
    assert_eq!((&told["message"], &told["left"]["encoding"], &told["differenceCount"]), (&Value::Null, &Value::Null, &json!(0)), "{told}");
}

/// Covers COMPARE-062: a file that is no text is told in the words that a version from Git gets, without its path.
#[test]
fn open_when_the_file_is_no_text_should_word_it_like_a_version_from_git() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let file = fixture.file("Sample.cs", NO_TEXT).expect("the file can be written");

    // Act
    open(&fixture, &file, EarlierText::Missing).expect("the comparison opens");

    // Assert
    let told = state(&fixture);
    let reason = told["right"]["withoutText"]["reason"].as_str().unwrap_or_default();
    let words = VersionWithoutText::reason_of_no_text("");
    assert!(words.split_once(':').is_some_and(|(start, _)| reason.starts_with(start)), "{reason}");
    assert!(reason.ends_with('.') && !reason.contains("Sample.cs"), "{reason}");
}
