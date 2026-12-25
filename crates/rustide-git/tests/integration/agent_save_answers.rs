//! Behavior tests for an agent's answers to the question whether documents are saved before a person's Git operation goes on (specs/git/shared-behavior.md,
//! GITBASE-084; specs/shell/question-dialog.md, QUESTION-020): each answer that goes on needs the permission of the action, whether it saves or not.

use gpui::Entity;
use rustide_commands::CommandOutcome;
use rustide_git::{
    COMMIT, Stash,
    fixtures::{RepositorySnapshotFixture, RepositorySnapshotOverrides},
};
use rustide_testkit::Override;
use rustide_user_interface::DISCARD_UNSAVED_WORK;
use serde_json::{Value, json};

use crate::{
    agent_folders::run_as_agent,
    agent_folders_links::{is_asking, question},
    branches_questions::{open_changed, shell_with_branches},
    git_shell::{FakeDocumentView, GitShell, work_folder},
    repository_window::{RepositoryWindow, example_repository},
};

/// The stash of these tests.
const STASH: &str = "5478b3d420532cd6049f80d7c1bc3e39a8be4a50";

/// A person's command that asks about unsaved documents, with its arguments and the kind of its question.
type Case = (&'static str, &'static [(&'static str, &'static str)], &'static str);

/// The commands whose question needs Discard Unsaved Work.
const CASES: [Case; 4] = [
    ("git.apply-stash", &[("stash", STASH)], "git.save-before-apply-stash"),
    ("git.checkout-branch", &[("branch", "feature")], "git.save-before-checkout"),
    ("git.new-branch", &[("name", "topic"), ("based-on", "feature"), ("checkout", "true")], "git.save-before-checkout"),
    ("git.pop-stash", &[("stash", STASH)], "git.save-before-pop-stash"),
];

/// Returns the shell with a stash.
#[expect(clippy::expect_used, reason = "the shell with the repository must be possible to create, or the test that asks for it fails")]
fn shell_with_a_stash() -> GitShell {
    let snapshot = RepositorySnapshotFixture::default().create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_folder()),
        stashes: Override::Fixed(vec![Stash {
            id: STASH.to_owned(),
            subject: "On main: mine".to_owned(),
            message: "mine".to_owned(),
            branch: "main".to_owned(),
            date: "2026-12-21 09:29:03 +0200".to_owned(),
            timestamp: 1_800_000_000,
            place: "stash@{0}".to_owned(),
            base_commit: "16908a2237807f041f596c456f4598b23adef5a6".to_owned(),
            file_count: 1,
        }]),
        ..RepositorySnapshotOverrides::default()
    });
    GitShell::with_snapshot(&snapshot).expect("the repository is read")
}

/// Has a person run the command of `case` while a document is unsaved, and returns the shell, in which the question is open, and the document.
fn asked_by_a_person((command, arguments, _): Case) -> (GitShell, Entity<FakeDocumentView>) {
    let mut shell = if command.ends_with("-stash") { shell_with_a_stash() } else { shell_with_branches() };
    let document = open_changed(&mut shell, "a.txt");
    shell.run(command, arguments);
    (shell, document)
}

/// Gives the open question `answer` as an agent for whom the permissions called `names_on` are on.
fn answer_as_agent(shell: &GitShell, names_on: &[&'static str], answer: &str) -> CommandOutcome {
    let number = question(shell).get("id").map_or_default(Value::to_string);
    run_as_agent(shell, None, names_on, "window.answer-question", &[("question", &number), ("answer", answer)])
}

/// Returns whether `outcome` says that `permission` is missing.
fn lacks(outcome: &CommandOutcome, permission: &str) -> bool {
    matches!(outcome, CommandOutcome::Failed { message } if message.contains(&format!("needs the permission {permission}, which is off for AI agents")))
}

/// Returns the id of the answer of the open question that Enter gives.
fn default_answer(shell: &GitShell) -> Option<Value> {
    let state = question(shell);
    state.get("answers")?.as_array()?.iter().find(|answer| answer.get("isDefault") == Some(&json!(true)))?.get("id").cloned()
}

/// Covers GITBASE-084: without Discard Unsaved Work an agent gives neither of the answers that go on. Nothing is saved, nothing starts, and the person's
/// question stays open under its number.
#[test]
fn answer_question_when_an_agent_lacks_discard_unsaved_work_should_leave_the_persons_question_open() {
    for case in CASES {
        for answer in ["save", "dont-save"] {
            // Arrange
            let (shell, document) = asked_by_a_person(case);
            let asked = question(&shell);

            // Act
            let outcome = answer_as_agent(&shell, &[], answer);

            // Assert
            let what = format!("case: {}, {answer}", case.0);
            assert_eq!(asked.get("kind"), Some(&json!(case.2)), "{what}");
            assert!(lacks(&outcome, DISCARD_UNSAVED_WORK.name), "{what}: {outcome:?}");
            assert!(shell.next_operation().is_none(), "{what}: it started");
            assert!(shell.context.read(|app| document.read(app).has_unsaved_changes()), "{what}: it saved");
            assert_eq!(question(&shell).get("id"), asked.get("id"), "{what}");
        }
    }
}

/// Covers GITBASE-084, "An agent can always answer Cancel", and QUESTION-020: Cancel is also what Enter gives.
#[test]
fn answer_question_when_an_agent_cancels_should_close_the_question_and_start_nothing() {
    for case in CASES {
        // Arrange
        let (shell, _document) = asked_by_a_person(case);
        let default = default_answer(&shell);

        // Act
        let outcome = answer_as_agent(&shell, &[], "cancel");

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "case: {}", case.0);
        assert!(!is_asking(&shell) && shell.next_operation().is_none(), "case: {}", case.0);
        assert_eq!(default, Some(json!("cancel")), "case: {}", case.0);
    }
}

/// Covers GITBASE-084 from its other side: with Discard Unsaved Work both answers go on, and only the first saves.
#[test]
fn answer_question_when_discard_unsaved_work_is_on_should_go_on() {
    for case in CASES {
        for (answer, is_unsaved_afterwards) in [("save", false), ("dont-save", true)] {
            // Arrange
            let (shell, document) = asked_by_a_person(case);

            // Act
            let outcome = answer_as_agent(&shell, &[DISCARD_UNSAVED_WORK.name], answer);

            // Assert
            let what = format!("case: {}, {answer}", case.0);
            assert_eq!(outcome, CommandOutcome::Completed, "{what}");
            assert!(shell.next_operation().is_some(), "{what}: nothing started");
            assert_eq!(shell.context.read(|app| document.read(app).has_unsaved_changes()), is_unsaved_afterwards, "{what}");
        }
    }
}

/// Covers GITBASE-084: the question before a person's undo of a branch change has a kind of its own, and an agent needs Commit for both of its answers that go
/// on. Without it the branch stays, nothing is saved and the question stays open; with it the branch is moved back.
#[test]
fn answer_question_when_a_person_undoes_a_branch_change_should_need_commit() {
    // Arrange
    let repo = example_repository();
    let old_head = repo.git(["rev-parse", "HEAD"]).expect("the head before the reset");
    let target = repo.git(["rev-parse", "HEAD~1"]).expect("the commit to reset to");
    let readme = repo.path("Readme.md");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");
    window.settle();
    window.run("git.reset-branch", &[("commit", &target), ("mode", "keep-changes")]);
    window.wait_question("git.reset-keep-changes");
    window.answer("reset");
    window.wait_history(|state| state.get("commitCount") == Some(&json!(2)));
    let document = window.git.shell.open_document(&readme);
    document.update(&mut window.git.shell.context, |view, context| view.set_dirty(true, context));
    window.run("git.undo-branch-change", &[("commit", &old_head)]);
    let asked = window.question();

    // Act
    let refused = ["save", "dont-save"].map(|answer| answer_as_agent(&window.git.shell, &[], answer));
    window.settle();
    let still_asked = window.question();
    let is_unsaved = window.git.shell.context.read(|app| document.read(app).has_unsaved_changes());
    let head_after_refusals = window.repo.git(["rev-parse", "HEAD"]).ok();
    let allowed = answer_as_agent(&window.git.shell, &[COMMIT.name], "dont-save");
    window.settle();

    // Assert
    assert!(refused.iter().all(|outcome| lacks(outcome, COMMIT.name)), "{refused:?}");
    assert_eq!(asked.get("kind"), Some(&json!("git.save-before-undo-branch-change")), "{asked}");
    assert_eq!((still_asked.get("id"), is_unsaved), (asked.get("id"), true));
    assert_eq!(head_after_refusals, Some(target), "nothing was undone");
    assert_eq!(allowed, CommandOutcome::Completed);
    assert_eq!(window.repo.git(["rev-parse", "HEAD"]).ok(), Some(old_head), "with the permission the branch is moved back");
}
