//! Fixtures for this crate's types, for this crate's tests and, through the `fixtures` feature, other crates' tests.

mod driven_events;
mod fake_trace;
mod measured_process;

pub use driven_events::DrivenEvents;
pub use fake_trace::{FakeTrace, FakeTraceEvent, NumberedTraceEvent};
pub use measured_process::{FakeMeasuredProcess, FakeRuntimeAnswer};
