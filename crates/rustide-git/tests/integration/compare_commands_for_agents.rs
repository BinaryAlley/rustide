//! Behavior tests for Compare with Unmodified run by an AI agent (specs/editor/comparison.md, COMPARE-104 and COMPARE-105; specs/git/shared-behavior.md,
//! GITBASE-085 and GITBASE-098; specs/options/mcp-page.md, MCPOPTIONS-059 and MCPOPTIONS-062). The repository's top folder lies one folder above the solution's
//! folder `Shop`, which is the only one the agent may use unless a test gives it another.

use rustide_commands::{AgentConnectionId, CommandOutcome};
use rustide_editor_view::ComparisonDocument;
use rustide_git::{ChangeKind, ChangeSection, ChangedFile, RepositoryPath};
use rustide_text::ComparedSide;
use rustide_user_interface::{AgentFolders, FolderPlace, GIT_FOLDER_REFUSAL};

use crate::{
    agent_folders::{OUTSIDE_REFUSAL, path_in_repository, run_as_agent, window_above_the_solution},
    changes_window::{ChangesWindow, modified},
    git_shell::{changed, work_path},
};

/// The command.
const COMPARE: &str = "git.compare-with-unmodified";

/// The text of each file in the last commit.
const COMMITTED: &str = "class Committed7391 { }\n";

/// Returns the file `path` that was `old_path` in the last commit.
fn renamed(old_path: &str, path: &str) -> ChangedFile {
    ChangedFile { old_path: Some(RepositoryPath::from_bytes(old_path.as_bytes().to_vec())), ..changed(path, ChangeSection::Staged, ChangeKind::Renamed) }
}

/// Opens the Git Changes window above the solution's folder with the changed files `files`, whose last commit has [`COMMITTED`] under each of the paths
/// `committed`.
#[expect(clippy::expect_used, reason = "a repository without a commit must fail the test that compares with it")]
fn window_with(files: Vec<ChangedFile>, committed: &[&str]) -> ChangesWindow {
    let changes = window_above_the_solution(files);
    let repository = changes.git.shell.repository();
    let commit = repository.get("commit").and_then(|commit| commit.as_str()).expect("the repository has a commit");
    for path in committed {
        changes.git.shell.reader.answer_committed_file(commit, path, Some(COMMITTED));
    }
    changes
}

/// Returns the left text of the comparison in the active tab, if there is one.
fn left_text(changes: &ChangesWindow) -> Option<String> {
    changes.git.shell.context.read(|app| {
        let comparison = changes.git.shell.documents.read(app).active()?.view().clone().downcast::<ComparisonDocument>().ok()?;
        Some(comparison.read(app).editor(ComparedSide::Left).read(app).model()?.snapshot().to_text())
    })
}

/// Returns the paths in the repository whose committed versions were read.
fn paths_read(changes: &ChangesWindow) -> Vec<String> {
    changes.git.shell.reader.committed_file_reads().iter().map(|(_, _, path)| path.to_text()).collect()
}

/// Returns the message of a command that did not run, or what `outcome` is otherwise.
fn answer_of(outcome: &CommandOutcome) -> String {
    if let CommandOutcome::Failed { message } = outcome { message.clone() } else { format!("{outcome:?}") }
}

/// Covers COMPARE-104 and COMPARE-105: an agent compares a changed file in the solution's folder without a permission.
#[test]
fn compare_with_unmodified_when_an_agent_names_a_file_in_its_folders_should_show_the_committed_text() {
    // Arrange
    let changes = window_with(vec![modified("Shop/inside.txt")], &["Shop/inside.txt"]);

    // Act
    let outcome = run_as_agent(&changes.git.shell, None, &[], COMPARE, &[("path", &path_in_repository("Shop/inside.txt"))]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(left_text(&changes).as_deref(), Some(COMMITTED));
}

/// Covers COMPARE-104, COMPARE-105 and MCPOPTIONS-059: a file outside the agent's folders is not compared, however it is named, nothing is read for it, and the
/// answer is the sentence for such files, whether the last commit has the file or not (MCPOPTIONS-062).
#[test]
fn compare_with_unmodified_when_an_agent_names_a_file_outside_its_folders_should_refuse_and_read_nothing() {
    let cases = [
        ("a changed file", path_in_repository("Other/outside.txt")),
        ("a deleted file", path_in_repository("Other/deleted.txt")),
        ("a file that the commit does not have", path_in_repository("Other/unknown.txt")),
        ("through the solution's folder", work_path("src/../../Other/outside.txt").to_string_lossy().into_owned()),
    ];
    for (case, path) in cases {
        // Arrange
        let deleted = changed("Other/deleted.txt", ChangeSection::Changes, ChangeKind::Deleted);
        let changes = window_with(vec![modified("Other/outside.txt"), deleted], &["Other/outside.txt", "Other/deleted.txt"]);

        // Act
        let outcome = run_as_agent(&changes.git.shell, None, &[], COMPARE, &[("path", &path)]);

        // Assert
        assert_eq!(paths_read(&changes), Vec::<String>::new(), "case: {case}");
        assert_eq!(left_text(&changes), None, "case: {case}");
        assert_eq!(answer_of(&outcome), OUTSIDE_REFUSAL, "case: {case}");
    }
}

/// Covers COMPARE-105: a version from Git may be read only when the path it had then lies in the agent's folders, so a file that was moved into them from
/// outside is not compared.
#[test]
fn compare_with_unmodified_when_the_file_was_moved_into_the_agents_folders_should_refuse_and_read_nothing() {
    // Arrange
    let changes = window_with(vec![renamed("Other/secret.txt", "Shop/moved-in.txt")], &["Other/secret.txt", "Shop/moved-in.txt"]);

    // Act
    let outcome = run_as_agent(&changes.git.shell, None, &[], COMPARE, &[("path", &path_in_repository("Shop/moved-in.txt"))]);

    // Assert
    assert_eq!(paths_read(&changes), Vec::<String>::new());
    assert_eq!(left_text(&changes), None);
    assert_eq!(answer_of(&outcome), OUTSIDE_REFUSAL);
}

/// Covers COMPARE-105: a file that was moved out of the agent's folders is not compared either, because both files must lie in them.
#[test]
fn compare_with_unmodified_when_the_file_was_moved_out_of_the_agents_folders_should_refuse_and_read_nothing() {
    // Arrange
    let changes = window_with(vec![renamed("Shop/was-inside.txt", "Other/moved-out.txt")], &["Shop/was-inside.txt"]);

    // Act
    let outcome = run_as_agent(&changes.git.shell, None, &[], COMPARE, &[("path", &path_in_repository("Other/moved-out.txt"))]);

    // Assert
    assert_eq!(paths_read(&changes), Vec::<String>::new());
    assert_eq!(left_text(&changes), None);
    assert_eq!(answer_of(&outcome), OUTSIDE_REFUSAL);
}

/// Covers COMPARE-105, "also after a rename": a file that was renamed in the agent's folders is compared with the version under its earlier path.
#[test]
fn compare_with_unmodified_when_the_file_was_renamed_in_the_agents_folders_should_read_the_earlier_path() {
    // Arrange
    let changes = window_with(vec![renamed("Shop/old.txt", "Shop/new.txt")], &["Shop/old.txt"]);

    // Act
    let outcome = run_as_agent(&changes.git.shell, None, &[], COMPARE, &[("path", &path_in_repository("Shop/new.txt"))]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(paths_read(&changes), ["Shop/old.txt"]);
    assert_eq!(left_text(&changes).as_deref(), Some(COMMITTED));
}

/// Covers COMPARE-105 and MCPOPTIONS-059: the folders belong to the connection. An agent that was given the folder beside the solution's compares a file that
/// was moved from there, and another one does not.
#[test]
fn compare_with_unmodified_when_only_one_agent_was_given_the_earlier_folder_should_run_for_that_one() {
    // Arrange
    let (given, other) = (AgentConnectionId::new(1), AgentConnectionId::new(2));
    let changes = window_with(vec![renamed("Other/shared.txt", "Shop/moved-in.txt")], &["Other/shared.txt"]);
    changes.git.shell.context.update(|app| {
        AgentFolders::give(app, given, vec![FolderPlace::new(path_in_repository("Other")).follow()]);
        AgentFolders::give(app, other, Vec::new());
    });
    let path = path_in_repository("Shop/moved-in.txt");

    // Act
    let refused = run_as_agent(&changes.git.shell, Some(other), &[], COMPARE, &[("path", &path)]);
    let read_for_other = paths_read(&changes);
    let compared = run_as_agent(&changes.git.shell, Some(given), &[], COMPARE, &[("path", &path)]);

    // Assert
    assert_eq!(answer_of(&refused), OUTSIDE_REFUSAL);
    assert_eq!(read_for_other, Vec::<String>::new());
    assert_eq!(compared, CommandOutcome::Completed);
    assert_eq!(left_text(&changes).as_deref(), Some(COMMITTED));
}

/// Covers COMPARE-105 and GITBASE-098: nothing in Git's own folder is compared for an agent, also inside its folders.
#[test]
fn compare_with_unmodified_when_an_agent_names_a_file_of_gits_folder_should_refuse_and_read_nothing() {
    for name in [".git/config", "src/.git/hooks/pre-commit"] {
        // Arrange
        let in_repository = format!("Shop/{name}");
        let changes = window_with(vec![modified(&in_repository)], &[&in_repository]);

        // Act
        let outcome = run_as_agent(&changes.git.shell, None, &[], COMPARE, &[("path", &path_in_repository(&in_repository))]);

        // Assert
        assert_eq!(paths_read(&changes), Vec::<String>::new(), "case: {name}");
        assert_eq!(left_text(&changes), None, "case: {name}");
        assert_eq!(answer_of(&outcome), GIT_FOLDER_REFUSAL, "case: {name}");
    }
}

/// Covers COMPARE-105 and MCPOPTIONS-059, "it does not matter how the file was named": when a person has the comparison of a file outside open, an agent that
/// asks for the same one is refused all the same, and nothing more is read.
#[test]
fn compare_with_unmodified_when_a_person_has_the_comparison_open_should_still_refuse_an_agent() {
    // Arrange
    let mut changes = window_with(vec![modified("Other/outside.txt")], &["Other/outside.txt"]);
    let path = path_in_repository("Other/outside.txt");
    changes.run(COMPARE, &[("path", &path)]);
    changes.git.window.run_until_parked();
    assert_eq!(left_text(&changes).as_deref(), Some(COMMITTED), "a person may compare it");
    let read_before = paths_read(&changes);

    // Act
    let outcome = run_as_agent(&changes.git.shell, None, &[], COMPARE, &[("path", &path)]);

    // Assert
    assert_eq!(paths_read(&changes), read_before);
    assert_eq!(answer_of(&outcome), OUTSIDE_REFUSAL);
}
