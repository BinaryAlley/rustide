//! Integration tests for recording the allocations of a [`rustide_workspace::MemorySession`].

use std::time::Duration;

use rustide_heap_snapshot::{AllocationFilter, AllocationGrouping, AllocationPart, AllocationSelection, AnalysisProgress};
use rustide_process_diagnostics::{
    AllocatedType, AllocationEvent, AllocationSample, ProcessDiagnosticsError, RuntimeMethodId, RuntimeModuleId, RuntimeTypeId, ToldAllocations, ToldMethod,
    ToldMethods, ToldModule, fixtures::FakeHeapRuntime,
};
use rustide_workspace::{AllocationStretch, MemorySession, MemorySessionError, UnfollowedError, fixtures::FakeMemoryProfiler};

use super::object_following::{FIRST, SECOND, before_first, before_second, begin, take_with};

/// Returns what a runtime tells when `bytes` of the type `type_id` with `type_name` are allocated by one method at the session time 0.
fn allocated((type_id, type_name): (u64, &str), bytes: u64) -> AllocationEvent {
    let type_id = RuntimeTypeId::new(type_id);
    AllocationEvent::Allocated(ToldAllocations {
        types: vec![AllocatedType { id: type_id, name: type_name.to_owned() }],
        stacks: vec![vec![0x1000]],
        samples: vec![AllocationSample { time: Duration::ZERO, type_id, thread_id: 1, stack: Some(0), bytes }],
        lost_count: 2,
    })
}

/// Returns what a runtime tells to name the method of [`allocated`].
fn named() -> AllocationEvent {
    let module_id = RuntimeModuleId::new(5);
    let method = ToldMethod {
        id: RuntimeMethodId::new(1),
        module_id,
        start: 0x1000,
        length: 0x10,
        type_name: "Shop.Cart`1[System.Int32]".to_owned(),
        name: "Add\u{202E}".to_owned(),
        signature: String::new(),
    };
    AllocationEvent::MethodsTold(ToldMethods { methods: vec![method], modules: vec![ToldModule { id: module_id, name: "Shop".to_owned() }] })
}

/// Returns everything that `session` has recorded.
#[expect(clippy::expect_used, reason = "A test cannot go on without it.")]
fn everything(session: &MemorySession) -> AllocationSelection {
    session.recorded_allocations().select(Duration::ZERO, Duration::MAX, &AnalysisProgress::default()).expect("nothing is wrong")
}

/// Returns the names and bytes of the rows of `selection`, put together by `grouping`.
#[expect(clippy::expect_used, reason = "A test cannot go on without it.")]
fn rows(selection: &AllocationSelection, grouping: AllocationGrouping) -> Vec<(String, u64)> {
    let rows = selection.rows(grouping, &AllocationFilter::default(), &AnalysisProgress::default()).expect("nothing is wrong");
    rows.into_iter().map(|row| (selection.name(row.subject).to_owned(), row.estimate.bytes)).collect()
}

/// Covers MEMPROF-097 and MEMPROF-098: what the runtime tells is recorded, with names as C# writes them and without characters that disguise them, and the
/// runtime is asked for names as long as some are missing.
#[test]
fn record_allocations_when_the_program_allocates_should_keep_them_with_their_names() {
    // Arrange
    let computer = FakeMemoryProfiler::new();
    let (_profiler, mut session) = begin(&computer, false);
    assert!(!computer.is_watching_allocations(), "it is off at first");

    // Act
    session.record_allocations().expect("the program runs");
    let wants_names = computer.tell_allocations(vec![allocated((1, "System.Collections.Generic.List`1[Shop.Order]"), 100), named()]);
    let (status, selection) = (session.allocation_status(), everything(&session));

    // Assert
    assert_eq!(wants_names, [true, false]);
    assert!(status.is_recording && status.stretches.len() == 1, "{status:?}");
    assert_eq!((status.sample_count, status.lost_count, status.limit), (1, 2, None));
    assert_eq!(rows(&selection, AllocationGrouping::Type), [("System.Collections.Generic.List<Shop.Order>".to_owned(), 100)]);
    assert_eq!(rows(&selection, AllocationGrouping::Method), [("Shop.Cart<int>.Add\u{FFFD}".to_owned(), 100)]);
    assert_eq!(rows(&selection, AllocationGrouping::Part(AllocationPart::Assembly)), [("Shop".to_owned(), 100)]);
    assert_eq!(session.record_allocations(), Err(MemorySessionError::Recording));
}

/// Covers MEMPROF-097: with the setting every session records from its beginning on.
#[test]
fn begin_session_when_allocations_are_wanted_should_record_at_once() {
    // Arrange
    let computer = FakeMemoryProfiler::new();
    let program = computer.add_program(1, "Shop", FakeHeapRuntime::telling(&[]));
    let profiler = computer.start();
    profiler.set_records_allocations(true);

    // Act
    let session = profiler.begin_session(program, &rustide_process_diagnostics::SessionClock::start());

    // Assert
    assert!(computer.is_watching_allocations() && session.allocation_status().is_recording);
}

/// Covers MEMPROF-097: stopping and detaching let go of the runtime, what was recorded stays, and recording again adds to it.
#[test]
fn stop_recording_allocations_when_it_goes_on_should_keep_what_was_recorded() {
    // Arrange
    let computer = FakeMemoryProfiler::new();
    let (_profiler, mut session) = begin(&computer, false);
    assert_eq!(session.stop_recording_allocations(), Err(MemorySessionError::NotRecording));
    session.record_allocations().expect("the program runs");
    computer.tell_allocations(vec![allocated((1, "Shop.Order"), 100)]);

    // Act
    session.stop_recording_allocations().expect("it is being recorded");
    let is_watching_after_stop = computer.is_watching_allocations();
    session.record_allocations().expect("the program runs");
    // The samples of the recording before stand for other bytes, so they are not taken back.
    computer.tell_allocations(vec![allocated((1, "Shop.Order"), 7), AllocationEvent::ChosenAtRandom, allocated((1, "Shop.Order"), 30)]);
    session.detach();

    // Assert
    assert!(!is_watching_after_stop && !computer.is_watching_allocations());
    assert_eq!(rows(&everything(&session), AllocationGrouping::Type), [("Shop.Order".to_owned(), 130)]);
    let status = session.allocation_status();
    assert!(!status.is_recording && status.stretches.len() == 2 && status.stretches.iter().all(|(_, end)| end.is_some()), "{status:?}");
    assert_eq!(session.record_allocations(), Err(MemorySessionError::Detached));
}

/// Covers MEMPROF-097: when the runtime tells nothing more, the session says why, and lets go of it as soon as it hears of that.
#[test]
fn take_news_when_the_runtime_has_stopped_should_say_why() {
    // Arrange
    let computer = FakeMemoryProfiler::new();
    let (_profiler, mut session) = begin(&computer, false);
    session.record_allocations().expect("the program runs");

    // Act
    let unnamed = AllocationEvent::MethodsEnded(ProcessDiagnosticsError::RuntimeStopped);
    computer.tell_allocations(vec![unnamed, AllocationEvent::Ended(ProcessDiagnosticsError::RuntimeStopped)]);
    let news = session.news();
    while let Ok(next) = news.try_recv() {
        session.take_news(next);
    }

    // Assert
    let status = session.allocation_status();
    assert!(!status.is_recording && status.problem.is_some() && status.names_problem.is_some(), "{status:?}");
    assert!(!computer.is_watching_allocations());
    assert_eq!(session.check_can_record(), Ok(()), "it can be tried again");
}

/// Covers MEMPROF-090 and MEMPROF-095: what is between two snapshots is known by their times, and which objects are new by their comparison.
#[test]
fn new_object_bytes_when_two_snapshots_are_compared_should_have_the_new_objects_by_type() {
    // Arrange
    let computer = FakeMemoryProfiler::new();
    let (profiler, mut session) = begin(&computer, true);
    let first = take_with(&computer, (&profiler, &mut session), (7, &FIRST), before_first());
    let second = take_with(&computer, (&profiler, &mut session), (9, &SECOND), before_second());
    let before_comparison = session.new_object_bytes(first, second).err();

    // Act
    session.compare(first, second).expect("both can be compared");
    FakeMemoryProfiler::settle(&profiler, &mut session);
    let bytes = session.new_object_bytes(second, first).expect("the objects were followed").by_type();
    let times = session.times_of(AllocationStretch::BetweenSnapshots(second, first)).expect("both have times");

    // Assert
    assert_eq!(before_comparison, Some(MemorySessionError::NotCompared));
    assert_eq!(bytes.into_iter().filter(|(_, bytes)| *bytes > 0).collect::<Vec<_>>(), [(0x11, 24)], "only one delegate is new");
    assert!(times.0 <= times.1);
    assert_eq!(session.times_of(AllocationStretch::UntilSnapshot(first)), Ok((Duration::ZERO, times.0)));
    assert_eq!(session.times_of(AllocationStretch::BetweenSnapshots(first, first)), Err(MemorySessionError::SameSnapshot));
}

/// Covers MEMPROF-095: without followed objects it is said why nobody knows what was collected.
#[test]
fn new_object_bytes_when_objects_were_not_followed_should_say_why() {
    // Arrange
    let computer = FakeMemoryProfiler::new();
    let (profiler, mut session) = begin(&computer, false);
    let first = take_with(&computer, (&profiler, &mut session), (7, &FIRST), Vec::new());
    let second = take_with(&computer, (&profiler, &mut session), (9, &SECOND), Vec::new());
    session.compare(first, second).expect("both can be compared");
    FakeMemoryProfiler::settle(&profiler, &mut session);

    // Act
    let found = session.new_object_bytes(first, second).err();

    // Assert
    assert_eq!(found, Some(MemorySessionError::Unfollowed { error: UnfollowedError::Off }));
}
