//! Unit tests for [`write_whole_file`]. What a file keeps, and links to files, are tested through `TextFile` in `rustide-workspace`.

use std::{fs, io, sync::mpsc, thread, time::Duration};

use crate::write_whole_file;

/// How long a test waits for the threads it started before it fails. They never make a test wait this long.
const PATIENCE: Duration = Duration::from_secs(20);

#[test]
fn write_whole_file_when_called_should_replace_everything_that_was_there() {
    for (case, earlier) in [("no file", None), ("an empty file", Some("")), ("a longer file", Some("much longer than what comes"))] {
        for content in ["", "new"] {
            // Arrange
            let folder = tempfile::tempdir().expect("a temporary folder can be created");
            let path = folder.path().join("notes.txt");
            if let Some(text) = earlier {
                fs::write(&path, text).expect("the file can be written");
            }

            // Act
            let written = write_whole_file(&path, content.as_bytes());

            // Assert
            assert!(written.is_ok(), "case: {case}: {written:?}");
            assert_eq!(fs::read_to_string(&path).ok().as_deref(), Some(content), "case: {case}");
            assert_eq!(fs::read_dir(folder.path()).map(Iterator::count).ok(), Some(1), "case: {case}");
        }
    }
}

#[test]
fn write_whole_file_when_there_is_something_else_than_a_file_should_say_so() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");

    // Act
    let written = write_whole_file(folder.path(), b"text");

    // Assert
    assert_eq!(written.map_err(|error| (error.kind(), error.to_string())), Err((io::ErrorKind::InvalidInput, "this is not a file".to_owned())));
}

/// Covers FILECMD-038: the file is the old one or the new one as a whole at every moment, so there is never none, and never a part of one.
#[test]
fn write_whole_file_when_others_read_meanwhile_should_never_show_them_a_part_or_nothing() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("notes.txt");
    let contents = ["a".repeat(50_000), "b".repeat(70_000)];
    fs::write(&path, &contents[0]).expect("the file can be written");
    let (stop, stopped) = mpsc::channel::<()>();
    let (sender, seen) = mpsc::channel();
    let (read_path, expected) = (path.clone(), contents.clone());
    thread::spawn(move || {
        let mut wrong = Vec::new();
        while stopped.try_recv() == Err(mpsc::TryRecvError::Empty) {
            match fs::read_to_string(&read_path) {
                Ok(text) if expected.contains(&text) => {}
                Ok(text) => wrong.push(format!("{} bytes", text.len())),
                Err(error) if error.kind() == io::ErrorKind::NotFound => wrong.push(error.to_string()),
                // Windows may refuse to open a file at the moment in which another one takes its place.
                Err(_) => {}
            }
        }
        let _is_awaited = sender.send(wrong);
    });

    // Act
    let written: io::Result<()> = contents.iter().cycle().take(200).try_for_each(|content| write_whole_file(&path, content.as_bytes()));

    // Assert
    drop(stop);
    assert_eq!(seen.recv_timeout(PATIENCE), Ok(Vec::new()));
    assert!(written.is_ok(), "{written:?}");
}
