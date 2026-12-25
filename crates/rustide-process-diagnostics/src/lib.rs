//! The numbers of a running .NET program over time: its memory, its use of the processors and its garbage collections.

mod byte_cursor;
mod collected_generation;
mod collection_limits;
mod collection_watch;
mod diagnostic_source;
mod diagnostics_message;
mod error;
mod event_block;
mod event_reporter;
#[cfg(any(test, feature = "fixtures"))]
#[path = "../tests/fixtures/fixtures.rs"]
pub mod fixtures;
mod garbage_collection;
mod measured_process;
mod process_diagnostics;
mod process_diagnostics_event;
mod process_diagnostics_events;
mod processor_share;
mod runtime_stream;
mod session_clock;
mod trace_clock;
mod trace_end;
mod trace_reader;
mod usage_calculator;
mod usage_measurement;
mod usage_watch;

pub use collected_generation::CollectedGeneration;
pub use diagnostic_source::DiagnosticSource;
pub use error::ProcessDiagnosticsError;
pub use garbage_collection::GarbageCollection;
pub use process_diagnostics::ProcessDiagnostics;
pub use process_diagnostics_event::ProcessDiagnosticsEvent;
pub use process_diagnostics_events::ProcessDiagnosticsEvents;
pub use processor_share::ProcessorShare;
pub use session_clock::SessionClock;
pub use usage_measurement::UsageMeasurement;
