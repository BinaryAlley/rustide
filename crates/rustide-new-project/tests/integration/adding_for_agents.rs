//! Integration tests for what AI agents may add (NEWPROJ-056, NEWPROJ-068, AGENTS.md rule 63). The permission is checked where all are, before the command
//! runs.

use std::fs;

use rustide_commands::{AgentAccess, AgentConnectionId, CommandId, CommandOrigin, CommandOutcome, PermissionNeed};
use rustide_user_interface::{
    AgentFolders, CommandDispatcher, Evaluations, FolderPlace, OPEN_SOLUTIONS, SolutionService, SolutionState,
    fixtures::{switch_agent_permissions_off, switch_mcp},
};
use rustide_workspace::{EvaluationCause, EvaluationGate, EvaluationWork};
use serde_json::{Value, json};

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

/// Covers MCPOPTIONS-061 and NEWPROJ-069: a solution file that an agent has added a project to counts as written by an agent, so Rustide evaluates nothing by
/// itself any more until a person goes on. What a person adds does not count.
#[test]
fn add_existing_project_when_an_agent_adds_it_should_count_the_solution_file_as_written_by_an_agent() {
    for is_agent in [true, false] {
        // Arrange
        let shell = NewProjectShell::new().expect("the shell can be set up");
        let pairs = [("path", "Library/Library.csproj")];

        // Act
        if is_agent {
            shell.run_for(AGENT, ADD_EXISTING, &pairs)
        } else {
            shell.run(ADD_EXISTING, &pairs)
        };

        // Assert
        let decision = shell.context.update(|app| Evaluations::gate(app).decide(EvaluationCause::Rustide, EvaluationWork::Build).map(drop));
        assert_eq!(shell.solution_text(), WITH_LIBRARY, "case: {is_agent}");
        assert_eq!(decision.is_err(), is_agent, "case: {is_agent}");
    }
}

/// Covers MCPOPTIONS-041, MCPOPTIONS-043 and NEWPROJ-069: the permission and MCP itself are looked at again right before the solution file is written, whether
/// the agent has begun the addition or has answered the question of a person.
#[test]
fn add_existing_project_when_the_agent_loses_the_right_meanwhile_should_write_nothing() {
    for (is_answer, is_mcp) in [(false, false), (false, true), (true, false), (true, true)] {
        // Arrange
        let shell = NewProjectShell::new().expect("the shell can be set up");
        let pairs = [("path", "Library/Library.csproj")];
        if is_answer {
            shell.change_solution_file(Ok(SOLUTION));
            shell.run(ADD_EXISTING, &pairs);
            shell.start_answer(AGENT, "save");
        } else {
            shell.start_for(AGENT, ADD_EXISTING, &pairs);
        }

        // Act
        shell.context.update(|app| if is_mcp { switch_mcp(app, false) } else { switch_agent_permissions_off(app, &[OPEN_SOLUTIONS.name]) });
        shell.context.run_until_parked();

        // Assert
        let message = shell.last_addition("message").to_string();
        assert_eq!((shell.last_addition("result"), shell.solution_text()), (json!("failed"), SOLUTION.to_owned()), "case: {is_answer} {is_mcp}");
        assert_eq!((message.contains("MCP was switched off"), message.contains("Open Solutions")), (is_mcp, !is_mcp), "case: {is_answer} {message}");
    }
}

/// Covers NEWPROJ-073: while a person adds a project outside, and after they gave it up, an agent reads that and no name.
#[test]
fn additions_when_a_project_outside_is_added_or_given_up_should_tell_an_agent_so() {
    // Arrange
    let shell = NewProjectShell::new().expect("the shell can be set up");
    shell.change_solution_file(Ok(SOLUTION));
    let told = || {
        let state = shell.state_for_an_agent("new-project.additions");
        let message = state.pointer("/additions/0/message").and_then(Value::as_str).unwrap_or_default().to_owned();
        let status = shell.state_for_an_agent("shell.status-bar").to_string();
        assert!(status.contains(&message), "the status bar says the same: {status}, {message}");
        message
    };

    // Act
    shell.run(ADD_EXISTING, &[("path", &shell.files.path("Outside/Shared/Shared.csproj").to_string_lossy())]);
    let while_asked = told();
    shell.answer(CommandOrigin::User, "cancel");
    let afterwards = told();

    // Assert
    assert!(while_asked.contains("is being added") && !while_asked.contains("Shared"), "{while_asked}");
    assert_eq!(afterwards, "The project was not added.");
}

/// Covers NEWPROJ-073: what was tried in a solution that is closed by then is outside, also when the agent may use the folder of the project itself, because
/// the reason names the solution file.
#[test]
fn additions_when_the_solution_is_closed_should_not_name_its_file_to_an_agent() {
    // Arrange
    let shell = NewProjectShell::new().expect("the shell can be set up");
    let connection = AgentConnectionId::new(5);
    let folder = FolderPlace::new(shell.files.path("Shop/Library"));
    shell.context.update(|app| AgentFolders::give(app, connection, vec![folder]));
    fs::remove_file(shell.files.solution_path()).expect("the file can be removed");
    shell.run(ADD_EXISTING, &[("path", "Library/Library.csproj")]);
    let while_open = shell.state_for_an_agent("new-project.additions").to_string();

    // Act
    shell.context.update(|app| shell.solution.update(app, SolutionService::close));

    // Assert
    let told = shell.state_for_an_agent("new-project.additions").to_string();
    assert!(shell.last_addition("message").to_string().contains("Shop.slnx"), "a person reads it: {}", shell.last_addition("message"));
    assert!(while_open.contains("Shop.slnx"), "{while_open}");
    assert!(told.contains("The project could not be added.") && !told.contains("Shop"), "{told}");
}

/// Covers MCPOPTIONS-061 and MCPOPTIONS-067: the solution file says what is built, so an agent's change of it is noted on the disk before it is written, where
/// a later session finds it. When it cannot be noted, nothing is written. A person's change needs no note.
#[test]
fn add_existing_project_when_it_cannot_be_noted_should_write_nothing_for_an_agent() {
    for (is_agent, can_note) in [(true, false), (false, false), (true, true)] {
        // Arrange
        let shell = NewProjectShell::new().expect("the shell can be set up");
        let private = shell.files.path("Private");
        if !can_note {
            shell.files.write("Private", "a file where the folder should be");
        }
        shell.context.update(|app| SolutionState::start(app, Some(private.join("Rustide"))));
        let pairs = [("path", "Library/Library.csproj")];

        // Act
        if is_agent {
            shell.run_for(AGENT, ADD_EXISTING, &pairs);
        } else {
            shell.run(ADD_EXISTING, &pairs);
        }

        // Assert
        let later = EvaluationGate::default();
        later.keep_notes(Some(&private.join("Rustide")));
        let clearance = later.decide(EvaluationCause::Rustide, EvaluationWork::Load).expect("this session has seen no write");
        let later_waits = clearance.for_solution(&shell.files.solution_path()).still_holds().is_err();
        let is_added = !is_agent || can_note;
        let message = shell.last_addition("message").to_string();
        assert_eq!(shell.solution_text(), if is_added { WITH_LIBRARY } else { SOLUTION }, "agent: {is_agent}, can note: {can_note}: {message}");
        assert_eq!(message.contains("could not note"), !is_added, "agent: {is_agent}, can note: {can_note}: {message}");
        assert!(!can_note || later_waits, "a later session knows nothing of what the agent has written");
    }
}
