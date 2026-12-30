//! Fixtures for this crate's types, for this crate's tests and, through the `fixtures` feature, other crates' tests.

mod driven_events;
mod driven_heap_snapshot;
mod fake_allocation_trace;
mod fake_heap_runtime;
mod fake_heap_trace;
mod fake_trace;
mod measured_process;

pub use driven_events::DrivenEvents;
pub use driven_heap_snapshot::DrivenHeapSnapshot;
pub use fake_allocation_trace::FakeAllocationTrace;
pub use fake_heap_runtime::{FakeHeapRequest, FakeHeapRuntime};
pub use fake_heap_trace::{FakeHeapStep, FakeHeapTrace};
pub use fake_trace::{FakeTrace, FakeTraceEvent, NumberedTraceEvent};
pub use measured_process::{FakeMeasuredProcess, FakeRuntimeAnswer};
