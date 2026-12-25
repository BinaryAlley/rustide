//! Unit tests for [`write_whole_file`], [`replace_whole_file`] and [`write_whole_file_if_allowed`]. What a file keeps, and links to files, are tested through
//! `TextFile` in `rustide-workspace`.

use std::{
    cell::Cell,
    fs, io,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

use crate::{CheckedSave, ExpectedFile, SavesFolder, replace_whole_file, write_whole_file, write_whole_file_if_allowed};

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

/// Covers FILECMD-038: the file is the old one or the new one as a whole at every moment, and never a part of one. On Windows its name may be missing while a
/// save runs, and only then; elsewhere it is never missing. As soon as a save has ended the new file is there.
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
    // Counts the beginnings and the ends of the saves, so it is odd while one runs.
    let turns = Arc::new(AtomicUsize::new(0));
    let read_turns = Arc::clone(&turns);
    thread::spawn(move || {
        let mut wrong = Vec::new();
        while stopped.try_recv() == Err(mpsc::TryRecvError::Empty) {
            let turn_before = read_turns.load(Ordering::SeqCst);
            let read = fs::read_to_string(&read_path);
            let was_saved_meanwhile = turn_before % 2 == 1 || read_turns.load(Ordering::SeqCst) != turn_before;
            match read {
                Ok(text) if expected.contains(&text) => {}
                Ok(text) => wrong.push(format!("{} bytes", text.len())),
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    if !(cfg!(windows) && was_saved_meanwhile) {
                        wrong.push(error.to_string());
                    }
                }
                // Windows may refuse to open a file at the moment in which another one takes its place.
                Err(_) => {}
            }
        }
        let _is_awaited = sender.send(wrong);
    });

    // Act
    let written: io::Result<Vec<bool>> = contents
        .iter()
        .cycle()
        .take(200)
        .map(|content| {
            turns.fetch_add(1, Ordering::SeqCst);
            let saved = write_whole_file(&path, content.as_bytes());
            turns.fetch_add(1, Ordering::SeqCst);
            saved?;
            Ok(fs::read_to_string(&path)? == *content)
        })
        .collect();

    // Assert
    drop(stop);
    assert_eq!(seen.recv_timeout(PATIENCE), Ok(Vec::new()));
    assert_eq!(written.map_err(|error| error.to_string()), Ok(vec![true; 200]));
}

/// Covers FINDFILES-057 and FILECMD-042: the new content takes the place of the expected one only. Otherwise the file stays as it is, or missing, and no
/// temporary file is left.
#[test]
fn replace_whole_file_when_called_should_write_only_over_the_expected_content() {
    for (current, expected_result, expected_text) in
        [(Some("old"), true, Some("new")), (Some("somebody else's"), false, Some("somebody else's")), (Some(""), false, Some("")), (None, false, None)]
    {
        for has_saves_folder in [false, true] {
            // Arrange
            let folder = tempfile::tempdir().expect("a temporary folder can be created");
            let saves_path = folder.path().join(".rt").join("saves");
            fs::create_dir_all(&saves_path).expect("the folder can be created");
            let saves = SavesFolder::new(folder.path(), &saves_path);
            let path = folder.path().join("notes.txt");
            if let Some(text) = current {
                fs::write(&path, text).expect("the file can be written");
            }
            let names = || [folder.path(), &saves_path].map(|place| fs::read_dir(place).map_or(0, Iterator::count));
            let before = names();

            // Act
            let result = replace_whole_file(has_saves_folder.then_some(&saves), &path, (b"old", b"new"));

            // Assert
            assert_eq!(result.ok(), Some(expected_result), "{current:?}, {has_saves_folder}");
            assert_eq!(fs::read_to_string(&path).ok().as_deref(), expected_text, "{current:?}, {has_saves_folder}");
            assert_eq!(names(), before, "{current:?}, {has_saves_folder}");
        }
    }
}

/// Covers FILECMD-052: whether the file may still be written is asked once, when all of the new content is on the disk already. A refusal, and a file that
/// appears at the last moment, leave everything as it was, wherever the temporary file is.
#[test]
fn write_whole_file_if_allowed_when_asked_at_the_end_should_write_only_what_is_still_allowed() {
    let refused = || CheckedSave::Refused("switched off".to_owned());
    let cases = [
        ("allowed", None, ExpectedFile::Nothing, CheckedSave::InPlace, Some("new")),
        ("allowed", Some("old"), ExpectedFile::Holding(b"old"), CheckedSave::InPlace, Some("new")),
        ("allowed", Some("old"), ExpectedFile::Anything, CheckedSave::InPlace, Some("new")),
        ("allowed", Some("old"), ExpectedFile::Nothing, CheckedSave::Unexpected, Some("old")),
        ("refused", None, ExpectedFile::Nothing, refused(), None),
        ("refused", Some("old"), ExpectedFile::Holding(b"old"), refused(), Some("old")),
        ("a file appears", None, ExpectedFile::Nothing, CheckedSave::Unexpected, Some("theirs")),
        ("allowed", None, ExpectedFile::Holding(b"old"), CheckedSave::Unexpected, None),
    ];
    for (case, current, expected, outcome, text) in cases {
        for has_saves_folder in [false, true] {
            // Arrange
            let folder = tempfile::tempdir().expect("a temporary folder can be created");
            let saves_path = folder.path().join(".rt").join("saves");
            fs::create_dir_all(&saves_path).expect("the folder can be created");
            let saves = SavesFolder::new(folder.path(), &saves_path);
            let path = folder.path().join("notes.txt");
            if let Some(present) = current {
                fs::write(&path, present).expect("the file can be written");
            }
            let place = if has_saves_folder { saves_path.as_path() } else { folder.path() };
            let has_written_new = Cell::new(None);
            let check = || {
                let entries = fs::read_dir(place).into_iter().flatten().flatten().map(|entry| entry.path());
                let is_on_disk = entries.filter(|other| *other != path).any(|other| fs::read(other).is_ok_and(|content| content == b"new"));
                assert_eq!(has_written_new.replace(Some(is_on_disk)), None, "{case}: it is asked once");
                match case {
                    "refused" => Err("switched off".to_owned()),
                    "a file appears" => fs::write(&path, "theirs").map_err(|error| error.to_string()),
                    _ => Ok(()),
                }
            };

            // Act
            let result = write_whole_file_if_allowed(has_saves_folder.then_some(&saves), &path, b"new", expected, &check);

            // Assert
            let message = format!("{case}, {current:?}, {expected:?}, {has_saves_folder}");
            assert_eq!(result.ok(), Some(outcome.clone()), "{message}");
            assert_eq!(fs::read_to_string(&path).ok().as_deref(), text, "{message}");
            assert!(has_written_new.get().is_none_or(|is_on_disk| is_on_disk), "{message}: it was asked before the content was written");
            let count = |at: &Path| fs::read_dir(at).map_or(0, Iterator::count);
            assert_eq!((count(folder.path()), count(&saves_path)), (1 + usize::from(text.is_some()), 0), "{message}");
        }
    }
}
