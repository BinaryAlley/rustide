//! Tests for which files an agent reaches with Go to Source Code from a type of a snapshot (specs/debugger/memory-profiler.md, MEMPROF-052, MEMPROF-143 and
//! MEMPROF-149; MCPOPTIONS-054; MCPOPTIONS-059), written from the specification by a session that knows no implementation.

use rustide_commands::CommandOutcome;
use rustide_process_diagnostics::fixtures::FakeHeapStep;
use rustide_user_interface::READ_PROGRAM_OUTPUT;
use rustide_workspace::fixtures::SolutionOnDisk;

use crate::profiler_shell::{ProfilerShell, profiling};

/// The declaration of the type of the elements of the array in the small heap.
const DECLARATION: &str = "namespace Shop;\n\nclass Order {\n}\n";

/// A file without that declaration.
const NO_DECLARATION: &str = "namespace Shop;\n\nclass Pier {\n}\n";

/// The places that are closed to an agent: outside its folders by the path, by a way out of the solution's folder and through a link, and in the folders of the
/// solution that no agent may use, once through a link.
const CLOSED_PLACES: [&str; 6] =
    ["Elsewhere/Zebra.cs", "Shop/../Elsewhere/Zebra.cs", "Shop/way-out/Zebra.cs", "Shop/.git/Zebra.cs", "Shop/.rt/Zebra.cs", "Shop/way-in/Zebra.cs"];

/// Returns the shell with an open snapshot of the small heap, and with a solution that has the files `names`, given below the folder of the solution's folder.
/// The files that `CLOSED_PLACES` lead to declare the type.
fn with_files(names: &[&str]) -> (ProfilerShell, SolutionOnDisk) {
    let mut solution = SolutionOnDisk::new();
    solution.add_project("Shop", names);
    for closed in ["Elsewhere/Zebra.cs", "Shop/.git/Zebra.cs", "Shop/.rt/Zebra.cs"] {
        solution.write(closed, DECLARATION);
    }
    solution.write("Shop/Pier.cs", NO_DECLARATION);
    solution.write("Shop/Orders.cs", DECLARATION);
    solution.link_folder("Shop/way-out", "Elsewhere");
    solution.link_folder("Shop/way-in", "Shop/.git");
    let shell = profiling(&FakeHeapStep::small_heap());
    shell.run("memory-profiler.take-snapshot", &[]);
    shell.settle();
    shell.open_snapshot(0);
    shell.open_solution(&solution);
    (shell, solution)
}

/// Returns the text of the status bar as an agent reads it for whom exactly `permissions` are on.
fn status(shell: &ProfilerShell, permissions: &[&'static str]) -> String {
    shell.state_for_an_agent(permissions, "shell.status-bar").to_string()
}

/// Lets an agent that may read go to the declaration of the type, and waits until a document has opened or the status bar says something else than before.
/// Returns the outcome, the titles of the documents and what the status bar says.
fn go(shell: &ProfilerShell) -> (CommandOutcome, Vec<String>, String) {
    let reading = [READ_PROGRAM_OUTPUT.name];
    let (titles, before) = (shell.titles(), status(shell, &reading));
    let outcome = shell.run_as_an_agent(&reading, "memory-profiler.go-to-source", &[("row", "type-2")]);
    if outcome == CommandOutcome::Completed {
        shell.wait_until(|waiting| waiting.titles() != titles || status(waiting, &reading) != before);
    }
    (outcome, shell.titles(), status(shell, &reading))
}

/// Covers MEMPROF-149 and MEMPROF-052: a declaration in the solution's folder opens for an agent with Read Program Output alone.
#[test]
fn go_to_source_when_the_file_is_in_the_folder_of_the_solution_should_open_it_for_an_agent() {
    // Arrange
    let (shell, _solution) = with_files(&["Shop/Pier.cs", "Shop/Orders.cs"]);

    // Act
    let (outcome, titles, _) = go(&shell);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(titles.iter().any(|title| title == "Orders.cs"), "{titles:?}");
}

/// Covers MEMPROF-149 with MCPOPTIONS-054 and MCPOPTIONS-059: the only declaration lies where the agent may not look. It is told the same as when there is
/// none, and no document opens.
#[test]
fn go_to_source_when_the_file_is_closed_to_the_agent_should_answer_as_if_there_were_no_declaration() {
    // Arrange
    let (without, _solution) = with_files(&["Shop/Pier.cs"]);
    let expected = go(&without);
    let mut wrong = Vec::new();

    for place in CLOSED_PLACES {
        let (shell, _files) = with_files(&["Shop/Pier.cs", place]);

        // Act
        let told = go(&shell);

        // Assert
        if told != expected {
            wrong.push(format!("{place}: {told:?}"));
        }
    }
    assert_eq!(expected.0, CommandOutcome::Completed);
    assert!(wrong.is_empty(), "expected {expected:?}, but:\n{}", wrong.join("\n"));
}

/// Covers MEMPROF-149: of a type with a declaration in the solution's folder and others where the agent may not look, the one opens, and the status bar does
/// not say that there are more.
#[test]
fn go_to_source_when_other_declarations_are_closed_to_the_agent_should_not_count_them() {
    // Arrange
    let (alone, _solution) = with_files(&["Shop/Orders.cs"]);
    let (shell, _files) = with_files(&["Elsewhere/Zebra.cs", "Shop/.git/Zebra.cs", "Shop/Orders.cs", "Shop/way-out/Zebra.cs"]);

    // Act
    let (expected, told) = (go(&alone), go(&shell));

    // Assert
    assert_eq!(told, expected);
}

/// Covers MEMPROF-149: a person goes to a declaration wherever it lies.
#[test]
fn go_to_source_when_a_person_asks_should_open_a_file_outside_too() {
    // Arrange
    let (shell, _solution) = with_files(&["Elsewhere/Zebra.cs"]);

    // Act
    shell.run("memory-profiler.go-to-source", &[("row", "type-2")]);
    shell.wait_until(|waiting| waiting.titles().len() > 1);

    // Assert
    assert!(shell.titles().iter().any(|title| title == "Zebra.cs"), "{:?}", shell.titles());
}

/// Covers MEMPROF-143 with MEMPROF-052: the person looks for a type that the solution does not declare, and the status bar names it. An agent without Read
/// Program Output is not told the name, also with every other permission.
#[test]
fn status_bar_when_a_person_looked_for_a_type_should_withhold_its_name_from_an_agent() {
    // Arrange
    let (shell, _solution) = with_files(&["Shop/Pier.cs"]);
    let others = shell.all_but(&[READ_PROGRAM_OUTPUT.name]);

    // Act
    shell.run("memory-profiler.go-to-source", &[("row", "type-2")]);
    shell.wait_until(|waiting| waiting.whole_state("shell.status-bar").to_string().contains("Shop.Order"));

    // Assert
    let told = [status(&shell, &[]), status(&shell, &others)];
    assert!(told.iter().all(|text| !text.contains("Order")), "{told:?}");
    assert!(status(&shell, &[READ_PROGRAM_OUTPUT.name]).contains("Shop.Order"));
}
