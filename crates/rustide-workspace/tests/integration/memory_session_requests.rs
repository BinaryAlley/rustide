//! Integration tests for what a [`rustide_workspace::MemorySession`] asks its program to do, and for measuring its memory.

use rustide_process_diagnostics::{
    ProcessDiagnosticsEvent, SessionClock,
    fixtures::{DrivenEvents, FakeHeapRuntime, FakeHeapStep, FakeMeasuredProcess},
};
use rustide_workspace::{MemorySession, MemorySessionError, MemorySnapshot, fixtures::FakeMemoryProfiler};

use crate::memory_session::{session_with, take};

/// How a session lets go of its program.
type LettingGo = fn(&mut MemorySession);

/// Gives `session` the next news.
#[expect(clippy::expect_used, reason = "A test cannot go on without it.")]
fn take_next_news(session: &mut MemorySession) {
    let next = session.news().recv_blocking().expect("the news arrive as long as the session is there");
    session.take_news(next);
}

/// Covers MEMPROF-024.
#[test]
fn collect_garbage_when_the_program_runs_should_ask_it_once_at_a_time() {
    // Arrange
    let (computer, _profiler, mut session) = session_with(&FakeHeapStep::small_heap());

    // Act
    let first = session.collect_garbage();
    let second = session.collect_garbage();
    take_next_news(&mut session);

    // Assert
    assert_eq!((first, second), (Ok(()), Err(MemorySessionError::Collecting)));
    assert_eq!((session.check_can_collect(), session.request_problem()), (Ok(()), None));
    assert_eq!(computer.collected(), [1]);
}

/// Covers MEMPROF-024: why a collection has failed is said until the next one.
#[test]
fn collect_garbage_when_the_runtime_does_not_answer_should_say_so() {
    // Arrange
    let (computer, _profiler, mut session) = session_with(&FakeHeapStep::small_heap());
    computer.refuse_requests();

    // Act
    session.collect_garbage().expect("the program can be asked");
    take_next_news(&mut session);
    let problem = session.request_problem().map(str::to_owned);
    session.collect_garbage().expect("the program can be asked again");

    // Assert
    assert!(problem.is_some_and(|text| text.contains("30 seconds")));
    assert_eq!(session.request_problem(), None);
}

/// Covers MEMPROF-020 and MEMPROF-039: a program that has another one's number is not ended.
#[test]
fn stop_program_when_it_can_be_ended_should_end_it_and_nothing_else() {
    // Arrange
    let (computer, _profiler, mut session) = session_with(&FakeHeapStep::small_heap());
    let (replaced_computer, _other_profiler, mut replaced) = session_with(&FakeHeapStep::small_heap());
    replaced_computer.replace_program_after_listing(1);
    let _listed = replaced.collect_garbage();
    take_next_news(&mut replaced);

    // Act
    session.stop_program().expect("the program runs");
    take_next_news(&mut session);
    replaced.stop_program().expect("the program seems to run");
    take_next_news(&mut replaced);

    // Assert
    assert_eq!((computer.stopped(), session.request_problem()), (vec![1], None));
    assert_eq!(replaced_computer.stopped(), Vec::<u32>::new());
    assert!(replaced.request_problem().is_some_and(|text| text.contains("could not be ended")));
}

/// Covers MEMPROF-020, MEMPROF-023, MEMPROF-024: nothing is asked of a program that has gone.
#[test]
fn requests_when_the_session_has_let_go_of_the_program_should_be_refused() {
    let cases: [(LettingGo, MemorySessionError); 2] =
        [(MemorySession::end_program, MemorySessionError::ProgramEnded), (MemorySession::detach, MemorySessionError::Detached)];
    for (let_go, expected) in cases {
        // Arrange
        let (computer, _profiler, mut session) = session_with(&FakeHeapStep::small_heap());
        let_go(&mut session);

        // Act
        let outcomes = [session.collect_garbage(), session.stop_program(), session.check_can_collect(), session.check_can_end()];

        // Assert
        assert!(outcomes.iter().all(|outcome| *outcome == Err(expected.clone())), "{outcomes:?}");
        assert!(session.measure_memory().is_none());
        assert_eq!((computer.collected(), computer.stopped()), (Vec::new(), Vec::new()));
    }
}

/// Covers MEMPROF-023 and MEMPROF-025: the numbers and the snapshots have times of the same clock.
#[test]
fn measure_memory_when_the_program_runs_should_tell_its_memory() {
    // Arrange
    let computer = FakeMemoryProfiler::new();
    let program = computer.add_program(1, "Shop", FakeHeapRuntime::telling(&FakeHeapStep::small_heap()));
    computer.set_measured(1, FakeMeasuredProcess::default());
    let profiler = computer.start();
    let mut session = profiler.begin_session(program, &SessionClock::start());

    // Act
    let (_collection, events) = session.measure_memory().expect("the program runs");
    let read = DrivenEvents::new(events).until(|event| matches!(event, ProcessDiagnosticsEvent::UsageMeasured(_)));
    let id = take(&profiler, &mut session);

    // Assert
    let measured = read.iter().find_map(|event| if let ProcessDiagnosticsEvent::UsageMeasured(usage) = event { Some(*usage) } else { None });
    let taken = session.snapshot(id).and_then(MemorySnapshot::session_time).expect("it was taken in this session");
    assert!(measured.is_some_and(|usage| usage.private_bytes == 1_000 && usage.time <= taken), "{measured:?} {taken:?}");
    assert!(taken <= session.session_time());
}
