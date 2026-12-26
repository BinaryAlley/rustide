//! Integration tests for the limits of an agent that adds an existing project (specs/shell/new-project.md, NEWPROJ-071 and NEWPROJ-072): where the project and
//! the solution file lie, however they are named and whatever changes meanwhile, and whose addition it is when somebody else answers its question.

use std::fs;

use rustide_commands::CommandOutcome;
use rustide_user_interface::{Evaluations, OPEN_SOLUTIONS, StatusMessage};
use rustide_workspace::{EvaluationCause, EvaluationWork, ProjectState};
use serde_json::json;

use crate::new_project_shell::{ADD_EXISTING, NewProjectShell, OUTSIDE, SOLUTION, WITH_LIBRARY, failure, succeeded};

/// The path of the project that the tests add from the folder of the solution.
const LIBRARY: &str = "Library/Library.csproj";

/// What an agent is told when MCP was switched off before its addition could go on (MCPOPTIONS-043).
const MCP_IS_OFF: &str = "This did not run. MCP was switched off meanwhile.";

/// The beginning of what the status bar says while Rustide waits for a person (MCPOPTIONS-065).
const WAITING: &str = "Rustide has not read the projects again, because an AI agent changed files";

/// Returns what is in the folder `Outside`, beside the project `Shared` that is there anyway: a file that is no project, a project with the name of one of the
/// solution, and a folder with the name of a project.
fn fill_the_folder_outside(shell: &NewProjectShell) {
    shell.files.write("Outside/Shared/notes.txt", "");
    shell.files.write("Outside/Shared/App.csproj", "<Project />");
    shell.files.write("Outside/Shared/Folder.csproj/notes.txt", "");
}

/// Returns whether an agent has written something that keeps Rustide from evaluating by itself (MCPOPTIONS-061).
fn is_written_by_an_agent(shell: &NewProjectShell) -> bool {
    shell.context.update(|app| Evaluations::gate(app).decide(EvaluationCause::Rustide, EvaluationWork::Build).is_err())
}

/// Returns whether the open solution has the project `Library`, which is not read, and nobody is reading it.
fn is_library_waiting(shell: &NewProjectShell) -> bool {
    let path = shell.files.path("Shop/Library/Library.csproj");
    shell.context.read(|app| {
        let service = shell.solution.read(app);
        let is_loading = service.session().is_some_and(|session| matches!(session.project_state(&path), Some(ProjectState::Loading)));
        is_loading && !service.is_reading_projects()
    })
}

/// Covers NEWPROJ-071 and MCPOPTIONS-062: whatever is outside, whether the solution has it already, however it is spelled and whichever solution folder is
/// named, the command is refused with one sentence, and nothing remembers that it was tried.
#[test]
fn add_existing_project_when_an_agent_names_what_is_outside_should_always_say_the_same() {
    // Arrange
    let shell = NewProjectShell::new().expect("the shell can be set up");
    fill_the_folder_outside(&shell);
    let full = |relative: &str| shell.files.path(relative).to_string_lossy().into_owned();
    shell.run(ADD_EXISTING, &[("path", &full("Outside/Shared/Shared.csproj"))]);
    let before = (shell.solution_text(), shell.last_addition("number"));
    let mut paths = vec![
        full("Outside/Shared/Shared.csproj"),
        full("Outside/Shared/Gone.csproj"),
        full("Outside/Shared/App.csproj"),
        full("Outside/Shared/Folder.csproj"),
        full("Outside/Shared/notes.txt"),
        full("Outside/Shared"),
        full("Nowhere/Gone.csproj"),
        "../Outside/Shared/Shared.csproj".to_owned(),
        "Library/../../Outside/Shared/Shared.csproj".to_owned(),
        "../Shop2/App.csproj".to_owned(),
        // A computer that is not there: its name decides, and nobody asks it.
        "//rustide-test.invalid/share/App.csproj".to_owned(),
    ];
    if shell.files.path("OUTSIDE").exists() {
        paths.push(full("Outside/Shared/Shared.csproj").to_uppercase().replace(".CSPROJ", ".csproj"));
    }
    if cfg!(windows) {
        paths.push(r"..\Outside\Shared\Shared.csproj".to_owned());
        paths.push(format!(r"\\?\{}", full("Outside/Shared/Shared.csproj")));
    }
    let mut problems = Vec::new();

    for path in &paths {
        for folder in ["", "Tools", "Gone"] {
            // Act
            let outcome = shell.run_as_an_agent(ADD_EXISTING, &[("path", path), ("folder", folder)]);

            // Assert
            if failure(&outcome) != OUTSIDE || (shell.solution_text(), shell.last_addition("number")) != before {
                problems.push(format!("case: {path} in {folder:?}: {outcome:?}: {}", shell.state("new-project.additions")));
            }
        }
    }
    assert!(before.0.contains("Shared.csproj"), "the solution has the project outside already");
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Covers NEWPROJ-071 and MCPOPTIONS-062: a link in the solution's folder leads out. The disk alone knows it, so the addition fails, with the same sentence
/// whether there is a project, a folder or nothing, and also when the solution has that project already under its own path.
#[test]
fn add_existing_project_when_a_link_leads_an_agent_outside_should_always_say_the_same() {
    let mut problems = Vec::new();
    for is_in_the_solution in [false, true] {
        for name in ["Shared.csproj", "Gone.csproj", "Folder.csproj"] {
            // Arrange
            let shell = NewProjectShell::new().expect("the shell can be set up");
            fill_the_folder_outside(&shell);
            shell.files.link_folder("Shop/Linked", "Outside/Shared");
            if is_in_the_solution {
                shell.run(ADD_EXISTING, &[("path", &shell.files.path("Outside/Shared/Shared.csproj").to_string_lossy())]);
            }
            let before = shell.solution_text();

            // Act
            let outcome = shell.run_as_an_agent(ADD_EXISTING, &[("path", &format!("Linked/{name}"))]);

            // Assert
            assert_eq!(before.contains("Shared.csproj"), is_in_the_solution, "case: {name}");
            assert_eq!(shell.solution_text(), before, "case: {name}, in the solution: {is_in_the_solution}");
            let told = shell.last_addition("message");
            if (shell.last_addition("result"), &told) != (json!("failed"), &json!(OUTSIDE)) {
                problems.push(format!("case: {name}, in the solution: {is_in_the_solution}: {outcome:?} {told}"));
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Covers NEWPROJ-071 and NEWPROJ-064: a path with `..` or in another letter case that comes back into the solution's folder is inside, and leads to the same
/// project, which is added once.
#[test]
fn add_existing_project_when_an_agent_spells_a_path_inside_differently_should_add_it_once() {
    // Arrange
    let mut spellings =
        vec!["Library/../Library/Library.csproj".to_owned(), "../Shop/Library/Library.csproj".to_owned(), "./Library/Library.csproj".to_owned()];
    if cfg!(windows) {
        spellings.push(r"App\..\Library\Library.csproj".to_owned());
    }
    let ignores_letter_case = NewProjectShell::new().is_ok_and(|shell| shell.files.path("SHOP").exists());

    for spelling in spellings {
        let shell = NewProjectShell::new().expect("the shell can be set up");

        // Act
        shell.run_as_an_agent(ADD_EXISTING, &[("path", &spelling)]);
        let (text, result) = (shell.solution_text(), shell.last_addition("result"));
        shell.run_as_an_agent(ADD_EXISTING, &[("path", LIBRARY)]);
        let again = shell.last_addition("message").to_string();
        if ignores_letter_case {
            shell.run_as_an_agent(ADD_EXISTING, &[("path", "LIBRARY/library.csproj")]);
        }

        // Assert
        assert_eq!((text.as_str(), result), (WITH_LIBRARY, succeeded()), "case: {spelling}, {}", shell.status());
        assert!(again.contains("in the solution already"), "case: {spelling}, {again}");
        assert_eq!((shell.last_addition("result"), shell.solution_text().as_str()), (json!("failed"), WITH_LIBRARY), "case: {spelling}");
    }
}

/// Covers NEWPROJ-071 and FILEOP-212: the solution file is itself a link that leads out of the agent's folders, so an agent adds nothing to it, by the command
/// or by answering a person's question. Where this account may make no links to files, there is nothing to test.
#[test]
fn add_existing_project_when_the_solution_file_is_a_link_that_leads_outside_should_refuse_an_agent() {
    for is_answer in [false, true] {
        // Arrange
        let shell = NewProjectShell::new().expect("the shell can be set up");
        let elsewhere = shell.files.write("Outside/Real.slnx", SOLUTION);
        fs::remove_file(shell.files.solution_path()).expect("the file can be removed");
        if !shell.files.link_file("Shop/Shop.slnx", "Outside/Real.slnx") {
            return;
        }
        if is_answer {
            shell.change_solution_file(Ok(SOLUTION));
            shell.run(ADD_EXISTING, &[("path", LIBRARY)]);
        }

        // Act
        let outcome = if is_answer { shell.give_answer(true, "save") } else { shell.run_as_an_agent(ADD_EXISTING, &[("path", LIBRARY)]) };

        // Assert
        let told = format!("{outcome:?} {}", shell.last_addition("message"));
        assert!(told.contains(OUTSIDE), "case: an answer: {is_answer}, {told}");
        assert_eq!(fs::read_to_string(&elsewhere).unwrap_or_default(), SOLUTION, "case: an answer: {is_answer}");
        assert_ne!(shell.last_addition("result"), succeeded(), "case: an answer: {is_answer}");
    }
}

/// Covers NEWPROJ-071 and NEWPROJ-072: while the question is open, the folder of the project is replaced by a link that leads out. Where an agent has begun or
/// has answered, nothing is added; a person alone may add what is there now.
#[test]
fn answer_question_when_a_link_was_put_in_the_way_meanwhile_should_add_nothing_for_an_agent() {
    let mut problems = Vec::new();
    for (is_begun_by_an_agent, is_answered_by_an_agent) in [(true, true), (true, false), (false, true), (false, false)] {
        // Arrange
        let shell = NewProjectShell::new().expect("the shell can be set up");
        shell.files.write("Outside/Elsewhere/Library.csproj", "<Project />");
        shell.change_solution_file(Ok(SOLUTION));
        shell.start_adding(is_begun_by_an_agent, LIBRARY);
        shell.context.run_until_parked();
        let is_asked = shell.question().is_some();
        fs::remove_dir_all(shell.files.path("Shop/Library")).expect("the folder can be removed");
        shell.files.link_folder("Shop/Library", "Outside/Elsewhere");

        // Act
        shell.give_answer(is_answered_by_an_agent, "save");

        // Assert
        let case = format!("begun by an agent: {is_begun_by_an_agent}, answered by one: {is_answered_by_an_agent}");
        assert!(is_asked, "{case}");
        let is_added = shell.solution_text().contains("Library.csproj");
        let is_a_persons = !is_begun_by_an_agent && !is_answered_by_an_agent;
        if is_added != is_a_persons || (!is_a_persons && shell.last_addition("message") != json!(OUTSIDE)) {
            problems.push(format!("{case}: added: {is_added}: {}", shell.state("new-project.additions")));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Covers NEWPROJ-071: at each moment before the solution file is written, the folder of the project is replaced by a link that leads out.
#[test]
fn add_existing_project_when_a_link_is_put_in_the_way_at_any_moment_should_not_write_after_it() {
    let mut problems = Vec::new();
    let (mut has_ended_before, mut steps) = (false, 0);
    while !has_ended_before {
        // Arrange
        let shell = NewProjectShell::new().expect("the shell can be set up");
        shell.files.write("Outside/Elsewhere/Library.csproj", "<Project />");
        shell.start_adding(true, LIBRARY);
        has_ended_before = !shell.take_steps(steps);
        let is_written_before = shell.solution_text() == WITH_LIBRARY;

        // Act
        fs::remove_dir_all(shell.files.path("Shop/Library")).expect("the folder can be removed");
        shell.files.link_folder("Shop/Library", "Outside/Elsewhere");
        shell.context.run_until_parked();

        // Assert
        let expected = if is_written_before { (WITH_LIBRARY.to_owned(), succeeded()) } else { (SOLUTION.to_owned(), json!("failed")) };
        if (shell.solution_text(), shell.last_addition("result")) != expected {
            problems.push(format!("after {steps} steps, written before: {is_written_before}: {}", shell.state("new-project.additions")));
        }
        steps += 1;
    }
    assert!(steps > 1, "the addition takes more than one step");
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Covers NEWPROJ-069, MCPOPTIONS-041, MCPOPTIONS-043 and MCPOPTIONS-066: Open Solutions, or MCP itself, is switched off at each moment of an agent's addition.
/// Before the solution file is written nothing happens any more, and the addition says what is off. After it the project is there, and is not read.
#[test]
fn add_existing_project_when_the_agent_loses_the_right_at_any_moment_should_stop_there() {
    let mut problems = Vec::new();
    for is_mcp in [false, true] {
        let (mut has_ended_before, mut steps) = (false, 0);
        while !has_ended_before {
            // Arrange
            let shell = NewProjectShell::new().expect("the shell can be set up");
            let _host = shell.give_language_host();
            shell.start_adding(true, LIBRARY);
            has_ended_before = !shell.take_steps(steps);
            let is_written_before = shell.solution_text() == WITH_LIBRARY;
            let is_read_before = shell.projects().len() == 2 && !is_library_waiting(&shell);

            // Act
            shell.switch_off(is_mcp);
            shell.context.run_until_parked();

            // Assert
            let message = shell.last_addition("message").to_string();
            let is_right = if is_written_before {
                let is_kept_waiting = is_library_waiting(&shell) && shell.status().starts_with(WAITING);
                shell.last_addition("result") == succeeded() && shell.projects() == ["App", "Library"] && (is_read_before || is_kept_waiting)
            } else {
                let reason = if is_mcp { MCP_IS_OFF } else { OPEN_SOLUTIONS.name };
                shell.last_addition("result") == json!("failed") && message.contains(reason) && shell.solution_text() == SOLUTION && shell.projects() == ["App"]
            };
            if !is_right {
                let state = shell.state("new-project.additions");
                let is_waiting = is_library_waiting(&shell);
                problems.push(format!(
                    "MCP: {is_mcp}, after {steps} steps, written before: {is_written_before}, waiting: {is_waiting}: {:?}: {state}",
                    shell.status()
                ));
            }
            steps += 1;
        }
        assert!(steps > 1, "the addition takes more than one step");
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Covers NEWPROJ-072 and QUESTION-062: a person adds a project and is asked. An agent without Open Solutions cannot let it go on; the question stays with
/// everything as it was. It can cancel.
#[test]
fn answer_question_when_an_agent_may_not_open_solutions_should_refuse_save_and_take_cancel() {
    // Arrange
    let shell = NewProjectShell::new().expect("the shell can be set up");
    let save_count = shell.change_solution_file(Ok(SOLUTION));
    shell.run(ADD_EXISTING, &[("path", LIBRARY)]);
    let question = shell.question();
    shell.switch_off(false);

    // Act
    let refused = shell.give_answer(true, "save");
    let after_the_refusal = (shell.question(), *save_count.borrow(), shell.solution_text());
    let cancelled = shell.give_answer(true, "cancel");

    // Assert
    assert!(question.is_some(), "the person is asked");
    assert!(failure(&refused).contains(OPEN_SOLUTIONS.name), "{refused:?}");
    assert_eq!(after_the_refusal, (question, 0, SOLUTION.to_owned()), "the question stays, and nothing is saved");
    assert_eq!(failure(&cancelled), "");
    assert_eq!((shell.question(), shell.last_addition("result"), shell.solution_text()), (None, json!("cancelled"), SOLUTION.to_owned()));
}

/// Covers NEWPROJ-072 and MCPOPTIONS-041: an agent has begun, then Open Solutions or MCP is switched off, and a person says Save and Continue. The person was
/// not told which project it is, so it is not added, and the unsaved edits stay unsaved.
#[test]
fn answer_question_when_a_person_answers_for_an_agent_that_lost_the_right_should_save_and_add_nothing() {
    let mut problems = Vec::new();
    for is_mcp in [false, true] {
        // Arrange
        let shell = NewProjectShell::new().expect("the shell can be set up");
        let save_count = shell.change_solution_file(Ok(SOLUTION));
        shell.run_as_an_agent(ADD_EXISTING, &[("path", LIBRARY)]);
        let is_asked = shell.question().is_some();
        shell.switch_off(is_mcp);

        // Act
        shell.give_answer(false, "save");

        // Assert
        assert!(is_asked, "case: MCP: {is_mcp}");
        let message = shell.last_addition("message").to_string();
        let reason = if is_mcp { MCP_IS_OFF } else { OPEN_SOLUTIONS.name };
        let is_stopped = shell.last_addition("result") == json!("failed") && message.contains(reason);
        if !is_stopped || shell.solution_text() != SOLUTION || *save_count.borrow() != 0 {
            problems.push(format!("MCP: {is_mcp}: saved {} times: {}", save_count.borrow(), shell.state("new-project.additions")));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Covers NEWPROJ-069, NEWPROJ-072 and MCPOPTIONS-061: the solution file counts as written by an agent when an agent has chosen the project or has answered,
/// and only then.
#[test]
fn answer_question_when_an_agent_has_begun_or_answered_should_count_the_solution_file_as_written_by_it() {
    let mut problems = Vec::new();
    for (is_begun_by_an_agent, is_answered_by_an_agent) in [(true, true), (true, false), (false, true), (false, false)] {
        // Arrange
        let shell = NewProjectShell::new().expect("the shell can be set up");
        shell.change_solution_file(Ok(SOLUTION));
        shell.start_adding(is_begun_by_an_agent, LIBRARY);
        shell.context.run_until_parked();

        // Act
        let outcome = shell.give_answer(is_answered_by_an_agent, "save");

        // Assert
        let case = format!("begun by an agent: {is_begun_by_an_agent}, answered by one: {is_answered_by_an_agent}");
        assert_eq!((failure(&outcome), shell.solution_text().as_str()), ("", WITH_LIBRARY), "{case}: {}", shell.status());
        if is_written_by_an_agent(&shell) != (is_begun_by_an_agent || is_answered_by_an_agent) {
            problems.push(format!("{case}: counts as an agent's: {}", is_written_by_an_agent(&shell)));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Covers NEWPROJ-074: a person who adds a project has the solution loaded, which ends the waiting after an agent's addition.
#[test]
fn add_existing_project_when_a_person_adds_one_after_an_agent_should_end_the_waiting() {
    // Arrange
    let shell = NewProjectShell::new().expect("the shell can be set up");
    let _host = shell.give_language_host();
    shell.start_adding(true, LIBRARY);
    let mut steps = 0;
    while shell.solution_text() == SOLUTION && shell.take_steps(1) {
        steps += 1;
    }
    shell.switch_off(false);
    shell.context.run_until_parked();
    let before = (is_written_by_an_agent(&shell), is_library_waiting(&shell));

    // Act
    let shared = shell.files.path("Outside/Shared/Shared.csproj");
    let outcome = shell.run(ADD_EXISTING, &[("path", &shared.to_string_lossy())]);

    // Assert
    assert_eq!(before, (true, true), "after {steps} steps the agent's project waits: {}", shell.context.read(StatusMessage::text));
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!(shell.last_addition("result"), succeeded(), "{}", shell.status());
    assert_eq!((is_written_by_an_agent(&shell), is_library_waiting(&shell)), (false, false), "everything is read: {}", shell.status());
}
