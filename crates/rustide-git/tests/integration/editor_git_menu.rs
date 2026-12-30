//! Behavior tests for the Git submenu of the editor's context menu, in an editor and in comparisons (GITLINK-025, COMPARE-107). They run the installed Git in
//! repositories of their own.

use std::{io, path::Path};

use rustide_commands::{CommandOrigin, CommandOutcome, MenuItem};
use rustide_editor_view::{EDITOR_GIT_ROWS, register_text_editor};
use rustide_git::{
    RepositoryReading,
    fixtures::{RepositorySnapshotFixture, RepositorySnapshotOverrides, TestRepository},
};
use rustide_testkit::Override;
use rustide_user_interface::{CommandDispatcher, menu_group_rows};
use serde_json::{Value, json};

use crate::{
    git_shell::{GitShell, work_folder, work_path},
    peek_difference::editing,
    repository_window::RepositoryWindow,
};

/// The name of the file in the repositories.
pub(crate) const FILE: &str = "Cart.cs";

/// The text of the file in the last commit.
pub(crate) const COMMITTED: &str = "one\ntwo\nthree\nfour\nfive\n";

/// The text of the file on disk: a line is changed, and one is added at the end.
pub(crate) const CHANGED: &str = "one\n2\nthree\nfour\nfive\nsix\n";

/// Opens a repository with a commit of [`COMMITTED`] in [`FILE`], whose file has [`CHANGED`] now, with the text editor, after `prepare`.
///
/// # Errors
///
/// Returns why that could not be set up.
pub(crate) fn changed_window(prepare: fn(&TestRepository) -> io::Result<()>) -> Result<RepositoryWindow, String> {
    let set_up = || {
        let repository = TestRepository::new()?;
        repository.commit_file(FILE, COMMITTED)?;
        repository.write(FILE, CHANGED)?;
        prepare(&repository)?;
        Ok::<_, io::Error>(repository)
    };
    let window = RepositoryWindow::open_changes_only(set_up().map_err(|error| error.to_string())?)?;
    window.git.shell.context.update(register_text_editor).map_err(|error| error.to_string())?;
    Ok(window)
}

/// Waits until the active comparison has its differences, and returns its state.
pub(crate) fn wait_comparison(window: &mut RepositoryWindow) -> Value {
    window.wait_state("comparison.active", |state| state["differences"].is_array() && state["isComputing"] == json!(false))
}

/// Returns the path of [`FILE`] as commands take it.
pub(crate) fn file_path(window: &RepositoryWindow) -> String {
    window.repo.path(FILE).to_string_lossy().into_owned()
}

/// Returns the commands of the rows of the submenu with whether each is there to be used and whether its path is that of [`FILE`]. Rows without a path count as
/// being of the file.
fn rows_of(window: &RepositoryWindow) -> Vec<(&'static str, bool)> {
    let rows = window.git.shell.context.read(|app| menu_group_rows(EDITOR_GIT_ROWS, app)).unwrap_or_default();
    let file = window.repo.path(FILE);
    let row_of = |item: &MenuItem| match item {
        MenuItem::Command(id) => Some((id.as_str(), true)),
        MenuItem::DisabledCommand(id) => Some((id.as_str(), false)),
        MenuItem::CommandRow(row) => {
            let is_of_file = row.arguments.get("path").is_none_or(|path| Path::new(path) == file);
            Some((if is_of_file { row.command.as_str() } else { "a row of another file" }, row.is_available))
        }
        MenuItem::Submenu { .. } | MenuItem::EmptySubmenu { .. } | MenuItem::Separator => None,
    };
    rows.iter().filter_map(row_of).collect()
}

/// Returns whether the row of `command` can be used, or `None` without the row.
pub(crate) fn is_available(window: &RepositoryWindow, command: &str) -> Option<bool> {
    rows_of(window).into_iter().find_map(|(id, is_available)| (id == command).then_some(is_available))
}

/// The rows of a file that are there from every side of every comparison, with whether they can be used in one without the file itself.
const FILE_ROWS: [(&str, bool); 7] = [
    ("git.commit-or-stash", true),
    ("git.stage", true),
    ("git.undo-changes", false),
    ("git.view-file-history", true),
    ("git.compare-with-unmodified", true),
    ("git.toggle-annotate", false),
    ("git.ignore-and-untrack", true),
];

/// The rows that act on lines of the file.
const LINE_ROWS: [&str; 3] = ["git.stage-selected-range", "git.revert-selected-range", "git.copy-permalink"];

/// Covers GITLINK-025: the submenu has its rows in the order of the operator's capture.
#[test]
fn editor_git_rows_when_a_file_is_open_should_have_the_rows_for_lines_in_their_places() {
    // Arrange
    let window = editing("line 1\nother\n").expect("the file opens");

    // Act
    let rows = window.git.shell.context.read(|app| menu_group_rows(EDITOR_GIT_ROWS, app)).unwrap_or_default();

    // Assert
    let names: Vec<&str> = rows
        .iter()
        .map(|item| match item {
            MenuItem::Command(id) | MenuItem::DisabledCommand(id) => id.as_str(),
            MenuItem::CommandRow(row) => row.command.as_str(),
            MenuItem::Submenu { label, .. } | MenuItem::EmptySubmenu { label } => label,
            MenuItem::Separator => "---",
        })
        .collect();
    let expected = [
        "git.commit-or-stash",
        "git.stage",
        "git.undo-changes",
        "---",
        "git.view-file-history",
        "git.compare-with-unmodified",
        "git.toggle-annotate",
        "---",
        "git.stage-selected-range",
        "git.revert-selected-range",
        "git.ignore-and-untrack",
        "---",
        "git.copy-permalink",
    ];
    assert_eq!(names, expected);
}

/// Checks that the rows of the file are there, and that those that need the file itself can be used exactly when `has_file` is set.
fn check_file_rows(window: &RepositoryWindow, has_file: bool, case: &str) {
    for (command, is_always) in FILE_ROWS {
        assert_eq!(is_available(window, command), Some(is_always || has_file), "case: {case}, {command}, rows: {:?}", rows_of(window));
    }
}

/// Covers COMPARE-107: from both sides of the comparison of the file with the last commit the submenu has the rows of the file, and none is dimmed.
#[test]
fn editor_git_rows_when_the_file_is_compared_with_the_last_commit_should_be_those_of_the_file() {
    // Arrange
    let mut window = changed_window(|_| Ok(())).expect("the repository opens");
    let path = file_path(&window);
    window.run("git.compare-with-unmodified", &[("path", &path)]);
    wait_comparison(&mut window);

    // Act
    let mut sides = Vec::new();
    for case in ["the side that has the keyboard first", "the other side"] {
        check_file_rows(&window, true, case);
        sides.push(LINE_ROWS.map(|command| is_available(&window, command)));
        window.run("comparison.switch-side", &[]);
    }

    // Assert
    sides.sort_unstable();
    assert_eq!(sides, [[Some(false); 3], [Some(true); 3]], "only the lines at the right are those of the file");
}

/// Covers COMPARE-107: in a comparison of the staged version with the last commit the rows of the file are there, and those that need the file are dimmed.
#[test]
fn editor_git_rows_when_staged_changes_are_compared_should_dim_what_needs_the_file() {
    // Arrange
    let stage_and_write = |repository: &TestRepository| {
        repository.git(["add", FILE])?;
        repository.write(FILE, COMMITTED)
    };
    let mut window = changed_window(stage_and_write).expect("the repository opens");
    let path = file_path(&window);

    // Act
    let outcome = window.run("git.compare-with-unmodified", &[("path", &path), ("section", "staged")]);
    let shown = wait_comparison(&mut window);

    // Assert
    assert!(shown["differences"].is_array(), "{outcome:?}");
    check_file_rows(&window, false, "staged changes");
}

/// Covers COMPARE-107: in the comparison of a commit with the one before it the submenu is about the file, and what needs the file itself is dimmed.
#[test]
fn editor_git_rows_when_two_commits_are_compared_should_dim_what_needs_the_file() {
    // Arrange
    let mut window = changed_window(|repository| repository.commit_file(FILE, CHANGED).map(drop)).expect("the repository opens");
    let commit = window.repo.git(["rev-parse", "HEAD"]).unwrap_or_default().trim().to_owned();
    let path = file_path(&window);

    // Act
    let outcome = window.run("git.compare-with-previous", &[("path", &path), ("commit", &commit)]);
    let shown = wait_comparison(&mut window);

    // Assert
    assert!(shown["differences"].is_array(), "{outcome:?}");
    check_file_rows(&window, false, "two commits");
    assert_eq!(LINE_ROWS.map(|command| is_available(&window, command)), [Some(false); 3]);
}

/// Covers COMPARE-087 and COMPARE-107: in the comparison that opens between the lines of a document the rows are those of the file, and none is dimmed.
#[test]
fn editor_git_rows_when_the_comparison_is_between_the_lines_should_be_those_of_the_file() {
    // Arrange
    let mut window = editing("line 1\nother\n").expect("the file opens");

    // Act
    let outcome = window.run("git.peek-difference", &[("line", "2")]);
    let shown = wait_comparison(&mut window);

    // Assert
    assert!(shown["differences"].is_array(), "{outcome:?}");
    check_file_rows(&window, true, "between the lines");
}

/// Covers COMPARE-105 and COMPARE-107: an agent gets no rows for a file outside the folders that it may use, and a person does.
#[test]
fn editor_git_rows_when_the_file_is_closed_to_the_agent_should_be_none_for_it() {
    // Arrange
    let top_folder = work_folder().parent().map_or_default(Path::to_path_buf);
    let outside = top_folder.join("Outside.cs");
    let snapshot = RepositorySnapshotFixture::default()
        .create_with(RepositorySnapshotOverrides { top_folder: Override::Fixed(top_folder), ..RepositorySnapshotOverrides::default() });
    // The solution, whose folder is open to the agent, is in a folder of the repository.
    let mut shell = GitShell::new().expect("the service can be created");
    shell.open_solution(&work_folder());
    shell.answer_next(RepositoryReading::Ready(Box::new(snapshot))).expect("the repository is read");

    for (file, expected) in [(work_path("Inside.cs"), true), (outside, false)] {
        shell.open_document(&file);

        // Act
        let [person, agent] = [CommandOrigin::User, CommandOrigin::Agent(None)].map(|origin| {
            shell.context.update(|app| CommandDispatcher::run_for(app, origin, |origin_app| menu_group_rows(EDITOR_GIT_ROWS, origin_app))).unwrap_or_default()
        });

        // Assert
        assert!(!person.is_empty(), "{}", file.display());
        assert_eq!(!agent.is_empty(), expected, "{}", file.display());
    }
}

/// Covers GITLINK-025: once the folder of the repository is known, the rows are there although its state is still read, and Git's commands do not run yet.
#[test]
fn editor_git_rows_when_the_state_is_still_read_should_be_there_once_the_folder_is_known() {
    // Arrange
    let repository = TestRepository::new().expect("the repository is made");
    repository.commit_file(FILE, COMMITTED).expect("the file is committed");
    let mut shell = GitShell::new().expect("the service can be created");
    shell.open_solution(&repository.folder());
    shell.open_document(&repository.path(FILE));

    // Act
    shell.wait_until("the folder of the repository is known", |waiting| {
        !waiting.context.read(|app| menu_group_rows(EDITOR_GIT_ROWS, app)).unwrap_or_default().is_empty()
    });
    let outcome = shell.run("git.undo-changes", &[("path", &repository.path(FILE).to_string_lossy())]);

    // Assert
    assert!(shell.next_read().is_some(), "the state is still wanted");
    assert!(!matches!(outcome, CommandOutcome::Completed | CommandOutcome::Started { .. }), "{outcome:?}");
}
