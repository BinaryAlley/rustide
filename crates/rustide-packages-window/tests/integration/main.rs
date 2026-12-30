//! Integration tests for the NuGet windows (specs/packages/nuget-window.md), with a stand-in for the host for packages. Only `real_host` starts the real one.

mod agent_access;
mod agent_limits;
mod browse_page;
mod central_packages;
mod changing_packages;
mod changing_shell;
mod changing_solution;
mod container_project_limits;
mod drawing;
mod fake_turns;
mod installed_page;
mod opening;
mod outside_projects;
mod package_host_process;
mod packages_shell;
mod preparing_changes;
mod previewing;
mod real_host;
mod selected_package;
mod several_projects;
mod shop_host;
mod solution_changes;
mod solution_window;
mod source_settings;
