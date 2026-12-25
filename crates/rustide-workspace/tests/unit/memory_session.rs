//! Unit tests for [`MemorySession`]: memory that the operating system refuses, which no test can bring about.

use std::thread;

use rustide_heap_snapshot::HeapSnapshotError;
use rustide_process_diagnostics::{
    SessionClock,
    fixtures::{FakeHeapRuntime, FakeHeapStep},
};

use crate::{
    MemorySessionNews, MemorySnapshot, MemorySnapshotError, MemorySnapshotState,
    fixtures::FakeMemoryProfiler,
    memory_session_news::{NewsKind, SnapshotEnd, SnapshotNews},
};

/// Covers MEMPROF-125: an attempt that gets no memory leaves the snapshot as it was and says why it has failed, until the next one.
#[test]
fn take_news_when_the_memory_for_an_attempt_is_refused_should_keep_the_snapshot_and_say_so() {
    // Arrange
    let computer = FakeMemoryProfiler::new();
    computer.set_free_memory([u64::MAX, u64::MAX, 0]);
    let program = computer.add_program(1, "Shop", FakeHeapRuntime::telling(&FakeHeapStep::small_heap()));
    let profiler = computer.start();
    let mut session = profiler.begin_session(program, &SessionClock::start());
    let id = session.take_snapshot().expect("a snapshot can be taken");
    FakeMemoryProfiler::settle(&profiler, &mut session);
    let before = session.snapshot(id).map(|snapshot| snapshot.state().clone());
    session.work_out_retained_sizes(id).expect("they are missing");
    let number = session.snapshot(id).and_then(|snapshot| snapshot.work.as_ref()).map(|work| work.number()).expect("the attempt goes on");
    let error = MemorySnapshotError::from(HeapSnapshotError::OutOfMemory { bytes: 7 });

    // Act
    session.take_news(MemorySessionNews(NewsKind::Snapshot(number, SnapshotNews::Ended(SnapshotEnd::Failed(error.clone())))));

    // Assert
    let snapshot = session.snapshot(id).expect("the snapshot stays");
    assert!(matches!(before, Some(MemorySnapshotState::WithoutRetainedSizes { .. })), "{before:?}");
    assert_eq!((Some(snapshot.state().clone()), snapshot.attempt_error()), (before, Some(&error)));
    assert!(snapshot.heap().is_some() && snapshot.progress().is_none());
    assert_eq!(error, MemorySnapshotError::MemoryRefused { bytes: 7 });
    while profiler.is_busy() {
        thread::yield_now();
    }
    session.work_out_retained_sizes(id).expect("they are still missing");
    FakeMemoryProfiler::settle(&profiler, &mut session);
    let again = session.snapshot(id);
    assert_eq!((again.map(MemorySnapshot::state), again.and_then(MemorySnapshot::attempt_error)), (Some(&MemorySnapshotState::Complete), None));
}
