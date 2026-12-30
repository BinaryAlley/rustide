//! The Test Explorer: the tests of the open solution as a tree with their results, the commands that act on them, and the rows of the Test menu
//! (specs/test/test-explorer.md). What finds and runs tests hands them to the [`TestExplorerService`].

#[cfg(any(test, feature = "fixtures"))]
#[path = "../tests/fixtures/fixtures.rs"]
pub mod fixtures;

mod detail_line;
mod details_selection;
mod ended_run;
mod folded_groups;
mod left_out_tests;
mod method_tests;
mod open_menu;
mod result_text;
mod run_participants;
mod run_selection;
mod run_tally;
mod searched_projects;
mod stack_trace;
mod started_hosts;
mod test_box;
mod test_box_view;
mod test_columns;
mod test_commands;
mod test_counter;
mod test_details;
mod test_duration;
mod test_explorer_options;
mod test_explorer_service;
mod test_explorer_window;
mod test_host_run;
mod test_item;
mod test_model;
mod test_place;
mod test_progress;
mod test_report;
mod test_rows;
mod test_run_service;
mod test_state;
mod test_toolbar;

pub use test_explorer_options::TestExplorerOptions;
pub use test_explorer_service::TestExplorerService;
pub use test_explorer_window::{TEST_EXPLORER_WINDOW, register_test_explorer};
pub use test_item::TestItem;
pub use test_report::TestReport;
pub use test_state::TestState;
