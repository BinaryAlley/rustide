//! The Memory Profiler: a document that takes snapshots of the memory of a .NET program, compares them and lists the types and objects in them.
//!
//! What a document shows is in an analysis, which knows nothing of windows, so that everything works headless. The [`MemoryProfilerService`] has the open ones
//! and knows on which of them the commands act. The behavior is specified in `specs/debugger/memory-profiler.md`.

mod comparison_side;
mod holding_box;
mod holding_picture;
mod holding_spot;
mod holding_view;
mod memory_analysis;
mod memory_profiler_service;
mod name_filter;
mod numbers;
mod ordered_keys;
mod profiled_session;
mod profiler_columns;
mod profiler_commands;
mod profiler_document;
mod profiler_view;
mod program_list;
mod root_text;
mod shown_object;
mod shown_table;
mod snapshot_commands;
mod snapshot_facts;
mod snapshot_list;
mod source_search;
mod table_cells;
mod table_kind;
mod table_rows;
mod table_view;
mod type_text;

pub use memory_profiler_service::{MemoryProfilerService, register_memory_profiler};
