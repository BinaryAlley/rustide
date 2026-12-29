//! Integration tests for snapshots with the texts and values of a program, which come from a dump.

use std::{fs, io, path::Path};

use rustide_heap_snapshot::{AnalysisProgress, FieldKind};
use rustide_host_protocol::DumpRefusal;
use rustide_process_diagnostics::{
    HeapSnapshotCapture, HeapSnapshotError, ProcessDiagnosticsError, SessionClock,
    fixtures::{FakeHeapRuntime, FakeHeapStep},
};
use rustide_workspace::{
    HeapSet, KeptHeap, MemoryComparison, MemoryComparisonState, MemoryProfiler, MemorySession, MemorySessionError, MemorySnapshot, MemorySnapshotError,
    MemorySnapshotState, SnapshotDumpError, SnapshotStorageLimits, WantedSet,
    fixtures::{FakeDump, FakeMemoryProfiler},
};
use tempfile::TempDir;

/// Whether an error is the expected one.
type ErrorCheck = fn(&MemorySnapshotError) -> bool;

/// Returns a computer with one program from whose dump a host reads `dump`, its profiler and a session for it.
fn session_with(dump: FakeDump) -> (FakeMemoryProfiler, MemoryProfiler, MemorySession) {
    let computer = FakeMemoryProfiler::new();
    let program = computer.add_program(1, "Shop", FakeHeapRuntime::refusing(1));
    computer.set_dump(dump);
    let profiler = computer.start();
    let session = profiler.begin_session(program, &SessionClock::start());
    (computer, profiler, session)
}

/// Returns how the only snapshot of `session` has ended.
fn state_of(session: &MemorySession) -> Option<&MemorySnapshotState> {
    session.snapshots().first().map(MemorySnapshot::state)
}

/// Returns the heap of the only snapshot of `session`.
#[expect(clippy::expect_used, reason = "A test cannot go on without it.")]
fn heap_of(session: &MemorySession) -> KeptHeap {
    session.snapshots().first().and_then(|snapshot| snapshot.heap().cloned()).expect("the snapshot can be opened")
}

/// Returns the names of everything in `folder` and the folders in it.
fn names_in(folder: &Path) -> io::Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        names.push(entry.file_name().to_string_lossy().into_owned());
        if entry.file_type()?.is_dir() {
            names.extend(names_in(&entry.path())?);
        }
    }
    Ok(names)
}

/// Checks that `heap` is the one of [`FakeDump`]: the texts and values are there, and what nothing holds counts for nothing but is known.
#[expect(clippy::expect_used, reason = "A test cannot go on without it.")]
fn assert_is_fake(heap: &KeptHeap) {
    let progress = AnalysisProgress::default();
    let [text, order, lost] = [0x2000, 0x3000, 0x4000].map(|address| heap.object_at(address).expect("the object is there"));
    assert_eq!(heap.values_of(text).and_then(|values| values.text(0..100)).as_deref(), Some(FakeDump::SECRET));
    let values = heap.values_of(order).expect("the contents are there");
    let fields: Vec<_> = values.fields().map(|(field, _)| (field.name.as_str(), field.kind)).collect();
    assert_eq!(fields, [("Next", FieldKind::Reference), ("Count", FieldKind::Signed32)]);
    assert_eq!(heap.total().object_count, 3);
    let found = heap.equal_strings(&HeapSet::all(), &progress).expect("the contents are there");
    assert_eq!((found.groups().len(), found.string_count()), (1, 2));
    let not_held = heap.choose(&WantedSet::NotHeld, &progress).expect("all is known");
    assert_eq!((not_held.only, not_held.total.object_count), (Some(lost), 1));
}

/// Covers MEMPROF-084, MEMPROF-104, MEMPROF-105, MEMPROF-106 and MEMPROF-113: the snapshot has the texts and values, and as soon as it is there the dump and
/// the files with the heap and the layouts are gone. The bytes go with the session.
#[test]
fn take_snapshot_with_contents_when_the_dump_is_read_should_keep_the_values_and_delete_the_dump() {
    // Arrange
    let (computer, profiler, mut session) = session_with(FakeDump::new());

    // Act
    session.take_snapshot_with_contents().expect("a snapshot can be taken");
    FakeMemoryProfiler::settle(&profiler, &mut session);

    // Assert
    assert_eq!(state_of(&session), Some(&MemorySnapshotState::Complete));
    assert_is_fake(&heap_of(&session));
    let left = names_in(computer.temporary_folder()).expect("the folder is there");
    assert!(left.iter().any(|name| name == "objects.contents"), "{left:?}");
    assert!(!left.iter().any(|name| ["program.dmp", "told.heap", "types.layouts"].contains(&name.as_str())), "{left:?}");
}

/// Covers MEMPROF-067: the empty array is wasted but for nothing, and the window that only the delegate holds retains its title too.
#[test]
fn held_by_handlers_when_a_delegate_holds_a_window_should_find_it_and_the_empty_array() {
    // Arrange
    let (_computer, profiler, mut session) = session_with(FakeDump::with_findings());
    session.take_snapshot_with_contents().expect("a snapshot can be taken");
    FakeMemoryProfiler::settle(&profiler, &mut session);
    let (heap, progress) = (heap_of(&session), AnalysisProgress::default());

    // Act
    let handlers = heap.held_by_handlers(5, &progress).expect("all is known");
    let arrays = heap.nearly_empty_arrays(5, &progress).expect("the contents are there");

    // Assert
    let [window, title, array] = [0x4000, 0x2000, 0x5000].map(|address| heap.object_at(address).expect("the object is there"));
    assert_eq!((handlers.objects.only, &handlers.largest), (Some(window), &vec![window]));
    assert_eq!(handlers.retained_bytes, heap.size_of(window) + heap.size_of(title));
    let largest: Vec<_> = arrays.largest.iter().map(|found| (found.object, found.wasted_bytes)).collect();
    assert_eq!((arrays.arrays.only, arrays.wasted_bytes, largest), (Some(array), 4_000, vec![(array, 4_000)]));
}

/// Covers MEMPROF-084, MEMPROF-100 and MEMPROF-123: a snapshot that is kept has the texts and values in its file, so that nothing is left among the temporary
/// files, and it is the same after it was opened again.
#[test]
fn take_snapshot_with_contents_when_snapshots_are_kept_should_have_the_contents_in_the_file() {
    // Arrange
    let (_computer, profiler, mut session) = session_with(FakeDump::new());
    let storage = TempDir::new().expect("a folder can be created");
    profiler.set_storage(SnapshotStorageLimits { folder: Some(storage.path().to_owned()), maximum_bytes: u64::MAX, maximum_days: 30 });

    // Act
    session.take_snapshot_with_contents().expect("a snapshot can be taken");
    FakeMemoryProfiler::settle(&profiler, &mut session);
    let stored = profiler.stored_snapshots();
    let opened = stored.first().map(|kept| profiler.open_snapshot(&kept.path, &AnalysisProgress::default()));

    // Assert
    assert!(session.snapshots().first().is_some_and(MemorySnapshot::is_in_file));
    assert_is_fake(&heap_of(&session));
    let again = profiler.begin_session_with(opened.expect("the snapshot is kept").expect("the file is sound"));
    assert_is_fake(&heap_of(&again));
}

/// Covers MEMPROF-045: a snapshot from events and one from a dump of the same session are compared by the names of the types.
#[test]
fn compare_when_one_snapshot_has_contents_should_match_the_types_by_name() {
    // Arrange
    let computer = FakeMemoryProfiler::new();
    let program = computer.add_program(1, "Shop", FakeHeapRuntime::telling(&FakeHeapStep::small_heap()));
    computer.set_dump(FakeDump::new());
    let profiler = computer.start();
    let mut session = profiler.begin_session(program, &SessionClock::start());
    let from_events = session.take_snapshot().expect("a snapshot can be taken");
    FakeMemoryProfiler::settle(&profiler, &mut session);
    let from_dump = session.take_snapshot_with_contents().expect("a snapshot can be taken");
    FakeMemoryProfiler::settle(&profiler, &mut session);
    let names = |id| -> Vec<Option<String>> {
        let heap = session.snapshot(id).and_then(|snapshot| snapshot.heap()).expect("the snapshot can be opened");
        heap.types().iter().map(|kind| kind.name.clone()).collect()
    };
    let (before, after) = (names(from_events), names(from_dump));

    // Act
    session.compare(from_events, from_dump).expect("both are finished");
    FakeMemoryProfiler::settle(&profiler, &mut session);

    // Assert
    let Some(MemoryComparisonState::Finished(rows)) = session.comparison().map(MemoryComparison::state) else { panic!("the comparison is finished") };
    let name_in = |known: &[Option<String>], number: u32| usize::try_from(number).ok().and_then(|place| known.get(place).cloned()).flatten();
    for row in rows.iter() {
        if let (Some(older), Some(newer)) = (row.type_before, row.type_after) {
            assert_eq!(name_in(&before, older.get()), name_in(&after, newer.get()));
        }
    }
    let common = after.iter().flatten().filter(|name| before.contains(&Some((*name).clone()))).count();
    assert_eq!(rows.iter().filter(|row| row.type_before.is_some() && row.type_after.is_some()).count(), common);
}

/// Covers MEMPROF-104: a dump of the user is read into a session without a program, and stays as it is.
#[test]
fn begin_session_with_dump_when_the_dump_is_sound_should_open_it_and_leave_it() {
    // Arrange
    let computer = FakeMemoryProfiler::new();
    computer.set_dump(FakeDump::new());
    let profiler = computer.start();
    let folder = TempDir::new().expect("a folder can be created");
    let path = folder.path().join("yesterday.dmp");
    fs::write(&path, FakeDump::DUMP_BYTES).expect("the file can be written");

    // Act
    let mut session = profiler.begin_session_with_dump(path.clone()).expect("nothing else is worked on");
    FakeMemoryProfiler::settle(&profiler, &mut session);

    // Assert
    assert_eq!((state_of(&session), session.program().name.as_str()), (Some(&MemorySnapshotState::Complete), "yesterday.dmp"));
    assert_is_fake(&heap_of(&session));
    assert_eq!(session.snapshots().first().and_then(MemorySnapshot::standstill), None);
    assert_eq!(session.check_can_take(), Err(MemorySessionError::FromFile));
    assert_eq!(fs::read(&path).ok().as_deref(), Some(FakeDump::DUMP_BYTES));
}

/// Covers MEMPROF-106, MEMPROF-114 and MEMPROF-124: whatever is wrong with the dump or what was read from it, the snapshot fails with a reason, and no file
/// stays.
#[test]
fn take_snapshot_with_contents_when_the_dump_cannot_be_used_should_fail_and_leave_nothing() {
    // Arrange
    let contradiction = |error: &MemorySnapshotError| matches!(error, MemorySnapshotError::Unusable { .. } | MemorySnapshotError::NotTold { .. });
    let cases: [(&str, FakeDump, ErrorCheck); 7] = [
        ("refused", FakeDump::new().refused_for(DumpRefusal::NoHeap {}), |error| {
            matches!(error, MemorySnapshotError::Dump { error: SnapshotDumpError::NoHeap })
        }),
        ("a thousand million objects", FakeDump::new().with_counts(u64::MAX, 1), |error| matches!(error, MemorySnapshotError::TooManyTogether { .. })),
        ("another count of objects", FakeDump::new().with_counts(5, 1), contradiction),
        ("another count of references", FakeDump::new().with_counts(4, 0), contradiction),
        ("nonsense for the heap", FakeDump::new().with_files(Some(vec![0xFF; 100]), None, None), contradiction),
        ("too few bytes", FakeDump::new().with_files(None, Some(vec![0; 3]), None), contradiction),
        ("nonsense for the layouts", FakeDump::new().with_files(None, None, Some(vec![0xFF; 100])), |error| {
            matches!(error, MemorySnapshotError::Dump { error: SnapshotDumpError::Contradiction })
        }),
    ];

    for (case, dump, is_expected) in cases {
        let (computer, profiler, mut session) = session_with(dump);

        // Act
        session.take_snapshot_with_contents().expect("a snapshot can be taken");
        FakeMemoryProfiler::settle(&profiler, &mut session);

        // Assert
        let state = state_of(&session);
        assert!(matches!(state, Some(MemorySnapshotState::Failed(error)) if is_expected(error)), "{case}: {state:?}");
        assert_eq!(names_in(computer.temporary_folder()).ok(), Some(Vec::new()), "{case}");
    }
}

/// Covers MEMPROF-106: with too little space for the dump the program is not asked for one, and a program that writes none has its reason.
#[test]
fn take_snapshot_with_contents_when_there_is_no_dump_should_say_why() {
    // Arrange
    let (full, full_profiler, mut full_session) = session_with(FakeDump::new());
    full.set_free_space([HeapSnapshotCapture::MINIMUM_FREE_SPACE]);
    let refusing = FakeMemoryProfiler::new();
    let program = refusing.add_program(1, "Shop", FakeHeapRuntime::refusing(1));
    let refusing_profiler = refusing.start();
    let mut refusing_session = refusing_profiler.begin_session(program, &SessionClock::start());

    // Act
    full_session.take_snapshot_with_contents().expect("a snapshot can be taken");
    FakeMemoryProfiler::settle(&full_profiler, &mut full_session);
    refusing_session.take_snapshot_with_contents().expect("a snapshot can be taken");
    FakeMemoryProfiler::settle(&refusing_profiler, &mut refusing_session);

    // Assert
    assert_eq!(state_of(&full_session), Some(&MemorySnapshotState::Failed(SnapshotDumpError::TooLittleSpace.into())));
    assert!(!full.has_written_dump());
    let refused = HeapSnapshotError::Runtime { error: ProcessDiagnosticsError::RuntimeRefused { code: 1 } };
    assert_eq!(state_of(&refusing_session), Some(&MemorySnapshotState::Failed(refused.into())));
}

/// Covers MEMPROF-035 and MEMPROF-106: a cancellation while the objects are read leaves no snapshot and no file.
#[test]
fn cancel_snapshot_when_a_dump_was_read_should_leave_nothing() {
    // Arrange
    let (computer, profiler, mut session) = session_with(FakeDump::new());
    computer.hold_memory_question(1);
    let id = session.take_snapshot_with_contents().expect("a snapshot can be taken");
    computer.wait_until_held();

    // Act
    let is_canceled = session.cancel_snapshot(id);
    computer.answer_memory_question();
    FakeMemoryProfiler::settle(&profiler, &mut session);

    // Assert
    assert!(is_canceled && session.snapshots().is_empty());
    assert_eq!(names_in(computer.temporary_folder()).ok(), Some(Vec::new()));
}

/// Covers MEMPROF-144 and the rule that texts are secrets: nothing that is written for a log has a text of the program.
#[test]
fn debug_when_a_snapshot_has_contents_should_not_show_them() {
    // Arrange
    let (_computer, profiler, mut session) = session_with(FakeDump::new());
    session.take_snapshot_with_contents().expect("a snapshot can be taken");
    FakeMemoryProfiler::settle(&profiler, &mut session);
    let heap = heap_of(&session);
    let found = heap.equal_strings(&HeapSet::all(), &AnalysisProgress::default()).expect("the contents are there");

    // Act
    let shown = format!("{session:?} {heap:?} {found:?}");

    // Assert
    assert!(!shown.contains(FakeDump::SECRET));
}
