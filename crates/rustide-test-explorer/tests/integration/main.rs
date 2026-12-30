//! Integration tests for the public API of `rustide-test-explorer`.

mod arranging_columns;
mod clearing_results;
mod collected_out_of_turn;
mod container_project_limits;
mod details;
mod details_border;
mod details_selection;
mod exiting;
mod finding_after_runs;
mod finding_tests;
mod folding_groups;
#[cfg(windows)]
mod foreign_source_places;
mod hostile_input;
mod hostile_source_places;
mod hosts_that_lie_about_the_end;
mod incomplete_runs;
mod listing_tests;
mod long_names_in_the_states;
mod many_tests;
mod marks_of_later_stages;
mod menus;
mod narrow_toolbar;
mod narrow_window;
mod outdated_results;
mod real_host;
mod returning_groups;
mod running_at_the_caret;
mod running_tests;
mod runs_that_miss_results;
mod sample_document;
mod selecting_rows;
#[cfg(windows)]
mod sources_on_a_share;
#[cfg(windows)]
mod sources_with_slashes;
mod stack_trace;
mod status_counts;
mod taking_part_in_runs;
mod test_box;
mod test_box_limits;
mod test_explorer_shell;
mod test_explorer_window;
mod test_host;
mod texts_of_a_run;
