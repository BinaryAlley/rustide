//! Integration tests for what an agent may do with projects and links that lie at the edge of its folders (specs/solution-explorer/context-menus.md,
//! SECTX-060; specs/solution-explorer/file-operations.md, FILEOP-212 and FILEOP-217).

use std::{fs, path::PathBuf};

use rustide_commands::{AgentConnectionId, CommandOrigin, CommandOutcome};
use rustide_testkit::link_folder;
use rustide_user_interface::{
    CommandDispatcher, OPEN_SOLUTIONS, OUTSIDE_REFUSAL, RENAME_AND_MOVE_FILES, SolutionService,
    fixtures::{expect_other_threads, switch_agent_permissions_on, switch_mcp},
};
use tempfile::TempDir;

use crate::{
    deletion_limits::Desk,
    reference_shell::{ReferenceShell, failed_message},
    selecting_several::SELECT_NODES,
    showing_all_files::SHOW_ALL_FILES,
};

/// The project in the folder of the solution.
const LIBRARY: &str = "Sample.Library";

/// A link in the folder of [`LIBRARY`] that leads outside.
const LINK: &str = "Sample.Library/Detour";

/// Unloads projects.
const UNLOAD: &str = "solution-explorer.unload-project";

/// Loads projects again.
const RELOAD: &str = "solution-explorer.reload-project";

/// Loads projects again with what they reference.
const RELOAD_WITH_DEPENDENCIES: &str = "solution-explorer.reload-project-with-dependencies";

/// Loads every project.
const LOAD_ALL: &str = "solution-explorer.load-all-projects";

/// A solution with [`LIBRARY`], which references the project `Outside`, which lies outside of the agent's folders.
struct EdgeShell {
    /// The shell.
    shell: ReferenceShell,
    /// The folder outside.
    _elsewhere: TempDir,
    /// The file of the project `Outside`.
    outside: PathBuf,
}

impl EdgeShell {
    /// Creates it.
    ///
    /// # Panics
    ///
    /// Panics when that is not possible, which makes the test fail.
    #[expect(clippy::expect_used, reason = "a shell that cannot be set up must fail the test")]
    fn new() -> Self {
        let elsewhere = TempDir::new().expect("a temporary folder can be created");
        let outside = elsewhere.path().join("Outside").join("Outside.csproj");
        let listed = outside.clone();
        let shell = ReferenceShell::with_projects(|files| Ok(vec![(files.project_path(LIBRARY), vec![listed.clone()]), (listed, Vec::new())]));
        Self { shell: shell.expect("the shell can be set up"), _elsewhere: elsewhere, outside }
    }

    /// Returns whether `Outside` is unloaded.
    fn is_unloaded(&self) -> bool {
        self.shell.files.shell.row("Outside (unloaded)").is_some()
    }
}

/// Covers SECTX-060: an agent unloads and loads no project outside of its folders, by whatever command, also when it has the permission.
#[test]
fn unload_and_reload_project_when_an_agent_names_one_outside_should_be_refused() {
    // Arrange
    let edge = EdgeShell::new();
    let key = edge.shell.files.shell.key("Outside");
    let run = |id: &'static str, pairs: &[(&str, &str)]| edge.shell.run_as_an_agent_with(&[OPEN_SOLUTIONS.name], id, pairs);

    // Act
    let unloading = (run(UNLOAD, &[("node", &key)]), edge.is_unloaded());
    let by_a_person = (edge.shell.run(UNLOAD, &[("node", &key)]), edge.is_unloaded());
    let unloaded_key = edge.shell.files.shell.key("Outside (unloaded)");
    let named: &[(&str, &str)] = &[("node", &unloaded_key)];
    let loading = [run(RELOAD, named), run(RELOAD_WITH_DEPENDENCIES, named), run(LOAD_ALL, &[])];

    // Assert
    assert_eq!((failed_message(&unloading.0), unloading.1), (OUTSIDE_REFUSAL, false));
    assert_eq!(by_a_person, (CommandOutcome::Completed, true));
    assert!(loading.iter().all(|outcome| failed_message(outcome) == OUTSIDE_REFUSAL), "{loading:?}");
    assert!(edge.is_unloaded());
}

/// Covers SECTX-051 and SECTX-060: what a project of the agent references outside of its folders stays unloaded, while a person loads it.
#[test]
fn load_projects_with_dependencies_when_an_agent_may_not_use_one_should_leave_it() {
    for (origin, is_loaded) in [(CommandOrigin::Agent(Some(AgentConnectionId::new(9))), false), (CommandOrigin::User, true)] {
        // Arrange
        let edge = EdgeShell::new();
        edge.shell.run(UNLOAD, &[("node", &edge.shell.files.shell.key("Outside"))]);
        let library = [edge.shell.files.files.project_path(LIBRARY)];

        // Act
        let has_begun = edge.shell.files.shell.context.update(|app| {
            switch_mcp(app, true);
            switch_agent_permissions_on(app, &[OPEN_SOLUTIONS.name]);
            let service = SolutionService::main(app)?;
            Some(CommandDispatcher::run_for(app, origin, |origin_app| {
                service.update(origin_app, |solution, context| solution.load_projects_with_dependencies(&library, context))
            }))
        });
        let unloaded = edge.shell.files.shell.context.read(|app| {
            let service = SolutionService::main(app)?;
            service.read(app).session().map(|session| session.is_unloaded(&edge.outside))
        });

        // Assert
        assert_eq!((has_begun, unloaded), (Some(is_loaded), Some(!is_loaded)), "{origin:?}");
    }
}

/// Covers FILEOP-212: an agent may bring in and take out a link in its folders that leads outside, since only the link is concerned.
#[test]
fn include_and_exclude_when_an_agent_names_a_link_that_leads_outside_should_change_the_project_file() {
    // Arrange
    let desk = Desk::new().expect("the shell can be set up");
    let files = &desk.shell.files;
    let place = desk.elsewhere.path().join("Place");
    fs::create_dir_all(&place).expect("the folder can be made");
    link_folder(&place, &files.files.path(LINK)).expect("a link can be made");
    expect_other_threads(&files.shell.context);
    desk.shell.run(SELECT_NODES, &[("nodes", &desk.keys(&[LIBRARY]))]);
    desk.shell.run(SHOW_ALL_FILES, &[]);
    desk.shell.run("solution-explorer.expand-node", &[("node", &desk.keys(&[LIBRARY]))]);
    let project = files.files.project_path(LIBRARY);
    let run = |id: &'static str| {
        let outcome = desk.shell.run_as_an_agent_with(&[RENAME_AND_MOVE_FILES.name], id, &[("nodes", &desk.keys(&[LINK]))]);
        (format!("{outcome:?}"), files.results().last().cloned(), fs::read_to_string(&project).unwrap_or_default())
    };

    // Act
    let included = run("solution-explorer.include-in-project");
    let excluded = run("solution-explorer.exclude-from-project");

    // Assert
    assert_eq!((included.1.as_deref(), excluded.1.as_deref()), (Some("succeeded"), Some("succeeded")), "{included:?} {excluded:?}");
    assert!(included.2.contains("Detour") && included.2 != excluded.2, "{included:?} {excluded:?}");
}
