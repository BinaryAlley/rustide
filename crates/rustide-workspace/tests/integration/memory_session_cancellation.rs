//! Integration tests for [`rustide_workspace::MemorySession`]: canceling in every stage, and programs that end, pause or are let go.

use std::{
    collections::BTreeSet,
    fs, thread,
    time::{Duration, Instant, SystemTime},
};

use rustide_heap_snapshot::{AnalysisProgress, ObjectNumber, SortDirection, TypeNumber};
use rustide_process_diagnostics::{
    SessionClock,
    fixtures::{FakeHeapRequest, FakeHeapRuntime, FakeHeapStep},
};
use rustide_workspace::{
    MemoryQueryError, MemorySessionError, MemorySnapshot, MemorySnapshotError, MemorySnapshotStage, MemorySnapshotState, ObjectListColumn,
    fixtures::FakeMemoryProfiler,
};

use super::memory_session::{session_with, take};

/// Covers MEMPROF-035: while the runtime tells its objects it is told to stop, and nothing is left.
#[test]
fn cancel_snapshot_when_the_runtime_tells_its_objects_should_stop_it_and_leave_nothing() {
    // Arrange
    let computer = FakeMemoryProfiler::new();
    let runtime = FakeHeapRuntime::telling(&FakeHeapStep::unfinished_small_heap());
    let program = computer.add_program(1, "Shop", runtime.clone());
    let profiler = computer.start();
    let mut session = profiler.begin_session(program, &SessionClock::start());
    let id = session.take_snapshot().expect("a snapshot can be taken");
    let requests = runtime.requests_when(|requests| requests.iter().any(FakeHeapRequest::is_for_snapshot));
    assert!(requests.iter().any(FakeHeapRequest::is_for_snapshot));

    // Act
    let was_working = session.cancel_snapshot(id);

    // Assert
    let is_gone_at_once = session.snapshots().is_empty();
    FakeMemoryProfiler::settle(&profiler, &mut session);
    assert!(was_working && is_gone_at_once && !session.cancel_snapshot(id));
    assert_eq!(fs::read_dir(computer.temporary_folder()).map(Iterator::count).ok(), Some(0));
    assert!(runtime.snapshot_session().is_some_and(|(_, is_stopped)| is_stopped));
    drop((computer, profiler, session));
    assert!(runtime.is_left_alone());
}

/// Covers MEMPROF-034 and MEMPROF-035: in every later step too, also when the snapshot can be opened already.
#[test]
fn cancel_snapshot_when_the_heap_is_worked_on_should_leave_nothing_in_any_stage() {
    let cases =
        [(1, MemorySnapshotStage::ReadingObjects, false), (2, MemorySnapshotStage::LinkingObjects, true), (3, MemorySnapshotStage::FindingHolders, true)];
    for (question, stage, can_be_opened) in cases {
        // Arrange
        let (computer, profiler, mut session) = session_with(&FakeHeapStep::small_heap());
        computer.hold_memory_question(question);
        let id = session.take_snapshot().expect("a snapshot can be taken");
        computer.wait_until_held();
        FakeMemoryProfiler::take_news_until(&mut session, |session| session.snapshot(id).is_some_and(|snapshot| snapshot.heap().is_some() == can_be_opened));
        let progress = session.snapshot(id).and_then(MemorySnapshot::progress);

        // Act
        session.cancel_snapshot(id);
        computer.answer_memory_question();

        // Assert
        FakeMemoryProfiler::settle(&profiler, &mut session);
        assert_eq!(progress.map(|progress| (progress.stage, progress.object_count)), Some((stage, 3)));
        assert!(session.snapshots().is_empty(), "{stage:?}");
        assert_eq!(fs::read_dir(computer.temporary_folder()).map(Iterator::count).ok(), Some(0), "{stage:?}");
        // The number is given back (MEMPROF-031).
        let next = take(&profiler, &mut session);
        assert_eq!(session.snapshot(next).map(MemorySnapshot::name), Some("Snapshot 1"));
    }
}

/// Covers MEMPROF-031: a snapshot whose end the session has not heard of yet gives no number back that a later one has (finding 6 of the sweep of the Memory
/// Profiler).
#[test]
fn cancel_snapshot_when_a_later_one_was_begun_should_not_give_its_number_to_another() {
    // Arrange
    let (_computer, profiler, mut session) = session_with(&FakeHeapStep::small_heap());
    let first = session.take_snapshot().expect("a snapshot can be taken");
    let deadline = Instant::now() + Duration::from_secs(120);
    while profiler.is_busy() && Instant::now() < deadline {
        thread::yield_now();
    }
    session.take_snapshot().expect("the first snapshot is not worked on any more");

    // Act
    session.cancel_snapshot(first);

    // Assert
    FakeMemoryProfiler::settle(&profiler, &mut session);
    take(&profiler, &mut session);
    let names: Vec<&str> = session.snapshots().iter().map(MemorySnapshot::name).collect();
    let distinct: BTreeSet<&str> = names.iter().copied().collect();
    assert_eq!(distinct.len(), names.len(), "{names:?}");
}

/// Covers MEMPROF-034: what is not known yet says so.
#[test]
fn what_holds_when_the_snapshot_is_only_open_should_be_not_ready() {
    // Arrange
    let (computer, profiler, mut session) = session_with(&FakeHeapStep::small_heap());
    computer.hold_memory_question(2);
    let id = session.take_snapshot().expect("a snapshot can be taken");
    FakeMemoryProfiler::take_news_until(&mut session, |session| session.snapshot(id).is_some_and(|snapshot| snapshot.heap().is_some()));
    let heap = session.snapshot(id).and_then(|snapshot| snapshot.heap().cloned()).expect("the snapshot can be opened");
    let (progress, object) = (AnalysisProgress::default(), ObjectNumber::new(0));

    // Act
    let paths = heap.what_holds(object, &progress);
    let [by_size, by_retained_size] = [ObjectListColumn::Size, ObjectListColumn::RetainedSize]
        .map(|column| heap.objects_of_type(TypeNumber::new(0), column, SortDirection::Descending, &progress));

    // Assert
    assert_eq!(paths, Err(MemoryQueryError::NotReady));
    assert_eq!((by_size, by_retained_size), (Ok(vec![object]), Err(MemoryQueryError::NotReady)));
    assert_eq!((heap.type_retained_sizes(), heap.retained_size_of(object), heap.roots_of(object)), (None, None, None));
    assert_eq!(heap.unknown_address_count(), None);
    computer.answer_memory_question();
    FakeMemoryProfiler::settle(&profiler, &mut session);
}

/// Covers MEMPROF-039: one snapshot at a time for all sessions, until the last step has ended.
#[test]
fn take_snapshot_when_another_session_works_should_be_busy_until_that_ends() {
    // Arrange
    let (computer, profiler, mut session) = session_with(&FakeHeapStep::small_heap());
    let program = computer.add_program(2, "Bakery", FakeHeapRuntime::telling(&FakeHeapStep::small_heap()));
    let mut other = profiler.begin_session(program, &SessionClock::start());
    computer.hold_memory_question(3);
    session.take_snapshot().expect("a snapshot can be taken");
    computer.wait_until_held();

    // Act
    let while_working = [other.take_snapshot(), session.take_snapshot()];

    // Assert
    computer.answer_memory_question();
    FakeMemoryProfiler::settle(&profiler, &mut session);
    assert_eq!(while_working, [Err(MemorySessionError::Busy), Err(MemorySessionError::Busy)]);
    take(&profiler, &mut other);
    assert_eq!(other.snapshots().first().map(MemorySnapshot::state), Some(&MemorySnapshotState::Complete));
}

/// Covers MEMPROF-037.
#[test]
fn take_snapshot_when_the_program_is_paused_should_say_so() {
    // Arrange
    let computer = FakeMemoryProfiler::new();
    let program = computer.add_program(1, "Shop", FakeHeapRuntime::telling(&FakeHeapStep::small_heap()));
    let clock = SessionClock::start();
    let profiler = computer.start();
    let mut session = profiler.begin_session(program, &clock);
    clock.pause();

    // Act
    let result = session.take_snapshot();

    // Assert
    assert_eq!(result, Err(MemorySessionError::ProgramPaused));
    clock.resume();
    take(&profiler, &mut session);
    assert_eq!(session.snapshots().len(), 1);
}

/// Covers MEMPROF-010 and MEMPROF-039: the tile says that the program has ended, and the earlier snapshots stay.
#[test]
fn take_snapshot_when_the_program_ends_in_the_middle_should_say_so_and_keep_the_others() {
    // Arrange
    let (computer, profiler, mut session) = session_with(&FakeHeapStep::small_heap());
    let first = take(&profiler, &mut session);
    let runtime = FakeHeapRuntime::telling(&FakeHeapStep::unfinished_small_heap());
    computer.add_program(1, "Shop", runtime.clone());
    let second = session.take_snapshot().expect("nobody knows yet that the program ends");
    runtime.requests_when(|requests| requests.iter().any(FakeHeapRequest::is_for_snapshot));

    // Act
    computer.end_program(1);
    runtime.end();
    session.end_program();
    // A paused clock does not hold this up, because the process is looked at all the time.
    FakeMemoryProfiler::settle(&profiler, &mut session);

    // Assert
    let states: Vec<_> = session.snapshots().iter().map(|snapshot| (snapshot.id(), snapshot.state().clone())).collect();
    assert_eq!(states, [(first, MemorySnapshotState::Complete), (second, MemorySnapshotState::Failed(MemorySnapshotError::ProgramEnded))]);
    assert_eq!(session.take_snapshot(), Err(MemorySessionError::ProgramEnded));
    assert_eq!(fs::read_dir(computer.temporary_folder()).map(Iterator::count).ok(), Some(0));
}

/// Covers MEMPROF-039: a process that has got the number of the program is not taken for it.
#[test]
fn take_snapshot_when_another_process_has_the_number_should_say_that_the_program_has_ended() {
    // Arrange
    let computer = FakeMemoryProfiler::new();
    let runtime = FakeHeapRuntime::telling(&FakeHeapStep::small_heap());
    let mut program = computer.add_program(1, "Shop", runtime.clone());
    program.start = Some(SystemTime::UNIX_EPOCH);
    let profiler = computer.start();
    let mut session = profiler.begin_session(program, &SessionClock::start());

    // Act
    take(&profiler, &mut session);

    // Assert
    let state = session.snapshots().first().map(|snapshot| snapshot.state().clone());
    assert_eq!(state, Some(MemorySnapshotState::Failed(MemorySnapshotError::ProgramEnded)));
    assert_eq!(runtime.requests(), []);
}

/// Covers MEMPROF-039: when the number of the program goes to another process between the first look at it and the request, what that one told is not taken for
/// the program's.
#[test]
fn take_snapshot_when_another_process_gets_the_number_meanwhile_should_say_that_the_program_has_ended() {
    // Arrange
    let (computer, profiler, mut session) = session_with(&FakeHeapStep::small_heap());
    computer.replace_program_after_listing(1);

    // Act
    let id = take(&profiler, &mut session);

    // Assert
    let snapshot = session.snapshot(id).expect("a failed snapshot stays in the list");
    assert_eq!(snapshot.state(), &MemorySnapshotState::Failed(MemorySnapshotError::ProgramEnded));
    assert!(snapshot.heap().is_none());
    assert_eq!(fs::read_dir(computer.temporary_folder()).map(Iterator::count).ok(), Some(0));
}

#[test]
fn detach_when_a_snapshot_is_being_taken_should_cancel_it_and_keep_the_finished_ones() {
    // Arrange
    let (computer, profiler, mut session) = session_with(&FakeHeapStep::small_heap());
    let first = take(&profiler, &mut session);
    computer.hold_memory_question(1);
    session.take_snapshot().expect("a snapshot can be taken");
    computer.wait_until_held();

    // Act
    session.detach();
    computer.answer_memory_question();
    FakeMemoryProfiler::settle(&profiler, &mut session);
    session.end_program();

    // Assert
    assert_eq!(session.snapshots().iter().map(MemorySnapshot::id).collect::<Vec<_>>(), [first]);
    assert_eq!(session.take_snapshot(), Err(MemorySessionError::Detached));
}

/// Covers MEMPROF-035 and MEMPROF-100: closing the document ends everything.
#[test]
fn drop_when_a_snapshot_is_being_taken_should_leave_no_thread_and_no_file() {
    // Arrange
    let computer = FakeMemoryProfiler::new();
    let runtime = FakeHeapRuntime::telling(&FakeHeapStep::unfinished_small_heap());
    let program = computer.add_program(1, "Shop", runtime.clone());
    let profiler = computer.start();
    let mut session = profiler.begin_session(program, &SessionClock::start());
    session.take_snapshot().expect("a snapshot can be taken");
    runtime.requests_when(|requests| requests.iter().any(FakeHeapRequest::is_for_snapshot));
    let folder = computer.temporary_folder().to_owned();
    let news = session.news();

    // Act
    drop(session);

    // Assert
    assert!(news.is_closed());
    drop(profiler);
    // The computer has the runtime and the folder, which must be empty before that is deleted.
    computer.add_program(1, "Shop", FakeHeapRuntime::refusing(1));
    assert!(runtime.is_left_alone());
    let mut left = usize::MAX;
    while left != 0 {
        left = fs::read_dir(&folder).map_or(0, Iterator::count);
        thread::yield_now();
    }
}
