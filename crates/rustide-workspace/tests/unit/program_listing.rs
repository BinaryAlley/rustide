//! Unit tests for [`ProgramListing`](crate::ProgramListing).

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use parking_lot::Mutex;

use crate::{memory_tools::MemoryTools, program_listing::ask_for_names};

/// Covers MEMPROF-011: the runtimes are asked only while the list is shown.
#[test]
fn ask_for_names_when_nobody_wants_the_list_any_more_should_ask_no_other_runtime() {
    // Arrange
    let (events, receiver) = async_channel::unbounded();
    let asked = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&asked);
    let entry_assembly = Box::new(move |process_id| {
        counter.fetch_add(1, Ordering::Relaxed);
        // The list is closed while the second runtime is asked.
        if process_id == 2 {
            receiver.close();
        }
        Some(format!("/srv/{process_id}.dll"))
    });
    let tools = MemoryTools { entry_assembly, ..MemoryTools::default() };

    // Act
    ask_for_names(&tools, &Mutex::new([1, 2, 3, 4].into_iter()), &events);

    // Assert
    assert_eq!(asked.load(Ordering::Relaxed), 2);
}
