//! Behavior tests for what goes on while it is looked up where the paths of an agent's Git command or answer lead (specs/git/shared-behavior.md, GITBASE-085,
//! "While that is looked up" and "An answer and links").

use std::fs;

use gpui::App;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_git::{COMMIT, RepositoryReading, fixtures::RepositorySnapshotOverrides};
use rustide_testkit::{Override, link_folder};
use rustide_user_interface::{CommandDispatcher, DISCARD_UNSAVED_WORK};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    agent_folders::{described, path_in_repository, run_as_agent, window_above_the_solution},
    agent_folders_links::{is_asking, is_told, operation_after, question},
    changes_window::{ChangesWindow, modified, snapshot_of},
    git_shell::GitShell,
};

/// A command and its arguments.
type Call<'call> = (&'static str, &'call [(&'call str, &'call str)]);

/// Opens the Git Changes window for the solution in the folder `Shop` of a new temporary folder, which is the repository's top folder too. Its changed file is
/// reached through the link `Linked` to a folder beside the solution's. Returns the temporary folder, the window and the file's path as a command takes it.
#[expect(clippy::expect_used, reason = "the folders, the link and the window must be possible to make, or the test that asks for them fails")]
fn window_with_a_file_behind_a_link() -> (TempDir, ChangesWindow, String) {
    let root = tempfile::tempdir().expect("a temporary folder is made");
    let (shop, outside) = (root.path().join("Shop"), root.path().join("Outside"));
    fs::create_dir_all(&shop).expect("the folder can be made");
    fs::create_dir_all(&outside).expect("the folder can be made");
    fs::write(outside.join("outside.txt"), "text\n").expect("the file can be written");
    link_folder(&outside, &shop.join("Linked")).expect("the link can be made");
    let snapshot = snapshot_of(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(shop.clone()),
        files: Override::Fixed(vec![modified("Linked/outside.txt")]),
        ..RepositorySnapshotOverrides::default()
    });
    let mut shell = GitShell::new().expect("the service can be created");
    shell.open_solution(&shop);
    shell.answer_next(RepositoryReading::Ready(Box::new(snapshot))).expect("the repository is read");
    let path = shop.join("Linked").join("outside.txt").to_string_lossy().into_owned();
    (root, ChangesWindow::new(shell).expect("the window opens"), path)
}

/// Runs `calls` as an agent, one right after the other, so that nothing goes on in the background between them.
fn run_at_once(changes: &ChangesWindow, calls: &[Call<'_>]) -> Vec<CommandOutcome> {
    changes.git.shell.switch_on(&[COMMIT.name]);
    let run = |app: &mut App, (id, arguments): &Call<'_>| {
        let arguments = arguments.iter().fold(CommandArguments::default(), |given, (name, value)| given.with(*name, *value));
        let run_command = |agent_app: &mut App| CommandDispatcher::run(CommandId::new(id), &arguments, agent_app);
        CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), [COMMIT.name].into(), run_command)
    };
    changes.git.shell.context.update(|app| calls.iter().map(|call| run(app, call)).collect())
}

/// Returns the number of the operation that the command which answered `outcome` started.
const fn number_of(outcome: &CommandOutcome) -> Option<u64> {
    if let CommandOutcome::Started { operation } = outcome { Some(*operation) } else { None }
}

/// Returns the number of the open question as a command takes it.
fn question_number(shell: &GitShell) -> String {
    question(shell).get("id").map_or_default(Value::to_string)
}

/// Covers GITBASE-085, "While that is looked up": an agent's Undo Changes in its folder has started an operation, which ends as asked when the question opens,
/// and what follows the agent's answer is an operation of its own.
#[test]
fn undo_changes_when_an_agent_may_use_the_file_should_end_its_operation_as_asked_and_start_another_after_the_answer() {
    // Arrange
    let changes = window_above_the_solution(vec![modified("Shop/inside.txt")]);
    let shell = &changes.git.shell;
    let discard = &[DISCARD_UNSAVED_WORK.name];

    // Act
    let outcome = run_as_agent(shell, None, discard, "git.undo-changes", &[("path", &path_in_repository("Shop/inside.txt"))]);

    // Assert
    let asked = number_of(&outcome).and_then(|number| shell.operation(number)).unwrap_or_default();
    assert_eq!((asked.get("result"), asked.get("problem")), (Some(&json!("asked")), Some(&Value::Null)), "{outcome:?}: {asked}");
    assert!(is_asking(shell) && shell.next_operation().is_none());
    let answered = run_as_agent(shell, None, discard, "window.answer-question", &[("question", &question_number(shell)), ("answer", "undo")]);
    assert_eq!(answered, CommandOutcome::Completed);
    assert_eq!(shell.next_operation().map(|started| described(started.operation())).as_deref(), Some("undo Shop/inside.txt"));
}

/// Covers GITBASE-085, "What an agent starts meanwhile waits in order or is refused", with GITBASE-030: while it is looked up where the path of an agent's
/// Stage leads, its Stage All waits behind it and its commit is refused, naming the operation that is in the way.
#[test]
fn commands_when_an_earlier_path_of_the_agent_is_still_looked_up_should_wait_in_order_or_be_refused() {
    // Arrange
    let mut changes = window_above_the_solution(vec![modified("Shop/inside.txt"), modified("Shop/other.txt")]);
    changes.run("git.set-commit-message", &[("text", "the message")]);
    let path = path_in_repository("Shop/inside.txt");
    let calls: [Call<'_>; 3] = [("git.stage", &[("path", &path)]), ("git.stage-all", &[]), ("git.commit-all", &[])];

    // Act
    let outcomes = run_at_once(&changes, &calls);

    // Assert
    let numbers = [number_of(&outcomes[0]), number_of(&outcomes[1])];
    assert!(numbers[0].is_some() && numbers[0] < numbers[1], "{outcomes:?}");
    let in_the_way = format!("(operation {})", numbers[0].unwrap_or_default());
    assert!(matches!(&outcomes[2], CommandOutcome::Failed { message } if message.contains(&in_the_way)), "{outcomes:?}");
    assert_eq!(changes.git.shell.next_operation().map(|started| described(started.operation())).as_deref(), Some("stage Shop/inside.txt"));
}

/// Covers GITBASE-085, "A person's commands are never looked up and do not wait for it": a person's Stage All starts while an agent's path is looked up.
#[test]
fn stage_all_when_a_person_runs_it_while_an_agents_path_is_looked_up_should_start_first() {
    // Arrange
    let changes = window_above_the_solution(vec![modified("Shop/inside.txt"), modified("Shop/other.txt")]);
    let path = path_in_repository("Shop/inside.txt");
    let arguments = CommandArguments::default().with("path", path);

    // Act
    changes.git.shell.context.update(|app| {
        CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| CommandDispatcher::run(CommandId::new("git.stage"), &arguments, agent_app));
        CommandDispatcher::run(CommandId::new("git.stage-all"), &CommandArguments::default(), app);
    });

    // Assert
    let first = changes.git.shell.next_operation().map(|started| described(started.operation()));
    assert_eq!(first.as_deref(), Some("stage Shop/inside.txt, Shop/other.txt"));
}

/// Covers GITBASE-085 with GITBASE-015: when the solution is closed while it is looked up where an agent's path leads, nothing starts afterwards.
#[test]
fn stage_when_the_solution_closes_while_the_agents_path_is_looked_up_should_start_nothing() {
    // Arrange
    let mut changes = window_above_the_solution(vec![modified("Shop/inside.txt")]);
    let path = path_in_repository("Shop/inside.txt");

    // Act
    let outcomes = run_at_once(&changes, &[("git.stage", &[("path", &path)])]);
    changes.git.shell.close_solution();

    // Assert
    assert!(number_of(&outcomes[0]).is_some(), "{outcomes:?}");
    assert!(changes.git.shell.next_operation().is_none());
}

/// Covers GITBASE-085, "An answer and links": an agent's Undo to a person's question about a file behind a link that leads outside does nothing, the agent is
/// told, and the question is open again under a new number, so that the person's Undo works.
#[test]
fn answer_question_when_a_link_leads_the_file_of_a_persons_undo_outside_should_do_nothing_and_ask_the_person_again() {
    // Arrange
    let (_folder, mut changes, path) = window_with_a_file_behind_a_link();
    changes.run("git.undo-changes", &[("path", &path)]);
    let number = question_number(&changes.git.shell);

    // Act
    let arguments = [("question", &*number), ("answer", "undo")];
    let outcome = run_as_agent(&changes.git.shell, None, &[DISCARD_UNSAVED_WORK.name], "window.answer-question", &arguments);

    // Assert
    let shell = &changes.git.shell;
    shell.wait_until("the agent is told", |waiting| is_told(waiting, &outcome));
    assert!(shell.next_operation().is_none());
    let (again, state) = (question_number(shell), question(shell));
    assert!(is_asking(shell) && again != number, "{state}");
    assert_eq!((state.get("kind"), state.get("causedBy")), (Some(&json!("git.undo-changes")), Some(&json!("user"))), "{state}");
    let answered = changes.run("window.answer-question", &[("question", &again), ("answer", "undo")]);
    assert_eq!(operation_after(&changes.git.shell, &answered).as_deref(), Some("undo Linked/outside.txt"));
}

/// Covers GITBASE-085, "An answer and links", with GITBASE-051: an agent's answer to the question whether the document behind such a link is saved before a
/// person's Undo Changes saves nothing and does nothing, and the person is still asked.
#[test]
fn answer_question_when_a_link_leads_the_document_of_a_persons_undo_outside_should_save_nothing_and_leave_the_person_a_question() {
    for answer in ["save", "dont-save"] {
        // Arrange
        let (_folder, mut changes, path) = window_with_a_file_behind_a_link();
        let document = changes.git.shell.open_document(path.as_ref());
        document.update(&mut changes.git.shell.context, |view, context| view.set_dirty(true, context));
        changes.run("git.undo-changes", &[("path", &path)]);
        let number = question_number(&changes.git.shell);

        // Act
        let arguments = [("question", &*number), ("answer", answer)];
        let outcome = run_as_agent(&changes.git.shell, None, &[DISCARD_UNSAVED_WORK.name], "window.answer-question", &arguments);

        // Assert
        let shell = &changes.git.shell;
        shell.wait_until("the agent is told", |waiting| is_told(waiting, &outcome));
        assert!(shell.next_operation().is_none(), "answer: {answer}");
        assert!(shell.context.read(|app| document.read(app).has_unsaved_changes()), "answer: {answer}");
        assert_eq!(question(shell).get("kind"), Some(&json!("git.save-before-undo")), "answer: {answer}");
    }
}
