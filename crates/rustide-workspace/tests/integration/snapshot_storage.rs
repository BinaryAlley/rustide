//! Integration tests for the files with memory snapshots: those that Rustide keeps, and those of the user.

use std::{
    fs::{self, File},
    path::{Path, PathBuf},
    thread,
    time::{Duration, SystemTime},
};

use rustide_heap_snapshot::AnalysisProgress;
use rustide_process_diagnostics::{
    SessionClock,
    fixtures::{FakeHeapRuntime, FakeHeapStep},
};
use rustide_workspace::{
    MemoryComparisonState, MemoryProfiler, MemorySession, MemorySessionError, MemorySnapshotError, MemorySnapshotId, MemorySnapshotState, SnapshotFileError,
    SnapshotStorageLimits, fixtures::FakeMemoryProfiler,
};
use tempfile::TempDir;

/// Returns limits that keep everything in `folder`.
fn keeping_all(folder: &Path) -> SnapshotStorageLimits {
    SnapshotStorageLimits { folder: Some(folder.to_path_buf()), maximum_bytes: u64::MAX, maximum_days: 30 }
}

/// Starts a profiler that keeps everything in `folder`, and a session with a finished snapshot.
#[expect(clippy::expect_used, reason = "A test cannot go on without it.")]
fn with_snapshot(folder: &Path) -> (FakeMemoryProfiler, MemoryProfiler, MemorySession, MemorySnapshotId) {
    let computer = FakeMemoryProfiler::new();
    let program = computer.add_program(1, "Shop", FakeHeapRuntime::telling(&FakeHeapStep::small_heap()));
    let profiler = computer.start();
    profiler.set_storage(keeping_all(folder));
    let mut session = profiler.begin_session(program, &SessionClock::start());
    let id = session.take_snapshot().expect("a snapshot can be taken");
    FakeMemoryProfiler::settle(&profiler, &mut session);
    (computer, profiler, session, id)
}

/// Returns the paths in `folder`.
#[expect(clippy::expect_used, reason = "A test cannot go on without it.")]
fn paths_in(folder: &Path) -> Vec<PathBuf> {
    fs::read_dir(folder).expect("the folder is there").flatten().map(|entry| entry.path()).collect()
}

/// Waits until `is_reached` holds, which a background thread brings about.
fn wait_until(is_reached: impl Fn() -> bool) {
    while !is_reached() {
        thread::yield_now();
    }
}

/// Covers MEMPROF-100 and MEMPROF-101.
#[test]
fn open_snapshot_when_the_session_was_closed_should_give_the_kept_snapshot() {
    // Arrange
    let folder = TempDir::new().expect("there are temporary folders");
    let (_computer, profiler, session, id) = with_snapshot(folder.path());
    let snapshot = session.snapshot(id).expect("it was taken");
    let (is_in_file, total) = (snapshot.is_in_file(), snapshot.heap().expect("it is finished").total());
    drop(session);
    let stored = profiler.stored_snapshots();

    // Act
    let opened = profiler.open_snapshot(&stored[0].path, &AnalysisProgress::default()).expect("the file is sound");

    // Assert
    let again = profiler.begin_session_with(opened);
    assert!(is_in_file);
    assert_eq!((stored.len(), stored[0].name.as_str(), stored[0].program.as_str()), (1, "Snapshot 1", "Shop"));
    assert_eq!((again.program().name.as_str(), again.check_can_take()), ("Shop", Err(MemorySessionError::FromFile)));
    let read = again.snapshots().first().expect("it was opened");
    assert_eq!((read.name(), read.heap().expect("it is finished").total()), ("Snapshot 1", total));
}

/// Covers MEMPROF-101: a limit of 0 keeps none.
#[test]
fn take_snapshot_when_nothing_is_kept_should_write_no_file() {
    // Arrange
    let folder = TempDir::new().expect("there are temporary folders");
    let (_computer, profiler, mut session, _) = with_snapshot(folder.path());
    profiler.set_storage(SnapshotStorageLimits { maximum_bytes: 0, ..keeping_all(folder.path()) });
    let before = profiler.stored_snapshots().len();

    // Act
    let id = session.take_snapshot().expect("a snapshot can be taken");

    // Assert
    FakeMemoryProfiler::settle(&profiler, &mut session);
    assert!(session.snapshot(id).is_some_and(|snapshot| snapshot.heap().is_some() && !snapshot.is_in_file()));
    assert_eq!((before, profiler.stored_snapshots().len()), (1, 1));
}

/// Covers MEMPROF-153: a snapshot that would leave too little room is not kept, also when the room goes while its file is written, and nothing stays of it.
#[test]
fn take_snapshot_when_the_drive_would_be_too_full_should_keep_it_in_memory_and_say_why() {
    let minimum = SnapshotStorageLimits::MINIMUM_FREE_SPACE;
    for (case, answers) in [("no room for the file", vec![minimum]), ("the room goes meanwhile", vec![u64::MAX, u64::MAX, minimum])] {
        // Arrange
        let folder = TempDir::new().expect("there are temporary folders");
        let (computer, profiler, mut session, _) = with_snapshot(folder.path());
        let before = profiler.stored_snapshots();
        computer.set_free_space(answers);

        // Act
        let id = session.take_snapshot().expect("a snapshot can be taken");

        // Assert
        FakeMemoryProfiler::settle(&profiler, &mut session);
        let snapshot = session.snapshot(id).expect("it was taken");
        assert_eq!((snapshot.state(), snapshot.is_in_file()), (&MemorySnapshotState::Complete, false), "{case}");
        let expected = MemorySnapshotError::from(SnapshotFileError::DriveFull { minimum });
        assert_eq!(snapshot.storage_error(), Some(&expected), "{case}");
        assert_eq!(profiler.stored_snapshots(), before, "{case}: what was kept before stays, and nothing else is there");
        let is_unfinished = |path: &PathBuf| path.extension().is_some_and(|ending| ending == "part");
        assert!(!paths_in(folder.path()).iter().any(is_unfinished), "{case}: nothing stays of the file");
    }
}

/// Covers MEMPROF-153: hardly more than what has to stay free and the file is enough.
#[test]
fn take_snapshot_when_enough_stays_free_should_keep_it() {
    // Arrange
    let folder = TempDir::new().expect("there are temporary folders");
    let (computer, profiler, mut session, _) = with_snapshot(folder.path());
    let length = profiler.stored_snapshots().first().expect("one is kept").bytes;
    // The description of the second one can be a little longer.
    computer.set_free_space([SnapshotStorageLimits::MINIMUM_FREE_SPACE + length + 1024]);

    // Act
    let id = session.take_snapshot().expect("a snapshot can be taken");

    // Assert
    FakeMemoryProfiler::settle(&profiler, &mut session);
    let kept = session.snapshot(id).expect("it was taken");
    assert_eq!((kept.is_in_file(), kept.storage_error()), (true, None));
}

/// Covers MEMPROF-038 and MEMPROF-100.
#[test]
fn delete_snapshot_when_it_is_kept_should_delete_its_file() {
    // Arrange
    let folder = TempDir::new().expect("there are temporary folders");
    let (_computer, _profiler, mut session, id) = with_snapshot(folder.path());

    // Act
    let is_deleted = session.delete_snapshot(id);

    // Assert
    assert!(is_deleted);
    wait_until(|| paths_in(folder.path()).iter().all(|path| path.extension().is_some_and(|ending| ending != "rtsnapshot")));
}

/// Covers MEMPROF-031 and MEMPROF-101.
#[test]
fn stored_snapshots_when_one_was_renamed_should_have_the_new_name() {
    // Arrange
    let folder = TempDir::new().expect("there are temporary folders");
    let (_computer, profiler, mut session, id) = with_snapshot(folder.path());

    // Act
    session.rename_snapshot(id, "After the orders").expect("it is there");

    // Assert
    wait_until(|| profiler.stored_snapshots().iter().any(|stored| stored.name == "After the orders"));
}

/// Covers MEMPROF-101: what is too much or too old goes, but neither what is open nor any file that is not Rustide's.
#[test]
fn clean_storage_when_a_limit_is_passed_should_delete_only_kept_snapshots_that_nobody_uses() {
    for limits in [(1, 30), (u64::MAX, 3)] {
        // Arrange
        let folder = TempDir::new().expect("there are temporary folders");
        let (_computer, profiler, session, _) = with_snapshot(folder.path());
        let kept = profiler.stored_snapshots().remove(0).path;
        let [closed, mine, unfinished] = ["snapshot-1-2-3.rtsnapshot", "orders.rtsnapshot", "snapshot-1-2-4.part"].map(|name| folder.path().join(name));
        for path in [&closed, &mine, &unfinished] {
            fs::write(path, [7; 100]).expect("the folder can be written");
            let old = SystemTime::now() - Duration::from_hours(24 * 4);
            File::options().append(true).open(path).and_then(|file| file.set_modified(old)).expect("the file is new");
        }
        profiler.set_storage(SnapshotStorageLimits { maximum_bytes: limits.0, maximum_days: limits.1, ..keeping_all(folder.path()) });

        // Act
        profiler.clean_storage();

        // Assert
        assert_eq!([&kept, &closed, &mine, &unfinished].map(|path| path.exists()), [true, false, true, false], "{limits:?}");
        drop(session);
    }
}

/// Covers MEMPROF-102 and MEMPROF-045: a snapshot from a file of the user is compared by the names of the types.
#[test]
fn compare_when_a_snapshot_is_from_another_session_should_match_the_types_by_name() {
    // Arrange
    let (folder, files) = (TempDir::new().expect("there are temporary folders"), TempDir::new().expect("there are temporary folders"));
    let (computer, profiler, session, id) = with_snapshot(folder.path());
    let content = session.copy_for_file(id).expect("it is finished").write_in(computer.temporary_folder(), &AnalysisProgress::default());
    let path = files.path().join("orders.rtsnapshot");
    fs::write(&path, content.expect("the folder can be written").bytes()).expect("the folder can be written");
    let program = computer.add_program(2, "Shop", FakeHeapRuntime::telling(&FakeHeapStep::small_heap()));
    let mut other = profiler.begin_session(program, &SessionClock::start());
    let own = other.take_snapshot().expect("a snapshot can be taken");
    FakeMemoryProfiler::settle(&profiler, &mut other);
    let opened = other.add_opened(profiler.open_snapshot(&path, &AnalysisProgress::default()).expect("the file is sound"));

    // Act
    other.compare(own, opened).expect("both are finished");

    // Assert
    FakeMemoryProfiler::settle(&profiler, &mut other);
    let comparison = other.comparison().expect("it was asked for");
    assert_eq!((comparison.before(), comparison.after()), (opened, own));
    let MemoryComparisonState::Finished(rows) = comparison.state() else { panic!("the comparison is finished") };
    let heap = other.snapshot(own).and_then(|snapshot| snapshot.heap()).expect("it is finished");
    // A type without objects has no row.
    let named = heap.types().iter().zip(heap.type_totals()).filter(|(kind, total)| kind.name.is_some() && total.object_count > 0).count();
    assert_eq!(rows.iter().filter(|row| row.type_before.is_some() && row.type_after.is_some() && row.byte_difference() == 0).count(), named);
    assert!(other.delete_snapshot(opened) && path.exists(), "the file of the user stays");
}

/// Covers MEMPROF-124: what is no snapshot is not listed, and refused when it is opened all the same.
#[test]
fn stored_snapshots_when_a_file_is_hostile_should_leave_it_out() {
    // Arrange
    let folder = TempDir::new().expect("there are temporary folders");
    let (_computer, profiler, session, _) = with_snapshot(folder.path());
    let sound = fs::read(&profiler.stored_snapshots()[0].path).expect("the file can be read");
    drop(session);
    let cases =
        [(Vec::new(), SnapshotFileError::NoSnapshot), (b"MZ".repeat(50), SnapshotFileError::NoSnapshot), (sound[..60].to_vec(), SnapshotFileError::CutOff)];
    for (number, (content, expected)) in cases.into_iter().enumerate() {
        let path = folder.path().join(format!("snapshot-9-9-{number}.rtsnapshot"));
        fs::write(&path, content).expect("the folder can be written");

        // Act
        let (stored, opened) = (profiler.stored_snapshots(), profiler.open_snapshot(&path, &AnalysisProgress::default()));

        // Assert
        assert!(stored.len() == 1 && stored.iter().all(|other| other.path != path), "{stored:?}");
        assert_eq!(opened.map(drop), Err(MemorySnapshotError::File { error: expected }));
    }
}
