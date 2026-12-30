//! Tests for what happens later on behalf of an agent that loads projects, and for what is remembered of it (specs/solution-explorer/context-menus.md,
//! SECTX-051, SECTX-055 and SECTX-060; specs/options/mcp-page.md, MCPOPTIONS-041 and MCPOPTIONS-066), written from the specification by a session that knows no
//! implementation.

use gpui::{App, TestAppContext};
use rustide_commands::CommandOrigin;
use rustide_host_protocol::{MessageToHost, ProjectEvaluationOutcome, RequestId};
use rustide_user_interface::{
    CommandDispatcher, OPEN_SOLUTIONS,
    fixtures::{switch_agent_permissions_off, switch_agent_permissions_on, switch_mcp},
};
use rustide_workspace::{ProjectState, fixtures::FakeHostProcess};

use crate::{
    evaluations::EvaluatedSolution,
    solution_service_added_items::{answer_evaluation_of, next_evaluation, wait_until},
    solution_service_unloaded_projects::{is_remembered, remembering_service, two_projects},
};

/// An agent without folders of its own.
const AGENT: CommandOrigin = CommandOrigin::Agent(None);

/// The project that is loaded again.
const LIBRARY: &str = "Sample.Library";

/// The project that [`LIBRARY`] references, as its evaluation says.
const STANDARD: &str = "Sample.Standard";

/// A solution with [`LIBRARY`] and [`STANDARD`] unloaded, of which an agent with Open Solutions loads the first one with its dependencies.
struct Loading {
    /// The solution.
    solution: EvaluatedSolution,
    /// The language host, which was asked to read [`LIBRARY`].
    host: FakeHostProcess,
    /// The request for that.
    request_id: RequestId,
    /// The projects that it names.
    asked: Vec<String>,
}

impl Loading {
    /// Has a person unload both projects and the agent load the first one.
    ///
    /// # Errors
    ///
    /// Returns what could not be set up.
    fn begin() -> Result<Self, String> {
        let solution = EvaluatedSolution::new()?;
        let both = [LIBRARY, STANDARD].map(|project| solution.files.project_path(project));
        let library = [solution.files.project_path(LIBRARY)];
        let service = solution.shell.solution.clone();
        solution.shell.context.update(|app| {
            switch_mcp(app, true);
            switch_agent_permissions_on(app, &[OPEN_SOLUTIONS.name]);
        });
        solution.run_for(CommandOrigin::User, |app| service.update(app, |opened, context| opened.unload_projects(&both, context)));
        solution.run_for(AGENT, |app| service.update(app, |opened, context| opened.load_projects_with_dependencies(&library, context)));
        let mut host = solution.ready_host().ok_or("no host was started")?;
        let (request_id, asked) = next_evaluation(&mut host).ok_or("no project is read")?;
        Ok(Self { solution, host, request_id, asked })
    }

    /// Answers that [`LIBRARY`] was read and references [`STANDARD`].
    ///
    /// # Errors
    ///
    /// Returns why the host could not answer.
    fn answer(&mut self) -> Result<(), String> {
        let ProjectEvaluationOutcome::Evaluated { mut project } = self.solution.files.evaluation(LIBRARY) else {
            return Err("nothing was evaluated".to_owned());
        };
        project.project_references = vec![self.solution.project_text(STANDARD)];
        let path = self.solution.files.project_path(LIBRARY);
        answer_evaluation_of(&mut self.host, self.request_id, &path, ProjectEvaluationOutcome::Evaluated { project }).map_err(|error| error.to_string())
    }

    /// Returns whether `project` is loaded, and whether it is still unloaded.
    fn is_loaded_or_unloaded(&self, project: &str) -> (bool, bool) {
        self.solution.shell.context.read(|app| {
            let state = self.solution.shell.solution.read(app).session().and_then(|session| session.project_state(&self.solution.files.project_path(project)));
            (matches!(state, Some(ProjectState::Loaded(_))), matches!(state, Some(ProjectState::Unloaded)))
        })
    }
}

/// Covers SECTX-051 and SECTX-060: while Open Solutions stays on, what the project references is loaded for the agent as soon as that is known.
#[test]
fn load_projects_with_dependencies_when_an_agent_keeps_the_permission_should_load_what_is_referenced() {
    // Arrange
    let mut loading = Loading::begin().expect("the agent can load the project");

    // Act
    loading.answer().expect("the client reads the host's messages");
    let library = loading.solution.files.project_path(LIBRARY);
    wait_until(&loading.solution.shell.context, &loading.solution.shell.solution, move |opened| {
        matches!(opened.session().and_then(|session| session.project_state(&library)), Some(ProjectState::Loaded(_)))
    });
    loading.solution.shell.context.run_until_parked();
    let next = next_evaluation(&mut loading.host).map(|(_, projects)| projects);

    // Assert
    assert_eq!(loading.asked, [loading.solution.project_text(LIBRARY)]);
    assert_eq!(next, Some(vec![loading.solution.project_text(STANDARD)]));
}

/// Covers MCPOPTIONS-041 and MCPOPTIONS-066 with SECTX-051: Open Solutions, or MCP, is switched off while the first project is being read for the agent. What
/// was found is dropped, and the project that it references is neither loaded nor read. The status bar says why.
#[test]
fn load_projects_with_dependencies_when_switched_off_while_the_first_is_read_should_load_nothing_more() {
    let cases: [(&str, fn(&mut App)); 2] =
        [(OPEN_SOLUTIONS.name, |app| switch_agent_permissions_off(app, &[OPEN_SOLUTIONS.name])), ("MCP", |app| switch_mcp(app, false))];
    for (reason, switch_off) in cases {
        // Arrange
        let mut loading = Loading::begin().expect("the agent can load the project");
        loading.solution.shell.context.update(switch_off);

        // Act
        loading.answer().expect("the client reads the host's messages");
        loading.solution.wait_for_the_end_of_reading();
        loading.solution.shell.context.run_until_parked();
        while loading.host.try_receive().is_some() {}

        // Assert
        assert!(!loading.is_loaded_or_unloaded(LIBRARY).0, "case: {reason}: what was read is dropped");
        assert_eq!(loading.is_loaded_or_unloaded(STANDARD), (false, true), "case: {reason}");
        let asked = loading.host.received().iter().filter(|message| matches!(message, MessageToHost::EvaluateProjectsRequest(_))).count();
        assert_eq!(asked, 1, "case: {reason}: another project is read");
        assert!(loading.solution.status().contains(reason), "case: {reason}: {}", loading.solution.status());
    }
}

/// Covers SECTX-055: what an agent unloads and loads in a solution that a person has opened is remembered as what the person does.
#[test]
fn unload_projects_when_an_agent_does_it_in_a_persons_solution_should_be_remembered_until_it_loads_them() {
    // Arrange
    let mut context = TestAppContext::single();
    let files = two_projects();
    let project = [files.path("Shop/Core/Core.csproj")];
    let service = remembering_service(&context, &files);
    context.update(|app| {
        CommandDispatcher::run_for(app, CommandOrigin::User, |user_app| service.update(user_app, |opened, inner| opened.open_load(files.load(), inner)));
    });
    context.run_until_parked();
    let as_an_agent = |context: &mut TestAppContext, work: &dyn Fn(&mut App) -> bool| {
        context.update(|app| CommandDispatcher::run_with_permissions(app, AGENT, [OPEN_SOLUTIONS.name].into(), work))
    };

    // Act
    let has_unloaded = as_an_agent(&mut context, &|app| service.update(app, |opened, inner| opened.unload_projects(&project, inner)));
    let is_kept = is_remembered(&context, &files, Some(&project));
    let has_loaded = as_an_agent(&mut context, &|app| service.update(app, |opened, inner| opened.load_projects(&project, inner)));

    // Assert
    assert_eq!((has_unloaded, is_kept, has_loaded), (true, true, true));
    assert!(is_remembered(&context, &files, None), "what the agent loads is forgotten");
}
