//! Behavior tests for the folders an agent may use in a repository whose top folder lies above the solution's folder (specs/git/shared-behavior.md,
//! GITBASE-085 and GITBASE-087; specs/git/git-changes.md, GITCHANGES-083 and GITCHANGES-090; specs/git/conflicts.md, GITCONFLICT-050;
//! specs/options/mcp-page.md, MCPOPTIONS-059).

use std::{collections::BTreeSet, fs};

use gpui::App;
use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_git::{
    COMMIT, ChangeKind, ChangeSection, ChangedFile, GitOperation, RepositoryPath, RepositoryReading,
    fixtures::{RepositorySnapshotOverrides, TestRepository},
    register_git_changes_window, register_git_repository_window,
};
use rustide_testkit::Override;
use rustide_user_interface::{AgentFolders, CHANGE_CLOSED_FILES, CommandDispatcher, DELETE_FILES, DISCARD_UNSAVED_WORK, FolderPlace, StatePart, StateRegistry};
use serde_json::{Value, json};

use crate::{
    branches_support::{finish_all, load_branches},
    changes_window::{ChangesWindow, in_conflict, modified, snapshot_of, staged},
    git_shell::{GitShell, changed, work_folder, work_path},
    git_window::GitWindow,
    remote_operations::add_bare_remote,
    repository_window::RepositoryWindow,
};

/// What an agent is told about a file in none of the folders it may use (MCPOPTIONS-059).
pub(crate) const OUTSIDE_REFUSAL: &str = "This did not run. The file is outside the folders AI agents may use.";

/// How [`answer_of`] writes a command that was refused with [`OUTSIDE_REFUSAL`].
const REFUSED_AS_OUTSIDE: &str = "refused as outside the agent's folders";

/// How [`effect_of`] writes a command that was refused with [`OUTSIDE_REFUSAL`] and left nothing behind.
const REFUSED: &str = "refused as outside the agent's folders; nothing started";

/// A command, the permissions that are on for the agent that runs it, and the path that the command names, seen from the repository's top folder.
type Case<'case> = (&'static str, &'case [&'static str], &'static str);

/// Returns the changed files of the repository whose top folder lies one folder above the solution's folder `Shop`: files in the solution's folder, in the
/// folder `Other` beside it, and in the top folder itself.
fn changed_files() -> Vec<ChangedFile> {
    vec![
        changed("Other/new-outside.txt", ChangeSection::Changes, ChangeKind::Added),
        modified("Other/outside.txt"),
        staged("Other/staged-outside.txt"),
        modified("Shop/inside.txt"),
        changed("Shop/new-inside.txt", ChangeSection::Changes, ChangeKind::Added),
        modified("Shop/src/deep.txt"),
        staged("Shop/staged-inside.txt"),
        modified("top.txt"),
    ]
}

/// Returns a file in conflict in the solution's folder and one beside it.
fn files_in_conflict() -> Vec<ChangedFile> {
    vec![in_conflict("Other/clash-outside.txt"), in_conflict("Shop/clash-inside.txt")]
}

/// Returns three renames that are not staged yet, each a deleted and a new file: one beside the solution's folder, one out of it and one in it.
fn renamed_files() -> Vec<ChangedFile> {
    let deleted = |path: &str| changed(path, ChangeSection::Changes, ChangeKind::Deleted);
    let added = |path: &str| changed(path, ChangeSection::Changes, ChangeKind::Added);
    vec![
        added("Other/moved-out.txt"),
        added("Other/new.txt"),
        deleted("Other/old.txt"),
        deleted("Shop/moved-out.txt"),
        added("Shop/new.txt"),
        deleted("Shop/old.txt"),
    ]
}

/// Opens the Git Changes window for the solution in the folder `Shop`, whose repository has its top folder one folder above and the changed files `files`.
/// Nothing of it is on disk.
#[expect(clippy::expect_used, reason = "a window that cannot be set up must fail the test that works in it")]
pub(crate) fn window_above_the_solution(files: Vec<ChangedFile>) -> ChangesWindow {
    let snapshot = snapshot_of(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_path("..")),
        files: Override::Fixed(files),
        ..RepositorySnapshotOverrides::default()
    });
    let mut shell = GitShell::new().expect("the service can be created");
    shell.open_solution(&work_folder());
    shell.answer_next(RepositoryReading::Ready(Box::new(snapshot))).expect("the repository is read");
    ChangesWindow::new(shell).expect("the window opens")
}

/// Returns the path of `name`, seen from the repository's top folder, as a command takes it. An empty name is the top folder itself.
pub(crate) fn path_in_repository(name: &str) -> String {
    let path = if name.is_empty() { work_path("..") } else { work_path(&format!("../{name}")) };
    path.to_string_lossy().into_owned()
}

/// Waits until the command of an agent that answered with `outcome` has ended, and returns its `status` and `message` in `editor.agent-commands`.
#[expect(clippy::panic, reason = "a command that did not begin must fail the test that waits for it")]
pub(crate) fn end_of_command(shell: &GitShell, outcome: &CommandOutcome) -> (String, Option<String>) {
    let CommandOutcome::Started { operation } = outcome else { panic!("the command must answer with an operation: {outcome:?}") };
    let entry = |waiting: &GitShell| {
        let told = waiting.context.read(|app| StateRegistry::read(app, "editor.agent-commands")).unwrap_or_default();
        let entries = told.get("operations").and_then(Value::as_array).cloned().unwrap_or_default();
        entries.into_iter().find(|entry| entry.get("operation").and_then(Value::as_u64) == Some(*operation)).unwrap_or_default()
    };
    let text = |ended: &Value, field: &str| ended.get(field).and_then(Value::as_str).map(str::to_owned);
    shell.wait_until("the command of the agent has ended", |waiting| text(&entry(waiting), "status").as_deref() != Some("running"));
    let ended = entry(shell);
    (text(&ended, "status").unwrap_or_default(), text(&ended, "message"))
}

/// Runs the command `id` with `arguments` as the agent of `connection` does for whom exactly the permissions called `names_on` are on, and lets what it
/// started go on as far as it can by itself. The permissions are on in the settings too, for an operation that waits (GITBASE-102).
pub(crate) fn run_as_agent(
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

/// Returns how the operation ended that `outcome` answered an agent with, as the state `editor.agent-commands` tells that agent: its status and its message.
/// They are nothing when the command answered otherwise, or when the state has no such operation.
pub(crate) fn how_it_ended(shell: &GitShell, outcome: &CommandOutcome) -> [Value; 2] {
    let CommandOutcome::Started { operation: number } = outcome else { return [Value::Null, Value::Null] };
    let read = |app: &mut App| CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| StateRegistry::read(agent_app, "editor.agent-commands"));
    let told = shell.context.update(read).unwrap_or_default();
    let found = told.get("operations").and_then(Value::as_array).and_then(|all| all.iter().find(|entry| entry.get("operation") == Some(&json!(number))));
    ["status", "message"].map(|field| found.and_then(|entry| entry.get(field)).cloned().unwrap_or_default())
}

/// Returns what `outcome` answered in a word: started, asked, completed or [`REFUSED_AS_OUTSIDE`], and any other answer as it is.
fn answer_of(outcome: &CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Started { .. } => "started".to_owned(),
        CommandOutcome::Asked { .. } => "asked".to_owned(),
        CommandOutcome::Completed => "completed".to_owned(),
        CommandOutcome::Failed { message } if message.contains(OUTSIDE_REFUSAL) => REFUSED_AS_OUTSIDE.to_owned(),
        CommandOutcome::Failed { .. } | CommandOutcome::NotImplemented { .. } | CommandOutcome::Unknown => format!("{outcome:?}"),
    }
}

/// Returns what `operation` does and the files it names, sorted; an operation that no test here expects is written as it is.
pub(crate) fn described(operation: &GitOperation) -> String {
    let names = |paths: &[RepositoryPath]| {
        let mut names: Vec<String> = paths.iter().map(RepositoryPath::to_text).collect();
        names.sort();
        names.join(", ")
    };
    if let GitOperation::Stage { paths } = operation {
        format!("stage {}", names(paths))
    } else if let GitOperation::Unstage { paths } = operation {
        format!("unstage {}", names(paths))
    } else if let GitOperation::UndoChanges { restore, delete } = operation {
        let deleted = if delete.is_empty() { String::new() } else { format!("; delete {}", names(delete)) };
        format!("undo {}{deleted}", names(restore))
    } else if let GitOperation::DeleteFile { path } = operation {
        format!("delete {}", path.to_text())
    } else if let GitOperation::ResolveConflict { path, .. } = operation {
        format!("resolve {}", path.to_text())
    } else if let GitOperation::Ignore { entries, .. } = operation {
        format!("ignore {}", entries.join(", "))
    } else {
        format!("{operation:?}")
    }
}

/// Returns what the command that answered `outcome` did: its answer, the operation it started, and whether it left a question or documents open.
fn effect_of(shell: &GitShell, outcome: &CommandOutcome) -> String {
    let operation = shell.next_operation().map_or_else(|| "nothing started".to_owned(), |started| described(started.operation()));
    let state = shell.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default();
    let question = if state.get("id").is_none_or(Value::is_null) { "" } else { "; a question is open" };
    let documents: Vec<String> = shell.open_paths().iter().filter_map(|path| Some(path.file_name()?.to_string_lossy().into_owned())).collect();
    let opened = if documents.is_empty() { String::new() } else { format!("; open: {}", documents.join(", ")) };
    format!("{}; {operation}{question}{opened}", answer_of(outcome))
}

/// Runs each of `cases` as an agent, in a window of its own over `files`, with the path as the command's argument `path`, and returns the cases with what
/// each did.
fn effects_for_an_agent(files: &[ChangedFile], cases: &[Case<'_>]) -> Vec<(&'static str, &'static str, String)> {
    let mut seen = Vec::new();
    for (command, names_on, name) in cases {
        let changes = window_above_the_solution(files.to_vec());
        let outcome = run_as_agent(&changes.git.shell, None, names_on, command, &[("path", &path_in_repository(name))]);
        seen.push((*command, *name, effect_of(&changes.git.shell, &outcome)));
    }
    seen
}

/// Returns `cases` as [`effects_for_an_agent`] returns them when each was refused and left nothing behind.
fn all_refused(cases: &[Case<'_>]) -> Vec<(&'static str, &'static str, String)> {
    cases.iter().map(|(command, _, name)| (*command, *name, REFUSED.to_owned())).collect()
}

/// Returns a repository of the installed Git with two commits, whose top folder holds the solution's folder `App` with `inside.txt` and, beside it,
/// `Tools/outside.txt`.
#[expect(clippy::expect_used, reason = "the test repository must be possible to create with the installed Git, or the test that asks for it fails")]
fn repository_above_the_solution() -> TestRepository {
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("App/inside.txt", "inside\n").expect("git works");
    repository.commit_file("Tools/outside.txt", "outside\n").expect("git works");
    repository
}

/// Opens the solution in the folder `App` of `repository` in a shell whose service reads and changes the repository with the installed Git, and waits until
/// its state is read.
#[expect(clippy::expect_used, reason = "the shell with the installed Git must be possible to create, or the test that asks for it fails")]
fn shell_above_the_solution(repository: &TestRepository) -> GitShell {
    let mut shell = GitShell::with_program(&repository.program()).expect("the service can be created");
    shell.open_solution(&repository.path("App"));
    shell.finish_reading();
    shell
}

/// Returns the path of `name` in `repository` as a command takes it.
fn path_on_disk(repository: &TestRepository, name: &str) -> String {
    repository.path(name).to_string_lossy().into_owned()
}

/// Returns the lines of what Git says about the changed files of `repository`, staged or not.
fn status_lines(repository: &TestRepository) -> Vec<String> {
    repository.git(["status", "--porcelain"]).unwrap_or_default().lines().map(str::to_owned).collect()
}

/// Covers GITBASE-085 and MCPOPTIONS-059: an agent's Stage and Unstage are refused for a file outside the solution's folder, for a folder beside it and for
/// the repository's top folder, which both hold such files, with the sentence of MCPOPTIONS-059, and no operation starts.
///
/// The hole when this was written: Stage and Unstage ran for the agent with every path outside the solution's folder and started their operations.
#[test]
fn stage_and_unstage_when_an_agent_names_a_path_outside_its_folders_should_be_refused_and_start_nothing() {
    // Arrange
    let cases: [Case<'_>; 6] = [
        ("git.stage", &[], "Other/outside.txt"),
        ("git.stage", &[], "Other"),
        ("git.stage", &[], ""),
        ("git.unstage", &[], "Other/staged-outside.txt"),
        ("git.unstage", &[], "Other"),
        ("git.unstage", &[], ""),
    ];

    // Act
    let seen = effects_for_an_agent(&changed_files(), &cases);

    // Assert
    assert_eq!(seen, all_refused(&cases));
}

/// Covers GITBASE-085, GITBASE-087 and GITCHANGES-090: an agent stages and unstages a file in the solution's folder, and a folder in it with the changed
/// files that it holds, without any permission, also while the repository has changed files outside.
#[test]
fn stage_and_unstage_when_an_agent_names_a_path_in_the_solution_folder_should_start_for_the_files_there() {
    // Arrange
    let cases: [Case<'_>; 5] = [
        ("git.stage", &[], "Shop/inside.txt"),
        ("git.stage", &[], "Shop/src"),
        ("git.stage", &[], "Shop"),
        ("git.unstage", &[], "Shop/staged-inside.txt"),
        ("git.unstage", &[], "Shop"),
    ];

    // Act
    let seen = effects_for_an_agent(&changed_files(), &cases);

    // Assert
    let expected = [
        ("git.stage", "Shop/inside.txt", "started; stage Shop/inside.txt".to_owned()),
        ("git.stage", "Shop/src", "started; stage Shop/src/deep.txt".to_owned()),
        ("git.stage", "Shop", "started; stage Shop/inside.txt, Shop/new-inside.txt, Shop/src/deep.txt".to_owned()),
        ("git.unstage", "Shop/staged-inside.txt", "started; unstage Shop/staged-inside.txt".to_owned()),
        ("git.unstage", "Shop", "started; unstage Shop/staged-inside.txt".to_owned()),
    ];
    assert_eq!(seen, expected);
}

/// Covers GITBASE-085 and MCPOPTIONS-059, "it does not matter how the file was named": a path that begins with the solution's folder and leaves it again
/// names a file outside, so an agent's Stage does not run for it and the agent is told so.
#[test]
fn stage_when_an_agent_spells_a_path_outside_through_the_solution_folder_should_start_nothing() {
    // Arrange
    let changes = window_above_the_solution(changed_files());
    let path = work_folder().join("..").join("Other").join("outside.txt");

    // Act
    let outcome = run_as_agent(&changes.git.shell, None, &[], "git.stage", &[("path", &path.to_string_lossy())]);

    // Assert
    let operation = changes.git.shell.next_operation().map(|started| described(started.operation()));
    assert_eq!(operation, None, "{outcome:?}");
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "the agent is not told that nothing ran: {outcome:?}");
}

/// Covers GITBASE-085, GITBASE-087 and MCPOPTIONS-059: with Discard Unsaved Work on, an agent's Undo Changes is still refused for a file outside the
/// solution's folder and for a folder that holds one, and neither a question opens nor an operation starts.
///
/// The hole when this was written: Undo Changes opened its question for the agent with every path outside the solution's folder.
#[test]
fn undo_changes_when_an_agent_with_discard_unsaved_work_names_a_path_outside_its_folders_should_be_refused_and_ask_nothing() {
    // Arrange
    let allowed: &[&str] = &[DISCARD_UNSAVED_WORK.name];
    let cases: [Case<'_>; 3] = [("git.undo-changes", allowed, "Other/outside.txt"), ("git.undo-changes", allowed, "Other"), ("git.undo-changes", allowed, "")];

    // Act
    let seen = effects_for_an_agent(&changed_files(), &cases);

    // Assert
    assert_eq!(seen, all_refused(&cases));
}

/// Covers GITBASE-085 and MCPOPTIONS-059: an agent's Open is refused for a changed file outside the solution's folder, beside it or in the repository's top
/// folder, and no document opens.
#[test]
fn open_changed_file_when_an_agent_names_a_file_outside_its_folders_should_be_refused_and_open_nothing() {
    // Arrange
    let cases: [Case<'_>; 2] = [("git.open-changed-file", &[], "Other/outside.txt"), ("git.open-changed-file", &[], "top.txt")];

    // Act
    let seen = effects_for_an_agent(&changed_files(), &cases);

    // Assert
    assert_eq!(seen, all_refused(&cases));
}

/// Covers GITBASE-085, GITCHANGES-083 and MCPOPTIONS-059: with Change Closed Files on, an agent's three commands that ignore a file are still refused for a
/// file outside the solution's folder, and nothing is written.
///
/// The hole when this was written: the three commands ran for the agent and started writing the file outside the solution's folder into `.gitignore`.
#[test]
fn ignore_commands_when_an_agent_with_change_closed_files_names_a_file_outside_its_folders_should_be_refused_and_start_nothing() {
    // Arrange
    let allowed: &[&str] = &[CHANGE_CLOSED_FILES.name];
    let cases: [Case<'_>; 3] = [
        ("git.ignore-and-untrack", allowed, "Other/outside.txt"),
        ("git.ignore-file", allowed, "Other/new-outside.txt"),
        ("git.ignore-extension", allowed, "Other/new-outside.txt"),
    ];

    // Act
    let seen = effects_for_an_agent(&changed_files(), &cases);

    // Assert
    assert_eq!(seen, all_refused(&cases));
}

/// Covers GITBASE-085, GITCHANGES-083 and MCPOPTIONS-059: with Delete Files on, an agent's Delete is still refused for a new file outside the solution's
/// folder, and nothing is deleted.
///
/// The hole when this was written: Delete ran for the agent and started deleting the new file beside the solution's folder.
#[test]
fn delete_changed_file_when_an_agent_with_delete_files_names_a_file_outside_its_folders_should_be_refused_and_start_nothing() {
    // Arrange
    let allowed: &[&str] = &[DELETE_FILES.name];
    let cases: [Case<'_>; 1] = [("git.delete-changed-file", allowed, "Other/new-outside.txt")];

    // Act
    let seen = effects_for_an_agent(&changed_files(), &cases);

    // Assert
    assert_eq!(seen, all_refused(&cases));
}

/// Covers GITBASE-085, GITCONFLICT-050 and MCPOPTIONS-059: with Discard Unsaved Work on, an agent's Keep Current and Take Incoming are still refused for a
/// file in conflict outside the solution's folder; no question opens and no operation starts.
///
/// The hole when this was written: both commands ran for the agent on the file in conflict beside the solution's folder.
#[test]
fn keep_current_and_take_incoming_when_an_agent_names_a_file_outside_its_folders_should_be_refused_and_start_nothing() {
    // Arrange
    let allowed: &[&str] = &[DISCARD_UNSAVED_WORK.name];
    let cases: [Case<'_>; 2] = [("git.keep-current", allowed, "Other/clash-outside.txt"), ("git.take-incoming", allowed, "Other/clash-outside.txt")];

    // Act
    let seen = effects_for_an_agent(&files_in_conflict(), &cases);

    // Assert
    assert_eq!(seen, all_refused(&cases));
}

/// Covers GITBASE-085, GITCHANGES-066 and MCPOPTIONS-059: staging a rename names two paths, so an agent is refused it when both lie outside the solution's
/// folder and when one of them does.
///
/// The hole when this was written: the rename was staged for the agent with both paths, and with one of them, outside the solution's folder.
#[test]
fn stage_rename_when_an_agent_names_a_path_outside_its_folders_should_be_refused_and_start_nothing() {
    // Arrange
    let cases = [("Other/old.txt", "Other/new.txt"), ("Shop/moved-out.txt", "Other/moved-out.txt")];
    let mut seen = Vec::new();

    for (old, new) in cases {
        let changes = window_above_the_solution(renamed_files());

        // Act
        let arguments = [("oldPath", &*path_in_repository(old)), ("path", &*path_in_repository(new))];
        let outcome = run_as_agent(&changes.git.shell, None, &[], "git.stage-rename", &arguments);

        seen.push((old, new, effect_of(&changes.git.shell, &outcome)));
    }

    // Assert
    assert_eq!(seen, cases.map(|(old, new)| (old, new, REFUSED.to_owned())));
}

/// Covers GITBASE-085 by its letter, with GITCHANGES-090: the commands that select a row and that expand or collapse one name a path too, so an agent is
/// refused them for a file and for a folder outside the solution's folder, and the rows stay as they were. Whether that is wanted for commands that change
/// nothing but the view is a question for the operator.
///
/// The hole when this was written: both commands ran for the agent on the rows outside the solution's folder.
#[test]
fn select_change_and_toggle_node_when_an_agent_names_a_row_outside_its_folders_should_be_refused_and_leave_the_rows() {
    // Arrange
    let cases = [("git.select-change", "Other/outside.txt"), ("git.toggle-changes-node", "Other")];
    let mut seen = Vec::new();

    for (command, name) in cases {
        let changes = window_above_the_solution(changed_files());
        let before = (changes.outline("changes"), changes.selected("changes"));

        // Act
        let outcome = run_as_agent(&changes.git.shell, None, &[], command, &[("section", "changes"), ("path", &path_in_repository(name))]);

        let rows = if (changes.outline("changes"), changes.selected("changes")) == before { "the rows stay" } else { "the rows changed" };
        seen.push((command, effect_of(&changes.git.shell, &outcome), rows));
    }

    // Assert
    assert_eq!(seen, cases.map(|(command, _)| (command, REFUSED.to_owned(), "the rows stay")));
}

/// Covers GITBASE-085 and GITCHANGES-090: an agent selects a row in the solution's folder and collapses a folder there, also while the repository has
/// changed files outside.
#[test]
fn select_change_and_toggle_node_when_an_agent_names_a_row_in_the_solution_folder_should_select_and_collapse_it() {
    // Arrange
    let changes = window_above_the_solution(changed_files());
    let rows_before = changes.outline("changes");

    // Act
    let selected =
        run_as_agent(&changes.git.shell, None, &[], "git.select-change", &[("section", "changes"), ("path", &path_in_repository("Shop/inside.txt"))]);
    let selection = changes.selected("changes");
    let toggled = run_as_agent(&changes.git.shell, None, &[], "git.toggle-changes-node", &[("section", "changes"), ("path", &path_in_repository("Shop"))]);
    let rows_after = changes.outline("changes");

    // Assert
    assert_eq!((answer_of(&selected), answer_of(&toggled)), ("completed".to_owned(), "completed".to_owned()));
    assert_eq!(selection, ["inside.txt"]);
    assert!(rows_after.len() < rows_before.len(), "the folder did not collapse: {rows_after:?}");
    assert!(rows_before.iter().any(|row| row.contains("inside.txt")) && !rows_after.iter().any(|row| row.contains("inside.txt")), "{rows_after:?}");
}

/// Covers GITBASE-085, GITBASE-087, GITCHANGES-066, GITCHANGES-083 and GITCONFLICT-050: the other commands that name a path work for an agent, with the
/// permission that each needs, on a file in the solution's folder, also while the repository has changed files outside.
#[test]
fn commands_when_an_agent_names_a_file_in_the_solution_folder_should_work() {
    // Arrange
    let discard: &[&str] = &[DISCARD_UNSAVED_WORK.name];
    let delete: &[&str] = &[DELETE_FILES.name];
    let cases: [Case<'_>; 3] = [
        ("git.undo-changes", discard, "Shop/inside.txt"),
        ("git.open-changed-file", &[], "Shop/inside.txt"),
        ("git.delete-changed-file", delete, "Shop/new-inside.txt"),
    ];
    let conflict_cases: [Case<'_>; 2] = [("git.keep-current", discard, "Shop/clash-inside.txt"), ("git.take-incoming", discard, "Shop/clash-inside.txt")];
    let renames = window_above_the_solution(renamed_files());

    // Act
    let seen = effects_for_an_agent(&changed_files(), &cases);
    let seen_in_conflict = effects_for_an_agent(&files_in_conflict(), &conflict_cases);
    let rename_arguments = [("oldPath", &*path_in_repository("Shop/old.txt")), ("path", &*path_in_repository("Shop/new.txt"))];
    let outcome_of_the_rename = run_as_agent(&renames.git.shell, None, &[], "git.stage-rename", &rename_arguments);

    // Assert
    let expected = [
        ("git.undo-changes", "Shop/inside.txt", "started; nothing started; a question is open".to_owned()),
        ("git.open-changed-file", "Shop/inside.txt", "completed; nothing started; open: inside.txt".to_owned()),
        ("git.delete-changed-file", "Shop/new-inside.txt", "started; delete Shop/new-inside.txt".to_owned()),
    ];
    assert_eq!(seen, expected);
    let expected_in_conflict = [
        ("git.keep-current", "Shop/clash-inside.txt", "started; resolve Shop/clash-inside.txt".to_owned()),
        ("git.take-incoming", "Shop/clash-inside.txt", "started; resolve Shop/clash-inside.txt".to_owned()),
    ];
    assert_eq!(seen_in_conflict, expected_in_conflict);
    assert_eq!(effect_of(&renames.git.shell, &outcome_of_the_rename), "started; stage Shop/new.txt, Shop/old.txt");
}

/// Covers GITBASE-085, "Commands on the whole repository, such as Stage All and checkout, are allowed": an agent's Stage All and Unstage All take the files
/// outside the solution's folder too.
#[test]
fn stage_all_and_unstage_all_when_an_agent_runs_them_should_take_the_files_outside_its_folders_too() {
    // Arrange
    let staging = window_above_the_solution(changed_files());
    let unstaging = window_above_the_solution(changed_files());

    // Act
    let staged_all = run_as_agent(&staging.git.shell, None, &[], "git.stage-all", &[]);
    let unstaged_all = run_as_agent(&unstaging.git.shell, None, &[], "git.unstage-all", &[]);

    // Assert
    assert_eq!(
        effect_of(&staging.git.shell, &staged_all),
        "started; stage Other/new-outside.txt, Other/outside.txt, Shop/inside.txt, Shop/new-inside.txt, Shop/src/deep.txt, top.txt"
    );
    assert_eq!(effect_of(&unstaging.git.shell, &unstaged_all), "started; unstage Other/staged-outside.txt, Shop/staged-inside.txt");
}

/// Covers GITBASE-085, "An agent can read the names and states of all changed files, as a person sees them": what an agent reads of the states
/// `git.changed-files` and `git.changes` is what a person reads, with the files outside the solution's folder, each with its section and its letter.
#[test]
fn changed_files_when_an_agent_reads_them_should_hold_the_files_outside_its_folders_as_a_person_sees_them() {
    // Arrange
    let changes = window_above_the_solution(changed_files());
    let read = |origin: CommandOrigin, state: &'static str| {
        let part = StatePart::new(Some(0), Some(StatePart::MAXIMUM_COUNT));
        changes.git.shell.context.update(|app| CommandDispatcher::run_for(app, origin, |reading| StateRegistry::read_part(reading, state, part)))
    };

    // Act
    let files_for_agent = read(CommandOrigin::Agent(None), "git.changed-files");
    let rows_for_agent = read(CommandOrigin::Agent(None), "git.changes");
    let files_for_person = read(CommandOrigin::User, "git.changed-files");
    let rows_for_person = read(CommandOrigin::User, "git.changes");

    // Assert
    let text = |file: &Value, field: &str| file.get(field).and_then(Value::as_str).unwrap_or_default().to_owned();
    let name_of = |file: &Value| text(file, "path").rsplit(['/', '\\']).next().unwrap_or_default().to_owned();
    let listed = files_for_agent.as_ref().and_then(|state| state.get("files")).and_then(Value::as_array).cloned().unwrap_or_default();
    let outside: Vec<(String, String, String)> =
        listed.iter().filter(|file| !text(file, "path").contains("Shop")).map(|file| (name_of(file), text(file, "section"), text(file, "letter"))).collect();
    let expected = [("new-outside.txt", "changes", "A"), ("outside.txt", "changes", "M"), ("staged-outside.txt", "staged", "M"), ("top.txt", "changes", "M")];
    assert_eq!(outside, expected.map(|(name, section, letter)| (name.to_owned(), section.to_owned(), letter.to_owned())));
    assert_eq!(files_for_agent, files_for_person);
    assert_eq!(rows_for_agent, rows_for_person);
    let rows = rows_for_agent.as_ref().and_then(|state| state.get("rows")).and_then(Value::as_array).cloned().unwrap_or_default();
    let shown: Vec<String> = rows.iter().map(|row| text(row, "name")).filter(|name| expected.iter().any(|(file, _, _)| file == name)).collect();
    assert_eq!(shown.len(), expected.len(), "the rows that the agent reads lack files outside its folders: {shown:?}");
}

/// Runs Stage for each of `names`, in a window of its own, as an agent whose connection was given the folder `Other` beside the solution's folder, and
/// returns the names with what each did.
fn staged_with_the_folder_beside_given(names: &[&'static str]) -> Vec<(&'static str, String)> {
    let connection = AgentConnectionId::new(1);
    let mut seen = Vec::new();
    for name in names {
        let changes = window_above_the_solution(changed_files());
        let given = FolderPlace::new(work_path("../Other")).follow();
        changes.git.shell.context.update(|app| AgentFolders::give(app, connection, vec![given]));
        let outcome = run_as_agent(&changes.git.shell, Some(connection), &[], "git.stage", &[("path", &path_in_repository(name))]);
        seen.push((*name, effect_of(&changes.git.shell, &outcome)));
    }
    seen
}

/// Covers GITBASE-085 and MCPOPTIONS-059, "the folders passed on the command line": an agent whose connection was given the folder beside the solution's
/// stages a file and the folder there, and still stages in the solution's folder.
#[test]
fn stage_when_the_agent_was_given_the_folder_beside_the_solution_should_work_there_and_in_the_solution_folder() {
    // Act
    let seen = staged_with_the_folder_beside_given(&["Other/outside.txt", "Other", "Shop/inside.txt"]);

    // Assert
    let expected = [
        ("Other/outside.txt", "started; stage Other/outside.txt".to_owned()),
        ("Other", "started; stage Other/new-outside.txt, Other/outside.txt".to_owned()),
        ("Shop/inside.txt", "started; stage Shop/inside.txt".to_owned()),
    ];
    assert_eq!(seen, expected);
}

/// Covers GITBASE-085 and MCPOPTIONS-059, "the folders passed on the command line": an agent whose connection was given the folder beside the solution's is
/// still refused the repository's top folder and the file in it, which lie in neither of its folders.
///
/// The hole when this was written: the agent's Stage ran for the top folder, with all its files, and for the file in it.
#[test]
fn stage_when_the_agent_was_given_the_folder_beside_the_solution_should_stay_refused_above_both_folders() {
    // Act
    let seen = staged_with_the_folder_beside_given(&["top.txt", ""]);

    // Assert
    assert_eq!(seen, [("top.txt", REFUSED.to_owned()), ("", REFUSED.to_owned())]);
}

/// Covers GITBASE-085, GITCHANGES-065 and MCPOPTIONS-059: an agent whose connection was given the repository's top folder is in its folders everywhere in
/// the repository, so it stages the top folder with all its files and, with Change Closed Files on, ignores a file, which writes `.gitignore` in the top
/// folder.
#[test]
fn stage_and_ignore_when_the_agent_was_given_the_top_folder_should_work_in_the_whole_repository() {
    // Arrange
    let connection = AgentConnectionId::new(1);
    let give = |changes: &ChangesWindow| {
        let given = FolderPlace::new(work_path("..")).follow();
        changes.git.shell.context.update(|app| AgentFolders::give(app, connection, vec![given]));
    };
    let staging = window_above_the_solution(changed_files());
    let ignoring = window_above_the_solution(changed_files());
    give(&staging);
    give(&ignoring);

    // Act
    let staged_top = run_as_agent(&staging.git.shell, Some(connection), &[], "git.stage", &[("path", &path_in_repository(""))]);
    let ignored = run_as_agent(
        &ignoring.git.shell,
        Some(connection),
        &[CHANGE_CLOSED_FILES.name],
        "git.ignore-file",
        &[("path", &path_in_repository("Other/new-outside.txt"))],
    );

    // Assert
    assert_eq!(
        effect_of(&staging.git.shell, &staged_top),
        "started; stage Other/new-outside.txt, Other/outside.txt, Shop/inside.txt, Shop/new-inside.txt, Shop/src/deep.txt, top.txt"
    );
    assert_eq!(effect_of(&ignoring.git.shell, &ignored), "started; ignore /Other/new-outside.txt");
}

/// Returns a repository as [`repository_above_the_solution`] returns it, in which the file in the solution's folder and the file beside it are changed and
/// not staged.
#[expect(clippy::expect_used, reason = "the files of the test repository must be writable, or the test that asks for it fails")]
fn repository_with_changes_inside_and_outside() -> TestRepository {
    let repository = repository_above_the_solution();
    repository.write("App/inside.txt", "changed inside\n").expect("the file can be written");
    repository.write("Tools/outside.txt", "changed outside\n").expect("the file can be written");
    repository
}

/// Covers GITBASE-085 and MCPOPTIONS-059 with the installed Git: an agent's Stage of a file outside the solution's folder is refused and leaves the index
/// as it was.
///
/// The hole when this was written: the agent's Stage of the file beside the solution's folder staged it.
#[test]
fn stage_when_an_agent_names_a_file_outside_its_folders_in_a_repository_on_disk_should_leave_the_index() {
    // Arrange
    let repository = repository_with_changes_inside_and_outside();
    let mut shell = shell_above_the_solution(&repository);
    let before = status_lines(&repository);

    // Act
    let outcome = run_as_agent(&shell, None, &[], "git.stage", &[("path", &path_on_disk(&repository, "Tools/outside.txt"))]);
    shell.finish_reading();

    // Assert
    assert_eq!(before, [" M App/inside.txt", " M Tools/outside.txt"]);
    assert_eq!((answer_of(&outcome), status_lines(&repository)), (REFUSED_AS_OUTSIDE.to_owned(), before));
}

/// Covers GITBASE-085 and GITCHANGES-060 with the installed Git: an agent's Stage of a file in the solution's folder stages that file and leaves the
/// changed file outside as it was.
#[test]
fn stage_when_an_agent_names_a_file_in_the_solution_folder_of_a_repository_on_disk_should_stage_that_file_only() {
    // Arrange
    let repository = repository_with_changes_inside_and_outside();
    let mut shell = shell_above_the_solution(&repository);

    // Act
    let outcome = run_as_agent(&shell, None, &[], "git.stage", &[("path", &path_on_disk(&repository, "App/inside.txt"))]);
    shell.finish_reading();

    // Assert
    assert_eq!(
        (answer_of(&outcome), status_lines(&repository)),
        ("started".to_owned(), vec!["M  App/inside.txt".to_owned(), " M Tools/outside.txt".to_owned()])
    );
}

/// Covers GITBASE-085, "Commands on the whole repository, such as Stage All and checkout, are allowed", with the installed Git: an agent's checkout of a
/// branch changes the files outside the solution's folder too.
#[test]
fn checkout_branch_when_an_agent_switches_in_a_repository_above_the_solution_should_change_the_files_outside_too() {
    // Arrange
    let repository = repository_above_the_solution();
    repository.git(["checkout", "--quiet", "-b", "feature"]).expect("git works");
    repository.commit_file("Tools/outside.txt", "feature\n").expect("git works");
    repository.git(["checkout", "--quiet", "main"]).expect("git works");
    let mut shell = shell_above_the_solution(&repository);
    load_branches(&mut shell);

    // Act
    let outcome = run_as_agent(&shell, None, &[], "git.checkout-branch", &[("branch", "feature")]);
    finish_all(&mut shell);

    // Assert
    assert_eq!(answer_of(&outcome), "started");
    assert_eq!(repository.git(["branch", "--show-current"]).ok().as_deref(), Some("feature"));
    assert_eq!(fs::read_to_string(repository.path("Tools/outside.txt")).ok().as_deref(), Some("feature\n"));
}

/// Covers GITBASE-085 and GITBASE-087, "Commit All and pull are once GITBASE-087 allows them", with the installed Git: with Commit on, an agent's Commit All
/// commits the changed files outside the solution's folder too.
#[test]
fn commit_all_when_an_agent_with_commit_runs_it_above_the_solution_should_commit_the_files_outside_too() {
    // Arrange
    let repository = repository_with_changes_inside_and_outside();
    let mut shell = shell_above_the_solution(&repository);
    let written = run_as_agent(&shell, None, &[], "git.set-commit-message", &[("text", "Change both")]);

    // Act
    let outcome = run_as_agent(&shell, None, &[COMMIT.name], "git.commit-all", &[]);
    shell.finish_reading();

    // Assert
    let shown = repository.git(["show", "--name-only", "--format=%s", "HEAD"]).unwrap_or_default();
    let committed: Vec<&str> = shown.lines().filter(|line| !line.is_empty()).collect();
    assert_eq!((answer_of(&written), answer_of(&outcome)), ("completed".to_owned(), "started".to_owned()));
    assert_eq!(committed, ["Change both", "App/inside.txt", "Tools/outside.txt"]);
}

/// Covers GITBASE-085 and GITBASE-087, "Commit All and pull are once GITBASE-087 allows them", with the installed Git: with Commit on, an agent's pull
/// brings the server's change of a file outside the solution's folder.
#[test]
fn pull_when_an_agent_with_commit_runs_it_above_the_solution_should_change_the_files_outside_too() {
    // Arrange
    let repository = repository_above_the_solution();
    add_bare_remote(&repository, "origin").expect("git works");
    repository.commit_file("Tools/outside.txt", "from the server\n").expect("git works");
    repository.git(["push", "--quiet", "origin", "main"]).expect("git works");
    repository.git(["reset", "--quiet", "--hard", "HEAD~1"]).expect("git works");
    let mut shell = shell_above_the_solution(&repository);
    let before = fs::read_to_string(repository.path("Tools/outside.txt")).ok();

    // Act
    let outcome = run_as_agent(&shell, None, &[COMMIT.name], "git.pull", &[]);
    shell.finish_reading();

    // Assert
    assert_eq!(before.as_deref(), Some("outside\n"));
    assert_eq!(answer_of(&outcome), "started");
    assert_eq!(fs::read_to_string(repository.path("Tools/outside.txt")).ok().as_deref(), Some("from the server\n"));
}

/// Opens the Git Repository window for the solution in the folder `App` of `repository`, read and changed with the installed Git, and waits until the
/// commits are read.
#[expect(clippy::expect_used, reason = "a window that cannot be set up must fail the test that works in it")]
fn repository_window_above_the_solution(repository: TestRepository) -> RepositoryWindow {
    let shell = shell_above_the_solution(&repository);
    let git = GitWindow::with_tool_windows(shell, |app, service, docking| {
        drop(register_git_repository_window(app, service).map_err(|error| error.to_string())?);
        register_git_changes_window(app, service, docking).map_err(|error| error.to_string())
    })
    .expect("the windows register");
    git.shell.context.executor().allow_parking();
    let mut window = RepositoryWindow { git, repo: repository };
    window.show_repository().expect("the window opens");
    window
}

/// Covers GITBASE-085, GITCHANGES-083 and MCPOPTIONS-059 with the installed Git: View History names a path, so an agent is refused the history of a file
/// outside the solution's folder, and the list of commits stays as it is.
///
/// The hole when this was written: View History ran for the agent on the file beside the solution's folder and filtered the commits to it.
#[test]
fn view_file_history_when_an_agent_names_a_file_outside_its_folders_should_be_refused_and_leave_the_commits() {
    // Arrange
    let repository = repository_above_the_solution();
    let outside = path_on_disk(&repository, "Tools/outside.txt");
    let mut window = repository_window_above_the_solution(repository);

    // Act
    let outcome = run_as_agent(&window.git.shell, None, &[], "git.view-file-history", &[("path", &outside)]);
    let after = window.settle();

    // Assert
    assert_eq!(answer_of(&outcome), REFUSED_AS_OUTSIDE);
    assert_eq!((after.get("isFiltering"), after.get("commitCount")), (Some(&json!(false)), Some(&json!(2))), "{after}");
}

/// Covers GITBASE-085, GITCHANGES-083 and GITHISTORY-022 with the installed Git: an agent's View History of a file in the solution's folder shows the
/// commits that changed that file, also while the repository lies above the solution.
#[test]
fn view_file_history_when_an_agent_names_a_file_in_the_solution_folder_should_show_its_commits() {
    // Arrange
    let repository = repository_above_the_solution();
    let inside = path_on_disk(&repository, "App/inside.txt");
    let mut window = repository_window_above_the_solution(repository);
    let before = window.state();

    // Act
    let outcome = run_as_agent(&window.git.shell, None, &[], "git.view-file-history", &[("path", &inside)]);
    let filtered = window.wait_history(|state| state.get("isFiltering") == Some(&json!(true)) && state.get("commitCount") == Some(&json!(1)));

    // Assert
    assert_eq!((before.get("isFiltering"), before.get("commitCount")), (Some(&json!(false)), Some(&json!(2))), "{before}");
    assert_eq!(answer_of(&outcome), "completed");
    assert_eq!((filtered.get("isFiltering"), filtered.get("commitCount")), (Some(&json!(true)), Some(&json!(1))), "{filtered}");
}
