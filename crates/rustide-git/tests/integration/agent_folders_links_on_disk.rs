//! Behavior tests with the installed Git for an agent's commands on a path in its folders that a link leads outside (specs/git/shared-behavior.md,
//! GITBASE-085, "Other spellings"; specs/options/mcp-page.md, MCPOPTIONS-059).
//!
//! They run on Windows only: there Git follows a link to a folder and takes the files behind it for files of the repository, and on other systems it never
//! changes them. Delete is left out, as it would put a file into the recycle bin of whoever runs the tests.

use std::{fs, path::PathBuf};

use rustide_git::fixtures::TestRepository;
use rustide_testkit::link_folder;
use rustide_user_interface::{CHANGE_CLOSED_FILES, DISCARD_UNSAVED_WORK};
use serde_json::Value;

use crate::{
    agent_folders::run_as_agent,
    agent_folders_links::{Case, is_asking, is_told, operation_after, question},
    branches_support::shell_with_repository,
    changes_window::ChangesWindow,
};

/// A repository in the solution's folder whose folder `Linked` is a link to a folder outside, with a tracked file there that is changed and a new one.
struct LinkedRepository {
    /// The repository.
    repository: TestRepository,
    /// The folder outside.
    outside: PathBuf,
}

impl LinkedRepository {
    /// Creates the repository with the installed Git.
    #[expect(clippy::expect_used, reason = "the test repository must be possible to create with the installed Git, or the test that asks for it fails")]
    fn new() -> Self {
        let repository = TestRepository::new().expect("git works");
        let outside = repository.root().join("Outside");
        fs::create_dir_all(&outside).expect("the folder can be made");
        link_folder(&outside, &repository.path("Linked")).expect("the link can be made");
        repository.commit_file("Linked/outside.txt", "committed\n").expect("git works");
        repository.write("Linked/outside.txt", "changed\n").expect("the file can be written");
        repository.write("Linked/new.txt", "new\n").expect("the file can be written");
        Self { repository, outside }
    }

    /// Opens the Git Changes window for the solution in the repository's top folder, read and changed with the installed Git.
    #[expect(clippy::expect_used, reason = "a window that cannot be set up must fail the test that works in it")]
    fn window(&self) -> ChangesWindow {
        ChangesWindow::new(shell_with_repository(&self.repository)).expect("the window opens")
    }

    /// Returns what Git says about the changed files, staged or not, and the texts of the files outside and of `.gitignore`.
    fn facts(&self) -> (Option<String>, [Option<String>; 3]) {
        let files = [self.outside.join("outside.txt"), self.outside.join("new.txt"), self.repository.path(".gitignore")];
        (self.repository.git(["status", "--porcelain", "--untracked-files=all"]).ok(), files.map(|file| fs::read_to_string(file).ok()))
    }

    /// Returns the path of `name` in the repository as a command takes it.
    fn path(&self, name: &str) -> String {
        self.repository.path(name).to_string_lossy().into_owned()
    }
}

/// Covers GITBASE-085, "Other spellings", and MCPOPTIONS-059 with the installed Git: an agent's commands on a file behind a link that leads outside leave
/// the file outside, the index and `.gitignore` as they were. When Undo Changes asks, the agent answers Undo.
#[test]
fn commands_when_a_link_leads_an_agents_path_outside_its_folders_should_leave_the_file_outside_and_the_index() {
    let cases: [Case; 4] = [
        ("git.stage", &[], "Linked/outside.txt"),
        ("git.undo-changes", &[DISCARD_UNSAVED_WORK.name], "Linked/outside.txt"),
        ("git.ignore-and-untrack", &[CHANGE_CLOSED_FILES.name], "Linked/outside.txt"),
        ("git.ignore-file", &[CHANGE_CLOSED_FILES.name], "Linked/new.txt"),
    ];
    let mut seen = Vec::new();

    for (command, names_on, name) in cases {
        // Arrange
        let linked = LinkedRepository::new();
        let mut changes = linked.window();
        let before = linked.facts();

        // Act
        let mut outcome = run_as_agent(&changes.git.shell, None, names_on, command, &[("path", &linked.path(name))]);
        operation_after(&changes.git.shell, &outcome);
        if is_asking(&changes.git.shell) {
            let number = question(&changes.git.shell).get("id").map_or_default(Value::to_string);
            outcome = run_as_agent(&changes.git.shell, None, names_on, "window.answer-question", &[("question", &number), ("answer", "undo")]);
            operation_after(&changes.git.shell, &outcome);
        }
        changes.git.shell.finish_reading();

        // Assert
        assert!(before.0.as_deref().is_some_and(|status| status.contains("Linked/outside.txt") && status.contains("Linked/new.txt")), "{before:?}");
        seen.push((command, linked.facts() == before, is_told(&changes.git.shell, &outcome)));
    }

    assert_eq!(seen, cases.map(|(command, _, _)| (command, true, true)), "each case: the command, whether all stayed as it was, whether the agent is told");
}

/// Covers GITBASE-085 with GITCHANGES-060 and GITCHANGES-062 with the installed Git: a person stages the file behind the link that leads outside, and undoes
/// its changes.
#[test]
fn commands_when_a_link_leads_a_persons_path_outside_the_solution_folder_should_change_the_index_and_the_file_outside() {
    // Arrange
    let (staging, undoing) = (LinkedRepository::new(), LinkedRepository::new());
    let mut staging_window = staging.window();
    let mut undoing_window = undoing.window();

    // Act
    let staged = staging_window.run("git.stage", &[("path", &staging.path("Linked/outside.txt"))]);
    operation_after(&staging_window.git.shell, &staged);
    staging_window.git.shell.finish_reading();
    undoing_window.run("git.undo-changes", &[("path", &undoing.path("Linked/outside.txt"))]);
    let number = question(&undoing_window.git.shell).get("id").map_or_default(Value::to_string);
    let undone = undoing_window.run("window.answer-question", &[("question", &number), ("answer", "undo")]);
    operation_after(&undoing_window.git.shell, &undone);
    undoing_window.git.shell.finish_reading();

    // Assert
    let (status, _) = staging.facts();
    assert!(status.as_deref().is_some_and(|lines| lines.starts_with("M  Linked/outside.txt")), "{staged:?}: {status:?}");
    assert_eq!(undoing.facts().1[0].as_deref(), Some("committed\n"), "{undone:?}");
}
