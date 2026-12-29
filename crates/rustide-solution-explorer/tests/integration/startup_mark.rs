//! Behavior tests for the bold row of the tree (specs/solution-explorer/references.md, REFS-030 and REFS-045).

use std::path::PathBuf;

use rustide_user_interface::StartupMark;
use serde_json::{Value, json};

use crate::search_shell::{SOLUTION_ROW, SearchShell};

/// Returns the texts of the rows that are bold.
fn bold_rows(shell: &SearchShell) -> Vec<String> {
    let state = shell.state();
    let rows = state.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
    rows.iter().filter(|row| row.get("isBold") == Some(&json!(true))).filter_map(|row| row.get("text")?.as_str().map(str::to_owned)).collect()
}

/// Says that `mark` is started, and lets the explorer follow.
fn mark(shell: &SearchShell, mark: StartupMark) {
    shell.context.update(|app| StartupMark::set(app, mark));
    shell.context.run_until_parked();
}

/// Covers REFS-030 and REFS-045: the startup project is bold, or the solution when several are started, and nothing else.
#[test]
fn rows_when_what_is_started_changes_should_be_bold_for_that_alone() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    let projects: Vec<PathBuf> = shell.context.read(|app| shell.solution.read(app).session().map_or_default(|session| session.solution().project_paths()));
    let names: Vec<String> = projects.iter().filter_map(|path| Some(path.file_stem()?.to_string_lossy().into_owned())).collect();
    let at_first = bold_rows(&shell);

    // Act
    mark(&shell, StartupMark::Project(projects[0].clone()));
    let first = bold_rows(&shell);
    mark(&shell, StartupMark::Project(projects[1].clone()));
    let second = bold_rows(&shell);
    mark(&shell, StartupMark::Solution);
    let solution = bold_rows(&shell);
    mark(&shell, StartupMark::Nothing);

    // Assert
    assert_eq!(at_first, Vec::<String>::new());
    assert_eq!((first, second), (vec![names[0].clone()], vec![names[1].clone()]));
    assert_eq!(solution, [SOLUTION_ROW]);
    assert_eq!(bold_rows(&shell), Vec::<String>::new());
}
