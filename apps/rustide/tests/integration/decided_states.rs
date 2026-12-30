//! The decision about every state of the [`Workbench`] what an agent without permissions reads in it (AGENTS.md rules 61 and 63; ADR 0006, point 6).
//!
//! A new state fails the test until it is added to one of the two lists here. Whoever adds it decides whether it has words that need a permission.

use std::collections::BTreeSet;

use gpui::{App, TestAppContext};
use rustide::Workbench;
use rustide_commands::CommandOrigin;
use rustide_user_interface::{CommandDispatcher, StateRegistry};
use rustide_workspace::HostLaunchOptions;

use crate::workbench::git_that_reads_nothing;

/// The states that an agent without permissions reads. Where a part of one needs a permission, or lies in a closed folder, that part alone is withheld.
const READABLE: &[&str] = &[
    "bookmarks.window",
    "breakpoints.window",
    "build.configuration-manager",
    "build.configurations",
    "build.projects",
    "build.status",
    "call-stack.window",
    "code-coverage.file",
    "code-coverage.results",
    "code-coverage.risk-hotspots",
    "code-coverage.window",
    "comparison.active",
    "comparison.files",
    "containers.details",
    "containers.window",
    "debug.breakpoint-settings",
    "debug.breakpoints",
    "debug.call-stack",
    "debug.console",
    "debug.diagnostic-memory",
    "debug.diagnostic-processor",
    "debug.diagnostic-tools",
    "debug.exception",
    "debug.exception-settings",
    "debug.launch-profiles",
    "debug.next-statement",
    "debug.programs",
    "debug.session",
    "debug.starts",
    "debug.startup-items",
    "debug.threads",
    "debug.startup-page",
    "diagnostic-tools.window",
    "editor.agent-commands",
    "editor.bookmarks",
    "editor.formatting",
    "editor.previewed-changes",
    "editor.rename",
    "error-list.entries",
    "error-list.window",
    "exception-settings.window",
    "files.unfinished-saves",
    "files.unsaved-work",
    "find-in-files.results",
    "find-in-files.results-window",
    "find-in-files.results-windows",
    "find-in-files.search",
    "find-in-files.window",
    "git.annotations",
    "git.branch-dialog",
    "git.branches",
    "git.changed-files",
    "git.changes",
    "git.commit-files",
    "git.history",
    "git.identity",
    "git.merge-editor",
    "git.remotes",
    "git.repositories",
    "git.repository",
    "git.stashes",
    "git.tags",
    "go-to-all",
    "mcp.connections",
    "mcp.permissions",
    "new-project.additions",
    "new-project.creations",
    "new-project.dialog",
    "new-project.kinds",
    "options.settings",
    "options.window",
    "output.text",
    "packages.installed",
    "packages.projects",
    "packages.restore",
    "packages.rows",
    "packages.sources",
    "packages.text",
    "packages.versions",
    "packages.window",
    "processes.window",
    "project-properties.pages",
    "quick-find.boxes",
    "quick-find.incremental-search",
    "reference-list",
    "shell.docking",
    "shell.documents",
    "shell.menus",
    "shell.navigation-history",
    "shell.question",
    "shell.recentSolutions",
    "shell.redo-steps",
    "shell.second-toolbar",
    "shell.status-bar",
    "shell.taskbar-button",
    "shell.toolbar",
    "shell.undo-steps",
    "solution-explorer.file-operations",
    "solution-explorer.new-item",
    "solution-explorer.references",
    "solution-explorer.tree",
    "symbol-results.window",
    "symbol-results.windows",
    "task-list.entries",
    "task-list.window",
    "test-box",
    "test-explorer.run",
    "test-explorer.tests",
    "test-explorer.window",
    "workspace.solution",
];

/// The states of which an agent without the permission for them reads only that they are withheld, also while there is nothing in them.
const WITHHELD_WHOLE: &[&str] = &[
    "debug.autos",
    "debug.diagnostic-events",
    "debug.immediate",
    "debug.locals",
    "debug.memory-profiler",
    "debug.quick-watch",
    "debug.value-at-pointer",
    "edit.clipboard-history",
    "debug.watch-1",
    "debug.watch-2",
    "debug.watch-3",
    "debug.watch-4",
    "memory-profiler.allocations",
    "memory-profiler.graph",
    "memory-profiler.rows",
    "memory-profiler.values",
];

/// Returns the identifiers of all states of a new workbench that an agent without permissions reads, and those of the others.
///
/// # Errors
///
/// Returns why the workbench could not be created.
fn states_for_an_agent() -> Result<(BTreeSet<&'static str>, BTreeSet<&'static str>), String> {
    let options = HostLaunchOptions::new("this-program-does-not-exist-anywhere".into(), "Rustide.Host.dll".into());
    let context = TestAppContext::single();
    context.update(|app| {
        let _workbench = Workbench::create_with_git(app, options, git_that_reads_nothing()).map_err(|error| error.to_string())?;
        let read = |agent_app: &mut App| {
            let ids = StateRegistry::states(agent_app).into_iter().map(|(id, _)| id);
            ids.partition(|id| StateRegistry::read(agent_app, id).is_some_and(|state| state.get("withheld").is_none_or(serde_json::Value::is_null)))
        };
        Ok(CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), BTreeSet::new(), read))
    })
}

/// Covers ADR 0006, point 6, and AGENTS.md rule 61: every state is decided once, no decision is left over from a state that is gone, and the states that hold
/// only what a debugged program holds are withheld as a whole from an agent without the permission.
#[test]
fn create_when_an_agent_without_permissions_reads_should_have_exactly_the_states_that_are_decided() {
    // Act
    let (readable, withheld) = states_for_an_agent().expect("the workbench is created once");

    // Assert
    assert_eq!(withheld, WITHHELD_WHOLE.iter().copied().collect(), "the states that are withheld as a whole");
    assert_eq!(readable, READABLE.iter().copied().collect(), "the states that can be read");
}
