//! Integration tests for the public API of `rustide-cli`.

mod agent_changes_after_the_session;
mod breakpoints_over_mcp;
mod build_configurations_over_mcp;
mod build_files_over_mcp;
mod console_host;
mod console_host_window;
mod containers_limits_over_mcp;
mod containers_over_mcp;
mod dangerous_actions_over_mcp;
#[cfg(windows)]
mod debugged_console;
#[cfg(windows)]
mod debugged_console_host;
#[cfg(windows)]
mod debugged_console_host_messages;
#[cfg(windows)]
mod debugged_console_program;
mod debugging_over_mcp;
mod debugging_session_over_mcp;
mod docking_over_mcp;
mod editing_context_over_mcp;
mod environment_general_over_mcp;
mod error_list_over_mcp;
mod existing_project_limits_over_mcp;
mod existing_projects_over_mcp;
mod exit_codes;
mod find_in_files_folders;
mod find_in_files_over_mcp;
mod find_window_over_mcp;
mod folders_of_agents;
mod formatting_over_mcp;
mod git_folder_over_mcp;
mod git_over_mcp;
mod git_while_exiting;
mod hostile_input;
mod last_zoom_over_mcp;
mod later_work_over_mcp;
mod launch_profiles_over_mcp;
mod mcp_server;
mod mcp_session;
mod mcp_switch;
mod memory_profiler_over_mcp;
mod new_files_over_mcp;
mod new_projects_in_a_strange_folder;
mod new_projects_over_mcp;
mod output_over_mcp;
mod packages_over_mcp;
mod parameter_info_over_mcp;
mod peek_definition_limits_over_mcp;
mod peek_definition_over_mcp;
mod project_properties_over_mcp;
mod project_reference_limits_over_mcp;
mod project_references_over_mcp;
mod quick_find_over_mcp;
#[cfg(windows)]
mod real_debugged_console;
mod rename_over_mcp;
mod restoring_after_additions_over_mcp;
mod restoring_after_references_over_mcp;
mod restoring_over_mcp;
mod rustide_cli_program;
mod session_end;
mod split_editor_over_mcp;
mod split_editor_zoom_over_mcp;
mod startup_item_over_mcp;
mod startup_page_over_mcp;
mod symbol_navigation_limits_over_mcp;
mod symbol_results_limits_over_mcp;
mod task_list_over_mcp;
mod test_places_over_mcp;
mod tests_over_mcp;
mod undo_redo_over_mcp;
mod unsaved_work_after_a_crash;
mod withheld_expressions_over_mcp;
mod withheld_searches_over_mcp;
mod workbench_over_mcp;
