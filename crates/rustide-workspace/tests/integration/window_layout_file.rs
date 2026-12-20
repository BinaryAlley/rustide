//! Integration tests for [`WindowLayoutFile`] (ADR 0008). Every file is in a temporary folder.

use std::{fs, path::Path, thread};

use rustide_workspace::{WindowLayoutFile, WindowLayoutFileError};
use serde_json::{Map, Value, json};

/// The name of the file.
const FILE: &str = "window-layout.json";

/// The name that a file gets which makes no sense.
const BROKEN_FILE: &str = "window-layout.broken.json";

/// Returns the sections in the JSON object `object`.
fn sections(object: Value) -> Map<String, Value> {
    match object {
        Value::Object(sections) => sections,
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) | Value::Array(_) => Map::new(),
    }
}

/// Returns what the file at `path` holds, or null when it cannot be read or is not JSON.
fn json_in(path: &Path) -> Value {
    fs::read(path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

/// Returns the text in the file at `path`, or `None` when it cannot be read.
fn text_in(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok()
}

/// Returns the names of what is in `folder`, sorted.
fn names_in(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).into_iter().flatten().filter_map(Result::ok);
    let mut names: Vec<String> = entries.map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
    names.sort_unstable();
    names
}

/// Returns files that make no sense, each with what is wrong with it.
fn broken_files() -> Vec<(&'static str, String)> {
    let whole = |case, text: &str| (case, text.to_owned());
    vec![
        whole("cut off", r#"{ "format": 1, "toolWindows": { "#),
        whole("no JSON", "this is no layout"),
        whole("with a comment", r#"{ "format": 1 } // mine"#),
        whole("a list", "[1]"),
        whole("no format", r#"{ "toolWindows": {} }"#),
        whole("a format that is a text", r#"{ "format": "1", "toolWindows": {} }"#),
        whole("a format that is nothing", r#"{ "format": null, "toolWindows": {} }"#),
        whole("a format that no Rustide ever had", r#"{ "format": 0, "toolWindows": {} }"#),
        whole("a format below zero", r#"{ "format": -1, "toolWindows": {} }"#),
        whole("a format with a fraction", r#"{ "format": 1.5, "toolWindows": {} }"#),
        ("endlessly nested", format!(r#"{{ "format": 1, "toolWindows": {}"#, "[".repeat(200_000))),
    ]
}

#[test]
fn path_when_called_should_name_the_file_beside_the_settings() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");

    // Act
    let path = WindowLayoutFile::new(folder.path()).path().to_path_buf();

    // Assert
    assert_eq!(path, folder.path().join(FILE));
    assert_eq!(names_in(folder.path()), Vec::<String>::new(), "naming the file does not create it");
}

#[test]
fn read_when_nothing_was_kept_should_give_no_sections_and_create_nothing() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let empty = folder.path().join("empty");
    fs::create_dir_all(&empty).expect("the folder can be created");
    fs::write(empty.join(FILE), "\u{feff} \r\n").expect("the file can be written");
    let cases = [
        ("no folder", folder.path().join("missing"), Vec::new()),
        ("no file", folder.path().to_path_buf(), vec!["empty"]),
        ("an empty file", empty, vec![FILE]),
    ];

    for (case, layout_folder, expected_names) in cases {
        // Act
        let read = WindowLayoutFile::new(&layout_folder).read();

        // Assert
        assert_eq!(read, Ok(Map::new()), "case: {case}");
        assert_eq!(names_in(&layout_folder), expected_names, "case: {case}");
    }
}

#[test]
fn read_when_the_file_has_sections_should_give_all_of_them_without_the_format_and_leave_it_as_it_is() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = WindowLayoutFile::new(folder.path());
    let text = "\u{feff}{ \"toolWindows\": { \"docked\": { \"kind\": \"documents\" } },\r\n \"format\": 1,\n \"later\": [1, { \"deep\": null }] }";
    fs::write(file.path(), text).expect("the file can be written");

    // Act
    let read = file.read();

    // Assert
    assert_eq!(read, Ok(sections(json!({ "toolWindows": { "docked": { "kind": "documents" } }, "later": [1, { "deep": null }] }))));
    assert_eq!(text_in(file.path()).as_deref(), Some(text));
}

#[test]
fn write_when_there_is_no_file_should_create_the_folder_and_the_file_with_its_format() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let layout_folder = folder.path().join("configuration").join("Rustide");
    let file = WindowLayoutFile::new(&layout_folder);
    let kept = sections(json!({ "mainWindow": { "width": 1280 } }));

    // Act
    let written = file.write(&kept);

    // Assert
    assert_eq!(written, Ok(()));
    assert_eq!(json_in(file.path()), json!({ "format": 1, "mainWindow": { "width": 1280 } }));
    assert_eq!(file.read(), Ok(kept));
    assert_eq!(names_in(&layout_folder), [FILE], "nothing else is left behind");
}

/// Covers ADR 0008, point 3: a section is replaced as a whole, and the others stay, also those that this Rustide does not know.
#[test]
fn write_when_the_file_has_other_sections_should_replace_only_those_that_changed() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = WindowLayoutFile::new(folder.path());
    let before = json!({ "format": 1, "mainWindow": { "x": 1, "y": 2 }, "toolWindows": { "docked": 1, "floating": [2] }, "later": { "is": true } });
    fs::write(file.path(), before.to_string()).expect("the file can be written");

    // Act
    let written = file.write(&sections(json!({ "toolWindows": { "docked": 3 } })));

    // Assert
    assert_eq!(written, Ok(()));
    let expected = json!({ "format": 1, "mainWindow": { "x": 1, "y": 2 }, "toolWindows": { "docked": 3 }, "later": { "is": true } });
    assert_eq!(json_in(file.path()), expected);
}

/// Covers DOCK-052: what a newer Rustide wrote is neither used nor changed nor set aside.
#[test]
fn read_and_write_when_the_format_is_newer_should_fail_and_leave_the_file_as_it_is() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = WindowLayoutFile::new(folder.path());

    for format in [2, u64::MAX] {
        let text = format!(r#"{{ "format": {format}, "toolWindows": "in another way" }}"#);
        fs::write(file.path(), &text).expect("the file can be written");

        // Act
        let read = file.read();
        let written = file.write(&sections(json!({ "toolWindows": {} })));

        // Assert
        let newer = WindowLayoutFileError::Newer { path: file.path().to_path_buf(), format };
        assert_eq!((read, written), (Err(newer.clone()), Err(newer)));
        assert_eq!(text_in(file.path()), Some(text));
        assert_eq!(names_in(folder.path()), [FILE]);
    }
}

/// Covers DOCK-052: a damaged file is kept under another name, in place of an earlier one.
#[test]
fn read_when_the_file_makes_no_sense_should_set_it_aside_and_say_why() {
    for (case, text) in broken_files() {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let file = WindowLayoutFile::new(folder.path());
        let broken = folder.path().join(BROKEN_FILE);
        fs::write(&broken, "an earlier one").expect("the file can be written");
        fs::write(file.path(), &text).expect("the file can be written");

        // Act
        let read = file.read();

        // Assert
        let is_told = matches!(&read, Err(WindowLayoutFileError::Broken { path, kept_as, .. }) if path == file.path() && *kept_as == broken);
        assert!(is_told, "case: {case}, {read:?}");
        assert!(text_in(&broken) == Some(text), "case: {case}");
        assert_eq!(names_in(folder.path()), [BROKEN_FILE], "case: {case}");
        assert_eq!(file.read(), Ok(Map::new()), "case: {case}: from then on there is no file");
    }
}

#[test]
fn write_when_the_file_makes_no_sense_should_set_it_aside_and_start_a_new_one() {
    for (case, text) in broken_files() {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let file = WindowLayoutFile::new(folder.path());
        fs::write(file.path(), &text).expect("the file can be written");

        // Act
        let written = file.write(&sections(json!({ "toolWindows": {} })));

        // Assert
        assert_eq!(written, Ok(()), "case: {case}");
        assert_eq!(json_in(file.path()), json!({ "format": 1, "toolWindows": {} }), "case: {case}");
        assert!(text_in(&folder.path().join(BROKEN_FILE)) == Some(text), "case: {case}");
    }
}

/// Covers DOCK-052: that a layout is impossible is found by those who read its sections, who have the file set aside then.
#[test]
fn set_aside_when_the_file_still_has_the_sections_should_keep_it_under_another_name() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = WindowLayoutFile::new(folder.path());
    let text = r#"{ "format": 1, "toolWindows": "impossible" }"#;
    fs::write(file.path(), text).expect("the file can be written");
    let read = file.read().expect("the file has sections");

    // Act
    let kept_as = file.set_aside(&read);

    // Assert
    let broken = folder.path().join(BROKEN_FILE);
    assert_eq!(kept_as, Ok(Some(broken.clone())));
    assert_eq!(text_in(&broken).as_deref(), Some(text));
    assert_eq!(names_in(folder.path()), [BROKEN_FILE]);
}

/// Another Rustide may have written a good file between the reading and the setting aside, or set the bad one aside itself.
#[test]
fn set_aside_when_the_file_is_another_one_by_now_should_leave_it() {
    // Arrange
    let impossible = sections(json!({ "toolWindows": "impossible" }));

    for (case, now) in [("a good one", Some(r#"{ "format": 1, "toolWindows": {} }"#)), ("none", None)] {
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let file = WindowLayoutFile::new(folder.path());
        if let Some(text) = now {
            fs::write(file.path(), text).expect("the file can be written");
        }

        // Act
        let kept_as = file.set_aside(&impossible);

        // Assert
        assert_eq!(kept_as, Ok(None), "case: {case}");
        assert_eq!(text_in(file.path()).as_deref(), now, "case: {case}");
        assert!(!folder.path().join(BROKEN_FILE).exists(), "case: {case}");
    }
}

/// The two files in the settings folder have nothing to do with each other.
#[test]
fn write_when_there_are_settings_should_leave_them_alone() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let others = [("settings.json", "{ broken settings"), ("settings.broken.json", "earlier settings")];
    for (name, text) in others {
        fs::write(folder.path().join(name), text).expect("the file can be written");
    }
    let file = WindowLayoutFile::new(folder.path());
    fs::write(file.path(), "{ a broken layout").expect("the file can be written");

    // Act
    let written = file.write(&sections(json!({ "toolWindows": {} })));

    // Assert
    assert_eq!(written, Ok(()));
    assert_eq!(names_in(folder.path()), ["settings.broken.json", "settings.json", BROKEN_FILE, FILE]);
    for (name, text) in others {
        assert_eq!(text_in(&folder.path().join(name)).as_deref(), Some(text), "{name}");
    }
}

#[test]
fn read_and_write_when_the_file_cannot_be_read_should_fail_and_change_nothing() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = WindowLayoutFile::new(folder.path());
    fs::create_dir_all(file.path()).expect("the folder can be created");

    // Act
    let read = file.read();
    let written = file.write(&sections(json!({ "toolWindows": {} })));

    // Assert
    assert!(matches!(&read, Err(WindowLayoutFileError::Unreadable { path, .. }) if path == file.path()), "{read:?}");
    assert!(written.is_err(), "{written:?}");
    assert!(file.path().is_dir());
    assert_eq!(names_in(folder.path()), [FILE], "it is not taken for a broken file");
}

#[test]
fn write_when_the_folder_cannot_be_created_should_fail() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let in_the_way = folder.path().join("Rustide");
    fs::write(&in_the_way, "a file, not a folder").expect("the file can be written");

    // Act
    let written = WindowLayoutFile::new(&in_the_way).write(&sections(json!({ "toolWindows": {} })));

    // Assert
    assert!(matches!(&written, Err(WindowLayoutFileError::Unwritable { .. })), "{written:?}");
    assert_eq!(text_in(&in_the_way).as_deref(), Some("a file, not a folder"));
}

/// Covers ADR 0008, point 1: Rustides that write at the same moment lose no section, and nobody ever reads a part of a file.
#[test]
fn write_when_instances_write_at_once_should_keep_the_sections_of_all() {
    // Arrange
    const WRITE_COUNT: usize = 25;
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let start = |instance: usize| {
        let file = WindowLayoutFile::new(folder.path());
        let name = format!("section{instance}");
        thread::spawn(move || {
            let is_kept = |number: usize| file.write(&[(name.clone(), json!(number))].into_iter().collect()).is_ok() && file.read().is_ok();
            (0..WRITE_COUNT).filter(|number| is_kept(*number)).count()
        })
    };

    // Act
    let instances = [0, 1, 2].map(start);
    let kept = instances.map(|instance| instance.join().ok());

    // Assert
    assert_eq!(kept, [Some(WRITE_COUNT); 3]);
    let last = WRITE_COUNT - 1;
    assert_eq!(json_in(&folder.path().join(FILE)), json!({ "format": 1, "section0": last, "section1": last, "section2": last }));
    assert_eq!(names_in(folder.path()), [FILE]);
}
