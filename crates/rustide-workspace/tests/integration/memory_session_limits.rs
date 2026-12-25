//! Integration tests for [`rustide_workspace::MemorySession`]: too little memory, too many objects, and runtimes that tell nonsense.

use std::{fs, thread};

use rustide_heap_snapshot::{AnalysisProgress, RootKind, TypeNumber};
use rustide_process_diagnostics::{
    ObjectAddress, RuntimeTypeId, SessionClock, ToldObject, ToldRoot, ToldRootKind, ToldStaticField,
    fixtures::{FakeHeapRuntime, FakeHeapStep},
};
use rustide_workspace::{
    MemorySessionError, MemorySnapshot, MemorySnapshotError, MemorySnapshotId, MemorySnapshotStage, MemorySnapshotState, fixtures::FakeMemoryProfiler,
};

use super::memory_session::{session_with, take};

/// How many bytes have to stay free.
const RESERVE: u64 = 512 * 1024 * 1024;

/// Covers MEMPROF-125: before the objects are read and before they are linked, too little memory ends the snapshot.
#[test]
fn take_snapshot_when_too_little_memory_is_free_should_say_how_much_is_missing() {
    for answers in [vec![RESERVE], vec![u64::MAX, RESERVE]] {
        // Arrange
        let (computer, profiler, mut session) = session_with(&FakeHeapStep::small_heap());
        computer.set_free_memory(answers.clone());

        // Act
        let id = take(&profiler, &mut session);

        // Assert
        let snapshot = session.snapshot(id).expect("a failed snapshot stays in the list");
        let is_told = matches!(snapshot.state(), MemorySnapshotState::Failed(MemorySnapshotError::NotEnoughMemory { missing }) if *missing > 0);
        assert!(is_told && snapshot.heap().is_none(), "{answers:?}: {:?}", snapshot.state());
        assert_eq!(fs::read_dir(computer.temporary_folder()).map(Iterator::count).ok(), Some(0));
        // A snapshot that failed does not give its number back (MEMPROF-031).
        computer.set_free_memory([u64::MAX]);
        let next = take(&profiler, &mut session);
        assert_eq!(session.snapshot(next).map(MemorySnapshot::name), Some("Snapshot 2"));
    }
}

/// Covers MEMPROF-125: without memory for the retained sizes the rest is there, and they can be worked out all the same.
#[test]
fn work_out_retained_sizes_when_they_are_missing_should_complete_the_snapshot() {
    // Arrange
    let (computer, profiler, mut session) = session_with(&FakeHeapStep::small_heap());
    computer.set_free_memory([u64::MAX, u64::MAX, RESERVE]);
    let id = take(&profiler, &mut session);
    let state = session.snapshot(id).map(|snapshot| snapshot.state().clone());
    let heap = session.snapshot(id).and_then(|snapshot| snapshot.heap().cloned()).expect("the snapshot can be opened");

    // Act
    let result = session.work_out_retained_sizes(id);

    // Assert
    let progress = session.snapshot(id).and_then(MemorySnapshot::progress);
    assert!(matches!(state, Some(MemorySnapshotState::WithoutRetainedSizes { missing }) if missing > 0), "{state:?}");
    assert!(heap.type_retained_sizes().is_none() && heap.unknown_address_count().is_some());
    assert_eq!((result, progress.map(|progress| progress.stage)), (Ok(()), Some(MemorySnapshotStage::FindingHolders)));
    FakeMemoryProfiler::settle(&profiler, &mut session);
    let snapshot = session.snapshot(id).expect("the snapshot is there");
    let complete = snapshot.heap().expect("the snapshot can be opened");
    assert_eq!(snapshot.state(), &MemorySnapshotState::Complete);
    assert_eq!(complete.type_retained_sizes(), Some(&[200_056, 24, 200_000, 0][..]));
    let again = [session.work_out_retained_sizes(id), session.work_out_retained_sizes(MemorySnapshotId::new(99))];
    assert_eq!(again, [Err(MemorySessionError::NothingMissing), Err(MemorySessionError::UnknownSnapshot)]);
}

/// Covers MEMPROF-035: only the attempt ends, and the snapshot is as before.
#[test]
fn cancel_snapshot_when_retained_sizes_are_worked_out_all_the_same_should_keep_the_snapshot() {
    // Arrange
    let (computer, profiler, mut session) = session_with(&FakeHeapStep::small_heap());
    computer.set_free_memory([u64::MAX, u64::MAX, RESERVE]);
    let id = take(&profiler, &mut session);
    let before = session.snapshot(id).map(|snapshot| snapshot.state().clone());
    session.work_out_retained_sizes(id).expect("they are missing");

    // Act
    let was_working = session.cancel_snapshot(id);

    // Assert
    FakeMemoryProfiler::settle(&profiler, &mut session);
    assert!(was_working);
    assert_eq!(session.snapshot(id).map(|snapshot| snapshot.state().clone()), before);
    assert!(session.delete_snapshot(id) && session.snapshots().is_empty());
}

/// Covers MEMPROF-035 and MEMPROF-125: what a canceled attempt still tells does not end the next one. The attempts race, so it is tried several times.
#[test]
fn take_news_when_a_canceled_attempt_ends_after_the_next_began_should_keep_the_result_of_the_next() {
    for attempt in 0..10 {
        // Arrange
        let (computer, profiler, mut session) = session_with(&FakeHeapStep::small_heap());
        computer.set_free_memory([u64::MAX, u64::MAX, RESERVE]);
        let id = take(&profiler, &mut session);
        session.work_out_retained_sizes(id).expect("they are missing");
        session.cancel_snapshot(id);
        while profiler.is_busy() {
            thread::yield_now();
        }
        session.work_out_retained_sizes(id).expect("they are still missing, and the attempt before has ended");
        let news = session.news();

        // Act
        for _ in 0..2 {
            let next = news.recv_blocking().expect("both attempts tell how they have ended");
            session.take_news(next);
        }

        // Assert
        let state = session.snapshot(id).map(|snapshot| snapshot.state().clone());
        assert_eq!(state, Some(MemorySnapshotState::Complete), "attempt {attempt}");
    }
}

/// Covers MEMPROF-124: the limits hold for all kept snapshots together, and none is dropped for a new one.
#[test]
fn take_snapshot_when_all_together_have_too_many_objects_should_fail_and_keep_the_others() {
    for maximum in [(5, 100), (100, 5)] {
        // Arrange
        let computer = FakeMemoryProfiler::new();
        computer.set_maximum(maximum.0, maximum.1);
        let program = computer.add_program(1, "Shop", FakeHeapRuntime::telling(&FakeHeapStep::small_heap()));
        let profiler = computer.start();
        let mut session = profiler.begin_session(program, &SessionClock::start());
        let first = take(&profiler, &mut session);

        // Act
        let second = take(&profiler, &mut session);

        // Assert
        let expected = MemorySnapshotError::TooManyTogether { maximum_objects: maximum.0, maximum_references: maximum.1 };
        assert_eq!(session.snapshot(first).map(MemorySnapshot::state), Some(&MemorySnapshotState::Complete));
        assert_eq!(session.snapshot(second).map(MemorySnapshot::state), Some(&MemorySnapshotState::Failed(expected)));
    }
}

/// Covers MEMPROF-036 and MEMPROF-039: the tile says what the runtime did wrong.
#[test]
fn take_snapshot_when_the_runtime_does_not_tell_everything_should_fail_with_its_reason() {
    let incomplete = FakeHeapStep::small_heap_without(|step| matches!(step, FakeHeapStep::References(1, _)));
    for runtime in [FakeHeapRuntime::refusing(7), FakeHeapRuntime::telling(&incomplete)] {
        // Arrange
        let (computer, profiler, mut session) = session_with(&[]);
        computer.add_program(1, "Shop", runtime);

        // Act
        let id = take(&profiler, &mut session);

        // Assert
        let state = session.snapshot(id).map(|snapshot| snapshot.state().clone());
        let Some(MemorySnapshotState::Failed(error @ MemorySnapshotError::NotTold { .. })) = state else { panic!("{state:?}") };
        assert_ne!(error.to_string(), "");
        assert_eq!(fs::read_dir(computer.temporary_folder()).map(Iterator::count).ok(), Some(0));
    }
}

/// Covers MEMPROF-100: a folder for temporary files that is gone is no reason to wait for ever.
#[test]
fn take_snapshot_when_no_folder_can_be_created_should_say_so() {
    // Arrange
    let (computer, profiler, mut session) = session_with(&FakeHeapStep::small_heap());
    fs::remove_dir_all(computer.temporary_folder()).expect("the folder can be deleted");

    // Act
    let id = take(&profiler, &mut session);

    // Assert
    let state = session.snapshot(id).map(|snapshot| snapshot.state().clone());
    assert!(matches!(&state, Some(MemorySnapshotState::Failed(MemorySnapshotError::NoFolder { reason })) if !reason.is_empty()), "{state:?}");
}

/// Covers MEMPROF-124: the same address twice is a contradiction, which the program can only have made up.
#[test]
fn take_snapshot_when_two_objects_have_one_address_should_fail() {
    // Arrange
    let twice = ToldObject { address: ObjectAddress::new(0x2000), size: 8, type_id: RuntimeTypeId::new(1), reference_count: 0 };
    let steps = FakeHeapStep::small_heap_with(&[FakeHeapStep::Objects(2, vec![twice])], FakeHeapStep::is_collection_end);
    let (_computer, profiler, mut session) = session_with(&steps);

    // Act
    let id = take(&profiler, &mut session);

    // Assert
    let state = session.snapshot(id).map(|snapshot| snapshot.state().clone());
    assert!(matches!(state, Some(MemorySnapshotState::Failed(MemorySnapshotError::Unusable { .. }))), "{state:?}");
}

/// Covers MEMPROF-058 and MEMPROF-124: roots into the middle of an object hold that, and those that lead nowhere are left out and counted.
#[test]
fn take_snapshot_when_roots_lead_into_objects_or_nowhere_should_link_or_count_them() {
    // Arrange
    let root_at = |address, is_interior| ToldRoot {
        object: ObjectAddress::new(address),
        kind: ToldRootKind::LocalVariable,
        is_pinning: false,
        is_weak: false,
        is_interior,
        is_counted: false,
        method: None,
    };
    let field_at = |address, name: &str| ToldStaticField {
        object: ObjectAddress::new(address),
        type_id: RuntimeTypeId::new(0x99),
        name: name.to_owned(),
        is_of_thread: false,
    };
    // The first is inside of the array, the next ones are nowhere, and the last holds nothing at all.
    let told_roots = vec![root_at(0x3010, true), root_at(0x3010, false), root_at(0x9_0000, true), root_at(0, false)];
    let fields = vec![field_at(0x9_0000, "lost"), field_at(0x3000, "two\nlines")];
    let steps = [FakeHeapStep::Roots(1, told_roots), FakeHeapStep::StaticFields(fields)];
    let steps = FakeHeapStep::small_heap_with(&steps, FakeHeapStep::is_collection_end);
    let (_computer, profiler, mut session) = session_with(&steps);

    // Act
    let id = take(&profiler, &mut session);

    // Assert
    let heap = session.snapshot(id).and_then(|snapshot| snapshot.heap().cloned()).expect("the snapshot can be opened");
    let array = heap.object_at(0x3000).expect("the array is there");
    let roots = heap.roots_of(array).expect("the roots are known");
    assert_eq!(roots.iter().map(|root| root.kind).collect::<Vec<_>>(), [RootKind::LocalVariable, RootKind::StaticField]);
    let field = roots.iter().find_map(|root| heap.static_field_of(root)).expect("the static field is there");
    assert_eq!((field.name.as_str(), field.type_number), ("two\u{FFFD}lines", None));
    assert_eq!(heap.unknown_address_count(), Some(3));
    let paths = heap.what_holds(array, &AnalysisProgress::default()).expect("the dominators are known");
    assert_eq!(paths.ways.first(), Some(&Vec::new()));
    assert_eq!(heap.type_of(array), Some(TypeNumber::new(2)));
}
