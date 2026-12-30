//! Hostile-input tests for container projects in the Test Explorer (specs/solution-explorer/tree.md, SETREE-047): one that says that it is a test project gets
//! no host.

use std::{slice, sync::Arc};

use rustide_commands::CommandOrigin;
use rustide_user_interface::{CommandDispatcher, SolutionBuildEvent};
use rustide_workspace::fixtures::SampleSolutionLoad;

use crate::{
    test_explorer_shell::TestExplorerShell,
    test_host::{discover_request, finding_ended},
};

/// Covers SETREE-047: when the projects to search are named, a container project that has the property of a test project is not among them, whoever opened the
/// solution.
#[test]
fn build_when_a_container_project_says_that_it_has_tests_should_not_search_it() {
    for origin in [CommandOrigin::User, CommandOrigin::Agent(None)] {
        // Arrange
        let shell = TestExplorerShell::new().expect("the shell can be set up");
        let load = SampleSolutionLoad::with_container_project();
        let events = load.load();
        shell.context.update(|app| {
            CommandDispatcher::run_for(app, origin, |origin_app| shell.solution.update(origin_app, |service, context| service.open_load(events, context)));
        });
        load.finish_everything();
        load.evaluate_changed_project(SampleSolutionLoad::CONTAINER_PROJECT, &["compose.yml"], |project| project.is_test_project = true);
        shell.context.run_until_parked();
        if origin == CommandOrigin::User {
            let (mut process, _request) = shell.next_host();
            process.send(&finding_ended()).expect("the host is listened to");
        }
        // Without one of its projects, the solution is searched by the names of the others.
        let library = load.project_path("Sample.Library");
        shell.context.update(|app| shell.solution.update(app, |service, context| service.unload_projects(slice::from_ref(&library), context)));

        // Act
        shell.report_build(SolutionBuildEvent::Ended { number: 1, has_succeeded: true, rebuilt_project_paths: Arc::default() });
        let (_process, request) = shell.next_host();

        // Assert
        let named = discover_request(&request).and_then(|asked| asked.project_paths.clone()).expect("the projects to search are named");
        assert!(!named.is_empty(), "{origin:?}");
        assert!(!named.iter().any(|path| path.to_ascii_lowercase().ends_with(".dcproj")), "{origin:?}: {named:?}");
    }
}
