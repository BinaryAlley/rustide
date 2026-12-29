//! Building the open solution: the build commands, the running build, and what it adds to the Output window and the Error List.
//!
//! The feature plugs into the shell like any other. It registers its commands and states, writes to its output through the output service and reports errors
//! through the Error List service. Those two belong to the shell, because other features write to them too; nothing here is needed for them to work.
//!
//! While a build runs, the status bar shows how far it is, with a progress bar and a cross that cancels it. The Output window and the Error List belong to
//! other features: a build brings them forward by their identifiers, and runs just as well without them.
//!
//! Each build runs in a process of its own, which is started for that build and ends with it. A build that hangs or crashes therefore never reaches the
//! language services, and nothing it started stays behind.

mod active_restore;
mod build_commands;
mod build_ending;
mod build_job;
mod build_lines;
mod build_menu;
mod build_options;
mod build_record;
mod build_reporter;
mod build_run;
mod build_service;
mod build_state;
mod build_status_bar;
mod build_task_words;
mod build_taskbar;
mod build_windows;
mod change_turns;
mod chosen_projects;
mod configuration_dialogs;
mod configuration_files;
mod configuration_model;
mod configuration_service;
mod console_service;
mod console_windows;
mod current_call_service;
mod debug_commands;
mod debug_menu;
mod debug_toolbar_overlay;
mod debugger_options;
mod debugger_options_page;
mod ended_build;
mod error;
mod failed_project;
mod followed_console;
mod front_on_pause;
mod last_restore;
mod later_restore;
mod launch_profile_commands;
mod launch_profile_service;
mod loaded_modules;
mod maximum_parallel_projects;
mod name_change;
mod next_statement;
mod next_statement_service;
mod other_calls;
mod program_commands;
mod program_file;
mod program_start;
mod project_conditions;
mod project_record;
mod restore_lines;
mod restore_need;
mod restore_options;
mod restore_service;
mod restore_turns;
mod restored_by_build;
mod restored_packages;
mod session_arrangement;
mod session_boxes;
mod session_commands;
mod shown_build;
mod source_comparison;
mod start_run;
mod start_service;
mod started_program;
mod startup_candidate;
mod startup_page;
mod startup_page_commands;
mod startup_page_dialog;
mod startup_state;
mod symbol_checksums;
mod thread_commands;
mod waiting_place;
mod work_kind;

pub use build_options::BuildOptions;
pub(crate) use build_service::BuildService;
pub use build_service::register_build;
pub use console_windows::use_console_windows;
pub use program_start::ProgramStart;
pub use started_program::StartedProgram;
