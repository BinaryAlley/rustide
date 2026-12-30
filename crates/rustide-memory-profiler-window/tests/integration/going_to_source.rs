//! Integration tests for going from a type of a snapshot to its declaration in the open solution.

use std::{fs, path::Path};

use rustide_commands::CommandOutcome;
use rustide_process_diagnostics::fixtures::FakeHeapStep;
use rustide_user_interface::StatusMessage;
use rustide_workspace::fixtures::SolutionOnDisk;

use crate::{
    allocations::{ask, ask_for_everything, recorded, row_of},
    profiler_shell::{ProfilerShell, profiling},
};

/// The declaration of the type `Order`, whose array is the largest object of the small heap, and of others.
const ORDERS: &str = "namespace Shop;\n\nclass PreOrder {\n}\n\nclass Order {\n}\n";

/// Returns the shell with an open snapshot of the small heap, and in the solution `files` with these contents.
fn with_solution(files: &[(&str, &str)]) -> (ProfilerShell, SolutionOnDisk) {
    let mut solution = SolutionOnDisk::new();
    let names: Vec<String> = files.iter().map(|(name, _)| format!("Shop/{name}")).collect();
    solution.add_project("Shop", &names.iter().map(String::as_str).collect::<Vec<_>>());
    for ((_, text), name) in files.iter().zip(&names) {
        solution.write(name, text);
    }
    let shell = with_open_snapshot();
    shell.open_solution(&solution);
    (shell, solution)
}

/// Returns the shell with an open snapshot of the small heap, without a solution.
fn with_open_snapshot() -> ProfilerShell {
    let shell = profiling(&FakeHeapStep::small_heap());
    shell.run("memory-profiler.take-snapshot", &[]);
    shell.settle();
    shell.open_snapshot(0);
    shell
}

/// Returns the name of the file in front and the number of the line with its caret, counted from zero.
fn front(shell: &ProfilerShell) -> Option<(String, usize)> {
    shell.context.read(|app| {
        let entry = shell.documents.read(app).active()?;
        let name = entry.path().file_name().and_then(|name| name.to_str()).unwrap_or_default().to_owned();
        Some((name, entry.selected_range(app)?.start.line.get()))
    })
}

/// Returns what the status bar says.
fn status(shell: &ProfilerShell) -> String {
    shell.context.read(|app| StatusMessage::text(app).to_string())
}

/// Covers MEMPROF-052: the type of the elements of the selected array is found in the file that declares it.
#[test]
fn run_when_the_solution_declares_the_type_should_open_its_declaration() {
    // Arrange
    let (shell, _solution) = with_solution(&[("Bank.cs", "namespace Bank;\nclass Order {\n}\n"), ("Orders.cs", ORDERS)]);
    shell.run("memory-profiler.select-row", &[("row", "type-2")]);

    // Act
    let outcome = shell.run("memory-profiler.go-to-source", &[]);
    shell.wait_until(|waiting| front(waiting).is_some());

    // Assert
    assert_eq!((outcome, front(&shell)), (CommandOutcome::Completed, Some(("Orders.cs".to_owned(), 5))));
}

/// Covers MEMPROF-052: the text of an open document counts, not that of its file.
#[test]
fn run_when_the_declaration_is_in_an_unsaved_document_should_find_it_there() {
    // Arrange
    let (shell, solution) = with_solution(&[("Orders.cs", "// The orders come later.\n")]);
    let path = solution.path("Shop/Orders.cs").to_string_lossy().into_owned();
    shell.run("file.open-file", &[("path", &path)]);
    shell.wait_until(|waiting| front(waiting).is_some());
    shell.run("editor.insert-text", &[("path", &path), ("text", ORDERS)]);

    // Act
    shell.run("memory-profiler.go-to-source", &[("row", "type-2")]);
    shell.wait_until(|waiting| front(waiting).is_some_and(|(_, line)| line == 5));

    // Assert
    assert_eq!(front(&shell), Some(("Orders.cs".to_owned(), 5)));
}

/// Covers MEMPROF-052: of several declarations, as a partial type has them, the first is opened and the status bar tells how many there are.
#[test]
fn run_when_the_type_has_several_declarations_should_open_the_first_and_say_so() {
    // Arrange
    let (shell, _solution) = with_solution(&[("Second.cs", ORDERS), ("First.cs", ORDERS)]);

    // Act
    shell.run("memory-profiler.go-to-source", &[("row", "type-2")]);
    shell.wait_until(|waiting| front(waiting).is_some());

    // Assert
    assert_eq!(front(&shell), Some(("First.cs".to_owned(), 5)));
    assert!(status(&shell).contains('2'), "{}", status(&shell));
}

/// Covers MEMPROF-052: a type that the solution does not declare opens nothing, and the status bar says so.
#[test]
fn run_when_the_solution_does_not_declare_the_type_should_say_so() {
    // Arrange
    let (shell, _solution) = with_solution(&[("Bank.cs", "namespace Bank;\nclass Order {\n}\n")]);

    // Act
    let outcome = shell.run("memory-profiler.go-to-source", &[("row", "type-2")]);
    shell.wait_until(|waiting| status(waiting).contains("Shop.Order"));

    // Assert
    assert_eq!((outcome, front(&shell)), (CommandOutcome::Completed, None));
}

/// Covers MEMPROF-052: without a solution, a selected type or a row of a type there is nothing to go to.
#[test]
fn run_when_there_is_nothing_to_go_to_should_say_so_at_once() {
    // Arrange
    let without_solution = with_open_snapshot();
    let (shell, _solution) = with_solution(&[("Orders.cs", ORDERS)]);

    // Act
    let outcomes = [
        without_solution.run("memory-profiler.go-to-source", &[("row", "type-2")]),
        shell.run("memory-profiler.go-to-source", &[]),
        shell.run("memory-profiler.go-to-source", &[("row", "total")]),
        shell.run("memory-profiler.go-to-source", &[("row", "type-99")]),
    ];

    // Assert
    for outcome in outcomes {
        assert!(!matches!(outcome, CommandOutcome::Completed | CommandOutcome::NotImplemented { .. }), "{outcome:?}");
    }
}

/// Covers MEMPROF-052 and rule 25: a file of the solution that is gone is passed over.
#[test]
fn run_when_a_file_is_missing_should_look_in_the_others() {
    // Arrange
    let (shell, solution) = with_solution(&[("Gone.cs", ORDERS), ("Orders.cs", ORDERS)]);
    remove(&solution.path("Shop/Gone.cs"));

    // Act
    shell.run("memory-profiler.go-to-source", &[("row", "type-2")]);
    shell.wait_until(|waiting| front(waiting).is_some());

    // Assert
    assert_eq!(front(&shell).map(|(name, _)| name), Some("Orders.cs".to_owned()));
}

/// Deletes the file at `path`.
///
/// # Panics
///
/// Panics when that is not possible, which makes the test fail.
#[expect(clippy::expect_used, reason = "a test cannot go on when its files are not as it wants them")]
fn remove(path: &Path) {
    fs::remove_file(path).expect("the file can be deleted");
}

/// Covers MEMPROF-093: a method of the allocations leads to its declaration, and one that is not of the solution opens nothing.
#[test]
fn run_when_a_method_of_the_allocations_is_asked_for_should_open_its_declaration() {
    // Arrange
    let mut solution = SolutionOnDisk::new();
    solution.add_project("Shop", &["Shop/Cart.cs"]);
    solution.write("Shop/Cart.cs", "namespace Shop.Orders;\n\nclass Cart {\n    int count;\n    void Fill() {\n    }\n}\n");
    let shell = recorded();
    shell.open_solution(&solution);
    ask_for_everything(&shell);
    ask(&shell, "memory-profiler.show-allocations-by", &[("view", "methods")]);
    let [filling, reading] = ["Shop.Orders.Cart.Fill", "Store.Reader.Read"].map(|name| row_of(&shell, name));

    // Act
    shell.run("memory-profiler.go-to-source", &[("row", &reading)]);
    shell.wait_until(|waiting| !status(waiting).is_empty());
    let not_found = (front(&shell), status(&shell));
    let outcome = shell.run("memory-profiler.go-to-source", &[("row", &filling)]);
    shell.wait_until(|waiting| front(waiting).is_some());

    // Assert
    assert!(not_found.0.is_none() && not_found.1.contains("Store.Reader.Read"), "{not_found:?}");
    assert_eq!((outcome, front(&shell)), (CommandOutcome::Completed, Some(("Cart.cs".to_owned(), 4))));
}
