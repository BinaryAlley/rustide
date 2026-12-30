//! Integration tests for what comes back of the Git Changes window with a solution (specs/shell/solution-folder-state.md, SOLSTATE-042).

use std::path::Path;

use rustide_commands::CommandOutcome;
use rustide_git::{RepositoryReading, RepositorySnapshot, fixtures::RepositorySnapshotOverrides};
use rustide_testkit::Override;
use rustide_user_interface::{RememberedWindows, SolutionState};
use serde_json::json;
use tempfile::TempDir;

use crate::{
    changes_window::{ChangesWindow, modified, snapshot_of, staged},
    git_shell::GitShell,
};

/// The command that expands or collapses a folder.
const TOGGLE_NODE: &str = "git.toggle-changes-node";

/// The folders of a solution, which is also that of its repository, and of the key that marks what is remembered about it.
struct Folders {
    /// The folder of the solution.
    solution: TempDir,
    /// The folder of the key.
    key: TempDir,
}

impl Folders {
    /// Creates both.
    #[expect(clippy::expect_used, reason = "folders that cannot be created must fail the test that needs them")]
    fn new() -> Self {
        let create = || tempfile::tempdir().expect("a temporary folder can be created");
        Self { solution: create(), key: create() }
    }

    /// Returns the repository in the folder of the solution, with files in folders that are staged and not.
    fn snapshot(&self) -> RepositorySnapshot {
        let files = vec![modified("docs/one.md"), staged("src/a.txt"), modified("src/a.txt"), modified("src/b.txt"), modified("top.txt")];
        let top_folder = Override::Fixed(self.solution.path().to_path_buf());
        snapshot_of(RepositorySnapshotOverrides { top_folder, files: Override::Fixed(files), ..RepositorySnapshotOverrides::default() })
    }

    /// Starts a Rustide that remembers what its windows show, and opens the solution in it, whose repository is not read yet.
    #[expect(clippy::expect_used, reason = "a shell that cannot be set up must fail the test that works in it")]
    fn open(&self) -> ChangesWindow {
        let mut changes = ChangesWindow::new(GitShell::new().expect("the shell can be set up")).expect("the window opens");
        changes.git.shell.context.update(|app| {
            SolutionState::start(app, Some(self.key.path().to_path_buf()));
            RememberedWindows::start(app);
        });
        changes.git.shell.open_solution(self.solution.path());
        changes
    }

    /// Lets the repository be read in `changes`.
    #[expect(clippy::expect_used, reason = "a repository that is not read must fail the test that needs it")]
    fn read(&self, changes: &ChangesWindow) {
        changes.git.shell.answer_next(RepositoryReading::Ready(Box::new(self.snapshot()))).expect("the repository is read");
    }

    /// Does what [`Self::open`] and [`Self::read`] do.
    fn open_read(&self) -> ChangesWindow {
        let changes = self.open();
        self.read(&changes);
        changes
    }
}

/// Runs the command `id` on `name` in `section` of the repository in `folder`.
fn run_on(changes: &mut ChangesWindow, folder: &Path, id: &'static str, (section, name): (&str, &str)) {
    let outcome = changes.run(id, &[("section", section), ("path", &folder.join(name).to_string_lossy())]);
    assert_eq!(outcome, CommandOutcome::Completed, "{id} on {name}");
}

/// Collapses the section Staged and a folder of Changes, and selects a file there.
fn arrange(changes: &mut ChangesWindow, folder: &Path) {
    run_on(changes, folder, TOGGLE_NODE, ("changes", "docs"));
    run_on(changes, folder, "git.select-change", ("changes", "top.txt"));
    changes.run("git.toggle-changes-section", &[("section", "staged")]);
}

/// Covers SOLSTATE-042: what was collapsed and selected is so again once the repository was read, after the solution was closed and after a restart.
#[test]
fn open_when_the_solution_was_closed_should_collapse_and_select_the_same() {
    // Arrange
    let folders = Folders::new();
    let mut changes = folders.open_read();
    let at_first = changes.outline("changes");
    arrange(&mut changes, folders.solution.path());
    let before = changes.outline("changes");
    changes.git.shell.close_solution();
    let restarted = folders.open();

    // Act
    changes.git.shell.open_solution(folders.solution.path());
    folders.read(&changes);
    folders.read(&restarted);

    // Assert
    assert_ne!(before, at_first, "a folder was collapsed");
    for (case, opened) in [("the same Rustide", &changes), ("another one", &restarted)] {
        assert_eq!(opened.outline("changes"), before, "case: {case}");
        assert_eq!(opened.selected("changes"), ["top.txt"], "case: {case}");
        assert_eq!(opened.section("staged", "isExpanded"), Some(json!(false)), "case: {case}");
        assert_eq!(opened.section("changes", "isExpanded"), Some(json!(true)), "case: {case}");
    }
}

/// Covers SOLSTATE-042: a solution that is closed before its repository was read keeps what is remembered.
#[test]
fn close_when_the_repository_was_not_read_should_keep_what_is_remembered() {
    // Arrange
    let folders = Folders::new();
    let mut changes = folders.open_read();
    arrange(&mut changes, folders.solution.path());
    let before = changes.outline("changes");
    changes.git.shell.close_solution();
    folders.open().git.shell.close_solution();

    // Act
    let opened = folders.open_read();

    // Assert
    assert_eq!(opened.outline("changes"), before);
}

/// Covers SOLSTATE-042: what is remembered of a repository does not go to another one, whose folders have the same names.
#[test]
fn open_when_the_repository_is_another_one_should_begin_afresh() {
    // Arrange
    let (folders, others) = (Folders::new(), Folders::new());
    let mut changes = folders.open_read();
    let at_first = changes.outline("changes").len();
    arrange(&mut changes, folders.solution.path());
    changes.git.shell.close_solution();

    // Act
    let opened = folders.open();
    others.read(&opened);

    // Assert
    assert_eq!(opened.outline("changes").len(), at_first);
    assert_eq!(opened.selected("changes"), Vec::<String>::new());
}
