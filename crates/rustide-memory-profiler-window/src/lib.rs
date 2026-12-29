//! The Memory Profiler: a document that takes snapshots of the memory of a .NET program, compares them and lists the types and objects in them.
//!
//! What a document shows is in an analysis, which knows nothing of windows, so that everything works headless. The [`MemoryProfilerService`] has the open ones
//! and knows on which of them the commands act. The behavior is specified in `specs/debugger/memory-profiler.md`.

mod analysis_state;
mod analysis_table;
mod analysis_views;
mod background_work;
mod command_link;
mod comparison_side;
mod dominator_chart;
mod dominator_rows;
mod dominator_view;
mod following_setting;
mod holding_box;
mod holding_picture;
mod holding_spot;
mod holding_view;
mod memory_analysis;
mod memory_profiler_service;
mod name_filter;
mod numbers;
mod ordered_keys;
mod overview_view;
mod profiled_session;
mod profiler_columns;
mod profiler_commands;
mod profiler_document;
mod profiler_view;
mod program_list;
mod reference_tree;
mod retention_views;
mod ring_shape;
mod root_text;
mod row_filter;
mod row_order;
mod shown_examples;
mod shown_object;
mod shown_overview;
mod shown_table;
mod similar_view;
mod snapshot_commands;
mod snapshot_facts;
mod snapshot_files;
mod snapshot_list;
mod source_search;
mod storage_settings;
mod table_cells;
mod table_content;
mod table_kind;
mod table_menu;
mod table_rows;
mod table_view;
mod trail;
mod trail_block;
mod trail_view;
mod type_groups;
mod type_text;
mod view_commands;

pub use memory_profiler_service::{MemoryProfilerService, register_memory_profiler};
