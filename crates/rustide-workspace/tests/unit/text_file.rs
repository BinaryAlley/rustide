//! Unit tests for [`TextFile`].

use std::{collections::BTreeSet, ffi::OsString, fs, io, path::Path};

use rustide_testkit::link_folder;
use rustide_text::{ByteOffset, EncodingDetection, LineEnding, TextEdit, TextEncoding, TextError};

use crate::{FileChange, KnownText, TextFile, TextFileError};

/// Returns the names of everything in `folder`.
fn names_in(folder: &Path) -> BTreeSet<OsString> {
    fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.file_name()).collect()
}

/// Returns whether something at `path` is a link itself.
fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_symlink())
}

/// Makes `link` lead to `file`.
///
/// # Errors
///
/// Returns why the link could not be made, such as that the right to make links is missing on Windows.
fn link_file(file: &Path, link: &Path) -> io::Result<()> {
    #[cfg(unix)]
    use std::os::unix::fs::symlink;
    #[cfg(windows)]
    use std::os::windows::fs::symlink_file as symlink;

    symlink(file, link)
}

/// Lets nobody write the file at `path` any more, or everybody who could before, as the user does with the box "Read-only" or with `chmod`.
///
/// # Errors
///
/// Returns why the file cannot be protected.
fn protect_against_writing(path: &Path, is_protected: bool) -> io::Result<()> {
    let mut permissions = fs::metadata(path)?.permissions();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        permissions.set_mode(if is_protected { 0o444 } else { 0o644 });
    }
    #[cfg(windows)]
    permissions.set_readonly(is_protected);
    fs::set_permissions(path, permissions)
}

#[test]
fn read_when_the_file_is_text_should_keep_its_encoding_and_line_ending() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Program.cs");
    fs::write(&path, [0xEF, 0xBB, 0xBF, b'a', b'\r', b'\n', b'b']).expect("the file can be written");

    // Act
    let file = TextFile::read(&path);

    // Assert
    assert_eq!(
        file,
        Ok(TextFile { text: "a\r\nb".to_owned(), encoding: TextEncoding::Utf8WithByteOrderMark, line_ending: Some(LineEnding::CarriageReturnLineFeed) })
    );
}

#[test]
fn read_when_the_file_is_missing_or_not_text_should_say_why() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let binary = folder.path().join("image.bin");
    fs::write(&binary, [0x89, b'P', b'N', b'G', 0xFF]).expect("the file can be written");
    let missing = folder.path().join("missing.cs");

    // Act
    let not_text = TextFile::read(&binary);
    let unreadable = TextFile::read(&missing);

    // Assert
    assert_eq!(not_text, Err(TextFileError::NotText { path: binary, source: TextError::InvalidUtf8 { offset: ByteOffset::new(0) } }));
    assert!(matches!(unreadable, Err(TextFileError::Unreadable { .. })), "{unreadable:?}");
}

/// Covers MENUBAR-068: a file of the largest size is read, and one byte more is too much.
#[test]
fn read_limited_when_the_file_has_more_bytes_should_refuse_it() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("notes.txt");
    fs::write(&path, "12345").expect("the file can be written");

    // Act
    let [fitting, too_large] = [5, 4].map(|most_bytes| TextFile::read_limited(&path, EncodingDetection::default(), most_bytes));

    // Assert
    assert_eq!(fitting.map(|file| file.text), Ok("12345".to_owned()));
    let refusal = too_large.expect_err("the file is too large");
    assert_eq!(refusal.reason(), "it has more than 4 bytes");
    assert_eq!(refusal, TextFileError::TooLarge { path, most_bytes: 4 });
}

/// Covers MENUBAR-068: a folder, a missing file and bytes that are no text are refused.
#[test]
fn read_limited_when_there_is_no_text_should_say_why() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let binary = folder.path().join("image.bin");
    fs::write(&binary, [0x89, b'P', b'N', b'G', 0xFF]).expect("the file can be written");
    let read = |path: &Path| TextFile::read_limited(path, EncodingDetection::default(), 100);

    // Act
    let (of_folder, missing, not_text) = (read(folder.path()), read(&folder.path().join("missing.txt")), read(&binary));

    // Assert
    assert_eq!(of_folder.map_err(|error| error.reason()), Err("it is not a file".to_owned()));
    assert!(matches!(missing, Err(TextFileError::Unreadable { .. })), "{missing:?}");
    assert!(matches!(not_text, Err(TextFileError::NotText { .. })), "{not_text:?}");
}

#[test]
fn write_when_read_back_should_give_the_same_text_in_the_same_encoding() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("notes.txt");
    fs::write(&path, "old").expect("the file can be written");

    // Act
    let written = TextFile::write(&path, "new\n\u{e9}", TextEncoding::Utf16LittleEndian);

    // Assert
    assert_eq!(written, Ok(()));
    assert_eq!(TextFile::read(&path).map(|file| (file.text, file.encoding)), Ok(("new\n\u{e9}".to_owned(), TextEncoding::Utf16LittleEndian)));
    assert_eq!(fs::read_dir(folder.path()).map(Iterator::count).ok(), Some(1), "no temporary file is left behind");
}

#[test]
fn write_when_the_folder_is_missing_should_fail() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("missing").join("file.txt");

    // Act
    let written = TextFile::write(&path, "text", TextEncoding::Utf8);

    // Assert
    assert!(matches!(written, Err(TextFileError::Unwritable { .. })), "{written:?}");
}

/// Covers FILECMD-038: also a first save, for which there is nothing to keep.
#[test]
fn write_when_the_file_is_new_should_create_it_and_nothing_else() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("new.txt");

    // Act
    let written = TextFile::write(&path, "text", TextEncoding::Utf8);

    // Assert
    assert_eq!(written, Ok(()));
    assert_eq!(fs::read_to_string(&path).ok().as_deref(), Some("text"));
    assert_eq!(names_in(folder.path()), BTreeSet::from(["new.txt".into()]));
}

/// Covers FILECMD-038: no other file is touched, whatever its name is.
#[test]
fn write_when_a_neighbor_has_the_name_of_an_earlier_temporary_file_should_not_touch_it() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (path, neighbor) = (folder.path().join("notes.txt"), folder.path().join("notes.txt.rustide-save"));
    fs::write(&path, "old").expect("the file can be written");
    fs::write(&neighbor, "the user's own").expect("the file can be written");

    // Act
    let written = TextFile::write(&path, "new", TextEncoding::Utf8);

    // Assert
    assert_eq!(written, Ok(()));
    assert_eq!(fs::read_to_string(&path).ok().as_deref(), Some("new"));
    assert_eq!(fs::read_to_string(&neighbor).ok().as_deref(), Some("the user's own"));
}

/// Covers FILECMD-038 and FILECMD-035.
#[test]
fn write_when_the_file_is_protected_against_writing_should_say_so_and_leave_it() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("protected.txt");
    fs::write(&path, "old").expect("the file can be written");
    protect_against_writing(&path, true).expect("the file can be protected");

    // Act
    let written = TextFile::write(&path, "new", TextEncoding::Utf8);

    // Assert
    let text = fs::read_to_string(&path);
    let names = names_in(folder.path());
    protect_against_writing(&path, false).expect("the protection can be taken away, so that the folder can be deleted");
    assert_eq!(written, Err(TextFileError::Unwritable { path, reason: "the file is protected against writing".to_owned() }));
    assert_eq!(text.ok().as_deref(), Some("old"));
    assert_eq!(names, BTreeSet::from(["protected.txt".into()]));
}

/// Covers FILECMD-038: what is at the path has to be a file.
#[test]
fn write_when_the_path_is_a_folder_should_fail_and_leave_it() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("empty");
    fs::create_dir_all(&path).expect("the folder can be created");

    // Act
    let written = TextFile::write(&path, "text", TextEncoding::Utf8);

    // Assert
    assert!(matches!(written, Err(TextFileError::Unwritable { .. })), "{written:?}");
    assert!(path.is_dir());
    assert_eq!(names_in(folder.path()), BTreeSet::from(["empty".into()]));
}

/// Covers FILECMD-038: a symbolic link stays one, also when it leads to the file over a second one in another folder.
#[test]
#[cfg_attr(windows, ignore = "a link to a file needs a right that most accounts on Windows do not have")]
fn write_when_the_path_is_a_link_should_write_the_file_that_it_leads_to() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (shared, project) = (folder.path().join("shared"), folder.path().join("project"));
    fs::create_dir_all(&shared).expect("the folder can be created");
    fs::create_dir_all(&project).expect("the folder can be created");
    let file = shared.join("settings.txt");
    fs::write(&file, "old").expect("the file can be written");
    let (middle, link) = (project.join("middle.txt"), project.join("link.txt"));
    link_file(&Path::new("..").join("shared").join("settings.txt"), &middle).expect("this account may make links");
    link_file(Path::new("middle.txt"), &link).expect("this account may make links");

    for path in [&middle, &link] {
        let text = format!("written to {}", path.display());

        // Act
        let written = TextFile::write(path, &text, TextEncoding::Utf8);

        // Assert
        assert_eq!(written, Ok(()));
        assert!(is_link(&middle), "the first link, after {text}");
        assert!(is_link(&link), "the second link, after {text}");
        assert_eq!(fs::read_to_string(&file).ok(), Some(text));
        assert_eq!(names_in(&shared), BTreeSet::from(["settings.txt".into()]));
        assert_eq!(names_in(&project), BTreeSet::from(["link.txt".into(), "middle.txt".into()]));
    }
}

/// Covers FILECMD-038: a link to nothing is written like a link to a file. The links are made as those to folders are, which Windows lets everybody make.
#[test]
fn write_when_links_lead_to_a_file_that_is_missing_should_create_it_there() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let shared = folder.path().join("shared");
    fs::create_dir_all(&shared).expect("the folder can be created");
    let (file, middle, link) = (shared.join("missing.txt"), folder.path().join("middle.txt"), folder.path().join("link.txt"));
    link_folder(&file, &middle).expect("a link can be made");
    link_folder(&middle, &link).expect("a link can be made");

    // Act
    let written = TextFile::write(&link, "text", TextEncoding::Utf8);

    // Assert
    assert_eq!(written, Ok(()));
    assert!(is_link(&middle) && is_link(&link));
    assert_eq!(fs::read_to_string(&file).ok().as_deref(), Some("text"));
    assert_eq!(names_in(&shared), BTreeSet::from(["missing.txt".into()]));
    assert_eq!(names_in(folder.path()), BTreeSet::from(["link.txt".into(), "middle.txt".into(), "shared".into()]));
}

/// Covers FILECMD-038: nobody can say which file is meant, so there is an error, and the links stay.
#[test]
fn write_when_links_lead_to_each_other_should_fail_and_leave_them() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (first, second) = (folder.path().join("first.txt"), folder.path().join("second.txt"));
    link_folder(&second, &first).expect("a link can be made");
    link_folder(&first, &second).expect("a link can be made");

    // Act
    let written = TextFile::write(&first, "text", TextEncoding::Utf8);

    // Assert
    assert!(matches!(&written, Err(TextFileError::Unwritable { path, .. }) if *path == first), "{written:?}");
    assert!(is_link(&first) && is_link(&second));
    assert_eq!(names_in(folder.path()), BTreeSet::from(["first.txt".into(), "second.txt".into()]));
}

/// Covers FILECMD-038: the permission bits, such as the one for running a script.
#[cfg(unix)]
#[test]
fn write_when_the_file_has_permission_bits_should_keep_them() {
    use std::os::unix::fs::PermissionsExt as _;

    for mode in [0o755, 0o600, 0o664, 0o4750] {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let path = folder.path().join("build.sh");
        fs::write(&path, "old").expect("the file can be written");
        fs::set_permissions(&path, fs::Permissions::from_mode(mode)).expect("the bits can be set");

        // Act
        let written = TextFile::write(&path, "new", TextEncoding::Utf8);

        // Assert
        let kept = fs::metadata(&path).map(|metadata| metadata.permissions().mode() & 0o7777);
        assert_eq!(written, Ok(()), "mode {mode:o}");
        assert_eq!(kept.ok(), Some(mode), "mode {mode:o}");
        assert_eq!(fs::read_to_string(&path).ok().as_deref(), Some("new"), "mode {mode:o}");
    }
}

/// Covers FILECMD-038: attributes such as hidden, the time of creation, and what other programs have attached to the file.
#[cfg(windows)]
#[test]
fn write_when_the_file_has_attributes_should_keep_them() {
    use std::{
        os::windows::fs::{FileTimesExt as _, MetadataExt as _},
        process::Command,
        time::{Duration, SystemTime},
    };

    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("hidden.txt");
    let attached = folder.path().join("hidden.txt:origin");
    fs::write(&path, "old and longer than the new text").expect("the file can be written");
    fs::write(&attached, "attached").expect("a stream can be written");
    let created = SystemTime::UNIX_EPOCH + Duration::from_hours(300_000);
    let file = fs::File::options().write(true).open(&path).expect("the file can be opened");
    file.set_times(fs::FileTimes::new().set_created(created).set_modified(created)).expect("the times can be set");
    drop(file);
    let status = Command::new("attrib").args(["+h", "+s"]).arg(&path).status().expect("attrib can be started");
    assert!(status.success(), "attrib ended with {status}");
    let before = fs::metadata(&path).expect("the file is there");

    // Act
    let written = TextFile::write(&path, "new", TextEncoding::Utf8);

    // Assert
    let after = fs::metadata(&path).expect("the file is there");
    assert_eq!(written, Ok(()));
    assert_eq!(fs::read_to_string(&path).ok().as_deref(), Some("new"));
    assert_eq!(after.file_attributes(), before.file_attributes(), "the attributes");
    assert_eq!(after.created().ok(), Some(created), "the time of creation");
    assert!(after.modified().is_ok_and(|modified| modified > created), "the time of the last change is the one of the save");
    assert_eq!(fs::read_to_string(&attached).ok().as_deref(), Some("attached"));
}

/// Covers FILECMD-038: the access rights, whether the file has them from its folder or of its own.
#[cfg(windows)]
#[test]
fn write_when_the_file_has_access_rights_should_keep_them() {
    use std::process::Command;

    let cases: [(&str, &[&str]); 3] = [
        ("one more of its own", &["/grant", "*S-1-5-32-546:(RX)"]),
        ("only its own", &["/inheritance:d", "/grant", "*S-1-5-32-546:(R)"]),
        ("from the folder", &["/reset"]),
    ];
    for (case, arguments) in cases {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let path = folder.path().join("rights.txt");
        fs::write(&path, "old").expect("the file can be written");
        let icacls = |options: &[&str]| {
            let output = Command::new("icacls").arg(&path).args(options).output().expect("icacls can be started");
            assert!(output.status.success(), "case: {case}: {output:?}");
        };
        icacls(arguments);
        let lists = tempfile::tempdir().expect("a temporary folder can be created");
        let rights_as_text = |name: &str| {
            let list = lists.path().join(name);
            icacls(&["/save", &list.to_string_lossy()]);
            TextFile::read(&list).map(|file| file.text).ok()
        };
        let before = rights_as_text("before.txt");

        // Act
        let written = TextFile::write(&path, "new", TextEncoding::Utf8);

        // Assert
        assert_eq!(written, Ok(()), "case: {case}");
        assert_eq!(fs::read_to_string(&path).ok().as_deref(), Some("new"), "case: {case}");
        assert!(before.is_some(), "case: {case}: the rights can be read");
        assert_eq!(rights_as_text("after.txt"), before, "case: {case}");
    }
}

/// Covers FILECMD-038: a save that another program prevents because it does not let the file go.
#[cfg(windows)]
#[test]
fn write_when_the_file_cannot_be_replaced_should_leave_it_and_nothing_beside_it() {
    use std::os::windows::fs::OpenOptionsExt as _;

    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("held.txt");
    fs::write(&path, "old").expect("the file can be written");
    let share_reading_and_writing = 3;
    let holder = fs::File::options().read(true).share_mode(share_reading_and_writing).open(&path).expect("the file can be opened");

    // Act
    let written = TextFile::write(&path, "new", TextEncoding::Utf8);

    // Assert
    drop(holder);
    assert!(matches!(written, Err(TextFileError::Unwritable { .. })), "{written:?}");
    assert_eq!(fs::read_to_string(&path).ok().as_deref(), Some("old"));
    assert_eq!(names_in(folder.path()), BTreeSet::from(["held.txt".into()]));
}

/// Covers UNDOREDO-051 and UNDOREDO-052: changes follow one another, and the file keeps its encoding.
#[test]
fn change_when_the_file_holds_the_text_should_make_the_changes_in_their_order() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Program.cs");
    TextFile::write(&path, "one\r\n", TextEncoding::Utf16LittleEndian).expect("the file can be written");
    let at_start = |length: usize, text: &str| vec![TextEdit::new(ByteOffset::new(0)..ByteOffset::new(length), text)];
    let (first, second) = (at_start(3, "tw\u{f6}"), at_start(4, "three"));
    let (one, two) = (KnownText::of("one\r\n"), KnownText::of("tw\u{f6}\r\n"));

    // Act
    let outcome = TextFile::change(&path, &[FileChange { expected: &one, edits: &first }, FileChange { expected: &two, edits: &second }]);

    // Assert
    assert_eq!(outcome, Ok(()));
    let file = TextFile::read(&path).expect("the file can be read");
    assert_eq!((file.text.as_str(), file.encoding), ("three\r\n", TextEncoding::Utf16LittleEndian));
    assert_eq!(TextFile::check(&path, &KnownText::of("three\r\n")), Ok(()));
}

/// Covers UNDOREDO-051: what somebody else wrote stays.
#[test]
fn change_when_the_file_holds_another_text_should_leave_it_alone() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Program.cs");
    fs::write(&path, "one").expect("the file can be written");
    let edits = [TextEdit::delete(ByteOffset::new(0)..ByteOffset::new(1))];
    let (one, other) = (KnownText::of("one"), KnownText::of("other"));
    let cases = [
        ("the first text", vec![FileChange { expected: &other, edits: &edits }]),
        ("the second text", vec![FileChange { expected: &one, edits: &edits }, FileChange { expected: &other, edits: &edits }]),
    ];

    for (case, changes) in cases {
        // Act
        let outcome = TextFile::change(&path, &changes);

        // Assert
        assert_eq!(outcome, Err(TextFileError::Changed { path: path.clone() }), "{case}");
        assert_eq!(fs::read_to_string(&path).expect("the file can be read"), "one", "{case}");
    }
    assert_eq!(TextFile::check(&path, &other), Err(TextFileError::Changed { path: path.clone() }));
    assert!(matches!(TextFile::check(&folder.path().join("gone.cs"), &one), Err(TextFileError::Unreadable { .. })));
}

#[test]
fn reason_when_something_failed_should_leave_out_the_file() {
    let path = Path::new("Program.cs").to_path_buf();
    for (error, expected) in [
        (TextFileError::Unreadable { path: path.clone(), reason: "gone".to_owned() }, "gone"),
        (TextFileError::Unwritable { path: path.clone(), reason: "full".to_owned() }, "full"),
        (TextFileError::Changed { path: path.clone() }, "its text was changed meanwhile"),
        (TextFileError::NotText { path, source: TextError::InvalidUtf8 { offset: ByteOffset::new(3) } }, "the file is not UTF-8 text: invalid bytes at 3"),
    ] {
        // Act
        let reason = error.reason();

        // Assert
        assert_eq!(reason, expected);
    }
}

/// Covers ENCODING-002, ENCODING-003, ENCODING-004 and ENCODING-010: the file is found in its encoding, and saving it gives the same bytes.
#[test]
fn read_as_when_the_file_is_in_the_code_page_should_read_it_and_write_the_same_bytes() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Program.cs");
    let system = TextEncoding::of_code_page(1252);
    let bytes = b"caf\xE9\r\n\x80".as_slice();
    fs::write(&path, bytes).expect("the file can be written");

    for detects_utf8 in [true, false] {
        // Act
        let file = TextFile::read_as(&path, EncodingDetection::new(system, detects_utf8)).expect("the file is text");
        let written = TextFile::write(&path, &file.text, file.encoding);

        // Assert
        assert_eq!((file.text.as_str(), file.encoding), ("caf\u{e9}\r\n\u{20ac}", system));
        assert_eq!(written, Ok(()));
        assert_eq!(fs::read(&path).ok().as_deref(), Some(bytes));
    }
}

/// Covers ENCODING-011.
#[test]
fn write_when_the_encoding_lacks_a_character_should_say_which_and_leave_the_file() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("notes.txt");
    fs::write(&path, b"caf\xE9").expect("the file can be written");

    // Act
    let written = TextFile::write(&path, "caf\u{e9}\n\u{4e2d}", TextEncoding::of_code_page(1252));

    // Assert
    let reason = "windows-1252 has no character '\u{4e2d}', which is in line 2".to_owned();
    assert_eq!(written, Err(TextFileError::Unwritable { path: path.clone(), reason }));
    assert_eq!(fs::read(&path).ok().as_deref(), Some(b"caf\xE9".as_slice()));
    assert_eq!(names_in(folder.path()), BTreeSet::from(["notes.txt".into()]));
}
