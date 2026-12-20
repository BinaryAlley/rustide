//! Behavior tests for ignoring files and deleting new files in the Git Changes window (specs/git/git-changes.md, GITCHANGES-065, GITCHANGES-083,
//! GITBASE-051, GITBASE-084, GITBASE-087).

use gpui::App;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_git::{ChangeKind, ChangeSection, GitOperation};
use rustide_user_interface::{CommandDispatcher, StateRegistry};
use serde_json::Value;

use crate::{
    changes_window::{ChangesWindow, modified, row_selector, staged},
    git_shell::{changed, work_path},
};

/// Returns the operation that was started, if any.
fn started(changes: &ChangesWindow) -> Option<GitOperation> {
    changes.git.shell.next_operation().map(|operation| operation.operation().clone())
}

/// Returns the state of the open question, or an empty value when it is closed.
fn question(changes: &ChangesWindow) -> Value {
    changes.git.shell.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default()
}

/// Gives the open question the answer `answer`.
fn answer(changes: &mut ChangesWindow, answer: &str) -> CommandOutcome {
    let number = question(changes).get("id").map_or_default(Value::to_string);
    changes.run("window.answer-question", &[("question", &number), ("answer", answer)])
}

/// Runs a command as an agent, as `CommandDispatcher::run_for` does.
fn run_as_agent(app: &mut App, id: &'static str, arguments: &[(&str, &str)]) -> CommandOutcome {
    let arguments = arguments.iter().fold(CommandArguments::default(), |given, (name, value)| given.with(*name, *value));
    CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| CommandDispatcher::run(CommandId::new(id), &arguments, agent_app))
}

/// Returns the labels of the open question's answers.
fn labels(changes: &ChangesWindow) -> Vec<String> {
    question(changes)
        .get("answers")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|answer| answer.get("label")?.as_str().map(str::to_owned))
        .collect()
}

/// Covers GITCHANGES-065 and GITCHANGES-083: the context menu of a known file ignores and untracks it, a new file can be ignored by its path or extension or
/// deleted, and each starts its operation without a question.
#[test]
fn context_menu_when_ignoring_or_deleting_should_start_the_operation_for_the_row() {
    let files = || {
        vec![
            modified("src/Cart.cs"),
            changed("logs/app.log", ChangeSection::Changes, ChangeKind::Added),
            changed("new.txt", ChangeSection::Changes, ChangeKind::Added),
        ]
    };

    // Act: Ignore and Untrack item on a known file
    let mut known = ChangesWindow::with_files(files()).expect("the window opens");
    let known_row = known.index_of("changes", "Cart.cs").expect("the file is there");
    known.right_click(row_selector("changes", known_row));
    let chosen_untrack = known.choose_in_context_menu("Ignore and Untrack item");
    let untracked = started(&known);

    // Assert
    assert!(chosen_untrack);
    assert_eq!(untracked, Some(GitOperation::Ignore { entries: vec!["/src/Cart.cs".to_owned()], untrack: Some(repo_path("src/Cart.cs")) }));

    // Act: Ignore this local item on a new file
    let mut local = ChangesWindow::with_files(files()).expect("the window opens");
    let local_row = local.index_of("changes", "new.txt").expect("the file is there");
    local.right_click(row_selector("changes", local_row));
    let chosen_local = local.choose_in_context_menu("Ignore this local item");
    let ignored = started(&local);

    // Assert
    assert!(chosen_local);
    assert_eq!(ignored, Some(GitOperation::Ignore { entries: vec!["/new.txt".to_owned()], untrack: None }));

    // Act: Ignore this extension on a new file
    let mut extension = ChangesWindow::with_files(files()).expect("the window opens");
    let extension_row = extension.index_of("changes", "app.log").expect("the file is there");
    extension.right_click(row_selector("changes", extension_row));
    let chosen_extension = extension.choose_in_context_menu("Ignore this extension");
    let by_extension = started(&extension);

    // Assert
    assert!(chosen_extension);
    assert_eq!(by_extension, Some(GitOperation::Ignore { entries: vec!["*.log".to_owned()], untrack: None }));

    // Act: Delete on a new file
    let mut deleted = ChangesWindow::with_files(files()).expect("the window opens");
    let delete_row = deleted.index_of("changes", "new.txt").expect("the file is there");
    deleted.right_click(row_selector("changes", delete_row));
    let chosen_delete = deleted.choose_in_context_menu("Delete");
    let deleting = started(&deleted);

    // Assert
    assert!(chosen_delete);
    assert_eq!(deleting, Some(GitOperation::DeleteFile { path: repo_path("new.txt") }));
}

/// Returns the path in the repository for `name`.
fn repo_path(name: &str) -> rustide_git::RepositoryPath {
    rustide_git::RepositoryPath::from_bytes(name.as_bytes().to_vec())
}

/// Covers GITCHANGES-065 and GITBASE-051: when `.gitignore` is open with unsaved changes, the save prompt comes first; Cancel stops and going on without
/// saving keeps the edits and starts the ignore.
#[test]
fn ignore_and_untrack_when_gitignore_is_open_dirty_should_ask_to_save_it_first() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![modified("secret.txt")]).expect("the window opens");
    let path = work_path("secret.txt").to_string_lossy().into_owned();
    let gitignore = changes.git.shell.open_document(&work_path(".gitignore"));
    gitignore.update(&mut changes.git.shell.context, |view, context| view.set_dirty(true, context));
    changes.git.shell.context.run_until_parked();

    // Act
    let asked = changes.run("git.ignore-and-untrack", &[("path", &path)]);
    let shown = question(&changes);
    let shown_labels = labels(&changes);
    let canceled = answer(&mut changes, "cancel");
    let after_cancel = (question(&changes).get("id").cloned(), changes.git.shell.next_operation().is_none());
    changes.run("git.ignore-and-untrack", &[("path", &path)]);
    answer(&mut changes, "dont-save");
    let still_dirty = changes.git.shell.context.read(|app| gitignore.read(app).has_unsaved_changes());

    // Assert
    assert!(matches!(asked, CommandOutcome::Asked { .. }), "{asked:?}");
    assert_eq!(shown.get("kind"), Some(&serde_json::json!("git.save-before-ignore")), "{shown}");
    assert_eq!(shown_labels.last().map(String::as_str), Some("Cancel"));
    assert!(shown_labels.iter().any(|label| label.contains("Ignore")), "{shown_labels:?}");
    assert!(matches!(canceled, CommandOutcome::Completed), "{canceled:?}");
    assert_eq!(after_cancel, (Some(Value::Null), true), "Cancel starts nothing");
    assert!(still_dirty, "going on without saving keeps the edits");
    assert!(matches!(started(&changes), Some(GitOperation::Ignore { .. })));
}

/// Covers GITCHANGES-083 and GITCHANGES-090: the ignore commands work with their arguments, and Delete refuses a file Git knows.
#[test]
fn commands_when_given_their_arguments_should_ignore_paths_extensions_and_delete_only_new_files() {
    let files = || vec![modified("known.txt"), changed("logs/a.log", ChangeSection::Changes, ChangeKind::Added)];

    // Act
    let mut by_path_window = ChangesWindow::with_files(files()).expect("the window opens");
    by_path_window.run("git.ignore-file", &[("path", &work_path("logs/a.log").to_string_lossy())]);
    let by_path = started(&by_path_window);

    // Assert
    assert_eq!(by_path, Some(GitOperation::Ignore { entries: vec!["/logs/a.log".to_owned()], untrack: None }));

    // Act
    let mut by_pattern_window = ChangesWindow::with_files(files()).expect("the window opens");
    by_pattern_window.run("git.ignore-extension", &[("pattern", "*.tmp")]);
    let by_pattern = started(&by_pattern_window);

    // Assert
    assert_eq!(by_pattern, Some(GitOperation::Ignore { entries: vec!["*.tmp".to_owned()], untrack: None }));

    // Act
    let mut refused_window = ChangesWindow::with_files(files()).expect("the window opens");
    let refused = refused_window.run("git.delete-changed-file", &[("path", &work_path("known.txt").to_string_lossy())]);

    // Assert
    match refused {
        CommandOutcome::Failed { message } => assert!(message.contains("new file"), "the message says why: {message}"),
        other @ (CommandOutcome::Completed
        | CommandOutcome::Started { .. }
        | CommandOutcome::Asked { .. }
        | CommandOutcome::NotImplemented { .. }
        | CommandOutcome::Unknown) => panic!("deleting a known file is refused: {other:?}"),
    }
    assert!(refused_window.git.shell.next_operation().is_none());

    // Act
    let mut deleted_window = ChangesWindow::with_files(files()).expect("the window opens");
    deleted_window.run("git.delete-changed-file", &[("path", &work_path("logs/a.log").to_string_lossy())]);
    let deleted = started(&deleted_window);

    // Assert
    assert_eq!(deleted, Some(GitOperation::DeleteFile { path: repo_path("logs/a.log") }));
}

/// Covers GITCHANGES-083 and GITBASE-087: the ignore commands work on the selected row of the section that had the focus last, and a staged file can be
/// ignored too.
#[test]
fn ignore_and_untrack_when_run_without_a_path_should_act_on_the_selected_row() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![staged("src/Cart.cs")]).expect("the window opens");
    changes.run_on("git.select-change", "staged", "src/Cart.cs");

    // Act
    changes.run("git.ignore-and-untrack", &[]);

    // Assert
    assert_eq!(started(&changes), Some(GitOperation::Ignore { entries: vec!["/src/Cart.cs".to_owned()], untrack: Some(repo_path("src/Cart.cs")) }));
}

/// Covers GITBASE-084, GITBASE-087 and ADR 0006: an agent needs Delete Files for Delete, needs Change Closed Files for the ignore commands unless
/// `.gitignore` is open, and needs none when it is.
#[test]
fn ignore_and_delete_when_an_agent_runs_them_should_need_the_permissions_of_their_state() {
    // Arrange
    let mut changes =
        ChangesWindow::with_files(vec![modified("a.txt"), changed("new.txt", ChangeSection::Changes, ChangeKind::Added)]).expect("the window opens");
    let new_path = work_path("new.txt").to_string_lossy().into_owned();
    let known_path = work_path("a.txt").to_string_lossy().into_owned();

    // Act: without .gitignore open, ignoring needs Change Closed Files
    let closed_refusal = changes.git.shell.context.update(|app| run_as_agent(app, "git.ignore-file", &[("path", &known_path)]));
    let no_operation = changes.git.shell.next_operation().is_none();
    let delete_refusal = changes.git.shell.context.update(|app| run_as_agent(app, "git.delete-changed-file", &[("path", &new_path)]));
    let gitignore = changes.git.shell.open_document(&work_path(".gitignore"));
    drop(gitignore);
    let with_open = changes.git.shell.context.update(|app| run_as_agent(app, "git.ignore-file", &[("path", &known_path)]));
    changes.git.shell.context.run_until_parked();

    // Assert
    match closed_refusal {
        CommandOutcome::Failed { message } => assert!(message.contains("Change Closed Files"), "{message}"),
        other @ (CommandOutcome::Completed
        | CommandOutcome::Started { .. }
        | CommandOutcome::Asked { .. }
        | CommandOutcome::NotImplemented { .. }
        | CommandOutcome::Unknown) => panic!("ignoring a closed file is refused: {other:?}"),
    }
    assert!(no_operation, "a refused command starts nothing");
    match delete_refusal {
        CommandOutcome::Failed { message } => assert!(message.contains("Delete Files"), "{message}"),
        other @ (CommandOutcome::Completed
        | CommandOutcome::Started { .. }
        | CommandOutcome::Asked { .. }
        | CommandOutcome::NotImplemented { .. }
        | CommandOutcome::Unknown) => panic!("deleting without Delete Files is refused: {other:?}"),
    }
    assert!(matches!(with_open, CommandOutcome::Started { .. }), "with .gitignore open, no permission is needed: {with_open:?}");
    assert!(matches!(started(&changes), Some(GitOperation::Ignore { entries, untrack: None }) if entries == vec!["/a.txt".to_owned()]));
}
