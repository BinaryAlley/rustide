//! Integration tests for [`FolderWatch`]: the one watcher for documents, the tree, the projects and Git (OUTSIDE-001, GITBASE-011).

use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
    thread,
};

use rustide_platform::{FolderDepth, FolderWatch, FolderWatchError, FolderWatchEvent, SavesFolder, write_whole_file, write_whole_file_through};
use tempfile::TempDir;

use crate::watched_folders::{WatchedFolders, block_on, read_events};

/// What another program does in a folder.
type Change = fn(&Path) -> io::Result<()>;

/// Covers OUTSIDE-001 and GITBASE-011: whatever another program does to a file is reported with the file's path, under the folder as it was given.
#[test]
fn watch_when_another_program_changes_files_should_report_their_paths() {
    // Arrange
    let changes: [(&str, Change, &[&str]); 8] = [
        ("created", |folder| fs::write(folder.join("new.txt"), "new"), &["new.txt"]),
        ("created with a name in several scripts", |folder| fs::write(folder.join("Ünïcode 文件 файл.cs"), "new"), &["Ünïcode 文件 файл.cs"]),
        ("changed", |folder| fs::write(folder.join("first.txt"), "changed"), &["first.txt"]),
        ("renamed", |folder| fs::rename(folder.join("first.txt"), folder.join("renamed.txt")), &["first.txt", "renamed.txt"]),
        ("deleted", |folder| fs::remove_file(folder.join("first.txt")), &["first.txt"]),
        (
            "saved by renaming a new file over the old one",
            |folder| {
                fs::write(folder.join("first.txt~"), "changed")?;
                fs::rename(folder.join("first.txt~"), folder.join("first.txt"))
            },
            &["first.txt"],
        ),
        ("changed deep inside", |folder| fs::write(folder.join("inner").join("deep").join("second.txt"), "changed"), &["inner/deep/second.txt"]),
        ("deleted with its folder", |folder| fs::remove_dir_all(folder.join("inner").join("deep")), &["inner/deep"]),
    ];

    for (case, change, names) in changes {
        let mut folders = WatchedFolders::new(&["project/inner/deep"]).expect("the watch starts");
        folders.write("project/first.txt", "first").expect("the folder is there");
        folders.write("project/inner/deep/second.txt", "second").expect("the folder is there");
        folders.watch("project", FolderDepth::WithSubfolders).expect("the folder can be followed");
        let project = folders.path("project");
        let mut missing: Vec<PathBuf> = names.iter().map(|name| folders.path(&format!("project/{name}"))).collect();

        // Act
        change(&project).expect("the files can be changed");

        // Assert
        while let Some(awaited) = missing.pop() {
            let reported = folders.wait_for(&awaited).unwrap_or_else(|error| panic!("case: {case}: {error}"));
            assert!(reported.iter().all(|path| path.starts_with(&project)), "case: {case}: {reported:?}");
            missing.retain(|path| !reported.contains(path));
        }
    }
}

/// Covers FILECMD-038 and OUTSIDE-001: a save is reported as a change of the file, and nothing appears and goes beside it.
#[test]
fn watch_when_a_file_is_saved_should_report_it_and_no_temporary_file() {
    // Arrange
    let mut folders = WatchedFolders::new(&["project"]).expect("the watch starts");
    folders.write("project/saved.txt", "old").expect("the folder is there");
    folders.watch("project", FolderDepth::WithSubfolders).expect("the folder can be followed");

    // Act
    write_whole_file(&folders.path("project/saved.txt"), b"new").expect("the file can be saved");
    let reported = folders.reported_until("project/marker.txt").expect("changes are reported");

    // Assert
    let expected = ["project/marker.txt", "project/saved.txt"].map(|name| folders.path(name));
    assert_eq!(reported, BTreeSet::from(expected));
}

/// Covers FILECMD-044 and SOLSTATE-002: with the temporary file in the folder of the solution only the saved file is reported, and nothing in that folder.
#[test]
fn watch_when_a_file_is_saved_through_the_folder_of_the_solution_should_report_only_the_file() {
    // Arrange
    let mut folders = WatchedFolders::new(&["project/inner", "project/.rt/saves"]).expect("the watch starts");
    folders.write("project/inner/saved.txt", "old").expect("the folder is there");
    folders.watch("project", FolderDepth::WithSubfolders).expect("the folder can be followed");
    let saves = SavesFolder::new(&folders.path("project"), &folders.path("project/.rt/saves"));
    let path = folders.path("project/inner/saved.txt");

    // Act
    write_whole_file_through(&saves, &path, b"new").expect("the file can be saved");
    let reported = folders.reported_until("project/marker.txt").expect("changes are reported");

    // Assert
    assert!(reported.contains(&path), "{reported:?}");
    assert!(!reported.iter().any(|known| known.starts_with(folders.path("project/.rt"))), "{reported:?}");
}

/// A folder that was reported is followed from then on, so that whoever looks into it after the report misses nothing.
#[test]
fn watch_when_a_folder_appears_should_report_it_and_follow_what_is_in_it() {
    // Arrange
    let ways: [(&str, Change); 2] = [
        ("created", |root| fs::create_dir_all(root.join("project").join("added"))),
        ("moved in with its files", |root| fs::rename(root.join("outside"), root.join("project").join("added"))),
    ];

    for (case, appear) in ways {
        let mut folders = WatchedFolders::new(&["project", "outside"]).expect("the watch starts");
        folders.write("outside/old.txt", "old").expect("the folder is there");
        folders.watch("project", FolderDepth::WithSubfolders).expect("the folder can be followed");

        // Act
        let parent = folders.path("project").parent().map(Path::to_owned).expect("the folder has a parent");
        appear(&parent).expect("the folder can appear");
        let appeared = folders.wait_for(&folders.path("project/added"));
        let inside = folders.reported_until("project/added/new.txt");

        // Assert
        assert!(appeared.is_ok(), "case: {case}: {appeared:?}");
        assert!(inside.is_ok(), "case: {case}: {inside:?}");
    }
}

/// Covers OUTSIDE-001: the folder of a document that lies elsewhere, such as the user's home folder, is followed without everything below it.
#[test]
fn watch_when_only_the_folder_is_asked_for_should_not_report_files_in_its_subfolders() {
    // Arrange
    let mut folders = WatchedFolders::new(&["home/documents"]).expect("the watch starts");
    folders.watch("home", FolderDepth::FolderOnly).expect("the folder can be followed");

    // Act
    folders.write("home/documents/deep.txt", "deep").expect("the folder is there");
    let reported = folders.reported_until("home/direct.txt").expect("a file directly in the folder is reported");

    // Assert
    assert!(!reported.contains(&folders.path("home/documents/deep.txt")), "{reported:?}");
}

/// Rustide and Git read files all the time: a watch that reported it would start the next read, without end. Only the first time, Windows may still announce
/// an earlier change of a folder when it is read.
#[test]
fn watch_when_files_are_read_again_and_again_should_not_report_them() {
    // Arrange
    let mut folders = WatchedFolders::new(&["project/inner"]).expect("the watch starts");
    folders.write("project/inner/read.txt", "text").expect("the folder is there");
    folders.watch("project", FolderDepth::WithSubfolders).expect("the folder can be followed");
    let read = || {
        let text = fs::read_to_string(folders.path("project/inner/read.txt")).expect("the file is there");
        let count = fs::read_dir(folders.path("project/inner")).expect("the folder is there").count();
        (text, count)
    };
    let first = read();
    folders.reported_until("project/first.txt").expect("the first marker is reported");

    // Act
    let second = read();
    let reported = folders.reported_until("project/second.txt").expect("the second marker is reported");

    // Assert
    assert_eq!(first, ("text".to_owned(), 1));
    assert_eq!(second, first);
    assert!(!reported.iter().any(|path| path.starts_with(folders.path("project/inner"))), "{reported:?}");
}

/// Covers OUTSIDE-001: the folders change while Rustide runs, and each is followed on its own, also when one lies inside another, as a solution inside its
/// repository.
#[test]
fn unwatch_when_other_folders_are_followed_should_stop_reporting_only_that_folder() {
    // Arrange
    let mut folders = WatchedFolders::new(&["repository/solution", "elsewhere"]).expect("the watch starts");
    folders.watch("repository", FolderDepth::WithSubfolders).expect("the folder can be followed");
    folders.watch("repository/solution", FolderDepth::WithSubfolders).expect("the folder can be followed");
    folders.watch("elsewhere", FolderDepth::FolderOnly).expect("the folder can be followed");
    let repository = folders.path("repository");

    // Act
    folders.watch.unwatch(&repository);
    folders.write("repository/unfollowed.txt", "text").expect("the folder is there");
    let mut reported = folders.reported_until("repository/solution/marker.txt").expect("the inner folder is still followed");
    reported.extend(folders.reported_until("elsewhere/marker.txt").expect("the other folder is still followed"));

    // Assert
    assert!(!reported.contains(&folders.path("repository/unfollowed.txt")), "{reported:?}");
    assert_eq!(
        folders.watch.folders(),
        [(folders.path("repository/solution"), FolderDepth::WithSubfolders), (folders.path("elsewhere"), FolderDepth::FolderOnly)]
    );
}

#[test]
fn unwatch_when_the_folder_is_not_followed_should_change_nothing() {
    // Arrange
    let mut folders = WatchedFolders::new(&["project"]).expect("the watch starts");
    folders.watch("project", FolderDepth::FolderOnly).expect("the folder can be followed");
    let unknown = folders.path("unknown");

    // Act
    folders.watch.unwatch(&unknown);

    // Assert
    assert_eq!(folders.watch.folders(), [(folders.path("project"), FolderDepth::FolderOnly)]);
    let reported = folders.reported_until("project/marker.txt");
    assert!(reported.is_ok(), "{reported:?}");
}

#[test]
fn watch_when_the_folder_is_followed_already_should_take_the_new_depth() {
    // Arrange
    let mut folders = WatchedFolders::new(&["project/inner"]).expect("the watch starts");
    folders.watch("project", FolderDepth::FolderOnly).expect("the folder can be followed");

    // Act
    folders.watch("project", FolderDepth::WithSubfolders).expect("the folder can be followed again");

    // Assert
    assert_eq!(folders.watch.folders(), [(folders.path("project"), FolderDepth::WithSubfolders)]);
    let deep = folders.reported_until("project/inner/deep.txt");
    assert!(deep.is_ok(), "{deep:?}");
}

#[test]
fn watch_when_there_is_no_such_folder_should_fail_and_keep_following_the_others() {
    // Arrange
    let mut folders = WatchedFolders::new(&["project"]).expect("the watch starts");
    folders.write("project/file.txt", "text").expect("the folder is there");
    folders.watch("project", FolderDepth::WithSubfolders).expect("the folder can be followed");

    for name in ["missing", "project/file.txt"] {
        let path = folders.path(name);

        // Act
        let result = folders.watch.watch(&path, FolderDepth::WithSubfolders);

        // Assert
        assert!(matches!(&result, Err(FolderWatchError::NoFolder { path: failed }) if *failed == path), "case: {name}: {result:?}");
        assert!(result.is_err_and(|error| error.to_string().contains(&path.display().to_string())), "case: {name}");
    }
    assert_eq!(folders.watch.folders(), [(folders.path("project"), FolderDepth::WithSubfolders)]);
    let reported = folders.reported_until("project/marker.txt");
    assert!(reported.is_ok(), "{reported:?}");
}

/// Covers OUTSIDE-006: following a folder keeps no other program from renaming or deleting what is in it, or the folder itself.
#[test]
fn watch_when_other_programs_rename_and_delete_should_not_be_in_their_way() {
    // Arrange
    let mut folders = WatchedFolders::new(&["project/inner/deep"]).expect("the watch starts");
    folders.write("project/inner/deep/file.txt", "text").expect("the folder is there");
    folders.watch("project", FolderDepth::WithSubfolders).expect("the folder can be followed");

    // Act
    let results = [
        fs::rename(folders.path("project/inner/deep/file.txt"), folders.path("project/inner/deep/renamed.txt")),
        fs::rename(folders.path("project/inner"), folders.path("project/outer")),
        fs::remove_dir_all(folders.path("project/outer")),
        fs::rename(folders.path("project"), folders.path("moved")),
        fs::remove_dir_all(folders.path("moved")),
    ];

    // Assert
    assert!(results.iter().all(Result::is_ok), "{results:?}");
}

/// When a followed folder itself goes, its own path is reported and it is no longer followed. It can be followed again when it is back, as after switching to
/// another branch and back.
#[test]
fn watch_when_the_followed_folder_is_deleted_should_report_it_and_let_it_be_followed_again() {
    // Arrange
    let mut folders = WatchedFolders::new(&["project", "other"]).expect("the watch starts");
    folders.watch("project", FolderDepth::WithSubfolders).expect("the folder can be followed");
    folders.watch("other", FolderDepth::WithSubfolders).expect("the folder can be followed");
    let project = folders.path("project");

    // Act
    fs::remove_dir_all(&project).expect("the folder can be deleted");

    // Assert
    let gone = folders.wait_for(&project);
    assert!(gone.is_ok(), "{gone:?}");
    assert_eq!(folders.watch.folders(), [(folders.path("other"), FolderDepth::WithSubfolders)]);
    fs::create_dir_all(&project).expect("the folder can be created again");
    folders.watch("project", FolderDepth::WithSubfolders).expect("the folder can be followed again");
    let followed_again = folders.reported_until("project/marker.txt");
    assert!(followed_again.is_ok(), "{followed_again:?}");
}

/// Following a large folder can take a while, so it is done away from the UI thread (AGENTS.md rule 24).
#[test]
fn start_when_called_on_another_thread_should_hand_over_a_working_watch() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let followed = folder.path().to_owned();

    // Act
    let worker = thread::spawn(move || {
        let (mut watch, events) = FolderWatch::start()?;
        watch.watch(&followed, FolderDepth::WithSubfolders)?;
        Ok::<_, FolderWatchError>((watch, events))
    });
    let (watch, mut events) = worker.join().expect("the thread does not panic").expect("the watch starts");

    // Assert
    assert_eq!(watch.folders(), [(folder.path().to_owned(), FolderDepth::WithSubfolders)]);
    fs::write(folder.path().join("new.txt"), "new").expect("the folder is there");
    let event = block_on(events.next());
    assert!(matches!(event, Some(FolderWatchEvent::Changed { .. })), "{event:?}");
}

#[test]
fn next_when_the_watch_is_dropped_should_end() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let (mut watch, events) = FolderWatch::start().expect("the watch starts");
    watch.watch(folder.path(), FolderDepth::WithSubfolders).expect("the folder can be followed");

    // Act
    drop(watch);

    // Assert
    let left: Vec<FolderWatchEvent> = read_events(events).into_iter().collect();
    assert_eq!(left, [], "nothing had changed");
}

/// A watch that gets its changes from a reporter instead of the operating system is the same for whoever reads the events, so features can be tested without
/// changing files.
#[test]
fn with_reporter_when_changes_are_reported_should_deliver_them_like_those_of_the_system() {
    // Arrange
    let (mut watch, mut events, reporter) = FolderWatch::with_reporter();
    let folder = PathBuf::from("a folder that does not exist");
    watch.watch(&folder, FolderDepth::WithSubfolders).expect("nothing is asked of the system");
    let followed = watch.folders();

    // Act
    reporter.changed([folder.join("a.txt"), folder.join("b.txt")]);
    reporter.changed([folder.join("a.txt")]);
    let together = block_on(events.next());
    reporter.changes_lost();
    let lost = block_on(events.next());
    reporter.changed([folder.join("last.txt")]);
    watch.unwatch(&folder);
    let after_unwatch = watch.folders();
    drop(watch);
    let final_change = block_on(events.next());
    let end = block_on(events.next());

    // Assert
    assert_eq!(followed, [(folder.clone(), FolderDepth::WithSubfolders)]);
    assert_eq!(after_unwatch, []);
    assert_eq!(together, Some(FolderWatchEvent::Changed { paths: vec![folder.join("a.txt"), folder.join("b.txt")] }));
    assert_eq!(lost, Some(FolderWatchEvent::ChangesLost));
    assert_eq!(final_change, Some(FolderWatchEvent::Changed { paths: vec![folder.join("last.txt")] }), "what was waiting still comes");
    assert_eq!(end, None);
}

/// Covers OUTSIDE-003 and GITBASE-017: however many files change while nobody reads, the memory is limited, the loss is said once, and the watch goes on.
#[test]
fn next_when_too_many_changes_waited_should_say_that_changes_were_lost_and_go_on() {
    // Arrange
    let (_watch, mut events, reporter) = FolderWatch::with_reporter();
    let path = |number: usize| PathBuf::from(format!("{number}.txt"));
    reporter.changed((0..FolderWatch::MAXIMUM_WAITING_PATHS).map(path));
    let full = block_on(events.next());

    // Act
    reporter.changed((0..=FolderWatch::MAXIMUM_WAITING_PATHS).map(path));
    let lost = block_on(events.next());
    reporter.changed([path(1)]);
    let after = block_on(events.next());

    // Assert
    let count = match full {
        Some(FolderWatchEvent::Changed { paths }) => paths.len(),
        Some(FolderWatchEvent::ChangesLost) | None => 0,
    };
    assert_eq!(count, FolderWatch::MAXIMUM_WAITING_PATHS, "as many as allowed are all named");
    assert_eq!(lost, Some(FolderWatchEvent::ChangesLost));
    assert_eq!(after, Some(FolderWatchEvent::Changed { paths: vec![path(1)] }));
}

/// Covers OUTSIDE-007: a folder with projects and files can be renamed while the solution is open, and Rustide follows. A watcher for the inner folder alone
/// would make Windows refuse it.
#[test]
fn watch_when_another_program_renames_a_folder_inside_should_let_it_and_report_it() {
    // Arrange
    for has_inner_folder in [false, true] {
        let mut folders = WatchedFolders::new(&["solution/source/project/deep"]).expect("the watch starts");
        folders.write("solution/source/file.txt", "text").expect("the folder is there");
        folders.write("solution/source/project/deep/file.txt", "text").expect("the folder is there");
        folders.watch("solution", FolderDepth::WithSubfolders).expect("the folder can be followed");
        if has_inner_folder {
            folders.watch("solution/source/project", FolderDepth::WithSubfolders).expect("the folder can be followed");
        }

        // Act
        let renamed = fs::rename(folders.path("solution/source"), folders.path("solution/renamed"));

        // Assert
        assert!(renamed.is_ok(), "inner folder: {has_inner_folder}: {renamed:?}");
        let mut reported = folders.wait_for(&folders.path("solution/renamed")).expect("the new name is reported");
        reported.extend(folders.reported_until("solution/renamed/project/deep/new.txt").expect("the renamed folder is followed"));
        assert!(reported.contains(&folders.path("solution/source")), "inner folder: {has_inner_folder}: {reported:?}");
        assert_eq!(reported.contains(&folders.path("solution/source/project")), has_inner_folder, "a followed folder that went is reported: {reported:?}");
        assert_eq!(folders.watch.folders(), [(folders.path("solution"), FolderDepth::WithSubfolders)]);
    }
}

/// Covers OUTSIDE-007 when the folders are followed from the inside out, as when a document is opened before its solution.
#[test]
fn watch_when_the_folder_contains_followed_ones_should_take_them_over_and_say_that_changes_may_be_lost() {
    // Arrange
    let mut folders = WatchedFolders::new(&["solution/source/project"]).expect("the watch starts");
    folders.watch("solution/source/project", FolderDepth::FolderOnly).expect("the folder can be followed");

    // Act
    folders.watch("solution", FolderDepth::WithSubfolders).expect("the folder can be followed");

    // Assert
    let lost = folders.wait_for(&folders.path("never reported"));
    assert_eq!(lost, Err("changes were lost".to_owned()));
    let inner = folders.reported_until("solution/source/project/file.txt");
    assert!(inner.is_ok(), "{inner:?}");
    let renamed = fs::rename(folders.path("solution/source"), folders.path("solution/renamed"));
    assert!(renamed.is_ok(), "{renamed:?}");
}

/// Covers OUTSIDE-007: the folder of a solution can be renamed while it is open. Its new name is not known, so it is no longer followed.
#[test]
fn watch_when_the_followed_folder_is_renamed_should_report_it_and_no_longer_follow_it() {
    // Arrange
    let mut folders = WatchedFolders::new(&["project/inner"]).expect("the watch starts");
    folders.watch("project", FolderDepth::WithSubfolders).expect("the folder can be followed");

    // Act
    let renamed = fs::rename(folders.path("project"), folders.path("renamed"));

    // Assert
    assert!(renamed.is_ok(), "{renamed:?}");
    let gone = folders.wait_for(&folders.path("project"));
    assert!(gone.is_ok(), "{gone:?}");
    assert_eq!(folders.watch.folders(), []);
}
