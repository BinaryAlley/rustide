//! Unit tests for what [`ConfigurationService`](crate::configuration_service::ConfigurationService) lets an agent change (BUILDCONFIG-065).

use std::collections::HashMap;

use gpui::TestAppContext;
use rustide_commands::{AgentConnectionId, CommandOrigin};
use rustide_platform::PathDestination;
use rustide_user_interface::{AgentFolders, CommandDispatcher, FileAccess, FolderPlace};
use rustide_workspace::SolutionFile;

use crate::{
    configuration_model::ConfigurationModel,
    configuration_service::{UNREAD_PROJECT_REFUSAL, check_change},
};

/// Covers BUILDCONFIG-065, "may not be known yet": a project file in the agent's folder, by its name, is refused until somebody found out where the name leads.
/// The solution file goes by its name, and a person is never refused.
#[test]
fn check_change_when_nobody_found_out_where_a_project_leads_should_refuse_an_agent_that_project_only() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let text = "<Solution>\n  <Project Path=\"App/App.csproj\" />\n</Solution>\n";
    let solution = SolutionFile::parse(&folder.path().join("Shop.slnx"), text).expect("the solution text is valid");
    let current = ConfigurationModel::from_solution(&solution, &HashMap::new(), &HashMap::new(), &HashMap::new(), None);
    let project = current.projects.first().expect("the solution has a project").path.clone();
    let (mut with_changed_project, mut with_changed_solution) = (current.clone(), current.clone());
    with_changed_project.create_project_configuration(&project, "Staging", None, false).expect("the name is new");
    with_changed_solution.create_configuration("Staging", None, false).expect("the name is new");
    let connection = AgentConnectionId::new(1);
    let agent = CommandOrigin::Agent(Some(connection));
    let context = TestAppContext::single();
    context.update(|app| AgentFolders::give(app, connection, vec![FolderPlace::new(folder.path())]));
    let nothing_known = HashMap::new();
    let known = HashMap::from([(project.clone(), PathDestination::by_name(&project))]);
    let cases = [
        ("an agent, not known", agent, &nothing_known, &with_changed_project, true),
        ("an agent, known", agent, &known, &with_changed_project, false),
        ("an agent, the solution file", agent, &nothing_known, &with_changed_solution, false),
        ("a person, not known", CommandOrigin::User, &nothing_known, &with_changed_project, false),
    ];

    for (case, origin, destinations, changed, is_refused) in cases {
        let access = context.update(|app| CommandDispatcher::run_for(app, origin, |origin_app| FileAccess::now(origin_app)));

        // Act
        let result = check_change(&access, destinations, &current, changed);

        // Assert
        let expected = if is_refused { Err(format!("{} cannot be changed: {UNREAD_PROJECT_REFUSAL}", project.display())) } else { Ok(()) };
        assert_eq!(result, expected, "case: {case}");
    }
}
