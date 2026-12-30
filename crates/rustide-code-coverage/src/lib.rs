//! Code coverage: which lines of the code ran while the tests ran, with the marks in the editor, the commands, the output "Code Coverage", and the states
//! `code-coverage.results` and `code-coverage.file`.
//!
//! It takes part in the runs of tests through [`rustide_user_interface::TestRuns`], with a collector that comes with Rustide. The behavior is specified in
//! `specs/test/code-coverage.md`.

mod code_coverage_options;
mod code_coverage_registration;
mod collected_coverage;
mod coverage_commands;
mod coverage_line;
mod coverage_marks;
mod coverage_results;
mod coverage_scope;
mod coverage_service;
mod coverage_settings;
mod coverage_states;
mod kept_files;
mod marked_lines;
mod missing_projects;
mod results_file;
mod run_folder;
mod run_reading;

pub use code_coverage_options::CodeCoverageOptions;
pub use code_coverage_registration::register_code_coverage;
