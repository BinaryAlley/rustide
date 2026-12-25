//! Behavior tests for what an agent needs to make another configuration or platform of the solution active, which has the language host load the solution again
//! and can run what a project file says (specs/build/configurations.md, BUILDCONFIG-062; specs/build/shared-behavior.md, BUILDBASE-055; ADR 0006).

use std::collections::BTreeSet;

use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_host_protocol::MessageToHost;
use rustide_user_interface::{CommandDispatcher, DELETE_FILES, LanguageHost, OPEN_SOLUTIONS};
use rustide_workspace::fixtures::FakeLanguageHost;
use serde_json::{Value, json};

use crate::config_shell::{ConfigShell, PROJECT, SOLUTION};

/// What an agent without Open Solutions is told (MCPOPTIONS-043).
const OPEN_SOLUTIONS_REFUSAL: &str = "This did not run. It needs the permission Open Solutions, which is off for AI agents. Only the user can turn it on, in Tools > Options > MCP > Dangerous Actions.";

/// An agent with no folders but those of the open solution.
const AGENT: CommandOrigin = CommandOrigin::Agent(None);

/// A person.
const PERSON: CommandOrigin = CommandOrigin::User;

/// The command that chooses the active configuration.
const SET_CONFIGURATION: &str = "build.set-configuration";

/// The command that chooses the active platform.
const SET_PLATFORM: &str = "build.set-platform";

/// A command with its name-and-value pairs.
type Step = (&'static str, &'static [(&'static str, &'static str)]);

/// What a person does to have a dialog open and filled in, and the command that presses its button.
type DialogCase = (&'static [Step], &'static str);

/// Opens the solution `Shop` with the projects App and Lib, in which Debug and Any CPU are active.
fn standard_shell() -> ConfigShell {
    ConfigShell::new(SOLUTION, &[("App/App.csproj", PROJECT), ("Lib/Lib.csproj", PROJECT)], None)
}

/// Runs the command of `step` for `origin`, an agent for whom exactly the permissions called `names_on` are on or a person, and lets what it started settle.
fn run_for(shell: &ConfigShell, origin: CommandOrigin, names_on: &[&'static str], (id, pairs): (&'static str, &[(&str, &str)])) -> CommandOutcome {
    let arguments = pairs.iter().fold(CommandArguments::default(), |given, (name, value)| given.with(*name, *value));
    let names_on: BTreeSet<&'static str> = names_on.iter().copied().collect();
    let outcome = shell.context.update(|app| {
        CommandDispatcher::run_with_permissions(app, origin, names_on, |origin_app| CommandDispatcher::run(CommandId::new(id), &arguments, origin_app))
    });
    shell.context.run_until_parked();
    outcome
}

/// Has the language services of `shell` be the host that the test plays, which the solution did not open with, so that its first request is the one of the
/// first pair chosen from now on.
fn play_language_host(shell: &ConfigShell) -> FakeLanguageHost {
    let host = FakeLanguageHost::default();
    let client = host.client();
    shell.context.update(|app| LanguageHost::set(app, client));
    host
}

/// Returns the configuration and platform with which `host` is asked first to load the solution.
fn first_loaded_pair(host: &FakeLanguageHost) -> Option<(Option<String>, Option<String>)> {
    let mut process = host.next_start()?;
    process.send_ready().ok()?;
    let message = process.receive_until(|message| matches!(message, MessageToHost::OpenWorkspaceRequest(_)))?;
    if let MessageToHost::OpenWorkspaceRequest(request) = message { Some((request.configuration, request.platform)) } else { None }
}

/// Returns the state `build.configurations`, which holds the names and the active pair.
fn configurations(shell: &ConfigShell) -> Value {
    shell.state("build.configurations")
}

/// Returns the kind of the open question, or null while none is open.
fn question_kind(shell: &ConfigShell) -> Value {
    shell.state("shell.question").get("kind").cloned().unwrap_or_default()
}

/// Gives `answer` to the open question for `origin`, for whom the permissions called `names_on` are on if it is an agent.
fn answer_for(shell: &ConfigShell, origin: CommandOrigin, names_on: &[&'static str], answer: &str) -> CommandOutcome {
    let number = shell.state("shell.question").get("id").map_or_default(Value::to_string);
    run_for(shell, origin, names_on, ("window.answer-question", &[("question", &number), ("answer", answer)]))
}

/// Returns the outcome of a command that was refused for want of Open Solutions alone.
fn refused() -> CommandOutcome {
    CommandOutcome::Failed { message: OPEN_SOLUTIONS_REFUSAL.to_owned() }
}

/// Covers BUILDCONFIG-062, "every way to another active pair": without Open Solutions an agent is refused each command after which another configuration or
/// platform would be active. The names and the active pair stay, and the language host is asked to load nothing: the first load it is asked for is the one of
/// the person who chooses afterwards.
///
/// The hole when this was written: each command ran, and the language host loaded the solution again, with whatever the agent had written into a project file.
#[test]
fn commands_when_an_agent_without_open_solutions_would_make_another_pair_active_should_be_refused_and_ask_the_language_host_for_nothing() {
    // Arrange
    let choose_platform: Step = (SET_PLATFORM, &[("name", "x64")]);
    let choose_configuration: Step = (SET_CONFIGURATION, &[("name", "Release")]);
    let cases: [(Step, Step, [&str; 2]); 8] = [
        ((SET_CONFIGURATION, &[("name", "Release")]), choose_platform, ["Debug", "x64"]),
        ((SET_PLATFORM, &[("name", "x64")]), choose_configuration, ["Release", "Any CPU"]),
        (("build.manager-choose-solution-configuration", &[("name", "Release")]), choose_platform, ["Debug", "x64"]),
        (("build.manager-choose-solution-platform", &[("name", "x64")]), choose_configuration, ["Release", "Any CPU"]),
        (("build.create-configuration", &[("name", "Staging"), ("createInProjects", "false")]), choose_platform, ["Debug", "x64"]),
        (("build.create-platform", &[("name", "ARM64"), ("createInProjects", "false")]), choose_configuration, ["Release", "Any CPU"]),
        (("build.rename-configuration", &[("oldName", "Debug"), ("name", "Development")]), choose_platform, ["Debug", "x64"]),
        (("build.rename-platform", &[("oldName", "Any CPU"), ("name", "Universal")]), choose_configuration, ["Release", "Any CPU"]),
    ];
    let mut seen = Vec::new();

    for (by_the_agent, by_the_person, _) in cases {
        let shell = standard_shell();
        let opened = run_for(&shell, PERSON, &[], ("build.configuration-manager", &[]));
        let host = play_language_host(&shell);
        let before = configurations(&shell);

        // Act
        let outcome = run_for(&shell, AGENT, &[], by_the_agent);

        let is_unchanged = configurations(&shell) == before;
        let chosen = run_for(&shell, PERSON, &[], by_the_person);
        seen.push((by_the_agent.0, outcome, is_unchanged, first_loaded_pair(&host), [opened, chosen]));
    }

    // Assert
    let expected: Vec<_> = cases
        .iter()
        .map(|((command, _), _, [configuration, platform])| {
            let pair = (Some((*configuration).to_owned()), Some((*platform).to_owned()));
            (*command, refused(), true, Some(pair), [CommandOutcome::Completed, CommandOutcome::Completed])
        })
        .collect();
    assert_eq!(seen, expected);
}

/// Covers BUILDCONFIG-062 for a project's name that is created in the solution as well, where it becomes the active one: an agent without Open Solutions is
/// refused it as a whole, so the project does not get the name either.
#[test]
fn create_when_an_agent_without_open_solutions_creates_a_name_of_a_project_in_the_solution_too_should_be_refused_as_a_whole() {
    for (command, name) in [("build.create-configuration", "Staging"), ("build.create-platform", "ARM64")] {
        // Arrange
        let shell = standard_shell();
        let project = shell.path_of("App/App.csproj").to_string_lossy().into_owned();
        let read = || (configurations(&shell), shell.state("build.configuration-manager"));
        let before = read();

        // Act
        let outcome = run_for(&shell, AGENT, &[], (command, &[("name", name), ("project", &project), ("createInProjects", "true")]));

        // Assert
        assert_eq!(outcome, refused(), "{command}");
        assert_eq!(read(), before, "{command}: something changed");
    }
}

/// Covers BUILDCONFIG-062 for the dialogs: an agent without Open Solutions that presses OK in a New dialog of the solution, or applies a new name for the
/// active one in an Edit dialog, is refused, and the dialog that a person filled in stays as it was.
#[test]
fn dialog_buttons_when_an_agent_without_open_solutions_would_make_another_pair_active_should_be_refused_and_leave_the_dialog_as_it_was() {
    // Arrange
    let cases: [DialogCase; 4] = [
        (
            &[("build.manager-choose-solution-configuration", &[("name", "<New...>")]), ("build.new-configuration-set-name", &[("value", "Staging")])],
            "build.new-configuration-confirm",
        ),
        (
            &[("build.manager-choose-solution-platform", &[("name", "<New...>")]), ("build.new-platform-set-name", &[("value", "ARM64")])],
            "build.new-platform-confirm",
        ),
        (
            &[
                ("build.manager-choose-solution-configuration", &[("name", "<Edit...>")]),
                ("build.edit-select", &[("name", "Debug")]),
                ("build.edit-start-rename", &[]),
                ("build.edit-set-name", &[("value", "Development")]),
            ],
            "build.edit-apply-rename",
        ),
        (
            &[
                ("build.manager-choose-solution-platform", &[("name", "<Edit...>")]),
                ("build.edit-select", &[("name", "Any CPU")]),
                ("build.edit-start-rename", &[]),
                ("build.edit-set-name", &[("value", "Universal")]),
            ],
            "build.edit-apply-rename",
        ),
    ];

    for (steps, press) in cases {
        let shell = standard_shell();
        let mut opened = vec![run_for(&shell, PERSON, &[], ("build.configuration-manager", &[]))];
        opened.extend(steps.iter().map(|step| run_for(&shell, PERSON, &[], *step)));
        let read = || (configurations(&shell), shell.state("build.configuration-manager"));
        let before = read();

        // Act
        let by_the_agent = run_for(&shell, AGENT, &[], (press, &[]));

        // Assert
        let after = read();
        let by_the_person = run_for(&shell, PERSON, &[], (press, &[]));
        assert!(opened.iter().all(|outcome| *outcome == CommandOutcome::Completed), "{press}: {opened:?}");
        assert_eq!(by_the_agent, refused(), "{press} after {steps:?}");
        assert_eq!(after, before, "{press} after {steps:?}: the dialog or the names changed");
        assert_eq!(by_the_person, CommandOutcome::Completed, "{press}: the person is not limited");
    }
}

/// Covers BUILDCONFIG-062, "Removing the active name needs Open Solutions as well": an agent with Delete Files alone is refused, naming the one that is
/// missing, and gets no question. With both the question comes, and it is of a kind of its own.
#[test]
fn remove_when_an_agent_removes_the_active_name_should_need_open_solutions_beside_delete_files() {
    for (command, name) in [("build.remove-configuration", "Debug"), ("build.remove-platform", "Any CPU")] {
        // Arrange
        let shell = standard_shell();
        let remove: (&'static str, &[(&str, &str)]) = (command, &[("name", name), ("removeFromProjects", "false")]);

        // Act
        let with_one = run_for(&shell, AGENT, &[DELETE_FILES.name], remove);
        let kind_after_the_refusal = question_kind(&shell);
        let with_both = run_for(&shell, AGENT, &[DELETE_FILES.name, OPEN_SOLUTIONS.name], remove);

        // Assert
        assert_eq!((with_one, kind_after_the_refusal), (refused(), Value::Null), "{command}");
        assert!(matches!(with_both, CommandOutcome::Asked { .. }), "{command}: {with_both:?}");
        assert_eq!(question_kind(&shell), json!("build.remove-active-name"), "{command}");
    }
}

/// Covers BUILDCONFIG-062, "also for the answer", with MCPOPTIONS-041: an agent with Delete Files alone cannot answer Remove to a person's question about the
/// active name. The question stays open, the name stays, and the person's Remove works.
#[test]
fn answer_question_when_an_agent_without_open_solutions_removes_the_active_name_for_a_person_should_be_refused() {
    // Arrange
    let shell = standard_shell();
    let asked = run_for(&shell, PERSON, &[], ("build.remove-configuration", &[("name", "Debug"), ("removeFromProjects", "false")]));
    let before = (configurations(&shell), shell.state("shell.question").get("id").cloned());

    // Act
    let by_the_agent = answer_for(&shell, AGENT, &[DELETE_FILES.name], "remove");

    // Assert
    let after = (configurations(&shell), shell.state("shell.question").get("id").cloned());
    let by_the_person = answer_for(&shell, PERSON, &[], "remove");
    assert!(matches!(asked, CommandOutcome::Asked { .. }), "{asked:?}");
    assert_eq!(by_the_agent, refused());
    assert_eq!(after, before, "the names, the active pair or the question changed");
    assert_eq!(by_the_person, CommandOutcome::Completed);
    assert_ne!(configurations(&shell), before.0, "the person's answer removed nothing");
}

/// Covers BUILDCONFIG-062, "Creating and renaming that leave the active pair alone are harmless", and Delete Files alone for a name that is not active: an
/// agent needs Open Solutions only where the solution would be loaded again.
#[test]
fn rename_and_remove_when_the_active_pair_stays_should_not_need_open_solutions() {
    // Arrange
    let shell = standard_shell();
    let project = shell.path_of("App/App.csproj").to_string_lossy().into_owned();

    // Act
    let renamed = run_for(&shell, AGENT, &[], ("build.rename-configuration", &[("oldName", "Release"), ("name", "Final")]));
    let created = run_for(&shell, AGENT, &[], ("build.create-configuration", &[("name", "Staging"), ("project", &project), ("createInProjects", "false")]));
    let removing = run_for(&shell, AGENT, &[DELETE_FILES.name], ("build.remove-platform", &[("name", "x64"), ("removeFromProjects", "false")]));

    // Assert
    assert_eq!([renamed, created], [CommandOutcome::Completed, CommandOutcome::Completed]);
    assert!(matches!(removing, CommandOutcome::Asked { .. }), "{removing:?}");
    assert_eq!(question_kind(&shell), json!("build.remove-name"));
}

/// Covers BUILDCONFIG-062 with ADR 0006, point 3: once the user has switched Open Solutions on, an agent chooses the active pair, and the language host loads
/// the solution with it.
#[test]
fn set_configuration_when_open_solutions_is_on_should_load_the_solution_in_the_agents_pair() {
    // Arrange
    let shell = standard_shell();
    let host = play_language_host(&shell);

    // Act
    let outcome = run_for(&shell, AGENT, &[OPEN_SOLUTIONS.name], (SET_CONFIGURATION, &[("name", "Release")]));

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(first_loaded_pair(&host), Some((Some("Release".to_owned()), Some("Any CPU".to_owned()))));
}
