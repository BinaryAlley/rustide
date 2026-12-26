//! Integration tests for what becomes of an addition when the solution goes while it is made (specs/shell/new-project.md, NEWPROJ-066 and NEWPROJ-075).

use std::fs;

use rustide_user_interface::{SolutionBuilds, SolutionService};
use rustide_workspace::{SolutionLoad, fixtures::SolutionOnDisk};
use serde_json::json;

use crate::new_project_shell::{ADD_EXISTING, NewProjectShell, SOLUTION, WITH_LIBRARY, failure};

/// The path of the project that the tests add from the folder of the solution. The other solution has such a file as well, which it does not name.
const LIBRARY: &str = "Library/Library.csproj";

/// How the solution goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Going {
    /// It is closed.
    Closed,
    /// Another one is opened.
    Replaced,
    /// It is closed and opened again.
    Reopened,
}

impl Going {
    /// Every way.
    const ALL: [Self; 3] = [Self::Closed, Self::Replaced, Self::Reopened];

    /// Lets the solution of `shell` go this way. `other` is the other solution.
    fn happen(self, shell: &NewProjectShell, other: &SolutionOnDisk) {
        shell.context.update(|app| {
            shell.solution.update(app, |service, context| match self {
                Self::Closed => service.close(context),
                Self::Replaced => service.open_load(other.load(), context),
                Self::Reopened => {
                    service.close(context);
                    service.open_load(load_again(&shell.files), context);
                }
            });
        });
    }
}

/// Creates another solution, with the project `Other` and, beside it, a file at [`LIBRARY`].
fn other_solution() -> SolutionOnDisk {
    let mut other = SolutionOnDisk::new();
    other.add_project("Other", &[]);
    other.write("Shop/Library/Library.csproj", "<Project />");
    other
}

/// Returns a load of the solution `files`, whose file stays as it is.
fn load_again(files: &SolutionOnDisk) -> SolutionLoad {
    let text = text_of(files);
    let load = files.load();
    files.write("Shop/Shop.slnx", text);
    load
}

/// Returns the text of the solution file of `files`.
fn text_of(files: &SolutionOnDisk) -> String {
    fs::read_to_string(files.solution_path()).unwrap_or_default()
}

/// Covers NEWPROJ-075: at each moment of an addition, whoever makes it, the solution goes. Its file is whole, the addition has ended, and the solution that is
/// open then has nothing of it and can be worked with.
#[test]
fn add_existing_project_when_the_solution_goes_at_any_moment_should_not_touch_the_next_one() {
    for (is_an_agents, going) in [true, false].into_iter().flat_map(|is_an_agents| Going::ALL.map(|going| (is_an_agents, going))) {
        let (mut has_ended_before, mut steps) = (false, 0);
        while !has_ended_before {
            // Arrange
            let case = format!("an agent's: {is_an_agents}, {going:?}, after {steps} steps");
            let shell = NewProjectShell::new().expect("the shell can be set up");
            let other = other_solution();
            shell.start_adding(is_an_agents, LIBRARY);
            has_ended_before = !shell.take_steps(steps);

            // Act
            going.happen(&shell, &other);
            let other_before = text_of(&other);
            shell.context.run_until_parked();

            // Assert
            let text = shell.solution_text();
            assert!(text == SOLUTION || text == WITH_LIBRARY, "{case}: {text}");
            assert!([json!("succeeded"), json!("failed"), json!("cancelled")].contains(&shell.last_addition("result")), "{case}: {}", shell.status());
            assert_eq!(text_of(&other), other_before, "{case}");
            assert_eq!(shell.context.read(SolutionBuilds::held_for), None, "{case}: builds can start");
            assert_eq!(shell.can_add(), going != Going::Closed, "{case}: projects can be added to what is open");
            if going == Going::Replaced {
                assert_eq!(shell.projects(), ["Other"], "{case}");
                shell.run(ADD_EXISTING, &[("path", LIBRARY)]);
                assert_eq!(shell.projects(), ["Other", "Library"], "{case}: {}", shell.status());
                assert!(text_of(&other).contains("Library.csproj") && shell.solution_text() == text, "{case}");
            }
            steps += 1;
        }
        assert!(steps > 1, "the addition takes more than one step");
    }
}

/// Covers NEWPROJ-066 and NEWPROJ-075: the solution goes while the question is open, whoever has begun the addition. An answer after that adds nothing, neither
/// to the file of the solution that was open nor to the one that is.
#[test]
fn answer_question_when_the_solution_went_meanwhile_should_write_nothing() {
    let mut problems = Vec::new();
    for (is_an_agents, going) in [true, false].into_iter().flat_map(|is_an_agents| Going::ALL.map(|going| (is_an_agents, going))) {
        // Arrange
        let case = format!("an agent's: {is_an_agents}, {going:?}");
        let shell = NewProjectShell::new().expect("the shell can be set up");
        let other = other_solution();
        shell.change_solution_file(Ok(SOLUTION));
        shell.start_adding(is_an_agents, LIBRARY);
        shell.context.run_until_parked();
        let is_asked = shell.question().is_some();
        going.happen(&shell, &other);
        shell.context.run_until_parked();
        let other_before = text_of(&other);

        // Act
        shell.give_answer(false, "save");

        // Assert
        assert!(is_asked, "{case}");
        let is_untouched = shell.solution_text() == SOLUTION && text_of(&other) == other_before;
        let is_over = shell.last_addition("result") == json!("cancelled") && shell.question().is_none() && shell.can_add() == (going != Going::Closed);
        if !is_untouched || !is_over {
            let (state, question) = (shell.last_addition("result"), shell.question());
            problems.push(format!("{case}: untouched: {is_untouched}, {state}, question: {question:?}, can add: {}: {}", shell.can_add(), shell.status()));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Covers NEWPROJ-066 and MCPOPTIONS-062: without an open solution an agent is told that, and nothing of the files that it names.
#[test]
fn add_existing_project_when_the_solution_was_closed_should_give_an_agent_the_same_reason_for_every_path() {
    // Arrange
    let shell = NewProjectShell::new().expect("the shell can be set up");
    shell.context.update(|app| shell.solution.update(app, SolutionService::close));
    let named = [LIBRARY.to_owned(), shell.files.path("Shop/Gone.csproj").to_string_lossy().into_owned()];

    // Act
    let reasons = named.map(|path| failure(&shell.run_as_an_agent(ADD_EXISTING, &[("path", &path)])).to_owned());

    // Assert
    assert!(!reasons[0].is_empty() && reasons[0] == reasons[1], "{reasons:?}");
    assert_eq!(shell.solution_text(), SOLUTION);
}
