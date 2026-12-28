//! Integration tests for a list that is sorted, searched and grouped while its entries move, come and go (ERRORLIST-016, ERRORLIST-020 to ERRORLIST-022,
//! ERRORLIST-025, ERRORLIST-033 and ERRORLIST-036).

use rustide_workspace::{EarlierEntries, Severity};
use serde_json::Value;

use crate::error_list_shell::{ENTRIES_STATE, ErrorListShell, ORDERS, located, project_file};

/// Another file of the same project.
const CUSTOMERS: &str = if cfg!(windows) { "C:/shop/Customers.cs" } else { "/shop/Customers.cs" };

/// Returns how many errors the state counts as shown and in total.
fn error_counts(shell: &ErrorListShell) -> [Option<u64>; 2] {
    let state = shell.state(ENTRIES_STATE);
    ["/counts/errors/shown", "/counts/errors/total"].map(|field| state.pointer(field).and_then(Value::as_u64))
}

/// Covers ERRORLIST-016 with ERRORLIST-033: a list sorted by line is in the order of the lines after an edit too, and the selection stays with its entry.
#[test]
fn list_when_sorted_by_line_and_a_document_is_edited_should_stay_in_order() {
    // Arrange
    let entries = [located(Severity::Error, "Shop", ORDERS, 3, "moved"), located(Severity::Error, "Shop", CUSTOMERS, 7, "still")];
    let shell = ErrorListShell::with_entries(entries).expect("the shell can be set up");
    shell.run("error-list.sort", &[("column", "line"), ("direction", "up")]);
    shell.settle();
    let before = shell.descriptions();
    shell.select("moved", "only");

    // Act
    shell.insert_lines(ORDERS, 0, 10);

    // Assert
    assert_eq!(before, ["moved", "still"]);
    assert_eq!(shell.descriptions(), ["still", "moved"]);
    assert_eq!(shell.selected(), ["moved"]);
}

/// Covers ERRORLIST-021, ERRORLIST-022 and ERRORLIST-025: a grouped and searched list shows the entries of the next build that fit, counts them, and has no
/// entry selected that is gone.
#[test]
fn list_when_grouped_and_searched_and_a_build_follows_should_show_and_count_what_fits() {
    // Arrange
    let line = |at: u32, text: &str| located(Severity::Error, "Shop", ORDERS, at, text);
    let shell = ErrorListShell::with_entries([line(1, "kept found"), line(2, "gone found"), line(3, "other")]).expect("the shell can be set up");
    shell.run("error-list.group-by", &[("column", "file")]);
    shell.run("error-list.search", &[("text", "found")]);
    shell.settle();
    shell.run("error-list.select-all", &[]);
    let before = (shell.selected().len(), error_counts(&shell));

    // Act
    shell.source.begin_run(2);
    for entry in [line(1, "kept found"), line(4, "new found"), line(5, "another")] {
        shell.source.add(entry);
    }
    shell.source.finish_project(&project_file("Shop"), EarlierEntries::Remove);
    shell.source.finish_run();
    shell.publish([]);

    // Assert
    let shown: Vec<_> = shell.descriptions().into_iter().filter(|description| !description.is_empty()).collect();
    assert_eq!(before, (2, [Some(2), Some(3)]));
    assert_eq!(shown, ["kept found", "new found"]);
    assert_eq!(error_counts(&shell), [Some(2), Some(3)]);
    assert!(!shell.selected().contains(&"new found".to_owned()), "a new entry is selected");
}

/// Returns the shell with an entry of a solution, after running `command` with `arguments`, which makes the list differ from the plain one.
fn chosen(command: &'static str, arguments: &[(&str, &str)]) -> Result<ErrorListShell, String> {
    let shell = ErrorListShell::with_entries([located(Severity::Error, "Shop", ORDERS, 3, "built")])?;
    shell.run(command, arguments);
    shell.settle();
    Ok(shell)
}

/// Covers ERRORLIST-022 with ERRORLIST-036: closing the solution empties a list that is searched. It fails: the application
/// crashes, since the Error List reads the solution while that is being closed.
#[test]
fn close_solution_when_the_list_is_searched_should_empty_it() {
    // Arrange
    let shell = chosen("error-list.search", &[("text", "built")]).expect("the shell can be set up");
    let before = shell.descriptions();

    // Act
    shell.run("file.close-solution", &[]);

    // Assert
    shell.settle();
    assert!(before.contains(&"built".to_owned()), "the entry is not listed: {before:?}");
    assert!(shell.descriptions().is_empty(), "entries are left: {:?}", shell.descriptions());
}

/// Covers ERRORLIST-016 with ERRORLIST-036: closing the solution empties a list that is sorted. It fails: the application
/// crashes, since the Error List reads the solution while that is being closed.
#[test]
fn close_solution_when_the_list_is_sorted_should_empty_it() {
    // Arrange
    let shell = chosen("error-list.sort", &[("column", "line"), ("direction", "up")]).expect("the shell can be set up");
    let before = shell.descriptions();

    // Act
    shell.run("file.close-solution", &[]);

    // Assert
    shell.settle();
    assert!(before.contains(&"built".to_owned()), "the entry is not listed: {before:?}");
    assert!(shell.descriptions().is_empty(), "entries are left: {:?}", shell.descriptions());
}

/// Covers ERRORLIST-021 with ERRORLIST-036: opening another solution empties a list that is in groups. It fails: the application
/// crashes, since the Error List reads the solution while that is being closed.
#[test]
fn open_solution_when_the_list_is_grouped_should_empty_it() {
    // Arrange
    let mut shell = chosen("error-list.group-by", &[("column", "file")]).expect("the shell can be set up");
    let before = shell.descriptions();

    // Act
    shell.open_solution();

    // Assert
    shell.settle();
    assert!(before.contains(&"built".to_owned()), "the entry is not listed: {before:?}");
    assert!(shell.descriptions().is_empty(), "entries are left: {:?}", shell.descriptions());
}
