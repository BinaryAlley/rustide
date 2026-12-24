//! Integration tests for [`rustide_git::GitService`]: what makes it read again, and how often it may (GITBASE-011 to GITBASE-017).

use std::{cell::Cell, fs, rc::Rc, sync::Arc, time::Duration};

use gpui::AppContext as _;
use rustide_git::{
    RepositoryPath, RepositoryReading, RepositorySnapshot,
    fixtures::{FakeRepositoryReader, RepositorySnapshotFixture, RepositorySnapshotOverrides, TestRepository},
};
use rustide_platform::{FolderDepth, FolderWatch};
use rustide_testkit::Override;
use rustide_user_interface::ConventionFileChanges;
use serde_json::json;

use crate::git_shell::{GitShell, PART_OF_PAUSE, PAUSE, field};

/// Returns a repository that ignores the folder `src/bin`.
fn sample_snapshot() -> RepositorySnapshot {
    let mut snapshot_fixture = RepositorySnapshotFixture::default();
    snapshot_fixture.create_with(RepositorySnapshotOverrides {
        ignored_folders: Override::Fixed(vec![RepositoryPath::from_bytes(b"src/bin".to_vec())]),
        ..RepositorySnapshotOverrides::default()
    })
}

/// Returns the result of a read that found `snapshot`.
fn ready(snapshot: &RepositorySnapshot) -> RepositoryReading {
    RepositoryReading::Ready(Box::new(snapshot.clone()))
}

/// Covers GITBASE-011 and GITBASE-013: a changed file and a change of the repository's own data.
#[test]
fn changed_when_something_changes_on_disk_should_read_once_after_a_pause() {
    // Arrange
    let snapshot = sample_snapshot();
    let cases = [snapshot.top_folder.join("a.txt"), snapshot.top_folder.join(".git").join("HEAD")];

    for path in cases {
        let shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");

        // Act
        shell.changes.changed([path.clone()]);

        // Assert
        shell.pass(PART_OF_PAUSE);
        assert!(shell.next_read().is_none(), "more changes may follow: {path:?}");
        shell.pass(PART_OF_PAUSE);
        shell.answer_next(ready(&snapshot)).expect("the change is read");
        shell.pass(PAUSE * 10);
        assert!(shell.next_read().is_none(), "one change makes one read: {path:?}");
    }
}

/// Covers CONVENTION-060: editors hear of a file with coding conventions, also of one that Git ignores.
#[test]
fn changed_when_a_convention_file_changes_should_tell_the_editors() {
    // Arrange
    let snapshot = sample_snapshot();
    let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    let told = Rc::new(Cell::new(0));
    let counted = Rc::clone(&told);
    let listener = shell.context.new(|context| {
        ConventionFileChanges::observe(context, move |(): &mut (), _| counted.set(counted.get() + 1)).detach();
    });

    for (name, expected) in [("src/Cart.cs", 0), ("src/.editorconfig", 1), ("src/bin/.editorconfig", 2)] {
        // Act
        shell.changes.changed([snapshot.top_folder.join(name)]);
        shell.pass(PART_OF_PAUSE);

        // Assert
        assert_eq!(told.get(), expected, "{name}");
    }
    drop(listener);
}

/// Covers GITBASE-013: a build changes files for minutes, and the state must not wait for its end.
#[test]
fn changed_when_changes_keep_coming_should_read_after_the_last_or_after_two_seconds() {
    // Arrange
    let snapshot = sample_snapshot();
    let shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    let mut started_after = Vec::new();

    // Act
    for number in 1..=10_u32 {
        shell.changes.changed([snapshot.top_folder.join(format!("{number}.txt"))]);
        shell.pass(PART_OF_PAUSE);
        if let Some(read) = shell.next_read() {
            started_after.push(PART_OF_PAUSE * number);
            assert!(read.answer(ready(&snapshot)));
        }
    }

    // Assert
    let first = started_after.first().copied().unwrap_or_default();
    assert!(first > PAUSE && first <= Duration::from_millis(2_400), "the first read started after {first:?}");
    assert!(started_after.len() <= 2, "four seconds of changes: {started_after:?}");
}

/// Covers GITBASE-013: one read at a time, and changes during it make exactly one more.
#[test]
fn changed_when_a_read_runs_should_read_once_more_after_it() {
    // Arrange
    let snapshot = sample_snapshot();
    let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    shell.refresh();
    let running = shell.next_read().expect("a read was started");

    // Act
    for name in ["a.txt", "b.txt", "c.txt"] {
        shell.changes.changed([snapshot.top_folder.join(name)]);
        shell.pass(PAUSE);
    }

    // Assert
    assert!(shell.next_read().is_none(), "two reads run at the same time");
    assert!(!running.is_unwanted(), "a read that is always given up never ends");
    assert!(running.answer(ready(&snapshot)));
    shell.pass(Duration::from_secs(5));
    shell.answer_next(ready(&snapshot)).expect("the changes are read");
    shell.pass(Duration::from_secs(5));
    assert!(shell.next_read().is_none(), "all changes were read");
}

/// Covers GITBASE-013: where reading is slow, it does not go on all the time.
#[test]
fn changed_when_the_last_read_took_long_should_pause_as_long() {
    // Arrange
    let snapshot = sample_snapshot();
    let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    shell.refresh();
    shell.pass(Duration::from_secs(5));
    shell.answer_next(ready(&snapshot)).expect("the read is wanted");

    // Act
    shell.changes.changed([snapshot.top_folder.join("a.txt")]);

    // Assert
    shell.pass(Duration::from_millis(4_500));
    assert!(shell.next_read().is_none(), "the pause is as long as the read was");
    shell.pass(Duration::from_secs(1));
    assert!(shell.next_read().is_some(), "the change is read after the pause");
}

/// Covers GITBASE-013 and GITBASE-014: a person who asks does not wait for a pause, and still never makes two reads run at once.
#[test]
fn refresh_when_a_pause_or_a_read_is_going_on_should_read_as_soon_as_possible() {
    // Arrange
    let snapshot = sample_snapshot();
    let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    shell.refresh();
    shell.pass(Duration::from_secs(5));
    shell.answer_next(ready(&snapshot)).expect("the read is wanted");
    shell.changes.changed([snapshot.top_folder.join("a.txt")]);
    shell.context.run_until_parked();

    // Act
    shell.refresh();
    let during_the_pause = shell.next_read();
    shell.refresh();
    let during_the_read = shell.next_read();

    // Assert
    let running = during_the_pause.expect("refreshing reads at once");
    assert!(during_the_read.is_none(), "two reads run at the same time");
    assert!(running.answer(ready(&snapshot)));
    shell.answer_next(ready(&snapshot)).expect("the second refresh reads as soon as the first has ended");
    shell.pass(Duration::from_secs(20));
    assert!(shell.next_read().is_none(), "the change was read with the refresh");
}

/// Covers GITBASE-013: build output that the repository ignores as a whole starts no read, unless something else changed with it.
#[test]
fn changed_when_only_ignored_folders_changed_should_not_read() {
    // Arrange
    let snapshot = sample_snapshot();
    let shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    let output = snapshot.top_folder.join("src").join("bin").join("Debug").join("Shop.dll");

    // Act
    shell.changes.changed([output.clone()]);
    shell.pass(Duration::from_secs(5));
    let after_output = shell.next_read().is_some();
    shell.changes.changed([output, snapshot.top_folder.join("src").join("binary.txt")]);
    shell.pass(PAUSE);
    let after_both = shell.next_read().is_some();

    // Assert
    assert_eq!((after_output, after_both), (false, true));
}

/// Covers SOLSTATE-002: what Rustide itself remembers beside the solution is no change by somebody else, also right after the folder was made, when the last
/// read did not know yet that it is ignored.
#[test]
fn changed_when_only_the_folder_of_remembered_things_changed_should_not_read() {
    // Arrange
    let snapshot = sample_snapshot();
    let shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    let folder = snapshot.top_folder.join(".rt");
    let written = [folder.clone(), folder.join(".gitignore"), folder.join("Shop.slnx"), folder.join("Shop.slnx").join("builds").join("a.json")];

    // Act
    shell.changes.changed(written.clone());
    shell.pass(Duration::from_secs(5));
    let after_remembering = shell.next_read().is_some();
    shell.changes.changed(written.into_iter().chain([snapshot.top_folder.join(".rtf").join("a.txt")]));
    shell.pass(PAUSE);
    let after_both = shell.next_read().is_some();

    // Assert
    assert_eq!((after_remembering, after_both), (false, true));
}

/// Covers GITBASE-017.
#[test]
fn changes_lost_when_reported_should_read_the_whole_state() {
    // Arrange
    let shell = GitShell::with_snapshot(&sample_snapshot()).expect("the repository is read");

    // Act
    shell.changes.changes_lost();
    shell.pass(PAUSE);

    // Assert
    assert!(shell.next_read().is_some());
}

/// Covers GITBASE-005 and GITBASE-011, also where there was no repository before.
#[test]
fn window_activated_when_a_solution_is_open_should_read_again() {
    // Arrange
    let snapshot = sample_snapshot();

    for reading in [ready(&snapshot), RepositoryReading::NoRepository, RepositoryReading::GitNotFound] {
        let case = format!("after {reading:?}");
        let mut shell = GitShell::new().expect("the service can be created");
        shell.open_solution(&snapshot.top_folder);
        shell.answer_next(reading).expect("the read is wanted");

        // Act
        shell.activate_window();

        // Assert
        shell.pass(PAUSE);
        assert_eq!(shell.answer_next(ready(&snapshot)), Ok(()), "{case}");
        assert_eq!(field(&shell.repository(), "/status"), Some(json!("ready")), "{case}");
    }
}

/// Covers GITBASE-011 and GITBASE-012: the state is that of the files on disk.
#[test]
fn set_dirty_when_a_document_is_edited_and_saved_should_read_only_after_saving() {
    // Arrange
    let snapshot = sample_snapshot();
    let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    let document = shell.open_document(&snapshot.top_folder.join("a.txt"));
    let mut reads = Vec::new();

    // Act
    for is_dirty in [true, true, false, false] {
        document.update(&mut shell.context, |view, view_context| view.set_dirty(is_dirty, view_context));
        shell.pass(Duration::from_secs(5));
        let read = shell.next_read();
        reads.push(read.is_some());
        if let Some(started) = read {
            assert!(started.answer(ready(&snapshot)));
        }
    }

    // Assert
    assert_eq!(reads, [false, false, true, false], "typed, typed again, saved, moved the caret");
}

/// Covers GITBASE-015: what was to be read belonged to the solution that is closed.
#[test]
fn close_when_changes_wait_to_be_read_should_not_read_them() {
    // Arrange
    let snapshot = sample_snapshot();
    let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    shell.changes.changed([snapshot.top_folder.join("a.txt")]);
    shell.pass(PART_OF_PAUSE);

    // Act
    shell.close_solution();

    // Assert
    shell.pass(Duration::from_secs(5));
    assert!(shell.next_read().is_none());
}

/// Covers GITBASE-017: a folder that cannot be watched, here because it is not there, leaves the other ways to notice changes.
#[test]
fn window_activated_when_the_folder_cannot_be_watched_should_still_read() {
    // Arrange
    let reader = FakeRepositoryReader::default();
    let watch = FolderWatch::start().expect("folders can be watched");
    let mut shell = GitShell::with_reader_and_watch(Arc::new(reader.clone()), watch).expect("the service can be created");
    let snapshot = sample_snapshot();
    shell.open_solution(&snapshot.top_folder);
    assert!(reader.next_read().expect("the first read starts at once").answer(ready(&snapshot)));
    shell.pass(PAUSE);

    // Act
    shell.activate_window();

    // Assert
    shell.pass(PAUSE);
    assert!(reader.next_read().is_some());
    assert_eq!(field(&shell.repository(), "/status"), Some(json!("ready")));
}

/// Covers GITBASE-002 and GITBASE-011 with the operating system's reports and the installed Git: a file that another program writes, and a commit made in a
/// terminal, which in a linked worktree changes nothing in the folder with the files.
#[test]
fn changed_when_another_program_changes_the_repository_should_show_it() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("a.txt", "a").expect("git works");
    repository.git(["worktree", "add", "--quiet", "-b", "other", "../linked"]).expect("git works");
    let linked = repository.root().join("linked");
    let cases = [("a file", repository.folder(), repository.folder()), ("a commit", linked.clone(), repository.path(".git"))];

    for (case, folder, changed_folder) in cases {
        let watch = FolderWatch::start().expect("folders can be watched");
        let mut shell = GitShell::with_reader_and_watch(Arc::new(repository.program()), watch).expect("the service can be created");
        shell.open_solution(&folder);
        shell.finish_reading();
        let before = field(&shell.repository(), "/stateNumber");
        let (mut own_watch, mut own_events) = FolderWatch::start().expect("folders can be watched");
        own_watch.watch(&changed_folder, FolderDepth::WithSubfolders).expect("the folder can be watched");

        // Act
        // The service may hear of a change later than this test does. The next round then makes another change, which gives it more time.
        let mut round = 0;
        while field(&shell.repository(), "/stateNumber") == before && round < 50 {
            round += 1;
            if folder == linked {
                repository.git_in(&folder, ["commit", "--quiet", "--allow-empty", "--message", "a commit"], b"").expect("git works");
            } else {
                repository.write(&format!("new {round}.txt"), "new").expect("the folder is writable");
            }
            shell.context.executor().allow_parking();
            let event = shell.context.foreground_executor().block_test(own_events.next());
            assert!(event.is_some(), "the watch of the test ended");
            shell.pass(Duration::from_secs(60));
            shell.finish_reading();
        }

        // Assert
        assert_ne!(field(&shell.repository(), "/stateNumber"), before, "case: {case}");
    }
}

/// Covers GITBASE-013 with the operating system's reports, which name the folder that holds the output as well as the output.
#[test]
fn changed_when_another_program_writes_build_output_should_not_read() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file(".gitignore", "bin/\n").expect("git works");
    repository.write("bin/first.dll", "out").expect("the folder is writable");
    let reader = FakeRepositoryReader::default();
    let watch = FolderWatch::start().expect("folders can be watched");
    let mut shell = GitShell::with_reader_and_watch(Arc::new(reader.clone()), watch).expect("the service can be created");
    let snapshot = RepositorySnapshotFixture::default().create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(repository.folder()),
        ignored_folders: Override::Fixed(vec![RepositoryPath::from_bytes(b"bin".to_vec())]),
        ..RepositorySnapshotOverrides::default()
    });
    shell.open_solution(&repository.folder());
    assert!(reader.next_read().expect("the first read starts at once").answer(ready(&snapshot)));
    shell.pass(PAUSE);
    let (mut own_watch, mut own_events) = FolderWatch::start().expect("folders can be watched");
    own_watch.watch(&repository.folder(), FolderDepth::WithSubfolders).expect("the folder can be watched");
    shell.context.executor().allow_parking();

    // Act
    for number in 0..5 {
        repository.write(&format!("bin/{number}.dll"), "out").expect("the folder is writable");
        let event = shell.context.foreground_executor().block_test(own_events.next());
        assert!(event.is_some(), "the watch of the test ended");
        shell.pass(Duration::from_secs(5));
    }

    // Assert
    assert!(reader.next_read().is_none(), "build output was read");
}

/// Covers OUTSIDE-001 and OUTSIDE-007: Windows refuses to rename a folder while one below it is watched. The repository's data mostly lies inside the top
/// folder, and that of a linked worktree lies inside the data of the repository, so each would be in the way if the operating system were asked to watch it on
/// its own.
#[test]
fn open_when_the_repository_is_followed_should_leave_its_folders_free_to_be_renamed() {
    // Arrange
    let cases = [("the top folder", "Shop", "Shop"), ("the data of linked worktrees", "linked", "Shop/.git/worktrees")];

    for (case, opened, renamed) in cases {
        let repository = TestRepository::new().expect("git works");
        repository.commit_file("a.txt", "a").expect("git works");
        repository.git(["worktree", "add", "--quiet", "-b", "other", "../linked"]).expect("git works");
        let watch = FolderWatch::start().expect("folders can be watched");
        let mut shell = GitShell::with_reader_and_watch(Arc::new(repository.program()), watch).expect("the service can be created");

        // Act
        shell.open_solution(&repository.root().join(opened));
        shell.finish_reading();

        // Assert
        let from = repository.root().join(renamed);
        let outcome = fs::rename(&from, from.with_file_name("renamed"));
        assert_eq!(field(&shell.repository(), "/status"), Some(json!("ready")), "case: {case}");
        assert!(outcome.is_ok(), "case: {case}: {outcome:?}");
    }
}
