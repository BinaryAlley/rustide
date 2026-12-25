//! Integration tests for what AI agents may add (NEWPROJ-056, NEWPROJ-068, AGENTS.md rule 63). The permission is checked where all are, before the command
//! runs.

use rustide_commands::{AgentAccess, AgentConnectionId, CommandId, CommandOrigin, CommandOutcome, PermissionNeed};
use rustide_user_interface::{AgentFolders, CommandDispatcher, FolderPlace, OPEN_SOLUTIONS};
use serde_json::json;

use crate::new_project_shell::{ADD_EXISTING, NewProjectShell, SOLUTION, WITH_LIBRARY, failure, succeeded};

/// The agent.
const AGENT: CommandOrigin = CommandOrigin::Agent(Some(AgentConnectionId::new(3)));

/// Covers NEWPROJ-068: loading a project runs what is in its file, so an agent needs Open Solutions.
#[test]
fn register_new_project_when_agents_ask_what_they_need_should_name_open_solutions() {
    // Arrange
    let shell = NewProjectShell::new().expect("the shell can be set up");

    // Act
    let command = shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(ADD_EXISTING)));

    // Assert
    assert_eq!(command.map(|known| known.agent_access), Some(AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&OPEN_SOLUTIONS)])));
}

/// Covers NEWPROJ-056: an agent adds a project in the folder of the solution, and one in a folder that it was given.
#[test]
fn add_existing_project_when_an_agent_may_use_the_folder_should_add_it() {
    for (path, is_given) in [("Shop/Library/Library.csproj", false), ("Outside/Shared/Shared.csproj", true)] {
        // Arrange
        let shell = NewProjectShell::new().expect("the shell can be set up");
        if is_given {
            let folder = FolderPlace::new(shell.files.path("Outside"));
            shell.context.update(|app| AgentFolders::give(app, AgentConnectionId::new(3), vec![folder]));
        }

        // Act
        let outcome = shell.run_for(AGENT, ADD_EXISTING, &[("path", &shell.files.path(path).to_string_lossy())]);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Started { .. }), "case: {path}, {}", failure(&outcome));
        assert_eq!(shell.last_addition("result"), succeeded(), "case: {path}, {}", shell.status());
    }
}

/// Covers NEWPROJ-056: a project outside the folders of the agent is refused at once by its name, and nothing is started. What is refused does not say whether
/// there is such a file.
#[test]
fn add_existing_project_when_an_agent_names_a_file_outside_should_refuse_it_at_once() {
    let mut reasons = Vec::new();
    for path in ["Outside/Shared/Shared.csproj", "Outside/Gone.csproj", "Shop/../Outside/Shared/Shared.csproj", "Shop/.git/App.csproj"] {
        // Arrange
        let shell = NewProjectShell::new().expect("the shell can be set up");

        // Act
        let outcome = shell.run_for(AGENT, ADD_EXISTING, &[("path", &shell.files.path(path).to_string_lossy())]);

        // Assert
        assert!(failure(&outcome).starts_with("This did not run."), "case: {path}, {outcome:?} {}", failure(&outcome));
        assert_eq!((shell.solution_text().as_str(), shell.last_addition("number")), (SOLUTION, json!(null)), "case: {path}");
        reasons.push(failure(&outcome).to_owned());
    }
    assert_eq!(reasons[0], reasons[1], "nothing says whether a file is there");
}

/// Covers NEWPROJ-056: the name of a project is in the folder of the solution, but a link in it leads outside. The disk says so before anything is read, and
/// nothing is written.
#[test]
fn add_existing_project_when_a_link_leads_outside_should_refuse_an_agent_and_not_a_person() {
    for (is_agent, link) in [(true, "Shared/Shared.csproj"), (true, "Shared/Gone.csproj"), (false, "Shared/Shared.csproj")] {
        // Arrange
        let shell = NewProjectShell::new().expect("the shell can be set up");
        shell.files.link_folder("Shop/Shared", "Outside/Shared");
        let pairs = [("path", link)];

        // Act
        let outcome = if is_agent { shell.run_for(AGENT, ADD_EXISTING, &pairs) } else { shell.run(ADD_EXISTING, &pairs) };

        // Assert
        assert!(matches!(outcome, CommandOutcome::Started { .. }), "case: {is_agent} {link}, {}", failure(&outcome));
        if is_agent {
            assert_eq!(shell.last_addition("message"), json!("This did not run. The file is outside the folders AI agents may use."), "case: {link}");
            assert_eq!((shell.last_addition("result"), shell.solution_text()), (json!("failed"), SOLUTION.to_owned()), "case: {link}");
        } else {
            assert_eq!(shell.last_addition("result"), succeeded(), "{}", shell.status());
        }
    }
}

/// Covers NEWPROJ-068: only a person can answer the picker.
#[test]
fn add_existing_project_when_an_agent_gives_no_path_should_fail_and_open_no_picker() {
    // Arrange
    let shell = NewProjectShell::new().expect("the shell can be set up");

    // Act
    let outcome = shell.run_for(AGENT, ADD_EXISTING, &[]);

    // Assert
    assert!(failure(&outcome).contains("path"), "{}", failure(&outcome));
    assert_eq!(shell.open_picker_count(), 0);
}

/// Covers NEWPROJ-064: a refusal opens the picker again for a person only.
#[test]
fn add_existing_project_when_an_agent_is_refused_should_open_no_picker() {
    // Arrange
    let shell = NewProjectShell::new().expect("the shell can be set up");

    // Act
    shell.run_for(AGENT, ADD_EXISTING, &[("path", "App/App.csproj")]);

    // Assert
    assert_eq!((shell.last_addition("result"), shell.open_picker_count()), (json!("failed"), 0));
}

/// Covers NEWPROJ-056 and GITBASE-098: an agent that answers the question of a person goes on with its own rights, so it cannot let a project from outside its
/// folders be added. The question stays for the person.
#[test]
fn answer_question_when_an_agent_may_not_use_the_project_should_refuse_the_answer() {
    for (project, is_allowed) in [("Outside/Shared/Shared.csproj", false), ("Shop/Library/Library.csproj", true)] {
        // Arrange
        let shell = NewProjectShell::new().expect("the shell can be set up");
        let save_count = shell.change_solution_file(Ok(SOLUTION));
        shell.run(ADD_EXISTING, &[("path", &shell.files.path(project).to_string_lossy())]);

        // Act
        let outcome = shell.answer(AGENT, "save");

        // Assert
        assert_eq!(failure(&outcome).is_empty(), is_allowed, "case: {project}, {}", failure(&outcome));
        assert_eq!((shell.question().is_none(), *save_count.borrow() == 1), (is_allowed, is_allowed), "case: {project}");
        assert_eq!(shell.solution_text() == WITH_LIBRARY, is_allowed, "case: {project}");
    }
}

/// Covers NEWPROJ-056 for a link that only the disk knows: the answer of the agent is taken, but nothing is added with the agent's rights.
#[test]
fn answer_question_when_the_project_lies_outside_on_the_disk_should_add_nothing() {
    // Arrange
    let shell = NewProjectShell::new().expect("the shell can be set up");
    shell.files.link_folder("Shop/Shared", "Outside/Shared");
    shell.change_solution_file(Ok(SOLUTION));
    shell.run(ADD_EXISTING, &[("path", "Shared/Shared.csproj")]);

    // Act
    shell.answer(AGENT, "save");

    // Assert
    assert_eq!((shell.last_addition("result"), shell.solution_text()), (json!("failed"), SOLUTION.to_owned()));
}
