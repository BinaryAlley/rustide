//! The Memory Profiler: a document that takes snapshots of the memory of a .NET program, compares them and lists the types and objects in them.
//!
//! What a document shows is in an analysis, which knows nothing of windows, so that everything works headless. The [`MemoryProfilerService`] has the open ones
//! and knows on which of them the commands act. The behavior is specified in `specs/debugger/memory-profiler.md`.

mod memory_analysis;
mod memory_profiler_service;
mod profiler_commands;
mod profiler_document;

pub use memory_profiler_service::{MemoryProfilerService, register_memory_profiler};
