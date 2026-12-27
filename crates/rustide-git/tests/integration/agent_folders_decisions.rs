//! Behavior tests for what was decided on 2026-12-23 about the folders an agent may use in a repository whose top folder lies above the solution's folder
//! (specs/git/shared-behavior.md, GITBASE-085, with GITBASE-030; specs/git/git-changes.md, GITCHANGES-065 and GITCHANGES-083; specs/options/mcp-page.md,
//! MCPOPTIONS-059).

use std::collections::BTreeSet;

use gpui::App;
use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_git::{
    ChangeKind, ChangeSection, ChangedFile, GitOperation, RepositoryPath, RepositoryReading, fixtures::RepositorySnapshotOverrides,
    register_git_changes_window, register_git_repository_window,
};
use rustide_testkit::Override;
use rustide_user_interface::{
    AgentFolders, CHANGE_CLOSED_FILES, CommandDispatcher, DELETE_FILES, DISCARD_UNSAVED_WORK, FolderPlace, StatePart, StateRegistry, StatusMessage,
};
use serde_json::{Value, json};

use crate::{
    changes_window::{ChangesWindow, in_conflict, modified, snapshot_of, staged},
    git_shell::{GitShell, changed, work_folder, work_path},
    git_window::GitWindow,
    repository_picker::shell_with_two_repositories,
};

/// What an agent is told about a file in none of the folders it may use (MCPOPTIONS-059).
const OUTSIDE_REFUSAL: &str = "This did not run. The file is outside the folders AI agents may use.";

/// A command, the permissions that are on for the agent that runs it, and the arguments it is run with.
type Case<'case> = (&'static str, &'case [&'static str], &'case [(&'static str, &'case str)]);

/// Returns the changed files of the repository whose top folder lies one folder above the solution's folder `Shop`: files of every kind in the folder
/// `Other` beside the solution's folder, and two files in the solution's folder, one of them new.
fn changed_files() -> Vec<ChangedFile> {
    vec![
        in_conflict("Other/clash-outside.txt"),
        changed("Other/new-outside.txt", ChangeSection::Changes, ChangeKind::Added),
        modified("Other/outside.txt"),
        staged("Other/staged-outside.txt"),
        modified("Shop/inside.txt"),
        changed("Shop/new-inside.txt", ChangeSection::Changes, ChangeKind::Added),
    ]
}

/// Registers the Git Changes window and the Git Repository window for the solution in the folder `Shop`, whose repository has its top folder one folder
/// above and the changed files of [`changed_files`]. Nothing of it is on disk, and nothing is read for the history.
#[expect(clippy::expect_used, reason = "windows that cannot be set up must fail the test that works in them")]
fn window_above_the_solution() -> ChangesWindow {
    let snapshot = snapshot_of(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_path("..")),
        files: Override::Fixed(changed_files()),
        ..RepositorySnapshotOverrides::default()
    });
    let mut shell = GitShell::new().expect("the service can be created");
    shell.open_solution(&work_folder());
    shell.answer_next(RepositoryReading::Ready(Box::new(snapshot))).expect("the repository is read");
    shell.add_editor();
    let git = GitWindow::with_tool_windows(shell, |app, service, docking| {
        drop(register_git_repository_window(app, service).map_err(|error| error.to_string())?);
        register_git_changes_window(app, service, docking).map_err(|error| error.to_string())
    })
    .expect("the windows register");
    ChangesWindow { git }
}

/// Returns the path of `name`, seen from the repository's top folder, as a command takes it.
fn path_in_repository(name: &str) -> String {
    work_path(&format!("../{name}")).to_string_lossy().into_owned()
}

/// Runs the command `id` with `arguments` as the agent of `connection` does for whom exactly the permissions called `names_on` are on, and lets what it
/// started go on as far as it can by itself.
fn run_as_agent(
    shell: &GitShell,
    connection: Option<AgentConnectionId>,
    names_on: &[&'static str],
    id: &'static str,
    arguments: &[(&str, &str)],
) -> CommandOutcome {
    shell.switch_on(names_on);
    let arguments = arguments.iter().fold(CommandArguments::default(), |given, (name, value)| given.with(*name, *value));
    let names_on: BTreeSet<&'static str> = names_on.iter().copied().collect();
    let run = |app: &mut App| CommandDispatcher::run(CommandId::new(id), &arguments, app);
    let outcome = shell.context.update(|app| CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(connection), names_on, run));
    shell.context.run_until_parked();
    outcome
}

/// Returns the sentence with which `outcome` says that the command failed, or how it ended otherwise.
fn answer_of(outcome: &CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Failed { message } => message.clone(),
        CommandOutcome::Completed
        | CommandOutcome::Started { .. }
        | CommandOutcome::Asked { .. }
        | CommandOutcome::NotImplemented { .. }
        | CommandOutcome::Unknown => format!("{outcome:?}"),
    }
}

/// Returns what the operation that was started next does and the files it names, or `None` when nothing was started.
fn started(shell: &GitShell) -> Option<String> {
    let operation = shell.next_operation()?;
    let names = |paths: &[RepositoryPath]| paths.iter().map(RepositoryPath::to_text).collect::<Vec<_>>().join(", ");
    Some(if let GitOperation::Stage { paths } = operation.operation() {
        format!("stage {}", names(paths))
    } else if let GitOperation::UndoChanges { restore, delete } = operation.operation() {
        format!("undo {}; delete {}", names(restore), names(delete))
    } else {
        format!("{:?}", operation.operation())
    })
}

/// Returns the state of the open question; its fields are null while none is open.
fn question(shell: &GitShell) -> Value {
    shell.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default()
}

/// Returns the number of the open question as a command takes it.
fn question_number(shell: &GitShell) -> String {
    question(shell).get("id").map_or_default(Value::to_string)
}

/// Returns what the open question asks and who caused it, without its number.
fn question_facts(state: &Value) -> [Option<Value>; 5] {
    ["kind", "question", "note", "causedBy", "itemCount"].map(|field| state.get(field).cloned())
}

/// Returns the state `git.history`, without commits.
fn history(shell: &GitShell) -> Value {
    shell.context.read(|app| StateRegistry::read_part(app, "git.history", StatePart::new(Some(0), Some(0)))).unwrap_or_default()
}

/// Covers GITBASE-085, "`.gitignore`", and GITCHANGES-065: with Change Closed Files on, an agent's three commands that ignore a file are refused for a file
/// in the solution's folder while the `.gitignore` that they would write lies in the repository's top folder above it. The answer is the sentence of
/// MCPOPTIONS-059 and names that file, and nothing starts.
#[test]
fn ignore_commands_when_the_gitignore_they_write_lies_outside_the_agents_folders_should_be_refused_and_name_it() {
    // Arrange
    let cases = [("git.ignore-and-untrack", "Shop/inside.txt"), ("git.ignore-file", "Shop/new-inside.txt"), ("git.ignore-extension", "Shop/new-inside.txt")];
    let gitignore = path_in_repository(".gitignore");
    let mut seen = Vec::new();

    for (command, name) in cases {
        let changes = window_above_the_solution();

        // Act
        let outcome = run_as_agent(&changes.git.shell, None, &[CHANGE_CLOSED_FILES.name], command, &[("path", &path_in_repository(name))]);

        seen.push((command, answer_of(&outcome), started(&changes.git.shell), question_number(&changes.git.shell)));
    }

    // Assert
    assert_eq!(seen.len(), cases.len());
    for (command, answer, operation, open_question) in seen {
        assert!(answer.starts_with(OUTSIDE_REFUSAL) && answer.contains(&gitignore), "{command} does not name the file outside: {answer}");
        assert_eq!((operation, open_question.as_str()), (None, "null"), "{command} left something behind");
    }
}

/// Covers GITBASE-085, "Another repository": an agent's `git.switch-repository` is refused, with the sentence of MCPOPTIONS-059, for a repository that
/// Rustide knows about and that lies in none of the agent's folders. The Git parts stay with the solution's repository, and nothing is read.
#[test]
fn switch_repository_when_an_agent_names_a_repository_outside_its_folders_should_be_refused_and_read_nothing() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder is made");
    let (shell, _, boutique) = shell_with_two_repositories(root.path()).expect("the repositories are there");
    let shown = |git_shell: &GitShell| (git_shell.repository(), git_shell.context.read(|app| StateRegistry::read(app, "git.repositories")));
    let before = shown(&shell);

    // Act
    let outcome = run_as_agent(&shell, None, &[], "git.switch-repository", &[("path", &boutique.to_string_lossy())]);

    // Assert
    assert_eq!(answer_of(&outcome), OUTSIDE_REFUSAL);
    assert!(shell.next_read().is_none(), "the repository outside the agent's folders was read");
    assert_eq!(shown(&shell), before);
}

/// Covers GITBASE-085, "Another repository", and MCPOPTIONS-059, "the folders passed on the command line": an agent whose connection was given the folder of
/// the other repository switches the Git parts to it.
#[test]
fn switch_repository_when_the_agent_was_given_the_folder_of_the_repository_should_switch_to_it() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder is made");
    let (shell, _, boutique) = shell_with_two_repositories(root.path()).expect("the repositories are there");
    let connection = AgentConnectionId::new(1);
    let given = FolderPlace::new(boutique.clone()).follow();
    shell.context.update(|app| AgentFolders::give(app, connection, vec![given]));

    // Act
    let outcome = run_as_agent(&shell, Some(connection), &[], "git.switch-repository", &[("path", &boutique.to_string_lossy())]);

    // Assert
    let read = shell.next_read().map(|read| read.folder().to_path_buf());
    assert_eq!((outcome, read), (CommandOutcome::Completed, Some(boutique)));
}

/// Covers GITBASE-085, "Answers", with GITBASE-087 and QUESTION-062: a person starts Undo Changes for a file outside the agent's folders, and an agent
/// for whom Discard Unsaved Work is on answers the question with Undo. Nothing is undone, the status bar says why, and the question is open for the
/// person as it was, whose own answer then undoes the file.
#[test]
fn answer_question_when_an_agent_answers_a_persons_undo_of_a_file_outside_its_folders_should_undo_nothing_and_leave_the_question_to_the_person() {
    // Arrange
    let mut changes = window_above_the_solution();
    changes.run("git.undo-changes", &[("path", &path_in_repository("Other/outside.txt"))]);
    let asked = question(&changes.git.shell);
    let number = question_number(&changes.git.shell);

    // Act
    let arguments = [("question", number.as_str()), ("answer", "undo")];
    let outcome = run_as_agent(&changes.git.shell, None, &[DISCARD_UNSAVED_WORK.name], "window.answer-question", &arguments);
    let started_for_the_agent = started(&changes.git.shell);
    let left_open = question(&changes.git.shell);
    let status = changes.git.shell.context.read(StatusMessage::text).to_string();
    let number_for_the_person = question_number(&changes.git.shell);
    changes.run("window.answer-question", &[("question", &number_for_the_person), ("answer", "undo")]);

    // Assert
    assert_eq!(asked.get("kind"), Some(&json!("git.undo-changes")), "{asked}");
    assert_eq!(started_for_the_agent, None, "the agent's answer undid the file outside its folders");
    assert!(!matches!(outcome, CommandOutcome::Completed | CommandOutcome::Started { .. }), "the agent is told that its answer was carried out: {outcome:?}");
    assert_eq!(question_facts(&left_open), question_facts(&asked), "the question is not open for the person as it was: {left_open}");
    assert_eq!(left_open.get("causedBy"), Some(&json!("user")), "{left_open}");
    assert!(status.contains(OUTSIDE_REFUSAL), "the status bar does not say why nothing happened: {status}");
    assert_eq!(started(&changes.git.shell).as_deref(), Some("undo Other/outside.txt; delete "));
}

/// Covers GITBASE-085, "Answers", with GITBASE-050: a person starts Undo Changes for a file outside the agent's folders that is open with unsaved changes,
/// and is asked whether to save it first. An agent's answers Save and Don't Save do nothing: the document is not saved, nothing starts, and the question
/// is open for the person as it was.
#[test]
fn answer_question_when_an_agent_answers_the_saving_question_of_a_persons_undo_outside_its_folders_should_save_nothing_and_leave_the_question() {
    // Arrange
    let mut changes = window_above_the_solution();
    let outside = work_path("../Other/outside.txt");
    let document = changes.git.shell.open_document(&outside);
    document.update(&mut changes.git.shell.context, |view, context| view.set_dirty(true, context));
    changes.git.shell.context.run_until_parked();
    changes.run("git.undo-changes", &[("path", &outside.to_string_lossy())]);
    let asked = question(&changes.git.shell);
    let answers = ["save", "dont-save"];
    let mut seen = Vec::new();

    for answer in answers {
        // Act
        let number = question_number(&changes.git.shell);
        let arguments = [("question", number.as_str()), ("answer", answer)];
        let outcome = run_as_agent(&changes.git.shell, None, &[DISCARD_UNSAVED_WORK.name], "window.answer-question", &arguments);

        let is_unsaved = changes.git.shell.context.read(|app| document.read(app).has_unsaved_changes());
        let is_carried_out = matches!(outcome, CommandOutcome::Completed | CommandOutcome::Started { .. });
        seen.push((answer, is_unsaved, is_carried_out, started(&changes.git.shell), question_facts(&question(&changes.git.shell))));
    }

    // Assert
    assert_eq!(asked.get("kind"), Some(&json!("git.save-before-undo")), "{asked}");
    assert_eq!(asked.get("causedBy"), Some(&json!("user")), "{asked}");
    assert_eq!(seen, answers.map(|answer| (answer, true, false, None, question_facts(&asked))));
}

/// Covers GITBASE-085, "Other spellings", and MCPOPTIONS-059: a path that leads through the solution's folder and out of it again by a parent segment gets
/// the sentence for files outside, as every other path outside does, whichever command it is given to.
#[test]
fn commands_when_an_agent_spells_a_path_outside_through_the_solution_folder_should_answer_as_for_every_file_outside() {
    // Arrange
    let path = work_folder().join("..").join("Other").join("outside.txt").to_string_lossy().into_owned();
    let cases: [Case<'_>; 5] = [
        ("git.stage", &[], &[("path", &path)]),
        ("git.undo-changes", &[DISCARD_UNSAVED_WORK.name], &[("path", &path)]),
        ("git.select-change", &[], &[("section", "changes"), ("path", &path)]),
        ("git.view-file-history", &[], &[("path", &path)]),
        ("git.set-history-filter", &[], &[("field", "file"), ("text", &path)]),
    ];
    let mut seen = Vec::new();

    for (command, names_on, arguments) in cases {
        let changes = window_above_the_solution();

        // Act
        let outcome = run_as_agent(&changes.git.shell, None, names_on, command, arguments);

        seen.push((command, answer_of(&outcome)));
    }

    // Assert
    assert_eq!(seen, cases.map(|(command, _, _)| (command, OUTSIDE_REFUSAL.to_owned())));
}

/// Covers GITBASE-085, "A command that is left to take its path from the selected row names that row's path": a person selects a row outside the agent's
/// folders, and each command that an agent then runs without a path is refused with the sentence of MCPOPTIONS-059; nothing starts and no question
/// opens.
#[test]
fn commands_when_an_agent_leaves_the_path_to_a_selected_row_outside_its_folders_should_be_refused_and_start_nothing() {
    // Arrange
    let discard: &[&str] = &[DISCARD_UNSAVED_WORK.name];
    let cases: [(&str, &[&str], &str, &str); 8] = [
        ("git.stage", &[], "changes", "Other/outside.txt"),
        ("git.stage", &[], "changes", "Other"),
        ("git.unstage", &[], "staged", "Other/staged-outside.txt"),
        ("git.undo-changes", discard, "changes", "Other/outside.txt"),
        ("git.ignore-file", &[CHANGE_CLOSED_FILES.name], "changes", "Other/new-outside.txt"),
        ("git.delete-changed-file", &[DELETE_FILES.name], "changes", "Other/new-outside.txt"),
        ("git.keep-current", discard, "unmerged", "Other/clash-outside.txt"),
        ("git.view-file-history", &[], "changes", "Other/outside.txt"),
    ];
    let mut seen = Vec::new();

    for (command, names_on, section, name) in cases {
        let mut changes = window_above_the_solution();
        let selected = changes.run("git.select-change", &[("section", section), ("path", &path_in_repository(name))]);

        // Act
        let outcome = run_as_agent(&changes.git.shell, None, names_on, command, &[]);

        let left_behind = (started(&changes.git.shell), question_number(&changes.git.shell));
        seen.push((command, name, selected, answer_of(&outcome), left_behind));
    }

    // Assert
    let nothing = (None, "null".to_owned());
    assert_eq!(seen, cases.map(|(command, _, _, name)| (command, name, CommandOutcome::Completed, OUTSIDE_REFUSAL.to_owned(), nothing.clone())));
}

/// Covers GITBASE-085 and GITCHANGES-090: a person selects a row in the solution's folder, and an agent's Stage without a path stages that file, also
/// while the repository has changed files outside.
#[test]
fn stage_when_an_agent_leaves_the_path_to_a_selected_row_in_the_solution_folder_should_stage_that_file() {
    // Arrange
    let mut changes = window_above_the_solution();
    let selected = changes.run("git.select-change", &[("section", "changes"), ("path", &path_in_repository("Shop/inside.txt"))]);

    // Act
    let outcome = run_as_agent(&changes.git.shell, None, &[], "git.stage", &[]);

    // Assert
    assert_eq!(selected, CommandOutcome::Completed);
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!(started(&changes.git.shell).as_deref(), Some("stage Shop/inside.txt"));
}

/// Covers GITBASE-085, "the other ways to ask for the history of a file", with GITCHANGES-083 and GITHISTORY-022: an agent is refused the history of a
/// file outside its folders also when it asks with the file field of the history filter or opens the Git Repository window for the file, with the
/// absolute path and with the path below the top folder. The history stays unfiltered.
#[test]
fn history_of_a_file_when_an_agent_asks_for_one_outside_its_folders_by_the_filter_or_the_window_should_be_refused() {
    // Arrange
    let absolute = path_in_repository("Other/outside.txt");
    let cases: [Case<'_>; 4] = [
        ("git.set-history-filter", &[], &[("field", "file"), ("text", &absolute)]),
        ("git.set-history-filter", &[], &[("field", "file"), ("text", "Other/outside.txt")]),
        ("view.git-repository", &[], &[("file", &absolute)]),
        ("view.git-repository", &[], &[("file", "Other/outside.txt")]),
    ];
    let mut seen = Vec::new();

    for (command, names_on, arguments) in cases {
        let changes = window_above_the_solution();

        // Act
        let outcome = run_as_agent(&changes.git.shell, None, names_on, command, arguments);

        let is_filtering = history(&changes.git.shell).get("isFiltering") == Some(&json!(true));
        seen.push((command, answer_of(&outcome), is_filtering));
    }

    // Assert
    assert_eq!(seen, cases.map(|(command, _, _)| (command, OUTSIDE_REFUSAL.to_owned(), false)));
}

/// Covers GITBASE-085 and GITHISTORY-022: an agent's filter of the history by a file in the solution's folder is taken, also while the repository lies
/// above the solution.
#[test]
fn set_history_filter_when_an_agent_names_a_file_in_the_solution_folder_should_filter_by_it() {
    // Arrange
    let changes = window_above_the_solution();
    let arguments = [("field", "file"), ("text", &*path_in_repository("Shop/inside.txt"))];

    // Act
    let outcome = run_as_agent(&changes.git.shell, None, &[], "git.set-history-filter", &arguments);

    // Assert
    let state = history(&changes.git.shell);
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(state.pointer("/filter/activeText"), Some(&json!("Shop/inside.txt")), "{state}");
}

/// Covers GITBASE-085, "Open", and MCPOPTIONS-059, "A document that the user has open is no secret from agents": an agent's Open of a changed file outside
/// its folders that a person has open goes to that document and opens nothing.
#[test]
fn open_changed_file_when_an_agent_names_a_file_outside_its_folders_that_a_person_has_open_should_go_to_it_and_open_nothing() {
    // Arrange
    let mut changes = window_above_the_solution();
    let outside = work_path("../Other/outside.txt");
    let inside = work_path("inside.txt");
    drop(changes.git.shell.open_document(&outside));
    drop(changes.git.shell.open_document(&inside));
    let active = |shell: &GitShell| shell.context.read(|app| shell.documents.read(app).active().map(|entry| entry.path().to_owned()));
    let before = (changes.git.shell.open_paths(), active(&changes.git.shell));

    // Act
    let outcome = run_as_agent(&changes.git.shell, None, &[], "git.open-changed-file", &[("path", &outside.to_string_lossy())]);

    // Assert
    assert_eq!(before, (vec![inside.clone(), outside.clone()], Some(inside)));
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!((changes.git.shell.open_paths(), active(&changes.git.shell)), (before.0, Some(outside)));
}

/// Covers COMPARE-105: with no comparison open, an agent that names a file outside its folders is told that, and one that names an open file, or none, that no
/// comparison is shown.
#[test]
fn stage_difference_when_no_comparison_is_open_should_tell_an_agent_of_the_closed_file_first() {
    // Arrange
    let changes = window_above_the_solution();
    let [outside, inside] = ["Other/outside.txt", "Shop/inside.txt"].map(path_in_repository);
    for (id, permissions) in [("git.stage-difference", &[][..]), ("git.unstage-difference", &[]), ("git.undo-difference", &[DISCARD_UNSAVED_WORK.name])] {
        // Act
        let run = |arguments: &[(&str, &str)]| run_as_agent(&changes.git.shell, None, permissions, id, arguments);
        let answers = [run(&[("path", &outside)]), run(&[("path", &inside)]), run(&[])];

        // Assert
        let no_comparison = "The active tab shows no comparison.";
        assert_eq!(answers, [OUTSIDE_REFUSAL, no_comparison, no_comparison].map(|message| CommandOutcome::Failed { message: message.into() }), "{id}");
    }
}

/// Covers GITBASE-085, "also for an operation that then waits behind another one", and GITBASE-030: while an operation runs, an agent's Stage of a file
/// outside its folders is refused when the command runs, so nothing waits for its turn.
#[test]
fn stage_when_an_agent_names_a_file_outside_its_folders_while_an_operation_runs_should_be_refused_at_once_and_not_wait() {
    // Arrange
    let changes = window_above_the_solution();
    let running = run_as_agent(&changes.git.shell, None, &[], "git.stage", &[("path", &path_in_repository("Shop/inside.txt"))]);

    // Act
    let outcome = run_as_agent(&changes.git.shell, None, &[], "git.stage", &[("path", &path_in_repository("Other/outside.txt"))]);

    // Assert
    let operations = changes.git.shell.repository().get("operations").and_then(Value::as_array).map_or(0, Vec::len);
    assert!(matches!(running, CommandOutcome::Started { .. }), "{running:?}");
    assert_eq!((answer_of(&outcome), operations), (OUTSIDE_REFUSAL.to_owned(), 1));
}
