//! Integration tests for [`FolderPrograms`].

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{App, TestAppContext};
use parking_lot::Mutex;
use rustide_user_interface::{FolderOpener, FolderProgram, FolderPrograms};

/// An opener that writes down what it is told to open, and fails for folders called `broken`.
#[derive(Debug, Default)]
struct RecordedFolders(Mutex<Vec<(FolderProgram, PathBuf)>>);

impl FolderOpener for RecordedFolders {
    fn open(&self, program: FolderProgram, folder: &Path) -> io::Result<()> {
        self.0.lock().push((program, folder.to_path_buf()));
        if folder.ends_with("broken") { Err(io::Error::other("no such program")) } else { Ok(()) }
    }
}

/// Covers SECTX-047: the program is started for each folder in order, up to the first that is not there or that it was not started for.
#[test]
fn open_when_folders_are_given_should_start_the_program_for_each_until_one_fails() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder can be created");
    for name in ["first", "second", "broken"] {
        fs::create_dir_all(root.path().join(name)).expect("the folder can be created");
    }
    let cases: [(&[&str], usize, bool); 4] =
        [(&["first", "second"], 2, true), (&["first", "missing", "second"], 1, false), (&["broken", "first"], 1, false), (&[], 0, true)];

    for program in [FolderProgram::FileManager, FolderProgram::Terminal] {
        for (names, started, is_done) in cases {
            let context = TestAppContext::single();
            let recorded = Arc::new(RecordedFolders::default());
            let used = Arc::<RecordedFolders>::clone(&recorded);
            context.update(|app| FolderPrograms::use_opener(app, used));
            let folders: Vec<PathBuf> = names.iter().map(|name| root.path().join(name)).collect();

            // Act
            let opening = context.update(|app: &mut App| FolderPrograms::open(app, program, folders.clone())).expect("it is tried");
            let outcome = context.foreground_executor().block_test(opening);

            // Assert
            assert_eq!(outcome.is_ok(), is_done, "case: {program:?} {names:?}");
            let expected: Vec<_> = folders.into_iter().take(started).map(|folder| (program, folder)).collect();
            assert_eq!(*recorded.0.lock(), expected, "case: {program:?} {names:?}");
        }
    }
}

/// Covers AGENTS.md rule 30: where nothing can start programs, it says so.
#[test]
fn open_when_there_is_no_opener_should_say_so() {
    // Arrange
    let context = TestAppContext::single();

    // Act
    let opening = context.update(|app: &mut App| FolderPrograms::open(app, FolderProgram::Terminal, Vec::new()));

    // Assert
    assert!(opening.is_err_and(|reason| reason.contains("cannot be opened here")));
}
