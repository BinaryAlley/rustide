//! Unit tests for [`ShownObject`].

use gpui::Task;
use rustide_heap_snapshot::HeapSnapshotError;
use rustide_process_diagnostics::{
    SessionClock,
    fixtures::{FakeHeapRuntime, FakeHeapStep},
};
use rustide_workspace::fixtures::FakeMemoryProfiler;

use super::*;

/// Returns the heap of a complete snapshot of the small heap.
fn small_heap() -> KeptHeap {
    let computer = FakeMemoryProfiler::new();
    let program = computer.add_program(30, "Shop", FakeHeapRuntime::telling(&FakeHeapStep::small_heap()));
    let profiler = computer.start();
    let mut session = profiler.begin_session(program, &SessionClock::start());
    session.take_snapshot().expect("a snapshot can be taken");
    FakeMemoryProfiler::settle(&profiler, &mut session);
    session.snapshots().first().and_then(|snapshot| snapshot.heap()).cloned().expect("the snapshot can be opened")
}

/// Covers MEMPROF-056 and MEMPROF-059: the search for what holds an object ends as soon as nobody waits for it any more, which is when another object is
/// opened, the snapshot is deleted or the document closes. Each of them drops the object that was shown.
#[test]
fn drop_when_the_paths_are_searched_should_cancel_the_search() {
    // Arrange
    let mut shown = ShownObject::new(small_heap(), ObjectNumber::new(0));
    let request = shown.request().expect("the heap knows what the search needs");
    shown.begin(BackgroundWork::new(Arc::clone(&request.progress), Task::ready(())));
    let is_wanted_twice = shown.request().is_some();
    let before = request.search();

    // Act
    drop(shown);
    let afterwards = request.search();

    // Assert
    assert!(before.is_ok() && !is_wanted_twice, "{before:?}");
    assert!(matches!(afterwards, Err(MemoryQueryError::Analysis { error: HeapSnapshotError::Canceled })), "{afterwards:?}");
}
