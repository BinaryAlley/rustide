//! Code coverage: which lines of the code ran while the tests ran, with the marks in the editor, the tool window and the output "Code Coverage", the commands,
//! and the states `code-coverage.results`, `code-coverage.risk-hotspots`, `code-coverage.file` and `code-coverage.window`.
//!
//! It takes part in the runs of tests through [`rustide_user_interface::TestRuns`], with a collector that comes with Rustide. The behavior is specified in
//! `specs/test/code-coverage.md`.

mod assembly_image;
mod built_views;
mod class_names;
mod class_place;
mod code_coverage_options;
mod code_coverage_registration;
mod collected_coverage;
mod coverage_columns;
mod coverage_commands;
mod coverage_line;
mod coverage_marks;
mod coverage_results;
mod coverage_rows;
mod coverage_scope;
mod coverage_service;
mod coverage_settings;
mod coverage_states;
mod coverage_view;
mod coverage_window;
mod kept_files;
mod log_rows;
mod marked_lines;
mod member_measures;
mod missing_projects;
mod result_files;
mod results_file;
mod risk_hotspots;
mod run_folder;
mod run_reading;
mod shown_view;
mod summary_rows;
mod table_choices;
mod view_commands;
mod window_controls;
mod window_state;
mod written_results;

pub use code_coverage_options::CodeCoverageOptions;
pub use code_coverage_registration::register_code_coverage;

#[cfg(test)]
#[path = "../tests/unit/sample_assembly.rs"]
mod sample_assembly;
#[cfg(test)]
#[path = "../tests/unit/sample_results.rs"]
mod sample_results;
